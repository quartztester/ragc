#!/usr/bin/env bash
# sw-178 poison matrix: mutations of the NEW golden-tier glue only
# (ttt_oracle_dump.rs dump gate/format; co_run.rs TRIVIUM wiring args).
# Run from a ragc clone root (cd "$(dirname $0)/..").  Every entry MUST
# exit 101 (test failure).  Log: ~/.hermes/cache/scratch/logs/sw178_poison.log
# Documented NOT-armable in the 12225-retire window (both observed rc=0,
# window has no Q>=040000 value and no non-retire step, so these
# mutations are no-ops there; armable only past the grant-drift point,
# which the known-gap windowing excludes): ttt_qmask (Q column mask
# 77777->37777), ttt_gate_alwaysemit (emit every step).
set -u
cd "$(dirname "$0")/.."
LOG="$HOME/.hermes/cache/scratch/logs/sw178_poison.log"
: > "$LOG"
run_poison() { # name, file, sed-expr, test-selector, crate, test-target
  local name=$1 file=$2 expr=$3 test=$4 crate=$5 target=$6
  cp "$file" /tmp/sw178_poison_bak.rs
  eval "$expr"
  cargo test -p "$crate" --release --test "$target" -- "$test" --exact >/dev/null 2>&1
  local rc=$?
  cp /tmp/sw178_poison_bak.rs "$file"
  touch "$crate/src/lib.rs"
  echo "[$name] rc=$rc (test)" >> "$LOG"
}
run_poison ttt_qmask ragc-core/tests/ttt_oracle_dump.rs \
  'sed -i "s/cpu.read(REG_Q) & 0o77777/cpu.read(REG_Q) \& 0o37777/" "$file"' \
  dump_tictactoe ragc-core ttt_oracle_dump
run_poison ttt_pcbits ragc-core/tests/ttt_oracle_dump.rs \
  'sed -i "s/pc & 0o7777,/pc \& 0o7757,/" "$file"' \
  dump_tictactoe ragc-core ttt_oracle_dump
run_poison ttt_gate ragc-core/tests/ttt_oracle_dump.rs \
  'sed -i "s/pc & 0o7777,/pc | 0o1,/" "$file"' \
  dump_tictactoe ragc-core ttt_oracle_dump
run_poison triv_entry yaagcb1-rs/tests/co_run.rs \
  'sed -i "s/run(TRIV_ROM, None, false, 0o5510, 200/run(TRIV_ROM, None, false, 0o5512, 200/" "$file"' \
  trivium_repaired_s200 yaagcb1-rs co_run
run_poison triv_uninit yaagcb1-rs/tests/co_run.rs \
  'sed -i "s/run(TRIV_ROM, None, true, 0o5510, 400/run(TRIV_ROM, None, false, 0o5510, 400/" "$file"' \
  trivium_repaired_uninit_s400 yaagcb1-rs co_run
echo DONE >> "$LOG"
cat "$LOG"
