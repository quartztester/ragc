#!/bin/bash
# Regenerate tests/golden/*.out from the stock oracle over tests/fixtures
# (oracle/build.sh first). Rust replays these in tests/golden.rs. The
# *_r_* goldens pin the STOCK reader over a container written by the Rust
# port: rebuilt from a scratch copy of the crate (the repo workspace root
# deliberately does not list this crate, so cargo runs outside the repo).
set -e
cd "$(dirname "$0")/.."
[ -x oracle/probe ] || oracle/build.sh
F=tests/fixtures; G=tests/golden
mkdir -p $G

oracle/probe qual > $G/qual.out
oracle/probe opcodes > $G/opcodes.out

oracle/probe disasm $F/test_repeat/halmat.bin > $G/disasm_repeat.out
oracle/probe disasm $F/optmat.bin > $G/disasm_optmat.out

# crafted fixtures for edge paths real compiles never emit (each file is
# deterministic; committed so cargo test replays without python)
python3 - "$F" <<'EOF'
import struct, sys, zlib
F = sys.argv[1]

# bad_numop.bin: full record whose first instruction claims 32 operands ->
# exercises halmat_load()'s file-path <buffer> marker substitution
open(f"{F}/bad_numop.bin", "wb").write(struct.pack('>I', 0x20200000) + bytes(7200 - 4))

# litfit: STR cell pointer==0 length==5 landing EXACTLY at the memory-image
# end; DOUBLE cell (type byte 5, IBM 1.0); unknown-type cell (9); zero
# placeholder cell. Memory = EBCDIC " abc".
lit = bytearray(1560)
def cell(pg, i):  # page1 = type+len/ptr, page2/3 = word cells
    return pg * 520 + i * 4
lit[cell(0, 0) + 3] = 0                      # STR
lit[cell(1, 0)] = 4                          # length-1 = 4 -> len 5
# pointer (page1 cell bytes1..3, 24-bit) stays 0
lit[cell(0, 1) + 3] = 5                      # DOUBLE
lit[cell(1, 1):cell(1, 1) + 4] = struct.pack('>I', 0x41100000)
lit[cell(0, 2) + 3] = 9                      # unknown type -> OTHER
open(f"{F}/litfit.litfile.bin", "wb").write(lit)
open(f"{F}/litfit.mem", "wb").write(bytes([0x40, 0x81, 0x82, 0x83, 0x40]))

# litnul: same shape, memory contains an embedded NUL mid-string (strlen cut)
ln = bytearray(1560)
ln[cell(0, 0) + 3] = 0
ln[cell(1, 0)] = 4
open(f"{F}/litnul.litfile.bin", "wb").write(ln)
open(f"{F}/litnul.mem", "wb").write(bytes([0x81, 0x82, 0x00, 0x83, 0x84]))

# symtab_crafted.out: derived from the real arrinit COMMON with targeted
# edits + synthetic blocks (negative EXTuARRAY dims, 9-field line,
# MAJ_STRUC template 0000, MATRIX row/col packing)
lines = open(f"{F}/test_arrinit_types/COMMON0.out", encoding="latin-1").read().split("\n")
out = []
edited = {"arr": False, "flags": False, "e0": False, "e1": False, "e2": False}
for ln in lines:
    if not edited["arr"] and ln.endswith("SYM_ARRAY\t0\tBIT\tE000"):
        ln = ln[: -len("E000")] + "0000"; edited["arr"] = True
    if not edited["flags"] and ln == ".\tSYM_FLAGS\t0\tFIXED\t00020040":
        ln += "\tJ1\tJ2\tJ3\tJ4\tJ5"; edited["flags"] = True
    if not edited["e0"] and ln == "+\tEXTuARRAY\t0\tBIT\t0000":
        ln = ln[: -4] + "0002"; edited["e0"] = True
    elif not edited["e1"] and ln == "+\tEXTuARRAY\t1\tBIT\t0001":
        ln = ln[: -4] + "FFFF"; edited["e1"] = True
    elif not edited["e2"] and ln == "+\tEXTuARRAY\t2\tBIT\t0003":
        ln = ln[: -4] + "8001"; edited["e2"] = True
    out.append(ln)
text = "\n".join(out)
# append synthetic symbols at end: shape-resolution pass is file-wide
def blk(idx, name, typ, length, array, l1, l2):
    return (
        f"/\tSYMuTAB\t{idx}\tBASED\t(blank)\n"
        f".\tSYM_NAME\t0\tCHARACTER\t'{name}'\n"
        f".\tSYM_TYPE\t0\tBIT\t{typ}\n"
        f".\tSYM_LENGTH\t0\tBIT\t{length}\n"
        f".\tSYM_ARRAY\t0\tBIT\t{array}\n"
        f".\tSYM_LINK1\t0\tBIT\t{l1}\n"
        f".\tSYM_LINK2\t0\tBIT\t{l2}\n"
    )
