#!/usr/bin/env python3
"""Poison matrix for yashuttle-halucp (fleet precedent: scripts/sw142_poison.py).
Each mutation must turn `cargo test` red (rc=101).

Concurrency-safe by construction: one UNIQUE scratch dir per invocation
(tempfile.mkdtemp), one CARGO_TARGET_DIR shared only across that run's
mutants, mutants run strictly sequentially with -j2, scratch removed
only after the whole matrix finished. Run AFTER any cargo test has
finished — never concurrently.
"""
import os, shutil, subprocess, sys, tempfile

MUTS = [
    ("sep-width",      "src/halucp.rs",  "format_num_blanks: 5,", "format_num_blanks: 4,"),
    ("iout-width",     "src/halucp.rs",  "let mut out = vec![b' '; 11 - digits.len()];", "let mut out = vec![b' '; 12 - digits.len()];"),
    ("eout-expo-pad",  "src/halucp.rs",  'out.extend_from_slice(format!("{:02}", abs_exp).as_bytes());', 'out.extend_from_slice(format!("{:03}", abs_exp).as_bytes());'),
    ("page-break-cmp", "src/halucp.rs",  "self.line_number[ch] > self.lines_per_page", "self.line_number[ch] >= self.lines_per_page"),
    ("column-offby1",  "src/halucp.rs",  "self.column[ch] = param;", "self.column[ch] = param + 1;"),
    ("read-tab-rel",   "src/halucp.rs",  "let mut new_col = base + param;", "let mut new_col = base + param + 1;"),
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

def main():
    src = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    scratch = tempfile.mkdtemp(prefix="halucp-poison-")
    dst = os.path.join(scratch, "crate")
    shutil.copytree(src, dst)
    with open(os.path.join(dst, "Cargo.toml"), "a") as f:
        f.write("\n[workspace]\n")
    target = os.path.join(scratch, "target")  # shared by this run's mutants only
    env = {**os.environ,
           "PATH": os.path.expanduser("~/.cargo/bin:") + os.environ["PATH"],
           "CARGO_TARGET_DIR": target}
    log = os.path.expanduser("~/.hermes/cache/scratch/logs")
    os.makedirs(log, exist_ok=True)
    results = []
    try:
        with open(os.path.join(log, "sw149_poison.log"), "w") as lg:
            for name, rel, old, new in MUTS:
                p = os.path.join(dst, rel)
                s = open(p).read()
                if old not in s:
                    line = f"[{name}] ANCHOR-MISS"
                else:
                    open(p, "w").write(s.replace(old, new, 1))
                    rc = subprocess.run(["cargo", "test", "-q", "-j2"], cwd=dst,
                                        capture_output=True, text=True, env=env).returncode
                    line = f"[{name}] rc={rc} (test)"
                    open(p, "w").write(s)  # restore source; target dir stays warm
                results.append(line)
                lg.write(line + "\n"); lg.flush(); print(line, flush=True)
            lg.write("DONE\n")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    bad = [r for r in results if "rc=101" not in r]
    print(f"kills {len(results)-len(bad)}/{len(results)}; SURVIVORS/ERRORS:", bad if bad else "none")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main())
