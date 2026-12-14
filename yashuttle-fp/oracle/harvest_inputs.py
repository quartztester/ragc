#!/usr/bin/env python3
"""Harvest golden INPUTS from the stock test/floatIBM_fixtures.h into
tests/fixtures/inputs/*.txt (one op family per file, hex columns matching
oracle/probe.c's sscanf). Run from the crate root:

    python3 oracle/harvest_inputs.py /path/to/yaGPC2/test/floatIBM_fixtures.h

The fixture *expectations* are deliberately NOT harvested: goldens come from
running the stock C oracle over these inputs (oracle/run_goldens.sh), which
also cross-checks the header's own expectations where they exist (see NOTES).
"""
import re, sys, os

src = open(sys.argv[1]).read()
out = os.path.join(os.path.dirname(__file__), "..", "tests", "fixtures", "inputs")
os.makedirs(out, exist_ok=True)

def section(name, cols, pat=r'\{ ([0-9]+)u'):
    m = re.search(name + r'\[\d+\] = \{(.*?)\n\};', src, re.S)
    rows = []
    for line in m.group(1).strip().splitlines():
        # int(t, 0): fixture cols mix decimal and 0x hex literals.
        rows.append(re.findall(r'-?(?:0[xX][0-9a-fA-F]+|\d+)', line)[:cols])
    return rows

def w(name, lines):
    open(os.path.join(out, name), "w").write("\n".join(lines) + "\n")
    print(f"{name}: {len(lines)}")

acc = section("ACCESSOR_FIXTURES", 2)
w("accessors.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x}" for r in acc])
w("normalize.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x}" for r in section("NORMALIZE_FIXTURES", 2)])
w("compe.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x} {int(r[2], 0):08x} {int(r[3], 0):08x}"
                for r in section("COMPE_FIXTURES", 4)])
# All five stock binop families share one identical operand-pair list; one
# input file drives all six binop goldens (mulQeS has no stock fixtures).
w("binops.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x} {int(r[2], 0):08x} {int(r[3], 0):08x}"
                 for r in section("ADDE_FIXTURES", 4)])
w("cvfx.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x}" for r in section("CVFX_FIXTURES", 2)])
w("cvfl.txt", [r[0] for r in section("CVFL_FIXTURES", 1, )])
w("floatrt.txt", [f"{int(r[0], 0):016x}" for r in section("FLOAT_RT_FIXTURES", 1)])
w("tofloat.txt", [f"{int(r[0], 0):08x} {int(r[1], 0):08x}" for r in section("TOFLOAT_FIXTURES", 2)])
