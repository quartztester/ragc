#!/usr/bin/env python3
"""sw148 universe-rs poison matrix: each mutant must FAIL (rc=101).

Every mutant runs in a FRESH scratch copy of the crate (never the repo
checkout), each with its own CARGO_TARGET_DIR under the scratch (placed
under $SCRATCH_ROOT when set), in its own session (start_new_session);
on the 600 s budget the whole group is SIGKILLed via killpg. Anchors are
count==1 pre-flight-checked over the whole table before any build. Exit
code is nonzero if any mutant survives outside POISON_EXPECTED.

usage: python3 poison.py [skip-name ...]
Log: ~/.hermes/cache/scratch/logs/sw148_poison.log (override: POISON_LOG)
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile

BASE = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
LOG = os.environ.get('POISON_LOG',
                     os.path.expanduser('~/.hermes/cache/scratch/logs/sw148_poison.log'))
os.makedirs(os.path.dirname(LOG), exist_ok=True)
BUDGET_S = 600
SKIP = set(sys.argv[1:])
EXPECTED = set(os.environ.get('POISON_EXPECTED', '').split())

T = 'src/timestep.rs'
E = 'src/ephemeris.rs'
D = 'src/driver.rs'
F = 'src/fmt_c.rs'

MUTS = [
    ("U01", T, "(st.k1[i] + st.k4[i]) / 6.0 + (st.k2[i] + st.k3[i]) / 3.0",
            "(st.k1[i] + st.k4[i]) / 6.0 + (st.k2[i] + st.k3[i]) / 2.0"),
    ("U02", T, "vector[i] + st.k3[i];", "vector[i] + st.k2[i];"),
    ("U03", T, "let a = 1.0 / (r * r * r);", "let a = 1.0 / (r * r);"),
    ("U04", T, "rate[bj + 3] += a * gmi * dx;", "rate[bj + 3] -= a * gmi * dx;"),
    ("U05", T, "vector[i] += st.k2[i];", "vector[i] += st.k1[i];"),
    ("U06", E, "149597870691.0", "149597870692.0"),
    ("U07", E, "vx * METERS_PER_AU / SECONDS_PER_DAY", "vx * METERS_PER_AU / (SECONDS_PER_DAY - 1.0)"),
    ("U08", E, "let phase = in_data & 3;", "let phase = in_data % 3;"),
    ("U09", D, "GM_MOON: f64 = 4902.798E9", "GM_MOON: f64 = 4902.799E9"),
    ("U10", D, "(dx * dx + dy * dy + dz * dz).sqrt() / 1000.0",
             "(dx * dx + dy * dy + dz * dz).sqrt() * 1000.0"),
    ("U11", D, "i += args.timestep_inc;", "i += args.timestep_inc.max(2);"),
    ("U12", F, "if neg_e { '-' } else { '+' },", "if neg_e { '+' } else { '+' },"),
]

# whole-table anchor pre-flight: every anchor must appear exactly once
bad = [f"{pid}({f})" for pid, f, a, _ in MUTS
       if open(os.path.join(BASE, f)).read().count(a) != 1]
if bad:
    sys.exit("anchor pre-flight FAILED (count != 1): " + " ".join(bad))

scratch = tempfile.mkdtemp(prefix="poison-universe-",
                           dir=os.environ.get("SCRATCH_ROOT") or None)
dst = os.path.join(scratch, "universe-rs")
shutil.copytree(BASE, dst, ignore=shutil.ignore_patterns("target"))

fails = 0
with open(LOG, 'a') as log:
    for pid, f, a, b in MUTS:
        if pid in SKIP:
            continue
        path = os.path.join(dst, f)
        s = open(path).read()
        open(path, 'w').write(s.replace(a, b, 1))
        env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(scratch, f"tgt-{pid}"),
                   RUST_TEST_THREADS='1')
        p = subprocess.Popen(['cargo', 'test', '-j2', '--', '--test-threads=1'],
                             cwd=dst, env=env, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, start_new_session=True)
        try:
            out, _ = p.communicate(timeout=BUDGET_S)
            rc = p.returncode
        except subprocess.TimeoutExpired:
            try:
                os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            except OSError:
                pass
            out, _ = p.communicate()
            rc = 'timeout'
        open(path, 'w').write(s)
        out = out.decode(errors='replace')
        failed = ",".join(l.split()[1] for l in out.splitlines() if l.endswith('FAILED'))
        v = "KILLED" if rc == 101 and failed else "SURVIVED"
        if v == "SURVIVED" and pid not in EXPECTED:
            fails += 1
        line = f"{pid} {v} rc={rc} failed={failed or 'none'}"
        print(line, flush=True)
        log.write(line + f"\n  mutant [{a}] -> [{b}] in {f}\n")
shutil.rmtree(scratch, ignore_errors=True)
print("UNIV_MATRIX_DONE", "survivors/not-applied:", fails)
sys.exit(1 if fails else 0)
