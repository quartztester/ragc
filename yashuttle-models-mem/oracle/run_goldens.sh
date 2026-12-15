#!/bin/sh
# Verify the committed goldens: run each fixture through the Rust driver
# (cargo bin `probe`, already built by cargo test) and byte-diff against
# tests/golden/<name>.out.  Uses the Rust driver, so it needs no C oracle.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
CRATE=$(dirname "$HERE")
BIN=${PROBE_BIN:-}
if [ -z "$BIN" ]; then
    BIN=$(cargo build -q --manifest-path "$CRATE/Cargo.toml" --bin mem_probe \
          --message-format=json 2>/dev/null \
          | grep -o '"executable":"[^"]*probe"' | tail -1 | cut -d'"' -f4)
fi
[ -x "$BIN" ] || { echo "probe binary not found" >&2; exit 1; }
WS=$(mktemp -d "${TMPDIR:-/tmp}/models-mem-golden.XXXXXX")
fail=0
for f in "$CRATE"/tests/fixtures/*.stream; do
    name=$(basename "$f" .stream)
    case "$f" in *mmu*) M=mmu ;; *) M=mtu ;; esac
    rm -rf "$WS/$name"; mkdir -p "$WS/$name"
    if ( cd "$WS/$name" && "$BIN" "$M" . ) < "$f" | cmp -s - "$CRATE/tests/golden/$name.out"; then
        echo "0-diff: $name"
    else
        echo "DIFF: $name"; fail=1
    fi
done
rm -rf "$WS"
exit $fail
