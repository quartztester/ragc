#!/usr/bin/env python3
"""Assert golden stdout bytes == manifest expected_stdout (newline-tolerant
like run_fixture.sh's $()). Usage: python3 check_all.py -> exit 1 on any divergence."""
import sys, os
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
fail = 0
with open(f"{here}/manifest.tsv") as f:
    hdr = f.readline().rstrip("\n").split("\t")
    ie = hdr.index("expected_stdout")
    for line in f:
        row = line.rstrip("\n").split("\t")
        name, expected = row[0], row[ie]
        exp = "" if expected == "(silent)" else expected.replace("\\n", "\n")
        act = open(f"{here}/goldens/{name}.stdout").read().rstrip("\n")
        if act == exp.rstrip("\n"): print(f"EXPECT-OK: {name}")
        else:
            print(f"EXPECT-DIVERGE: {name}\n  expected: {exp!r}\n  golden:   {act!r}")
            fail = 1
sys.exit(fail)
