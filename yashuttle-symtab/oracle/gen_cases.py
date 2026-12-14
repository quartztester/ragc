#!/usr/bin/env python3
"""Generate tests/fixtures/inputs/{symtab,srcmap}_cases_*.txt from the
fixture JSONs (committed outputs; rerun after fixture changes)."""
import json, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
FIX = os.path.join(HERE, "..", "tests", "fixtures")
OUT = os.path.join(FIX, "inputs")
os.makedirs(OUT, exist_ok=True)

DISPLAY_TYPES = ["-", "fw", "int32", "float", "dfloat", "ebcdic", "ascii"]

def symtab_cases(name):
    d = json.load(open(os.path.join(FIX, name)))
    lines = []
    addrs = set()
    for s in d.get("sections", []):
        a, sz = int(s.get("address", 0)), int(s.get("size", 0))
        addrs.update([a, a + sz, a + sz - 1, a - 1, a + sz // 2])
    for s in d.get("symbols", []):
        addrs.add(int(s.get("address", 0)))
    for r in d.get("relocations", []):
        addrs.add(int(r.get("address", 0)))
    for a in sorted(a for a in addrs if a >= 0):
        lines.append(f"L {a}")
        lines.append(f"S {a}")
        lines.append(f"M {a}")
        lines.append(f"C {a}")
        lines.append(f"O {a}")
        lines.append(f"R {a} 1")
        lines.append(f"R {a} 2")
    names = {s.get("name", "") for s in d.get("symbols", [])}
    names |= {"IOBUF", "FOO", "BAR", "NOPE", "ZZZ"}
    for n in sorted(names):
        tok = n if n else "@EMPTY@"
        lines.append(f"P {tok}")
    syms = [s.get("name", "") for s in d.get("symbols", [])]
    for n in list(dict.fromkeys(syms))[:60]:
        tok = n if n else "@EMPTY@"
        for dt in DISPLAY_TYPES:
            for sz in (0, 1, 2, 5):
                lines.append(f"Z {tok} {dt} {sz}")
    return lines

def srcmap_cases(name):
    d = json.load(open(os.path.join(FIX, name)))
    lines = []
    for u in d.get("units", []):
        mod = u.get("module", "") or "@EMPTY@"
        addrs = sorted(int(e["addr"]) for e in u.get("addresses", []))
        probes = set()
        for r in u.get("codeRanges", []):
            probes.update([int(r["start"]), int(r["start"]) + 1, int(r["end"]) - 1, int(r["end"])])
        for a in addrs:
            probes.update([a, a + 1, a - 1])
        probes.update([0, 999999])
        for a in sorted(p for p in probes if p >= 0):
            lines.append(f"K {mod} {a}")
        lines.append(f"K NOPE {addrs[0] if addrs else 0}")
    return lines

for f in sorted(os.listdir(FIX)):
    if f.endswith("-lnk101.json"):
        open(os.path.join(OUT, f"symtab_cases_{f}"), "w").write("\n".join(symtab_cases(f)) + "\n")
    if (f.endswith(".srcmap.json") or f == "srcmap_edge.json") and f not in ("nounits.srcmap.json", "trunc.srcmap.json"):
        open(os.path.join(OUT, f"srcmap_cases_{f}"), "w").write("\n".join(srcmap_cases(f)) + "\n")
print("cases written to", OUT)
