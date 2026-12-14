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
# stock/cpu.c stays VERBATIM: the two-line check-entry seam hook (see
# probe.c) is injected into a build-time copy here, never into the
# committed oracle copy. cpu.c also gets the cpu_signal_* renames so
# probe.c's traps own the exported signal symbols (linker --wrap does
# NOT rewrite cpu_instr.o's references — verified 2026-12-14).
awk '{ L[NR]=$0; if ($0 ~ /^void cpu_exec1\(CPU \*cpu\) \{/) dec=NR;
       if ($0 ~ /^[ \t]*cpu_check_interrupts\(cpu\);/ && dec && !last) last=NR }
     END { for (i=1; i<=NR; i++) { if (i==dec) print "void cpu_exec1_end_hook(CPU *cpu);";
           if (i==last) print "    cpu_exec1_end_hook(cpu);"; print L[i] } }' \
    stock/cpu.c > /tmp/cpucore_cpu$$.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_probe$$.o probe.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_stubs$$.o stubs.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_cpu1$$.o $DOPTS /tmp/cpucore_cpu$$.c
gcc -O2 -w -Istock -c -o /tmp/cpucore_ci$$.o stock/cpu_instr.c
for f in timing regmem mcm membus util floatIBM q31 strfmt envcache; do
  gcc -O2 -w -Istock -c -o /tmp/cpucore_$f$$.o stock/$f.c
done
gcc -O2 -o probe /tmp/cpucore_probe$$.o /tmp/cpucore_stubs$$.o /tmp/cpucore_cpu1$$.o /tmp/cpucore_ci$$.o \
    /tmp/cpucore_timing$$.o /tmp/cpucore_regmem$$.o /tmp/cpucore_mcm$$.o \
    /tmp/cpucore_membus$$.o /tmp/cpucore_util$$.o /tmp/cpucore_floatIBM$$.o \
    /tmp/cpucore_q31$$.o /tmp/cpucore_strfmt$$.o /tmp/cpucore_envcache$$.o -lm
rm -f /tmp/cpucore_*$$.o /tmp/cpucore_cpu$$.c
