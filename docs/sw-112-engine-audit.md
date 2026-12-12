# sw-112 engine-semantics audit: issues #19 and #20 (batch 85)

Settles the two oldest open engine issues against **stock yaAGC source**
(`/home/erik/workspace/agc-tools-virtualagc/yaAGC/agc_engine.c`) plus
co-run vectors, not folklore. Base: master `b26e166` (Retread50 + LM131
ropes 0-diff vs stock). **No engine behavior changed** — all three claims
were vindicated; stock cites ragc.

## Method

Synthetic-ROM co-run harness pair, one per engine, sharing the dump
contract `id seq oldZ newZ A L c100 c101 c102 c700 c1370 c1371 c1372
c1373 p4755` (per sw-110/sw-111 oracle facts):

* stock: `sw112_oracle/sw112_probe3.c` (links stock `agc_engine.c` +
  `NullAPI.c`; memory accessed through a cell mapper that mirrors
  `FindMemoryWord` bank layout exactly — `agc_engine.c:705-711`:
  0400-0777 -> `Erasable[1]`, 1000-1377 -> `Erasable[2]`, 1400-1777 ->
  `Erasable[EB-bank]`, fixed offset `& 01777`).
* ragc: `ragc-core/tests/sw112_engine_audit.rs` -> `/tmp/sw112_ragc.txt`.

Result: **108/108 lines, 0 diff** across vectors V1 (TS clamp/skip, both
overflow signs), V2/V3 (TC/overflow), V4 (EXTEND + extended-INDEX chain),
V4b (plain-INDEX fold `+1/-1/+2/+777/-1`, store target shifts), V4c
(folded TS word re-decodes as AD family), V5 (ADSUM/TSCS cascade island
@03610, 7 A-in seeds x 9 retires).

Earlier "8 A-register diffs" in this audit were harness artifacts
(wrong Erasable bank in the stock cell mapper + writing the value into
logical cell 0700 while both engines read the INDEX operand at 01700),
not engine divergence. Both fixed before the verdicts below.

## #19(a) TS clamp + skip arms — ragc RIGHT, stock cites ragc

Stock `case 054/055` (`agc_engine.c:2939-2967`): overflow is latched at
instruction start from pre-op A (`agc_engine.c:2452`). Plain arm stores A
first (so the cell keeps the *pre-clamp* value — this confirms the
sw-101/sw-104 "TS clamp stores old A" quirk against stock), then on
overflow:

```c
c (RegA) = SignExtend (ValueOverflowed (Accumulator));
State->NextZ += AGC_P1;            // agc_engine.c:2963-2964
```

`NextZ += AGC_P1` **is** the skip of the next instruction. The port
author's note "real AGC TS does not skip" is false for stock yaAGC (and
for the hardware: TS overflow-skip is documented AGC behavior).
`ValueOverflowed` (`agc_engine.c:1026-1036`) returns +1 for bits 15..14
== 01 and `AGC_M1` (ones-complement 0177776) for 10 — exactly ragc's
`a & 0xC000` mask table. Vector proof: V1 (054100, A seeds incl.
040000/077777/140000/177777) and V5 (Z-jump 03610 -> 03612 = skip,
dump lines 1502/1503) are 0-diff ragc vs stock.

Follow-up (not part of the claim): stock also has OVSK (`IsA`, skip-only,
A untouched) and TCAA (`IsZ`, `NextZ := A`) TS arms
(`agc_engine.c:2942-2951`). ragc has no arm dispatch; the kaddr<16
register write happens to reproduce the V2 `TS A` dump exactly (1200/1201
0-diff) but is not arm semantics for other register kaddrs. No
rope-reachable TS-to-register word exists; flagged, comment added at
`ts()`.

## #19(b) INDEX folded into the instruction word pre-decode — ragc RIGHT

Stock folds `IndexValue` into the fetched **instruction word**, not the
address:

```c
Instruction = OverflowCorrected (
   AddSP16 (SignExtend (State->IndexValue), SignExtend (*WhereWord)));
                                            // agc_engine.c:2472-2473
```

So a folded word can leave its opcode family and re-decodes as whatever
`Instruction >> 9` lands on (the SPT-tail / "TS word re-decodes as AD"
case is real, and stock does it identically). ragc mirrors this with
`s15_add(self.ir, self.idx_val)` in `calculate_instr_data()`
(`cpu.rs`). Plain-INDEX operand mask: stock `Address10 = Instruction &
MASK10` (`agc_engine.c:2485`, case 050/051 at `:2851-2862`); plain INDEX
words (EO 050/051) keep bits 10-11 clear, so MASK10/MASK12 cannot
diverge for them. Extended INDEX (case 0150-0157, `:2863-2893`) uses
`Address12` and sets `KeepExtraCode` — ragc's `ec_flag` persistence
after INDEX matches (V4 0-diff). V4b proves the fold shifts the store
target identically; V4c proves re-decode-as-AD identically (A = 000012
in both engines for TS-word + idx 004406/004407).

The sw-101/sw-104 pinned "INDEX re-decode quirk" now has stock-source
backing; no quirk-doc correction needed (it was correct, merely
engine-only-proven until now).

## #20 ADSUM double-clamp cascade — ragc RIGHT (not an INDEX issue)

The `sweep16_differential.rs` "ragc corner" (TS clamp arms, following
TS re-clamps, step count shifts) is **stock behavior**: stock's own TS
skip + clamp produces the identical cascade. Dump lines 1500-1506 (all 7
A-in seeds, ROM island @03610 from the sweep16 word list) are 0-diff
ragc vs stock, including the single-skip 8-step rows (1502: A-in 077777,
Z 03610 -> 03612) and the negative-overflow rows 1503-1505. The claim
that it belongs to the INDEX-folding family is wrong — no INDEX word is
in the island; it is the TS skip (above) at two clamp points.

Port disposition: `adsum()` ceiling (`debug_assert!(!sk2, ...)`) — the
PORT MODEL still does not model the second clamp; with this audit's
stock dump as evidence the model gains the skip branches and the cascade
seeds are asserted (see re-pin commit).

## Verdicts

| Claim | Verdict | Evidence |
|---|---|---|
| #19(a) "TS does not skip" | ragc right / folklore wrong | `agc_engine.c:2963-2964`; V1+V5 0-diff |
| #19(b) INDEX fold pre-decode | ragc right | `agc_engine.c:2472-2473`; V4/V4b/V4c 0-diff |
| #20 double-clamp cascade | ragc right, non-INDEX | `agc_engine.c:2939-2967`; V5 lines 1500-1506 0-diff |

Both issues fully settled -> close with this doc + the code cites at
`ragc-core/src/instr/ldst.rs::ts` and `ragc-core/src/cpu.rs::calculate_instr_data`.

Harnesses live at `~/.hermes/cache/scratch/sw112_oracle/` (stock) and
`ragc-core/tests/sw112_engine_audit.rs` (ragc, committed).
