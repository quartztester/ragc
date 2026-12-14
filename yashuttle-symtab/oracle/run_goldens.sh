#!/bin/bash
# Regenerate tests/golden/*.out from the stock oracle over tests/fixtures
# (run from crate root: `bash oracle/run_goldens.sh`). Regenerate inputs
# first if fixtures changed: python3 oracle/gen_cases.py. cargo test does
# NOT need gcc; the committed goldens are the oracle's byte output.
set -e
cd "$(dirname "$0")/.."
[ -x oracle/build/probe ] || sh oracle/build.sh
P=oracle/build/probe
I=tests/fixtures/inputs; G=tests/golden
mkdir -p $G

# ---- symtab: load path matrix + query sweeps (stderr merged first:
# C stdout is block-buffered when redirected, stderr unbuffered) ----
: > $G/symtab.out
run_sym() { # path verbose cases
  echo "== $1" >> $G/symtab.out
  $P symtab "$1" "$2" "$3" >> $G/symtab.out 2>&1 || true
}
run_sym tests/fixtures/countup-lnk101.json 0 $I/symtab_cases_countup-lnk101.json
run_sym tests/fixtures/176-P-lnk101.json 0 $I/symtab_cases_176-P-lnk101.json
run_sym tests/fixtures/hello-lnk101.json 0 $I/symtab_cases_hello-lnk101.json
run_sym tests/fixtures/roll-lnk101.json 0 $I/symtab_cases_roll-lnk101.json
run_sym tests/fixtures/tiny.sym.json 0 $I/symtab_cases_tiny.sym.txt
run_sym tests/fixtures/tiny.sym.json 1 -
run_sym tests/fixtures/orphan.sym.json 0 -
run_sym tests/fixtures/bad.json 0 -
run_sym tests/fixtures/missing.sym.json 0 -
run_sym tests/fixtures/stringep.json 0 -
run_sym tests/fixtures/nulafter.json 0 -
run_sym tests/fixtures/nulmid.json 0 -
echo "== tests/fixtures/selfpollute.json (non-.sym.json path: symtypes from own top level)" >> $G/symtab.out
$P symtab tests/fixtures/selfpollute.json 1 - >> $G/symtab.out 2>&1 || true

# ---- srcmap ----
: > $G/srcmap.out
run_sm() {
  echo "== $1" >> $G/srcmap.out
  $P srcmap "$1" "$2" >> $G/srcmap.out 2>&1 || true
}
run_sm tests/fixtures/hello.srcmap.json $I/srcmap_cases_hello.srcmap.json
run_sm tests/fixtures/176-P.srcmap.json $I/srcmap_cases_176-P.srcmap.json
run_sm tests/fixtures/srcmap_edge.json $I/srcmap_cases_srcmap_edge.json
run_sm tests/fixtures/nounits.srcmap.json -
run_sm tests/fixtures/trunc.srcmap.json -
run_sm tests/fixtures/missing.srcmap.json -

# ---- trace + dbg ----
$P trace tests/fixtures/countup-lnk101.json $I/trace_cases.txt > $G/trace.out 2>&1
$P trace none $I/trace_cases.txt > $G/trace_nosym.out 2>&1
$P dbg tests/fixtures/countup-lnk101.json $I/dbg_cases.txt > $G/dbg.out 2>&1

for f in $G/*.out; do echo "$f: $(wc -l < $f) lines"; done
