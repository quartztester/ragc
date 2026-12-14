# yaagcb1-rs — porting NOTES (tracker #48 row 3, batch sw-142)

Rust port of the **Block 1** AGC engine `yaAGCb1/` (different CPU from
the Block 2 crates). Stock baseline: pinned
`/home/erik/workspace/agc-tools-virtualagc` HEAD, engine sources under
`yaAGCb1/`. Oracle rebuild: `oracle/build.sh` (STOCK env override,
output `oracle/bin/b1_probe`, never /tmp).

## Stock .c -> Rust module map

| stock C | Rust | status |
|---|---|---|
| `executeOneInstruction.c` | `src/lib.rs` (`Block1::execute_one_instruction` + `writeToErasableOrRegister`/`implementationError`/`incrementZ`/`edit`/`incTimerCheckOverflow`) | DONE (fetch w/ INDEX add, retry-on-interrupt, resumeFromInterrupt chain, full 16-arm opcode decode, TIME1-4/downlink block; statics `numMCT/lastINDEX/lastZ/nextTimerIncrement` became locals/fields) |
| `loadYul.c` | `Block1::load_yul` | DONE (bin word format + erasable/fixed init, `defaultErasable` seed) |
| `loadPads.c` | `Block1::load_pads` | DONE (incl. stock printf lines + `sscanf %o` edge semantics) |
| `fromYaAGC.c` (SignExtend/AddSP16/agc2cpu/cpu2agc2/OverflowCorrected/DecentToSp used by engine; SpToDecent/AbsSP unused by Block-1 TUs) | `src/lib.rs` fn set | DONE for the reachable subset |
| `main.c` | test driver `tests/co_run.rs::run` | ported surface: flag parsing equivalents (--go/--pads/--uninit/--steps/--keys/--until) + `defaultErasable`/`loggingOn` symbols; console/pacing loop document-skipped |
| `SocketAPI.c`, `ChannelInput/Output` | `Block1::write_to_erasable_or_register` CH-print hook; probe stub | SKIPPED (comms tier — structural only, per plan; OUT0-4 delivery is the only engine-visible effect) |
| `logAGC.c` + `bufferTheListing.c` + `listingAddresses` | — | SKIPPED (debug log/listing tier; probe never logs) |
| `processConsoleDebuggingCommand.c`, `nbfgets.c`, breakpoint/watch tables | — | SKIPPED (debug console; `numBreaksOrWatches==0` path is what both engines run) |
| `timekeeping.c` + countMCT pacing in main.c | — | SKIPPED (wall-clock pacing; engine is un-paced, countMCT still exact) |

## Block I facts verified from stock source (not assumed)

- Word: 15 bits stored in `uint16_t`; erasable writes mask `&077777`
  (cells <04 keep the UC pattern bits), BANK write `&076000`.
  Registers are erasable cells 0-056 (`regA..ctrTRKRR`).
- Memory: flat 0o41*0o2000 allocated, `MEMORY_SIZE=0o72000`;
  `flatten(bank,off) = (bank==0)?off:(bank + (off&01777))` — BANK
  holds a flat-base token (e.g. WHERE2=02127), not a bank number.
- Opcode decode: 3-bit opcode (bits 12-14) + extracode (bit 15):
  TC(000), CCS(010), INDEX(020), XCH/CAF(030), CS(040), TS(050),
  AD(060), MASK(070), +EC: MP(010), DV(020), SU(030); CS/TS/AD/MASK
  and TC ignore EC. Final "Unimplemented opcode" arm is unreachable
  (all 16 combinations decode).
- Interrupts: gate = `!INHINT && !INTERRUPTED && A not overflowed &&
  !extracode`; priority T3(02000) > ERRUPT IN2&077600(02004) >
  DSRUPT(02010) > KEYRUPT IN0&040(02014) > UPRUPT(02020) >
  DOWNRUPT(02024); `+3 MCT`, retry-refetch at vector. ERRUPT does
  NOT clear IN2 (storm per instruction while set — exercised).
- `implementationError` = pause request + banner + roll back
  Z:=lastZ, INDEX:=lastINDEX, numMCT=0. Reachable arms: CCS-fixed,
  TS-fixed, RESUME-without-RUPT (RESUME arm then still falls through
  to the resume path with garbage rupt regs; BRUPT=0 executes as
  TC 0). CCS/TS with fixed operands are rejected by yaYUL itself, so
  those decks are pad-injected.
- `loadYul` bin format: big-endian 2-byte words, MSB-aligned,
  `data=(b0<<7)|(b1>>1)`, loaded flat from 02000 up to MEMORY_SIZE;
  erasable 060-01777 := `defaultErasable` (--zero/--uninit=0166666),
  fixed area := 0100000.
- Timers: `nextTimerIncrement` static starts 1280; each firing adds
  2560; TIME1/3/4 +1 per firing, TIME2 on TIME1 overflow at 040000
  (u16 wrap); each `incTimer` itself `countMCT += 1`; downlinkReady
  when `TIME1%4==0 && !(OUT1&01000)` (drives DOWNRUPT in goldens).

## ROMs + goldens (tests/co_run.rs, all byte-0-diff)

ROMs assembled with **stock** `yaYUL --block1` (see oracle/build.sh
header for exact commands; fixtures/SHA256SUMS pins bytes):

