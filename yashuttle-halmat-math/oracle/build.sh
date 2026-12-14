#!/usr/bin/env bash
# Build the H2 oracle probe from the VERBATIM stock yaHALMAT2 sources.
# Recon flags apply to the interpreter binary, NOT here: this probe
# links only the H2 tier + literal.c/ebcdic.c (value.c's H1 seam), and
# deliberately does NOT define HAVE_ZLIB — ibm_hex_float_to_double and
# every probe path are zlib-free, so the popen-gzip fallbacks in
# literal.c are never reached and the probe needs no -lz/-rpath.
#
# Output: ./probe (gitignored). Run: ./probe <value|random|matrix|trig1|trig2>
set -euo pipefail
cd "$(dirname "$0")"
gcc -O1 -std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wno-unused-function \
    -Istock -o probe probe.c \
    stock/value.c stock/literal.c stock/ebcdic.c stock/hal_fpu.c \
    stock/hal_random.c stock/hal_matrix.c stock/hal_transcendental.c \
    -lm
echo "built: $(pwd)/probe"
