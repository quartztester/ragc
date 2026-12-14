#!/bin/bash
# Build the rtpacer oracle probe against the VERBATIM stock sources.
# gcc flags follow the stock Makefile probes (rtpacer needs neither
# HAVE_POSIX_TIMERS nor HAVE_PTHREADS; the clock is stubbed, not clock_gettime).
set -e
cd "$(dirname "$0")"
gcc -O2 -std=c11 -w -Istock probe.c clockstub.c cpustub.c stock/rtpacer.c stock/envcache.c -lm -o probe
echo "built: $(pwd)/probe"
