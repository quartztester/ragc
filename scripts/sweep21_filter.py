#!/usr/bin/env python3
import os, re
PAL = os.path.expanduser("~/workspace/agc-tools-virtualagc/Luminary131")
rows = [l.split() for l in open("/home/erik/.hermes/cache/scratch/sweep21.txt") if l.strip()]
BAN = re.compile(r"\b(BANKCALL|BOL|BOOTS|OPT2SUB|INTPRET|INTVDR|GQORGO|DOWNOCCUPY)\b")
TAIL = re.compile(r"\b(RESUME|EXIT|TC\s+Q$|TC\s+RESUME|TC\s+TASKOVER|TC\s+ENDFIND|TC\s+SVCT3|RETURN|GOEXIT|EXIT\b)")
def section(f, name):
    f = f if f.endswith(".agc") else next(x for x in os.listdir(PAL) if x.startswith(f))
    lines = open(os.path.join(PAL, f)).read().splitlines()
    start = None
    labels = []
    for i, l in enumerate(lines):
        if l and not l[0].isspace() and not l.startswith("#"):
            toks = l.split("#")[0].split()
            if toks:
                labels.append((toks[0], i))
    idx = [k for k, (nm, i) in enumerate(labels) if nm == name]
    if not idx: return None
    k = idx[0]
    end = labels[k+1][1] if k+1 < len(labels) else len(lines)
    return lines[labels[k][1]:end]
out = []
for r in rows:
    n = int(r[0]); name = r[1]; f = r[2]
    bank, win, entry, via = r[3], r[4], r[6], " ".join(r[7:])
    if n > 10: continue
    if "P51-P53" in f: continue
    sec = section(f, name)
    if sec is None: continue
    code = []
    for l in sec:
        b = l.split("#")[0].rstrip()
        if not b.strip(): continue
        toks = b.split()
        mn = toks[1].rstrip("$*").upper() if (not l[0].isspace() and len(toks) > 1) else toks[0].rstrip("$*").upper()
        if len(toks) >= 2 and not l[0].isspace():
            code.append((mn, b.strip()))
        elif not l[0].isspace():
            code.append((mn, b.strip()))
    if not code: continue
    mns = [m for m, _ in code]
    if any(m in ("OCT","DEC","EQU","CONSTANT","BN","VN","RN","PT","EQUALS","RESERVED","ADR","TC") and m in ("OCT","DEC","EQU","CONSTANT","BN","VN","RN","PT","EQUALS","RESERVED","ADR") for m in mns):
        continue
    full = " ".join(t for _, t in code)
    if BAN.search(full): continue
    lastm, lastt = code[-1]
    # tail must terminate or self-loop
    ok_tail = lastm in ("RESUME","EXIT") or re.match(r"TC\s+(Q|RESUME|TASKOVER|ENDFIND|SVCT3)$", lastt[len(lastm):].strip() if False else lastt[2:].strip()) or lastm in ("BZMF","BZF","SZF","SZS","CCS","TCF","INDEX")
    # external TC targets unported? count distinct TC targets outside section
    ext = set(re.findall(r"\bTC\s+([A-Z0-9+.,/%-]+)", full))
    out.append((len(code), name, f, bank, entry, lastt, ",".join(sorted(ext))))
out.sort()
for t in out[:90]:
    print(f"{t[0]:3d} {t[1]:12s} {t[2][:38]:38s} {t[3]} {t[4]} tail[{t[5]}] ext[{t[6]}]")
