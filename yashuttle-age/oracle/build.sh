#!/bin/sh
# oracle/build.sh — build the C oracle probe.
#
# Build truth (recon NOTES, verified): the stock Makefile + sibling
# yaGpcIntegration is the only supported way to compile the full link
# closure, so we run `make CC=gcc` in a COPY of yaGPC2 to get libyaGPC2.a,
# then compile the VERBATIM tier copy (oracle/stock/ageharness.c) plus our
# probe.c and link them AHEAD of the archive — the archive's own
# ageharness.o is then never extracted, so goldens pin the committed copy.
#
# Usage: sh oracle/build.sh [outdir]        (default outdir=oracle/build)
# Override the stock checkout with YAGPC2_ROOT=<yaGPC2 dir>.
# cargo test does NOT need gcc — goldens are committed; rebuild + regen
# with gen_goldens.sh when the oracle changes.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/build}
ROOT="${YAGPC2_ROOT:?set YAGPC2_ROOT to stock yaGPC2 tree (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2)}"
INTEG=$(CDPATH= cd -- "$ROOT/.." && pwd)/yaGpcIntegration
mkdir -p "$out"
if [ ! -f "$out/libyaGPC2.a" ]; then
    work=$(mktemp -d "${TMPDIR:-/tmp}/yage-build.XXXXXX")
    cp -r "$ROOT" "$work/yaGPC2"
    cp -r "$INTEG" "$work/yaGpcIntegration"
    make -C "$work/yaGPC2" CC=gcc -j2 libyaGPC2.a >/dev/null
    cp "$work/yaGPC2/libyaGPC2.a" "$out/"
    rm -rf "$work"
fi
CC=${CC:-cc}
CFLAGS="-O0 -g -w -std=c11 -DHAVE_POSIX_TIMERS -DHAVE_PTHREADS -I$here/stock -I$ROOT/src -I$INTEG"
$CC $CFLAGS -c -o "$out/ageharness.o" "$here/stock/ageharness.c"
$CC $CFLAGS -c -o "$out/probe.o" "$here/probe.c"
$CC -o "$out/probe" "$out/probe.o" "$out/ageharness.o" "$out/libyaGPC2.a" -pthread -lm
echo "built $out/probe"
