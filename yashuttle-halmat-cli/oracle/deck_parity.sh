#!/usr/bin/env bash
# Deck parity probe: run every h5 fixture through the PORTED yashuttle-halmat-cli
# binary and byte-compare stdout/stderr (+rc) against the committed stock goldens.
# Required env:
#   HALMAT2_ORACLE  oracle root (provides "Source Code/PASS.REL32V0/HALSFC")
#   PORTED_CLI      path to the release yashuttle-halmat-cli binary under test
# Optional:
#   PARITY_OUT      dir for per-fixture diffs (default: mktemp, path printed)
# Exit 0 iff all fixtures MATCH. Prints one MATCH/DIFF line per fixture.
set -u
: "${HALMAT2_ORACLE:?required: oracle root dir}"
: "${PORTED_CLI:?required: ported yashuttle-halmat-cli binary}"
HALSFC="$HALMAT2_ORACLE/Source Code/PASS.REL32V0/HALSFC"
export PATH="$(dirname "$HALSFC"):$PATH"   # stock PATH recipe from h5/scripts/run.sh
here="$(cd "$(dirname "$0")/../.." && pwd)"   # repo root
deck="$here/halmat2-fixtures/h5"
out="${PARITY_OUT:-$(mktemp -d)}"; mkdir -p "$out"
fail=0
for name in $(cut -f1 "$deck/manifest.tsv" | tail -n +2); do
    wd=$(mktemp -d)
    cp "$deck/test_$name.hal" "$wd/"
    if ! ( cd "$wd" && "$HALSFC" "test_$name.hal" >/dev/null 2>&1 ); then
        echo "DIFF: $name (HALSFC compile failed)"; fail=1; rm -rf "$wd"; continue
    fi
    "$PORTED_CLI" "$wd/halmat.bin" </dev/null >"$wd/actual.stdout" 2>"$wd/actual.stderr"; rc=$?
    if [ "$rc" = 0 ] && cmp -s "$wd/actual.stdout" "$deck/goldens/$name.stdout" \
       && cmp -s "$wd/actual.stderr" "$deck/goldens/$name.stderr"; then
        echo "MATCH: $name"
    else
        echo "DIFF: $name (rc=$rc)"
        diff -u "$deck/goldens/$name.stdout" "$wd/actual.stdout" >"$out/$name.stdout.diff"
        diff -u "$deck/goldens/$name.stderr" "$wd/actual.stderr" >"$out/$name.stderr.diff"
        fail=1
    fi
    rm -rf "$wd"
done
echo "diffs: $out"
exit $fail
