#!/usr/bin/env python3
"""Generate wake.bin: a synthetic AEA micro-program that wakes every
dormant engine arm left unexercised by SampleCodeAGS (batch 105
increment-2 mission): the PC=06000 reset rule, the 20 ms test-mode-
failure output, the 10 us halt arm, and the halt-clearing 20 ms
sub-arm — plus straight-line coverage of the dormant opcode families
(MPY/MPR/MPZ, DVP both arms, TOV taken+not-taken, TMI taken, TRA, TSQ,
COM, ABS, CLZ, ADZ, SUZ, LRS, ALS, unknown-INP/OUT prints, DLY).

Words are 4-byte little-endian records — the NATIVE format the stock
aea_engine_init loader reads (In[0]+In[1]<<8+In[2]<<16, & 0777777).
The SampleCodeAGS 2-byte-half quirk is a property of that file, not of
the loader; this fixture loads through the same load_rom_image() path
and respects the 010000-word limit (file is 06001 words).

Word encoding: (opcode<<12) | (index?010000:0) | addr — opcode field is
(word>>12)&076 (even values), per aea_engine.c.

Layout (all octal):
  06000  TSQ 00001   init PC-rule takes the 06000 branch (opcode 072)
  00001-00031 straight-line arm-wakers (constants in cells 00100-00120)
  00032-00040 loop: ADD CNT/STO/TMI exit/3x MPR-one(70us)/TRA  (250 us)
  00050  INP 04000   unknown input register print
  00051  OUT 06040   unknown output register print
  00052  DLY 00053   enter halt
  00053  DLY 00053   re-halt target after the 20 ms halt-clear

CNT cell (00117) is tuned so the loop exits into DLY with CycleCounter
just below 40960: the 10 us halt steps then cross the 20 ms boundary,
clearing halt (delta/10 steps) instead of emitting test-failure, and
the DLY at 00053 re-halts before the window ends.
"""
import struct, sys

OUT = sys.argv[1] if len(sys.argv) > 1 else "wake.bin"

# opcodes (even field values per aea_engine.c switch)
TSQ, CLA, STO, ADD, MPY, MPR, MPZ, DVP = 0o72, 0o20, 0o10, 0o22, 0o06, 0o26, 0o36, 0o04
TOV, TMI, TRA, DLY, CLZ, ADZ, SUZ, LRS, ALS, INP, OUTOP, COM, ABS = (
    0o44, 0o46, 0o40, 0o70, 0o30, 0o32, 0o34, 0o54, 0o56, 0o64, 0o66, 0o60, 0o62)

def w(op, addr):
    return (op << 12) | addr

ITERS = 153          # 260 us/iter -> ~40400 us at loop exit (tuned)
CNT_INIT = 0o400000 - ITERS

mem = {}
cells = {0o100: 0o5, 0o102: 0o5, 0o103: 0o5, 0o104: 0o6, 0o105: 0o5,
         0o106: 0o0, 0o107: 0o400010, 0o110: 0o1, 0o111: 0o2, 0o112: 0o7,
         0o113: 0o3, 0o114: 0o21, 0o115: 0o1, 0o117: CNT_INIT}
for k, v in cells.items():
    mem[k] = v

code = {
    0o6000: w(TSQ, 0o00001),
    0o00001: w(CLA, 0o100),
    0o00002: w(STO, 0o120),
    0o00003: w(CLA, 0o102),
    0o00004: w(MPY, 0o100),
    0o00005: w(MPR, 0o100),
    0o00006: w(MPZ, 0o103),
    0o00007: w(CLA, 0o104),
    0o00010: w(DVP, 0o105),   # surviving branch
    0o00011: w(DVP, 0o106),   # divisor zero -> saturate arm, OV=1
    0o00012: w(TOV, 0o00015), # taken (OV set)
    0o00013: w(COM, 0),       # skipped by TOV
    0o00014: w(ABS, 0),       # skipped by TOV
    0o00015: w(COM, 0),
    0o00016: w(CLA, 0o107),   # A negative
    0o00017: w(ABS, 0),       # real negate path
    0o00020: w(CLA, 0o110),
    0o00021: w(ADZ, 0o110),
    0o00022: w(ADZ, 0o110),
    0o00023: w(CLA, 0o111),
    0o00024: w(SUZ, 0o111),
    0o00025: w(CLZ, 0o112),
    0o00026: w(CLA, 0o114),
    0o00027: w(LRS, 0o00002),
    0o00030: w(ALS, 0o00004),
    0o00031: w(CLA, 0o117),   # first load (loop reloads at 00032)
    0o00032: w(CLA, 0o117),   # loop head
    0o00033: w(ADD, 0o115),
    0o00034: w(STO, 0o117),
    0o00035: w(TMI, 0o00050),
    0o00036: w(MPR, 0o115),
    0o00037: w(MPR, 0o115),
    0o00040: w(MPR, 0o115),
    0o00041: w(TRA, 0o00032),
    0o00050: w(INP, 0o4000),   # unknown input reg
    0o00051: w(OUTOP, 0o6040), # unknown output reg
    0o00052: w(DLY, 0o00053),  # enter halt
    0o00053: w(STO, 0o121),    # executes ONLY via the 20ms halt-clear
    0o00054: w(DLY, 0o00054),  # re-halt till end of window
}
mem.update(code)

n = 0o6001
assert n <= 0o10000, "loader word limit"
with open(OUT, "wb") as f:
    for i in range(n):
        f.write(struct.pack("<I", mem.get(i, 0) & 0xFFFFFF))
print(f"words={oct(n)} bytes={n*4} CNT_INIT={oct(CNT_INIT)}")
