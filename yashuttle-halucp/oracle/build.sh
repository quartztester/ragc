#!/bin/sh
# Build the yashuttle-halucp stock-C oracle.
#   STOCK=/path/to/yaGPC2/src ./build.sh   -> ./halucp_probe
# Defaults to the read-only reference tree. halucp.c is compiled from
# this dir's VERBATIM copy (oracle/stock/halucp.c); the rest of the
# link set is stock TUs from the reference tree, unmodified (see
# probe.c's header comment for the tier map). gpcops.c is compiled
# verbatim as a build check but not linked (static-only entry points).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
STOCK="${STOCK:?set STOCK to stock yaGPC2 src dir (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/src)}"
INTEG=${INTEG:-$(dirname "$STOCK")/../yaGpcIntegration}
OUT=${HALUCP_ORACLE_BUILD:-$HERE}
[ -f "$STOCK/halucp.c" ] || { echo "STOCK=$STOCK not a yaGPC2 src dir" >&2; exit 1; }

gcc -O1 -w -I "$STOCK" -I "$HERE/stock" -c "$HERE/stock/halucp.c" -o "$OUT/halucp.o"
for f in mcm regmem util floatIBM ebcdic schedule; do
    gcc -O1 -w -I "$STOCK" -c "$STOCK/$f.c" -o "$OUT/$f.o"
done
gcc -O1 -w -I "$STOCK" -c "$HERE/stubs.c" -o "$OUT/stubs.o"
gcc -O1 -w -I "$STOCK" -c "$HERE/probe.c" -o "$OUT/probe.o"
gcc "$OUT/probe.o" "$OUT/halucp.o" "$OUT/stubs.o" \
    "$OUT/mcm.o" "$OUT/regmem.o" "$OUT/util.o" "$OUT/floatIBM.o" \
    "$OUT/ebcdic.o" "$OUT/schedule.o" -lm -o "$OUT/halucp_probe"

# gpcops.c build check (verbatim, not linked — see probe.c header).
gcc -O1 -w -fsyntax-only -I "$STOCK" -I "$INTEG" -I "$HERE/stock" "$HERE/stock/gpcops.c" \
    && echo "gpcops.c: verbatim build check OK"
echo "built: $OUT/halucp_probe"
