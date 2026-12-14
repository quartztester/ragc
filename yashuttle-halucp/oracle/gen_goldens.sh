#!/bin/sh
# Regenerate tests/golden/*.out from the stock C oracle (the goldens
# committed in-tree are the authority; this script re-derives them).
# Requires the built probe (./build.sh) and cargo.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
CRATE=$(dirname "$HERE")
[ -x "$HERE/halucp_probe" ] || "$HERE/build.sh"
cargo build -q --manifest-path "$CRATE/Cargo.toml" --example replay
BIN=$(cargo build -q --manifest-path "$CRATE/Cargo.toml" --example replay --message-format=json 2>/dev/null \
      | grep -o '"executable":"[^"]*replay"' | head -1 | cut -d'"' -f4)
for f in "$CRATE"/tests/fixtures/*.stream; do
    name=$(basename "$f" .stream)
    "$HERE/halucp_probe" "$f" > "$CRATE/tests/golden/$name.out"
    # self-check: the Rust replay must be byte-identical to the C probe
    if [ -n "$BIN" ] && [ -x "$BIN" ]; then
        "$BIN" "$f" | cmp -s - "$CRATE/tests/golden/$name.out" \
            || echo "MISMATCH: $name (Rust replay vs C oracle)"
    fi
    echo "golden: $name.out"
done
