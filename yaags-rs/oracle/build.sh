#!/bin/sh
# Rebuild the yaAGS golden-trace probe against the pinned VirtualAGC tree.
# STOCK must be /home/erik/workspace/agc-tools-virtualagc (pinned HEAD).
# Core image + goldens live in ../fixtures / ../tests/golden (see NOTES.md).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -o /tmp/aea_probe aea_probe.c \
    "$STOCK/yaAGS/aea_engine.c" "$STOCK/yaAGS/aea_engine_init.c" \
    -I"$STOCK/yaAGS" -I"$STOCK/yaAGC" -lm
# Core image (stock binLEMAP, standalone build, stdin -> binLEMAP.bin):
#   gcc -O0 -o /tmp/binLEMAP "$STOCK/yaLEMAP/binLEMAP.c"
#   cd fixtures && /tmp/binLEMAP < SampleCodeAGS.binsource && mv binLEMAP.bin SampleCodeAGS.bin
# Regenerate golden:
#   /tmp/aea_probe fixtures/SampleCodeAGS.bin 1024 > tests/golden/ags_sample_s1024.txt
echo "probe: /tmp/aea_probe"
