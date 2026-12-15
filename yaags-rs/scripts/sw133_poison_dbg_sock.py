#!/usr/bin/env python3
"""Mutation kills for increment-3 debugger + socket tiers.  RAGC #48 P0
rebuild per the models-io2 house template: the crate is copied to a
mkdtemp under SCRATCH_ROOT and mutated THERE — no fixed path+".bak"
cross-restore between concurrent runs, no hard-coded checkout path,
timeout+killpg, empty-selection exits 2, unique per-run log.
Each poison must make debugger_diff or socket_diff fail (KILL).
Usage: python3 sw133_poison_dbg_sock.py [name ...]"""
import os, shutil, signal, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
R = os.path.join(ROOT, "yaags-rs")
DBGR = f"{R}/src/debugger.rs"
SOCK = f"{R}/src/socket.rs"
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = f"{R}/logs/sw155_poison_yaags.{os.getpid()}.log"
TIMEOUT_S = 600

POISONS = [
    # (name, file, old, new, test)
    ("sock-parse-mask", SOCK,
     "if 0xc0 != (0xc0 & packet[1])", "if 0xc0 != (0xe0 & packet[1])", "socket_diff"),
    ("sock-data-shift", SOCK,
     "((packet[1] as i32 & 0o77) << 12)", "((packet[1] as i32 & 0o77) << 11)", "socket_diff"),
    ("sock-integ-scale", SOCK,
     "sign_extend_ags(data).wrapping_mul(4)", "sign_extend_ags(data).wrapping_mul(2)", "socket_diff"),
    ("sock-entr-test", SOCK,
     "if 0o4 == (data & 0o4004) {", "if 0o4 == (data & 0o4000) {", "socket_diff"),
    ("sock-wanted9", SOCK,
     "state.deda_buffer_wanted = 9;", "state.deda_buffer_wanted = 8;", "socket_diff"),
    ("sock-deda-mask", SOCK,
     "data & 0o3600_00", "data & 0o377777", "socket_diff"),
    ("sock-counter-scale", SOCK,
     "let j = IO_6002 + (typ - 0o11) as usize;\n                        let mut v = state.input_ports[j];\n                        v = v.wrapping_add(sign_extend_ags(data).wrapping_mul(0o100));",
     "let j = IO_6002 + (typ - 0o11) as usize;\n                        let mut v = state.input_ports[j];\n                        v = v.wrapping_add(sign_extend_ags(data).wrapping_mul(0o200));", "socket_diff"),
    ("sock-tlm-stopbit", SOCK,
     "state.input_ports[IO_2020] &= !0o200_000;", "state.input_ports[IO_2020] &= !0o100_000;", "socket_diff"),
    # KNOWN-EQUIVALENT: keeping vs discarding a signature-mismatch byte with
    # top bits set is unobservable through this interface — the sig filter
    # resyncs identically either way for every byte pattern the AGS codec
    # produces (type bytes always have top bits 0). Not poisoned.
    # KNOWN-EQUIVALENT: dbg-list-wrap (j = MAX-1 vs MAX-2 on ring underflow)
    # needs >50 backtraces to surface; unreachable in-session.
    ("sock-mask-shift", SOCK,
     "let mask = (data & 0o777) << 9;", "let mask = (data & 0o777) << 8;", "socket_diff"),
    ("dbg-pc-stop", DBGR,
     "stop |= state.program_counter == bp.address;",
     "stop |= state.program_counter + 1 == bp.address;", "debugger_diff"),
    ("dbg-dump-width", DBGR,
     "let _ = write!(out, \"\\t0{:06o}\", v);",
     "let _ = write!(out, \"\\t0{:05o}\", v);", "debugger_diff"),
    ("dbg-regress-count", DBGR,
     "self.num_backtraces -= n + 1;",
     "self.num_backtraces -= n;", "debugger_diff"),
    ("dbg-watch-msg", DBGR,
     "\"watched memory location 0{:o} changed from 0{:o} to 0{:o}.\",",
     "\"watched memory location 0{:o} changed from 0{:o} to 0{:o} \",", "debugger_diff"),
]

def run_test(dst, test):
    """cargo rc; 'TIMEOUT' after TIMEOUT_S with the whole group SIGKILLed."""
    env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"],
               CARGO_TARGET_DIR=os.path.join(os.path.dirname(dst), "target"),
               RUST_TEST_THREADS="1")
    p = subprocess.Popen(["cargo", "test", "--release", "-j2", "-p", "yaags-rs",
                          "--test", test], cwd=dst, env=env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT"


def poisoned(name, path, old, new, test, dst, log):
    spath = os.path.join(dst, os.path.relpath(path, R))  # scratch copy
    src = open(spath).read()
    if src.count(old) != 1:
        line = f"{name:24} SKIP (anchor count {src.count(old)})"
        print(line); log.write(line + "\n"); log.flush()
        return None
    try:
        open(spath, "w").write(src.replace(old, new))
        rc = run_test(dst, test)
    finally:
        open(spath, "w").write(src)  # belt-and-braces (scratch-local)
    killed = rc != 0  # a timeout/hang counts as caught (house convention)
    line = f"{name:24} {'KILLED' if killed else 'SURVIVED!!'} (rc={rc})"
    print(line); log.write(line + "\n"); log.flush()
    return killed


def main():
    sel = sys.argv[1:]
    todo = [p for p in POISONS if not sel or p[0] in sel]
    if not todo:
        print(f"selected 0 mutants (names {sel} match nothing)"); return 2
    sc = tempfile.mkdtemp(prefix="sw133-poison.", dir=SCRATCH)
    dst = os.path.join(sc, "yaags-rs")
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    try:
        shutil.copytree(R, dst,
                        ignore=shutil.ignore_patterns("target", ".git", "logs"))
        with open(LOG, "w") as log:
            for test in sorted({p[4] for p in todo}):  # baseline gate
                rc = run_test(dst, test)
                line = f"[baseline {test}] rc={rc}"
                print(line); log.write(line + "\n"); log.flush()
                if rc != 0:
                    log.write("baseline red; sweep aborted\n")
                    print("baseline red; sweep aborted"); return 2
            res = [poisoned(*p, dst, log) for p in todo]
            res = [r for r in res if r is not None]
            if not res:
                log.write("0 mutants ran (all skipped)\n"); return 2
            rep = f"{sum(res)}/{len(res)} killed"
            print(rep); log.write(rep + "\n")
            return 0 if all(res) else 1
    finally:
        shutil.rmtree(sc, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
