#!/usr/bin/env python3
"""Poison harness for yashuttle-sensors (RAGC #48 row 13).

Each mutant is one source edit that MUST make the byte co-run tests fail.
Every run gets a unique mkdtemp scratch (own copy of the crate, own
CARGO_TARGET_DIR, cwd inside the scratch), runs in its own process group,
and a timeout kills the whole group (timeout == kill == mutant killed by
harness failure only if it still misbehaves; a timeout counts as KILLED
only when the test itself fails or hangs — a hang is reported as TIMEOUT).
Sequential by construction (cgroup 12 cores).  Exit code 1 if any mutant
survives without a recorded unobservability proof (see NOTES: currently none
survive, so the proof table is empty by design).
"""
import os, shutil, subprocess, sys, tempfile

CRATE = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
TEST = ["cargo", "test", "-j2", "--test", "co_run"]

MUTANTS = [
    ("ku-search-need",  "kuradar.rs", "8.0 + 12.0 * self.uniform()", "4.0 + 12.0 * self.uniform()"),
    ("ku-wander-floor", "kuradar.rs", "if rng < 3000.0 {", "if rng < 2500.0 {"),
    ("ku-high-sat",     "kuradar.rs", "rng < 300.0", "rng < 200.0"),
    ("ku-ant-offset",   "kuradar.rs", "[45.738, 11.13, -5.79]", "[44.738, 11.13, -5.79]"),
    ("la-acq-timer",    "landaids.rs", 'YAGPC_TACAN_ACQ_S", 10.0', 'YAGPC_TACAN_ACQ_S", 11.0'),
    ("la-brg-sigma",    "landaids.rs", 'YAGPC_TACAN_BRG_SIGMA_DEG", 0.3', 'YAGPC_TACAN_BRG_SIGMA_DEG", 0.35'),
    ("la-hemi-belly",   "landaids.rs", "!upper && bz < -0.17", "!upper && bz < -0.45"),
    ("la-dme-flag",     "landaids.rs", 't.dme = f.get(9).is_some_and(|s| *s == "DME");', "t.dme = false;"),
    ("la-pass-a",       "landaids.rs", "const PASS_A_FT: f64 = 20925741.4698;", "const PASS_A_FT: f64 = 20925646.3255;"),
    ("la-tacan-nearest","landaids.rs", "if dd < best {", "if dd > best {"),
    ("la-brg-dme-gate", "landaids.rs", "elev <= 70.0 && !dme", "elev <= 70.0 && true"),
    ("la-rw-blend-r",   "landaids.rs", "const RW_BLEND_FT: f64 = 40000.0;", "const RW_BLEND_FT: f64 = 5000.0;"),
    ("la-rw-blend-w",   "landaids.rs", "let w = (if d2 > 1.0 { 1.0 / d2 } else { 1.0 }) - 1.0 / (RW_BLEND_FT * RW_BLEND_FT);", "let w = if d2 > 1.0 { 1.0 / d2 } else { 1.0 };"),
    ("la-rw-near-fb",   "landaids.rs", "if sw > 0.0 { sa / sw } else { near_alt }", "if sw > 0.0 { sa / sw } else { dflt }"),
    ("la-ra-ground",    "landaids.rs", "let ground = if self.n_rw > 0 { self.runway_ground_ft(&r, 0.0) } else { 0.0 };", "let ground = 0.0;"),
    ("la-gnd-provider", "landaids.rs", "self.ground_provider_registered = self.n_rw > 0;", "self.ground_provider_registered = false;"),
    ("la-chan-word",    "landaids.rs", "let a = (v + 6 * (v / 10)) as u32;", "let a = (v + 7 * (v / 10)) as u32;"),
    ("ra-max-ft",       "landaids.rs", "const RA_MAX_FT: f64 = 5000.0;", "const RA_MAX_FT: f64 = 2500.0;"),
    ("st-rate-lose",    "startrk.rs", "const RATE_LOSE_DEGS: f64 = 0.5;", "const RATE_LOSE_DEGS: f64 = 0.7;"),
    ("st-rate-degrade", "startrk.rs", "const RATE_DEGRADE_DEGS: f64 = 0.2;", "const RATE_DEGRADE_DEGS: f64 = 0.3;"),
    ("st-led-pos",      "startrk.rs", "const LED_H_DEG: f64 = 4.25;", "const LED_H_DEG: f64 = 3.9;"),
    ("st-fail-timer",   "startrk.rs", "if offset { 2.0 }", "if offset { 3.0 }"),
    ("st-sun-anom",     "startrk.rs", "280.460 + 0.9856474", "280.470 + 0.9856474"),
]

def run_in_scratch(src):
    scratch = tempfile.mkdtemp(prefix="sensors-poison-")
    dst = os.path.join(scratch, "crate")
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target", "oracle/probe", "oracle/probe_err.tmp"))
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1", CARGO_TERM_COLOR="never")
    p = subprocess.Popen(TEST, cwd=dst, env=env, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        out, _ = p.communicate(timeout=900)
        return p.returncode, out, scratch
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), 9)
        p.wait()
        return None, "TIMEOUT", scratch
    finally:
        shutil.rmtree(scratch, ignore_errors=True)

def main():
    if len(sys.argv) > 1 and sys.argv[1] == "baseline":
        rc, out, _ = run_in_scratch(CRATE)
        print("baseline rc", rc)
        print(out[-2000:] if "test result: ok. 3 passed" not in out else "test result: ok. 3 passed")
        return 0 if rc == 0 else 1
    rows = []
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    for name, fname, old, new in MUTANTS:
        if filt and filt not in name:
            continue
        scratch = tempfile.mkdtemp(prefix="sensors-poison-")
        dst = os.path.join(scratch, "crate")
        shutil.copytree(CRATE, dst, ignore=shutil.ignore_patterns("target", "oracle/probe", "oracle/probe_err.tmp"))
        path = os.path.join(dst, "src", fname)
        text = open(path).read()
        if text.count(old) != 1:
            rows.append((name, f"PATCH-ERROR count={text.count(old)}"))
            shutil.rmtree(scratch, ignore_errors=True)
            continue
        open(path, "w").write(text.replace(old, new))
        env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, "target"),
                   RUST_TEST_THREADS="1", CARGO_TERM_COLOR="never")
        p = subprocess.Popen(TEST, cwd=dst, env=env, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True, start_new_session=True)
        try:
            out, _ = p.communicate(timeout=900)
            rc = p.returncode
            status = "killed" if rc != 0 else "SURVIVED"
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(p.pid), 9)
            p.wait()
            status = "killed(timeout)"
        finally:
            shutil.rmtree(scratch, ignore_errors=True)
        rows.append((name, status))
        print(f"{name:18s} {status}", flush=True)
    print("\n| mutant | verdict |")
    print("|---|---|")
    for n, s in rows:
        print(f"| {n} | {s} |")
    return 0 if all(s != "SURVIVED" and not s.startswith("PATCH") for _, s in rows) else 1

sys.exit(main())
