#!/usr/bin/env bash
# Distinguishability sweeps (poison gate, batch sw-151): for each
# near-equivalence mutant constant, compile sweep.c TWICE against the
# stock C — pristine vs one sed'd #define — and `cmp` the raw-word
# outputs over the dense grid. "DISTINGUISHABLE" = mutant killable (the
# leading word of the first-diff line is the kill input);
# "INDISTINGUISHABLE" = ULP-exact indistinguishable on every swept
# input (attach the line count as the equivalence proof).
#
# ONLY=name1,name2 re-runs a single domain (e.g. ONLY=lecra_off after
# range trimming).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
STOCK="$HERE/../stock"
SC="$(mktemp -d /tmp/yshmat-sweep-XXXX)"
trap 'rm -rf "$SC"' EXIT
ONLY="${ONLY:-}"

build() { # dir  (mut variant: caller passes sed target after)
    mkdir -p "$1"
    cp -r "$STOCK" "$1/stock"
    cp "$HERE/sweep.c" "$1/"
    ( cd "$1" && gcc -O1 -std=c99 -w -Istock -o sweep sweep.c \
        stock/value.c stock/literal.c stock/ebcdic.c stock/hal_fpu.c \
        stock/hal_random.c stock/hal_matrix.c stock/hal_transcendental.c -lm ) \
      || return 1
}

sweep() { # name scenario file sed-expr [extra-sweep-arg]
    local name="$1" scen="$2" file="$3" sedx="$4" extra="${5:-}"
    if [ -n "$ONLY" ] && [[ ",$ONLY," != *",$name,"* ]]; then return 0; fi
    local d="$SC/$name"
    mkdir -p "$d/base" "$d/mut"
    build "$d/base" || { echo "[$name] BASE BUILD FAILED"; return; }
    # mutant = fresh stock copy, then ONE sed on the #define line
    cp -r "$STOCK" "$d/mut/stock"
    cp "$HERE/sweep.c" "$d/mut/"
    sed -i "$sedx" "$d/mut/stock/$file"
    ( cd "$d/mut" && gcc -O1 -std=c99 -w -Istock -o sweep sweep.c \
        stock/value.c stock/literal.c stock/ebcdic.c stock/hal_fpu.c \
        stock/hal_random.c stock/hal_matrix.c stock/hal_transcendental.c -lm ) \
      || { echo "[$name] MUT BUILD FAILED"; return; }
    # guard: stock C hangs on some synthetic inputs (emulation quirk);
    # timeout + fflush forensics make the hang point visible
    timeout 300 "$d/base/sweep" "$scen" $extra > "$d/base.out"
    local brc=$?
    timeout 300 "$d/mut/sweep" "$scen" $extra > "$d/mut.out"
    local mrc=$?
    local n; n="$(wc -l < "$d/base.out")"
    if [ "$brc" = "124" ]; then
        echo "[$name] domain=$scen BASE HUNG after $n lines (stock C quirk; trim range)"
        return
    fi
    if [ "$mrc" = "124" ]; then
        echo "[$name] domain=$scen MUTANT HUNG after $(wc -l < "$d/mut.out") lines => distinguishable-by-hang"
        return
    fi
    if cmp -s "$d/base.out" "$d/mut.out"; then
        echo "[$name] domain=$scen lines=$n INDISTINGUISHABLE (ULP-exact equal on all $n inputs)"
    else
        echo "[$name] domain=$scen lines=$n DISTINGUISHABLE first diff:"
        diff "$d/base.out" "$d/mut.out" | head -4
        echo "  diff-line count: $(diff "$d/base.out" "$d/mut.out" | grep -c '^<')"
    fi
}

sweep exp_log2e    exp   hal_transcendental.c 's/#define EXP_LOG2E_LSW 0x94AE0BF8u/#define EXP_LOG2E_LSW 0x94AE0BF7u/'
sweep log_limit    log   hal_transcendental.c 's/#define LOG_CONST_LIMIT 0x5A8279D8u/#define LOG_CONST_LIMIT 0x5A8279D9u/'
sweep atanh_small  atanh hal_transcendental.c 's/#define ATANH_CONST_SMALL 0x40300000u.*/#define ATANH_CONST_SMALL 0x40200000u/'
sweep tanh_mlim    tanh  hal_transcendental.c 's/#define TANH_CONST_MLIM 0x40B33333u.*/#define TANH_CONST_MLIM 0x40A33333u/'
sweep sqrt_a0      sqrt  hal_transcendental.c 's/#define SQRT_CONST_A0 0x21AE7D00u/#define SQRT_CONST_A0 0x21AE7D01u/'
sweep dsqrt_thresh dsqrt hal_transcendental.c 's/bool ge025 = (int32_t)r7 >= (int32_t)0x20000000;/bool ge025 = (int32_t)r7 >= (int32_t)0x30000000;/'
sweep fovpi_lsw    dtan  hal_transcendental.c 's/#define DTAN_CONST_FOUROVPI_LSW 0x6DC9C882u/#define DTAN_CONST_FOUROVPI_LSW 0x6DC9C883u/'
sweep atan2_scale13 atan2 hal_transcendental.c 's/#define DATAN2_THIRTEEN_SHIFTED 0x0D000000u/#define DATAN2_THIRTEEN_SHIFTED 0x0C000000u/'
sweep lecra_off    lecra hal_matrix.c 's/return (a == 0u) ? a : (a \^ 0x80000000u);/return (a ^ 0x80000000u);/' "${LECRA_TRIALS:-20000}"
echo done
