#!/bin/sh
# Rebuild the sw-145 (batch 118) yaOBC / yaPanel differential oracles
# against the pinned VirtualAGC tree.  STOCK must be
# /home/erik/workspace/agc-tools-virtualagc (pinned HEAD 5738335-era).
# NEVER /tmp (swept).  Output: $OUT (default ./bin).
#
# obc_oracle:   stock yaOBC.c VERBATIM + the REAL vendored libenet.
#               enet_packet_create/host_broadcast/host_flush/
#               packet_destroy renamed via -D (applies to enet.h decls
#               too — probe.o compiled with the same -D), so
#               HalSockBroadcastString's emits print `B` lines; the
#               always-NULL `host` global is never dereferenced.
#               pthread-linked; HalSock/debugger threads never start.
# panel_oracle: stock yaPanel.cpp VERBATIM against the fake wxWidgets
#               shim (oracle-include/wx stubs + ragc-periph/oracle/include/wx
#               variant, sw-144 groundwork + sw-145 scripted hooks) + REAL vendored libenet on
#               loopback (the probe plays yaOBC's server side).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
OUT=${OUT:-bin}
mkdir -p "$OUT"
PERIPH=../../ragc-periph/oracle
ENET_OBJS=""
for f in callbacks compress host list packet peer protocol unix; do
  ENET_OBJS="$ENET_OBJS $OUT/enet_$f.o"
  gcc -O0 -c -o "$OUT/enet_$f.o" -I"$STOCK/enet/include" \
      "$STOCK/enet/$f.c"
done

# --- yaOBC ---------------------------------------------------------------
gcc -O0 -pthread -c -o "$OUT/obc_stock.o" \
    -I"$STOCK/enet/include" -I"$STOCK/yaASM" -Dmain=stock_main \
    -Denet_packet_create=shim_enet_packet_create \
    -Denet_host_broadcast=shim_enet_host_broadcast \
    -Denet_host_flush=shim_enet_host_flush \
    -Denet_packet_destroy=shim_enet_packet_destroy \
    "$STOCK/yaOBC/yaOBC.c"
gcc -O0 -c -o "$OUT/obc_probe.o" \
    -I"$STOCK/enet/include" -I"$STOCK/yaASM" \
    -Denet_packet_create=shim_enet_packet_create \
    -Denet_host_broadcast=shim_enet_host_broadcast \
    -Denet_host_flush=shim_enet_host_flush \
    -Denet_packet_destroy=shim_enet_packet_destroy \
    obc_probe.c
gcc -O0 -pthread -o "$OUT/obc_oracle" "$OUT/obc_stock.o" \
    "$OUT/obc_probe.o" $ENET_OBJS -lpthread -lm

# --- yaPanel -------------------------------------------------------------
g++ -O0 -c -o "$OUT/panel_stock.o" \
    -I"../../oracle-include" -I"$PERIPH/include" -I"$STOCK/enet/include" \
    "$STOCK/yaPanel/yaPanel.cpp"
g++ -O0 -c -o "$OUT/panel_probe.o" \
    -I"../../oracle-include" -I"$PERIPH/include" -I"$STOCK/enet/include" \
    panel_probe.cpp
g++ -O0 -o "$OUT/panel_oracle" "$OUT/panel_stock.o" \
    "$OUT/panel_probe.o" $ENET_OBJS -lpthread -lm

echo "oracles: $OUT/obc_oracle $OUT/panel_oracle"
