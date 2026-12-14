#!/bin/sh
# oracle/run_goldens.sh — run the committed goldens against the Rust twin
# (cargo test; gcc-free). Same thing CI does.
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
cd "$root"
RUST_TEST_THREADS=1 cargo test -j2
