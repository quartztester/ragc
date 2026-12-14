#!/bin/sh
# Build the stock floatIBM oracle + probe driver. Run from crate root:
#   oracle/build.sh
set -e
cd "$(dirname "$0")"
cc -O2 -std=c11 -o probe stock/floatIBM.c probe.c -lm
echo "built oracle/probe"
