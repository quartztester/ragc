#!/bin/sh
# Rebuild the yaLVDC golden-trace probe against the pinned VirtualAGC tree.
# STOCK must be /home/erik/workspace/agc-tools-virtualagc (pinned HEAD).
# Assembly fixtures live in ../fixtures (PAST.tsv/.sym/.src); goldens in
# ../tests/golden (see NOTES.md).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -ftrivial-auto-var-init=zero -o /tmp/lvdc_probe lvdc_probe.c \
    "$STOCK/yaLVDC/runOneInstruction.c" "$STOCK/yaLVDC/readAssemblies.c" \
    "$STOCK/yaLVDC/processInterruptsAndIO.c" \
    -I"$STOCK/yaLVDC" -lm
# inhibitFetchMessages is DEFINED in runOneInstruction.c; the probe's
# tentative definition merges under -fcommon (gcc>=10 default is
# -fno-common), so pin -fcommon to keep verbatim-link discipline.
echo "probe: /tmp/lvdc_probe"
