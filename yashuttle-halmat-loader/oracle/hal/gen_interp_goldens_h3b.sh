#!/usr/bin/env bash
# H3b interp goldens: capture the STOCK yaHALMAT2 binary's raw stdout for the
# H3b 69-op coverage set (classes 1-6 + CALL/READ/file forms). Companion of
# gen_interp_goldens.sh (H3a); same conventions: fixtures under
# tests/fixtures/test_<name>/ (halmat.bin litfile0.bin COMMON0.out(.gz),
# plus stdin.dat for READ decks), goldens under tests/golden/interp_h3b_<name>.out.
#
# Min-set per H3-PLAN: 25 stock corpus decks + 5 authored ext decks
# (oracle/hal/h3b/*.hal). READ decks take fixed stdin from the stock
# run_all.sh fixture lines. Every capture runs the stock binary TWICE and
# requires byte-identical stdout (determinism gate) and exit 0.
#
# Env: ORACLE=${ORACLE:-<fleet root>/halmat2-oracle}
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ORACLE="${ORACLE:-${SCRATCH_ROOT:-/tmp/opencode/scratch/77f5f0edf799/fleet}/halmat2-oracle}"
[ -x "$ORACLE/yaHALMAT2/src/yaHALMAT2" ] || ORACLE=/tmp/halmat2-oracle   # old original, read-only fallback
FIX="$HERE/../../tests/fixtures"
OUTDIR="$HERE/../../tests/golden"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
BIN="$ORACLE/yaHALMAT2/src/yaHALMAT2"
TESTS="$ORACLE/yaHALMAT2/src/tests/hal"
mkdir -p "$OUTDIR"
CAP=0

# name<TAB>source-deck-dir  (stock | h3b)  — stdin comes from the case below
DECKS="
reformat_csz stock
bit stock
demo_users_manual stock
char_conv stock
bitconcat257 stock
bit_conv stock
vec stock
array_of_vector stock
errfix_matrix stock
matvec stock
vsum stock
matrix_col_assign stock
scalar_exp stock
mtom stock
unit_vcrs_fpu_leak stock
subbit stock
vtov stock
stos stock
int_arith2 stock
array2d stock
mismatch_array stock
arr2d_ops h5
proc_valname h5
arr2d_wrap local
char_ops h5
arrinit_types stock
array_of_matrix_write stock
bit_array_dsub stock
assign_array stock
fcal_scalar_return stock
read_skip_column stock
readall_fixed_width stock
read_vecmat stock
read_semicolon stock
h3b_matops h3b
h3b_readvec h3b
h3b_charsub h3b
h3b_arith h3b
h3b_bitops h3b
"

stdin_for() {
    case "$1" in
    read_skip_column)    printf 'PHI     1.5\nALPHA   2.5\nMODE    3\nEND\n' ;;
    readall_fixed_width) printf 'ABCDEFGHIJ\nXYZ12345\n' ;;
    read_vecmat)         printf '1,2,3\n4,5,6,7\n' ;;
    read_semicolon)      printf '1.5, 2.6;\n' ;;
    h3b_readvec)         printf '1.5, 2.5, 3.5\n' ;;
    *)                   : ;;
    esac
}

while read -r name src; do
    [ -z "$name" ] && continue
    work="$(mktemp -d)"
    if [ "$src" = h3b ]; then
        cp "$HERE/h3b/test_$name.hal" "$work/"
    elif [ "$src" = h5 ]; then
        cp "$HERE/../../../halmat2-fixtures/h5/test_$name.hal" "$work/"
    elif [ "$src" = local ]; then
        cp "$HERE/decks/test_$name.hal" "$work/"
    else
        cp "$TESTS/test_$name.hal" "$work/"
    fi
    ( cd "$work" && HALSFC "test_$name.hal" >/dev/null ) || true
    if grep -q 'ERROR #' "$work/current.results/pass1.rpt"; then
        echo "FATAL: test_$name.hal did not compile clean" >&2
        grep 'ERROR #' "$work/current.results/pass1.rpt" | head -3 >&2 || true
        rm -rf "$work"; exit 1
    fi
    mkdir -p "$FIX/test_$name"
    for f in halmat.bin litfile0.bin COMMON0.out COMMON0.out.bin.gz; do
        [ -f "$work/$f" ] && cp "$work/$f" "$FIX/test_$name/"
    done
    # single-literal-pool compiles emit litfile.bin; the harness reads litfile0.bin
    if [ ! -f "$FIX/test_$name/litfile0.bin" ] && [ -f "$work/litfile.bin" ]; then
        cp "$work/litfile.bin" "$FIX/test_$name/litfile0.bin"
    fi
    stdin_for "$name" > "$FIX/test_$name/stdin.dat"
    run1="$work/r1.out"; run2="$work/r2.out"
    ( cd "$FIX/test_$name" && "$BIN" halmat.bin < stdin.dat > "$run1" 2> "$work/r1.err" )
    ( cd "$FIX/test_$name" && "$BIN" halmat.bin < stdin.dat > "$run2" 2> "$work/r2.err" )
    cmp -s "$run1" "$run2" || { echo "FATAL: $name stock output not 2-run stable" >&2; rm -rf "$work"; exit 1; }
    [ -s "$work/r1.err" ] && { echo "FATAL: $name stock wrote stderr: $(cat "$work/r1.err")" >&2; rm -rf "$work"; exit 1; }
    cp "$run1" "$OUTDIR/interp_h3b_$name.out"
    rm -rf "$work"
    CAP=$((CAP+1))
    echo "captured interp_h3b_$name.out ($(wc -c < "$OUTDIR/interp_h3b_$name.out") bytes)"
done <<< "$(echo "$DECKS" | grep -v '^\s*$')"

# Exit gate: every deck must have printed its own capture line; an
# incomplete golden set must never pass downstream as "all captured".
NDECK=$(echo "$DECKS" | grep -cv '^[[:space:]]*$')
[ "$CAP" -eq "$NDECK" ] || { echo "FATAL: incomplete capture ($CAP/$NDECK)" >&2; exit 1; }
echo "GEN OK: $CAP/$NDECK decks captured"
