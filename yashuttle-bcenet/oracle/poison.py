#!/usr/bin/env python3
"""sw-152 executable poison matrix for yashuttle-bcenet (#48 completeness gap).

House template: yashuttle-timing/oracle/poison.py. One mutation per run into
yashuttle-bcenet/src/*.rs (framer = golden-gated tier + the golden-pinned
datagram codec; the evidence-skipped socket/pump paths have no goldens and
deliberately no mutants — a mutant with no test could only ever "survive").
Whole-table anchor pre-flight: each pattern exactly once before anything runs.
Each mutant gets its own CARGO_TARGET_DIR in a fresh mkdtemp under
SCRATCH_ROOT; cargo runs in its own session, wall-timeout SIGKILLs the whole
process group (killpg). Strictly sequential, cargo -j2, RUST_TEST_THREADS=1.
Log: <crate>/logs/sw152_poison_bcenet.log, `[NAME] rc=N`, terminated by DONE.
Survivors listed in PROOFS are reported PROVEN and don't fail the sweep:
their mutated state is never observable through the golden transcript surface.
Smoke: --only NAME[,NAME]; detection self-check: --survivor-check (unmutated
tree must run green, i.e. rc=0 really gets flagged). This crate only, not a
fleet-wide tool.
"""
import os, shutil, signal, subprocess, sys, tempfile

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATE = os.path.join(REPO, "yashuttle-bcenet")
SRC = os.path.join(CRATE, "src")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.path.join(CRATE, "logs", "sw152_poison_bcenet.log")
TIMEOUT_S = 600

FR = "framer.rs"
TR = "transport.rs"

# (name, file, old, new)
MUTATIONS = [
    # --- XmitCmd codec / state (framer) ---
    ("cmd_lo_half_shift", FR,
     "((cmd24 & 0xff) << 8) as u16",
     "(cmd24 & 0xff) as u16"),
    ("cmd_hi_off_by_one", FR,
     "((cmd24 >> 8) & 0xffff) as u16",
     "((cmd24 >> 7) & 0xffff) as u16"),
    ("cmd24_no_mask", FR,
     "input.word & 0x00ff_ffff",
     "input.word"),
    ("cmd_no_clear", FR,
     "                    bs.recv_queue.clear();\n                    bs.cmd_pending = true;",
     "                    bs.cmd_pending = true;"),
    ("cmd_iua_not_latched", FR,
     "bs.have_last_iua = true;",
     "bs.have_last_iua = false;"),
    ("cmd_pending_not_set", FR,
     "bs.cmd_pending = true;",
     "bs.cmd_pending = false;"),
    # --- XmitWord path ---
    ("word_sends_empty", FR,
     "FRAMER_IS_SHUTTLE_BUS, &[word]);",
     "FRAMER_IS_SHUTTLE_BUS, &[]);"),
    ("word_no_ok", FR,
     "                out.xmit_ok = true;\n            }\n            ServiceNumber::RecvPoll => {",
     "                out.xmit_ok = false;\n            }\n            ServiceNumber::RecvPoll => {"),
    ("iua_no_fallback", FR,
     "                    let bs = &b.buses[input.bus_id as usize];\n                    if bs.have_last_iua { bs.last_iua } else { 0 }",
     "                    let bs = &b.buses[input.bus_id as usize];\n                    if false { bs.last_iua } else { 0 }"),
    # --- fan-out / queue ---
    ("fan_noclear", FR,
     "obs.recv_queue.clear();",
     "// poisoned: observer queue kept"),
    ("fan_nomark", FR,
     "let marked = cmd24 | BUSWORD_CMD_SYNC;",
     "let marked = cmd24;"),
    ("fan_quiet_flip", FR,
     "queue_push(&o, bus_id, dg, !Rc::ptr_eq(&o, source));",
     "queue_push(&o, bus_id, dg, false);"),
    ("fan_bus_range_low", FR,
     "n > 1 && (1..=23).contains(&bus_id)",
     "n > 1 && (1..=5).contains(&bus_id)"),
    ("fan_never", FR,
     "n > 1 && (1..=23).contains(&bus_id)",
     "n > 2 && (1..=23).contains(&bus_id)"),
    ("quiet_no_clear", FR,
     "        if quiet {\n            bs.recv_queue.clear();",
     "        if quiet {\n            return;"),
    ("recv_queue_half", FR,
     "const RECV_QUEUE_WORDS: usize = 16384;",
     "const RECV_QUEUE_WORDS: usize = 8192;"),
    # --- clear_input ---
    ("clear_input_zero", FR,
     "n += bs.recv_queue.len();",
     "n += 0;"),
    # --- pinned constants ---
    ("shuttle_flag_true", FR,
     "const FRAMER_IS_SHUTTLE_BUS: bool = false;",
     "const FRAMER_IS_SHUTTLE_BUS: bool = true;"),
    ("busid_max_25", FR,
     "const FRAMER_MAX_BUS_ID: i32 = 24;",
     "const FRAMER_MAX_BUS_ID: i32 = 25;"),
    # --- peer_wait ---
    ("pw_hold_default_zero", FR,
     ".unwrap_or(0.200)",
     ".unwrap_or(0.0)"),
    ("pw_got_blind", FR,
     "            got = !self.inner.borrow().buses[bus_id as usize].recv_queue.is_empty();",
     "            got = false;"),
    ("pw_nocmd_ok", FR,
     "if hold <= 0.0 || !cmd_pending {",
     "if hold <= 0.0 {"),
    ("pw_no_spend", FR,
     "            if !got && bs.held_since_cmd >= budget_full {\n                bs.cmd_pending = false;",
     "            if !got && bs.held_since_cmd >= budget_full {"),
    # --- transport datagram codec (the golden-pinned transport site) ---
    ("datagram_be_swap", TR,
     "        buf.push((w >> 8) as u8);\n        buf.push((w & 0xff) as u8);",
     "        buf.push((w & 0xff) as u8);\n        buf.push((w >> 8) as u8);"),
    ("iua_header_zero", TR,
     "    buf.push(iua);",
     "    buf.push(0);"),
]

