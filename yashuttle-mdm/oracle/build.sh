#!/bin/sh
# Build the stock mdm-tier golden probe: oracle/stock/*.c VERBATIM + probe.c
# stubs/shim.  Sibling headers (vehdyn.h, startrk.h, ...) come from the pinned
# VirtualAGC tree; sibling CODE never links -- probe.c supplies it.
#   STOCK=/path/to/virtualagc/yaShuttle/yaGPC2 ./build.sh
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
STOCK="${STOCK:?set STOCK to stock yaGPC2 tree (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2)}"
test -f "$STOCK/src/vehdyn.h" || { echo "STOCK=$STOCK has no src/vehdyn.h" >&2; exit 1; }
# oracle/stock must stay verbatim:
for f in mdmdev.c mdmdev.h discretes.c discretes.h; do
  cmp -s "$HERE/stock/$f" "$STOCK/src/$f" || { echo "oracle/stock/$f differs from stock" >&2; exit 1; }
done
gcc -O0 -g -std=gnu11 -w \
    -I "$HERE/stock" -I "$STOCK/src" \
    -o "$HERE/mdm_probe" \
    "$HERE/probe.c" "$HERE/stock/mdmdev.c" "$HERE/stock/discretes.c" -lm
echo "built: $HERE/mdm_probe"
# Regenerate goldens (from the crate root):
#   for s in hfe imu jets readback crew crewtypes uplink gps downlink fcrelay dec modes \
#            report dsc_wire dsc_port dsc_port_bad dsc_port_ok dsc_bus dsc_hist; do
#     ./oracle/mdm_probe $s > tests/golden/$s.txt 2>&1
#   done
