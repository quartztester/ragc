#!/bin/bash
# Build the stock-C oracle probe and regenerate tests/golden/*.out.
# stock/entryaero.h and stock/vehdyn.c are verbatim copies from yaGPC2/src.
# The probe embeds the stock lookup functions VERBATIM; this script asserts
# every non-blank line of that block really occurs in stock/vehdyn.c, so the
# verbatim claim is machine-checked, not trusted.
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}

python3 - <<'EOF'
import re, sys
probe = open('probe.c').read()
stock = open('stock/vehdyn.c').read()
block = probe.split('/* ---- stock vehdyn.c 1650-1690, verbatim ---- */')[1]
block = block.split('/* ---- end verbatim block ---- */')[0]
missing = []
for line in block.splitlines():
    s = line.strip()
    if len(s) < 4 or s.startswith(('/*', '*', '//', '#')):
        continue
    if s not in stock:
        missing.append(s)
if missing:
    print('NOT VERBATIM — lines absent from stock/vehdyn.c:')
    for m in missing: print('  ', m)
    sys.exit(1)
print('verbatim block: every line found in stock/vehdyn.c')
EOF

$GCC -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Wno-unused-function \
    -Istock -o probe probe.c -lm
G=../tests/golden
mkdir -p "$G"
for sc in dump c1 c2 c3 c4 c5 c6 c7 c8 c9 c10 c11 c12 c13 c14 \
          e1 e2 e3 e4 e5 e6 e7 e8 e9 e10 e11; do
    ./probe "$sc" > "$G/$sc.out"
    echo "wrote $G/$sc.out ($(wc -l < "$G/$sc.out") lines)"
done
