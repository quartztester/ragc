#!/usr/bin/env python3
"""row-15 OPEN-arm measurement (ragc #48): stock yaHALMAT2 interp.c
`case OP_*:` arms vs arms DISPATCHED by the Rust loader.

Method (documented in yashuttle-halmat-loader/NOTES.md, sw-155-ops2-q12
section):
  stock  = unique `case OP_X:` labels in stock interp.c (179)
  landed = OP_X appears in loader src/ in a MATCH-DISPATCH position:
           `OP_X =>`, `OP_X |`, `| OP_X` (const definitions, comments and
           prose excluded — unlike the earlier recon regex which counted
           bare OP_ tokens and miscounted SFAR/EDCL as landed)
  open   = stock - landed
Receipt: open == 0 closes #48 row 15.

usage: open_arms.py <path-to-stock-interp.c> <path-to-yashuttle-halmat-loader>
"""
import re
import sys

interp_c, loader = sys.argv[1], sys.argv[2]
stock = sorted(set(re.findall(r"case (OP_[A-Z0-9_]+):", open(interp_c).read())))

src = []
import os
for root, _, files in os.walk(os.path.join(loader, "src")):
    for f in files:
        if f.endswith(".rs"):
            src.append(open(os.path.join(root, f), errors="replace").read())

landed = set()
for name in stock:
    pat = re.compile(
        rf"\b{name}\b(?=\s*(?:\||=>))|\|\s*\b{name}\b(?=\s*(?:\||=>|\n\s*\|))"
    )
    for t in src:
        body = "\n".join(
            l for l in t.splitlines()
            if not re.match(r"\s*(pub )?const " + name + r"\b", l)
            and not l.strip().startswith(("//", "//!", "///"))
        )
        if pat.search(body):
            landed.add(name)
            break

open_arms = sorted(set(stock) - landed)
print(f"stock arms: {len(stock)}  landed: {len(landed)}  OPEN: {len(open_arms)}")
if open_arms:
    print("open:", " ".join(n[3:] for n in open_arms))
sys.exit(0 if not open_arms else 1)
