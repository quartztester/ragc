#!/bin/sh
# oracle/build.sh — compile the STOCK symtab tier verbatim
# (symboltable.c, sourcemap.c, trace.c) + verbatim support copies
# (json.c strfmt.c util.c regmem.c compat.c envcache.c) + dbg_extract.c
# (pure debugger.c statics copied verbatim, see its header) + probe.c.
#
# Header closure: trace.h reaches into cpu.h/ageharness.h, so include
# paths point at the read-only stock checkout for HEADERS ONLY; every .c
# compiled here is a verbatim copy or ours (same pattern as
# yashuttle-iop). Override the checkout location with YAGPC2_SRC=<dir>.
#
# Usage: sh oracle/build.sh [outdir]     (default outdir=oracle/build)
# Goldens in tests/golden were generated with this script + run_goldens.sh;
# cargo test does NOT need gcc.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/build}
STOCK="${YAGPC2_SRC:?set YAGPC2_SRC to stock yaGPC2 src dir (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/src)}"
INTEG=$(CDPATH= cd -- "$STOCK/../.." && pwd)/yaGpcIntegration
mkdir -p "$out"
CC=${CC:-cc}
CFLAGS="-O0 -g -w -I$here/stock -I$here/support -I$STOCK -I$INTEG"
OBJS=""
for f in "$here"/stock/*.c "$here"/support/*.c "$here"/probe.c; do
    o="$out/$(basename "${f%.c}").o"
    $CC $CFLAGS -c -o "$o" "$f"
    OBJS="$OBJS $o"
done
$CC -o "$out/probe" $OBJS -lm
echo "built $out/probe"
