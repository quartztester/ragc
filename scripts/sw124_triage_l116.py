#!/usr/bin/env python3
"""sw-124 (batch 97) Luminary116 triage-v3 full census: ALL symtab L116-unique
labels, full relative-operand resolution (TC/TCF/BZF/SZF/SZS +/-N resolved
against the word's own cell), size band widened to <=30w (bounded-loop
shapes allowed), ch12-style WOR kept in a separate IO-observable bucket.
Emits funnel counts (unported -> selfcheck-OK -> triage-OK) + survivors."""
import os
import re
import struct
import sys

SCRATCH = "/home/erik/.hermes/cache/scratch/sw124_build/Luminary116"
LEDGER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "porting_ledger.py")

ns = {"__name__": "ledger", "__file__": LEDGER}
src = open(LEDGER).read()
m = re.search(r"^if __name__", src, re.M)
exec(compile(src[: m.start()] if m else src, LEDGER, "exec"), ns)
EXCL = set()
for k in ("PORTED", "SHARED_VERBATIM", "SHARED_ALIAS_ONLY", "C055_PORTED", "L116_PORTED", "OPS"):
    v = ns.get(k)
    if isinstance(v, (set, dict)):
        EXCL |= set(v)
for line in src.splitlines():
    s = line.strip()
    if s.startswith("#"):
        EXCL |= set(re.findall(r"\b[A-Z][A-Z0-9/+\-]{2,}\b", s))

L131 = set()
for D in ("/home/erik/workspace/agc-tools-virtualagc/Luminary131",
          "/home/erik/workspace/agc-tools-virtualagc/Luminary099"):
    for f in os.listdir(D):
        if f.endswith(".agc"):
            for line in open(D + "/" + f, errors="replace"):
                mm = re.match(r"^([A-Z][A-Z0-9/+\-.]*)\s+\S", line)
                if mm:
                    L131.add(mm.group(1))

d = open(SCRATCH + "/MAIN.agc.symtab", "rb").read()
n_sym, n_line = struct.unpack_from("<ii", d, 1024)
assert len(d) - 1032 == 292 * n_sym + 272 * n_line, "symtab stride drift"
labels = {}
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
    fn = d[off + 28 : off + 285].split(b"\0")[0].decode("ascii", "replace")
    line = struct.unpack_from("<I", d, off + 288)[0]
    if banked:
        bank = ((flags >> 22) & 0x1F) + 0o10 * ((flags >> 27) & 1)
    else:
        bank = 2 if sreg < 0o6000 else 3
    labels.setdefault(name, []).append((bank, sreg, os.path.basename(fn), line))

SAFE_MNEM = {
    "CA","CA*","CAF","CS","CS*","CSV","TS","TS*","XCH","CCS","CCS*","AD","AD*","SU",
    "MASK","MATCH","TC","TCF","BZF","SZF","SZS","LXCH","QXCH","EXCH","INDEX",
    "DCS","DAS","DXCH","DCA","MP","DV","ADS","SUS","MXV","EXTEND","CLEAR","OVERFLOW",
}
DANGER = {"WRITE", "RAND", "WAND", "WRE", "BANKCALL", "WAITLIST", "VICTOR"}
IO_OBS = {"WOR"}  # ch-ORder observable via read_io (batch-96 proof)

out = []
io_bucket = []
stats = {
    "symtab_code_labels": 0, "c055_unique": 0, "excl_or_l131": 0,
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
    if name in L131 or name in EXCL:
        stats["excl_or_l131"] += 1
        continue
    stats["c055_unique"] += 1
    bank, win, fn, line = ents[0]
    ls = lines_of(fn)
    if line < 1 or line > len(ls):
        stats["no_source"] += 1
        continue
    # data-word trap: the label's OWN heading line must be a code heading
    head = ls[line - 1]
    hp = head.split("#")[0].split()
    if len(hp) >= 2 and hp[1].upper() in ("OCT", "DEC", "EQUALS", "BN", "VN", "RN",
                                          "PT", "SETLOC", "BANK", "EBANK=", "COUNT",
                                          "ERASE", "EXTBANK", "SUPERBANK", "2CADR", "TS", "TC"):
        stats["data_head"] += 1
        continue
    stats["selfcheck_ok"] += 1
    body = []
    words = 0
    exit_seen = False
    why = None
    for l in ls[line:]:  # body starts after the heading line
        if l[:1] and not l[0].isspace():
            break
        s = l.split("#")[0].rstrip()
        if not s.strip():
            continue
        parts = s.split()
        mn = parts[0].replace("$", "").upper()
        if mn in ("OCT", "DEC", "EQUALS", "BN", "VN", "RN", "PT", "SETLOC", "BANK",
                  "EBANK=", "COUNT", "ERASE", "EXTBANK", "SUPERBANK", "2CADR", "END"):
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
        if mn == "TC" and operand in ("RESUME", "TASKOVER"):
            exit_seen = True
            break
        if mn in ("TCF", "BZF") and operand in ("RESUME", "TASKOVER"):
            exit_seen = True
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
    # full operand resolution
    bad = None
    for i, (mn, op, io) in enumerate(body):
        if mn in ("TC", "TCF", "BZF", "SZF", "SZS") and op:
            if op[0] in "+-":  # PAL relative label: target = this word's cell +/- N
                n = int(op[1:] or "0", 8)
                tgt = win + i + (n if op[0] == "+" else -n)
                if not (win <= tgt < win + len(body)):
                    bad = "rel_jump_out"
                    break
            elif op.isdigit():  # absolute cell
                tgt = int(op, 8)
                if not (win <= tgt < win + len(body)):
                    bad = "rel_jump_out"
                    break
            elif not op.isdigit() and op not in ("RESUME", "TASKOVER"):
                bad = "ext_label_jump"
                break
    if bad:
        stats[bad] += 1
        continue
    stats["survivors"] += 1
    rec = (words, name, fn, bank, oct(win))
    (io_bucket if any(b[2] for b in body) else out).append(rec)

out.sort()
io_bucket.sort()
print("== sw-124 triage-v3 census (all L116-unique code labels) ==")
for k, v in stats.items():
    print(f"{k:22} {v}")
print(f"survival rate: {stats['survivors']}/{stats['c055_unique']} "
      f"= {stats['survivors']/max(1,stats['c055_unique']):.1%} of unique, "
      f"{stats['survivors']}/{stats['selfcheck_ok']} = {stats['survivors']/max(1,stats['selfcheck_ok']):.1%} of selfcheck-OK")
print(f"== plain survivors (<=30w): {len(out)} ==")
for w, n, fn, bank, win in out:
    print(f"{w:3}w  {n:24} {fn}:{bank:#o}:{win}")
print(f"== IO-observable bucket (WOR ch-ORder): {len(io_bucket)} ==")
for w, n, fn, bank, win in io_bucket:
    print(f"{w:3}w  {n:24} {fn}:{bank:#o}:{win}")
