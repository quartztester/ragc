#!/usr/bin/env python3
"""Generate fixtures/syn/syn.symtab (little-endian yaYUL symtab layout,
offsets pinned by symtab_probe Layout(): SymbolFile_t 1032, Symbol_t 292
(Namespace@0 Name@1 Value@12 Type@24 FileName@28 LineNumber@288),
SymbolLine_t 272 (CodeAddress@0 FileName@12 LineNumber@268); Address_t is 12 bytes (bitfields+Value+Syllable).
Address_t bitfields LE: bit0 Invalid, bit1 Constant, bit2 Address,
bits3-14 SReg, then erasable/fixed/unbanked/banked/EB/FB/super/overflow,
then int Value@12, int Syllable@20 (Address_t = 24 bytes)."""
import struct, os, sys

def addr_bits(invalid=0, const=0, address=0, sreg=0, erasable=0, fixed=0,
              unbanked=0, banked=0, eb=0, fb=0, super=0, ovf=0):
    b = invalid | const << 1 | address << 2 | (sreg & 0xFFF) << 3
    b |= erasable << 15 | fixed << 16 | unbanked << 17 | banked << 18
    b |= eb << 19 | fb << 22 | super << 27 | ovf << 28
    return b

def symbol(name, bits, value, typ, fname, line):
    e = bytearray(292)
    e[0] = 0
    e[1:12] = name.encode().ljust(11, b'\0')
    e[12:20] = struct.pack('<ii', bits, value)
    e[24:28] = struct.pack('<i', typ)
    e[28:285] = fname.encode().ljust(257, b'\0')
    e[288:292] = struct.pack('<I', line)
    return bytes(e)

def sline(bits, fname, line):
    e = bytearray(272)
    e[0:12] = struct.pack('<iii', bits, 0, 0)
    e[12:268] = fname.encode().ljust(256, b'\0')
    e[268:272] = struct.pack('<I', line)
    return bytes(e)

# symbols MUST be sorted by strcmp(Name) for stock bsearch
syms = [
    symbol('BADONE', addr_bits(invalid=1), 0, 8, 'main.s', 12),
    symbol('BUF',    addr_bits(address=1, sreg=0o4021), 0o4021, 4, 'main.s', 10),
    symbol('LOOP',   addr_bits(address=1, sreg=0o4004), 0o4004, 2, 'main.s', 6),
    symbol('ONE',    addr_bits(const=1), 0o1, 8, 'main.s', 7),
    symbol('START',  addr_bits(address=1, sreg=0o4000), 0o4000, 2, 'main.s', 2),
    symbol('SUM',    addr_bits(address=1, sreg=0o4020), 0o4020, 4, 'util.s', 3),
    symbol('ZERO',   addr_bits(const=1), 0o0, 8, 'util.s', 1),
]
# line table sorted by SReg for LineCompareAGS
lines = [
    sline(addr_bits(address=1, sreg=0o0005), 'util.s', 1),
    sline(addr_bits(address=1, sreg=0o0007), 'util.s', 3),
    sline(addr_bits(address=1, sreg=0o1777), 'main.s', 9),
    sline(addr_bits(address=1, sreg=0o2000), 'main.s', 12),
    sline(addr_bits(address=1, sreg=0o4000), 'main.s', 2),
    sline(addr_bits(address=1, sreg=0o4004), 'main.s', 6),
]
out = bytearray(1032)
out[0:1024] = b'/abs/garbage/path' + b'\0' * (1024 - 17)  # reader overrides with symtab dir
out[1024:1032] = struct.pack('<ii', len(syms), len(lines))
body = b''.join(syms) + b''.join(lines)
os.makedirs(os.path.dirname(sys.argv[1]) or '.', exist_ok=True)
open(sys.argv[1], 'wb').write(out + body)
print('wrote', sys.argv[1], len(out) + len(body), 'bytes')
