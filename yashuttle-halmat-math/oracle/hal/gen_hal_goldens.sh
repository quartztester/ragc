#!/usr/bin/env bash
# HAL-tier goldens: drive the STOCK yaHALMAT2 binary (the /tmp/halmat2-
# oracle recon build: HALSFC compiler passes + interpreter, zlib rpath
# /tmp/zlibroot) with the stock coverage-dense tests/hal fixtures that
# exercise the H2 tier, and commit the raw stdout as byte goldens.
#
# The sw-151-halfixtures branch does not exist on the remote as of this
# batch (git ls-remote origin | grep sw-151 -> empty), so per the batch
# fallback the scenario list is picked directly from stock src/tests/hal
# + run_all.sh: SQRT/BFNC basics, all six H2 hyperbolics + domain-error
# fixups, ATAN2 corners, rounding family, 2x2 matrix INVERSE, DET,
# RANDOM/RANDOMG (incl. the 28-draw deterministic lock-in), DSQRT.
#
# Env: ORACLE (required) — stock yaHALMAT2 oracle dir; no default, fails loudly.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
: "${ORACLE:?ORACLE must be set to the stock yaHALMAT2 oracle dir (convention: \$SCRATCH_ROOT/halmat2-oracle)}"
TESTS="$ORACLE/yaHALMAT2/src/tests"
OUTDIR="$(cd "$HERE/../.." && pwd)/tests/golden"
export PATH="$ORACLE/XCOM-I:$ORACLE/Source Code/PASS.REL32V0:$ORACLE/ported/PASS1.PROCS:$PATH"

capture() {
    local name="$1"
    local workdir
    workdir="$(mktemp -d)"
    cp "$TESTS/hal/test_$name.hal" "$workdir/"
    ( cd "$workdir" && "$ORACLE/Source Code/PASS.REL32V0/HALSFC" "test_$name.hal" >/dev/null )
    # redirect directly: byte-exact stdout, no command-substitution newline churn
    "$ORACLE/yaHALMAT2/src/yaHALMAT2" "$workdir/halmat.bin" > "$OUTDIR/hal_$name.txt"
    rm -rf "$workdir"
    echo "captured hal_$name.txt ($(wc -c < "$OUTDIR/hal_$name.txt") bytes)"
}

capture bfnc
capture bfnc_inv
capture bfnc_det
capture bfnc_hyperbolic
capture bfnc_invtrig
capture bfnc_rounding
capture random
capture random_deterministic
capture dsqrt_precision
# scenarios cross-checked against origin/sw-151-halfixtures baseline.tsv
# (that branch landed mid-batch, after the fallback choice was made; these
# are its H2-relevant entries beyond the bfnc/random/dsqrt set). Captured
# binary-tier; replay lives only for scenarios whose semantics ARE H2.
capture minv
capture repeated_singular_inverse
capture scalar_arith
capture scalar_sub
capture scalar_muldiv
capture scalar_double
capture scalar_exp
capture arctan
echo "done"
