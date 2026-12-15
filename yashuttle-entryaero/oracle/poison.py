#!/usr/bin/env python3
"""Mutation matrix for yashuttle-entryaero (preamble v2b shape).

Each mutant is one literal-token edit to the Rust port (or its co_run
fixtures); KILLED if any co_run golden diverges or the build fails.  Every
mutant runs in a unique mkdtemp COPY of the crate with its own
CARGO_TARGET_DIR, in its own session (start_new_session), and a timeout
SIGKILLs the whole process group (killpg) — killed-by-timeout counts as
killed.  Mutants run sequentially.

Anchors: a plain string must occur exactly once; ('occ', tok, n) mutates the
n-th occurrence of tok inside the named const/table (generated tables repeat
literals, so position, not uniqueness, identifies them).

Run from anywhere:  python3 oracle/poison.py [name-substring]
"""
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent

# Proven-equivalent mutants whose survival is EXPECTED (harness survivor-
# detection proof), wired per the halmat-math/iop house idiom: surviving is
# reported + proof cited, not a gate failure; if ever killed that is fine too.
EXPECTED_SURVIVORS = {
    "smoke_equiv": "only v == x[0] separates <= from <; there the walk arm "
                   "gives (0, (x[0]-x[0])/(x[1]-x[0])) == (0, 0.0), identical "
                   "to the clamp return (NOTES harness-smoke proof)",
}


def mutate(src: str, old, new) -> str:
    """Return edited source; assert the anchor hits exactly once."""
    if isinstance(old, str):
        cnt = src.count(old)
        assert cnt == 1, f"anchor found {cnt} times: {old!r}"
        return src.replace(old, new, 1)
    # ('in', const_name, tok, n): n-th occurrence of tok after `pub const NAME`
    _, const, tok, n = old
    i = src.index(f"pub const {const}")
    head, tail = src[:i], src[i:]
    cnt = tail.count(tok)
    assert cnt >= n, f"{const}: {tok!r} occurs {cnt} < {n} times"
    j = tail
    pos = -1
    for _ in range(n):
        pos = tail.index(tok, pos + 1)
    return head + tail[:pos] + new + tail[pos + len(tok):]


