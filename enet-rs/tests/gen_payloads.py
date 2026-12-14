#!/usr/bin/env python3
"""Generate deterministic payload files for enet-rs goldens (committed)."""
import os, pathlib
d = pathlib.Path(__file__).resolve().parent / "golden" / "payloads"
d.mkdir(parents=True, exist_ok=True)

def w(name, data):
    (d / name).write_bytes(data)

w("p_empty.bin", b"")
w("p_hello.bin", b"hello world")
w("p_zeros2000.bin", bytes(2000))
w("p_text315.bin", (b"the quick brown fox " * 15))
w("p_text5000.bin", (b"the quick brown fox " * 300)[:5000])

x = 1
out = bytearray()
for _ in range(4200):
    x = (x * 1103515245 + 12345) & 0xFFFFFFFF
    out.append((x >> 16) & 0xFF)
w("p_lcg4200.bin", bytes(out))

w("p_ascii512.bin", (bytes(range(32, 127)) * 8)[:512])
w("p_binary256.bin", bytes(range(256)))
print("payloads written to", d)
