#!/usr/bin/env python3
import os, re
PAL = os.path.expanduser("~/workspace/agc-tools-virtualagc/Luminary131")
rows = [l.split() for l in open("/home/erik/.hermes/cache/scratch/sweep21.txt") if l.strip()]
def fullfile(f):
    return f if f.endswith(".agc") else next(x for x in os.listdir(PAL) if x.startswith(f))
def section(f, name):
    lines = open(os.path.join(PAL, f)).read().splitlines()
    labels = []
    for i, l in enumerate(lines):
        if l and not l[0].isspace() and not l.startswith("#"):
            toks = l.split("#")[0].split()
            if toks: labels.append((toks[0], i))
    idx = [k for k, (nm, _) in enumerate(labels) if nm == name]
    if not idx: return None, None
    k = idx[0]
    end = labels[k+1][1] if k+1 < len(labels) else len(lines)
    return lines[labels[k][1]:end], labels[k][1]+1
out = []
for r in rows:
    n = int(r[0]); name = r[1]; f = fullfile(r[2])
    bank, entry, via = r[3], r[6], r[7]
    if not (2 <= n <= 9): continue
    if "P51-P53" in f or name[0] in "+-": continue
    sec, ln = section(f, name)
    if sec is None: continue
    code = []
    for l in sec:
        b = l.split("#")[0].rstrip()
        if not b.strip(): continue
        toks = b.split()
        if not l[0].isspace() and len(toks) >= 2:
            code.append((toks[1].rstrip("$*").upper(), b))
        elif l[0].isspace():
            code.append((toks[0].rstrip("$*").upper(), b))
    if not code: continue
    if any(m in ("OCT","DEC","EQU","CONSTANT","BN","VN","RN","PT","EQUALS","RESERVED","ADR","EVEN") for m,_ in code): continue
    full = "\n".join(t for _, t in code)
    if re.search(r"\bBANKCALL\b", full): continue
    lastm, lastt = code[-1]
    tailtxt = lastt.split()[-1] if lastm == "TC" else ""
    if not (lastm in ("RESUME","EXIT") or (lastm=="TC" and tailtxt in ("Q","RESUME","TASKOVER","ENDFIND","SVCT3","LONGCALL"))):
        continue
    out.append((len(code), name, f, bank, entry, f))
    print(f"=== {name}  {f}:{ln}  {len(code)} instrs  {bank} {entry}")
    for _, t in code: print("   ", t.strip())
