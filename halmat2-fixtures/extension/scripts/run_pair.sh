#!/usr/bin/env bash
# compile 2 units in separate dirs, run linked via @list. usage: run_pair.sh A.hal B.hal OUTDIR TAG
set -u
# ORACLE (required): stock yaHALMAT2 oracle dir; convention: $SCRATCH_ROOT/halmat2-oracle
: "${ORACLE:?ORACLE must be set to the stock yaHALMAT2 oracle dir (convention: \$SCRATCH_ROOT/halmat2-oracle)}"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
wd=$(mktemp -d /tmp/extcorpus-run.XXXXXX)
listf="$wd/list.txt"; : > "$listf"
for src in "$1" "$2"; do
  ud="$wd/$(basename $src .hal)"; mkdir -p "$ud"; cp "$src" "$ud/"
  ( cd "$ud" && HALSFC "$(basename $src)" >/dev/null ) || { echo "HALSFC-FAIL $src"; rm -rf "$wd"; exit 90; }
  echo "$ud" >> "$listf"
done
out="$3"; mkdir -p "$out"; tag="$4"
( cd "$wd" && timeout 60 "$ORACLE/yaHALMAT2/src/yaHALMAT2" "@$listf" ) > "$out/${tag}.stdout" 2> "$out/${tag}.stderr"
echo "rc=$?"
for u in "$wd"/*/; do "$ORACLE/yaHALMAT2/src/yaHALMAT2" --disasm "$u/halmat.bin" >> "$out/${tag}.disasm" 2>&1; done
rm -rf "$wd"
