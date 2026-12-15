#!/usr/bin/env python3
"""Harvest the verbatim stock test/instr_tostr_fixtures.h (copied
alongside this script; same bytes as the read-only stock tree) into the
tostr deck input: "hw1 hw2" decimal, one line per stock fixture (20,000
cases).  The golden is the stock tostr probe's stdout per pair
(oracle/build.sh step 3); the fixture strings themselves are verified by
yashuttle-decode's tostr tests against the same corpus."""
import re, pathlib
here = pathlib.Path(__file__).resolve().parent
src = (here / "instr_tostr_fixtures.h").read_text()
rows = re.findall(r'\{ (\d+)u, (\d+)u, ("[^"]*)" \}', src)
assert len(rows) == 20000, f"parsed {len(rows)} fixtures, expected 20000"
out = here / ".." / ".." / "tests" / "fixtures" / "tostr_pairs.txt"
out.write_text("\n".join(f"{h1} {h2}" for h1, h2, _s in rows) + "\n")
print(f"harvested {len(rows)} pairs -> {out}")
