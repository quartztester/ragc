#!/usr/bin/env bash
# Generate the READ-stdin deck: 2 runs per case, byte-stability gate, then
# pin goldens/ + manifest.tsv. usage: run_deck.sh   (env HALMAT2_ORACLE relocates oracle)
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
tmp=$(mktemp -d /tmp/readstdin-deck.XXXXXX); trap 'rm -rf "$tmp"' EXIT
fail=0
printf 'case\tsource\targv_schema\tstdin_file\trc\tstdout_sha256\tstderr_sha256\topcodes\n' > "$tmp/manifest.tsv"
for row in $(tail -n +2 "$here/scripts/cases.tsv" | cut -f1); do
  r1="$tmp/r1"; r2="$tmp/r2"; mkdir -p "$r1" "$r2"
  meta1=$("$here/scripts/run_one.sh" "$row" "$r1") || { echo "FAIL(compile) $row"; fail=1; continue; }
  meta2=$("$here/scripts/run_one.sh" "$row" "$r2") || { echo "FAIL(compile2) $row"; fail=1; continue; }
  if ! diff -q "$r1/$row.stdout" "$r2/$row.stdout" >/dev/null || ! diff -q "$r1/$row.stderr" "$r2/$row.stderr" >/dev/null || [ "$meta1" != "$meta2" ]; then
    echo "UNSTABLE $row"; fail=1; continue
  fi
  rc=${meta1#rc=}; rc=${rc%% *}; ops=${meta1#*opcodes=}
  src=$(awk -F'\t' -v c="$row" '$1==c{print $2}' "$here/scripts/cases.tsv")
  cp "$r1/$row.stdout" "$r1/$row.stderr" "$here/goldens/"
  printf '%s\t%s\tstdin:<stdin_file> | timeout 60 yaHALMAT2 halmat.bin\tstdin/%s.txt\t%s\t%s\t%s\t%s\n' \
    "$row" "$src" "$row" "$rc" "$(sha256sum < "$r1/$row.stdout" | cut -d' ' -f1)" \
    "$(sha256sum < "$r1/$row.stderr" | cut -d' ' -f1)" "$ops" >> "$tmp/manifest.tsv"
  echo "OK $row $meta1"
done
[ $fail -eq 0 ] || { echo "deck NOT pinned (see FAIL/UNSTABLE above)"; exit 1; }
mv "$tmp/manifest.tsv" "$here/manifest.tsv"
echo "deck pinned: $(( $(wc -l < "$here/manifest.tsv") - 1 )) cases"
