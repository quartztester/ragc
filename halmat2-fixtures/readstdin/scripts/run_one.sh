#!/usr/bin/env bash
# Run one READ-stdin case through the stock oracle.
# usage: run_one.sh CASE OUTDIR  -> OUTDIR/CASE.{stdout,stderr}, prints "rc=N opcodes=..."
set -u
# ORACLE (required): stock yaHALMAT2 oracle dir; convention: $SCRATCH_ROOT/halmat2-oracle
: "${ORACLE:?ORACLE must be set to the stock yaHALMAT2 oracle dir (convention: \$SCRATCH_ROOT/halmat2-oracle)}"
# YAHALMAT2 (optional override): ORACLE's own binary is the working stock build
# (md5-identical to the h4-oracle-build copy; the H4-era stub was replaced 2026-12-15).
YAHALMAT2="${YAHALMAT2:-$ORACLE/yaHALMAT2/src/yaHALMAT2}"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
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
