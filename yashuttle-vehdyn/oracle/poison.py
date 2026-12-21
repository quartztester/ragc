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
LOG = CRATE / "logs" / f"sw155_poison_vehdyn.{os.getpid()}.log"  # unique default (#48 P2)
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
    # ---- 83f2031..357ffb6 resync sites (sw-177): PASS ellipsoid, MSL
    # atmosphere height, geodetic height, ground provider / ground here ----
    ("geodetic_a_pass", "src/vstate.rs",
     "20925741.4698 * 0.3048;\n        let f",
     "20925646.3255 * 0.3048;\n        let f"),
    # NOTE: geodetic_up_speed's ellipsoid constant is NOT mutated: the fn has
    # zero callers in the port; stock's only callers are wow_log (vehdyn.c:1461)
    # and entry_log (vehdyn.c:1836), both fprintf-only.  See NOTES sw-177.
    ("height_m_ft_scale", "src/vstate.rs",
     "self.geodetic_h_ft(r) * 0.3048",
     "self.geodetic_h_ft(r) * 0.3049"),
    ("delh_ft_to_m", "src/vstate.rs",
     "atof(&e) * 0.3048;",
     "atof(&e) * 0.3049;"),
    ("delh_memo", "src/vstate.rs",
     "if !self.delh_init {",
     "if self.delh_init {"),
    ("ground_forces_a_pass", "src/vloads.rs",
     "20925741.4698 * 0.3048;\n        let b",
     "20925646.3255 * 0.3048;\n        let b"),
    ("pad_init_a_pass", "src/vloads.rs",
     "20925741.4698 * 0.3048;\n        let f",
     "20925646.3255 * 0.3048;\n        let f"),
    ("ground_dflt_ft", "src/vloads.rs",
     "if self.ground_ft < -1e8 { 8.3 }",
     "if self.ground_ft < -1e8 { 9.3 }"),
    ("ground_provider_ignored", "src/vloads.rs",
     "Some(f) => f(d),",
     "Some(_) => d,"),
    ("ground_forces_gate", "src/vloads.rs",
     "self.ground_here() + 200.0",
     "self.ground_here() + 20.0"),
    ("ground_pen_scale", "src/vloads.rs",
     "(self.ground_here() - self.geodetic_h_ft(&rp)) * 0.3048",
     "(self.ground_here() - self.geodetic_h_ft(&rp)) * 0.3049"),
    ("wheel_ft_ground", "src/vloads.rs",
     "let h = self.geodetic_h_ft(&rp) - self.ground_here();",
     "let h = self.geodetic_h_ft(&rp) - 8.3;"),
    ("ground_effect_h_off", "src/vloads.rs",
     "self.ground_here() - 16.0;",
     "self.ground_here() - 17.0;"),
]


def run_tests(target_dir, cwd) -> bool:
    """True = suite passed (survived). Wall-timeout SIGKILLs the whole
    process group (killpg) and counts as killed — no orphan cargo lock."""
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(
        ["cargo", "test", "-j2", "--release", "--test", "co_run"],
        cwd=cwd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S) == 0
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait()
        return False


def main():
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    sel = [m for m in MUTANTS if not filt or filt in m[0]]
    if not sel:
        print(f"filter '{filt}' selected 0 mutants"); sys.exit(2)
    # whole-table anchor pre-flight: each anchor exactly once
    for name, rel, old, new in sel:
        n = (CRATE / rel).read_text().count(old)
        assert n == 1, f"{name}: anchor found {n} times in {rel}"
    # RAGC #48 P0: mutate a scratch COPY, never the live checkout (the old
    # in-place write + finally byte-restore was not concurrency-safe).
    sc = tempfile.mkdtemp(prefix="vehdyn-poison.", dir=SCRATCH)
    dst = Path(sc) / "yashuttle-vehdyn"
    tgt = os.path.join(sc, "target")  # one warm target dir, rebuilt per mutant
    killed, survived = [], []
    LOG.parent.mkdir(parents=True, exist_ok=True)
    try:
        shutil.copytree(CRATE, dst,
                        ignore=shutil.ignore_patterns("target", ".git", "logs"))
        if run_tests(tgt, dst):  # baseline gate: red baseline would fake all kills
            print("[baseline] rc=0", flush=True)
        else:
            print("[baseline] red; sweep aborted"); sys.exit(2)
        with open(LOG, "w") as log:
            for name, rel, old, new in sel:
                path = dst / rel
                src = path.read_text()
                try:
                    path.write_text(src.replace(old, new, 1))
                    ok = run_tests(tgt, dst)
                finally:
                    path.write_text(src)  # belt-and-braces (scratch-local)
                (killed if not ok else survived).append(name)
                line = f"{'KILLED ' if not ok else 'SURVIVED'} {name}"
                print(line); log.write(line + "\n"); log.flush()
            rep = f"{len(killed)}/{len(sel)} killed"
            print(f"\n{rep}"); log.write(rep + "\n")
            if survived:
                print("survivors:", ", ".join(survived))
                sys.exit(1)
    finally:
        shutil.rmtree(sc, ignore_errors=True)


if __name__ == "__main__":
    main()
