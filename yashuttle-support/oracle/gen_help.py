#!/usr/bin/env python3
"""Emit src/opts_help.rs: the stock HELP_TEXT from opts.c as a Rust
concat! of per-line literals, escaped mechanically so the bytes are
identical to what `node dist/gpc.js run --help` printed upstream."""
import json, os, re, sys

# Stock checkout via YAGPC2_SRC (crate NOTES convention: default ~/workspace/
# virtualagc/yaShuttle/yaGPC2, point at $SCRATCH_ROOT/virtualagc/... copies).
SRC = os.environ.get('YAGPC2_SRC', os.path.expanduser('~/workspace/virtualagc/yaShuttle/yaGPC2'))
src_path = os.path.join(SRC, 'src', 'opts.c')
if not os.path.isfile(src_path):
    sys.exit(f"YAGPC2_SRC={SRC}: no src/opts.c (set YAGPC2_SRC to the stock yaGPC2 checkout)")
src = open(src_path).read()
m = re.search(r'static const char \*HELP_TEXT =\n(.*?);\n', src, re.S)
body = m.group(1)
# C string literals, one per source line; concatenation is the semantics.
parts = re.findall(r'"((?:[^"\\]|\\.)*)"', body)
out = ["// Captured verbatim from `node dist/gpc.js run --help` so `yaGPC2",
       "// --help` matches byte-for-byte; mechanically extracted from stock",
       "// opts.c by oracle/gen_help.py (do not hand-edit).",
       "pub const HELP_TEXT: &str = concat!(", ""]
for p in parts:
    # decode C escapes to the exact bytes, then re-emit as Rust literals
    raw = bytes(p, 'latin-1').decode('unicode_escape').encode('latin-1')
    out.append("    " + json.dumps(raw.decode('latin-1')) + ",")
out.append(");")
# Output stays inside the crate owning this script (never an absolute home path).
out_path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'src', 'opts_help.rs')
open(out_path, 'w').write('\n'.join(out) + '\n')
print(f"opts_help.rs: {len(parts)} line-literals, {sum(len(json.loads(json.dumps(bytes(p,'latin-1').decode('unicode_escape').encode('latin-1').decode('latin-1')))) for p in parts)} chars")
