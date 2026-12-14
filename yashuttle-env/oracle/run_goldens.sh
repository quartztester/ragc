#!/bin/bash
# Regenerate tests/golden/*.golden from the stock-C probe.
# One probe PROCESS per fixture with a clean env (stock memoises YAGPC_* on
# first use per process — `env -i` per case, same ap101 precedent), stdout
# unbuffered and merged with stderr in line order.
set -e
cd "$(dirname "$0")/.."
[ -x oracle/probe ] || bash oracle/build.sh
mkdir -p tests/golden
for fx in tests/fixtures/*.in; do
    name=$(basename "$fx" .in)
    side="tests/fixtures/$name.env"
    scratch=$(mktemp -d)
    trap 'rm -rf "$scratch"' EXIT
    envargs=()
    if [ -f "$side" ]; then
        while IFS= read -r kv; do
            [ -n "$kv" ] || continue
            envargs+=("$kv")
            case "$kv" in YAGPC_RATE_FILE=*) RATEPATH="$scratch/rate";; esac
        done < "$side"
    fi
    # The stock side takes the real temp path in the env; the Rust harness
    # maps the same name to its own scratch (the path is never printed).
    final=()
    for kv in "${envargs[@]}"; do
        case "$kv" in YAGPC_RATE_FILE=*) final+=("YAGPC_RATE_FILE=$RATEPATH");; *) final+=("$kv");; esac
    done
    env -i PATH=/usr/bin:/bin "${final[@]}" ./oracle/probe "$fx" > "tests/golden/$name.golden" 2>&1
    echo "golden: $name ($(wc -l < "tests/golden/$name.golden") lines)"
done
