#!/bin/sh
# Oracle build for the SocketAPI_AGS co-sim tier (increment 3).
# Links stock yaAGS/SocketAPI_AGS.c + yaAGC/agc_utilities.c verbatim;
# recv/send/close are renamed to the in-memory shims in socket_probe.c.
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -o /tmp/socket_probe socket_probe.c \
    -Drecv=probe_recv -Dsend=probe_send -Dclose=probe_close \
    "$STOCK/yaAGS/SocketAPI_AGS.c" \
    "$STOCK/yaAGC/agc_utilities.c" \
    -I"$STOCK/yaAGS" -I"$STOCK/yaAGC" -lm
echo "probe: /tmp/socket_probe"
