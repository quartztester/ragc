#!/usr/bin/env python3
"""List shortest routines (runs between col-1 labels) per module.
Usage: short_routines.py <dir> <max-lines> [file-regex]"""
import re, sys, os
DECL = set("EQUALS CONSTANT TC= TCF= TS= == BANK SETLOC COUNT* BLOCK TAG BS ENTRY END PROMOTE DETAIL DEFINT EXTERN".split())
def runs(path):
    out, curlab, body, ln0 = [], None, [], 0
    for i, raw in enumerate(open(path, encoding='utf-8', errors='replace'), 1):
        if re.match(r'^##|^###', raw): continue
        if raw.lstrip().startswith('#'): continue
        m = re.match(r'^([A-Za-z$%+][\w$%+.,\'-]*)?\s+(\S+)(.*)', raw.rstrip())
        if not m: continue
        lab, op, rest = m.groups()
        if op in DECL or op.startswith('.'):
            if lab and body:
                pass
            continue
        if lab:
            if curlab is not None:
                out.append((curlab, ln0, body))
            curlab, ln0, body = lab, i, [(op, rest)]
        elif curlab is not None:
            body.append((op, rest))
    if curlab: out.append((curlab, ln0, body))
    return out
d, maxn = sys.argv[1], int(sys.argv[2])
pat = re.compile(sys.argv[3]) if len(sys.argv) > 3 else None
for fn in sorted(os.listdir(d)):
    if not fn.endswith('.agc') or (pat and not pat.search(fn)): continue
    for lab, ln0, body in runs(os.path.join(d, fn)):
        if 0 < len(body) <= maxn:
            txt = ' | '.join(f"{op}{rest.split('#')[0].rstrip()}" for op, rest in body)
            print(f"{fn}:{ln0}\t{lab}({len(body)})\t{txt[:160]}")
