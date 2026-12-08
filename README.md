# ragc — a Rust Apollo Guidance Computer emulator

`ragc` emulates the Apollo Guidance Computer (AGC) Block II — the machine
that flew Apollo 11 to Splashdown and, upgraded, the three Skylab missions.
Rust throughout; the CPU core is `no_std`. It runs real AGC software:
Luminary 131, Retread 50, and the MIT Validation Suite.

This repository is a fork of [felipevb/ragc](https://github.com/felipevb/ragc)
(dormant since 2023), revived in 2026: boot, interrupts, timers, and a
yaAGC-compatible telemetry interface were rebuilt until the machine passes
the AGC Validation Suite and matches the reference emulator (yaAGC)
instruction for instruction.

## What this is, and what it is not

The AGC (1966) had 15 instructions, 15-bit words, and ~74 KB of "rope
memory" — core planes woven by hand, where the wire pattern *was* the
program. Fidelity means honoring its quirks, because they are load-bearing:
signed-magnitude numbers with a real negative zero; interrupts vectoring to
fixed addresses; a run of back-to-back `TC` (transfer control, "next
instruction") instructions being a hardware alarm that restarts the
computer. Each quirk is pinned by a test.

It emulates the computer, not the mission: no orbital mechanics, no crew.
IMU sensor emulation is out of scope for standalone use — the IMU IO
channels match yaAGC's standalone behavior, so ROMs that poke them run
unimpeded (issue #12).

## Quick start

```bash
git clone https://github.com/quartztester/ragc && cd ragc
cargo build --release
RUST_LOG=info RAGC_TURBO=1 ./target/release/ragc validation
```

Log lines show `MCT: <cycles> Z: <octal PC>`. A successful Validation run
parks `Z` oscillating in `07474`–`07501` (the suite's "done, awaiting PRO"
loop) with no `Unknown IO Channel` spam. Subcommands: `validation`,
`luminary131`, `retread50`, `file <agcbin>`. Without `RAGC_TURBO` the CPU
paces at the real 85,470 MCT/s; `RUST_LOG=debug` adds per-instruction
traces.

## Does it work? The executable proof

`cargo test --workspace --release` runs 64 tests (~2 min; ragc-periph
takes ~80 s). The centerpiece runs the entire Validation ROM in-process:

```bash
cargo test --release validation_rom_boots_to_pronwait
```

It asserts the machine parks in ERRORDSP with `ERRNUM = 0o77777` (MAXERR:
all test groups ran) and `ERRSUB = 0` (none failed). Other load-bearing
tests: interrupt lifecycle and 2-MCT entry cost
(`rupt_set_deliver_clear_cycle`), TIME1–TIME6 rates with the TIME6 odd-tick
phase (`timer_phases_and_rates_match_yaagc`), signed-zero double-precision
reads (`cpu_read_dp_ram_tests`), GOJAM clearing all pending interrupts,
TC-trap CH77 latch + RESTART lamp (`tc_trap_side_effects`), V16N65 uptime
under real ROMs, and yaAGC-format telemetry frames over TCP
(`luminary131_downlink_frames_over_tcp`).

## Cross-verifying against yaAGC (~15 min)

yaAGC ([VirtualAGC](https://www.ibiblio.org/apollo), Ron Burkey) is the
reference emulator. Same check, runnable by you, ragc cloned alongside
virtualagc:

1. Build ragc: `cd ragc && cargo build --release`
2. Build yaYUL + yaAGC (lowercase `cc=gcc` is required):

   ```bash
   git clone --depth 1 https://github.com/virtualagc/virtualagc && cd virtualagc
   make -C yaYUL cc=gcc && make -C yaAGC cc=gcc
   ```

3. Assemble the Validation Suite headless — reproduces ragc's bundled ROM
   byte-for-byte:

   ```bash
   cd Validation && ../yaYUL/yaYUL --simulation Validation.agc
   md5sum Validation.agc.bin   # c23f5c7cab797c963d2fd4c4cd81c1ff
   ```

4. Run it under yaAGC at hardware speed (~7 min wall). `--inhibit-alarms`
   is required, or the night-watchman restarts the parked suite forever:

   ```bash
   ../yaAGC/yaAGC --nodebug --quiet --no-resume --inhibit-alarms Validation.agc.bin
   awk 'NR==562||NR==563' core   # repeat in 2nd terminal until PASS
   ```

   **PASS = `077777` then `000000`** — ERRNUM/ERRSUB, erasable words
   `0o61`/`0o62`, at those lines of the `core` snapshot (512 IO words, then
   erasable bank 0 from line 513). Any other ERRNUM is the failed test
   group. Ctrl-C on PASS.

5. Same ROM in ragc (~12 s):

   ```bash
   cd ../../ragc && RUST_LOG=info RAGC_TURBO=1 ./target/release/ragc validation
   ```

   `Z` parks in `07474`–`07501`. Two independent engines, same terminal
   state.

Per-instruction diffing, probe-ROM workflow, and gotchas (yaAGC's `step`
counts are octal; symtab naming) live in
[docs/VALIDATION.md](docs/VALIDATION.md).

## How it works

| Crate | Role |
|---|---|
| `ragc-core` | CPU, memory map, 15 instructions, timers, `no_std` |
| `ragc-periph` | DSKY + digital-downlink peripherals, TCP |
| `ragc-ropes` | ROM images as zero-copy static arrays |
| `yaagc-protocol` | wire structs shared with yaAGC-style clients |
| `ragc` | CLI: ROM selection, pacing, logging |

**Timing.** Everything counts in MCTs (memory cycle times, 11.7 µs).
`cpu.step()` returns the MCT cost of one instruction and feeds it, with the
watchdogs, to the hardware timers, which count in scaler-tick phases
exactly as the real gates did — down to TIME6 counting only on *odd* scaler
ticks. Two hardware watchdogs share the budget: the nightwatchman and the
TC-trap (GOJAM-restart after 1282 consecutive `TC` MCTs, AGC Memo #260).

**Interrupts.** Ten hardware request bits. A source (timer overflow,
peripheral, wrapping `INCR`) raises its bit; delivery at an instruction
boundary jumps to `0o4000 + 4i` in bank 1, saving ZRUPT/BRUPT, costing
2 MCTs; `RESUME` re-arms; `GOJAM` restarts and clears every pending
request. Every clause has a test in `ragc-core/src/cpu.rs` citing the yaAGC
line it was pinned against.

**Network.** `ragc-periph` speaks the two interfaces yaDSKY/yaTelemetry
already know: DSKY on `127.0.0.1:19697` (yaAGC's port — don't run both at
once), and the digital downlink streaming each `0o34`/`0o35` write as a
4-byte yaAGC `FormIoPacket` to `127.0.0.1:19637` (`--downlink-port` /
`RAGC_DOWNRUPT_PORT`). Luminary 131 emits frames from cold boot, no
keypress needed.

**Testing philosophy.** Every semantic claim is pinned by a unit test whose
comment cites the yaAGC `agc_engine.c` line it mirrors, and — where a unit
test can't reach — an integration test on a real ROM.

## ROMs

`ragc-ropes/res/` ships three: `LUMINARY131.ROM` and `RETREAD50.ROM` from
virtualagc module dumps, and `VALIDATION.ROM`, assembled with
`yaYUL --simulation` and byte-reproducible (md5 above).
`scripts/fetch_roms.sh` documents provenance.

## Software rewrite

The AGC *software* itself is being ported PAL-to-Rust in this workspace:
`comanche055-rs`, `luminary099-rs`, and the shared `agc-sw-support` crate.
Conventions and the differential-test pattern (Rust port vs the original
assembly running under a real rope on this emulator) are in
[docs/SOFTWARE_REWRITE.md](docs/SOFTWARE_REWRITE.md). Pilot routine:
`LODSAMPT`, the V16 N65 UPTIME sampler — 16/16 vectors byte-exact.

## Resources

- [VirtualAGC / ibiblio.org/apollo](https://www.ibiblio.org/apollo) — yaAGC,
  yaYUL, yaDSKY2, digitized AGC source and manuals.
- [The Ultimate Apollo Guidance Computer Talk (34C3)](https://media.ccc.de/v/34c3-9064-the_ultimate_apollo_guidance_computer_talk)
- [CuriousMarc](http://youtube.com/curiousmarc) — AGC restorations
- Frank O'Brien, *Apollo Guidance Computer: Architecture and Operations*
- [AGC Basic Training Manual (MIT-IL)](https://authors.library.caltech.edu/5456/1/hrst.mit.edu/hrs/apollo/public/archive/1704.pdf)

## License

Split, stated plainly:

- **Original upstream ragc code** (felipevb/ragc, pre-2026): MIT or
  Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT),
  [LICENSE-APACHE](LICENSE-APACHE)).
- **All changes added in this fork (the 2026 revival)**:
  AGPL-3.0-or-later.

MIT and Apache-2.0 permit incorporation into copyleft works, so the
combined codebase may be used and redistributed under the AGPL-3.0: if you
run a modified ragc and users interact with it over a network, you must
offer them its source. The upstream-only portions remain available under
their original terms as well.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this fork is licensed under the
AGPL-3.0-or-later, without any additional terms or conditions.
