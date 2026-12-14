#!/bin/sh
# Build the stock-source oracle probe for yashuttle-cpucore (#48 row 13, sw-150).
# stock/ files are VERBATIM copies of yaGPC2 src/ (cpu.c cpu_instr.c timing.c
# + the regmem/mcm/membus/util/floatIBM/q31/strfmt/envcache support set) plus
# test/cpu_instr_exec_fixtures.h — never edit them here. Only probe.c and
# stubs.c are ours. (IOP + halUCP entry points are other tiers: link stubs.)
set -e
DOPTS=""
for f in fixed_overflow exponent_overflow exponent_underflow significance \
         fp_divide convert_overflow illegal_op privileged_op \
         protection_violation dma_protect_violation addressing_exception; do
  DOPTS="$DOPTS -Dcpu_signal_$f=real_cpu_signal_$f"
done
cd "$(dirname "$0")"
# cpu.c gets the signal renames plus a NO-OP definition for the end-of-exec
# seam hook (probe.c defines the real one; see probe.c comments).
gcc -O2 -w -Istock -c -o /tmp/cpucore_probe$$.o probe.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_stubs$$.o stubs.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_cpu$$.o $DOPTS stock/cpu.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_ci$$.o stock/cpu_instr.c
for f in timing regmem mcm membus util floatIBM q31 strfmt envcache; do
  gcc -O2 -w -Istock -c -o /tmp/cpucore_$f$$.o stock/$f.c
done
gcc -O2 -o probe /tmp/cpucore_probe$$.o /tmp/cpucore_stubs$$.o /tmp/cpucore_cpu$$.o /tmp/cpucore_ci$$.o \
    /tmp/cpucore_timing$$.o /tmp/cpucore_regmem$$.o /tmp/cpucore_mcm$$.o \
    /tmp/cpucore_membus$$.o /tmp/cpucore_util$$.o /tmp/cpucore_floatIBM$$.o \
    /tmp/cpucore_q31$$.o /tmp/cpucore_strfmt$$.o /tmp/cpucore_envcache$$.o -lm
rm -f /tmp/cpucore_*$$.o
