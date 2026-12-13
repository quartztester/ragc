#!/usr/bin/env python3
"""sw-122 (batch 95) C055 survivor triage: symtab labels -> C055-unique ->
self-contained size 4-14 roots. Prints survivors sorted by size."""
import os
import re
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import struct

SCRATCH = "/home/erik/.hermes/cache/scratch/c055b95"
LEDGER = os.path.dirname(os.path.abspath(__file__)) + "/porting_ledger.py"

# --- exclusion name sets (EXACT names, per batch-94 hygiene rule) ---
ns = {"__name__": "ledger", "__file__": LEDGER}
# stub out main-guard side effects: read file, exec only assignments
src = open(LEDGER).read()
m = re.search(r"^if __name__", src, re.M)
exec(compile(src[: m.start()] if m else src, LEDGER, "exec"), ns)
EXCL = set()
for k in ("PORTED", "SHARED_VERBATIM", "SHARED_ALIAS_ONLY", "C055_PORTED", "OPS"):
    v = ns.get(k)
    if isinstance(v, (set, dict)):
        EXCL |= set(v)
# master cull comment blocks: all ALLCAPS tokens inside '#'-comment lines
for line in src.splitlines():
    s = line.strip()
    if s.startswith("#"):
        EXCL |= set(re.findall(r"\b[A-Z][A-Z0-9/+\-]{2,}\b", s))
print(f"# exclusion tokens: {len(EXCL)}", file=sys.stderr)

# --- L131 label set (exact dedup per batch 94) ---
L131 = set()
for f in os.listdir("/home/erik/workspace/agc-tools-virtualagc/Luminary131"):
    if f.endswith(".agc"):
        for line in open("/home/erik/workspace/agc-tools-virtualagc/Luminary131/" + f, errors="replace"):
            mm = re.match(r"^([A-Z][A-Z0-9/+\-.]*)\s+\S", line)
            if mm:
                L131.add(mm.group(1))

# --- symtab code labels ---
d = open(SCRATCH + "/MAIN.agc.symtab", "rb").read()
n_sym, n_line = struct.unpack_from("<ii", d, 1024)
rem = len(d) - 1032
assert rem == 292 * n_sym + 272 * n_line, "symtab stride drift"
labels = {}
for i in range(n_sym):
    off = 1032 + i * 292
    name = d[off + 1:off + 12].split(b"\0")[0].decode("ascii", "replace")
    flags, val, _syl, typ = struct.unpack_from("<iiii", d, off + 12)
    era = (flags >> 15) & 1
    fixed = (flags >> 16) & 1
    unb = (flags >> 17) & 1
    banked = (flags >> 18) & 1
    if era or not (fixed or banked):
        continue
    sreg = (flags >> 3) & 0xFFF
    fn = d[off + 28:off + 285].split(b"\0")[0].decode("ascii", "replace")
    line = struct.unpack_from("<I", d, off + 288)[0]
    if banked:
        fb = (flags >> 22) & 0x1F
        sup = (flags >> 27) & 1
        bank = fb + 0o10 * sup
    else:
        bank = 2 if sreg < 0o6000 else 3
    labels.setdefault(name, []).append((bank, sreg, os.path.basename(fn), line))

# --- .agc section bodies ---
SAFE_MNEM = {
    "CA","CA*","CAF","CS","CS*","CSV","TS","TS*","XCH","CCS","CCS*","AD","AD*","SU",
    "MASK","MATCH","TC","TCF","BZF","SZF","SZS","LXCH","QXCH","EXCH","INDEX",
    "DCS","DAS","DXCH","DCA","MP","DV","ADS","SUS","MXV","EXTEND","CLEAR","OVERFLOW",
}
DANGER = {"WRITE","RAND","WOR","WAND","WRE","BANKCALL","WAITLIST","VICTOR"}
out = []
seen_files = {}
def lines_of(fn):
    if fn not in seen_files:
        p = os.path.join(SCRATCH, fn)
        seen_files[fn] = open(p, errors="replace").read().splitlines() if os.path.exists(p) else []
    return seen_files[fn]

for name, ents in sorted(labels.items()):
    if name in L131 or name in EXCL:
        continue
    bank, win, fn, line = ents[0]
    ls = lines_of(fn)
    if line < 1 or line > len(ls):
        continue
    body = []
    ok = True
    words = 0
    exit_seen = False
    for l in ls[line - 1:]:
        if body and l[:1] and not l[0].isspace():
            break  # next col-1 label
        s = l.split("#")[0].rstrip()
        if not s.strip():
            continue
        parts = s.split()
        col1 = not l[0].isspace()
        if col1 and len(parts) == 1:
            continue  # bare label line
        mn = parts[1] if col1 else parts[0]
        mn = mn.replace("$", "").upper()
        if mn in ("OCT", "DEC", "EQUALS", "BN", "VN", "RN", "PT", "SETLOC", "BANK",
                  "EBANK=", "COUNT", "ERASE", "EXTBANK", "SUPERBANK", "2CADR", "END",
                  "TC", "TS"):
            if mn not in ("TC", "TS"):
                ok = False  # data/pseudo in body
                break
        if mn in ("RELUS", "OVERFLOW") or mn not in SAFE_MNEM:
            ok = False
            break
        if any(dr in mn for dr in DANGER):
            ok = False
            break
        operand = parts[2] if (col1 and len(parts) > 2) else (parts[1] if len(parts) > 1 else "")
        ext_target = operand and not operand.isdigit() and operand.replace("+", "").replace("-", "").isalnum() and "=" not in mn
        body.append((mn, operand))
        words += 1
        if mn == "EXTEND":
            continue
        if mn == "TC" and operand in ("RESUME", "TASKOVER", "2", "3"):
            exit_seen = True
            break
        if mn == "TCF" and operand in ("RESUME",):
            exit_seen = True
            break
        if words > 30:
            ok = False
            break
    if not ok or not exit_seen or not (4 <= words <= 14):
        continue
    # external target check: every jump target must be inside body labels or RESUME/TASKOVER
    local = {ls[line - 1].split()[0]} if False else None
    bad = False
    for mn, op in body:
        if mn in ("TC", "TCF", "BZF", "SZF", "SZS") and op and not op.lstrip("+-").isdigit():
            if op not in ("RESUME", "TASKOVER"):
                bad = True
    if bad:
        continue
    out.append((words, name, fn, bank, oct(win), len(body)))

out.sort()
for w, n, fn, bank, win, bl in out:
    print(f"{w:3}w  {n:24} {fn}:{bank:#o}:{win}  bodylines={bl}")
print(f"# survivors 4-14w: {len(out)}", file=sys.stderr)
