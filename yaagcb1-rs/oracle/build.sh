#!/bin/sh
# Rebuild the sw-142 Block 1 engine oracle against the pinned VirtualAGC
# tree.  STOCK must be /home/erik/workspace/agc-tools-virtualagc (read-only).
# Output: ./bin/b1_probe.  NEVER /tmp (swept).
#
# Stock TUs linked VERBATIM: executeOneInstruction.c (engine core),
# loadYul.c (rope loader), loadPads.c (pad loader), fromYaAGC.c (SP/DP
# helpers).  No fake headers needed (pure POSIX; no SDL/ncurses/GTK in
# these TUs).  Probe provides main.c's symbols (defaultErasable,
# loggingOn) + ChannelOutput/ChannelInput/logAGC stubs.
#
# ROM images (stock yaYUL --block1; yayul-rs --block1 semantics NOT done,
# see ../NOTES.md):
#   cp $STOCK/Validation-Block1/*.agc workdir && cd workdir
#   $STOCK/yaYUL/yaYUL --block1 Validation.agc > Validation-Block1.lst
#   -> Validation.agc.bin (57344 B)  == fixtures/Validation-Block1.bin
#   cp $STOCK/yaAGCb1/test.agc workdir
#   $STOCK/yaYUL/yaYUL --block1 test.agc > test.lst   -> test.agc.bin
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
mkdir -p bin
gcc -O0 -Wall -o bin/b1_probe b1_probe.c \
    "$STOCK/yaAGCb1/executeOneInstruction.c" \
    "$STOCK/yaAGCb1/loadYul.c" \
    "$STOCK/yaAGCb1/loadPads.c" \
    "$STOCK/yaAGCb1/fromYaAGC.c" \
    -I"$STOCK/yaAGCb1"
echo "probe: $(pwd)/bin/b1_probe"
