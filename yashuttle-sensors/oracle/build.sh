#!/bin/bash
# Build the stock-C oracle probe and regenerate tests/golden/*.out.
# stock/ holds verbatim copies of the tier (kuradar/landaids/startrk +
# startable.h + envcache + the vehdyn/physics headers) from
# yaGPC2/src; vehstub.c supplies the nine vehdyn_* entry points the sensors
# call, scripted.  YAGPC_NAVAIDS points at the shared navaids fixture.
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}
$GCC -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -w -Istock \
    -o probe probe.c vehstub.c \
    stock/kuradar.c stock/landaids.c stock/startrk.c stock/envcache.c -lm
G=../tests/golden
mkdir -p "$G"
export YAGPC_NAVAIDS=../tests/fixtures/navaids.txt
for sc in ku la st; do
    ./probe "../tests/fixtures/script_$sc.txt" > "$G/$sc.out"
    echo "wrote $G/$sc.out ($(wc -l < "$G/$sc.out") lines)"
done
