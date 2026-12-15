#!/bin/sh
# Build the yashuttle-bcenet oracle (#48 row 13, batch sw-149).
#
# The stock bcenet_framer.c is compiled VERBATIM and linked; its six
# bcenet_transport_* entry points come from probe.c (deterministic recorder/
# injector — the stock transport implementation is evidence-skipped, see
# NOTES.md). The stock bcenet_transport.c is compiled as a build check only,
# NOT linked. envcache.c is stock and verbatim (the framer's one env lookup).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
YAGPC="${YAGPC_SRC:?set YAGPC_SRC to stock yaShuttle tree (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle)}"
SRC="$YAGPC/yaGPC2/src"
OUT=${BCENET_ORACLE_BUILD:-$HOME/.hermes/cache/scratch/bcenet-oracle-build}
mkdir -p "$OUT"
INC="-I$HERE/stock -I$YAGPC/yaGpcIntegration -I$SRC"
gcc -O1 -Wall $INC -c "$SRC/bcenet_framer.c" -o "$OUT/bcenet_framer.o"   # verbatim
gcc -O1 -Wall $INC -c "$SRC/bcenet_transport.c" -o "$OUT/bcenet_transport.o"  # build check only
gcc -O1 -Wall $INC -c "$SRC/envcache.c" -o "$OUT/envcache.o"             # verbatim
gcc -O1 -Wall $INC -c "$HERE/probe.c" -o "$OUT/probe.o"
gcc "$OUT/probe.o" "$OUT/bcenet_framer.o" "$OUT/envcache.o" -o "$OUT/probe"
echo "built $OUT/probe"
