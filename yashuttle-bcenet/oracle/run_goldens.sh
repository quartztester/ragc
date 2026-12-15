#!/bin/sh
# Regenerate all yashuttle-bcenet goldens from the stock-source oracle.
# Usage: YAGPC_SRC=/path/to/yaShuttle ./oracle/run_goldens.sh
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
sh "$HERE/oracle/build.sh"
P=${BCENET_ORACLE_BUILD:-$HOME/.hermes/cache/scratch/bcenet-oracle-build}/probe
G="$HERE/tests/golden"
mkdir -p "$G"
for s in cmd_codec words recv_queue cmd_clear fanout clear_input peer_wait queue_full pw_owes; do
    "$P" "$s" > "$G/$s.txt"
done
echo "goldens regenerated in $G"
