#!/usr/bin/env python3
"""Poison matrix for yashuttle-models-mem (ragc #48 row 13, batch sw-150).

Each mutant is a unique-anchor source edit applied to a scratch COPY of the
crate (unique mkdtemp, its own CARGO_TARGET_DIR, detached from the repo
workspace by an appended [workspace] stanza).  A mutant is KILLED when
`cargo test` exits 101 (some golden byte-diff notices).  Sequential; a
timeout kills the whole process group and counts as a kill attempt failure
unless the run already went red.  Anchor-miss is a harness bug, not a kill.

    python3 scripts/poison.py            # full matrix
    python3 scripts/poison.py mtu-word-us # one mutant
"""
import os, shutil, subprocess, sys, tempfile, time

CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw150_poison.log")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()

# (name, relpath, old, new, count)  -- count = expected anchor occurrences
MUTANTS = [
    # ---- mtumodel port ----
    ("mtu-word-us", "src/mtu.rs",
     "const MTU_BUS_WORD_US_DEFAULT: f64 = 33.0;",
     "const MTU_BUS_WORD_US_DEFAULT: f64 = 34.0;", 1),
    ("mtu-bite-reply", "src/mtu.rs",
     "= [0x3200, 0x0000, 0xCE00, 0x0000];",
     "= [0x3201, 0x0000, 0xCE00, 0x0000];", 1),
    ("mtu-listening-us", "src/mtu.rs",
     "const MTU_LISTENING_US: f64 = 1000.0;",
     "const MTU_LISTENING_US: f64 = 5000.0;", 1),
    ("mtu-echo-margin", "src/mtu.rs",
     "const MTU_ECHO_MARGIN_US: f64 = 200.0;",
     "const MTU_ECHO_MARGIN_US: f64 = 0.0;", 1),
    ("mtu-echo-syncbit-recv", "src/mtu.rs",
     "out.recv_word = self.echo_cmd[b] | CMD_SYNC;",
     "out.recv_word = self.echo_cmd[b];", 1),
    ("mtu-echo-syncbit-carry", "src/mtu.rs",
     "self.carry[b][r][n] = self.echo_cmd[b] | CMD_SYNC;",
     "self.carry[b][r][n] = self.echo_cmd[b];", 1),
    ("mtu-report-counters-swap", "src/mtu.rs",
     '"mtu: {{\\"commands\\":{},\\"timeReads\\":{},',
     '"mtu: {{\\"timeReads\\":{},\\"commands\\":{},', 1),
    ("mtu-census-iua", "src/mtu.rs",
     "if iua == 10 || iua == 12 {",
     "if iua == 10 || iua == 13 {", 1),
    ("mtu-carry-max", "src/mtu.rs",
     "const MTU_CARRY_MAX: usize = 2 * FF_REPLY_MAX + 8;",
     "const MTU_CARRY_MAX: usize = FF_REPLY_MAX + 8;", 1),
    ("mtu-sync-first-bus", "src/mtu.rs",
     "const MTU_SYNC_FIRST: i32 = 12;",
     "const MTU_SYNC_FIRST: i32 = 14;", 1),
    # ---- mmumodel port ----
    ("mmu-bof-bit", "src/mmu.rs", "w |= 0x0010;", "w |= 0x0020;", 1),
    ("mmu-position-gap", "src/mmu.rs",
     "let subfile = end_subfile + 1;",
     "let subfile = end_subfile;", 1),
    ("mmu-inval-cmd-bit", "src/mmu.rs",
     "const STAT_A_INVALID_COMMAND: u16 = 0x0800;",
     "const STAT_A_INVALID_COMMAND: u16 = 0x0400;", 1),
    ("mmu-read-latency", "src/mmu.rs",
     "let mut v: u32 = 31;", "let mut v: u32 = 30;", 1),
    ("mmu-block-gap", "src/mmu.rs",
     "let mut v: i64 = 256;", "let mut v: i64 = 255;", 1),
    ("mmu-volume-magic", "src/mmu.rs",
     '&data[0..8] != b"MMUVOL01"', '&data[0..8] != b"MMUVOL02"', 1),
    ("mmu-bite-latch-clear", "src/mmu.rs",
     "                self.status_a = 0;", "                self.status_a |= 0;", 1),
    ("mmu-transfer-count-off", "src/mmu.rs", "}) + 1;", "});", 1),
    # ---- driver (transcript) ----
    ("driver-sync-mask", "src/driver.rs",
     "if o.recv_word & 0x8000_0000 != 0 {", "if o.recv_word & 0x4000_0000 != 0 {", 2),
    ("driver-recv-width", "src/driver.rs",
     '"RECV {} {:08x}\\n"', '"RECV {} {:06x}\\n"', 2),
]

def run(cmd, cwd, env, timeout):
    p = subprocess.Popen(cmd, cwd=cwd, env=env,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         start_new_session=True)
    t0 = time.time()
    try:
        out, _ = p.communicate(timeout=timeout)
        return p.returncode, out
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), 9)
        try:
            p.communicate(timeout=30)
        except Exception:
            pass
        return None, b"TIMEOUT-killed"

def main():
    want = set(sys.argv[1:])
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    log = open(LOG, "a", buffering=1)
    scratch = tempfile.mkdtemp(prefix="sw150-poison.", dir=SCRATCH)
    try:
        main_body(scratch, want, log)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)  # even on baseline-fail exit(2)

def main_body(scratch, want, log):
    dst = os.path.join(scratch, "crate")
    shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target"))
    # detach from the repo workspace (never committed to the real Cargo.toml)
    with open(os.path.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, "target"),
               # warm; shared by this run's strictly-sequential mutants only
               RUST_TEST_THREADS="1")
    kills, survivors, errors = 0, [], []
    sel = [m for m in MUTANTS if not want or m[0] in want]
    # baseline warm-up build (not a mutant)
    rc, out = run(["cargo", "test", "-q", "-j2"], dst, env, 900)
    if rc != 0:
        log.write("BASELINE FAILED rc=%s\n%s\n" % (rc, out.decode("utf-8", "replace")))
        print("BASELINE FAILED — fixtures/goldens red before any mutation")
        sys.exit(2)
    for name, rel, old, new, count in sel:
        path = os.path.join(dst, rel)
        src = open(path).read()
        n = src.count(old)
        if n != count:
            errors.append("%s: ANCHOR-MISS (%d != %d)" % (name, n, count))
            print("ANCHOR-MISS %s" % name)
            continue
        open(path, "w").write(src.replace(old, new))
        rc, out = run(["cargo", "test", "-q", "-j2"], dst, env, 600)
        if rc == 101:
            kills += 1
            print("kill %s" % name)
        elif rc is None:
            errors.append("%s: TIMEOUT (killed, inconclusive)" % name)
            print("TIMEOUT %s" % name)
        else:
            survivors.append(name)
            print("SURVIVED %s (rc=%s)" % (name, rc))
        log.write("%s rc=%s\n%s\n" % (name, rc, out.decode("utf-8", "replace")))
        open(path, "w").write(src)          # restore; target dir stays warm
    total = len(sel)
    print("kills %d/%d; SURVIVORS: %s; ERRORS: %s"
          % (kills, total, survivors or "none", errors or "none"))
    log.write("kills %d/%d survivors=%s errors=%s\n"
              % (kills, total, survivors, errors))
    sys.exit(1 if survivors or errors else 0)

main()
