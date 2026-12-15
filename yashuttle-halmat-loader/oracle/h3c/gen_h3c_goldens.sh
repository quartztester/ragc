#!/usr/bin/env bash
# H3c goldens: HALSFC-compile each deck fixture, capture the STOCK
# yaHALMAT2 binary's raw stdout/stderr under --time-scale 100000 TWICE
# (byte-stability requirement), and stage the compiled inputs
# (halmat.bin/litfile0.bin/COMMON0.out(.gz)) under oracle/h3c/fixtures/.
# usage: gen_h3c_goldens.sh [name ...]   (default: full deck from manifest.tsv)
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
SR="${SCRATCH_ROOT:-/tmp/opencode/scratch/77f5f0edf799/fleet}"   # FLEET-ENV v3: SCRATCH_ROOT holds halmat2-oracle + h4-oracle-build
BIN="${YAHALMAT2:-$SR/h4-oracle-build/yaHALMAT2/src/yaHALMAT2}"   # stock binary (halmat2-oracle copy is an H4 stub); YAHALMAT2= per H3b runner convention
export PATH="$SR/halmat2-oracle/XCOM-I:$SR/halmat2-oracle/Source Code/PASS.REL32V0:$SR/halmat2-oracle/ported/PASS1.PROCS:$PATH"
SRC="$HERE/../../tests/../src"   # unused; deck sources staged under oracle/h3c/src
FIX="$HERE/fixtures"
OUT="$HERE/goldens"
mkdir -p "$FIX" "$OUT" "$HERE/src"
DECK="$@"
if [ -z "$DECK" ]; then DECK=$(awk '{print $1}' "$HERE/deck.txt"); fi
rc_all=0
for name in $DECK; do
  base="test_$name"
  hal="$HERE/src/$base.hal"
  [ -f "$hal" ] || { echo "$name NO-SRC"; rc_all=1; continue; }
  wd=$(mktemp -d /tmp/h3c-gen.XXXXXX)
  cp "$hal" "$wd/"
  ( cd "$wd" && HALSFC "$base.hal" >compile.out 2>compile.err ) || { echo "$name COMPILE-FAIL"; rc_all=1; rm -rf "$wd"; continue; }
  mkdir -p "$FIX/$base"
  for f in halmat.bin litfile0.bin COMMON0.out COMMON0.out.bin.gz; do
    [ -f "$wd/$f" ] && cp "$wd/$f" "$FIX/$base/" || rm -f "$FIX/$base/$f"
  done
  ( cd "$wd" && timeout 60 "$BIN" --time-scale 100000 halmat.bin ) >"$OUT/$base.out" 2>"$OUT/$base.err"; r1=$?
  ( cd "$wd" && timeout 60 "$BIN" --time-scale 100000 halmat.bin ) >"$OUT/$base.out2" 2>"$OUT/$base.err2"; r2=$?
  if ! cmp -s "$OUT/$base.out" "$OUT/$base.out2" || [ "$r1" != "$r2" ]; then
    echo "$name UNSTABLE r1=$r1 r2=$r2"; rc_all=1
  else
    echo "$name ok rc=$r1 bytes=$(wc -c <"$OUT/$base.out")"
  fi
  rm -f "$OUT/$base.out2" "$OUT/$base.err2"
  rm -rf "$wd"
done
exit $rc_all
