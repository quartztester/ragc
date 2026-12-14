#!/bin/sh
# Regenerate tests/golden/*.out from the stock oracle over tests/fixtures/inputs.
#   oracle/build.sh && oracle/run_goldens.sh
set -e
cd "$(dirname "$0")/.."
[ -x oracle/probe ] || oracle/build.sh
I=tests/fixtures/inputs; G=tests/golden
for op in accessors normalize compe addE subE mulE mulQeE mulQeS divE cvfx cvfl floatrt tofloat; do
  in=$I/binops.txt; case $op in accessors) in=$I/accessors.txt;; normalize) in=$I/normalize.txt;;
    compe) in=$I/compe.txt;; cvfx) in=$I/cvfx.txt;; cvfl) in=$I/cvfl.txt;;
    floatrt) in=$I/floatrt.txt;; tofloat) in=$I/tofloat.txt;; esac
  oracle/probe $op $in > $G/$op.out
  echo "$G/$op.out: $(wc -l < $G/$op.out)"
done
