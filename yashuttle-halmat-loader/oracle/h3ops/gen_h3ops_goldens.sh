#!/usr/bin/env bash
# H3ops goldens (sw-155-ops1): HALSFC-compile each deck, capture the
# STOCK yaHALMAT2 binary's raw stdout/stderr TWICE (byte-stability gate),
# stage compiled inputs under oracle/h3ops/fixtures/. Clone of
# oracle/h3b/gen_h3b_goldens.sh minus the stdin/argv/raf columns (all
# three decks are plain runs).
# usage: gen_h3ops_goldens.sh [name ...]   (default: full deck from cases.tsv)
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
SR=${SCRATCH_ROOT:-/tmp/opencode/scratch/77f5f0edf799/fleet}
BIN="${YAHALMAT2:-$SR/h4-oracle-build/yaHALMAT2/src/yaHALMAT2}"   # working stock binary (halmat2-oracle copy is an H4 stub)
export PATH="$SR/halmat2-oracle/XCOM-I:$SR/halmat2-oracle/Source Code/PASS.REL32V0:$SR/halmat2-oracle/ported/PASS1.PROCS:$PATH"
FIX="$HERE/fixtures"
OUT="$HERE/goldens"
mkdir -p "$FIX" "$OUT"
DECK="$@"
if [ -z "$DECK" ]; then DECK=$(tail -n +2 "$HERE/cases.tsv" | cut -f1); fi
rc_all=0
: >"$HERE/manifest.tsv.tmp"
printf 'case\trun_rc\trun_note\tstdin_file\targv\n' >>"$HERE/manifest.tsv.tmp"
for name in $DECK; do
  base="test_$name"
  hal="$HERE/src/$base.hal"
  [ -f "$hal" ] || { echo "$name NO-SRC"; rc_all=1; continue; }
  wd=$(mktemp -d "$SR/h3ops-gen.XXXXXX")
  srcbase="$(basename "$hal")"
  cp "$hal" "$wd/"
  ( cd "$wd" && HALSFC "$srcbase" >compile.out 2>compile.err )
  # HALSFC rc covers PASS2 too and aborts with rc=240 for decks with
  # STRUCTURE/ARRAY declarations even while PASS1 emitted a full, valid
  # halmat.bin (that bin is the golden capture input). Gate on PASS1
  # diagnostics + bin presence, not the combined rc.
  if grep -qE '^ +\*+ [A-Z0-9]+ +ERROR #' "$wd/pass1.rpt" || [ ! -f "$wd/halmat.bin" ]; then
    echo "$name COMPILE-FAIL"; rc_all=1; rm -rf "$wd"; continue
  fi
  run() { ( cd "$wd" && timeout 60 "$BIN" halmat.bin ) >"$1.out" 2>"$1.err"; echo $?; }
  r1=$(run "$wd/r1"); r2=$(run "$wd/r2")
  if ! cmp -s "$wd/r1.out" "$wd/r2.out" || ! cmp -s "$wd/r1.err" "$wd/r2.err" || [ "$r1" != "$r2" ]; then
    echo "$name UNSTABLE r1=$r1 r2=$r2"; rc_all=1; rm -rf "$wd"; continue
  fi
  mkdir -p "$FIX/$base"
  for f in halmat.bin litfile0.bin litfile.bin COMMON0.out COMMON0.out.bin.gz; do
    [ -f "$wd/$f" ] && cp "$wd/$f" "$FIX/$base/" || rm -f "$FIX/$base/$f"
  done
  cp "$wd/r1.out" "$OUT/$base.out"; cp "$wd/r1.err" "$OUT/$base.err"; echo "$r1" >"$OUT/$base.rc"
  echo "$name ok rc=$r1 bytes=$(wc -c <"$wd/r1.out")"
  printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$r1" "run_rc=$r1; stock binary verbatim" "-" "-" >>"$HERE/manifest.tsv.tmp"
  rm -rf "$wd"
done
mv "$HERE/manifest.tsv.tmp" "$HERE/manifest.tsv"
exit $rc_all
