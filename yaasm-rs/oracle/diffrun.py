#!/usr/bin/env python3
"""Diff C-probe vs Rust binary on one deck; print first byte-difference."""
import os, re, subprocess, sys, shutil, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
DECKS = os.path.join(CRATE, "tests", "decks")
C = os.path.join(HERE, "yaasm-probe")
R = sys.argv[1]
deck = sys.argv[2]
SCRATCH = os.environ.get("SCRATCH_ROOT") or "/tmp"
CT = re.compile(rb"( processed ).*?(\n)")
def run(b, work):
    p = subprocess.run([b, f"--input={deck}"], cwd=work, capture_output=True)
    bf = os.path.join(work, "yaASM.bin")
    t = open(bf, "rb").read() if os.path.exists(bf) else None
    if t is not None: os.remove(bf)
    return CT.sub(rb"\1<X>\2", p.stdout, count=1), p.stderr, p.returncode, t
work = tempfile.mkdtemp(dir=SCRATCH)
for f in os.listdir(DECKS): shutil.copy(os.path.join(DECKS, f), work)
co, ce, crc, cb = run(C, work)
for f in os.listdir(DECKS): shutil.copy(os.path.join(DECKS, f), work)
ro, re_, rrc, rb = run(R, work)
def first(a, b, tag):
    for i in range(min(len(a), len(b))):
        if a[i] != b[i]:
            lo = max(0, i - 60)
            print(f"{tag}: differs at byte {i}\n  C   : ...{a[lo:i+60]!r}\n  RUST: ...{b[lo:i+60]!r}", )
            return
    print(f"{tag}: prefix equal; lengths C={len(a)} R={len(b)}")
if co != ro: first(co, ro, "stdout")
if ce != re_: first(ce, re_, "stderr")
if crc != rrc: print(f"rc: C={crc} R={rrc}")
if cb != rb: first(cb or b'', rb or b'', "bin")
if co == ro and ce == re_ and crc == rrc and cb == rb: print("MATCH")
shutil.rmtree(work, ignore_errors=True)
