#!/bin/sh
# Build the stock yaGPC2 timing+schedule oracle: oracle/stock/*.c compile
# VERBATIM (timing.c, schedule.c — sha256-checked below), plus the stock
# sibling support sources they link against (mcm.c, regmem.c, util.c) and
# their headers, pulled read-only from $STOCK at build time (support modules
# belong to other tiers; only this tier's four files are committed here).
# probe.c is our driver; it also supplies the three cpu.c helpers the tier
# links against (cpu_r/cpu_g_expand/cpu_g_shift_cnt, bodies copied verbatim
# from src/cpu.c) so the oracle needs no cpu.c / whole-emulator link.
#   STOCK=/path/to/yaGPC2 ./build.sh   ->  ./yagpc_probe
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
STOCK="${STOCK:?set STOCK to stock yaGPC2 tree (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2)}"
OUT="$HERE/.build"
rm -rf "$OUT"; mkdir -p "$OUT"

# Verbatim guard: committed tier files must match the stock tree exactly.
for f in timing.c timing.h schedule.c schedule.h; do
    cmp "$HERE/stock/$f" "$STOCK/src/$f" || { echo "FATAL: stock/$f differs from $STOCK/src/$f"; exit 1; }
done
cp "$HERE/stock/"*.c "$HERE/stock/"*.h "$OUT/"
for f in mcm.c regmem.c util.c cpu.h instr.h mcm.h membus.h regmem.h util.h; do
    cp "$STOCK/src/$f" "$OUT/"
done

cc -O1 -std=c11 -w -I "$OUT" -o "$HERE/yagpc_probe" \
    "$HERE/probe.c" "$OUT/timing.c" "$OUT/schedule.c" \
    "$OUT/mcm.c" "$OUT/regmem.c" "$OUT/util.c"
echo "built: $HERE/yagpc_probe"
