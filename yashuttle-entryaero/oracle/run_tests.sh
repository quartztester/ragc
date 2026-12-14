#!/bin/bash
# Run the co_run suite in a throwaway mkdtemp copy (the crate is not yet a
# member of the ragc root workspace, and no [workspace] stanza may be
# committed).  Unique scratch + own CARGO_TARGET_DIR per preamble v2(b);
# session is its own process group so a timeout can killpg the whole cargo.
set -e
CRATE="$(cd "$(dirname "$0")/.." && pwd)"
SC=$(mktemp -d /tmp/yashuttle-entryaero-test-XXXX)
cleanup() { kill -TERM -- -$$ 2>/dev/null; rm -rf "$SC"; }
trap cleanup EXIT
cp -r "$CRATE" "$SC/crate"
printf '\n[workspace]\n' >> "$SC/crate/Cargo.toml"
cd "$SC/crate"
CARGO_TARGET_DIR="$SC/target" RUST_TEST_THREADS=1 timeout "${TEST_TIMEOUT:-480}" \
    cargo test -j2 --release "$@"