text += blk(77, "CRAFTST", "0A", "0000", "0003", "FFFE", "0002")   # MAJ_STRUC: template -1
text += blk(78, "CRAFTMX", "03", "0304", "0000", "FFFF", "FFFF")   # MATRIX 3x4, dims base 0
text += "+\tEXTuARRAY\t9\tBIT\t0005\tEXTRA1\tEXTRA2\tEXTRA3\tEXTRA4\tEXTRA5\n"
open(f"{F}/symtab_crafted.out", "w", encoding="latin-1", newline="").write(text)

# pass1_crafted.out rpt: real data lines with stmt-field variants, incl. a
# 4-digit stmt (kills width-slicing mutations) and invalid stmt fields
data = []
for ln in open(f"{F}/test_repeat/pass1.rpt", encoding="latin-1"):
    ln = ln.rstrip("\n")
    if len(ln) >= 109 and ln[6] == "|" and ln[108] == "|":
        data.append(ln)
def stmt_of(ln, s):
    return f"{s:<4}" + ln[4:]
crafted = [stmt_of(data[0], "   1"), stmt_of(data[1], "1234"),
           stmt_of(data[1], "1X  "), stmt_of(data[0], "    "),
           stmt_of(data[1], "  12")]
open(f"{F}/pass1_crafted.rpt", "w", encoding="latin-1", newline="").write(
    "\n".join(crafted) + "\n")
EOF

# loader error paths (loadhex over crafted streams + file-level errors)
: > $G/errors_load.out
{
  echo 'case empty'
  oracle/probe loadhex ''
  echo 'case operand-first'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00000001' + '00000000'*1799)")"
  echo 'case numop-cap'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('20200000' + '00000000'*1799)")"
  echo 'case operand-expected'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00010000' + '00000000'*1799)")"
  echo 'case unknown-opcode'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00000ff0' + '00000020' + '00000000'*1798)")"
  echo 'case operand-qual-f'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00010000' + 'abcd21f9' + '00000020' + '00000000'*1797)")"
  echo 'case record-overrun'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00000000'*1799 + '00030000')")"
  echo 'case xrec-gap'
  oracle/probe loadhex "$(python3 -c "import sys; sys.stdout.write('00000020' + 'ffffffff'*(1800-1))")"
  echo 'case not-multiple-of-record'
  oracle/probe disasm $F/bad_record.bin
  echo 'case buffer-marker-file'
  oracle/probe disasm $F/bad_numop.bin
  echo 'case missing-file'
  oracle/probe disasm $F/no_such_file.bin
} >> $G/errors_load.out

# literal tables: no-memory degrade, gz memory image, crafted edges, errors
: > $G/literals.out
oracle/probe litload $F/test_repeat/litfile0.bin >> $G/literals.out
oracle/probe litload $F/test_bfnc_char/litfile0.bin >> $G/literals.out
oracle/probe litload $F/test_bfnc_char/litfile0.bin $F/test_bfnc_char/COMMON0.out.bin.gz >> $G/literals.out
oracle/probe litload $F/litfile2.bin $F/COMMON2.out.bin.gz >> $G/literals.out
echo 'case arrinit-plain' >> $G/literals.out
oracle/probe litload $F/test_arrinit_types/litfile0.bin >> $G/literals.out
echo 'case examplen180-plain' >> $G/literals.out
oracle/probe litload $F/test_examplen180/litfile0.bin >> $G/literals.out
echo 'case litfit' >> $G/literals.out
oracle/probe litload $F/litfit.litfile.bin $F/litfit.mem >> $G/literals.out
echo 'case litnul' >> $G/literals.out
oracle/probe litload $F/litnul.litfile.bin $F/litnul.mem >> $G/literals.out
echo 'case litfile-not-multiple' >> $G/literals.out
oracle/probe litload $F/bad_record.bin >> $G/literals.out
echo 'case missing-memory-image' >> $G/literals.out
oracle/probe litload $F/test_repeat/litfile0.bin $F/no_such.bin >> $G/literals.out

# container (stock writer) + blob-based literal path
oracle/probe cwrite $F/container_c.yhla bfnc_char $F/test_bfnc_char/halmat.bin \
    $F/test_bfnc_char/litfile0.bin $F/test_bfnc_char/COMMON0.out.bin.gz \
    $F/test_bfnc_char/COMMON0.out > $G/container_write.out
