#!/bin/bash
# Regenerate tests/golden/*.dump.txt: run the suite with UPDATE_GOLDENS=1 in a
# throwaway copy (same mkdtemp/no-[workspace]-stanza rule as run_tests.sh) and
# copy the goldens back.  Always `git diff` the result — goldens move only when
# a validator behaviour change is intended.
set -e
CRATE="$(cd "$(dirname "$0")/.." && pwd)"
SC=$(mktemp -d /tmp/yashuttle-passdata-golden-XXXX)
cleanup() { kill -TERM -- -$$ 2>/dev/null; rm -rf "$SC"; }
trap cleanup EXIT
cp -r "$CRATE" "$SC/crate"
printf '\n[workspace]\n' >> "$SC/crate/Cargo.toml"
cd "$SC/crate"
CARGO_TARGET_DIR="$SC/target" RUST_TEST_THREADS=1 UPDATE_GOLDENS=1 \
    timeout "${TEST_TIMEOUT:-480}" cargo test -j2 --release --test pinned
cp "$SC/crate"/tests/golden/*.dump.txt "$CRATE/tests/golden/"
echo "goldens regenerated into $CRATE/tests/golden"
