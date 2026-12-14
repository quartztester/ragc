#!/usr/bin/env bash
# Full differential suite for yashuttle-halmat-math (preamble v2a shape):
# unique mkdtemp scratch, own CARGO_TARGET_DIR, throwaway [workspace]
# stanza appended to the COPY's Cargo.toml (the ragc root workspace is
# never touched), timeout kills the process group.
set -euo pipefail
CRATE="$(cd "$(dirname "$0")/.." && pwd)"
SC="$(mktemp -d /tmp/yashuttle-halmat-math-test-XXXX)"
trap 'rm -rf "$SC"' EXIT
cp -r "$CRATE" "$SC/crate"
printf '\n[workspace]\n' >> "$SC/crate/Cargo.toml"
cd "$SC/crate"
CARGO_TARGET_DIR="$SC/target" RUST_TEST_THREADS=1 timeout "${TEST_TIMEOUT:-480}" cargo test -j2 --release
