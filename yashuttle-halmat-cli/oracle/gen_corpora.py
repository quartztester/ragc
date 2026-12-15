#!/usr/bin/env python3
"""Generate the oracle corpus files (committed; oracle/probe and the Rust
tests read the SAME files, so input counts can never drift).

start_time.txt : parse_start_time inputs (CRLF-free; trailing \n stripped)
unescape.txt   : unescape_c_string inputs
color.txt      : debug_color_by_name inputs
"""
import pathlib

out = pathlib.Path(__file__).resolve().parent / "corpus"
out.mkdir(exist_ok=True)

# ---------------- start_time ----------------
years = ["0001", "1900", "1969", "1970", "1971", "2000", "2024", "2025", "2026", "2100", "9999"]
months = ["0", "1", "2", "7", "12", "13", "-2"]
days = ["0", "1", "28", "29", "30", "31", "32", "60", "-1"]
lines = []
for y in years:
    for mo in months:
        for d in days:
            base = f"{y}-{mo}-{d}"
            lines += [
                base,
                base + " ",
                base + " 12:34:56",
                base + "T12:34:56",
                base + " 25:70:61",
            ]
extras = [
    "0", "12", "-12", "+12", " 12", "12 ", "1e3", "abc", "",
    "-", "+", "-0", "+0", "07", "0x10",
    "99999999999999999999", "-99999999999999999999",
    "9223372036854775808", "-9223372036854775809",
    "9223372036854775807", "-9223372036854775808",
    "2026", "2026-", "2026-1", "1-1-1", "-2026-12-15",
    "2026-12-15 10", "2026-12-15T", "2026-12-15T10", "2026-12-15 10:30",
    "1969-12-31 23:59:59", "1969-12-31 23:59:60", "1970-01-01 00:00:00",
    "2026-02-30", "2024-02-29", "1900-02-29", "2000-02-29", "999999-12-31",
    "2026-12-15 12:34:56extra", "2026-12-15x", "2026 12 15",
    "2026-12-15  10:00:00", "2026-12-15 10 : 00 : 00",
    " +2026-12-15", "2026-+12-+15",
]
lines += extras
# de-duplicate deterministically while preserving order (sweeps count exact)
seen = set()
uniq = [l for l in lines if not (l in seen or seen.add(l))]
(out / "start_time.txt").write_text("\n".join(uniq) + "\n")

# ---------------- unescape ----------------
ex = [chr(c) for c in range(0x21, 0x7F)]
ulines = ["", "plain", "a b", "\\n", "\\t", "\\r", "\\f", "\\v", "\\\\",
          "\\x", "\\0", "\\a", "\\\\n", "\\\\\\\\", "a\\", "\\", "n\\",
          "\\n\\t\\r\\f\\v\\\\", "start\\nmiddle\\nend", "\\\\x41", "\\N",
          "\\F", "\\V", "\\R", "\\T", "\\\\-"]
ulines += ["\\" + c for c in ex]
ulines += [c + "\\n" + c for c in "xyz"]
useen = set()
uu = [l for l in ulines if not (l in useen or useen.add(l))]
(out / "unescape.txt").write_text("\n".join(uu) + "\n")

# ---------------- color ----------------
names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "brown"]
clines = names + [n.upper() for n in names] + ["BlAcK", "YeLLoW", "BrOwN"] + [
    "", "gray", "33", "reddish", "bla", "brownie", "cyan ", " cyan",
    "blackk", "yelow", "brow", "white5",
]
cseen = set()
cu = [l for l in clines if not (l in cseen or cseen.add(l))]
(out / "color.txt").write_text("\n".join(cu) + "\n")

print(f"start_time: {len(uq := uniq)} inputs" if (uq := uniq) else "start_time: 0")
print(f"unescape: {len(uu)} inputs")
print(f"color: {len(cu)} inputs")
