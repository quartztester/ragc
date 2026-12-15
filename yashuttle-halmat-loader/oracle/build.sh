#!/bin/sh
# Build the stock H1 loader/format oracle + probe driver. Run from crate root:
#   oracle/build.sh
# The stock sources compile verbatim with the recon's proven flags, incl.
# the forced -DHAVE_ZLIB: this host has no zlib1g-dev, and the no-zlib
# build SIGSEGVs on the .gz memory-image path (recon PITFALL; NOTES.md).
# zlib search order: $ZLIBROOT (env-required when a system zlib is absent;
# e.g. export ZLIBROOT=$SCRATCH_ROOT/zlibroot), then a system zlib if one
# is present.
set -e
cd "$(dirname "$0")"
CC=${CC:-gcc}
SRC="probe.c stock/ebcdic.c stock/loader.c stock/opcode_table.c stock/opcode_lookup.c stock/disasm.c stock/literal.c stock/symtab.c stock/srcmap.c stock/container.c"
ZLIB_CFLAGS=""
ZLIB_LIBS="-lz"
ZLIBROOT=${ZLIBROOT:-${SCRATCH_ROOT:+$SCRATCH_ROOT/zlibroot}}
if [ -n "${ZLIBROOT:-}" ] && [ -f "$ZLIBROOT/include/zlib.h" ]; then
    ZLIB_CFLAGS="-I$ZLIBROOT/include"
    ZLIB_LIBS="-L$ZLIBROOT/lib -Wl,-rpath,$ZLIBROOT/lib -lz"
elif ! echo | $CC -E -include zlib.h - >/dev/null 2>&1; then
    echo "no zlib found: export ZLIBROOT=<dir with include/zlib.h> (e.g. \$SCRATCH_ROOT/zlibroot) or install zlib1g-dev" >&2
    exit 1
fi
$CC -O2 -std=c99 -Wall -Wextra -DHAVE_ZLIB -DHAVE_POSIX_TIMERS $ZLIB_CFLAGS \
    -o probe $SRC -lm $ZLIB_LIBS
echo "built oracle/probe"