| golden | ROM + knobs | coverage |
|---|---|---|
| `test_s100.out` | stock `yaAGCb1/test.agc.bin`, 100 steps | CCS x14 (CYR edit path), TS with +/- overflow, AD +/- overflow (OVCTR). NOTE the file's later "EXTEND/DV" block does NOT execute DV: yaYUL block1 encodes `EXTEND` as INDEX 25777 and `DV` as 52xxx (TS+fixed, bit-15 EC clear) — see assembler gap below. |
| `deck_erupt_s120.out` | deck.bin + erupt.pad | ERRUPT storm: IN2 fail bit, vector stub, RESUME loop every step |
| `deck_dsrupt_s5000.out` | deck.bin + dsrupt.pad | timer-driven DOWNRUPT (02024) arm: downlinkReady when TIME1 first hits 4, stub TC 0 attractor, INTERRUPTED-stuck state; OUT1 mask keeps DOWNRUPT (not DL storm re-trigger) dominant. True DSRUPT = TIME4 overflow = ~34M steps, unarmed. |
| `deck_dv_s40.out` | deck.bin + dv.pad | REAL DV words (12xxx) code-patched: quotient+remainder /3, /3, quotient fast-path /1 loop |
| `deck_keyrupt_s50.out` | deck.bin + keyrupt.pad | KEYRUPT one-shot: pad sets IN0 (cell 04!) bit 040, vector stub, IN0 clear, `KEYRUPT` printf, RESUME replay |
| `halt_ccs_s8.out` | ccsfix.bin + ccsfix.pad | implementationError: CCS-fixed rollback loop |
| `halt_ts_s8.out` | haltts.bin | implementationError: TS-fixed |
| `halt_rnaked_s12.out` | rnaked.bin | implementationError: RESUME without RUPT + BRUPT=0 fallthrough |
| `validation_s32000.out` | **Validation-Block1.bin** `--keys`, 32000 steps | full stock Block-1 validation suite boot: init, ERRORDSP DSKY display (CH0-CH4 lines), first 2 PRONWAIT checkpoint cycles via deterministic virtual ENTER key (press at Z=06046, release at Z=06050 — probe+Rust share the state machine), instruction tests, timer/DOWNRUPT interleaving; 6.8 MB byte-exact stream |
| `validation_uninit_s2000.out` | Validation-Block1.bin `--uninit`, 2000 steps | `defaultErasable=0166666` seed variant (different fold/state path) |
| `validation_deep_endpoint_gate` | run to 6th PRONWAIT park (step 0o143557) | endpoint registers + MCT=77168 + CK/EK folds vs stock probe line |

Determinism: every probe capture run twice, `cmp` clean (no wall-clock,
no sockets; `countMCT` drives all timing).

Probe: `oracle/b1_probe.c` links stock `executeOneInstruction.c`,
`loadYul.c`, `loadPads.c`, `fromYaAGC.c` **VERBATIM** — no fake headers
needed (pure POSIX TUs); probe provides `defaultErasable`, `loggingOn`,
`ChannelOutput` (prints `CH%02o=%06o`), `logAGC` no-op stubs.

## Known gaps / skipped (named)

- `yayul-rs --block1` accepts the flag but only switches the target
  banner (`let _ = block1;` at f5b637e) — Block 1 assembly semantics
  NOT implemented there; goldens were assembled with the stock C
  yaYUL binary. Full Block-1 assembler = separate #48 work item.
- Individual `Smally*.agc` / `Validate*.agc` decks do NOT assemble
  standalone (unresolved refs to VariablesAndConstants/Utilities);
  they exist only inside `Validation.agc`, which this suite runs.
- The stock suite's terminal DONE-park (after ~many checkpoints of
  IODELAY) was observed live but is not a golden (stream would be
  hundreds of MB); the 6th-checkpoint endpoint gate stands in.
- UPRUPT/T3RUPT/DSRUPT arms not golden-exercised: uplinkReady has no
  setter without sockets; TIME3/TIME4 overflow needs 040000 timer
  firings ~= 34M steps. Decode arms ported line-by-line; poison matrix
  excludes them (not armable).
- MP engine arm (opcode 010000+EC) is DEAD for assembler-reachable code:
  yaYUL block1 encodes `MP` as word 40060 = CS|EC (executes as CS) and
  `DV` as 52xxx = TS|fixed-operand. A real DV word (12xxx) must be
  injected via `Patch fixed` pad (dv.pad). Block-I `CAF` word is 32xxx,
  IN0 is erasable cell 04 (not 05).
- `SpToDecent`/`AbsSP` in fromYaAGC.c are dead for the Block-1
  engine TUs (only MP's DecentToSp path is live); not ported.
- Console debugger, listing, logging, socket API, realtime pacing:
  document-skipped tiers above.

## Poison matrix

`scripts/sw142_poison.py` (run from repo root): one mutation per run,
every entry MUST print `[NAME] rc=101 (test)` in
`~/.hermes/cache/scratch/logs/sw142_poison.log`.\nLog line format:\n`[NAME] rc=N (test)`; DONE terminator. 51 mutations; all killed\nrc=101 except documented-not-armable arms above (excluded from matrix).

## Verdict

yaAGCb1 engine core + YUL/pads loaders: **DONE** — byte-exact co-run
vs stock C across instruction exerciser, 3 interrupt decks, 3
error-path decks, and the Block-1 validation suite window + endpoint.
yaYUL Block-1 assembly: not in this crate (gap documented).
