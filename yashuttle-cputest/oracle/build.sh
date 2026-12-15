#!/bin/sh
# Regenerate every fixture deck + golden from the VERBATIM stock C oracle
# copies under oracle/ (ragc #48 row 13, batch sw-150).  The Rust side
# never writes goldens; they are the stock oracle probes' own stdout.
#
# Oracle composition (all files verbatim yaGPC2 copies, never edit here):
#   decode/stock/cpu_instr.c util.c envcache.c + busword/instr/cpu_instr/h
#            — the stock decoder; probe.c dumps canonical decode lines.
#            stubs.c is AUTO-GENERATED abort-link-seam (same pattern as
#            yashuttle-decode/oracle/build.sh): entering a stub aborts,
#            so goldens cannot silently run through fake code.
#   ea/stock/cpu.c regmem.c mcm.c membus.c util.c envcache.c + headers +
#            test/cpu_ea_fixtures.h — the stock EA path; probe.c emits
#            the fixture INPUTS (emit) and prints the stock traces (trace).
#   -I "$STOCK" supplies sibling-tier headers (cpu.h, timing.h, ...)
#    needed to COMPILE cpu_instr.c verbatim; no sibling .c is linked.
#
# STOCK points at the read-only yaGPC2/src reference tree (headers only).
set -e
cd "$(dirname "$0")"
STOCK=${STOCK:-$HOME/workspace/virtualagc/yaShuttle/yaGPC2/src}
G=../tests/golden
F=../tests/fixtures
mkdir -p "$G" "$F"

# 1. decode probe: iterative abort-stub discovery (converges; header
#    deps already satisfied by the committed stubs.c)
cd decode
i=0
while :; do
  i=$((i+1)); [ $i -gt 8 ] && { echo "stub loop did not converge"; exit 1; }
  if gcc -O1 -std=gnu99 -w -I stock -I "$STOCK" \
       -o probe probe.c stock/cpu_instr.c stock/util.c stock/envcache.c \
       stock/strfmt.c stubs.c -lm 2>link.err; then
    break
  fi
  grep "undefined reference" link.err \
    | sed -n "s/.*undefined reference to \`\([^']*\)'.*/void \1(void){ stub_hit(\"\1\"); }/p" \
    | grep -v "stub_hit" | sort -u >> stubs.c
done
rm -f link.err
cd ..

# 2. EA probe
cd ea
gcc -O2 -w -Istock -o probe probe.c \
    stock/cpu.c stock/util.c stock/regmem.c stock/mcm.c stock/membus.c stock/envcache.c
cd ..

# 3. fixture decks: stock fixture tables -> deck inputs
python3 decode/harvest.py            # -> $F/decode_pairs.txt
./decode/probe decode-pairs < $F/decode_pairs.txt > $G/decode.golden
./ea/probe emit $F                   # -> $F/baseline.txt + 7 *.in
for sec in ea ea16 expand expanddse shift ccarith cclogical; do
  ./ea/probe trace $sec > $G/$sec.golden
done
# tostr deck (sw-153, #48 row 13): 20k stock toStr fixture pairs, golden
# = stock instr_to_str stdout (real str_rpad/as_hex via linked strfmt.c).
python3 decode/harvest_tostr.py      # -> $F/tostr_pairs.txt
./decode/probe tostr-pairs < $F/tostr_pairs.txt > $G/tostr.golden
wc -l $G/*.golden $F/*.in $F/baseline.txt $F/decode_pairs.txt $F/tostr_pairs.txt
