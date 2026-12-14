#!/bin/sh
# Build the stock-C probe and regenerate the goldens (stderr transcripts
# of each scenario, with host-volatile fields masked identically on the
# Rust side in tests/co_run.rs).  Run from anywhere.
set -e
cd "$(dirname "$0")"
gcc -O1 -std=c11 -D_POSIX_C_SOURCE=200809L -DHAVE_POSIX_TIMERS \
    -DHAVE_PTHREADS -w -Istock -pthread -o probe \
    probe.c stock/iccmodel.c stock/deumodel.c stock/envcache.c \
    stock/compat.c stock/json.c -lm
G=../tests/golden
mkdir -p "$G"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
for sc in icc1 icc2 icc3 icc4 deu1 deu2; do
    PROBE_TMP="$TMP" ./probe "$sc" 2> "$G/$sc.err" > /dev/null
    sed -i -E \
        -e 's/^(ICCCMD|ICCSEQ|ICCMSG|ICCMSG-READ) t=[0-9.]+/\1 t=T/' \
        -e 's/hostGMT=[0-9\/:]+/hostGMT=T/' \
        -e 's/wall=[0-9.]+ s/wall=T s/' \
        "$G/$sc.err"
    echo "$sc: $(wc -l < "$G/$sc.err") lines"
done
