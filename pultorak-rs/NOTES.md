# pultorak-rs — Pultorak-Simulator-1.16 recon + engine port notes (ragc #48 row 12, sw-148)

## Recon verdict: PORT (C++ pulse-level Block-I AGC engine, headless-co runnable)

`agc-tools-virtualagc/yaAGC-Block1-Pultorak/` (a.k.a. Pultorak-Simulator-1.16)
is NOT the Java simulator the tracker guessed: it is a C++ (MSVC-6 era, MFC
`.dsp`/`.dsw`) instruction-accurate Block-I AGC simulator — a 7-chip CPM
EPROM control-pulse matrix drives a 41-register synchronous core through
`genAGCStates()`. The engine translation units (reg/CLK/CPM/SEQ/ADR/ALU/
CRG/PAR/MBF/MEM/CTR/INT/INP/OUT/SCL/TPG + DSKY/KBD front panels) compile
cleanly with plain g++13; only `AGCmain.cpp` carries interactive console/GUI
residue.

Oracle strategy (precedent: ragc-periph/yaobc-rs): build the STOCK engine
TUs as-is, evidence-skip `AGCmain.cpp`, and duplicate its engine loop
(`genAGCStates()` + `loadEPROM()`/`loadMemory()`) verbatim into
`oracle/probe.cpp` with argv-driven event injection. The oracle is therefore
byte-for-byte stock machine logic; only the driver is ours.

## Port

`pultorak-rs` — `#![forbid(unsafe_code)]`, no deps:

* `regs.rs` — the 16-bit `Reg` master/slave model (write → clk → read,
  bus-line `Conv` transposers).
* `machine.rs` — 41-register set in `CLK::registerList[]` slot order, bus
  flags, CP pulse list, CPM EPROM storage.
* `subsystems.rs` — CPM A(EPROM)/B/C pulse matrix, CLK 4-pass dispatch
  (R / ALU / ALU_OR / W), every `execRP_*/execWP_*` body (CRG, ADR, ALU,
  PAR, MBF, MEM, CTR, INT, INP, OUT, SEQ, SCL, TPG, KBD, DSP).
* `eprom.rs` — S-record loaders: 7 CPM chips (negative-logic flip
  `eprom[addr] = ~data & 0xff`, per-byte address advance) + H/L AGC memory
  merge.
* `dump.rs` — the oracle trace format (`D/S/C/B/M` lines) byte-exact.
* `runner.rs` — the `genAGCStates()` loop with front-panel event injection.

## Differential tier (goldens in `tests/golden/`)

g++13 oracle over stock CPM EPROM + agc test-deck fixtures
(`tests/fixtures/`, SHA256SUMS-pinned from `yaAGC-Block1-Pultorak/`):

| golden | scenario |
|---|---|
| `boot_run_s4000.out` | GENRST → PURST=0 @5 → RUN @20, 4000 cycles |
| `keyrupt_s1500.out` | + keypress 034 @900 → KEYRUPT cell + vector |
| `step_s700.out`     | STEP switch toggled mid-RUN @600 |
| `step_wait_s500.out`| no RUN: TP12 → SRLSE → WAIT, STEP @400 (single-step path) |

All four are byte-0-diff vs the stock oracle (1.5 MB+ traces).

## Stock quirks pinned

* CPM-C: TP1 falls through to TP5 (`case TP1:` has no break) — SBWG/EMEM
  pulses ride on TP5 during TP1.
* `CPM.cpp:463` `instruction assert(CLINH1);` is a *variable declaration*
  to g++/MSVC: CLINH1 is never cleared in TP12. Mirrored (and poisoned;
  see below — pinning the quirk is observable).
* `checkEPROM()` iterates `while (inval && mask != 0x100)` without clearing
  `inval` bits; `lowbit` still bumps — replicated bit-for-bit.
* `CPU::TIME` counters use static priority cache in CTR (`pc_*` statics).
* CPM EPROM load is negative logic; S-record sum-check is modulo-256.

## Mutation (poison) results

`~/.hermes/cache/scratch/sw148_poison_pultorak.sh` + retargets —
13 mutants across regs/EPROM/CPM/TPG/CTR/ALU-OR/dispatch:
**12 killed + P09 retarget-pair**: P09a (`ALU_OR_R1C` constant bit-0)
SURVIVED as a provably equivalent mutant under the golden opcode profile —
the fixed agc H/L deck contains no opcode-29 AND-COMPLEMENT, so the R1C arm
never dispatches (sweep argument logged in `logs/sw148_poison.log`);
retargeted to the reachable `ALU_OR_R2000` arm (fires 4× via TC REL):
**KILLED**. P06 ("fix" the CLINH1 quirk by actually asserting it) is killed
by all 4 goldens, proving the quirk-pinning is observable.

## Poison rc contract

Every mutant run exits `rc=101` with the exact `test ... FAILED` list
logged to `~/.hermes/cache/scratch/logs/sw148_poison.log`.
