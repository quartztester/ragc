#!/usr/bin/env python3
"""sw-125 (batch 98) Luminary099 triage-v3 full census: ALL symtab L099-unique
labels (exact-name dedup vs Luminary131 + Luminary116 + Comanche055 source
labels and PORTED/C055_PORTED/L116_PORTED/SHARED/cull blocks), full
relative-operand resolution, landing-aware exit (terminal TC/TCF/BZF to
RESUME/TASKOVER or ANY symtab fixed label >= 0o4000), WOR in IO bucket.
Emits funnel counts + survivors sorted by size."""
import os
import re
import struct

SCRATCH = "/home/erik/.hermes/cache/scratch/l099_build"
VA = "/home/erik/workspace/agc-tools-virtualagc"
LEDGER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "porting_ledger.py")

ns = {"__name__": "ledger", "__file__": LEDGER}
src = open(LEDGER).read()
m = re.search(r"^if __name__", src, re.M)
exec(compile(src[: m.start()] if m else src, LEDGER, "exec"), ns)
EXCL = set()
for k in ("PORTED", "SHARED_VERBATIM", "SHARED_ALIAS_ONLY", "C055_PORTED",
          "L116_PORTED", "L099_PORTED", "OPS"):
    v = ns.get(k)
    if isinstance(v, (set, dict)):
        EXCL |= set(v)
for line in src.splitlines():
    s = line.strip()
    if s.startswith("#"):
        EXCL |= set(re.findall(r"\b[A-Z][A-Z0-9/+\-]{2,}\b", s))

OTHER = set()
for D in ("Luminary131", "Luminary116", "Comanche055"):
    for f in os.listdir(VA + "/" + D):
        if f.endswith(".agc"):
            for line in open(VA + "/" + D + "/" + f, errors="replace"):
                mm = re.match(r"^([A-Za-z0-9][A-Za-z0-9/+\-.,*']*)\s+\S", line)
                if mm:
                    OTHER.add(mm.group(1))

d = open(SCRATCH + "/MAIN.agc.symtab", "rb").read()
n_sym, n_line = struct.unpack_from("<ii", d, 1024)
assert len(d) - 1032 == 292 * n_sym + 272 * n_line, "symtab stride drift"
labels = {}
FIXED4K = set()
for i in range(n_sym):
    off = 1032 + i * 292
    name = d[off + 1 : off + 12].split(b"\0")[0].decode("ascii", "replace")
    flags, val, _syl, typ = struct.unpack_from("<iiii", d, off + 12)
    era = (flags >> 15) & 1
    fixed = (flags >> 16) & 1
    banked = (flags >> 18) & 1
    if era or not (fixed or banked):
        continue
    sreg = (flags >> 3) & 0xFFF
    fixed4k = bool(fixed) and sreg >= 0o4000
    if fixed4k:
        FIXED4K.add(name)
    if banked:
        bank = ((flags >> 22) & 0x1F) + 0o10 * ((flags >> 27) & 1)
    else:
        bank = 2 if sreg < 0o6000 else 3
    fn = d[off + 28 : off + 285].split(b"\0")[0].decode("ascii", "replace")
    line = struct.unpack_from("<I", d, off + 288)[0]
    labels.setdefault(name, []).append((bank, sreg, fixed4k, os.path.basename(fn), line))

for lbl in ("RESUME", "TASKOVER"):
    for bank, win, f4, fn, ln in labels.get(lbl, []):
        print(f"# {lbl} = 0o{win:o} (fixed4k={f4}) {fn}:{ln}")

SAFE_MNEM = {
    "CA","CA*","CAF","CS","CS*","CSV","TS","TS*","XCH","CCS","CCS*","AD","AD*","SU",
    "MASK","MATCH","TC","TCF","BZF","SZF","SZS","LXCH","QXCH","EXCH","INDEX",
    "DCS","DAS","DXCH","DCA","MP","DV","ADS","SUS","MXV","EXTEND","CLEAR","OVERFLOW",
}
DANGER = {"WRITE", "RAND", "WAND", "WRE", "BANKCALL", "WAITLIST", "VICTOR"}
IO_OBS = {"WOR"}
DATA_HEAD = ("OCT","DEC","EQUALS","BN","VN","RN","PT","SETLOC","BANK","EBANK=",
             "COUNT","ERASE","EXTBANK","SUPERBANK","2CADR","TS","TC")
DATA_BODY = ("OCT","DEC","EQUALS","BN","VN","RN","PT","SETLOC","BANK","EBANK=",
             "COUNT","ERASE","EXTBANK","SUPERBANK","2CADR","END")

out = []
io_bucket = []
stats = {
    "symtab_code_labels": 0, "l099_unique": 0, "excl_or_other": 0,
    "no_source": 0, "data_head": 0, "selfcheck_ok": 0, "danger": 0,
    "pseudo_data_body": 0, "unknown_mnem": 0, "no_exit": 0, "too_long": 0,
    "rel_jump_out": 0, "ext_label_jump": 0, "survivors": 0,
}

