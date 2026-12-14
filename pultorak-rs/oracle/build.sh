#!/bin/sh
# Build the stock C++ oracle (Pultorak-Simulator-1.16 engine TUs, unmodified
# except the two compat patches below) + headless probe driver.
#   STOCK=/path/to/agc-tools-virtualagc ./build.sh   -> ./pul_probe
# Output NEVER in /tmp; runs from this dir.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
rm -rf "$HERE/stock"; mkdir -p "$HERE/stock"
cp "$STOCK"/Pultorak-Simulator-1.16/*.cpp "$STOCK"/Pultorak-Simulator-1.16/*.h "$HERE/stock/"
rm "$HERE/stock/AGCmain.cpp"   # MSVC console TU (conio/_getch): evidence-skipped,
                              # genAGCStates/loadEPROM duplicated verbatim in probe.cpp
# Patch 1: shim.h provides MSVC's implicit std:: names and #undefs the glibc
#          assert macro leak (stock code always calls CPM::assert members).
# Patch 2: CPM.cpp line 463 stock quirk. Source literally reads
#          "instruction assert(CLINH1); // INHINT1 <- 0" which MSVC6 parses as a
#          LOCAL VARIABLE DECLARATION (type instruction, name assert): the pulse
#          is NEVER asserted. Replaced by ';' to lock that no-op semantics for
#          the oracle; the Rust port mirrors the same no-op (poison-tested).
sed -i 's|        instruction assert(CLINH1); // INHINT1 <- 0|        ; /* stock MSVC quirk: parsed as a local declaration; CLINH1 never asserted here */|' "$HERE/stock/CPM.cpp"
g++ -O1 -std=gnu++17 -w -fpermissive -include "$HERE/shim.h" -I "$HERE/stock" \
    -o "$HERE/pul_probe" "$HERE/probe.cpp" "$HERE"/stock/*.cpp
echo built: "$HERE/pul_probe"
