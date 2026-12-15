#!/usr/bin/env bash
# Full H4 verification: oracle probe build + suite (probes + 61 CLI
# co-run goldens). Poison runs separately: python3 oracle/poison.py.
set -euo pipefail
cd "$(dirname "$0")/.."
bash oracle/build.sh
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target-h4}"
RUST_TEST_THREADS=1 cargo test -j2 -p yashuttle-halmat-cli
echo "H4 suite OK"
