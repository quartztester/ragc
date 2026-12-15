#!/usr/bin/env bash
# Run one READ-stdin case through the stock oracle.
# usage: run_one.sh CASE OUTDIR  -> OUTDIR/CASE.{stdout,stderr}, prints "rc=N opcodes=..."
set -u
: "${HALMAT2_ORACLE:=/tmp/opencode/workspace/fleet/halmat2-oracle}"
# halmat2-oracle's src/yaHALMAT2 is the H4-era stub ("awaits H3 tier"); the
# working relocated build of the same stock tree is under h4-oracle-build.
YAHALMAT2="${YAHALMAT2:-/tmp/opencode/workspace/fleet/h4-oracle-build/yaHALMAT2/src/yaHALMAT2}"
export PATH="$HALMAT2_ORACLE/XCOM-I:$HALMAT2_ORACLE/Source Code/PASS.REL32V0:$HALMAT2_ORACLE/ported/PASS1.PROCS:$PATH"
here="$(cd "$(dirname "$0")/.." && pwd)"
case_name="$1"; out="$2"
row=$(awk -F'\t' -v c="$case_name" '$1==c{print $2"\t"$3; exit}' "$here/scripts/cases.tsv")
src="${row%%$'\t'*}"; stdin_file="${row#*$'\t'}"
[ -n "$src" ] && [ -f "$here/$src" ] && [ -f "$here/$stdin_file" ] || { echo "unknown case $case_name"; exit 2; }
wd=$(mktemp -d /tmp/readstdin-run.XXXXXX)
trap 'rm -rf "$wd"' EXIT
base=$(basename "$src")
cp "$here/$src" "$wd/"
( cd "$wd" && HALSFC "$base" >compile.out 2>&1 ) || { echo "HALSFC-FAIL"; sed 's/^/  /' "$wd/compile.out" | head -20; exit 90; }
mkdir -p "$out"
( cd "$wd" && timeout 60 "$YAHALMAT2" halmat.bin ) <"$here/$stdin_file" >"$out/$case_name.stdout" 2>"$out/$case_name.stderr"
rc=$?
# IO-family opcodes present in the compiled deck (file-IO surface this case exercises)
ops=$("$YAHALMAT2" --disasm "$wd/halmat.bin" 2>/dev/null \
  | grep -oE ' (READ|RDAL|WRIT|FILE|IDEF|ICLS|CLOS|XXST|XXAR|XXND) ' | tr -d ' ' | sort -u | paste -sd, -)
echo "rc=$rc opcodes=$ops"
