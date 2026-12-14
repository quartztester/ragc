#!/bin/sh
# Build the enet-rs oracle: compile the stock VirtualAGC enet (libenet 1.3.3)
# TUs VERBATIM (read-only source tree) into separate objects, compile the
# probe TU separately, then link. No autotools needed: plain gcc works, no
# SDL or other deps; win32.c compiles to an empty TU on Linux (#ifdef WIN32).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=${ENET_SRC:-/home/erik/workspace/agc-tools-virtualagc/enet}
OUT=${ENET_ORACLE_BUILD:-$HOME/.hermes/cache/scratch/enet-oracle-build}
mkdir -p "$OUT"
for f in callbacks compress host list packet peer protocol unix win32; do
    gcc -c -O2 -I"$SRC/include" "$SRC/$f.c" -o "$OUT/$f.o"
done
# probe.c includes $SRC/protocol.c verbatim (file-static entry points), so
# protocol.o is compiled for the build check but NOT linked here.
gcc -c -O1 -I"$SRC/include" -I"$SRC" "$HERE/probe.c" -o "$OUT/probe.o"
OBJS=""
for f in callbacks compress host list packet peer unix win32; do
    OBJS="$OBJS $OUT/$f.o"
done
gcc "$OUT/probe.o" $OBJS -o "$OUT/probe"
echo "built $OUT/probe"
