#!/usr/bin/env python3
"""Harvest test/cpu_instr_decode_fixtures.h (JS-reference fixtures) into:
  tests/fixtures/decode_pairs.txt   "hw1 hw2" decimal, one per fixture
  tests/fixtures/decode_fixtures.tsv  full expectations, for the Rust
        semantic test (nm/len/extended/ia/ii/addrWidth/opType/fields).
Run from the crate root after updating the harvested header."""
import re, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
src = (root / "tests/fixtures/cpu_instr_decode_fixtures.h").read_text()
rows = re.findall(
    r'\{ (\d+)u, (\d+)u, (true|false), (NULL|"[^"]*"), (\d+), (true|false), '
    r'(true|false),\s*(\d+)u?,\s*(true|false),\s*(\d+)u?, (\d+), (\d+), (\d+), \{(.*?)\} \}',
    src)
assert rows, "no fixtures parsed"
pairs, tsv = [], []
for hw1, hw2, matched, nmraw, ln, ext, hia, ia, hii, ii, aw, ot, fc, fields in rows:
    nm = nmraw.strip('"')
    pairs.append(f"{hw1} {hw2}")
    kv = re.findall(r"\{'(.)', (-?\d+)u\}", fields)
    assert len(kv) == int(fc), f"field count mismatch at {hw1},{hw2}"
    # C stores field vals in uint32_t: `-2u` == 4294967294
    fstr = ",".join(f"{c}={int(v) & 0xffffffff}" for c, v in kv)
    tsv.append("\t".join([hw1, hw2, matched, nm, ln, ext, hia, ia, hii, ii,
                          aw, ot, fstr]))
(root / "tests/fixtures/decode_pairs.txt").write_text("\n".join(pairs) + "\n")
(root / "tests/fixtures/decode_fixtures.tsv").write_text("\n".join(tsv) + "\n")
print(f"harvested {len(rows)} fixtures")
