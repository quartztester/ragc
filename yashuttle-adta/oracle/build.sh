#!/bin/bash
# Build the stock-C oracle probe and regenerate tests/golden/*.out.
# stock/ = verbatim copies of the tier from yaGPC2/src: adtaair.c/h,
# adtatables(.30).h, startable.h, envcache.c/h, and the vehdyn.h/physics.h
# headers it includes (the vehdyn_* reads themselves are stubbed in probe.c).
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}
$GCC -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Istock \
    -o probe probe.c stock/adtaair.c stock/envcache.c -lm
G=../tests/golden
mkdir -p "$G"
for sc in dump w1 w2 w3 w4 w5 w6 w7 w8 w9 w10 w11 w12 w13; do
    ./probe "$sc" > "$G/$sc.out"
    echo "wrote $G/$sc.out ($(wc -l < "$G/$sc.out") lines)"
done
for sc in w2 w3 w7; do
    YAGPC_ADTA_RELEASE=oi30 ./probe "$sc" > "$G/${sc}_oi30.out"
    echo "wrote $G/${sc}_oi30.out ($(wc -l < "$G/${sc}_oi30.out") lines)"
done
