#!/usr/bin/env bash
# H3-lite goldens (sw-155-h3lite, #48 row 15): capture the STOCK yaHALMAT2
# binary's raw stdout for the 7 h5 deck fixtures the H3a interpreter failed
# as tests/golden/interp_<name>.out; tests/interp_h3lite.rs replays each
# through the Rust Interp byte-for-byte. Each golden is 2-run stable (the
# oracle is re-run and cmp-checked before the golden is accepted).
#
# Fixture sources: halmat2-fixtures/h5/test_<name>.hal (canonical corpus,
# mirrored under oracle/h3lite/hal/ for provenance). Only halmat.bin /
# litfile0.bin / COMMON0.out(.gz) are copied into tests/fixtures.
#
# Env: ORACLE=${ORACLE:-$SCRATCH_ROOT/halmat2-oracle} (the /tmp/opencode/
# workspace default below is DEAD per FLEET-ENV v3 — export ORACLE).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ORACLE="${ORACLE:-/tmp/opencode/workspace/fleet/halmat2-oracle}"
[ -x "$ORACLE/yaHALMAT2/src/yaHALMAT2" ] || { echo "ORACLE not at $ORACLE — export ORACLE=\$SCRATCH_ROOT/halmat2-oracle" >&2; exit 1; }
ROOT="$(cd "$HERE/../../.." && pwd)"
FIX="$HERE/../../tests/fixtures"
OUTDIR="$HERE/../../tests/golden"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
BIN="$ORACLE/yaHALMAT2/src/yaHALMAT2"
mkdir -p "$OUTDIR"

for name in array matrix arith_edge char_ops proc proc_valname arr2d_ops arr2d_nonsq negwrap negwrap1d; do
    src="$HERE/hal/test_$name.hal"
    [ -f "$src" ] || src="$ROOT/halmat2-fixtures/h5/test_$name.hal"
    work="$(mktemp -d)"
    cp "$src" "$work/"
    ( cd "$work" && HALSFC "test_$name.hal" >/dev/null )
    mkdir -p "$FIX/test_$name"
    for f in halmat.bin litfile0.bin COMMON0.out COMMON0.out.bin.gz; do
        [ -f "$work/$f" ] && cp "$work/$f" "$FIX/test_$name/"
    done
    ( cd "$FIX/test_$name" && "$BIN" halmat.bin ) > "$OUTDIR/interp_$name.out"
    # 2-run stability: identical stdout on a re-run is mandatory.
    ( cd "$FIX/test_$name" && "$BIN" halmat.bin ) > "$work/rerun.out" 2>/dev/null
    cmp "$OUTDIR/interp_$name.out" "$work/rerun.out" || { echo "UNSTABLE golden: $name" >&2; exit 1; }
    rm -rf "$work"
    echo "captured interp_$name.out ($(wc -c < "$OUTDIR/interp_$name.out") bytes)"
done
