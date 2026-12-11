#!/usr/bin/env python3
"""sw-93 probe: dump rope machine words, engine decode (EXTEND latch = prev word 0o6)."""
import sys
sys.path.insert(0, "scripts")
import rom_locate as rl

rows = rl.load_rows("ragc-ropes/res/LUMINARY131.ROM")
ROWMAP = {2: 0, 3: 1, 0: 2, 1: 3}
def rowof(b): return ROWMAP.get(b, b)

def dec(w, ext):
    op = (w >> 12) & 7
    exb = (w & 0o6000) >> 10
    k = w & 0o7777
    if ext:
        if op == 0: return f"EXT IO k={k:04o}"
        if op == 1: return ("EXT DV" if exb == 0 else "EXT BZF") + f" k={k:04o}"
        if op == 2: return ["EXT MSU","EXT QXCH","EXT AUG","EXT DIM"][exb] + f" k={k:04o}"
        if op == 3: return f"EXT DCA k={k:04o}"
        if op == 4: return f"EXT DCS k={k:04o}"
        if op == 5: return ("RESUME" if k == 0o17 else "EXT INDEX") + f" k={k:04o}"
        if op == 6: return ("EXT SU" if exb == 0 else "EXT BZMF") + f" k={k:04o}"
        return f"EXT MP k={k:04o}"
    if op == 0:
        return "TC " + {3: "RELINT", 4: "INHINT", 6: "EXTEND"}.get(k, f"{k:04o}")
    if op == 1: return ("CCS" if exb == 0 else "TCF") + f" k={k:04o}"
    if op == 2: return ["DAS","LXCH","INCR","ADS"][exb] + f" k={k:04o}"
    if op == 3: return f"CA k={k:04o}"
    if op == 4: return f"CS k={k:04o}"
    if op == 5:
        if exb == 0: return ("RESUME" if k == 0o17 else "INDEX") + f" k={k:04o}"
        return ["","DXCH","TS","XCH"][exb] + f" k={k:04o}"
    if op == 6: return f"AD k={k:04o}"
    return f"MASK k={k:04o}"

ROOTS = {
    "PEGI":    (0o16, 0o3304, 30),
    "ALGORTHM":(0o21, 0o3142, 34),
    "CDUWXFR": (0o30, 0o3431, 34),
    "VUPDAT":  (0o33, 0o3375, 34),
}
import json
res = {}
for name, (b, ent, n) in ROOTS.items():
    row = rows[rowof(b)]
    off = ent - 0o2000
    lines = []
    words = []
    ext = False
    for j in range(n):
        w = row[off + j]
        words.append(w)
        lines.append(f"  {ent+j:04o} {w:06o}  {dec(w, ext)}")
        ext = (w == 0o6)
    print(f"=== {name} fb{b:03o} entry {ent:04o} ({n}w shown, last {ent+n-1:04o})")
    print("\n".join(lines))
    res[name] = {"fb": b, "entry": ent, "words": words}
open('/home/erik/.hermes/cache/scratch/ragc-sw93/words93.json','w').write(json.dumps(res))
