#!/bin/sh
# Build the yashuttle-models-mem stock-C oracle.
#   STOCK=/path/to/yaGPC2/src ./build.sh   -> ./probe
# Defaults to the read-only reference tree.  The tier files (mmumodel.c,
# mtumodel.c) are compiled from this dir's VERBATIM copies (oracle/stock/);
# everything else links as stock TUs from the reference tree, unmodified.
# One binary drives both models (`probe mmu|mtu <wsdir>`).  The MTU link
# set mirrors the stock Makefile's test_mtumodel rule (the model calls
# mdmdev/eiu/mec/lps/vehdyn hooks); the MMU adds its own support tier
# (volsource, discretes, compat).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
STOCK="${STOCK:?set STOCK to stock yaGPC2 src dir (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/src)}"
INTEG=${INTEG:-$(dirname "$STOCK")/../yaGpcIntegration}
OUT=${MODELS_MEM_ORACLE_BUILD:-$HERE}
[ -f "$STOCK/mmumodel.c" ] || { echo "STOCK=$STOCK not a yaGPC2 src dir" >&2; exit 1; }

CFLAGS="-std=c11 -O1 -w -I $STOCK -I $INTEG -I $HERE/stock"

gcc $CFLAGS -c "$HERE/stock/mmumodel.c" -o "$OUT/mmumodel.o"
gcc $CFLAGS -c "$HERE/stock/mtumodel.c" -o "$OUT/mtumodel.o"
for f in volsource compat json envcache discretes mdmdev landaids adtaair \
         startrk kuradar lpsmodel eiumodel mecmodel valvemodel vehdyn \
         physics; do
    gcc $CFLAGS -c "$STOCK/$f.c" -o "$OUT/sup_$f.o"
done
gcc $CFLAGS -c "$HERE/probe.c" -o "$OUT/probe.o"
gcc "$OUT/probe.o" "$OUT/mmumodel.o" "$OUT/mtumodel.o" \
    "$OUT"/sup_*.o -lm -pthread -o "$OUT/probe"
echo "built: $OUT/probe"
