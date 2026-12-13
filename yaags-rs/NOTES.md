# yaags-rs — porting NOTES

Rust port of `yaAGS/` (AEA CPU emulator), tracker #47.
Stock baseline: pinned `/home/erik/workspace/agc-tools-virtualagc` @ master
(porting tree per docs/yaags-rs-plan.md). Plan doc = module map + oracle
plan; this file = per-increment done/next ledger.

## Stock .c -> Rust module map

| stock C | Rust | status |
|---|---|---|
| `aea_engine.c` | `src/lib.rs` (`Aea::step`, `Output`, `Input`, `FetchDedaShift`) | DONE (interpreter + I/O + timing chain; debug/backtrace tier deliberately omitted, DebugModeAGS=0) |
| `aea_engine_init.c` loader + reset | `src/lib.rs` (`load_rom_image`, `reset_from_rom`, `apply_core_dump`) | DONE (ROM path + CoreDump apply path, incl. partial-application-on-EOF semantics) |
| `aea_engine_init.c` `MakeCoreDumpAGS` | `src/lib.rs` (`make_core_dump`) | DONE increment 2 (byte-identical dump; stock NUM_IO quirk replicated) |
| `mainAGS.c` | `src/bin/yaags-cli.rs` | DONE increment 2 for the core-path surface: flag parse/banner/usage/init-error map differential vs stock binary; success-path pacing loop = documented deviation (un-paced free-run, `YAAGS_STEPS` test hook) |
| `SocketAPI_AGS.c` | — | increment N+1 (co-sim tier; oracle stubs ChannelInputAGS/OutputAGS as no-ops) |
| `symbol_table.c` / `nbfgets.c` | — | defer (symtab tier) |
| `DebuggerHookAGS.c` / `Backtrace.c` / `ParseSocket.c` | — | defer (debugger tier) |

## Golden oracle (increment 1)

- Probe: `oracle/aea_probe.c` links stock `aea_engine.c` +
  `aea_engine_init.c` **verbatim** (build.sh = exact gcc line) against
  silent deterministic stubs (`rfopen`=fopen, `UnblockSocket`,
  `ChannelInputAGS/OutputAGS`, `DebuggerHookAGS`, `ChannelRoutineGeneric`,
  `DedaBuffer*`). No realtime pacing, no sockets, no wall-clock.
  dsky-rs/oracle pattern.
- Core image: stock `binLEMAP` (standalone `gcc -O0 binLEMAP.c`) on
  `yaLEMAP/SampleCodeAGS.binsource` -> `fixtures/SampleCodeAGS.bin`
  (16384 bytes; binsource sha f32ff790f680924fe7faac142f68effa1f19a1ceaa3930b4306b9e28af55b740,
  bin sha ba6766efb20223f9901ed9f2d61c12ed2f4e3ab5a8f71df550556d26191f462d).
  FORMAT GOTCHA: the file ships 2-byte LE halves but `aea_engine_init`
  reads 4-byte records, so it fills words 0..010000 (PC rule reads word
  06000 = 0 -> PC starts at 00001). Replicated exactly, no fixup.
- Golden: `tests/golden/ags_sample_s205.txt` = probe stdout over 205
  aea_engine() calls = init printfs + interleaved engine printfs + probe
  dump line per step `S %05o PC=%04o A=%06o Q=%06o X=%07o OV=%d H=%d
  CY=%llu ODC=%06o CK=%06o` (CK = fold-sum of erasable 0..04000 & 0777777,
  pins every store). 205 = prologue 0001..0151 + full 99-step program
  cycle (repeat state at step 106 -> 205). Determinism: 2x 200-step runs
  cmp-clean.
- Co-run: `tests/golden_sample.rs` byte-diff of full stream: **0 diff**.

## Executed-opcode census in-window

UNASSIGNED(00,76), CLA, ADD, SUB, STO, STQ, LDQ, TIX, TMI, AXT, LLS, INP
(base-02000 port read + 67us timing); 69/205 executions indexed.
Ported-but-dormant in this window (faithful C ports, NOT golden-killed):
MPY/MPR/MPZ, DVP, CLZ/ADZ/SUZ/MPZ zero variants, COM, ABS, ALS, OUT,
DLY/Halt tier, 20 ms signal -> TEST-MODE-FAILURE, TSQ, TRA/TOV, PC=06000
reset rule, "unknown output register" print.

