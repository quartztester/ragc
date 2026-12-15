#!/usr/bin/env python3
"""Mutation matrix for yashuttle-vehdyn (scripts/sw142_poison.py precedent,
universe-rs oracle/poison.py shape).  Each mutant is one literal-token
edit to the Rust port; a mutant is KILLED if any co_run golden diverges.
Run from the crate dir:  python3 oracle/poison.py [name-substring]
Each mutant rebuilds and runs the co_run suite; the tree is restored
after every mutant."""
import os, shutil, signal, subprocess, sys, tempfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
TIMEOUT_S = 600

# (name, file, old, new)
MUTANTS = [
    ("rk4_r_weight", "src/phys.rs",
     "s.r[i] += dt / 6.0 * (k[0].r[i] + 2.0 * k[1].r[i] + 2.0 * k[2].r[i] + k[3].r[i]);",
     "s.r[i] += dt / 6.0 * (k[0].r[i] + 3.0 * k[1].r[i] + 2.0 * k[2].r[i] + k[3].r[i]);"),
    ("mu_earth", "src/phys.rs",
     "PHYS_MU_EARTH: f64 = 3.986004418e14",
     "PHYS_MU_EARTH: f64 = 3.986004415e14"),
    ("jet_pri_thrust", "src/vstate.rs",
     "JET_PRI_N: f64 = 870.0 * LBF_N",
     "JET_PRI_N: f64 = 877.2 * LBF_N"),
    ("isp_pri", "src/vstate.rs",
     "ISP_PRI_S: f64 = 280.0",
     "ISP_PRI_S: f64 = 285.0"),
    ("et_mix_ratio_pad", "src/vstep.rs",
     "self.et_lo2 -= me * dt * 6.0 / 7.0;",
     "self.et_lo2 -= me * dt / 2.0;"),
    ("oms_cant_y", "src/vstate.rs",
     "OMS_CANT_Y: f64 = 0.113446",
     "OMS_CANT_Y: f64 = 0.0"),
    ("cannonball_cd", "src/vstate.rs",
     "self.phys.set_drag(2.2, 40.0, 220.0, 360.0);",
     "self.phys.set_drag(2.0, 40.0, 220.0, 360.0);"),
    ("rcs_fwd_load", "src/vstate.rs",
     "[1178.5 + 728.1, 1525.0 + 961.6",
     "[1464.0 + 923.0, 1525.0 + 961.6"),
    ("srb_nozzle_pivot", "src/vstate.rs",
     "SRB_NOZ_XO: f64 = 1669.5",
     "SRB_NOZ_XO: f64 = 1670.5"),
    ("sensed_dv_trapz", "src/vstep.rs",
     "self.sensed_dv[i] += 0.5 * (ad0[i] + ad1[i]) * dt;",
     "self.sensed_dv[i] += (ad0[i] + ad1[i]) * dt;"),
    ("dry_iyy", "src/vstate.rs",
     "DRY_IYY: f64 = 9.68e6",
     "DRY_IYY: f64 = 9.7e6"),
    ("oms_thrust", "src/vstate.rs",
     "OMS_THRUST_N: f64 = 6087.0 * LBF_N",
     "OMS_THRUST_N: f64 = 6100.0 * LBF_N"),
    ("oms_tailoff", "src/vstate.rs",
     "OMS_TAILOFF_S: f64 = 2.0 * 0.398",
     "OMS_TAILOFF_S: f64 = 0.0"),
    ("to_body_z_sign", "src/vstate.rs",
     "[-(xo - DRY_CG_XO) * IN_M, yo * IN_M, -(zo - DRY_CG_ZO) * IN_M]",
     "[-(xo - DRY_CG_XO) * IN_M, yo * IN_M, (zo - DRY_CG_ZO) * IN_M]"),
    ("tvc_rate_limit", "src/vstate.rs",
     "TVC_RATE_DEG_S: f64 = 10.0",
     "TVC_RATE_DEG_S: f64 = 20.0"),
]


def run_tests(target_dir) -> bool:
    """True = suite passed (survived). Wall-timeout SIGKILLs the whole
    process group (killpg) and counts as killed — no orphan cargo lock."""
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--release", "--test", "co_run"],
        cwd=CRATE, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S) == 0
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    # whole-table anchor pre-flight: each anchor exactly once, checked on the
    # untouched tree before any mutant runs
    for name, rel, old, new in MUTANTS:
        n = (CRATE / rel).read_text().count(old)
        assert n == 1, f"{name}: anchor found {n} times in {rel}"
    killed, survived = [], []
    for name, rel, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        path = CRATE / rel
        src = path.read_text()
        sc = tempfile.mkdtemp(prefix=f"vehdyn-poison.{name}.", dir=SCRATCH)
        try:
            path.write_text(src.replace(old, new, 1))
            ok = run_tests(os.path.join(sc, "target"))
        finally:
            path.write_text(src)
            shutil.rmtree(sc, ignore_errors=True)
        (killed if not ok else survived).append(name)
        print(f"{'KILLED ' if not ok else 'SURVIVED'} {name}")
    print(f"\n{len(killed)}/{len(killed) + len(survived)} killed")
    if survived:
        print("survivors:", ", ".join(survived))
        sys.exit(1)


if __name__ == "__main__":
    main()
