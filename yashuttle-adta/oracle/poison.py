#!/usr/bin/env python3
"""Mutation matrix for yashuttle-adta (preamble v2b shape).

Each mutant is one literal-token edit to the Rust port; KILLED if any co_run
golden diverges or the build fails.  Every mutant runs in a unique mkdtemp
COPY of the crate with its own CARGO_TARGET_DIR, in its own session
(start_new_session), and a timeout SIGKILLs the whole process group (killpg)
— a killed-by-timeout mutant counts as killed.  Mutants run sequentially.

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

# (name, file, old, new)
MUTANTS = [
    ("sf_ps", "src/adta.rs", "SF_PS: f64 = 1.0987e-3", "SF_PS: f64 = 1.0988e-3"),
    ("sf_pa", "src/adta.rs", "SF_PA: f64 = 1.5870e-3", "SF_PA: f64 = 1.5871e-3"),
    ("psf_inhg", "src/adta.rs", "29.921 / 2116.2", "29.92 / 2116.2"),
    ("mach_lo_clamp", "src/adta.rs", "mach = 0.1;", "mach = 0.15;"),
    ("mach_hi_clamp", "src/adta.rs", "mach = 3.5;", "mach = 3.4;"),
    ("alpha_lo_clamp", "src/adta.rs", "alpha = -4.0;", "alpha = -3.0;"),
    ("alpha_hi_clamp", "src/adta.rs", "alpha = 20.0;", "alpha = 19.0;"),
    ("gear_wheel_thresh", "src/adta.rs", "a.wheel_ft <= 5000.0", "a.wheel_ft <= 4000.0"),
    ("gear_pos_gate", "src/adta.rs", "a.gear_pos > 0.0", "a.gear_pos > 0.5"),
    ("gear_row_ks", "src/adta.rs", "press_c(&tb, tb.ks, 18,", "press_c(&tb, tb.ks, 17,"),
    ("gear_row_kp", "src/adta.rs", "press_c(&tb, tb.kp, 15,", "press_c(&tb, tb.kp, 16,"),
    ("ka_gear_row", "src/adta.rs", "let g = &tb.ka[11];", "let g = &tb.ka[10];"),
    ("bisect_iters", "src/adta.rs", "for _ in 0..60 {", "for _ in 0..10 {"),
    ("bisect_lo", "src/adta.rs", "let mut lo = -2.25;", "let mut lo = -2.0;"),
    ("bisect_hi", "src/adta.rs", "let mut hi = 1.75;", "let mut hi = 0.8;"),
    ("d_floor", "src/adta.rs", "d = 0.02;", "d = 0.03;"),
    ("d_frac", "src/adta.rs", "let mut d = 0.1 * dd;", "let mut d = 0.2 * dd;"),
    ("status_bit", "src/adta.rs", "0x8000u16,", "0x0000u16,"),
    ("cnt_hi_clamp", "src/adta.rs", "c = 32767.0;", "c = 32766.0;"),
    ("cnt_lo_clamp", "src/adta.rs", "c = -32768.0;", "c = -32767.0;"),
    ("probe_deploy", "src/adta.rs", "if p >= 1.0 {", "if p >= 0.9 {"),
    ("probe_stow", "src/adta.rs", "} else if p <= 0.0 {", "} else if p <= 0.5 {"),
    ("env_knob", "src/adta.rs", '== Ok("oi30")', '== Ok("oi31")'),
    ("probe_unit_side", "src/adta.rs", "if unit == 2 || unit == 4", "if unit == 1 || unit == 3"),
    ("quartic_assoc", "src/adta.rs", "k[0] + a * (k[1] + a * (k[2] + a * (k[3] + a * k[4])))",
     "k[0] + a * (k[1] + a * (k[2] + a * (k[3] + k[4])))"),
    # generated-table mutants: the dump golden must pin every literal class
    ("tab34_ks_coeff", "src/tables.rs", "7.6705e-05, -4.0246e-06", "7.6705e-05, -4.0245e-06"),
    ("tab30_ks_sign", "src/tables.rs", "7.6705e-05, 4.0246e-06", "7.6705e-05, -4.0246e-06"),
    ("tab_star_mag", "src/tables.rs", 'mag: -1.2, name: "SIRIUS"', 'mag: -1.1, name: "SIRIUS"'),
    ("tab_star_vec", "src/tables.rs", "u: [0.119528115, -0.770776987, 0.625792086]",
     "u: [0.119528115, -0.770776987, 0.62579208]"),
    ("tab_star_name", "src/tables.rs", 'name: "AL NA IR"', 'name: "ALNAIR"'),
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
    killed, survived = [], []
    for name, rel, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        src = (CRATE / rel).read_text()
        n = src.count(old)
        assert n == 1, f"{name}: anchor found {n} times in {rel}"
        sc = Path(tempfile.mkdtemp(prefix=f"adta-poison-{name}-"))
        try:
            shutil.copytree(CRATE, sc / "crate",
                            ignore=shutil.ignore_patterns("target"))
            (sc / "crate" / "Cargo.toml").write_text(
                (sc / "crate" / "Cargo.toml").read_text() + "\n[workspace]\n")
            (sc / "crate" / rel).write_text(src.replace(old, new, 1))
            ok = run_suite(sc)
        finally:
            shutil.rmtree(sc, ignore_errors=True)
        (survived if ok else killed).append(name)
        print(f"{'SURVIVED' if ok else 'KILLED  '} {name}")
    print(f"\n{len(killed)}/{len(killed) + len(survived)} killed")
    if survived:
        print("survivors:", ", ".join(survived))
        sys.exit(1)


if __name__ == "__main__":
    main()
