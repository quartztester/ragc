#!/bin/sh
# Build the virtual-wire co-sim oracle: stock virtualWire.c verbatim with
# recv/send/accept renamed to in-memory shims. Output into $OUT (scratch
# dir; never /tmp). See socket_probe.c header for the script grammar.
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
OUT=${OUT:-.}
cd "$(dirname "$0")"
gcc -O0 -ftrivial-auto-var-init=zero \
    -Drecv=probe_recv -Dsend=probe_send -Daccept=probe_accept \
    -o "$OUT/socket_probe" socket_probe.c \
    "$STOCK/yaLVDC/virtualWire.c" \
    "$STOCK/yaLVDC/runOneInstruction.c" \
    "$STOCK/yaLVDC/processInterruptsAndIO.c" \
    "$STOCK/yaLVDC/readAssemblies.c" \
    -I"$STOCK/yaLVDC" -lm
echo "probe: $OUT/socket_probe"
