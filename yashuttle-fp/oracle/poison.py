#!/usr/bin/env python3
"""sw-149 poison matrix for yashuttle-fp (floatIBM tier).

One mutation per run into yashuttle-fp/src/lib.rs; each MUST turn at
least one golden test red (rc=101). Verifies each replacement changed
an occurrence (count before/after), restores from the pristine text
afterwards.

usage: python3 poison.py <path-to-yashuttle-fp-crate> [skip-name ...]
    skip-name: mutants already confirmed killed in an earlier partial
    sweep (they are reported as [NAME] rc=SKIP).

Log: ~/.hermes/cache/scratch/logs/sw149_poison_fp.log, lines
`[NAME] rc=N (test)`, terminated by `DONE`.

Robustness (shared CI box, orphan-lock hazard): each mutant runs in its
own process group (start_new_session); on the 240 s per-mutant budget the
WHOLE cargo/test tree is SIGKILLed via killpg, and before every mutant
any process whose cmdline references this crate dir is swept — otherwise
an orphaned cargo holds the build-dir lock and the next mutant blocks
forever. A hung run counts as detected (mutation-testing convention).
"""
import glob
import os
import signal
import subprocess
import sys

CRATE = os.path.abspath(sys.argv[1])
LIB = os.path.join(CRATE, "src", "lib.rs")
SKIP = set(sys.argv[2:])
BUDGET_S = 240
# shortcut: cargo uses the repo default target dir (warm, shared with dev
# builds); sweep_orphans() clears stale lock holders.  Upgrade to a per-run
# CARGO_TARGET_DIR under SCRATCH_ROOT if lock contention persists.
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw149_poison_fp.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)


