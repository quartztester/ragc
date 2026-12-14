#!/usr/bin/env python3
"""Random tie sweep: stock toFloatIBM(x, scale) vs rust ibmprobe.
Usage: python3 tiesweep.py [BIN]   (BIN = rust ibmprobe path; default target/release)
Prints MATCHES/MISMATCHES; exits 1 on any mismatch (useful for mutant hunt).
"""
import os, sys, subprocess, random

ROOT = "/home/erik/.hermes/cache/scratch/ragc-sw147"
STOCK = "/home/erik/workspace/agc-tools-virtualagc/ASM101S"
sys.path.insert(0, STOCK)
from ibmHex import toFloatIBM  # noqa: E402

BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target/release/ibmprobe")
rnd = random.Random(147)
cases = []
for _ in range(1500):
    n = rnd.randint(16, 20)
    a = str(rnd.randrange(10 ** (n - 1), 10 ** n))
    if rnd.random() < 0.5:
        a = a[:20 - rnd.randint(1, 6)] + "5" * rnd.randint(1, 4) + "0" * rnd.randint(0, 2)
    s = rnd.choice(["0.5", "1.5", "2.5", "0.25", "1", "2"])
    cases.append((a, s))
# tie-shaped: odd head x 0.5 (even-tie candidates)
for m in range(10 ** 18, 10 ** 19, 97):
    if len(cases) > 2600:
        break
    cases.append((str(m | 1), "0.5"))

bad = 0
for a, s in cases:
    msw, lsw = toFloatIBM(a, s)
    want = "%08X %08X" % (msw, lsw)
    got = subprocess.run([BIN, "tof", a, s], capture_output=True, text=True,
                         cwd=ROOT).stdout.strip()
    if got != want:
        bad += 1
        print("MISMATCH", a, s, "want", want, "got", got)
        if bad > 5:
            break
print(f"cases={len(cases)} mismatches={bad}")
sys.exit(1 if bad else 0)
