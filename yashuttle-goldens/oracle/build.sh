#!/bin/sh
# oracle/build.sh — vendored STOCK build recipe for yaGPC2, headless.
# Copies the read-only stock checkout + its mandatory sibling
# ../yaGpcIntegration (the Makefile's -I../yaGpcIntegration is a layout
# requirement) into a scratch stage dir and runs plain `make CC=gcc -j2`.
# The stock Makefile's own probes supply -DHAVE_POSIX_TIMERS
# -DHAVE_PTHREADS -pthread -lm (verified: gcc 13 / Ubuntu, no -lrt needed).
# No display, no network: sockets open only under --bce-network /
# discrete-panel flags. Override the checkout with YAGPC2_SRC=<dir>.
#
# Usage: sh oracle/build.sh [outdir]   (default outdir=oracle/build)
# Prints the path of the built binary on the last line.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/build}
STOCK="${YAGPC2_SRC:?set YAGPC2_SRC to stock yaGPC2 tree (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2)}"
INTEG=$(CDPATH= cd -- "$STOCK/.." && pwd)/yaGpcIntegration
[ -f "$STOCK/Makefile" ] || { echo "YAGPC2_SRC=$STOCK: no Makefile (point it at the yaGPC2 dir of the stock yaShuttle checkout)" >&2; exit 1; }
[ -f "$INTEG/yaGpcIntegration.h" ] || { echo "missing $INTEG/yaGpcIntegration.h (sibling of yaGPC2 in the stock tree)" >&2; exit 1; }
rm -rf "$out/stage"
mkdir -p "$out/stage"
cp -r "$STOCK" "$out/stage/yaGPC2"
cp -r "$INTEG" "$out/stage/yaGpcIntegration"
make -C "$out/stage/yaGPC2" CC=gcc -j2 >/dev/null
echo "$out/stage/yaGPC2/yaGPC2"
