# Validating ragc against yaAGC

The README's [cross-verification recipe](../README.md#cross-verifying-against-yaagc-by-hand-15-min)
is the short version. This file holds the long version: the per-instruction
probe workflow, the gotchas that cost time, and the fidelity bugs it caught.

## Why yaAGC

yaAGC (in the [virtualagc](https://github.com/virtualagc/virtualagc) repo) is
the reference AGC emulator — ~20 years of differential testing against real
hardware documentation and, for some ROMs, against CuriousMarc's restored
hardware. Whenever ragc and yaAGC agree on a behavior that neither the
memos nor the training manual settle unambiguously, yaAGC's reading wins by
default, or the disagreement gets an issue.

## Building the reference tools

```bash
git clone --depth 1 https://github.com/virtualagc/virtualagc && cd virtualagc
make -C yaYUL cc=gcc && make -C yaAGC cc=gcc
```

Gotchas:

- `cc=gcc` must be **lowercase** on the make command line. The build system
  uses a variable literally named `cc` (and `CC` for the C++ side); passing
  `CC=gcc` alone does not take.
- yaAGC's CLI parses numeric arguments as **octal**, to match the AGC's own
  convention (`sscanf(s, "STEP%o")` in `agc_debugger.c`): `step 1200` advances
  0o1200 = 640 steps, not 1200.
- Symbol tables load by filename convention: the symtab for `Foo.bin` must be
  named `Foo.symtab` (yaYUL emits `<source>.agc.symtab`; rename or assemble
  with a matching basename). Without it, `print ERRNUM` cannot resolve names.
- `bt` (backtrace) in the yaAGC CLI segfaults on some builds. Use
  `print ZRUPT`, `print BRUPT`, `print PC`-equivalents instead.
- `--no-resume` matters: without it yaAGC tries to open a checkpoint file.

## Assembling the Validation ROM

```bash
cd virtualagc/Validation
../yaYUL/yaYUL --simulation Validation.agc
md5sum Validation.agc.bin   # c23f5c7cab797c963d2fd4c4cd81c1ff
```

`--simulation` makes yaYUL honor the `-SIMULATION`/`+SIMULATION` comment
pragmas in the `.agc` sources, selecting the headless variant of the suite
(no banner output that would need DEDA hardware). The result is byte-identical
to `ragc-ropes/res/VALIDATION.ROM` — verified by md5sum, so ragc ships exactly
the ROM this recipe builds. The "Bugger word ..." lines yaYUL prints are
normal parity-word bookkeeping, not errors.

## Running both engines

yaAGC. Its engine is paced to real hardware speed (~85,000 MCT/s) in every
mode, so budget ~7 wall-minutes for the full suite; it dumps a text snapshot
to `core` every 10 s while running:

```bash
../yaAGC/yaAGC --nodebug --quiet --no-resume --inhibit-alarms Validation.agc.bin
# second terminal, repeatedly:
awk 'NR==562||NR==563' core    # expect 077777 then 000000, then Ctrl-C
```

`core` layout: 512 IO-channel words, then 8 erasable banks of 256 words each
(bank 0 starts at line 513), then CPU state (its `CycleCounter` is line 2561).
`ERRNUM`/`ERRSUB` are erasable words `0o61`/`0o62` → lines 562/563.

`--inhibit-alarms` is required. The Validation suite parks in ERRORDSP's
PRONWAIT loop and stops petting the night-watchman register; with alarms live,
yaAGC GOJAM-restarts the parked machine (~33M cycles in, observed) and the
suite loops from its boot forever. ragc's own watchman does not fire on this
loop.

The interactive debugger (`yaAGC --no-resume Validation.agc.bin`, then
`step 1000`, `print ERRNUM`) also works for short runs — `print` needs the
symtab (see naming gotcha above). Two cautions: step counts parse as octal,
and the same real-time pacing applies, so the debugger is for probes, not for
the 65-group suite.

ragc:

```bash
cd ragc && cargo build --release
RUST_LOG=info RAGC_TURBO=1 ./target/release/ragc validation
```

Pass conditions:

| Engine | PASS |
|---|---|
| yaAGC | `ERRNUM 77777`, `ERRSUB 0` (all 65 test groups ran, none failed; any other ERRNUM = that test failed) |
| ragc log | `Z:` oscillating in `07474`–`07501` (ERRORDSP's PRONWAIT poll loop), no `Unknown IO Channel` errors |
| ragc in-process | `cargo test --release validation_rom_boots_to_pronwait` — asserts ERRNUM/ERRSUB directly from memory at park |

The suite's last act is `CA MAXERR / TS ERRNUM / CA ZEROES / TS ERRSUB /
TC ERRORDSP`: it stores MAXERR (0o77777) into `ERRNUM` (erasable 0o61) only
after all tests pass.

## Per-instruction probes

For behaviors the suite doesn't cover (interrupt entry timing, timer phases,
edge cases), the workflow is a tiny custom ROM:

1. Write `probe_foo.agc` — a few dozen instructions that exercise one
   behavior and park in a self-loop with the interesting values in A, L, Q,
   and erasable cells.
2. `../yaYUL/yaYUL probe_foo.agc` (default output `probe_foo.agc.bin` +
   `probe_foo.agc.symtab`; fix the symtab name if you rename the bin).
3. Run under yaAGC with a **small** step count (a few hundred cycles) and
   dump `A`, `L`, `Q`, `Z`, and the cells. Small counts matter: big counts
   diverge on any unrelated mismatch first, and you lose the bisection.
4. Run the same bin under ragc (`./target/release/ragc file probe_foo.agc.bin`
   or in-process like `probe_rupt_bin_matches_yaagc` in
   `ragc-core/src/cpu.rs`, which is the `#[ignore]`d scaffold: point its path
   at your probe bin, compare the same registers).
5. On mismatch, bisect: cut the probe in half, repeat.

## Fidelity cases pinned by this workflow

- **TC-run alarm**: ragc had no TC monitor. Real hardware (AGC Memo #260, and
  yaAGC's alarm) restarts via GOJAM after a run of back-to-back `TC`s; ragc
  now GOJAM-restarts at 1282 consecutive TC-MCTs (`TCMONITOR_COUNT`).
- **TIME6 phase**: TIME6 DINC-counts only on *odd* scaler ticks while CH13
  enables it. ragc originally counted every tick; `timer_phases_and_rates_match_yaagc`
  pins the phase now.
- **read_dp signed zero**: reading a double-precision pair like
  (upper=-0, lower=+0) returned -0; yaAGC's `SpToDecent` normalization says
  +0. `cpu_read_dp_ram_tests`/`cpu_read_dp_rega_tests` pin it.
- **RUPT entry cost**: interrupt delivery costs 2 MCTs, not 1;
  `rupt_sequence_mct_cost` pins the full set→vector→RESUME timeline.
- **MP rounding**: `MP` has no rounding step (14×14-bit magnitudes can't
  overflow); an early ragc version rounded. `arith_mp_tests` pins it.
- **TC-trap vs. probe length (a workflow trap, not a bug)**: probes must stay
  short. The `probe_rupt` flow loops boot-DOWNRUPT → INCR-overflow → T5RUPT →
  RESUME → HANG, and a 400-step run deliberately stays under ragc's 1282-MCT
  TC-trap window — past that, ragc GOJAM-restarts where yaAGC only raises its
  alarm, and the comparison measures the watchdog, not the feature. Noted in
  the `probe_rupt_bin_matches_yaagc` test comment.

Each of these cites the yaAGC `agc_engine.c` line it was pinned against in the
ragc test's doc-comment, so future changes can re-check the source, not just
the test.