## Mutation kills (increment 1)

15 kills on `co_run_matches_stock_golden_205_steps`: CLA, ADD, SUB, STO,
STQ, LDQ, TIX, TMI, AXT, LLS, UNASSIGNED-printf, loader ^1, timing-table,
PC-rule-live-side, INP-67us-timing.
Documented unkillable-in-window (dormant/masked, do not chase):
20ms-signal output arm (CY max 1321 < 20480), Halt 10us arm (no DLY
executed), PC=06000 arm (word 06000 = 0), INP port-value ^1 (OR-saturates
to 0777777, masked no-op).

## Done / next

- [x] increment 1: interpreter engine port + loader + golden
  harness + 0-diff co-run + 15 mutation kills.
- [x] increment 2 (batch 105, this):
  - Wake fixture `fixtures/wake.bin` (12292 B, sha256
    cd5dc441c3ba5ce7745cef5a04360c2e13fa4c65dc6ac425e671e17b04701b2c;
    generator `fixtures/gen_wake_fixture.py`, 4-byte native records,
    06001 words — same `load_rom_image` path, 010000-word limit
    respected). 1408-step golden `tests/golden/ags_wake_s1408.txt`
    co-run 0-diff (`tests/golden_wake.rs`).
  - Arms newly exercised + killed: PC=06000 reset branch (TSQ word at
    06000), 20 ms TEST MODE FAILURE (step 01167, ODC bit cleared),
    10 us halt arm, 20 ms HALT-CLEAR sub-arm (DLY target is
    `STO 00121` so the mid-step un-halt is observable: CK +0400000 at
    step 02402), plus dormant opcodes MPY/MPR/MPZ, DVP both executed
    branches (surviving-quotient + NEGATIVE-divisor-zero saturate —
    the positive-saturate sub-branch and the i==-j wacky branch stay
    dormant), TOV taken+not-taken, TMI taken, TRA, TSQ, COM, ABS,
    CLZ, ADZ, SUZ, LRS, ALS, unknown-INP/OUT prints, DLY.
    22 wake-window kills. Two equivalent-mutant notes: `halt=2`
    mid-signal and OR-bit-0 of the TSQ TRA word are UNOBSERVABLE
    (masked); kill anchors must be the signal `return`/the CK-visible
    STO — and the old fixture shape (DLY self-loop target) made the
    halt-clear arm behaviorally invisible, fixed by the STO target.
  - `MakeCoreDumpAGS` + CoreDump apply (`tests/coredump_diff.rs`):
    dump bytes byte-identical vs stock probe at step 1408; reload
    parity incl. the STOCK ROUND-TRIP BUG — dump's era section loop
    bound is NUM_IO(17) not 04000, so aea_engine_init returns 5 with
    partial application; both engines pinned. Hand-made
    `fixtures/good.dump` (full 04000 era + wide %llo CycleCounter)
    pins the success path. 4 kills.
  - CLI (`src/bin/yaags-cli.rs`, `tests/cli_diff.rs`): 11-case
    goldens `tests/golden/cli/` from stock yaAGS build
    (-DNVER='"sw132-cli"', banner line normalized). Flag surface:
    --help /? --core= --debug --debug-deda --symtab=, unknown-opt,
    usage-exit-1 paths, rfopen fallback quirk (`--core=` →
    fopen("/")+ftell(-1) → "must size a multiple of 4"). 4 kills.
    Stock has NO --opcode-trace/nonrealtime flags; --core= is the ROM
    image (CoreDump param never fed by stock mainAGS).
- [ ] increment 3 (remainder of this module):
  1. SocketAPI_AGS co-sim tier (ChannelInputAGS/OutputAGS, DEDA
     parse, client-server protocol vs stock binary on scripted
     input) — the big remaining block.
  2. DebuggerHookAGS REPL + symbol_table/nbfgets tiers (--debug,
     --symtab behavior behind the accepted flags).
  3. yaDEDA-2 terminal pairing = out of scope for yaags-rs (separate
     museum-tier program per #47 policy; co-sim #1 covers the API).
  Module "done" = 1 + 2; increments 1-2 already cover engine+loader+
  dump+CLI-core differentially.
