import os, re, sys
# Stock checkout via YAGPC2_SRC (crate NOTES convention: default ~/workspace/
# virtualagc/yaShuttle/yaGPC2, point at $SCRATCH_ROOT/virtualagc/... copies).
SRC = os.environ.get('YAGPC2_SRC', os.path.expanduser('~/workspace/virtualagc/yaShuttle/yaGPC2'))
src_path = os.path.join(SRC, 'src', 'ebcdic.c')
if not os.path.isfile(src_path):
    sys.exit(f"YAGPC2_SRC={SRC}: no src/ebcdic.c (set YAGPC2_SRC to the stock yaGPC2 checkout)")
src = open(src_path).read()
def ev(tok):
    if tok.startswith("'"):
        inner = tok[1:-1]
        return 39 if inner == "\\'" else ord(inner)
    return int(tok, 0)
TOK = re.compile(r"'(?:\\.|[^'])'|[-\w]+")
def grab(name):
    m = re.search(name + r'\[256\] = \{(.*?)\};', src, re.S)
    body = re.sub(r'/\*.*?\*/', '', m.group(1))
    vals = [ev(t) for t in TOK.findall(body)]
    assert len(vals) == 256, (name, len(vals))
    return vals
e = grab('EBCDIC_TO_ASCII'); a = grab('ASCII_TO_EBCDIC')
def rustify(name, vals, doc):
    rows = [f"    /* {r:02X} */ " + ", ".join(str(v) for v in vals[r*16:(r+1)*16]) + "," for r in range(16)]
    return f"/// {doc}\npub const {name}: [i32; 256] = [\n" + "\n".join(rows) + "\n];"
doc1 = "Indexed by EBCDIC byte (0-255); -1 if unmapped. Verbatim stock table."
doc2 = ("Indexed by ASCII byte (0-255); -1 if unmapped. Quirks pinned: "
        "ASCII '.' -> 0x4B and '|' -> 0x6A (ascending-key last-wins inversion of 0x4A/0x4B and 0x4F/0x6A).")
out = ("""//! EBCDIC <-> ASCII translation tables, ported from gpc/ebcdic.coffee
//! (stock `yaGPC2/src/ebcdic.c`; test/ebcdic_fixtures.h pins both tables
//! entry-for-entry against the coffee-JS originals).

""" + rustify('EBCDIC_TO_ASCII', e, doc1) + "\n\n" + rustify('ASCII_TO_EBCDIC', a, doc2) + """

/// EBCDIC byte -> ASCII byte, or None when unmapped.
pub fn ebcdic_to_ascii(b: u8) -> Option<u8> {
    match EBCDIC_TO_ASCII[b as usize] { -1 => None, v => Some(v as u8) }
}

/// ASCII byte -> EBCDIC byte, or None when unmapped.
pub fn ascii_to_ebcdic(b: u8) -> Option<u8> {
    match ASCII_TO_EBCDIC[b as usize] { -1 => None, v => Some(v as u8) }
}
""")
# Output stays inside the crate owning this script (never an absolute home path).
out_path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'src', 'ebcdic.rs')
open(out_path, 'w').write(out)
assert e[0x4a] == 46 and e[0x4b] == 46 and e[0x4f] == 124 and e[0x6a] == 124
assert a[46] == 0x4b and a[124] == 0x6a and a[65] == 0xC1 and a[48] == 0xF0
print("wrote ebcdic.rs, lines:", out.count('\n'))
