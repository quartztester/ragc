#!/bin/sh
# Oracle build for the symbol_table.c port (increment 3, symtab tier).
# Links stock symbol_table.c + nbfgets.c verbatim against the engine TUs
# and silent stubs in symtab_probe.c.  NormalizeSourceName.c comes from
# the shared yaAGC tier (symbol_table.c calls it in OpenSourceFile).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -o /tmp/symtab_probe symtab_probe.c \
    "$STOCK/yaAGS/symbol_table.c" "$STOCK/yaAGS/nbfgets.c" \
    "$STOCK/yaAGC/NormalizeSourceName.c" \
    "$STOCK/yaAGS/aea_engine.c" "$STOCK/yaAGS/aea_engine_init.c" \
    -I"$STOCK/yaAGS" -I"$STOCK/yaAGC" -lm -lpthread
echo "probe: /tmp/symtab_probe"
