#!/usr/bin/env python3
"""Harvest test/instr_tostr_fixtures.h (20,000 {hw1,hw2,str} stock toStr
fixtures, generated from the live CoffeeScript Instruction#toStr and
verified 20000/20000 by stock test_instr_tostr) into:
  tests/fixtures/tostr_pairs.txt      "hw1 hw2" decimal, one per fixture
  tests/fixtures/tostr_fixtures.tsv   hw1 \t hw2 \t expected toStr string
Run from the crate root after updating the harvested header."""
import re, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
src = (root / "tests/fixtures/instr_tostr_fixtures.h").read_text()
rows = re.findall(r'\{ (\d+)u, (\d+)u, "([^"]*)" \}', src)
assert len(rows) == 20000, f"parsed {len(rows)} fixtures, expected 20000"
pairs = [f"{h1} {h2}" for h1, h2, _ in rows]
tsv = [f"{h1}\t{h2}\t{s}" for h1, h2, s in rows]
(root / "tests/fixtures/tostr_pairs.txt").write_text("\n".join(pairs) + "\n")
(root / "tests/fixtures/tostr_fixtures.tsv").write_text("\n".join(tsv) + "\n")
print(f"harvested {len(rows)} tostr fixtures")
