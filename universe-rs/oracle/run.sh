#!/bin/bash
# Build the stock-C u_probe oracle and regenerate tests/golden/*.out.
# Stock sources are read-only copies of the agc-tools-virtualagc fork
# (yaUniverse.c/TimeStep.c/FetchEphemerisPlanet.c copied verbatim; rfopen.c
# from ../yaAGC, its agc_engine.h include is vestigial).
set -e
cd "$(dirname "$0")"
GCC=${CC:-gcc}
$GCC -O1 -std=gnu99 -w -DNVER='"test"' \
    -I/home/erik/workspace/agc-tools-virtualagc/yaAGC \
    -o u_probe yaUniverse.c TimeStep.c FetchEphemerisPlanet.c rfopen.c -lm
FIX=../tests/fixtures
G=../tests/golden
run() { # name + stock argv; banner (3 lines) stripped like the co_run tests
  (cd "$FIX" && ../oracle/u_probe "${@:2}" | tail -n +4) > "$G/$1.out"
  echo "wrote $G/$1.out"
}
run ephread     --ephem-read
run int_rk4     --ephem-int
run int_rk2     --ephem-int --runge-kutta=2
run int_ts7200  --ephem-int --timestep=7200
run int_ts1800  --ephem-int --timestep=1800
run int_p3      --ephem-int --planets=3
run int_p11     --ephem-int --planets=11
run int_p15     --ephem-int --planets=15
