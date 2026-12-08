#!/usr/bin/env python3
"""Locate small-root routines in the ragc LUMINARY131 rope and print the
machine-visible entry addresses (fixed for binsource bank 2, FBANK window
0o2000+off for every other bank, per AgcMemoryMap::read + AgcRom's
BANK_IDX_REF). Patterns are assembled from the .agc bodies; operands the
script cannot resolve (erasable cell addresses) stay op-code wildcards and
the printed hit words reveal them. Re-run after rope changes.

Usage: python3 scripts/rom_locate.py [path/to/LUMINARY131.ROM]
"""
import struct
import sys

ROM = sys.argv[1] if len(sys.argv) > 1 else "ragc-ropes/res/LUMINARY131.ROM"
W = 0o77777  # 15 bits

# (value, mask) per word; op nibble 0=TC 1=CCS/TCF 2=extended 3=CA 4=CS 5=TS 6=AD 7=MASK
OP = lambda v: (v, 0o170000)
PATS = {
    "ZEROICDU": [(0o34755, W), OP(0o50000), OP(0o50000), OP(0o50000), (0o2, W)],
    "SETNCADR": [OP(0o50000), OP(0o50000), OP(0o70000), OP(0o60000), OP(0o50000), (0o2, W)],
    "SETEBANK": [OP(0o50000), OP(0o70000), OP(0o60000), (0o2, W)],
    "KILMONON": [(0o34735, W), OP(0o50000), (0o2, W)],
    "MAKECADR": [(0o35012, W), OP(0o70000), OP(0o60000), (0o2, W)],
    "NOULLAGE": [(0o44746, W), OP(0o70000), OP(0o50000), (0o2, W)],
    "ONULLAGE": [OP(0o40000), (0o74746, W), OP(0o20000), (0o2, W)],
    "LASTCHG": [(0o40000, W), (0o64754, W), OP(0o50000), (0o2, W)],
    "ZAPTJ": [(0o34755, W), OP(0o50000), OP(0o50000), (0o2, W)],
    "MARKTYPE": [OP(0o40000), (0o74744, W), OP(0o10000), (0o24000, 0o74000), (0o2, W)],
}

data = open(ROM, "rb").read()
assert len(data) == 36 * 1024 * 2, f"unexpected rope size {len(data)}"
# rope row order == binsource order [2,3,0,1,4..35]; ragc word = be_u16 >> 1
rows = [
    [(struct.unpack_from(">H", data, (r * 1024 + o) * 2)[0] >> 1) & W for o in range(1024)]
    for r in range(36)
]
BANK_OF_ROW = {0: 2, 1: 3, 2: 0, 3: 1}
BANK = lambda r: BANK_OF_ROW.get(r, r)

for name, pat in PATS.items():
    hits = []
    for r, row in enumerate(rows):
        for o in range(1024 - len(pat) + 1):
            if all((row[o + j] & m) == (v & m) for j, (v, m) in enumerate(pat)):
                b = BANK(r)
                lin = 0o4000 + o if b == 2 else 0o2000 + o  # bank 2 fixed, else FBANK window
                hits.append((b, o, lin, [oct(row[o + j]) for j in range(len(pat))]))
    print(f"{name}: {len(hits)} hit(s)")
    for b, o, lin, words in hits:
        via = "fixed" if b == 2 else f"FBANK={oct(b)} window"
        print(f"  bank {oct(b)} off {oct(o)} -> entry {oct(lin)} ({via}) {' '.join(words)}")
