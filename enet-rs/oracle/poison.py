#!/usr/bin/env python3
"""Poison matrix for enet-rs (sw-141 matrix; RAGC #48 P0 rebuild of
oracle/poison.sh, same mutants, per the models-io2 house template):
scratch-copy isolation — the crate is copied to a mkdtemp under
SCRATCH_ROOT and every mutant is written THERE; the live checkout is
never touched (was: in-place mutate + `git checkout --` restore that
silently eats uncommitted work).  Timeout+killpg per mutant (the shell
had none); a hang counts as KILLED (house convention).  Exit nonzero on
any survivor (was: always exit 0).  Baseline gate + len(selected)>0
guard: a sweep that tested nothing is an error, never success (exit 2).
Unique per-run log <crate>/logs/sw155_poison_enet.<pid>.log (was: fixed
shared ~/.hermes/cache/scratch/logs/sw141_poison.log).

usage: python3 oracle/poison.py [name-substring]
Log: `[NAME] rc=N (first-failing-test)` lines, summary, DONE.
"""
import os, re, shutil, signal, subprocess, sys, tempfile

CRATE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # enet-rs/
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.path.join(CRATE, "logs", f"sw155_poison_enet.{os.getpid()}.log")
TIMEOUT_S = 600

# (name, file, old, new) — old must occur EXACTLY ONCE (pre-flight below).
MUTANTS = [
    ("CRC_INIT", "src/crc.rs",
     "let mut crc: u32 = 0xFFFF_FFFF;", "let mut crc: u32 = 0;"),
    ("CRC_NOFINAL", "src/crc.rs",
     "    (!crc).to_be_bytes()", "    (crc).to_be_bytes()"),
    ("CRC_POLY", "src/crc.rs", "0x04c1_1db7", "0x04c1_1db8"),
    ("CRC_SHIFT", "src/crc.rs", "(crc >> 8)", "(crc >> 4)"),
    ("CODEC_DELTA", "src/codec.rs",
     "CONTEXT_SYMBOL_DELTA: u16 = 3", "CONTEXT_SYMBOL_DELTA: u16 = 4"),
    ("CODEC_SUBDELTA", "src/codec.rs",
     "SUBCONTEXT_SYMBOL_DELTA: u16 = 2", "SUBCONTEXT_SYMBOL_DELTA: u16 = 3"),
    ("WIRE_SIZE12", "src/wire.rs",
     "    24, // send unreliable fragment", "    8, // send unreliable fragment"),
    ("WIRE_FLAGCOMP", "src/wire.rs",
     "HEADER_FLAG_COMPRESSED: u16 = 1 << 14", "HEADER_FLAG_COMPRESSED: u16 = 1 << 13"),
    ("PEER_WINDOWDROP", "src/peer.rs",
     "reliable_window >= current_window + PEER_FREE_RELIABLE_WINDOWS - 1",
     "reliable_window >= current_window + PEER_FREE_RELIABLE_WINDOWS + 1"),
    ("PEER_ACKTOT", "src/peer.rs",
     "self.outgoing_data_total.wrapping_add(8)",
     "self.outgoing_data_total.wrapping_add(9)"),
    ("PROTO_WRAP", "src/protocol.rs",
     "(received_sent & 0x8000) > (st & 0x8000)",
     "(received_sent & 0x8000) >= (st & 0x8000)"),
    ("PROTO_HDRSZ", "src/protocol.rs", "header_size += 4;", "header_size += 8;"),
    ("PROTO_IDT", "src/protocol.rs",
     "pe.incoming_data_total.wrapping_add(total_len as u32)",
     "pe.incoming_data_total.wrapping_add(0)"),
    ("PROTO_VERIFCMD", "src/protocol.rs",
     "command: 3 | COMMAND_FLAG_ACKNOWLEDGE", "command: 3"),
]


def run_tests(crate_dir, target_dir, out_path):
    """(rc_or_'TIMEOUT', captured output). SIGKILLs the whole process
    group on timeout so no orphan cargo holds the scratch lock."""
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    with open(out_path, "wb") as of:
        p = subprocess.Popen(["cargo", "test", "--release", "-j2"],
                             cwd=crate_dir, env=env, stdout=of,
                             stderr=subprocess.STDOUT, start_new_session=True)
        try:
            rc = p.wait(timeout=TIMEOUT_S)
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            p.wait()
            return "TIMEOUT", open(out_path, errors="replace").read()
    return rc, open(out_path, errors="replace").read()


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    sel = [m for m in MUTANTS if not filt or filt in m[0]]
    if not sel:
        print(f"filter '{filt}' selected 0 mutants"); return 2
    sc = tempfile.mkdtemp(prefix="enet-poison.", dir=SCRATCH)
    dst = os.path.join(sc, "enet-rs")
    out_path = os.path.join(sc, "cargo-out.txt")
    tgt = os.path.join(sc, "target")
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    with open(LOG, "w") as log:
        try:
            shutil.copytree(CRATE, dst,
                            ignore=shutil.ignore_patterns("target", ".git", "logs"))
            # whole-table anchor pre-flight on the scratch bytes actually built
            for name, f, old, _new in sel:
                c = open(os.path.join(dst, f)).read().count(old)
                assert c == 1, f"{name}: anchor found {c}x in {f}"
            # baseline gate: unmutated scratch copy must be green
            rc, _ = run_tests(dst, tgt, out_path)
            line = f"[baseline] rc={rc}"
            print(line); log.write(line + "\n"); log.flush()
            if rc != 0:
                log.write("baseline red; sweep aborted\n"); return 2
            fail = 0
            for name, f, old, new in sel:
                path = os.path.join(dst, f)
                s = open(path).read()
                try:
                    open(path, "w").write(s.replace(old, new, 1))
                    rc, out = run_tests(dst, tgt, out_path)
                finally:
                    open(path, "w").write(s)  # belt-and-braces (scratch-local)
                first = re.search(r"^test (\S+) \.\.\. FAILED", out, re.MULTILINE)
                tag = first.group(1) if first else ""
                if rc == 0:
                    line = f"[{name}] rc=0 {tag} SURVIVED"; fail = 1
                elif rc == "TIMEOUT":
                    line = f"[{name}] rc=TIMEOUT(killpg) KILLED"
                else:
                    line = f"[{name}] rc={rc} {tag} KILLED".rstrip()
                print(line); log.write(line + "\n"); log.flush()
            log.write(f"DONE fail={fail}\n")
            return fail
        finally:
            shutil.rmtree(sc, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
