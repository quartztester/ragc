#!/usr/bin/env python3
"""Materialise the hand-authored JSON corpus docs into
tests/fixtures/json/NNN-name.json (committed; regenerate only to edit).
Covers the stock json.c quirk surface: escapes, CESU-8 lone surrogates,
surrogate pairs, lax numbers, trailing-garbage tolerance, NUL truncation,
failures. Real -lnk101.json linker files are copied separately from the
stock tree."""
import pathlib, shutil, os

D = pathlib.Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "json"
D.mkdir(parents=True, exist_ok=True)

DOCS = {
 "001-simple.json":        b'{"a":1,"b":[true,false,null],"c":"str"}',
 "002-escapes.json":       rb'{"esc":"q:\" sl:\/ A:\u0041 pair:\uD83D\uDE00 two:\u00E9"}',
 "003-lone-surrogate.json":b'{"s":"\\uD800X"}',
 "004-high-nonlo.json":    b'{"s":"\\uD800\\u00FF"}',
 "005-bad-escape.json":    b'{"bad":"\\q"}',
 "006-trailing.json":      b'{"ok":1} garbage here',
 "007-trailing-string.json":b'"abc"junk',
 "008-numbers.json":       b'{"a":1,"b":-2.5,"c":1e3,"d":1E+2,"e":3e-2,"f":1e,"g":1e-,"h":0x10,"i":-.5}',
 "009-dotfail.json":       b'{.5}',
 "010-empty.json":         b'',
 "011-undermin.json":      b'{"a": }',
 "012-dupekeys.json":      b'{"k":1,"k":2}',
 "013-null.json":          b'null',
 "014-bool.json":          b'true',
 "015-num.json":           b'-42.5',
 "016-arr-trailcomma.json":b'[1,2,3,]',
 "017-nested.json":        b'{"a":{"b":[[1,2],{"c":null}]}}',
 "018-trueish.json":       b'truexy',
 "020-obj-empty.json":     b'{}',
 "021-arr-empty.json":     b'[]',
 "022-ws.json":            b'{\n\t"a" : [ 1 ,\t2 ]\r\n}',
 "023-nulbyte.json":       b'{"s":"ab"}\x00{"t":1}',
 "024-badhex.json":        b'{"s":"\\uZZZZ"}',
 "025-shortunicode.json":  b'{"s":"\\u12"}',
 "026-str-bytes.json":     '{"k":"héllo"}'.encode('utf-8'),
 "027-keyescape.json":     b'{"a\\u0041\\"b":true}',
 "028-negzero.json":       b'{"x":-0}',
 "029-bigexp.json":        b'{"x":1e400}',
 "030-unterm-string.json": b'{"s":"abc',
 "031-slash-esc.json":     b'"a\\/b"',
}
for name, data in DOCS.items():
    (D / name).write_bytes(data)
print(f"json corpus: {len(DOCS)} docs")

# strcasecmp pairs: raw bytes, TAB-delimited, one pair per line.
pairs = [
    (b"ABC", b"abc"), (b"AbCd", b"abcd"), (b"a", b"A"), (b"Z", b"["),
    (b"", b""), (b"a", b"ab"), (b"ab", b"a"), (b"abc", b"ABC"),
    (b"\xc1", b"\xe1"), (b"\xc1bc", b"\xe1bc"), (b"\xc1bc", b"\xc1bc"),
    (b"Zz", b"zz"), (b"solo", None), (b"\xff", b"\x7f"), (b"~", b"{"),
]
out = pathlib.Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "inputs" / "strcasecmp_pairs.txt"
out.parent.mkdir(parents=True, exist_ok=True)
out.write_bytes(b"".join(a + b"\t" + (b if b is not None else b"") + b"\n" if b is not None else a + b"\n" for a, b in pairs))
print(f"strcasecmp_pairs.txt: {len(pairs)}")
