#!/usr/bin/env python3
"""Live-oracle probe: drive the stock XCOM-I `xtokenize()` and dump each
token list with Python's own repr, byte-identical to what xcom-rs prints.

Stock tree is READ-ONLY; this script only imports from it (PYTHONPATH via
STOCK env var, default below).  Run from any scratch cwd.

Usage: STOCK=/path/to/XCOM-I python3 tokenize_probe.py \
           [--xpl] [--declared=A,B] FILE...
"""
import os
import sys

STOCK = os.environ.get("STOCK", "/home/erik/workspace/agc-tools-virtualagc/XCOM-I")

argv = sys.argv[1:]
xpl = "--xpl" in argv
declared = []
files = []
for a in argv:
    if a == "--xpl" or a == "--":
        continue
    if a.startswith("--declared="):
        declared = [n for n in a[len("--declared="):].split(",") if n]
    else:
        files.append(a)

# parseCommandLine reads sys.argv AT IMPORT TIME and freezes standardXPL,
# which in turn decides which reserved words / built-ins exist.
if xpl:
    sys.argv = ["x", "--xpl"]
else:
    sys.argv = ["x"]
sys.path.insert(0, STOCK)
from xtokenize import xtokenize  # noqa: E402

scope = None
if declared:
    scope = {"variables": {n: {} for n in declared}, "parent": None}

out = []
for fn in files:
    with open(fn) as f:
        for line in f:
            line = line.rstrip("\n")
            try:
                out.append(repr(xtokenize(scope, line)))
            except Exception as e:
                out.append("EXC:" + type(e).__name__)
sys.stdout.write("\n".join(out) + ("\n" if out else ""))
