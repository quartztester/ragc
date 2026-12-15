#!/usr/bin/env python3
"""Harvest the verbatim stock test/cpu_instr_decode_fixtures.h (copied
alongside this script; same bytes as the read-only stock tree) into the
decode deck inputs: "hw1 hw2" decimal, one line per stock fixture
(4620 cases: per-opcode patterns with random field bits + fully-random
hw1/hw2 pairs incl. the no-match path).  The golden is the stock decode
probe's canonical line per pair (oracle/build.sh step 3)."""
import re, pathlib
here = pathlib.Path(__file__).resolve().parent
src = (here / "cpu_instr_decode_fixtures.h").read_text()
rows = re.findall(
    r'\{ (\d+)u, (\d+)u, (true|false), (NULL|"[^"]*"), \d+, (?:true|false), '
    r'(?:true|false),\s*\d+u?,\s*(?:true|false),\s*\d+u?, \d+, \d+, \d+, \{.*?\} \}',
    src)
assert rows, "no fixtures parsed"
out = here / ".." / ".." / "tests" / "fixtures" / "decode_pairs.txt"
out.write_text("\n".join(f"{h1} {h2}" for h1, h2, *_ in rows) + "\n")
print(f"harvested {len(rows)} pairs -> {out}")
