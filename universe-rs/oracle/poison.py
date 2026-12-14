#!/usr/bin/env python3
"""sw148 universe-rs poison matrix: each mutant must FAIL (rc=101)."""
import shutil, subprocess, sys

BASE = __import__('os').path.abspath(__import__('os').path.join(__import__('os').path.dirname(__file__), '..', '..')) + '/'
LOG = __import__('os').environ.get('POISON_LOG', '/home/erik/.hermes/cache/scratch/logs/sw148_poison.log')
T = 'universe-rs/src/timestep.rs'
E = 'universe-rs/src/ephemeris.rs'
D = 'universe-rs/src/driver.rs'
F = 'universe-rs/src/fmt_c.rs'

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

fails = 0
with open(LOG, 'a') as log:
    for pid, f, a, b in MUTS:
        path = BASE + f
        shutil.copy(path, '/home/erik/.hermes/cache/scratch/poison_bak.tmp')
        s = open(path).read()
        if a not in s:
            line = f"{pid} MUTANT-NOT-APPLIED [{a}]"
            print(line); log.write(line + "\n"); fails += 1
            shutil.move('/home/erik/.hermes/cache/scratch/poison_bak.tmp', path)
            continue
        open(path, 'w').write(s.replace(a, b, 1))
        p = subprocess.run('bash -lc "cargo test -p universe-rs --tests"',
                           capture_output=True, text=True, cwd=BASE, shell=True,
                           env={'PATH': '/home/erik/.cargo/bin:/usr/bin:/bin', 'HOME': '/home/erik'})
        rc = p.returncode
        out = p.stdout + p.stderr
        failed = ",".join(l.split()[1] for l in out.splitlines() if l.endswith('FAILED'))
        v = "KILLED" if rc == 101 and failed else "SURVIVED"
        if v == "SURVIVED":
            fails += 1
        line = f"{pid} {v} rc={rc} failed={failed or 'none'}"
        print(line)
        log.write(line + f"\n  mutant [{a}] -> [{b}] in {f}\n")
        shutil.move('/home/erik/.hermes/cache/scratch/poison_bak.tmp', path)
print("UNIV_MATRIX_DONE", "survivors/not-applied:", fails)
sys.exit(0)
