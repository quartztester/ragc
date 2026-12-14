#!/bin/bash
# Build the stock-C oracle probe and regenerate tests/golden/*.out.
# stock/ holds VERBATIM copies of the six model files this tier owns
# (eiumodel, deumodel, iccmodel, lpsmodel, mecmodel, valvemodel) plus
# their includes (busword.h, envcache, compat, json) and the shared
# yaGpcIntegration.h contract — no -DHAVE_PTHREADS, so the ICC mutex
# compiles out; no -Werror (probe.c-only build; stock files untouched).
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}
$GCC -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -w -Istock \
    -o probe probe.c \
    stock/eiumodel.c stock/deumodel.c stock/iccmodel.c \
    stock/lpsmodel.c stock/mecmodel.c stock/valvemodel.c \
    stock/envcache.c stock/compat.c stock/json.c -lm
G=../tests/golden
mkdir -p "$G"
for sc in eiu mec icc iccdump deu deukeys valve lps; do
    ICCDUMP_PATH="$(mktemp -d)/dump.json" ./probe "$sc" 2>/dev/null > "$G/$sc.out"
    echo "wrote $G/$sc.out ($(wc -l < "$G/$sc.out") lines)"
done
