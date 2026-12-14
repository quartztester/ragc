#!/bin/sh
# Build the stock support-tier oracle + probe driver. Run from crate root:
#   oracle/build.sh
# Stock sources are compiled verbatim (same probes the yaGPC2 Makefile
# uses: this tier needs neither POSIX timers nor pthreads; -lm only).
set -e
cd "$(dirname "$0")"
CC=${CC:-gcc}
SRC="probe.c volsource_stub.c stock/ebcdic.c stock/strfmt.c stock/util.c stock/json.c stock/envcache.c stock/compat.c stock/opts.c"
$CC -O2 -std=c11 -Wall -o probe $SRC -lm 2>/dev/null \
  || $CC -O2 -std=c11 -Wall -o probe $SRC -lm -lrt
echo "built oracle/probe"
