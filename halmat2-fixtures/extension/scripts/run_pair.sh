#!/usr/bin/env bash
# compile 2 units in separate dirs, run linked via @list. usage: run_pair.sh A.hal B.hal OUTDIR TAG
set -u
export PATH="/tmp/halmat2-oracle/XCOM-I:/tmp/halmat2-oracle/Source Code/PASS.REL32V0:/tmp/halmat2-oracle/ported/PASS1.PROCS:$PATH"
wd=$(mktemp -d /tmp/extcorpus-run.XXXXXX)
listf="$wd/list.txt"; : > "$listf"
for src in "$1" "$2"; do
  ud="$wd/$(basename $src .hal)"; mkdir -p "$ud"; cp "$src" "$ud/"
  ( cd "$ud" && HALSFC "$(basename $src)" >/dev/null ) || { echo "HALSFC-FAIL $src"; rm -rf "$wd"; exit 90; }
  echo "$ud" >> "$listf"
done
out="$3"; mkdir -p "$out"; tag="$4"
( cd "$wd" && timeout 60 /tmp/halmat2-oracle/yaHALMAT2/src/yaHALMAT2 "@$listf" ) > "$out/${tag}.stdout" 2> "$out/${tag}.stderr"
echo "rc=$?"
for u in "$wd"/*/; do /tmp/halmat2-oracle/yaHALMAT2/src/yaHALMAT2 --disasm "$u/halmat.bin" >> "$out/${tag}.disasm" 2>&1; done
rm -rf "$wd"
