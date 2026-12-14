#!/bin/sh
# Build + run the stock-C oracle and the Rust replay over every fixture;
# any diff line is a fidelity failure (goldens are committed separately).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
CRATE=$(dirname "$HERE")
"$HERE/build.sh"
OUT=${HALUCP_ORACLE_BUILD:-$HERE}
BIN=$OUT/halucp_probe
fail=0
for f in "$CRATE"/tests/fixtures/*.stream; do
    name=$(basename "$f" .stream)
    "$BIN" "$f" > "$OUT/$name.c.out"
    # shellcheck disable=SC2086
    cargo run -q --manifest-path "$CRATE/Cargo.toml" --example replay -- "$f" > "$OUT/$name.rs.out" 2>/dev/null
    if cmp -s "$OUT/$name.c.out" "$OUT/$name.rs.out"; then
        echo "0-diff: $name"
    else
        echo "DIFF: $name"
        diff "$OUT/$name.c.out" "$OUT/$name.rs.out" | head -20 || true
        fail=1
    fi
done
exit $fail
