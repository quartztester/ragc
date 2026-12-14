#!/usr/bin/env python3
"""Mutation matrix for yashuttle-halmat-math (preamble v2b shape).

Each mutant is one literal-token edit to the Rust port; KILLED if any
golden test (tests/golden.rs probe-tier or tests/hal_replay.rs HAL-tier)
diverges or the build fails. Every mutant runs in a unique mkdtemp COPY
of the crate with its own CARGO_TARGET_DIR, in its own session
(start_new_session), and a timeout SIGKILLs the whole process group
(killpg) — a killed-by-timeout mutant counts as killed. Sequential.

Run from anywhere:  python3 oracle/poison.py [name-substring]
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent

# Mutants provably indistinguishable from stock by exhaustive-domain
# sweeps of the STOCK C (oracle/sweep/run_sweeps.sh, raw-word outputs,
# numbers in NOTES.md). Surviving these is EXPECTED (proof attached),
# not a gate failure; if they ever get killed that is fine too.
EXPECTED_SURVIVORS = {
    "exp_log2e":      "402,400 sweep inputs ULP-exact equal (NOTES)",
    "log_limit":      "580,027 sweep inputs ULP-exact equal (NOTES)",
    "fovpi_lsw":      "206,144 sweep inputs ULP-exact equal (NOTES)",
    "lecra_off":      "20,000 zero-heavy det sweeps ULP-exact + structural "
                      "proof: only strict-zero operands distinguish, and the "
                      "sign bit on zero is invisible to every mx_* consumer "
                      "(mantissa-zero bypass), det operand never zero (NOTES)",
    "atan2_scale13":  "7,680 DATAN2 SCALE-band pairs ULP-exact + structural "
                      "proof: the scale adds to BOTH quotient operands (ratio "
                      "invariant) and the delta window [-51,15) forecloses "
                      "the exponent-byte clamp for either +13 or +12 (NOTES)",
}

# (name, file, old, new)
MUTANTS = [
    # ---- value.c port: rounding / clamps / masks / format
    ("tie_away", "src/value.rs", "if frac.abs() > 0.5 {", "if frac.abs() >= 0.5 {"),
    ("cvfx_clamp", "src/value.rs", "            return 32767;\n        }", "            return 32766;\n        }"),
    ("wide_clamp", "src/value.rs", "        return i32::MAX;", "        return i32::MAX - 1;"),
    ("cvfx_lo_clamp", "src/value.rs", "return -32767; // FPMCVFX", "return -32766; // FPMCVFX"),
    ("to_double_mask", "src/value.rs", "let fraction56 = (((msw & 0x00FF_FFFF) as u64) << 32) | lsw as u64;",
     "let fraction56 = (((msw & 0x0FFF_FFFF) as u64) << 32) | lsw as u64;"),
    ("fmt_dbl_digits", "src/value.rs", "if s.double_precision { 16 } else { 7 }",
     "if s.double_precision { 15 } else { 7 }"),
    ("fmt_zero_field", "src/value.rs", '" 0.0", width = width', '" 0", width = width'),
    ("fmt_pow10", "src/value.rs", 'format!("1e{}", exponent)', 'format!("1e{}", exponent + 1)'),
    ("add_shift_offby1", "src/value.rs", "let shift = char_b - char_a - 1;", "let shift = char_b - char_a;"),
    # ---- hrfp / RANDOM port
    ("hrfp_shift_offby1", "src/random.rs", "let shift = b_exp - a_exp - 1;", "let shift = b_exp - a_exp;"),
    ("cvfl_shift", "src/random.rs", "res.msw = (mag >> 8) & 0x00FF_FFFF;",
     "res.msw = (mag >> 4) & 0x00FF_FFFF;"),
    ("scale_exp", "src/random.rs", "msw: 0x3D20_0000, lsw: 0 };", "msw: 0x3E20_0000, lsw: 0 };"),
    ("seed_init", "src/random.rs", "RandomState { seed: 1435 }", "RandomState { seed: 1436 }"),
    ("multiplier", "src/random.rs", "65539i64.wrapping_mul", "65538i64.wrapping_mul"),
    ("randg_six", "src/random.rs", "msw: 0x4160_0000, lsw: 0 };", "msw: 0x4150_0000, lsw: 0 };"),
    ("randg_draws", "src/random.rs", "for _ in 0..12 {", "for _ in 0..11 {"),
    ("f1_leak_off", "src/random.rs", "fpu.f1 = result.lsw; // MED sets F1 too", "fpu.f1 = 0; // MED sets F1 too"),
    # ---- matrix port
    ("lecra_off", "src/matrix.rs", "    if a == 0 {\n        a\n    } else {",
     "    if false {\n        a\n    } else {"),
    ("det_start", "src/matrix.rs", "let mut det = 0x4110_0000u32; // LFLI F4,1",
     "let mut det = 0x4120_0000u32; // LFLI F4,1"),
    ("n2_det_swap", "src/matrix.rs", "hrfp_sub_e(&ad, &bc)", "hrfp_sub_e(&bc, &ad)"),
    ("n2_f1_leak_off", "src/matrix.rs", "let ad = mk(mx_mul(a, d), fpu.f1);", "let ad = mk(mx_mul(a, d), 0);"),
    ("d2_swap", "src/matrix.rs", "out[1] = mxd_mul(mxd_negate(b), recip);",
     "out[2] = mxd_mul(mxd_negate(c), recip);"),
    # ---- transcendental port
    ("exp_log2e", "src/transcendental.rs", "const EXP_LOG2E_LSW: u32 = 0x94AE_0BF8;",
     "const EXP_LOG2E_LSW: u32 = 0x94AE_0BF7;"),
    ("exp_bias_swap", "src/transcendental.rs",
     "let adj = if med_negative { hrfp_sub_e(&pair, &ch47) } else { hrfp_add_e(&pair, &ch47) };",
     "let adj = if med_negative { hrfp_add_e(&pair, &ch47) } else { hrfp_sub_e(&pair, &ch47) };"),
    ("log_limit", "src/transcendental.rs", "const LOG_CONST_LIMIT: u32 = 0x5A82_79D8;",
     "const LOG_CONST_LIMIT: u32 = 0x5A82_79D9;"),
    ("loge2_fudge", "src/transcendental.rs", "const LOG_CONST_LOGE2: u32 = 0x40B1_7219;",
     "const LOG_CONST_LOGE2: u32 = 0x40B1_721A;"),
    ("atanh_small", "src/transcendental.rs", "const ATANH_CONST_SMALL: u32 = 0x4030_0000;",
     "const ATANH_CONST_SMALL: u32 = 0x4020_0000;"),
    ("sinh_lnv", "src/transcendental.rs", "const SINHCOSH_LNV_MSW: u32 = 0xC0B1_B300;",
     "const SINHCOSH_LNV_MSW: u32 = 0xC0B1_B301;"),
    ("tanh_mlim", "src/transcendental.rs", "const TANH_CONST_MLIM: u32 = 0x40B3_3333;",
     "const TANH_CONST_MLIM: u32 = 0x40A3_3333;"),
    ("sqrt_a0", "src/transcendental.rs", "const SQRT_CONST_A0: u32 = 0x21AE_7D00;",
     "const SQRT_CONST_A0: u32 = 0x21AE_7D01;"),
    ("dsqrt_mask", "src/transcendental.rs", "const DSQRT_CONST_MSK: u32 = 0xFFC0_0000;",
     "const DSQRT_CONST_MSK: u32 = 0xFFF0_0000;"),
    ("dsqrt_thresh", "src/transcendental.rs", ">= 0x2000_0000i32;", ">= 0x3000_0000i32;"),
    ("qdedr_comp", "src/transcendental.rs", "let approx = mk(approx_msw, dividend.lsw);",
     "let approx = mk(approx_msw, 0);"),
    ("fovpi_lsw", "src/transcendental.rs", "(0x4114_5F30, 0x6DC9_C882);", "(0x4114_5F30, 0x6DC9_C883);"),
    ("tan_red_ge1", "src/transcendental.rs",
     "if red_msw_d < 1.0 {\n        // CER/BNL NORMAL not taken",
     "if red_msw_d < 0.5 {\n        // CER/BNL NORMAL not taken"),
    ("tan_cot_oct", "src/transcendental.rs", "let use_cot = (octant & 3) == 1 || (octant & 3) == 2; // TRB",
     "let use_cot = (octant & 3) == 2; // TRB"),
    ("atan2_pio2", "src/transcendental.rs", "const ATAN2_CONST_PIOV2: u32 = 0x4119_21FB;",
     "const ATAN2_CONST_PIOV2: u32 = 0x4119_21FA;"),
    ("atan2_scale13", "src/transcendental.rs", "const DATAN2_THIRTEEN_SHIFTED: u32 = 0x0D00_0000;",
     "const DATAN2_THIRTEEN_SHIFTED: u32 = 0x0C00_0000;"),
]


def run_suite(scratch: Path) -> bool:
    """Return True if the suite PASSES (mutant survived), False if killed."""
    env = dict(os.environ, CARGO_TARGET_DIR=str(scratch / "target"),
               RUST_TEST_THREADS="1")
    try:
        p = subprocess.Popen(
            ["cargo", "test", "-j2", "--release"],
            cwd=scratch / "crate", env=env,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            start_new_session=True)
    except OSError as e:
        print(f"  spawn failed: {e}")
        return False  # cannot run -> treat as killed (v2b: timeout=kill)
    try:
        return p.wait(timeout=600) == 0
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False  # hang == killed per preamble v2


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    # PRE-FLIGHT: anchor uniqueness for the WHOLE table before any mutant
    # runs (mid-sweep crashes are wasted sweeps).
    srcs = {rel: (CRATE / rel).read_text() for _, rel, _, _ in MUTANTS}
    bad = [f"{n} ({c}x in {r})" for n, r, o, _ in MUTANTS
           for c in [srcs[r].count(o)] if c != 1]
    if bad:
        sys.exit(f"anchor pre-flight failed: {'; '.join(bad)}")
    killed, survived = [], []
    for name, rel, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        sc = Path(tempfile.mkdtemp(prefix=f"hmat-poison-{name}-"))
        try:
            shutil.copytree(CRATE, sc / "crate",
                            ignore=shutil.ignore_patterns("target"))
            (sc / "crate" / "Cargo.toml").write_text(
                (sc / "crate" / "Cargo.toml").read_text() + "\n[workspace]\n")
            (sc / "crate" / rel).write_text(srcs[rel].replace(old, new, 1))
            ok = run_suite(sc)
        finally:
            shutil.rmtree(sc, ignore_errors=True)
        if ok and name in EXPECTED_SURVIVORS:
            print(f"EXPECTED  {name} (equivalence proof: {EXPECTED_SURVIVORS[name]})")
        else:
            (survived if ok else killed).append(name)
            print(f"{'SURVIVED' if ok else 'KILLED  '} {name}")
    print(f"\n{len(killed)}/{len(killed) + len(survived)} killed"
          f" (+{len(EXPECTED_SURVIVORS)} proven-equivalent expected survivors)")
    if survived:
        print("survivors:", ", ".join(survived))
        sys.exit(1)


if __name__ == "__main__":
    main()
