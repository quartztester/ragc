#!/bin/sh
# Rebuild the sw-139 peripheral differential oracles against the pinned
# VirtualAGC tree.  STOCK must be /home/erik/workspace/agc-tools-virtualagc
# (pinned HEAD).  Output goes to $OUT (default: ./bin next to this script).
# NEVER /tmp (swept).
#
# yaACA3:   stock yaACA3.c linked VERBATIM (main/SDL/socket/nanosleep
#           renamed via -D; fake SDL.h shim — SDL dev headers absent here).
# yaUplink: stock yaUplinkBlock1.c linked VERBATIM (--batch path only;
#           fake ncurses.h — ncurses headers absent here).
# yaDEDA:   stock callbacks.c compiled VERBATIM against fake gtk/gtk.h
#           (gtk+-2.0 ABSENT on this machine — pkg-config GTK2_NO), times/
#           sysconf/send renamed via -D; rest of yaDEDA (main.c, interface.c,
#           support.c, hCreateMainWindow.c, Backtrace.c) is pure GTK/glade
#           app shell — document-skipped, see ragc-periph/NOTES-PERIPH.md.
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
OUT=${OUT:-bin}
mkdir -p "$OUT"
UTIL="$STOCK/yaAGC/agc_utilities.c"

# --- yaACA3 ----------------------------------------------------------
gcc -O0 -c -o "$OUT/aca3_stock.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" \
    -Dmain=stock_main -Dnanosleep=shim_nanosleep -Dsend=shim_send \
    -Drecv=shim_recv -DCallSocket=shim_CallSocket \
    "$STOCK/yaACA3/yaACA3.c"
gcc -O0 -c -o "$OUT/aca3_probe.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" aca3_probe.c
gcc -O0 -c -o "$OUT/agc_utilities.o" -I"$STOCK/yaAGC" "$UTIL"
gcc -O0 -o "$OUT/aca3_oracle" "$OUT/aca3_stock.o" "$OUT/aca3_probe.o" "$OUT/agc_utilities.o"

# --- yaUplinkBlock1 ----------------------------------------------------
gcc -O0 -c -o "$OUT/uplink_stock.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" -I"$STOCK/yaAGCb1" \
    -Dmain=stock_main -Dsend=shim_send -Dusleep=shim_usleep \
    -DCallSocket=shim_CallSocket \
    "$STOCK/yaUplinkBlock1/yaUplinkBlock1.c"
gcc -O0 -c -o "$OUT/uplink_probe.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" uplink_b1_probe.c
gcc -O0 -o "$OUT/uplink_b1_oracle" "$OUT/uplink_stock.o" "$OUT/uplink_probe.o" "$OUT/agc_utilities.o"

# --- yaDEDA ------------------------------------------------------------
gcc -O0 -c -o "$OUT/deda_callbacks.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" -I"$STOCK/yaDEDA/src" \
    -DPACKAGE='"yaDEDA"' -DPACKAGE_DATA_DIR='"/usr/local/share"' \
    -D'times(t)=shim_times(t)' -Dsysconf=shim_sysconf -Dsend=shim_send \
    "$STOCK/yaDEDA/src/callbacks.c"
gcc -O0 -c -o "$OUT/deda_probe.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" deda_probe.c
gcc -O0 -o "$OUT/deda_oracle" "$OUT/deda_callbacks.o" "$OUT/deda_probe.o" "$OUT/agc_utilities.o" -lm

# --- yaACA (sw-140) ------------------------------------------------------
# Stock yaACA.c VERBATIM; fake allegro.h (Allegro dev headers absent),
# main/nanosleep/send/recv/CallSocket renamed via -D; probe scripts
# joy[].pos per tick and pre-stages yaACA-0.cfg (run from a scratch CWD).
gcc -O0 -c -o "$OUT/aca1_stock.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" \
    -DNVER='"20250102"' \
    -Dmain=stock_main -Dnanosleep=shim_nanosleep -Dsend=shim_send \
    -Drecv=shim_recv -DCallSocket=shim_CallSocket \
    "$STOCK/yaACA/yaACA.c"
gcc -O0 -c -o "$OUT/aca1_probe.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" aca1_probe.c
gcc -O0 -o "$OUT/aca1_oracle" "$OUT/aca1_stock.o" "$OUT/aca1_probe.o" "$OUT/agc_utilities.o"

# --- yaTelemetry framing oracle (sw-140) ---------------------------------
# Verbatim stock ParseIoPacket/FormIoPacket + framing/signature loops
# transcribed from stock yaTelemetry.cpp Notify/ActOnIncomingIO (cited).
gcc -O0 -c -o "$OUT/telem_probe.o" -I"$STOCK/yaAGC" telem_probe.c
gcc -O0 -o "$OUT/telem_oracle" "$OUT/telem_probe.o" "$OUT/agc_utilities.o"

# --- yaACA2 (sw-140) ------------------------------------------------------
# Stock yaACA2.cpp VERBATIM against the fake wxWidgets shim (wx dev
# packages ABSENT: pkg-config wxgtk-3.0 -> WX_NO).  IMPLEMENT_APP is
# redefined by the shim to just instantiate the app object; send/CallSocket
# renamed via -D (applies to the glibc/yaAGC declarations too, hence the
# probes shims are extern "C").  Probe drives OnInit + per-tick Notify via
# the fake wxTimer::Fire virtual hook.
g++ -O0 -c -o "$OUT/aca2_stock.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" -I"$STOCK/yaACA2" \
    -DNVER=20250102 -Dsend=shim_send -DCallSocket=shim_CallSocket \
    "$STOCK/yaACA2/yaACA2.cpp"
g++ -O0 -c -o "$OUT/aca2_probe.o" -I"../../oracle-include" -Iinclude -I"$STOCK/yaAGC" -I"$STOCK/yaACA2" a2_probe.cpp
g++ -O0 -o "$OUT/aca2_oracle" "$OUT/aca2_stock.o" "$OUT/aca2_probe.o" "$OUT/agc_utilities.o"

echo "oracles: $OUT/aca3_oracle $OUT/uplink_b1_oracle $OUT/deda_oracle $OUT/aca1_oracle $OUT/aca2_oracle $OUT/telem_oracle"
# Regenerate goldens (run each from a scratch CWD; yaACA3 writes its cfg file):
#   cd ../tests/golden && for m in aca3 uplink_b1 deda; do for f in ${m}_*.in; do
#     (cd ../../oracle/bin && ln -f ... ) ../../oracle/bin/${m}_oracle < $f > ${f%.in}.out; done; done
