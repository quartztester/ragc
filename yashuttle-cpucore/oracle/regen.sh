#!/bin/sh
# Regenerate scenarios + fixtures + goldens (run from crate root).
# Requires gcc. Goldens are STOCK OUTPUT BY CONSTRUCTION: every .golden is
# the T-line projection of the same probe run that produced its fixture,
# and probe.c links the verbatim stock cpu.c (see NOTES.md).
set -e
cd "$(dirname "$0")/.."
python3 oracle/gen_scenarios.py
sh oracle/build.sh
mkdir -p tests/fixtures tests/golden
for f in tests/scenarios/*.scn; do
    n=$(basename "$f" .scn)
    (cd oracle && env -i ./probe run "../$f") > "tests/fixtures/$n.txt"
    grep -v "^#D" "tests/fixtures/$n.txt" > "tests/golden/$n.golden" || true
    t=$(grep -c "^T " "tests/golden/$n.golden" || true)
    echo "$n: $t T-lines"
done
