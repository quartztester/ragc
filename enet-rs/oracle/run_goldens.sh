#!/bin/sh
# Regenerate all enet-rs goldens from the stock-source oracle.
# Usage: ENET_SRC=/path/to/enet ./oracle/run_goldens.sh
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
sh "$HERE/oracle/build.sh"
P=${ENET_ORACLE_BUILD:-$HOME/.hermes/cache/scratch/enet-oracle-build}/probe
G="$HERE/tests/golden"
mkdir -p "$G"
python3 "$HERE/tests/gen_payloads.py" >/dev/null
hex() { python3 -c "import sys;print(open(sys.argv[1],'rb').read().hex())" "$G/payloads/$1"; }

"$P" cmdsize > "$G/cmdsize.txt"
"$P" structs > "$G/structs.txt"
"$P" encode   > "$G/encode.txt"
"$P" decode   > "$G/decode.txt"

# crc cases: single/multi/empty buffers
{
"$P" crc ""
"$P" crc deadbeef
"$P" crc 001122334455
"$P" crc $(hex p_hello.bin)
"$P" crc $(hex p_binary256.bin)
"$P" crc $(hex p_ascii512.bin) $(hex p_text315.bin)
"$P" crc dead be ef
} > "$G/crc.txt"

# compress cases: name outLimit
: > "$G/compress.txt"
for spec in "p_empty.bin 4096" "p_hello.bin 4096" "p_hello.bin 3" "p_hello.bin 13" \
            "p_zeros2000.bin 4096" "p_text315.bin 4096" "p_ascii512.bin 4096" \
            "p_binary256.bin 4096" "p_lcg4200.bin 1000" "p_lcg4200.bin 8192" \
            "p_text5000.bin 8192"; do
    set -- $spec
    H=$(hex "$1")
    printf "%s %s " "$1" "$2" >> "$G/compress.txt"
    "$P" compress "$H" "$2" >> "$G/compress.txt"
done

# decompress cases: compressed stream of the same payload, plus truncated +
# tight-output edge cases
: > "$G/decompress.txt"
comp_hex() { "$P" compress "$(hex "$1")" 65535 | sed 's/^RET=[0-9]* //;s/ $//'; }
for spec in "p_hello.bin 4096" "p_zeros2000.bin 4096" "p_text315.bin 4096" \
            "p_ascii512.bin 4096" "p_binary256.bin 4096" "p_lcg4200.bin 8192" \
            "p_text5000.bin 8192"; do
    set -- $spec
    C=$(comp_hex "$1")
    printf "%s full %s " "$1" "$2" >> "$G/decompress.txt"
    "$P" decompress "$C" "$2" >> "$G/decompress.txt"
    # truncated stream: cut compressed BYTES in half (hex chars: len/4*2)
    T=$(printf %s "$C" | cut -c1-$(( ${#C} / 4 * 2 )))
    printf "%s trunc %s " "$1" "$2" >> "$G/decompress.txt"
    "$P" decompress "$T" "$2" >> "$G/decompress.txt"
done
# tight output limit (writer overflow -> stock returns 0)
C=$(comp_hex p_lcg4200.bin)
printf "%s tight %d " p_lcg4200.bin 64 >> "$G/decompress.txt"
"$P" decompress "$C" 64 >> "$G/decompress.txt"
echo "goldens regenerated in $G"
