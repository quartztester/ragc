#!/bin/sh
# Build the stock-source oracle probe for yashuttle-cpuea.
# stock/ files are VERBATIM copies of yaGPC2 src/ (cpu.c cpu.h instr.h
# util.[ch] regmem.[ch] mcm.[ch] membus.[ch] envcache.[ch] timing.h
# floatIBM.h) plus test/cpu_ea_fixtures.h — never edit them here.
set -e
cd "$(dirname "$0")"
gcc -O2 -w -Istock -o probe probe.c \
    stock/cpu.c stock/util.c stock/regmem.c stock/mcm.c stock/membus.c stock/envcache.c
