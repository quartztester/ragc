#!/bin/sh
# oracle/gen_goldens.sh — regenerate tests/golden/* from the C oracle, then
# diff the Rust twin against them. Requires gcc + the stock checkout
# (YAGPC2_ROOT / YAGPC2_FCM overrides). Run from anywhere.
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
GOLD=$root/tests/golden
FIX=$here/fixtures
FCM="${YAGPC2_FCM:?set YAGPC2_FCM to stock countup.fcm (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/test/fixtures/countup.fcm)}"
sh "$here/build.sh"
PROBE=$here/build/probe
rust="cargo run -q -j2 --manifest-path $root/Cargo.toml --bin probe --"
work=$(mktemp -d "${TMPDIR:-/tmp}/yage-golden.XXXXXX")

mkdir -p "$GOLD"
"$PROBE" dump-fresh "$work/fresh.json" 2>/dev/null
"$PROBE" dump-rich  "$work/rich.json"  2>/dev/null

# --state roundtrip: replay rich's dump onto a fresh stock machine
mkdir "$work/stage"
cp "$work/rich.json" "$work/stage/state.json"
cp "$work/rich.json.protect.bin" "$work/stage/rich.json.protect.bin"
( cd "$work/stage" && "$PROBE" load-apply state.json "$FCM" roundtrip.json 2>/dev/null )
cp "$work/stage/roundtrip.json" "$work/stage/roundtrip.json.protect.bin" "$work/"

# legacy-capture semantics: hex/dec mixes, short arrays, non-bool arms
"$PROBE" load-apply "$FIX/legacy_state.json" "$FCM" "$work/legacy.json" 2>/dev/null

# error paths: stderr + exit codes, relative paths for stability
cp "$FIX/broken.txt" "$FIX/protect_ref.json" "$work/stage/"
(
  cd "$work/stage"
  set +e  # the protect-missing case is SUPPOSED to exit 1
  echo "== badjson"
  "$PROBE" load-apply broken.txt "$FCM" out-bad.json 2>&1; echo "rc=$?"
  echo "== missing-state-file"
  "$PROBE" load-apply nonexistent.json "$FCM" out-missing.json 2>&1; echo "rc=$?"
  echo "== protect-missing"
  "$PROBE" load-apply protect_ref.json "$FCM" out-protect.json 2>&1; echo "rc=$?"
) > "$work/errors.txt"
"$PROBE" diff-snap > "$work/diff.txt"

# a failed load must leave the machine untouched (out == fresh, modulo the
# per-dump protect-FILENAME line, which names its own output)
for o in out-bad out-missing; do
    grep -v '"protect":' "$work/fresh.json" > "$work/a.f"
    grep -v '"protect":' "$work/stage/$o.json" > "$work/b.f"
    diff "$work/a.f" "$work/b.f"
    cmp "$work/fresh.json.protect.bin" "$work/stage/$o.json.protect.bin"
done
[ ! -e "$work/stage/out-protect.json" ]

for f in fresh.json fresh.json.protect.bin rich.json rich.json.protect.bin \
         roundtrip.json roundtrip.json.protect.bin legacy.json \
         legacy.json.protect.bin errors.txt diff.txt; do
    cp "$work/$f" "$GOLD/$f"
done
rm -rf "$work"
echo "goldens regenerated from stock oracle"

# Rust twin must reproduce every byte
sh "$here/run_goldens.sh"
echo "rust twin matches all goldens"
