#!/bin/sh
# Rebuild the sw-143 yaDSKY2 differential oracle (dsky-rs crate, #48 row 4)
# against the pinned VirtualAGC tree.  STOCK = pinned HEAD (READ-ONLY).
# NEVER /tmp.
#
# Stock yaDSKY2.cpp compiled VERBATIM under the fake wx shim (wx dev
# headers ABSENT: pkg-config wxgtk-3.0 -> NO; sw-140 scar precedent;
# shim extended for DSKY surface in ./include/wx/, same family as
# dskyb1-rs/oracle).  __DATE__/__TIME__ frozen for golden determinism.
# -Dsend/-Drecv/-Dclose/-DCallSocket on the yaDSKY2 TU only; stock
# ../yaAGC/agc_utilities.c + rfopen.c link un-renamed (their socket
# helpers are never called by the probe path).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
OUT=${OUT:-bin}
mkdir -p "$OUT"
INC="-I../../oracle-include -Iinclude -I$STOCK/yaAGC -I$STOCK/yaDSKY2"

g++ -O0 -c -o "$OUT/dsky2_stock.o" $INC \
    -D__DATE__='"det"' -D__TIME__='"det"' \
    -Dsend=shim_send -Drecv=shim_recv -Dclose=shim_close \
    -DCallSocket=shim_CallSocket \
    "$STOCK/yaDSKY2/yaDSKY2.cpp"
gcc -O0 -c -o "$OUT/dsky2_util.o" -I"$STOCK/yaAGC" \
    "$STOCK/yaAGC/agc_utilities.c"
gcc -O0 -c -o "$OUT/dsky2_rfopen.o" -I"$STOCK/yaAGC" \
    "$STOCK/yaAGC/rfopen.c"
g++ -O0 -c -o "$OUT/dsky2_probe.o" $INC dsky2_probe.cpp
g++ -O0 -o "$OUT/dsky2_oracle" "$OUT"/dsky2_stock.o "$OUT"/dsky2_util.o \
    "$OUT"/dsky2_rfopen.o "$OUT"/dsky2_probe.o
