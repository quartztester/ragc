#!/usr/bin/env python3
"""Mutation (poison) sweep for yashuttle-ap101 (#48 row 13, batch sw-150).

Preamble-v2 rules: each mutant gets a UNIQUE mkdtemp scratch copy of the
crate (sequential, never concurrent), its OWN CARGO_TARGET_DIR inside that
scratch, cargo launched with start_new_session=True and killed by
os.killpg on timeout (a hang counts as KILLED). A mutant must turn the
goldens red (cargo rc != 0) or it is a SURVIVOR and this script exits 1.

Run from anywhere:  python3 oracle/poison.py [logfile]
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
LOG = sys.argv[1] if len(sys.argv) > 1 else os.path.join(CRATE, "logs", "sw150_poison.log")
RUN_TIMEOUT_S = 240
CARGO = shutil.which("cargo") or "cargo"

# (name, file, old, new) — old must occur EXACTLY ONCE in the file.
MUTANTS = [
    ("P01_anchor_now", "src/lib.rs",
     "self.iop_next_pass_us = start_us;",
     "self.iop_next_pass_us = m.elapsed_us();"),
    ("P02_cap_offby1", "src/lib.rs",
     "if n >= diag::IOP_MAX_PASSES_PER_INSTR {",
     "if n >= diag::IOP_MAX_PASSES_PER_INSTR + 1 {"),
    ("P03_per_instr_off", "src/lib.rs",
     "if self.diag.iop_per_instruction() {",
     "if false && self.diag.iop_per_instruction() {"),
    ("P18_reset_psw", "src/lib.rs",
     "m.set_psw(1, 0);",
     "m.set_psw(1, 1);"),
    ("P19_exec1_order", "src/lib.rs",
     "        self.diag.patch(m, err);\n        self.diag.poison(m, err);",
     "        self.diag.poison(m, err);\n        self.diag.patch(m, err);"),
    ("P04_unprot_fire", "src/diag.rs",
     "if *done || ranges.is_empty() || m.elapsed_us() < *at_us {",
     "if *done || ranges.is_empty() || m.elapsed_us() <= *at_us {"),
    ("P05_unprot_latch", "src/diag.rs",
     "*done = true;",
     "*done = false;"),
    ("P06_poison_secs", "src/diag.rs",
     "PoisonGroup { at_us: t * 1e6, done: false, ranges });",
     "PoisonGroup { at_us: t, done: false, ranges });"),
    ("P07_poison_cond", "src/diag.rs",
     "        for gi in 0..self.poison.len() {\n            let g = &mut self.poison[gi];\n            if g.done || m.elapsed_us() < g.at_us {",
     "        for gi in 0..self.poison.len() {\n            let g = &mut self.poison[gi];\n            if g.done || m.elapsed_us() <= g.at_us {"),
    ("P07b_patch_cond", "src/diag.rs",
     "        for g in self.patch.iter_mut() {\n            if g.done || m.elapsed_us() < g.at_us {",
     "        for g in self.patch.iter_mut() {\n            if g.done || m.elapsed_us() <= g.at_us {"),
    ("P08_poison_gidx", "src/diag.rs",
     "                gi,\n                n,",
     "                0,\n                n,"),
    ("P09_loadbin_odd", "src/diag.rs",
     "while k + 1 < len {",
     "while k < len {"),
    ("P20_pass_us_guard", "src/diag.rs",
     "if v > 0.0 {",
     "if v >= 0.0 {"),
    ("P10_snapshot_cond", "src/diag.rs",
     "if s.next >= s.times.len() || m.elapsed_us() < s.times[s.next] * 1e6 {",
     "if s.next >= s.times.len() || m.elapsed_us() <= s.times[s.next] * 1e6 {"),
    ("P12_snapshot_next", "src/diag.rs",
     "s.next += 1; // C increments regardless of fopen success",
     "s.next = s.times.len();"),
    ("P13_tracewin_prec", "src/diag.rs",
     'let _ = writeln!(f, "{:.6} {:05x}", t, m.nia());',
     'let _ = writeln!(f, "{:.5} {:05x}", t, m.nia());'),
    ("P14_trig_count", "src/diag.rs",
     "if c <= 0 {",
     "if c < 0 {"),
    ("P15_pc_sort", "src/diag.rs",
     "while j > 0 && p.entries[j - 1].addr > p.entries[j].addr {",
     "while j > 0 && false {"),
    ("P16_pc_bin", "src/diag.rs",
     "p.entries[mid].bin[(t as i64 - p.bin_lo) as usize] += 1;",
     "p.entries[mid].bin[(t as i64 - p.bin_lo + 1) as usize] += 1;"),
    ("P17_nia_eq", "src/diag.rs",
     "if nia as i64 != probe_addr {",
     "if nia as i64 == probe_addr {"),
    ("P11_g_threshold", "src/cfmt.rs",
     "if (-4..=5).contains(&y) {",
     "if (-3..=5).contains(&y) {"),
]


def run_cargo_test(dst, logfile):
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = os.path.join(dst, "target")  # own target dir
    env["RUST_TEST_THREADS"] = "1"
    with open(logfile, "ab") as lf:
        p = subprocess.Popen(
            [CARGO, "test", "-q", "-j2"],
            cwd=dst, env=env, stdout=lf, stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        try:
            return p.wait(timeout=RUN_TIMEOUT_S)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.wait()
            return "TIMEOUT-KILLED"


def scratch_copy(logfile):
    scratch = tempfile.mkdtemp(prefix="yashuttle-ap101-poison-")
    dst = os.path.join(scratch, "crate")
    shutil.copytree(
        CRATE, dst,
        ignore=shutil.ignore_patterns("target", ".git", "probe"),
    )
    return scratch, dst


def main():
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    with open(LOG, "w") as lf:
        lf.write("yashuttle-ap101 poison sweep (mkdtemp scratch per mutant,"
                 " own CARGO_TARGET_DIR, killpg on timeout)\n")

    # baseline: unmutated scratch copy MUST pass
    scratch, dst = scratch_copy(LOG)
    rc = run_cargo_test(dst, LOG)
    shutil.rmtree(scratch, ignore_errors=True)
    line = "[baseline] rc=%s %s" % (rc, "OK" if rc == 0 else "BROKEN")
    print(line, flush=True)
    with open(LOG, "a") as lf:
        lf.write(line + "\n")
    if rc != 0:
        print("baseline failed; aborting sweep")
        return 2

    fail = 0
    for name, rel, old, new in MUTANTS:
        scratch, dst = scratch_copy(LOG)
        path = os.path.join(dst, rel)
        src = open(path).read()
        n = src.count(old)
        if n != 1:
            line = "[%s] MISS (pattern count %d)" % (name, n)
            fail = 1
        else:
            open(path, "w").write(src.replace(old, new, 1))
            rc = run_cargo_test(dst, LOG)
            verdict = "KILLED" if rc != 0 else "SURVIVED"
            if rc == 0:
                fail = 1
            line = "[%s] rc=%s %s" % (name, rc, verdict)
        shutil.rmtree(scratch, ignore_errors=True)
        print(line, flush=True)
        with open(LOG, "a") as lf:
            lf.write(line + "\n")

    with open(LOG) as lf:
        text = lf.read()  # one read only: second read() on same handle returned "" so survived was always 0
        killed = text.count("KILLED")
        survived = text.count("SURVIVED")
    summary = "poison: %d killed, %d survived" % (killed, survived)
    print(summary, flush=True)
    with open(LOG, "a") as lf:
        lf.write(summary + "\n")
    return fail


if __name__ == "__main__":
    sys.exit(main())
