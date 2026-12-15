#!/bin/sh
# Stock build per yaASM/Makefile recipe: ${cc} ${CFLAGS} -o yaASM yaASM.c -lm
# (renamed main -> stock_main so probe.c can drive it via argv).
set -e
cd "$(dirname "$0")"
gcc -O2 -w -Dmain=stock_main -o yaasm-probe stock/yaASM.c probe.c -lm
echo "built yaasm-probe (stock yaASM.c, verbatim)"