python3 - "$F" <<'EOF'
import struct, sys, zlib
F = sys.argv[1]
raw = open(f"{F}/container_c.yhla", "rb").read()
assert raw[:4] == b"YHLA" and raw[4] == 1
ulen = struct.unpack(">Q", raw[5:13])[0]
p = zlib.decompress(raw[21:])
assert len(p) == ulen
pos = 4
lab = p[pos:pos+struct.unpack(">H", p[pos:pos+2])[0]]; pos += 2 + len(lab)
hl = struct.unpack(">I", p[pos:pos+4])[0]; pos += 4 + hl
assert p[pos] == 1; pos += 1
ll = struct.unpack(">I", p[pos:pos+4])[0]; pos += 4
open(f"{F}/container_c.litfile.bin", "wb").write(p[pos:pos+ll]); pos += ll
bl = struct.unpack(">I", p[pos:pos+4])[0]; pos += 4
open(f"{F}/container_c.blob.bin", "wb").write(p[pos:pos+bl]); pos += bl
# corrupt variants for the reader error goldens
open(f"{F}/c_badmagic.yhla","wb").write(b"XHLA" + raw[4:])
open(f"{F}/c_badver.yhla","wb").write(raw[:4] + bytes([2]) + raw[5:])
open(f"{F}/c_short.yhla","wb").write(raw[:10])
m = bytearray(raw); m[9] ^= 0xFF            # uncompressed-length field
open(f"{F}/c_badulen.yhla","wb").write(m)
open(f"{F}/c_trunc.yhla","wb").write(raw[:-8])
m2 = bytearray(raw); m2[655] ^= 0xFF      # mid-stream corrupt byte: zlib Z_DATA_ERROR
open(f"{F}/c_corrupt.yhla","wb").write(m2)
# primary_idx == num_units: stored-deflate minimal payload
pp = struct.pack(">HH", 1, 1)
co = zlib.compressobj(0); payload = co.compress(pp) + co.flush()
hdr = b"YHLA" + bytes([1]) + struct.pack(">QQ", len(pp), len(payload))
open(f"{F}/c_primary.yhla","wb").write(hdr + payload)
EOF
oracle/probe cread $F/container_c.yhla > $G/container_c_cread.out

: > $G/literals_blob.out
oracle/probe litbuf $F/container_c.litfile.bin $F/container_c.blob.bin >> $G/literals_blob.out
echo 'case blob-exhausted' >> $G/literals_blob.out
oracle/probe litbuf $F/container_c.litfile.bin $F/container_c.blob.bin 0 >> $G/literals_blob.out
BL=$(stat -c %s $F/container_c.blob.bin)
echo 'case blob-truncated' >> $G/literals_blob.out
oracle/probe litbuf $F/container_c.litfile.bin $F/container_c.blob.bin $((BL - 1)) >> $G/literals_blob.out
echo 'case litbuf-not-multiple' >> $G/literals_blob.out
oracle/probe litbuf $F/bad_record.bin $F/container_c.blob.bin >> $G/literals_blob.out

# reader error paths over the corrupted containers
: > $G/errors_container.out
for c in c_badmagic c_badver c_short c_badulen c_trunc c_corrupt c_primary c_missing; do
  echo "case $c" >> $G/errors_container.out
  oracle/probe cread $F/$c.yhla >> $G/errors_container.out
done

# symtab: shapes/structs/find, crafted edges, error
: > $G/symtab.out
oracle/probe symtab $F/test_repeat/COMMON0.out >> $G/symtab.out
oracle/probe symtab $F/test_arrinit_types/COMMON0.out C 4 >> $G/symtab.out
oracle/probe symtab $F/test_examplen180/COMMON0.out VEL 3 >> $G/symtab.out
echo 'case crafted' >> $G/symtab.out
oracle/probe symtab $F/symtab_crafted.out >> $G/symtab.out
echo 'case missing-symtab' >> $G/symtab.out
oracle/probe symtab $F/no_such.out >> $G/symtab.out

# srcmap: plain + SRN layout + crafted stmt fields + error
: > $G/srcmap.out
oracle/probe srcmap $F/test_repeat/pass1.rpt 2 >> $G/srcmap.out
oracle/probe srcmap $F/test_examplen180/pass1.rpt 7 >> $G/srcmap.out
oracle/probe srcmap $F/test_repeat_srn.pass1.rpt 2 >> $G/srcmap.out
echo 'case crafted' >> $G/srcmap.out
oracle/probe srcmap $F/pass1_crafted.rpt 1234 >> $G/srcmap.out
echo 'case missing-srcmap' >> $G/srcmap.out
oracle/probe srcmap $F/no_such.rpt >> $G/srcmap.out

# stock reader over the RUST-written container: build the container from a
# scratch copy of the crate, then run the stock probe's cread over it.
if [ "${SKIP_RUST:-0}" != 1 ]; then
  SCR=$(mktemp -d /tmp/h1golden.XXXXXX)
  cp -r . "$SCR/crate" && rm -rf "$SCR/crate/target"
  ( cd "$SCR/crate" && CARGO_TARGET_DIR=$SCR/target cargo build -j2 --example mkcontainer >/dev/null )
  MK=$SCR/target/debug/examples/mkcontainer
  "$MK" $F/container_r.yhla bfnc_char \
      $F/test_bfnc_char/halmat.bin $F/test_bfnc_char/litfile0.bin \
      $F/test_bfnc_char/COMMON0.out.bin.gz $F/test_bfnc_char/COMMON0.out
  "$MK" $F/container_ql.yhla "L$(python3 -c "print('x'*99)")" \
      $F/test_repeat/halmat.bin $F/test_repeat/litfile0.bin \
      $F/test_repeat/COMMON0.out.bin.gz $F/test_repeat/COMMON0.out
  rm -rf "$SCR"
  oracle/probe cread $F/container_r.yhla > $G/container_r_cread.out
  oracle/probe cread $F/container_ql.yhla > $G/container_ql_cread.out
fi

for f in $G/*.out; do echo "$f: $(wc -l < "$f") lines"; done