seen_files = {}
def lines_of(fn):
    if fn not in seen_files:
        p = os.path.join(SCRATCH, fn)
        seen_files[fn] = open(p, errors="replace").read().splitlines() if os.path.exists(p) else []
    return seen_files[fn]

for name, ents in sorted(labels.items()):
    stats["symtab_code_labels"] += 1
    if name in OTHER or name in EXCL:
        stats["excl_or_other"] += 1
        continue
    stats["l099_unique"] += 1
    bank, win, self_fixed, fn, line = ents[0]
    ls = lines_of(fn)
    if line < 1 or line > len(ls):
        stats["no_source"] += 1
        continue
    head = ls[line - 1]
    hp = head.split("#")[0].split()
    if len(hp) >= 2 and hp[1].upper() in DATA_HEAD:
        stats["data_head"] += 1
        continue
    stats["selfcheck_ok"] += 1
    body = []
    words = 0
    exit_seen = False
    exit_ops = []
    why = None
    for l in ls[line:]:
        if l[:1] and not l[0].isspace():
            break
        s = l.split("#")[0].rstrip()
        if not s.strip():
            continue
        parts = s.split()
        mn = parts[0].replace("$", "").upper()
        if mn in DATA_BODY:
            why = "pseudo_data_body"
            break
        has_io = False
        if mn in DANGER:
            why = "danger"
            break
        if mn in IO_OBS:
            has_io = True
        if mn not in SAFE_MNEM:
            why = "unknown_mnem"
            break
        operand = parts[1] if len(parts) > 1 else ""
        body.append((mn, operand, has_io))
        words += 1
        if mn == "EXTEND":
            continue
        if mn in ("TC", "TCF", "BZF") and operand in ("RESUME", "TASKOVER"):
            exit_seen = True
            exit_ops.append((mn, operand))
            break
        # landing-aware: terminal jump to ANY fixed >=0o4000 label retires
        if mn in ("TC", "TCF", "BZF") and operand in FIXED4K:
            exit_seen = True
            exit_ops.append((mn, operand))
            break
        # TC Q retires PC := Q (seed a fixed >=0o4000 sentinel in Q)
        if mn == "TC" and operand == "Q":
            exit_seen = True
            exit_ops.append((mn, "Q"))
            break
        if words > 30:
            why = "too_long"
            break
    if why:
        stats[why] += 1
        continue
    if not exit_seen:
        stats["no_exit"] += 1
        continue
    bad = None
    for i, (mn, op, io) in enumerate(body):
        if mn in ("TC", "TCF", "BZF", "SZF", "SZS") and op:
            if op[0] in "+-":
                n = int(op[1:] or "0", 8)
                tgt = win + i + (n if op[0] == "+" else -n)
                if not (win <= tgt < win + len(body)):
                    bad = "rel_jump_out"
                    break
            elif op.isdigit():
                tgt = int(op, 8)
                if not (win <= tgt < win + len(body)):
                    bad = "rel_jump_out"
                    break
            elif op not in ("RESUME", "TASKOVER", "Q") and op not in FIXED4K:
                bad = "ext_label_jump"
                break
    if bad:
        stats[bad] += 1
        continue
    stats["survivors"] += 1
    rec = (words, name, fn, bank, oct(win), exit_ops)
    (io_bucket if any(b[2] for b in body) else out).append(rec)

out.sort()
io_bucket.sort()
print("== sw-125 triage-v3 census (all L099-unique code labels) ==")
for k, v in stats.items():
    print(f"{k:22} {v}")
print(f"survival rate: {stats['survivors']}/{stats['l099_unique']} "
      f"= {stats['survivors']/max(1,stats['l099_unique']):.1%} of unique, "
      f"{stats['survivors']}/{stats['selfcheck_ok']} = {stats['survivors']/max(1,stats['selfcheck_ok']):.1%} of selfcheck-OK")
PLAIN_CAP, IO_CAP = 80, 30
print(f"== plain survivors (<=30w): {len(out)} (showing first {PLAIN_CAP}) ==")
for w, n, fn, bank, win, ex in out[:PLAIN_CAP]:
    print(f"{w:3}w  {n:24} {fn}:{bank:#o}:{win}  exit={'/'.join(f'{m} {o}' for m,o in ex)}")
print(f"== IO-observable bucket (WOR ch-ORder): {len(io_bucket)} (showing first {IO_CAP}) ==")
for w, n, fn, bank, win, ex in io_bucket[:IO_CAP]:
    print(f"{w:3}w  {n:24} {fn}:{bank:#o}:{win}  exit={'/'.join(f'{m} {o}' for m,o in ex)}")
