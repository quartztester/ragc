#!/bin/sh
# Build the stock-source oracle probe for yashuttle-ap101.
# stock/ files are VERBATIM copies of yaGPC2 src/ (ap101.[ch] cpu.h iop.h
# instr.h mcm.[ch] membus.[ch] regmem.[ch] util.[ch] envcache.[ch] timing.h
# floatIBM.h) plus yaGpcIntegration/yaGpcIntegration.h — never edit them
# here. cpu_*/iop_* entry points are scripted stubs in probe.c (seam for
# the CPU/IOP tiers).
set -e
cd "$(dirname "$0")"
gcc -O2 -w -Istock -o probe probe.c \
    stock/ap101.c stock/mcm.c stock/membus.c stock/regmem.c \
    stock/util.c stock/envcache.c
