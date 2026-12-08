# ragc — a Rust Apollo Guidance Computer emulator

`ragc` is an emulator of the Apollo Guidance Computer (AGC) Block II, the
machine that flew Apollo 11 through Splashdown and, in upgraded form, the
three Skylab missions. It is written in Rust: the CPU core is `no_std`
(no operating-system assumptions at all), and the project runs real AGC
software — Luminary 131, Retread 50, and the MIT Validation Suite — on
your laptop.

This repository is a fork of [felipevb/ragc](https://github.com/felipevb/ragc),
which went dormant in 2023. The fork revived the project in 2026: interrupts,
the boot sequence, the hardware timers, and a yaAGC-compatible telemetry
interface were rebuilt until the machine is instruction-for-instruction
honest with the reference emulator (yaAGC), including passing the AGC
Validation Suite.

## What this is, and what it is not

The AGC (1966) had 15 machine instructions, 15-bit words, and about 74 KB of
"rope memory" — core planes woven by hand, where the pattern of wires threading
through or around a magnetic core *was* the program. Getting that machine's
behavior right means more than disassembling 15 opcodes: its quirks are
load-bearing. Numbers are signed-magnitude with a real negative zero;
interrupts vector to fixed addresses; a run of back-to-back `TC` (transfer
control, i.e. "next instruction") instructions is a hardware *alarm* that
restarts the computer. `ragc` models these, and pins each one with a test.

`ragc` is an emulator of the computer, not a mission simulator. There is no
orbital mechanics and no crew. Inertial-measurement (IMU) sensor emulation is
out of scope for the standalone emulator: the IMU IO channels match yaAGC's
standalone behavior (read/write through, reset to zero) so ROMs that poke them
run unimpeded, and panel-driven PIPA/CDU counters are only needed if a physical
panel client is ever attached (see issue #12).

## Quick start

```bash
git clone https://github.com/quartztester/ragc && cd ragc
cargo build --release
RUST_LOG=info RAGC_TURBO=1 ./target/release/ragc validation
```

The log lines `MCT: <count> Z: <octal address>` are the master cycle count and
program counter. A successful Validation run parks `Z` oscillating in the
range `07474`–`07501`: ERRORDSP, the suite's final "all done, waiting for the
PRO key" display loop. Reaching it headless, with no `Unknown IO Channel`
error spam, is the visible pass condition.

Subcommands: `retread50`, `luminary131`, `validation`, and `file <agcbin>`
for any yaAGC-style binary. Without `RAGC_TURBO` the CPU is paced to the real
AGC rate (11.7 µs per memory cycle, 85,470 cycles/s); `RUST_LOG=debug` adds
per-instruction traces.

## Does it work? The executable proof

`cargo test --workspace --release` runs 61 tests (ragc-periph takes ~80 s;
the whole suite a couple of minutes). The centerpiece is one test in
`ragc-core` that runs the entire Validation ROM in-process:

- `validation_rom_boots_to_pronwait` — boots `VALIDATION.ROM` in-process,
  drives millions of cycles, and asserts the machine parks in the ERRORDSP
  checkpoint loop with `ERRNUM = 0o77777` (MAXERR: all 65 test groups ran) and
  `ERRSUB = 0` (none failed; a failing test parks at a *lower* ERRNUM). One
  command: `cargo test --release validation_rom_boots_to_pronwait`.

Other load-bearing tests:

| Test | Pins |
|---|---|
| `rupt_set_deliver_clear_cycle`, `rupt_sequence_mct_cost` | interrupt request → vector → RESUME lifecycle, 2-MCT entry cost |
| `timer_phases_and_rates_match_yaagc` | TIME1–TIME6 rates and odd-tick TIME6 phase |
| `cpu_read_dp_ram_tests` | double-precision read returns +0, never −0 |
| `gojam_clears_all_rupt_requests` | GOJAM (restart) clears every pending interrupt |
| `luminary131_time1_uptime_advances` | V16N65 UPTIME advances under real ROMs |
| `luminary131_downlink_frames_over_tcp` | yaAGC-format telemetry frames on TCP |

## Cross-verifying against yaAGC, by hand (~15 min)

yaAGC (part of the [VirtualAGC](https://www.ibiblio.org/apollo) project by
Ron Burkey) is the reference AGC emulator, with 20+ years of differential
testing behind it. `ragc`'s semantics were pinned against it repeatedly; this
is the same check, runnable by you. Steps 1 and 2 run in parallel terminals if
you want them faster.

1. Build ragc (paths below assume you clone ragc and virtualagc side by
   side; step 1 leaves you in the ragc directory):

   ```bash
   cd ragc && cargo build --release
   ```

2. Build yaYUL (the AGC assembler) and yaAGC from virtualagc source. The
   lowercase `cc=gcc` is required — the build otherwise prefers `clang`
   spellings that break on many systems:

   ```bash
   git clone --depth 1 https://github.com/virtualagc/virtualagc && cd virtualagc
   make -C yaYUL cc=gcc && make -C yaAGC cc=gcc
   ```

3. Assemble the Validation Suite. `--simulation` selects the comment-pragmas
   inside `Validation.agc` that produce the headless build; it reproduces
   ragc's bundled ROM byte-for-byte:

   ```bash
   cd Validation && ../yaYUL/yaYUL --simulation Validation.agc
   md5sum Validation.agc.bin
   # expect c23f5c7cab797c963d2fd4c4cd81c1ff
   # identical to ragc-ropes/res/VALIDATION.ROM
   ```

4. Run the suite under yaAGC. yaAGC deliberately runs the machine at real
   hardware speed (~85,000 cycles/s), so the full suite takes ~7 minutes of
   wall time — start it, then do step 5 while it runs. While running, it
   rewrites a text snapshot file, `core`, every 10 s:

   ```bash
   ../yaAGC/yaAGC --nodebug --quiet --no-resume --inhibit-alarms Validation.agc.bin
   awk 'NR==562||NR==563' core    # second terminal, repeat until PASS
   ```

   **PASS = `077777` then `000000`** — `ERRNUM = 0o77777` (MAXERR: every test
   group ran) and `ERRSUB = 0` (none failed); any other ERRNUM is the test
   that failed. Those lines: the snapshot holds 512 IO-channel words, then
   erasable bank 0 from line 513, and `ERRNUM`/`ERRSUB` are words
   `0o61`/`0o62`. `--inhibit-alarms` is required: the parked ERRORDSP loop
   never pets the night-watchman register, and without the flag yaAGC
   restarts the parked suite forever (observed at ~33M cycles). Ctrl-C when
   you see the PASS.

5. Compare with ragc on the same ROM (`cd ../../ragc` from
   `virtualagc/Validation`; ragc reaches the same terminal state in ~12 s
   instead of ~7 min):

   ```bash
   RUST_LOG=info RAGC_TURBO=1 ./target/release/ragc validation
   ```

   Watch `Z` park oscillating in `07474`–`07501` (ERRORDSP's PRONWAIT poll
   loop). Same ROM, same terminal state, two independent engines.

Per-instruction diffing, the interactive yaAGC debugger (its `step` counts
are octal and equally paced), ROM provenance, and the differential-probe
workflow live in [doc/VALIDATION.md](doc/VALIDATION.md).

## How it works

| Crate | Role |
|---|---|
| `ragc-core` | CPU, memory map, all 15 instructions, timers, `no_std` |
| `ragc-periph` | DSKY and digital-downlink peripherals, TCP (std only here) |
| `ragc-ropes` | the ROM images, as zero-copy static arrays |
| `yaagc-protocol` | wire structs shared with yaAGC-style clients |
| `ragc` | CLI: ROM selection, pacing, logging |

### The MCT loop

Everything is timed in MCTs (memory cycle times, 11.7 µs — 85,470 per second).
`cpu.step()` executes one instruction and returns its cost in MCTs (2 for most
instructions, more for `MP`/`DIV` and interrupt entry). Every cost paid, the
CPU feeds those MCTs to the hardware timers, which count in scaler-tick phases
exactly as the real gates did — TIME6 counts only on *odd* scaler ticks, for
instance, a phase detail yaAGC showed us ragc originally got wrong. The same
tick budget feeds two watchdogs the real hardware ran: the nightwatchman
(restart if the software stopped strobing its keep-alive register) and the
TC-trap (GOJAM-restart after 1282 consecutive MCTs of nothing-but-`TC` —
AGC Memo #260's answer to a runaway program).

### Memory

The CPU sees a flat 16-bit address space: registers `0o00`–`0o15`, erasable
(core) memory from `0o61` (the suite's scoreboard lives in `ERRNUM = 0o61`,
`ERRSUB = 0o62`), then fixed rope. Bank register `B`, extended bank `EB`, and
the superbank channel select which fixed bank aliases into `0o4000`–`0o7777`.
ragc's linear map is *not* the AGC octal map — ROM words are stored
big-endian with parity in bit 0 and the physical banks are reordered — so
addresses in tests like `validation_rom_boots_to_pronwait` look up ROM
features by instruction signature, not octal label.

### Interrupts

Requests are ten hardware flip-flops (TIME6, TIME5, TIME3, TIME4, DOWNRUPT,
and friends; bit 0 is never an interrupt). A source — a timer overflow, a
peripheral, or an `INCR` that wraps a timer register — raises its bit; the bit
stays set until delivered or cleared by a restart. Delivery happens at the
instruction boundary only when interrupts are enabled (`INTVERB`/`RELINT`),
no interrupt is already in service, and the CPU isn't mid-overflow-trap or
executing an `EXTEND`/`RELINT`/`INHINT`. The scan takes the lowest-numbered
pending bit and jumps to its vector at `0o4000 + 4i` in bank 1, saving the
return address in ZRUPT/BRUPT, at a cost of 2 MCTs. The handler eventually
runs `RESUME` to re-arm; `EDRUPT` is how software fabricates an interrupt
vector; `GOJ`/`GOJAM` are unprogrammed hardware restarts — `GOJAM` (what both
watchdogs trigger) also clears every pending request. Every clause of that
paragraph has a test in `ragc-core/src/cpu.rs` (`rupt_request_tests`) citing
the yaAGC source line it was pinned against.

### Telemetry and DSKY

`ragc-periph` speaks the two network interfaces yaDSKY and yaTelemetry
already know:

- **DSKY**: binds `127.0.0.1:19697` (yaAGC's port, so ragc and yaAGC can't run
  side by side) and exchanges the indicator/display/keypress packets yaDSKY2
  expects. Start ragc, then start yaDSKY2, and you have a working front panel.
- **Digital downlink**: every write to channel `0o34`/`0o35` (DNT M1/M2) is
  streamed as a 4-byte yaAGC `FormIoPacket` to one TCP client on
  `127.0.0.1:19637` (configurable via `--downlink-port` or
  `RAGC_DOWNRUPT_PORT`; port 19637 chosen so it never collides with the DSKY
  socket). One `0o34` + one `0o35` packet per DOWNRUPT = one downlink word.
  Luminary 131 emits frames from cold boot with no keypress.

### Testing philosophy

Every semantic claim is pinned twice if possible: a unit test in `ragc-core`
whose comment cites the yaAGC `agc_engine.c` line it mirrors, and — where a
unit test can't reach — an integration test running a real ROM
(`ragc-core/tests/`, `ragc-periph/tests/`). For instruction-level agreement,
run a tiny yaYUL probe ROM on both emulators and compare register dumps after
a small number of steps; `probe_rupt_bin_matches_yaagc` (`#[ignore]`d, needs
your local probe build) is the scaffold. Workflow and gotchas:
[doc/VALIDATION.md](doc/VALIDATION.md).

## ROMs

`ragc-ropes/res/` ships three ROMs; `scripts/fetch_roms.sh` shows where they
came from (the originals were git-lfs objects that no longer exist upstream):
`LUMINARY131.ROM` and `RETREAD50.ROM` from virtualagc module dumps
(`LM131R1/Luminary131PlusLM131R1ModuleDump.bin`, `Retread50/Retread50vb.bin`),
and `VALIDATION.ROM` assembled from `Validation.agc` with
`yaYUL --simulation` — byte-reproducible, see the md5 check above.

## Resources

The project stands entirely on these; they're where every answer came from.

- **[VirtualAGC / ibiblio.org/apollo](https://www.ibiblio.org/apollo)** —
  Ron Burkey's project: yaAGC, yaYUL, yaDSKY2, digitized AGC source, and the
  manuals. The `virtualagc/virtualagc` GitHub repo is the build source above.
- **Steil & Hessmann, "The Ultimate Apollo Guidance Computer Talk"
  ([34C3](https://media.ccc.de/v/34c3-9064-the_ultimate_apollo_guidance_computer_talk))** —
  the best single introduction to AGC hardware design.
- **CuriousMarc** ([youtube.com/curiousmarc](http://youtube.com/curiousmarc)) —
  AGC restoration, including running Luminary on restored hardware.
- **Frank O'Brien, *Apollo Guidance Computer: Architecture and Operations***
  ([Springer](https://www.google.com/books/edition/Apollo_Guidance_Computer/1Zc_ygEACAAJ)) —
  the reference book for instruction timing and memory organization.
- **MIT-IL digitized documents**, e.g. the
  [AGC4 Basic Training Manual](https://authors.library.caltech.edu/5456/1/hrst.mit.edu/hrs/apollo/public/archive/1704.pdf).

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

## Contribution

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
