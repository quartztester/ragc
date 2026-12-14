#!/bin/sh
# Regenerate tests/golden/*.golden from the stock-source oracle probe.
# Each scenario runs in its own empty scratch dir with a clean env
# (stock caches YAGPC_* env on first use; one process per scenario).
set -e
here=$(cd "$(dirname "$0")" && pwd)
[ -x "$here/probe" ] || sh "$here/build.sh"
for f in "$here"/../tests/fixtures/*.in; do
    name=$(basename "$f" .in)
    d=$(mktemp -d)
    (cd "$d" && env -i "$here/probe" "$f") \
        > "$here/../tests/golden/$name.golden" 2>&1
    rm -rf "$d"
    echo "golden: $name"
done
