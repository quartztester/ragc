#!/usr/bin/env bash
# compile+run one .hal; usage: run_one.sh FILE.hal OUTDIR TAG -> stdout.bin stderr.bin rc
set -u
ORACLE="${ORACLE:?set ORACLE to stock halmat oracle dir (e.g. \$SCRATCH_ROOT/halmat2-oracle)}"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"
src="$1"; out="$2"; tag="$3"
wd=$(mktemp -d /tmp/extcorpus-run.XXXXXX)
cp "$src" "$wd/"; base=$(basename "$src")
( cd "$wd" && HALSFC "$base" >compile.out 2>compile.err ); hrc=$?
if [ $hrc -ne 0 ]; then echo "HALSFC-FAIL rc=$hrc"; sed 's/^/  /' "$wd/compile.err" "$wd/compile.out" 2>/dev/null | head -20; rm -rf "$wd"; exit 90; fi
mkdir -p "$out"
( cd "$wd" && timeout 60 $ORACLE/yaHALMAT2/src/yaHALMAT2 halmat.bin ) >"$out/$(basename $src .hal).stdout" 2>"$out/$(basename $src .hal).stderr"
echo "rc=$?"
$ORACLE/yaHALMAT2/src/yaHALMAT2 --disasm "$wd/halmat.bin" >"$out/$(basename $src .hal).disasm" 2>&1
rm -rf "$wd"
