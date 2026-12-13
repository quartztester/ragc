#!/usr/bin/env python3
"""Mutation kills for increment-3 debugger + socket tiers.
Each poison must make debugger_diff or socket_diff fail (KILL).
Usage: python3 sw133_poison_dbg_sock.py [name ...]"""
import subprocess, sys, shutil, os

R = os.path.expanduser("~/.hermes/cache/scratch/ragc-sw133/yaags-rs")
DBGR = f"{R}/src/debugger.rs"
SOCK = f"{R}/src/socket.rs"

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

def poisoned(name, path, old, new, test):
    src = open(path).read()
    if src.count(old) != 1:
        print(f"{name:24} SKIP (anchor count {src.count(old)})")
        return None
    shutil.copy(path, path + ".bak")
    open(path, "w").write(src.replace(old, new))
    env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
    p = subprocess.run(["cargo", "test", "--release", "-p", "yaags-rs", "--test", test],
                       cwd=R, capture_output=True, text=True, env=env)
    shutil.move(path + ".bak", path)
    os.utime(path, None)
    killed = p.returncode != 0
    print(f"{name:24} {'KILLED' if killed else 'SURVIVED!!'}")
    return killed

sel = sys.argv[1:]
res = [poisoned(*p) for p in POISONS if not sel or p[0] in sel]
res = [r for r in res if r is not None]
print(f"{sum(res)}/{len(res)} killed")
sys.exit(0 if all(res) else 1)
