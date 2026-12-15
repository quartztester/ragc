#!/usr/bin/env python3
"""Assert each vendored corpus .hal recomputed sha256+size == provenance.tsv.
Usage: python3 check_provenance.py -> exit 1 on any mismatch."""
import sys, os, hashlib
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
fail = 0
with open(f"{here}/provenance.tsv") as f:
    hdr = f.readline().rstrip("\n").split("\t")
    ih, ib = hdr.index("sha256"), hdr.index("bytes")
    for line in f:
        row = line.rstrip("\n").split("\t")
        name = row[0]
        data = open(f"{here}/{name}", "rb").read()
        actual = hashlib.sha256(data).hexdigest()
        if actual == row[ih] and len(data) == int(row[ib]): print(f"HASH-OK: {name}")
        else:
            print(f"HASH-DIVERGE: {name}\n  expected: {row[ih]} {row[ib]}b\n  actual:   {actual} {len(data)}b")
            fail = 1
sys.exit(fail)
