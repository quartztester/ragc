#!/usr/bin/env python3
"""Locate small-root routines in the ragc LUMINARY131 rope and print the
machine-visible entry addresses (fixed for binsource bank 2, FBANK window
0o2000+off for every other bank, per AgcMemoryMap::read + AgcRom's
BANK_IDX_REF). Patterns are assembled from the .agc bodies; operands the
script cannot resolve (erasable cell addresses) stay op-code wildcards and
the printed hit words reveal them. Re-run after rope changes.

Usage:
  python3 scripts/rom_locate.py [path/to/LUMINARY131.ROM]           # signature mode (PATS)
  python3 scripts/rom_locate.py --symtab LABEL [LABEL...]           # symtab-anchored mode
  python3 scripts/rom_locate.py --symtab --symtab-file F --src-dir D LABEL...

Symtab-anchored resolution
--------------------------
Parses the yaYUL symbol table (SymbolFile_t binary format, little-endian;
layout per yaAGC agc_symtab.h as actually emitted, strides verified against
MAIN.agc.symtab: header 1032B, Symbol_t stride 292, SymbolLine_t stride 272)
to get (bank, win) for each label:

  Symbol_t @ 1032 + i*292:
    u8 namespace | char name[11] | i32 addr-flags | i32 Value | i32 Syllable
    | i32 Type | char FileName[257] | u32 LineNumber
  addr-flags bits (Address_t, 32-bit packed bitfields):
    0 Invalid, 1 Constant, 2 Address, 3-14 SReg (win), 15 Erasable,
    16 Fixed, 17 Unbanked, 18 Banked, 19-21 EB, 22-26 FB, 27 Super, 28 Overflow

Address decoding (matches yaAGC AddressPrintAGC):
  banked fixed : bank = FB + 0o10*Super, win = SReg (0o2000..0o3777 window)
  unbanked fixed (SReg = visible cell 0o4000..0o7777):
                 bank 2 for 0o4000..0o5777, bank 3 for 0o6000..0o7777

Absolute rope cell: row(bank) via binsource row order [2,3,0,1,4..35]
(row = {2:0, 3:1, 0:2, 1:3}.get(b, b)); off = win - 0o2000 for banked,
visible-0o4000 (bank 2) / visible-0o6000 (bank 3) for unbanked fixed.

SELF-CHECK: the first words at the computed cell must match the opcode
classes of the .agc source lines starting at the symbol's file:line
(class = word>>11 nibble). A format/bank-layout mistake fails loudly here.
Machine-visible linear entry: 0o4000+off for bank 2, 0o2000+off otherwise.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
ROM = REPO + "/ragc-ropes/res/LUMINARY131.ROM"
SYMTAB = "/home/erik/workspace/agc-tools-virtualagc/Luminary131/MAIN.agc.symtab"
SRC_DIR = "/home/erik/workspace/agc-tools-virtualagc/Luminary131"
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

# ---- opcode class = top octal digit (word >> 12) per PAL mnemonic ----
# Verified empirically against rope words at symtab-predicted cells:
# TS word = 0o54000|cell, XCH = 0o56000|pair, INDEX = 0o50000|cell,
# LXCH = 0o22000|reg, DCS = 0o24000|addr, CAF pool = 0o34xxx.
CLASS = {
    "TC": 0o0, "RELUS": 0o0, "EXTEND": 0o0,  # EXTEND word = 0o00006 (cls 0)
    "CCS": 0o1, "CCS*": 0o1, "TCF": 0o1, "BUS": 0o1, "BZF": 0o1, "SZF": 0o1,
    "SZS": 0o1,
    "DCS": 0o4, "DAS": 0o4,  # EXTEND-prefixed: own 15-bit opbits, not cls 2
    "LXCH": 0o2, "DTCB": 0o2,
    "DTCAD": 0o2, "DTCADZ": 0o2, "CLEAR": 0o2, "EBANK": 0o2, "FBANK": 0o2,
    "EXCH": 0o2, "STORE": 0o2, "LOAD": 0o2, "SHIFT": 0o2, "R_R": 0o2,
    "OVERFLOW": 0o2, "SUPERBANK": 0o2, "EXTBANK": 0o2, "AUG": 0o2,
    "CA": 0o3, "CA*": 0o3, "CAF": 0o3, "QRUPT": 0o3,
    "CS": 0o4, "CS*": 0o4, "CSV": 0o4,
    "TS": 0o5, "TS*": 0o5, "XCH": 0o5, "DXCH": 0o5, "INDEX": 0o5,
    "AD": 0o6, "AD*": 0o6, "ADRES": 0o6, "ADZONE": 0o6, "MAS": 0o6,
    "BZMF": 0o6, "SU": 0o6,  # EXTEND-prefixed cls 6
    "MASK": 0o7, "MATCH": 0o7, "ZL": 0o7, "RS": 0o7, "MP": 0o7, "DV": 0o7,
}

def load_rows(rom):
    data = open(rom, "rb").read()
    assert len(data) == 36 * 1024 * 2, f"unexpected rope size {len(data)}"
    return [[(struct.unpack_from(">H", data, (r * 1024 + o) * 2)[0] >> 1) & W
             for o in range(1024)] for r in range(36)]

BANK_OF_ROW = {0: 2, 1: 3, 2: 0, 3: 1}
BANK = lambda r: BANK_OF_ROW.get(r, r)
ROW = {2: 0, 3: 1, 0: 2, 1: 3}  # inverse: binsource bank -> rope row
row_of = lambda b: ROW.get(b, b)

def parse_symtab(path):
    d = open(path, "rb").read()
    n_sym, n_line = struct.unpack_from("<ii", d, 1024)
    # strides derived from file size so a format drift can't pass silently
    rem = len(d) - 1032
    if rem != 292 * n_sym + 272 * n_line:
        raise SystemExit(f"symtab {path}: size {len(d)} != 1032 + 292*{n_sym} + 272*{n_line}; "
                         "Symbol_t/SymbolLine_t strides changed")
    syms = {}
    for i in range(n_sym):
        off = 1032 + i * 292
        name = d[off + 1:off + 12].split(b"\0")[0].decode("ascii", "replace")
        flags, val, _syl, typ = struct.unpack_from("<iiii", d, off + 12)
        fn = d[off + 28:off + 285].split(b"\0")[0].decode("ascii", "replace")
        line = struct.unpack_from("<I", d, off + 288)[0]
        syms.setdefault(name, []).append(dict(i=i, flags=flags, val=val, typ=typ,
                                              sreg=(flags >> 3) & 0xfff,
                                              era=(flags >> 15) & 1, fixed=(flags >> 16) & 1,
                                              unb=(flags >> 17) & 1, banked=(flags >> 18) & 1,
                                              fb=(flags >> 22) & 0x1f, sup=(flags >> 27) & 1,
                                              file=fn, line=line))
    return syms

def label_cell(s, rows):
    """(bank, win, row, off, note) for one symbol entry, or None + note."""
    if s["era"]:
        return None, "erasable symbol, not a ROM entry"
    if s["banked"]:
        bank = s["fb"] + 0o10 * s["sup"]
        win = s["sreg"]
        # FB=0/1 is legal: Luminary131 reuses binsource banks 0/1 as fixed
        # FBANK-window banks (rope rows 2/3). TPUSH is the proof: FB=0,
        # win 0o3272 -> row 2 off 0o1272 holds CA MPAC+2 / TCF 0o6557.
        return (bank, win, row_of(bank), win - 0o2000), "FBANK window"
    # unbanked fixed: sreg is the visible cell 0o4000-0o7777
    vis = s["sreg"]
    bank = 2 if vis < 0o6000 else 3
    off = vis - 0o4000 if bank == 2 else vis - 0o6000
    return (bank, vis, row_of(bank), off), "fixed"

def src_classes(src_dir, fn, line, n):
    """Opcode classes of the next n real instructions from .agc at fn:line."""
    path = os.path.join(src_dir, fn)
    out = []
    lines = open(path).read().splitlines()
    for l in lines[line - 1:]:
        body = l.split("#")[0].rstrip()
        if not body.strip():
            continue
        parts = body.split()
        # label in col1 -> mnemonic is parts[1]; else mnemonic is parts[0]
        col1_label = (len(l) > 0 and not l[0].isspace())
        mnem = parts[1] if (col1_label and len(parts) > 1) else parts[0]
        mnem = mnem.replace("$", "").upper()
        if mnem in ("OCT", "DEC", "BN", "VN", "RN", "PT", "EQUALS", "SETLOC",
                    "BANK", "COUNT", "ERASE", "TC", "END", "TS"):
            pass
        if mnem not in CLASS:
            if out:
                break  # hit a pseudocard after code: stop
            continue
        out.append((mnem, CLASS[mnem]))
        if len(out) >= n:
            break
    return out

def main():
    args = sys.argv[1:]
    global ROM, SYMTAB, SRC_DIR
    sym_mode = False
    if args and args[0] == "--symtab":
        sym_mode = True
        args = args[1:]
    while args and args[0].startswith("--"):
        if args[0] == "--symtab-file":
            SYMTAB, args = args[1], args[2:]
        elif args[0] == "--rom":
            ROM, args = args[1], args[2:]
        elif args[0] == "--src-dir":
            SRC_DIR, args = args[1], args[2:]
        else:
            raise SystemExit(f"unknown flag {args[0]}")
    if sym_mode and not args:
        raise SystemExit("--symtab needs LABEL arguments")
    rows = load_rows(ROM)
    if not sym_mode:
        for name, pat in PATS.items():
            hits = []
            for r, row in enumerate(rows):
                for o in range(1024 - len(pat) + 1):
                    if all((row[o + j] & m) == (v & m) for j, (v, m) in enumerate(pat)):
                        b = BANK(r)
                        lin = 0o4000 + o if b == 2 else 0o2000 + o
                        hits.append((b, o, lin, [oct(row[o + j]) for j in range(len(pat))]))
            print(f"{name}: {len(hits)} hit(s)")
            for b, o, lin, words in hits:
                via = "fixed" if b == 2 else f"FBANK={oct(b)} window"
                print(f"  bank {oct(b)} off {oct(o)} -> entry {oct(lin)} ({via}) {' '.join(words)}")
        return

    syms = parse_symtab(SYMTAB)
    fail = 0
    for name in args:
        entries = syms.get(name)
        if not entries:
            print(f"{name}: NOT IN SYMTAB")
            fail += 1
            continue
        for s in entries:
            if s["typ"] & 2:  # label
                break
        else:
            s = entries[0]
        res, via = label_cell(s, rows)
        if res is None:
            print(f"{name}: file {s['file']}:{s['line']} -> {via}")
            fail += 1
            continue
        bank, win, r, off = res
        cell_words = [rows[r][(off + j) & 0o1777] for j in range(8)]
        src = src_classes(SRC_DIR, s["file"], s["line"], 4)
        ok = len(src) >= 1
        detail = []
        for j, (mnem, cls) in enumerate(src):
            got = (cell_words[j] >> 12) & 0o7
            m = "OK" if got == cls else "MISMATCH"
            if got != cls:
                ok = False
            detail.append(f"src{j} {mnem} cls{oct(cls)} vs {oct(cell_words[j])} cls{oct(got)} {m}")
        lin = 0o4000 + off if bank == 2 else 0o2000 + off
        status = "SELFCHECK-OK" if ok else "SELFCHECK-FAIL"
        if not ok:
            fail += 1
        print(f"{name}: bank {oct(bank)} win {oct(win)} row {r} off {oct(off)} -> entry {oct(lin)} ({via}) {status}")
        print(f"  words: {' '.join(oct(w) for w in cell_words[:6])}")
        for dtl in detail:
            print(f"  {dtl}")
    if fail:
        sys.exit(1)

if __name__ == "__main__":
    main()
