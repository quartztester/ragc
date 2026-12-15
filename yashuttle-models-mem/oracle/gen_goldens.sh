#!/bin/sh
# Regenerate tests/golden/*.out from the stock C oracle (the goldens
# committed in-tree are the authority; this script re-derives them).
# Requires the built probes (./build.sh) and cargo.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
CRATE=$(dirname "$HERE")
[ -x "$HERE/probe" ] || "$HERE/build.sh"
WS=$(mktemp -d "${TMPDIR:-/tmp}/models-mem-golden.XXXXXX")
BIN=$(cargo build -q --manifest-path "$CRATE/Cargo.toml" --bin mem_probe \
      --message-format=json 2>/dev/null \
      | grep -o '"executable":"[^"]*probe"' | tail -1 | cut -d'"' -f4)
for f in "$CRATE"/tests/fixtures/*.stream; do
    name=$(basename "$f" .stream)
    case "$f" in *mmu*) M=mmu ;; *) M=mtu ;; esac
    rm -rf "$WS/$name"; mkdir -p "$WS/$name"
    ( cd "$WS/$name" && "$HERE/probe" "$M" . ) < "$f" > "$CRATE/tests/golden/$name.out"
    # self-check: the Rust driver must be byte-identical to the C oracle
    if [ -n "$BIN" ] && [ -x "$BIN" ]; then
        ( cd "$WS/$name" && "$BIN" "$M" . ) < "$f" | cmp -s - "$CRATE/tests/golden/$name.out" \
            || echo "MISMATCH: $name (Rust driver vs C oracle)"
    fi
    echo "golden: $name.out"
done
rm -rf "$WS"
