#!/usr/bin/env python3
"""Sweep: unported Luminary131 labels -> rom_locate --symtab selfcheck -> rank."""
import re, subprocess, sys, os

REPO = "/home/erik/.hermes/cache/scratch/ragc-sw21"
PAL = os.path.expanduser("~/workspace/agc-tools-virtualagc/Luminary131")

src = open(REPO + "/scripts/porting_ledger.py").read()
ns = {}
exec(compile(src.split("if __name__")[0], "ledger", "exec"), ns)
PORTED = set(ns["PORTED"])
OPS = ns["OPS"]
PSEUDO = ns["PSEUDO"]

# DEFER/SUBSUMED-named labels from ledger comments = skip list
skip = set()
for line in src.splitlines():
    if line.strip().startswith("#"):
        for tok in re.findall(r"\b[A-Z][A-Z0-9/+,]{2,}\b", line):
            for part in tok.split(","):
                for p in part.split("/"):
                    if p in ("DEFER", "DEFERRED", "SUBSUMED", "SKIPPED", "SW", "S",
                             "ROM", "PAL", "RUST", "TEST", "TC", "TS", "Q", "A", "B",
                             "XCH", "INDEX", "AD", "CS", "CA", "P51", "P52", "P53",
                             "P20", "P25", "CM", "LM", "AGC", "R29", "T3RUPT", "T4RUPT",
                             "DANZIG", "MPAC", "BANK_IDX_REF", "FBANK", "EBANK", "BBANK",
                             "EXTEND", "DXCH", "DCS", "LXCH", "TCF", "RESUME", "EXIT",
                             "CADR", "DSALMOUT", "DSKY", "SYM", "OK", "FAIL", "NOT",
                             "IN", "AND", "OR", "THE", "FIX", "EQU", "OCT", "DEC",
                             "CONSTANT", "SETLOC", "BANK", "COUNT", "VERB", "VERBS"):
                        continue
                    if p.startswith("V") and p[1:].isdigit():
                        continue
                    skip.add(p)

def code_labels(path):
    """col-1 labels with an opcode body; returns {label: (line, section_lines)}"""
    lines = open(path).read().splitlines()
    out = {}
    labels = []
    for i, l in enumerate(lines):
        if not l or l[0].isspace() or l.startswith("#"):
            continue
        name = l.split("#")[0].split()[0] if l.split("#")[0].split() else None
        if name and not name[0].isdigit() or (name and name[0].isdigit()):
            parts = l.split("#")[0].split()
            if len(parts) >= 2 and parts[1].rstrip("$*").upper() in OPS:
                labels.append((name, i))
            elif len(parts) == 1:
                # label-only line: check next non-blank
                for j in range(i + 1, min(i + 3, len(lines))):
                    body = lines[j].split("#")[0]
                    if body.strip():
                        p2 = body.split()
                        if not lines[j][0].isspace() and len(p2) >= 2 and p2[1].rstrip("$*").upper() in OPS:
                            labels.append((name, i))
                        break
    # section size: lines with code until next col-1 label
    for k, (name, i) in enumerate(labels):
        end = labels[k + 1][1] if k + 1 < len(labels) else len(lines)
        n = sum(1 for l in lines[i:end] if l.split("#")[0].strip() and not l.split("#")[0].strip() in (name,))
        out[name] = (i + 1, n)
    return out

# all unported labels across modules, with source line + size
all_lbl = {}
for f in sorted(os.listdir(PAL)):
    if not f.endswith(".agc") or f in ("MAIN.agc",):
        continue
    for name, (line, n) in code_labels(os.path.join(PAL, f)).items():
        if name in PORTED or name in skip:
            continue
        all_lbl[name] = (f, line, n)

cands = sorted(all_lbl)
print(f"# unported not-skipped: {len(cands)}", file=sys.stderr)
# batch rom_locate
res = subprocess.run([sys.executable, REPO + "/scripts/rom_locate.py", "--symtab"] + cands,
                     capture_output=True, text=True, cwd=REPO)
out = res.stdout
ok = {}
cur = None
for line in out.splitlines():
    m = re.match(r"^(\S+): bank (\S+) win (\S+) row (\d+) off (\S+) -> entry (\S+) \((.*)\) (SELFCHECK-\w+)", line)
    if m:
        cur = m.group(1)
        if m.group(8) == "SELFCHECK-OK":
            ok[cur] = (m.group(2), m.group(3), m.group(6), m.group(7))
rows = []
for name, info in ok.items():
    f, line, n = all_lbl[name]
    rows.append((n, name, f, info))
rows.sort()
for n, name, f, (bank, win, entry, via) in rows:
    print(f"{n:3d}  {name:12s} {f[:42]:42s} bank {bank} win {win} entry {entry} ({via})")
print(f"# SELFCHECK-OK total: {len(rows)}", file=sys.stderr)
