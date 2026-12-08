#!/bin/sh
# Fetch the ROM images ragc needs into ragc-ropes/res/.
# The originals were git-lfs objects that no longer exist upstream,
# so they are pulled from the virtualagc project instead of committed here.
set -e
cd "$(dirname "$0")/../ragc-ropes/res"
curl -sfL "https://raw.githubusercontent.com/virtualagc/virtualagc/master/LM131R1/Luminary131PlusLM131R1ModuleDump.bin" -o LUMINARY131.ROM
curl -sfL "https://raw.githubusercontent.com/virtualagc/virtualagc/master/Retread50/Retread50vb.bin" -o RETREAD50.ROM
# Validation suite ROM is assembled from source with yaYUL:
#   yaYUL --simulation Validation.agc   (see doc/VALIDATION.md)
if [ ! -f VALIDATION.ROM ]; then
  echo "note: VALIDATION.ROM not present; see doc/VALIDATION.md to assemble it" >&2
fi
ls -l
