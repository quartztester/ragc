#!/usr/bin/env python3
"""Cross-check tests/golden/*.out (stock-C oracle output) against the
fixture header's OWN expectations (the header was generated from
gpc/floatIBM.coffee). Run from the crate root:

    python3 oracle/crosscheck_fixtures.py /path/to/yaGPC2/test/floatIBM_fixtures.h

Expected: zero mismatches on all 12 stock fixture families (mulQeS has no
stock fixtures). Verifies the harvest + oracle pipeline end-to-end:
coffee-JS reference == stock C == (via golden tests) Rust port.
"""
import re, sys

src = open(sys.argv[1]).read()

def rows(name):
    m = re.search(name + r'\[\d+\] = \{(.*?)\n\};', src, re.S)
    return [[int(t, 0) for t in re.findall(r'-?(?:0[xX][0-9a-fA-F]+|\d+)', l)]
            for l in m.group(1).strip().splitlines()]

def cmp(name, fam, fmt):
    r_ = rows(fam)
    o_ = open(f'tests/golden/{name}.out').read().splitlines()
    bad = sum(1 for a, b in zip(r_, o_) if b != fmt(a))
    print(f"{name}: {len(r_)} rows, {bad} mismatches")
    return bad

total = 0
total += cmp('accessors', 'ACCESSOR_FIXTURES', lambda r: f"{r[2]:08x} {r[4]:08x} {r[5]} {r[6]} {r[7]:08x} {r[8]:08x}")
total += cmp('normalize', 'NORMALIZE_FIXTURES', lambda r: f"{r[2]:08x} {r[3]:08x}")
total += cmp('compe', 'COMPE_FIXTURES', lambda r: f"{r[4]}")
for gname, fam in [('addE', 'ADDE'), ('subE', 'SUBE'), ('mulE', 'MULE'),
                   ('mulQeE', 'MULQEE'), ('divE', 'DIVE')]:
    total += cmp(gname, fam + '_FIXTURES', lambda r: f"{r[4]} {r[5]:08x} {r[6]:08x}")
total += cmp('cvfx', 'CVFX_FIXTURES', lambda r: f"{r[2] & 0xFFFFFFFF:08x} {r[3]}")
total += cmp('cvfl', 'CVFL_FIXTURES', lambda r: f"{r[1]:08x} {r[2]:08x}")
total += cmp('floatrt', 'FLOAT_RT_FIXTURES', lambda r: f"{r[1]:08x} {r[2]:08x} {r[3]:016x}")
total += cmp('tofloat', 'TOFLOAT_FIXTURES', lambda r: f"{r[2]:016x}")
print(f"TOTAL mismatches: {total}")
sys.exit(1 if total else 0)
