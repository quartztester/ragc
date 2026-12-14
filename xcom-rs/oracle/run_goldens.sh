#!/bin/sh
# Regenerate every xcom-rs golden from the stock-XCOM-I python3 oracle.
# Stock tree is READ-ONLY; python only imports from it.
# Usage: STOCK=/path/to/XCOM-I ./oracle/run_goldens.sh
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
STOCK=${STOCK:-/home/erik/workspace/agc-tools-virtualagc/XCOM-I}
G="$HERE/tests/golden"
PROBE="python3 $HERE/oracle/tokenize_probe.py"
mkdir -p "$G"
rm -f "$G"/*.golden

flat() { echo "$1" | sed "s|$STOCK/||; s|/|__|g; s|\.xpl$||"; }

# Full stock corpus: every .xpl shipped with XCOM-I, tokenized line-by-line
# in XPL/I mode (stock default).
find "$STOCK" -name '*.xpl' | sort | while read -r f; do
    name=$(flat "$f")
    $PROBE "$f" > "$G/${name}.xpl.golden"
done

# --xpl mode (standardXPL shrinks the reserved-words/builtIns tables).
# Full-corpus mode goldens would double the tree for zero extra coverage:
# the mode changes ONLY those two tables, and edges.xpl + these files
# exercise every removed word on both sides.
for f in "$HERE/tests/fixtures/edges.xpl" \
         "$STOCK/XPL.LIBRARY.xpl" \
         "$STOCK/Tests/caseDemo.xpl" \
         "$STOCK/Tests/basedDemo.xpl" \
         "$STOCK/Tests/XCOM.xpl"; do
    case "$f" in
        "$HERE"/*) name="mode-$(basename "$f" .xpl)" ;;
        *) name=$(flat "$f") ;;
    esac
    $PROBE --xpl "$f" > "$G/${name}.xpl-mode.golden"
done

# Crafted edge fixture, all three drive modes.
$PROBE "$HERE/tests/fixtures/edges.xpl" > "$G/edges.xpl.golden"
$PROBE --xpl "$HERE/tests/fixtures/edges.xpl" > "$G/edges.xpl-mode.golden"
$PROBE --declared=STRING,PARM_FIELD,DATE "$HERE/tests/fixtures/edges.xpl" \
    > "$G/edges.declared.golden"

echo "goldens regenerated from $STOCK into $G"
