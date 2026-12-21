#!/bin/sh
# Rebuild the sw-143 yaDSKYb1 differential oracle against the pinned
# VirtualAGC tree.  STOCK must be /home/erik/workspace/agc-tools-virtualagc
# (pinned HEAD, READ-ONLY).  Output $OUT (default ./bin).  NEVER /tmp.
#
# Stock TUs compiled VERBATIM (same set as stock Makefile `yaDSKYb1`
# target): yaDSKYb1.cpp, yaDSKYb1-widgetized.cpp, SocketAPI.cpp,
# agc_utilities.cpp.  wx dev headers ABSENT on this box (pkg-config
# wxgtk-3.0 -> NO) -> fake wx/_shim.h (sw-140 scar precedent, extended
# for the DSKY widget surface: tagged wxBitmap identity, wxStaticBitmap,
# wxBitmapButton, paint DCs, wxLocale).
#
# -Drenames on the yaDSKYb1.cpp TU only (the deterministic core):
#   send/recv/close -> probe shims (stdout capture / scripted bytes);
#   CallSocket -> shim_CallSocket (fake fd; stock CallSocket inside
#   agc_utilities.cpp keeps its real name and is never called).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
OUT=${OUT:-bin}
mkdir -p "$OUT"
INC="-I../../oracle-include -Iinclude -I$STOCK/yaAGCb1 -I$STOCK/yaDSKYb1"

g++ -O0 -c -o "$OUT/dskyb1_core.o" $INC \
    -DAPP_CATALOG='"yaDSKYb1"' \
    -Dsend=shim_send -Drecv=shim_recv -Dclose=shim_close \
    -DCallSocket=shim_CallSocket \
    "$STOCK/yaDSKYb1/yaDSKYb1.cpp"
g++ -O0 -c -o "$OUT/dskyb1_widgy.o" $INC \
    -DAPP_CATALOG='"yaDSKYb1"' \
    "$STOCK/yaDSKYb1/yaDSKYb1-widgetized.cpp"
g++ -O0 -c -o "$OUT/dskyb1_socketapi.o" $INC \
    -DAPP_CATALOG='"yaDSKYb1"' \
    "$STOCK/yaDSKYb1/SocketAPI.cpp"
g++ -O0 -c -o "$OUT/dskyb1_agcutil.o" $INC \
    -DAPP_CATALOG='"yaDSKYb1"' \
    "$STOCK/yaDSKYb1/agc_utilities.cpp"
g++ -O0 -c -o "$OUT/dskyb1_probe.o" $INC b1dsky_probe.cpp
g++ -O0 -o "$OUT/b1dsky_oracle" "$OUT"/dskyb1_*.o
