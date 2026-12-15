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

## Mutation (poison) results — REAL evidence (fix/pultorak-poison)

Master's `oracle/poison.sh` was BROKEN-BY-CONSTRUCTION: every line was
prefixed `cd "$(dirname "$0")/../.." || exit 9`, putting every statement
right of `||` — 57 no-op cds, zero mutants executed, exit 0. The 13-mutant
table below it (and the "12 killed + P09 retarget" claim) had NEVER run;
the pre-fix poison-verified status was not real. The harness was rebuilt
as `oracle/poison.py` on the house python template (per-mutant mkdtemp
CARGO_TARGET_DIR, whole-table anchor pre-flight count==1, baseline gate,
per-mutant wall-timeout with killpg, unique log
`logs/sw148_poison_pultorak.log`) with silent-zero guards: empty mutant
table, a name filter matching zero mutants, and a red baseline all exit
nonzero; any survivor outside `EXPECTED_EQUIV` exits nonzero.

First real matrix, 18 mutants (regs bit-field/transpose core, CP pulse
list, TPG state machine, CPM A/B/C matrix incl. the two pinned stock
quirks, dispatch constants, S-record loaders): **17 KILLED (rc=101),
1 proven equivalent, exit 0** — committed in
`logs/sw148_poison_pultorak.log`.

Killed set: p01/p02 (read_field/write_field bit-numbering off-by-one),
p04/p05 (CP slot-0 insert/clear), p06/p07 (TPG SRLSE/WAIT), p08 (stock
TP1→TP5 fall-through removed — quirk pinning observable), p09 (stock
CLINH1 declaration-quirk "fixed" — quirk pinning observable, as before
but NOW actually run), p10–p12 (EPROM negative-logic flip, per-byte
address advance, H/L merge byte order), p13 (WSQ opcode extract), p14
(ALU_OR R2000 constant), p15 (WP→G15 parity gate), p16 (SBWG parity
into G15), p17 (keypress RUPT vector), p18 (F10 priority-cell poke).

Proven equivalent (in `EXPECTED_EQUIV`, so the sweep stays green while a
future deck that exercises them would flip them to a real KILL):
`p03_writeshift_d0_forces_zero` (and its predecessor variant
`writeshift_bx_clears_master`, removed from the table after retarget
attempt). Empirical: both mutant runs reproduce all four goldens
byte-for-byte. Mechanism (instrumented probe over the full corpus,
2026-12-15): write_shift is NEVER called with a D0-designated input line
carrying a 1 (the only D0 user, CONV_WLP, only ever loads sign-zero
addresses), and BX-position nonzero master bits occur ONLY in CONV_WP
writes, where `wp_wp`/`wp_wpx` unconditionally re-poke the kept bit 16
(G15 or 0) immediately after the transpose — so neither force-zero nor
keep-current can change machine state on this corpus. Closing the fixture
gap (a deck that WLP-loads a sign-set word) would make them killable;
recorded here as the corpus limitation, not a port defect.

Note: the old table's R1C-arm mutant stays out of the new table: under
the agc test-deck opcode profile (TC/CCS/INDEX/XCH/TS/AD/MASK) the R1C
ALU_OR arm never dispatches (unreachable, not merely equivalent), so the
reachable R2000 arm (fires every PWRON) is poisoned instead (p14).

## Poison rc contract

`oracle/poison.py` exits 0 only if every mutant (except EXPECTED_EQUIV)
turns the suite red (rc=101); zero-selection filters, red baselines and
unexpected survivors exit nonzero. Log lines `[NAME] rc=N`, terminated
by `DONE`.

## Co-run divergence triage (2026-12-15, b6eab01 / fix/pultorak-triage)

Report under triage: a post-harness-P0 co-run probe claimed 3/4 FAIL
(`co_run_boot_run`, `co_run_keyrupt`, `co_run_step` failing,
`co_run_idle` passing) with a "BXMASTER-HIT" trace.

**Verdict: all three are PROBE ARTIFACTS — no real divergence, no test
fix needed.** Evidence, at the probe's stated code point:

1. b6eab01 (queue9 tip; `fix/pultorak-poison` tip 3960445 is its
   ancestor with an IDENTICAL pultorak-rs tree) is green: fresh clone,
   own CARGO_TARGET_DIR, `cargo test -j2 --release`, RUST_TEST_THREADS=1
   → co_run 4/4 ok. The q9 gate log at the same SHA
   (`q9gate-b6eab01.log:6309-6312`) independently shows the same 4/4.
2. `co_run_idle` exists in NO ref (`git log --all -S co_run_idle`
   empty); the 4th test is `co_run_step_wait` — also green. The probe
   did not describe this tree.
3. No divergence, any deck: rebuilt the stock oracle from the stock
   `Pultorak-Simulator-1.16` TUs (`oracle/build.sh`) and regenerated
   all four scenarios — traces are byte-0-diff vs the committed
   goldens (sha256 boot_run d86ab9f0…, keyrupt 9fbfd5fc…, step
   c14e1e0e…, step_wait 206da80a…, regenerated == committed).
4. The "BXMASTER" string lives ONLY in the fleet one-shot script
   `pultorak-probe.py` (header: "NOT committed"), which INJECTS
   `panic!("BXMASTER-OTHER")`/`D0INPUT-HIT` into `regs.rs` and targets
   the old-root scratch tree `/tmp/opencode/workspace/fleet/pultfix`
   (never pushed, now GC'd). Injecting that exact block into regs.rs at
   b6eab01: zero hits, co_run still 4/4 green — the probe could not
   have produced the reported failures from this code.
5. Even the retired `writeshift_bx_clears_master` mutant re-run at
   b6eab01 reproduces all four goldens byte-for-byte (confirms the
   equivalent-on-corpus claim above), so no mutant run yields the
   reported 3-fail/1-pass signature either.

Mechanism check (stock-line evidence for the BX/D0 path the probe
doubted): Rust `regs.rs:83-107` `write_shift` is a line-by-line port of
stock `reg.cpp:28-58` (`yaAGC-Block1-Pultorak`): BX keeps the master
bit (`reg.cpp:37-38`, continue before the output-bit clear), D0 forces
zero (`reg.cpp:44-45`). The BX-first transpose the probe special-cases
as `CONV_WP` (`machine.rs:216`) also appears verbatim in stock
`MBF.cpp:25` and `PAR.cpp:23`; the probe's by-value array comparison
treats them as CONV_WP-equivalent, matching Rust. Nothing diverges.

Per-test: `co_run_boot_run`, `co_run_keyrupt`, `co_run_step` = probe
artifact (unreproducible at the stated SHA; engine byte-identical to
stock oracle on each deck). `co_run_idle` = phantom test name.
`co_run_step_wait` = green, byte-identical to stock.

Standing lesson: probe results are only evidence if produced from a
pushed ref — the pultfix tree's state is now unverifiable; re-run any
suspected failure from origin before opening a porting ticket.

