#!/bin/sh
# Rebuild the differential oracles against the pinned VirtualAGC tree.
# STOCK must be /home/erik/workspace/agc-tools-virtualagc (pinned HEAD).
set -e
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc}
cd "$(dirname "$0")"
gcc -O0 -o /tmp/ddd_oracle ddd_oracle.c agc_defs.c \
    "$STOCK/yaAGC/DecodeDigitalDownlink.c" -I"$STOCK/yaAGC"
gcc -O0 -o /tmp/cfg_oracle cfg_oracle.c
echo "oracles: /tmp/ddd_oracle /tmp/cfg_oracle"
# Regenerate goldens:
#   cd ../tests/golden_dlg && for f in *.in; do /tmp/ddd_oracle < $f > ${f%.in}.out; done
#   cd ../fixtures_cfg && for f in *.ini; do /tmp/cfg_oracle $f > ../golden_cfg/$f.out; done
#   /tmp/cfg_oracle /nonexistent-file.ini > ../golden_cfg/none.out
