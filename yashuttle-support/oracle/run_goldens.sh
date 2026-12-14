#!/bin/bash
# Regenerate tests/golden/*.out from the stock oracle over
# tests/fixtures (oracle/build.sh must have run; harvest inputs first:
# python3 oracle/harvest_inputs.py). Run from crate root.
set -e
cd "$(dirname "$0")/.."
[ -x oracle/probe ] || oracle/build.sh
I=tests/fixtures/inputs; G=tests/golden
mkdir -p $G

oracle/probe ebcdic > $G/ebcdic.out

oracle/probe strfmt $I/strfmt.txt > $G/strfmt.out

oracle/probe pb $I/pb.txt > $G/pb.out
# hand-written extras pin the 1-stripping of collapse_and_strip01
oracle/probe pb $I/pb_extra.txt >> $G/pb.out

oracle/probe strcasecmp $I/strcasecmp_pairs.txt > $G/compat.out

# envcache: fixed environment; YAGPC_EC_NULL deliberately unset.
env -u YAGPC_EC_NULL YAGPC_EC_ONE=one YAGPC_BARRIER_US=250 \
  oracle/probe envcache $I/envcache_ops.txt > $G/envcache.out

# json: sorted corpus files (5 real stock linker tables + hand docs)
oracle/probe json $(ls tests/fixtures/json/*.json | sort) > $G/json.out

# opts: one probe run per case, exit code + block separator appended
: > $G/opts.out
while IFS= read -r line || [ -n "$line" ]; do
  IFS=$'\t' read -ra A <<< "$line" || true
  # @EMPTY@ placeholder: bash `read` drops empty fields (IFS whitespace)
  A=("${A[@]/@EMPTY@}")
  rc=0
  oracle/probe opts "${A[@]}" >> $G/opts.out 2>&1 || rc=$?
  printf 'exit=%s\n----\n' "$rc" >> $G/opts.out
done < <(cat tests/fixtures/opts_cases.txt tests/fixtures/opts_cases_extra.txt)

for f in $G/*.out; do echo "$f: $(wc -l < $f) lines"; done