# Survivors that are semantically real but unobservable through the golden
# transcript surface (decode-standard written proofs, #48 mandate).
PROOFS = {
    "pw_no_spend": (
        "cmd_pending's only reader is peer_wait's `!cmd_pending` gate, and "
        "stock clears cmd_pending exclusively where held_since_cmd >= "
        "budget_full (or budget <= 0). Removing the timeout-tail clear leaves "
        "cmd_pending=true only in states where the following peer_wait's "
        "budget check (budget_full - held_since_cmd <= 0) independently "
        "returns the same (false, 0) and re-clears cmd_pending; every other "
        "observable (queue drain side effects, held_since_cmd, "
        "last_peer_wall) executes identically. No golden scenario can reach "
        "cmd_pending=true with budget>0 except a fresh XmitCmd, which sets "
        "both together. Divergence is confined to an internal flag that is "
        "always re-synced before any print."),
}


def run_tests(target_dir):
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(["cargo", "test", "-j2", "-p", "yashuttle-bcenet", "--offline"],
                         cwd=REPO, env=env, stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)  # hang == killed; no orphan lock
        p.wait()
        return "TIMEOUT(hang)"


def run_one(name, f, old, new):
    path = os.path.join(SRC, f)
    s = open(path).read()
    open(path, "w").write(s.replace(old, new, 1))
    sc = tempfile.mkdtemp(prefix=f"bcenet-poison.{name}.", dir=SCRATCH)
    try:
        return run_tests(os.path.join(sc, "target"))
    finally:
        shutil.rmtree(sc, ignore_errors=True)
        shutil.rmtree(SRC); shutil.copytree(BACKUP, SRC)


BACKUP = LOG + ".srcbak"


def main():
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    # whole-table anchor pre-flight: each pattern exactly once before anything runs
    for name, f, old, new in MUTATIONS:
        c = open(os.path.join(SRC, f)).read().count(old)
        assert c == 1, f"{name}: anchor found {c}x in {f}"
    only = None
    if "--only" in sys.argv:
        only = set(sys.argv[sys.argv.index("--only") + 1].split(","))
    shutil.rmtree(BACKUP, ignore_errors=True)
    shutil.copytree(SRC, BACKUP)
    results = []
    try:
        if "--survivor-check" in sys.argv:
            # detection self-check: unmutated tree must be green (rc=0),
            # i.e. the harness's kill criterion (rc!=0) would flag a survivor.
            sc = tempfile.mkdtemp(prefix="bcenet-poison.check.", dir=SCRATCH)
            try:
                rc = run_tests(os.path.join(sc, "target"))
            finally:
                shutil.rmtree(sc, ignore_errors=True)
            print(f"[survivor-check] clean-tree rc={rc} (must be 0; rc==0 is what "
                  f"the sweep flags SURVIVED, so detection works)")
            return 0 if rc == 0 else 1
        for name, f, old, new in MUTATIONS:
            if only and name not in only:
                continue
            results.append((name, run_one(name, f, old, new)))
    finally:
        shutil.rmtree(BACKUP, ignore_errors=True)
    if only:
        for name, rc in results:
            print(f"[{name}] rc={rc}")
        return 0
    with open(LOG, "w") as fh:
        bad = proven = 0
        for name, rc in results:
            line = f"[{name}] rc={rc}"
            if rc == 0:
                if name in PROOFS:
                    line += "  PROVEN-unobservable (see NOTES.md poison section)"
                    proven += 1
                else:
                    line += "  SURVIVED-VISIBLE"
                    bad += 1
            print(line); fh.write(line + "\n")
        fh.write("DONE\n")
        print(f"{len(results) - bad - proven}/{len(results)} killed, "
              f"{proven} proven-unobservable, {bad} unproven survivors")
        return 1 if bad else 0

sys.exit(main())
