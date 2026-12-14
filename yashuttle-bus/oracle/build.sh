#!/bin/sh
# Build the stock-source oracle probe for yashuttle-bus.
# stock/ files are VERBATIM copies of yaGPC2 src/ (mcm.[ch] membus.[ch]
# regmem.[ch] util.[ch] envcache.[ch]) plus the three stock test fixture
# decks from yaGPC2 test/ (mcm_membus_fixtures.h regmem_fixtures.h
# packedbits_fixtures.h) — never edit them here.
set -e
cd "$(dirname "$0")"
gcc -O2 -w -Istock -o probe probe.c \
    stock/mcm.c stock/membus.c stock/regmem.c stock/util.c stock/envcache.c
