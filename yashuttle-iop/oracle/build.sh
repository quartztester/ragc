#!/bin/sh
# oracle/build.sh — compile the STOCK IOP tier verbatim (oracle/stock/*.c),
# link the minimal support TUs (oracle/support: regmem.c mcm.c util.c
# envcache.c — sibling modules the tier calls) plus ours (shim.c, probe.c).
#
# Header closure: the tier's headers reach deep into yaGPC2 (run.h, ...), so
# include paths point at the read-only stock checkout for HEADERS ONLY;
# every .c compiled here is either the verbatim tier copy, a verbatim support
# copy, or ours. Override the checkout location with YAGPC2_SRC=<dir>.
#
# Usage: sh oracle/build.sh [outdir]     (default outdir=oracle/build)
# Goldens in tests/golden were generated with this script + the Rust runner;
# cargo test does NOT need gcc — it diffs the Rust runner against committed
# goldens. Rebuild the oracle and diff when regenerating.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/build}
STOCK="${YAGPC2_SRC:?set YAGPC2_SRC to stock yaGPC2 src dir (e.g. \$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2/src)}"
INTEG=$(CDPATH= cd -- "$STOCK/.." && pwd)/yaGpcIntegration
mkdir -p "$out"
CC=${CC:-cc}
CFLAGS="-O0 -g -w -I$here/stock -I$here/support -I$STOCK -I$INTEG"
OBJS=""
for f in "$here"/stock/*.c "$here"/support/regmem.c "$here"/support/mcm.c "$here"/support/util.c "$here"/support/envcache.c "$here"/shim.c "$here"/probe.c; do
    o="$out/$(basename "${f%.c}").o"
    $CC $CFLAGS -c -o "$o" "$f"
    OBJS="$OBJS $o"
done
$CC -o "$out/probe" $OBJS -lm
echo "built $out/probe"
