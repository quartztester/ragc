#!/usr/bin/env bash
# H3a interp goldens: capture the STOCK yaHALMAT2 binary's raw stdout per
# class-0 fixture as tests/golden/interp_<name>.out; tests/interp_hal.rs
# replays each through the Rust Interp byte-for-byte.
#
# Fixtures already committed under tests/fixtures are captured in place;
# new class-0 scenarios are compiled fresh with the stock HALSFC passes
# (deterministic output; only halmat.bin / litfile0.bin / COMMON0.out(.gz)
# are copied back — pass1.rpt carries a date stamp and is not needed).
#
# Scope rule: no procedures (PCAL/FCAL), READ, arrayed-paragraph replay,
# structures, SCHEDULE/TASK, or ERON — those are H3b/H3c per recon.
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
TESTS="$ORACLE/yaHALMAT2/src/tests"
mkdir -p "$OUTDIR"

# committed fixtures: capture in place (test_repeat ships with H1)
( cd "$FIX/test_repeat" && "$BIN" halmat.bin ) > "$OUTDIR/interp_repeat.out"
echo "captured interp_repeat.out ($(wc -c < "$OUTDIR/interp_repeat.out") bytes)"

# fresh class-0 scenarios (DO CASE, CFOR/WHILE, DFOR bounds + UNTIL posttest,
# list-form DO FOR). Sources: local oracle/hal/hal/
# when present, else the stock tests/hal corpus.
for name in case_else cfor dfor_zero dfor_until_posttest for_list if_wrap; do
    work="$(mktemp -d)"
    if [ -f "$HERE/hal/test_$name.hal" ]; then cp "$HERE/hal/test_$name.hal" "$work/"; else cp "$TESTS/hal/test_$name.hal" "$work/"; fi
    ( cd "$work" && HALSFC "test_$name.hal" >/dev/null )
    mkdir -p "$FIX/test_$name"
    for f in halmat.bin litfile0.bin COMMON0.out COMMON0.out.bin.gz; do
        [ -f "$work/$f" ] && cp "$work/$f" "$FIX/test_$name/"
    done
    ( cd "$FIX/test_$name" && "$BIN" halmat.bin ) > "$OUTDIR/interp_$name.out"
    rm -rf "$work"
    echo "captured interp_$name.out ($(wc -c < "$OUTDIR/interp_$name.out") bytes)"
done
