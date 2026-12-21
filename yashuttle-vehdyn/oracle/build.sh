#!/bin/bash
# Build the stock-C oracle probe and regenerate tests/golden/*.out.
# stock/ holds verbatim copies of the tier closure from
# yaShuttle/yaGPC2/src (vehdyn + the physics/eiumodel/mecmodel/envcache
# siblings it links, per the stock Makefile's test_vehdyn link line).
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}
$GCC -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -w -Istock \
    -o probe probe.c stock/vehdyn.c stock/physics.c \
    stock/envcache.c stock/eiumodel.c stock/mecmodel.c -lm
G=../tests/golden
mkdir -p "$G"
for sc in coast jets oms ascent entry land geoid taxi; do
    ./probe "$sc" 2>/dev/null > "$G/$sc.out"
    echo "wrote $G/$sc.out ($(wc -l < "$G/$sc.out") lines)"
done
