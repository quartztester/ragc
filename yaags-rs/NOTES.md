# yaags-rs — porting NOTES

Rust port of `yaAGS/` (AEA CPU emulator), tracker #47.
Stock baseline: pinned `/home/erik/workspace/agc-tools-virtualagc` @ master
(porting tree per docs/yaags-rs-plan.md). Plan doc = module map + oracle
plan; this file = per-increment done/next ledger.

## Stock .c -> Rust module map

| stock C | Rust | status |
|---|---|---|
| `aea_engine.c` | `src/lib.rs` (`Aea::step`, `Output`, `Input`, `FetchDedaShift`) | DONE (interpreter + I/O + timing chain; debug/backtrace tier deliberately omitted, DebugModeAGS=0) |
| `aea_engine_init.c` loader + reset | `src/lib.rs` (`load_rom_image`, `reset_from_rom`) | DONE (ROM path; `--core` dump path not ported) |
| `aea_engine_init.c` `MakeCoreDumpAGS` | — | defer (increment 2+) |
| `mainAGS.c` | — (test driver mirrors `aea_probe` main) | REPL/CLI deferred |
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

- [x] increment 1 (this): interpreter engine port + loader + golden
  harness + 0-diff co-run + 15 mutation kills. CI: see commit.
- [ ] increment 2 candidates:
  1. Extend window/fixture to wake dormant tiers: hand-edited binsource
     words for MPY/DVP/OUT/DLY/TSQ + a run long enough to cross the
     20 ms signal (CY 20480 ~= 2900 steps), then golden-kill those arms.
  2. Synthetic 1-word decode-table probes (plan doc oracle #2): stock
     trace line per opcode vs Rust — pins the dormant switch arms
     directly, cheaper than growing the sample window.
  3. `MakeCoreDumpAGS` + `--core` core-dump round trip.
  4. CLI binary (`bin/yaags-cli`) with plain-stdin REPL, then
     SocketAPI_AGS co-sim tier.
