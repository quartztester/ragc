#!/usr/bin/env python3
"""sweep66 triage v2: widened — tolerate interleaved word-data (flag DATA-EXEC),
drop NOVAC-macro sections, same dead-tail/head-tc culled shapes."""
import os, re, sys

REPO = "/home/erik/.hermes/cache/scratch/ragc-sw68"
PAL = os.path.expanduser("~/workspace/agc-tools-virtualagc/Luminary131")

src = open(REPO + "/scripts/porting_ledger.py").read()
ns = {}
exec(compile(src.split("if __name__")[0], "ledger", "exec"), ns)
PORTED = set(ns["PORTED"])

REAL = set("""TC TCF TS CA CAF AUG CC CCS CS SU MP DV AD ADS
BZMF BZF INDEX EXTEND ZL RS DC DCS RUS TT TL TLX MASK INHINT
READ WOR WAND ROR DZ DSU COMP DCA DAS CAE DTCB
XCH LXCH DXCH QXCH""".split())
EXT = set("READ WOR WAND ROR DCS DXCH BZMF SU AUG MASK TC QXCH DCA DAS".split())
DATA = set("OCT ECADR DEC CONSTANT".split())
DIRECT = set("EQUALS COUNT SETLOC BANK LABEL TAG VC RESERVE VAD REM END EBANK= VCENTER".split())
MACRO = set("""VLOAD VSTORE VADD VSUB VAD VMP VD VSUB2 LOAD STORE CALL BANKCALL
RETURN EXIT OGC TAXI PUSH POP GOTO TIX CLEAR LEFT RIGHT SCALE MASKAD MASKDS
DLOAD DSTORE DMASK LAMP""".split())
BADTOK = re.compile(r"NOVAC|VECT|MPAC|INTERPRET|DUMMY|^INT$|CALL|EXCP")

def tok0(l):
    t = l.split("#")[0].split()
    return t[0] if t else None

def sections(path):
    lines = open(path).read().splitlines()
    labs = []
    for i, l in enumerate(lines):
        if not l or l[0].isspace() or l.startswith("#"):
            continue
        p = l.split("#")[0].split()
        if not p:
            continue
        if len(p) >= 2 and p[1].rstrip("$*").upper() in REAL:
            labs.append((p[0], i))
        elif len(p) == 1:
            for j in range(i + 1, min(i + 3, len(lines))):
                b = lines[j].split("#")[0]
                if b.strip():
                    p2 = b.split()
                    if not lines[j][0].isspace() and len(p2) >= 2 and p2[1].rstrip("$*").upper() in REAL:
                        labs.append((p[0], i))
                    break
    out = {}
    for k, (name, i) in enumerate(labs):
        end = labs[k + 1][1] if k + 1 < len(labs) else len(lines)
        out[name] = (i, end)
    return lines, out

rows = []
for line in open("/home/erik/.hermes/cache/scratch/sweep68_cands.txt"):
    m = re.match(r"\s*(\d+)\s+(\S+)\s+(.*?agc)\s+bank (\S+) win (\S+) entry (\S+)", line)
    if not m:
        continue
    n, name, f, bank, win, entry = m.groups()
    if name in PORTED:
        continue
    if not os.path.exists(os.path.join(PAL, f)):
        continue
    lines, secs = sections(os.path.join(PAL, f))
    if name not in secs:
        continue
    i, end = secs[name]
    body = []   # (op, args, ext)
    flags = []
    ext_next = False
    internal = set()
    bad = None
    for l in lines[i:end]:
        code = l.split("#")[0]
        if not code.strip():
            continue
        toks = code.split()
        if not l[0].isspace():
            internal.add(toks[0])
            toks = toks[1:]
        if not toks:
            continue
        op = toks[0].rstrip("$*").upper().replace("=", "")
        args = toks[1:]
        if op in DIRECT:
            continue
        if op in MACRO or BADTOK.search(code.split("#")[0].split("#")[0]) and BADTOK.search(code):
            pass
        if op in MACRO:
            bad = f"macro {op}"
            break
        if op in DATA:
            if body:
                flags.append("DATA-EXEC")
            continue
        for t in args:
            if BADTOK.search(t):
                bad = f"blacklist {t}"
                break
            if t in MACRO:
                bad = f"macro-arg {t}"
                break
        if bad:
            break
        if op not in REAL:
            # unknown op token: count as executed data word if after body
            if body:
                flags.append("DATA-EXEC")
            continue
        if op in EXT and op not in REAL and not ext_next:
            flags.append(f"extop-noextend:{op}")
        if op == "DXCH" and args and args[0] in ("Z",):
            flags.append("CHAIN:DXCHZ")
        if op == "TS" and args and args[0] == "0":
            flags.append("TS0")
        if op == "INDEX":
            flags.append("INDEX")
        ext_next = (op == "EXTEND")
        body.append((op, args, ext_next))
    if bad or len(body) < 15 or len(body) > 30:
        continue
    ops = [op for op, _, _ in body]
    last = len(body) - 1
    if ops[0] in ("TC", "TCF"):
        flags.append("HEAD-TC(dead-tail)")
    for k, op in enumerate(ops):
        if op in ("TC", "TCF") and k != last:
            prev = body[k - 1][0] if k else None
            if prev not in ("CCS", "BZF", "BZMF", "TS", "EXTEND"):
                flags.append("DEADTAIL")
    lands = set()
    for k, (op, args, e) in enumerate(body):
        if op in ("TC", "TCF", "BZF", "BZMF") and args:
            t = args[0].split("+")[0].split("-")[0]
            if t not in internal and t not in ("A", "Q", "L") and not t.isdigit():
                lands.add(t)
    if "HEAD-TC(dead-tail)" in flags or "DEADTAIL" in flags or "CHAIN:DXCHZ" in flags:
        verdict = "CULL"
    else:
        verdict = "OK"
    arith = sum(1 for op, _, _ in body if op in
        ("AD SU MP DV DSU DZ CCS CS CA CAF AUG XCH LXCH QXCH ZL TT TL TLX MASK INDEX TS DCA DAS DCS CC").split())
    rows.append((verdict, -arith, len(body), name, f, bank, entry,
                 sorted(lands), flags, "/".join(ops)))
rows.sort()
for v, na, n, name, f, bank, entry, lands, flags, o in rows:
    if v == "OK":
        print(f"{name:12s} n={n:2d} arith={-na:2d} b{bank} @{entry} {f[:36]:36s} lands={','.join(lands) if lands else '-'} {';'.join(flags)} ops={o}")
print(f"# OK={sum(1 for r in rows if r[0]=='OK')} CULL={sum(1 for r in rows if r[0]=='CULL')}", file=sys.stderr)