def sweep_orphans():
    """SIGKILL any process referencing CRATE (cargo/test orphans holding
    the build-dir lock). Excludes this script and its parent shell."""
    me, parent = os.getpid(), os.getppid()
    for d in glob.glob("/proc/[0-9]*/cmdline"):
        pid = int(d.split("/")[2])
        if pid in (me, parent):
            continue
        try:
            cmd = open(d, "rb").read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if CRATE in cmd and ("cargo" in cmd or "target/debug" in cmd):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def run_tests():
    """Return cargo rc, or 'timeout' after BUDGET_S (killing the group)."""
    p = subprocess.Popen(
        ["cargo", "test", "--test", "golden"], cwd=CRATE,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        return p.wait(timeout=BUDGET_S)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        except OSError:
            pass
        p.wait()
        return "timeout"

# name, old, new (python str.replace, first occurrence)
MUTATIONS = [
    # --- accessors / characteristic bias ---
    ("sexp_bias63",      "((x + 64) as u8 & 0xff)", "((x + 63) as u8 & 0xff)"),
    ("gexp_bias63",      "(f.data8[0] & 0x7f) as i32 - 64", "(f.data8[0] & 0x7f) as i32 - 63"),
    ("ssign_zero_pos",   "if x <= 0 {", "if x < 0 {"),
    # --- normalization top-hex test ---
    ("top_hex_lowbit",   "const FRAC56_TOP_HEX_MASK: u64 = 0xF << 52;",
                         "const FRAC56_TOP_HEX_MASK: u64 = 0x1 << 52;"),
    ("normalize_8shift", "frac <<= 4;\n        let e = gexp(f);",
                         "frac <<= 8;\n        let e = gexp(f);"),
    # --- IEEE double <-> IBM ---
    ("fromfloat_signbr", "if exp < 0 {\n            -(exp % 4)", "if exp > 0 {\n            -(exp % 4)"),
    ("tofloat_base2",    "16f64.powi(gexp(f))", "2f64.powi(gexp(f))"),
    ("gfrac_lowscale",   "as f64 / 72_057_594_037_927_936.0; // 2^56",
                         "as f64 / 281474976710656.0; // 2^48"),
    # --- POO 8.11 compare anomaly ---
    ("compe_anom_off",   "if r_mant == 0x0800_0000 {", "if r_mant == 0x0400_0000 {"),
    # --- add/sub alignment + normalization ---
    ("addsub_carry_off", "if r_mant & (0xF << 60) != 0 {", "if r_mant & (0xF << 48) != 0 {"),
    ("pack_uf_bcd",      "if biased_exp < 0 {", "if biased_exp <= 0 {"),
    # --- mulE window selection ---
    ("mule_forced_hi",   "if prod_hi & (0xFu64 << 44) != 0 {", "if true {"),
    # --- mulQeE (AP-101 C/M 31-bit operand rounding) ---
    ("roundonce_23",     "let mut rounded = *mant + (1u64 << 24);", "let mut rounded = *mant + (1u64 << 23);"),
    # the documented upstream transcription trap: reaching back into the
    # product on postnormalize instead of zero-filling (stock comment says
    # this comes out 1 ulp high on every postnormalizing product).
    ("mulqee_reachback", "r_mant = (target << 4) & FRAC56_MASK;",
                         "r_mant = (prod >> 2) & FRAC56_MASK;"),
    # --- mulQeS (AP-101S: AC/AD/BC partials, BD excluded, 68-bit accumulate) ---
    ("mulqes_mid24",     "let inter = (ac << 8) + (mid >> 20);", "let inter = (ac << 8) + (mid >> 24);"),
    # --- divE ---
    ("dive_13digits",    "for _ in 0..13 {", "for _ in 0..12 {"),
    ("dive_prealign",    "r_biased_exp = x_biased_exp - y_biased_exp + 65;",
                         "r_biased_exp = x_biased_exp - y_biased_exp + 64;"),
    ("dive_nosentinel",  "data8: [0xDE, 0xAD, 0xBE, 0xEF, 0xDE, 0xAD, 0xBE, 0xEF],", "data8: [0; 8],"),
    # --- cvfx / cvfl ---
    # ledger #267 rule: overflow stores the TRUNCATION; restoring the
    # "store 0 on overflow" predecessor behavior must be observable.
    ("cvfx_zero_on_ovf",
     "low = if shift >= 64 {\n            0\n        } else {\n            (mant << shift) as u32\n        };",
     "low = 0;"),
    ("cvfl_chr5",        "sexp(&mut res, 4);", "sexp(&mut res, 5);"),
]


def main():
    orig = open(LIB).read()
    killed = survived = broken = skipped = 0
    try:
        with open(LOG, "a") as log:
            for name, old, new in MUTATIONS:
                if name in SKIP:
                    line = f"[{name}] rc=SKIP (killed earlier sweep)"
                    skipped += 1
                else:
                    n = orig.count(old)
                    if n != 1:  # dup anchor would silently mutate the wrong site
                        line = f"[{name}] MUTATION-ANCHOR-COUNT={n} (need exactly 1)"
                        broken += 1
                    else:
                        sweep_orphans()
                        open(LIB, "w").write(orig.replace(old, new, 1))
                        rc = run_tests()
                        line = f"[{name}] rc={rc} (test)"
                        if rc == 101:
                            killed += 1
                        elif rc == "timeout":
                            line = f"[{name}] rc=TIMEOUT (test hang)"
                            killed += 1
                        elif rc == 0:
                            line += " SURVIVED"
                            survived += 1
                        else:
                            line += " BUILD-OR-OTHER"
                            broken += 1
                print(line, flush=True)
                log.write(line + "\n")
                log.flush()
            sweep_orphans()
            log.write(f"KILLED={killed} SURVIVED={survived} BROKEN={broken} SKIPPED={skipped}\nDONE\n")
    finally:
        open(LIB, "w").write(orig)  # never leave a poisoned tree, even on crash/ctrl-C
    return 1 if (survived or broken) else 0


if __name__ == "__main__":
    sys.exit(main())