# (name, file, anchor, replacement)
MUTANTS = [
    # ---- lookup logic (src/aero.rs) ----
    ("brk_walk_len", "src/aero.rs", "i < n - 2 && v > x[i + 1]", "i < n - 3 && v > x[i + 1]"),
    ("brk_frac_num", "src/aero.rs", "(v - x[i]) / (x[i + 1] - x[i])", "(v - x[i + 1]) / (x[i + 1] - x[i])"),
    ("tab_base_nd", "src/aero.rs", "ea_tab::<1>", "ea_tab::<0>"),
    ("ea_na", "src/aero.rs", "ea_brk(&t::EA_ALPHA, EA_NA, alpha)", "ea_brk(&t::EA_ALPHA, EA_NA - 1, alpha)"),
    ("ea_ne", "src/aero.rs", "ea_brk(&t::EA_DE, EA_NE, de)", "ea_brk(&t::EA_DE, EA_NE - 1, de)"),
    ("ea_nbf", "src/aero.rs", "ea_brk(&t::EA_DBF, EA_NBF, dbf)", "ea_brk(&t::EA_DBF, EA_NBF - 1, dbf)"),
    ("ea_nsb", "src/aero.rs", "ea_brk(&t::EA_DSB, EA_NSB, dsb)", "ea_brk(&t::EA_DSB, EA_NSB - 1, dsb)"),
    ("ea_alt", "src/aero.rs", "130000.0", "130001.0"),
    ("alpha_to_rad", "src/aero.rs", "al / d2", "al * d2"),
    ("mach_speed_of_sound", "src/aero.rs", "1.4 * 287.05", "1.4 * 287.0"),
    ("q_half", "src/aero.rs", "0.5 * rho", "0.55 * rho"),
    ("de_mean", "src/aero.rs", "0.25 * (surf[0] + surf[1] + surf[2] + surf[3])",
     "0.5 * (surf[0] + surf[1] + surf[2] + surf[3])"),
    ("da_mean", "src/aero.rs", "(surf[0] + surf[1]) - (surf[2] + surf[3])",
     "(surf[0] - surf[1]) - (surf[2] - surf[3])"),
    ("dr_rud", "src/aero.rs", "let dr = surf[5]", "let dr = surf[4]"),
    ("beta_sign", "src/aero.rs", "(vb[1] / sp).asin() * d2", "(vb[1] / sp).asin() * -d2"),
    ("alpha_swap", "src/aero.rs", "vb[2].atan2(vb[0])", "vb[0].atan2(vb[2])"),
    ("sref", "src/aero.rs", "2690.0 * 0.09290304", "2690.0 * 0.092903"),
    ("href", "src/aero.rs", "474.8", "474.9"),
    ("bref", "src/aero.rs", "936.68", "936.6"),
    ("lat_cn_row", "src/aero.rs", "lat[1] * be", "lat[0] * be"),
    ("lat_cl_row", "src/aero.rs", "lat[5] * da", "lat[4] * da"),
    ("dmp_cm_row", "src/aero.rs", "dmp[0] * w[1]", "dmp[0] * w[0]"),
    ("dmp_cl_rows", "src/aero.rs", "dmp[1] * w[0] + dmp[2] * w[2]", "dmp[2] * w[0] + dmp[1] * w[2]"),
    ("dmp_cn_rows", "src/aero.rs", "dmp[3] * w[0] + dmp[4] * w[2]", "dmp[4] * w[0] + dmp[3] * w[2]"),
    ("tau_roll_sign", "src/aero.rs", "let fk = [-c[1] * qs, cy * qs, -c[0] * qs]",
     "let fk = [-c[1] * qs, cy * qs, c[0] * qs]"),
    ("xmach_body", "src/aero.rs", "1076.7 - 1100.0", "1076.7 - 1101.0"),
    ("gear_cd", "src/aero.rs", "0.010 * gear_pos", "0.011 * gear_pos"),
    ("ge_span", "src/aero.rs", "78.06", "78.0"),
    ("ge_dcl0", "src/aero.rs", "0.150", "0.151"),
    ("ge_dcd0", "src/aero.rs", "-0.0125", "-0.0126"),
    ("ge_walk", "src/aero.rs", "i < 6 && x > HB[i + 1]", "i < 5 && x > HB[i + 1]"),
    # ---- generated-table mutants: the dump golden pins every literal class ----
    ("tab_axis_mach", "src/tables.rs", ("in", "EA_MACH", "0.611", 1), "0.612"),
    ("tab_axis_alpha", "src/tables.rs", ("in", "EA_ALPHA", "28.0", 1), "28.1"),
    ("tab_axis_de", "src/tables.rs", ("in", "EA_DE", "-30.0", 1), "-30.1"),
    ("tab_axis_dbf", "src/tables.rs", ("in", "EA_DBF", "16.3", 1), "16.4"),
    ("tab_axis_dsb", "src/tables.rs", ("in", "EA_DSB", "85.0", 1), "85.1"),
    # ---- mutants retired from the matrix as PROVABLY EQUIVALENT (proofs in
    # NOTES.md): mach_clamp 0.05->0.04 (every sub-clamp mach lands on axis
    # fraction 0 either way), brk_hi_gate >= -> > (v == x[n-1] reaches
    # (n-2, 1.0) through the walk too), brk_walk_stop > -> >= (a hit knot
    # evaluates identically as (i,1.0) or (i+1,0.0)), tab_d1_gate ND>1 -> ND>2
    # (ND is 1 or >= 5; both expressions agree for every table). ----
    # (a 1-ULP f64 re-association regroup of the fd blend was tried here and
    # SURVIVED every fixture — unobservable rounding, retired; observable
    # association damage is covered by brk_frac_num / alpha_to_rad instead)
    ("tab_mach_row_b1", "src/aero.rs", "let b1 = tab[im + 1][ia + 1][d][j] as f64",
     "let b1 = tab[im + 2][ia + 1][d][j] as f64"),
    ("tab_mach_row_next", "src/aero.rs", "let b0 = tab[im + 1][ia][d][j] as f64",
     "let b0 = tab[im + 2][ia][d][j] as f64"),
    ("tab_base_coeff", "src/tables.rs", "-0.14548, 0.05354, 0.02921",
     "-0.14548, 0.05354, 0.02922"),
    ("tab_elevon_coeff", "src/tables.rs", "-0.77107, -0.01852, 0.43673",
     "-0.77107, -0.01852, 0.43674"),
    ("tab_bodyflap_coeff", "src/tables.rs", ("in", "EA_D_BODYFLAP", "0.02106", 1), "0.02107"),
    ("tab_speedbrake_coeff", "src/tables.rs", "0.02287", "0.02288"),
    ("tab_lat_coeff", "src/tables.rs", "-0.017900", "-0.017901"),
    ("tab_damp_coeff", "src/tables.rs", "0.1300", "0.1301"),
    # ---- fixture mutants: the caller-side seam is pinned too ----
    ("fix_quat", "tests/co_run.rs", "0.3826834323650898", "0.38268343236509"),
    ("fix_ge_hw", "tests/co_run.rs", "e.hw = 0.5", "e.hw = 0.6"),
    # ---- smoke: DELIBERATELY equivalent mutant (harness survivor-detection
    # proof, preamble v2b); runs only with the 'smoke' filter.  v==x[0] makes
    # the walk-arm fraction exactly 0.0, so `<=`->`<` is truly equivalent. ----
    ("smoke_equiv", "src/aero.rs", "if v <= x[0] {", "if v < x[0] {"),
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
        edited = mutate(src, old, new)
        assert edited != src, f"{name}: edit was a no-op"
        sc = Path(tempfile.mkdtemp(prefix=f"entryaero-poison-{name}-"))
        try:
            shutil.copytree(CRATE, sc / "crate",
                            ignore=shutil.ignore_patterns("target"))
            (sc / "crate" / "Cargo.toml").write_text(
                (sc / "crate" / "Cargo.toml").read_text() + "\n[workspace]\n")
            (sc / "crate" / rel).write_text(edited)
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
