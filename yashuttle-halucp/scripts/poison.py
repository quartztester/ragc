#!/usr/bin/env python3
"""Poison matrix for yashuttle-halucp (fleet precedent: scripts/sw142_poison.py).
Each mutation must turn `cargo test` red (rc=101).

Concurrency-safe by construction: one UNIQUE scratch dir per invocation
(tempfile.mkdtemp under SCRATCH_ROOT), one warm CARGO_TARGET_DIR shared
only across that run's mutants, mutants run strictly sequentially with
-j2, scratch removed only after the whole matrix finished. Each cargo
run gets its own process group (start_new_session) and is killpg'd on
timeout so an orphan cargo can never hold the build lock; timeout
counts as a kill. Run AFTER any cargo test has finished — never
concurrently.

usage: python3 poison.py [name ...]   # optional: run a named subset
"""
import os, shutil, signal, subprocess, sys, tempfile

SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
BUDGET_S = 900

MUTS = [
    ("sep-width",      "src/halucp.rs",  "format_num_blanks: 5,", "format_num_blanks: 4,"),
    ("iout-width",     "src/halucp.rs",  "let mut out = vec![b' '; 11 - digits.len()];", "let mut out = vec![b' '; 12 - digits.len()];"),
    ("eout-expo-pad",  "src/halucp.rs",  'out.extend_from_slice(format!("{:02}", abs_exp).as_bytes());', 'out.extend_from_slice(format!("{:03}", abs_exp).as_bytes());'),
    ("page-break-cmp", "src/halucp.rs",  "self.line_number[ch] > self.lines_per_page", "self.line_number[ch] >= self.lines_per_page"),
    ("column-offby1",  "src/halucp.rs",  "self.column[ch] = param;", "self.column[ch] = param + 1;"),
    # anchor pinned with the preceding branch: the bare "let mut new_col
    # = base + param;" line occurs twice (TAB-rel has two branches)
    ("read-tab-rel",   "src/halucp.rs",  "self.input_column as i32\n                    };\n                    let mut new_col = base + param;",
                                           "self.input_column as i32\n                    };\n                    let mut new_col = base + param + 1;"),
    ("skip0-reset",    "src/halucp.rs",  "for _ in 0..param {", "for _ in 0..param.max(1) {"),
    ("line-wrap-delta","src/halucp.rs",  "delta = (self.lines_per_page - cur_line) + param;", "delta = self.lines_per_page + param;"),
    ("semicolon-gate", "src/halucp.rs",  "if c == b';' {", "if false {"),
    ("grp4-table-gate","src/halucp.rs",  "if err_group != 4 {", "if false {"),
    ("fibm-ssign",     "src/floatibm.rs", "if x <= 0", "if x > 0"),
    ("fibm-exp-mod",   "src/floatibm.rs", "let addl_bits = if exp % 4 != 0 {", "let addl_bits = if exp % 2 != 0 {"),
    ("mem16-mask",     "src/cpu.rs",     "addr & 0x7_ffff", "addr & 0xf_ffff"),
    ("psw-wait-bit",   "src/cpu.rs",     "(self.psw2 >> 17) & 1 == 1", "(self.psw2 >> 16) & 1 == 1"),
    ("ebcdic-swap",    "src/ebcdic.rs",  "199,  200,", "200,  199,"),
    ("status-oneshot", "src/gpcops.rs",  "h.send_error_pending = false;", "/*poisoned*/"),
    ("status-order",   "src/gpcops.rs",  "if h.svc_trapped", "if false && h.svc_trapped"),
]

def cargo_test(dst, env):
    """cargo rc, or 'TIMEOUT' after BUDGET_S (whole group SIGKILLed —
    an orphan cargo must never survive holding the build lock)."""
    p = subprocess.Popen(["cargo", "test", "-q", "-j2"], cwd=dst,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         env=env, start_new_session=True)
    try:
        return p.wait(BUDGET_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return "TIMEOUT"

def main():
    only = set(sys.argv[1:])  # optional: run a named subset (resume support)
    src = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    scratch = tempfile.mkdtemp(prefix="halucp-poison-", dir=SCRATCH)
    dst = os.path.join(scratch, "crate")
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target"))
    with open(os.path.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")
    target = os.path.join(scratch, "target")  # warm; shared by this run's sequential mutants only
    env = {**os.environ,
           "PATH": os.path.expanduser("~/.cargo/bin:") + os.environ["PATH"],
           "CARGO_TARGET_DIR": target,
           "RUST_TEST_THREADS": "1"}
    log = os.path.expanduser("~/.hermes/cache/scratch/logs")
    os.makedirs(log, exist_ok=True)
    results = []
    try:
        with open(os.path.join(log, "sw149_poison.log"), "w") as lg:
            for name, rel, old, new in MUTS:
                if only and name not in only:
                    continue
                p = os.path.join(dst, rel)
                s = open(p).read()
                if s.count(old) != 1:  # blind first-hit replace could pick the wrong site
                    line = f"[{name}] ANCHOR-NOT-UNIQUE ({s.count(old)} hits)"
                else:
                    open(p, "w").write(s.replace(old, new, 1))
                    rc = cargo_test(dst, env)
                    line = f"[{name}] rc={rc} (test)"
                    open(p, "w").write(s)  # restore source; target dir stays warm
                results.append(line)
                lg.write(line + "\n"); lg.flush(); print(line, flush=True)
            lg.write("DONE\n")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    bad = [r for r in results if "rc=101" not in r and "rc=TIMEOUT" not in r]  # timeout = hang detected = kill
    print(f"kills {len(results)-len(bad)}/{len(results)}; SURVIVORS/ERRORS:", bad if bad else "none")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())
