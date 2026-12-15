#!/usr/bin/env bash
# Run one H5 vendored fixture through the stock oracle and diff against the
# golden. Usage: run.sh NAME  (NAME in: simple_do ifelse while discrete_for
# case nested proc array matrix proc_valname arr2d_ops char_ops goto_if
# arith_edge exit_label arr2d_nonsq negwrap negwrap1d). Prints PASS/FAIL like run_fixture.sh.
set -u
# ORACLE (required): stock yaHALMAT2 oracle dir; convention: $SCRATCH_ROOT/halmat2-oracle
: "${ORACLE:?ORACLE must be set to the stock yaHALMAT2 oracle dir (convention: \$SCRATCH_ROOT/halmat2-oracle)}"
HALSFC="$ORACLE/Source Code/PASS.REL32V0/HALSFC"
export PATH="$(dirname "$HALSFC"):$PATH"
YAHALMAT2="$ORACLE/yaHALMAT2/src/yaHALMAT2"
here="$(cd "$(dirname "$0")/.." && pwd)"   # halmat2-fixtures/h5
name="$1"
wd=$(mktemp -d)
trap 'rm -rf "$wd"' EXIT
cp "$here/test_$name.hal" "$wd/"
( cd "$wd" && "$HALSFC" "test_$name.hal" >/dev/null ) || { echo "FAIL: $name (HALSFC)"; exit 1; }
"$YAHALMAT2" "$wd/halmat.bin" >"$wd/actual.stdout" 2>"$wd/actual.stderr"; rc=$?
if [ "$rc" = 0 ] && cmp -s "$wd/actual.stdout" "$here/goldens/$name.stdout" \
   && cmp -s "$wd/actual.stderr" "$here/goldens/$name.stderr"; then
    echo "PASS: $name"; exit 0
else
    echo "FAIL: $name (rc=$rc)"; diff "$here/goldens/$name.stdout" "$wd/actual.stdout" | head -10; exit 1
fi
