#!/usr/bin/env bash
# Build the H4 oracle probe from VERBATIM stock yaHALMAT2 sources
# (sha256-pinned in stock/COPIES.sha256): main.c + debug.c compiled into a
# probe that calls the two interesting statics (parse_start_time,
# unescape_c_string) and debug_color_by_name. The interpreter/REPL
# symbols those TUs reference are never executed here — stubs.c aborts
# on any call, so a live call is a loud probe bug.
#
# parse_start_time goes through mktime, whose result depends on TZ: the
# probe MUST run under TZ=UTC (run_goldens.sh and poison.py both set it).
set -euo pipefail
cd "$(dirname "$0")"
(cd stock && sha256sum -c COPIES.sha256)
python3 gen_corpora.py
# interp.h/state.h come from the sibling yaGpcIntegration tree; link it in
# (override with GPCINC=/path when the fleet layout differs)
if [ ! -e gpcinc ]; then
  ln -s "${GPCINC:-${SCRATCH_ROOT:-/tmp/opencode/scratch/77f5f0edf799/fleet}/virtualagc/yaShuttle/yaGpcIntegration}" gpcinc
fi
gcc -O1 -std=c99 -D_POSIX_C_SOURCE=200809L -w -Istock -Igpcinc \
    -o probe probe.c stubs.c stock/debug.c -lm
echo "built: $(pwd)/probe"
