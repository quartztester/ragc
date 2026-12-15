#!/usr/bin/env bash
# H3b goldens: HALSFC-compile each deck fixture, capture the STOCK
# yaHALMAT2 binary's raw stdout/stderr TWICE (byte-stability gate), and
# stage compiled inputs (halmat.bin/litfile0.bin/COMMON0.out(.gz)) plus any
# stdin feed under oracle/h3b/fixtures/. argv/stdin shape per cases.tsv.
# ext10_percent is a KNOWN-FAIL capture (stock rc=1, PMHD/PMAR/PMIN trio):
# its goldens record stock's failing behavior; see NOTES.md H3b section.
# usage: gen_h3b_goldens.sh [name ...]   (default: full deck from cases.tsv)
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
  [ -f "$hal" ] || hal="$HERE/src/${base%__b}.hal"   # __b variants share the base source
  [ -f "$hal" ] || { echo "$name NO-SRC"; rc_all=1; continue; }
  row=$(awk -F'\t' -v c="$name" '$1==c{print $2"\t"$3}' "$HERE/cases.tsv")
  stdin_file="${row%%	*}"; argv="${row#*	}"
  wd=$(mktemp -d "$SR/h3b-gen.XXXXXX")
  srcbase="$(basename "$hal")"
  cp "$hal" "$wd/"
  ( cd "$wd" && HALSFC "$srcbase" >compile.out 2>compile.err ) || { echo "$name COMPILE-FAIL"; rc_all=1; rm -rf "$wd"; continue; }
  a1=""; [ "$argv" = "-" ] || a1="${argv//RAFDIR/$wd}"
  run() { rm -f "$wd/rafdata.bin"; if [ "$stdin_file" = "-" ]; then ( cd "$wd" && timeout 60 "$BIN" $a1 halmat.bin ) >"$1.out" 2>"$1.err";
          else ( cd "$wd" && timeout 60 "$BIN" $a1 halmat.bin ) <"$HERE/$stdin_file" >"$1.out" 2>"$1.err"; fi; echo $?; }
  r1=$(run "$wd/r1"); r2=$(run "$wd/r2")
  if ! cmp -s "$wd/r1.out" "$wd/r2.out" || ! cmp -s "$wd/r1.err" "$wd/r2.err" || [ "$r1" != "$r2" ]; then
    echo "$name UNSTABLE r1=$r1 r2=$r2"; rc_all=1; rm -rf "$wd"; continue
  fi
  mkdir -p "$FIX/$base"
  for f in halmat.bin litfile0.bin COMMON0.out COMMON0.out.bin.gz; do
    [ -f "$wd/$f" ] && cp "$wd/$f" "$FIX/$base/" || rm -f "$FIX/$base/$f"
  done
  if [ "$stdin_file" = "-" ]; then rm -f "$FIX/$base/stdin.txt"; else cp "$HERE/$stdin_file" "$FIX/$base/stdin.txt"; fi
  if [ "$argv" = "-" ]; then rm -f "$FIX/$base/raf.txt"; else printf '%s\n' "B,8" > "$FIX/$base/raf.txt"; fi
  cp "$wd/r1.out" "$OUT/$base.out"; cp "$wd/r1.err" "$OUT/$base.err"; echo "$r1" >"$OUT/$base.rc"
  echo "$name ok rc=$r1 bytes=$(wc -c <"$wd/r1.out")"
  printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$r1" "run_rc=$r1; stock binary verbatim" "$stdin_file" "$argv" >>"$HERE/manifest.tsv.tmp"
  [ "$argv" = "-" ] || cp "$wd/rafdata.bin" "$FIX/$base/raf.expected.bin" 2>/dev/null
  rm -rf "$wd"
done
mv "$HERE/manifest.tsv.tmp" "$HERE/manifest.tsv"
exit $rc_all
