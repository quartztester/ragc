#!/usr/bin/env python3
"""Emit src/opts_help.rs: the stock HELP_TEXT from opts.c as a Rust
concat! of per-line literals, escaped mechanically so the bytes are
identical to what `node dist/gpc.js run --help` printed upstream."""
import json, re

src = open('/home/coder/workspace/virtualagc/yaShuttle/yaGPC2/src/opts.c').read()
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
open('/home/coder/workspace/ragc-sw150-support/yashuttle-support/src/opts_help.rs', 'w').write('\n'.join(out) + '\n')
print(f"opts_help.rs: {len(parts)} line-literals, {sum(len(json.loads(json.dumps(bytes(p,'latin-1').decode('unicode_escape').encode('latin-1').decode('latin-1')))) for p in parts)} chars")
