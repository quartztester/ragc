#!/usr/bin/env python3
"""Function-surface oracle: call stock ibmHex functions directly, print
their results in the exact Python formatting the CLI uses.

Usage: STOCK=/path/to/ASM101S python3 fnprobe.py FN ARGS...
  tof <x> <scale>       -> %08X %08X   (toFloatIBM)
  rshort <msw> <lsw>    -> %08X        (roundFloatIBMShort, int(...) hex)
  fromf <msw> <lsw>     -> float repr  (fromFloatIBM)
"""
import os
import sys

STOCK = os.environ.get("STOCK", "/home/erik/workspace/agc-tools-virtualagc/ASM101S")
sys.path.insert(0, STOCK)
from ibmHex import toFloatIBM, roundFloatIBMShort, fromFloatIBM  # noqa: E402

fn, args = sys.argv[1], sys.argv[2:]
if fn == "tof":
    msw, lsw = toFloatIBM(args[0], args[1] if len(args) > 1 else 1)
    print("%08X %08X" % (msw, lsw))
elif fn == "rshort":
    print("%08X" % roundFloatIBMShort(int(args[0], 16), int(args[1], 16)))
elif fn == "fromf":
    print(fromFloatIBM(int(args[0], 16), int(args[1], 16)))
else:
    print("unknown fn", fn)
    sys.exit(2)
