#!/bin/sh
# Oracle build for the DebuggerHookAGS port (increment 3, debugger tier).
# Links stock DebuggerHookAGS.c + symbol_table.c + nbfgets.c + engine TUs
# verbatim against the silent socket stubs in debugger_probe.c.
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -o /tmp/debugger_probe debugger_probe.c \
    "$STOCK/yaAGS/DebuggerHookAGS.c" \
    "$STOCK/yaAGS/symbol_table.c" "$STOCK/yaAGS/nbfgets.c" \
    "$STOCK/yaAGC/NormalizeSourceName.c" \
    "$STOCK/yaAGS/aea_engine.c" "$STOCK/yaAGS/aea_engine_init.c" \
    -I"$STOCK/yaAGS" -I"$STOCK/yaAGC" -lm -lpthread
echo "probe: /tmp/debugger_probe"
