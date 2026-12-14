#!/usr/bin/env python3
"""Harvest the stock test-fixture headers (copied into oracle/stock/) into
tests/fixtures/inputs/*.txt for oracle/run_goldens.sh:

  strfmt_fixtures.h    -> inputs/strfmt.txt   (L|R|H <TAB> fields)
  packedbits_fixtures.h-> inputs/pb.txt       (one descriptor per line)
  ebcdic_fixtures.h    -> inputs/ebcdic_ref.txt (512 lines "E AA n"/"A AA n",
                          the coffee-JS-derived reference — cross-checked
                          against the stock-oracle golden by a Rust test)

Inputs must be TAB/line safe; this asserts it, failing loudly rather than
silently corrupting the golden corpus. Re-run after updating the headers:
  python3 oracle/harvest_inputs.py <path-to-stock-test-dir>
(headers are then re-copied into oracle/stock/).
"""
import re, sys, pathlib

here = pathlib.Path(__file__).resolve().parent
out = here.parent / "tests" / "fixtures" / "inputs"
out.mkdir(parents=True, exist_ok=True)

def check(s: str, what: str):
    assert "\t" not in s and "\n" not in s and "\x00" not in s, f"{what}: unsafe input {s!r}"

# ---- strfmt_fixtures.h ----
hdr = (here / "stock" / "strfmt_fixtures.h").read_text()
lines = []
def cstr_unescape(raw: str) -> str:
    # fixtures are plain ASCII; only escapes seen upstream are none at all
    assert "\\" not in raw, f"unexpected C escape in fixture: {raw!r}"
    return raw
for arr, tag in (("LPAD_FIXTURES", "L"), ("RPAD_FIXTURES", "R")):
    body = re.search(arr + r"\[\d+\] = \{(.*?)\n\};", hdr, re.S).group(1)
    for m in re.finditer(r'\{\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",\s*(-?\d+),', body):
        s, pad, ln = (m.group(1), m.group(2), m.group(3))
        check(cstr_unescape(s), "lpad/rpad s"); check(cstr_unescape(pad), "lpad/rpad pad")
        lines.append(f"{tag}\t{s}\t{pad}\t{ln}")
body = re.search(r"HEX_FIXTURES\[\d+\] = \{(.*?)\n\};", hdr, re.S).group(1)
for m in re.finditer(r'\{\s*(-?\d+)LL,\s*(-?\d+),', body):
    lines.append(f"H\t{m.group(1)}\tx\t{m.group(2)}")  # 'x' unused pad slot
(out / "strfmt.txt").write_text("\n".join(lines) + "\n")
print(f"strfmt.txt: {len(lines)}")

# ---- packedbits_fixtures.h ----
hdr = (here / "stock" / "packedbits_fixtures.h").read_text()
body = re.search(r"PB_FIXTURES\[\d+\] = \{(.*?)\n\};", hdr, re.S).group(1)
descs = re.findall(r'\{\s*"([^"]+)",', body)
for d in descs:
    check(d, "pb descriptor")
(out / "pb.txt").write_text("\n".join(descs) + "\n")
print(f"pb.txt: {len(descs)}")

# ---- ebcdic_fixtures.h ----
hdr = (here / "stock" / "ebcdic_fixtures.h").read_text()
def grab(name):
    body = re.search(name + r"\[256\] = \{(.*?)\};", hdr, re.S).group(1)
    vals = [int(v, 0) for v in re.findall(r"-?\d+", body)]
    assert len(vals) == 256, name
    return vals
e = grab("REF_EBCDIC_TO_ASCII"); a = grab("REF_ASCII_TO_EBCDIC")
lines = [f"E {i:02X} {e[i]}" for i in range(256)] + [f"A {i:02X} {a[i]}" for i in range(256)]
(out / "ebcdic_ref.txt").write_text("\n".join(lines) + "\n")
print(f"ebcdic_ref.txt: {len(lines)}")
