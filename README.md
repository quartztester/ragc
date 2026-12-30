# ragc

[![CI](https://github.com/quartztester/ragc/actions/workflows/ci.yml/badge.svg)](https://github.com/quartztester/ragc/actions/workflows/ci.yml)
[![image](https://img.shields.io/badge/ghcr.io%2Fquartztester%2Fragc-latest-blue)](https://github.com/quartztester/ragc/pkgs/container/ragc)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue.svg)](LICENSE)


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
`luminary131`, `comanche055`, `retread50`, `file <agcbin>`; with no
subcommand ragc boots Luminary 131 (the LM ROM). The Saturn V launch
checklist runs on the CM ROM, `comanche055`.
Without `RAGC_TURBO` the CPU
paces at the real 85,470 MCT/s; `RUST_LOG=debug` adds per-instruction
traces.

On Windows, the [releases page](https://github.com/quartztester/ragc/releases/latest)
ships a prebuilt `x86_64-pc-windows-msvc` zip — no toolchain needed:

```powershell
Expand-Archive ragc-0.4.2-x86_64-pc-windows-msvc.zip
$env:RUST_LOG = 'info'; $env:RAGC_TURBO = '1'; .\ragc.exe validation
```

### Browser DSKY (optional)

```bash
./target/release/ragc validation --dsky-web
# then open http://127.0.0.1:8080
```

`--dsky-web` serves an embedded single-file DSKY panel (no X11/VNC, no
runtime files — it lives inside the binary) and bridges it to the engine
through the same yaAGC DSKY wire protocol as the desktop yaDSKY client:
14-segment displays, lamps, VERB/NOUN, full keyboard map. Headless stays
the default; `--dsky-web-host 0.0.0.0` for containers; `GET /status`
returns JSON counters plus an ASCII display dump. The DSKY socket is
single-client — run the panel *or* desktop yaDSKY, not both.

> Interface inspired by siravan/moonjs (GPL-2.0); DSKY artwork original,
> drawn from VirtualAGC yaDSKY sources. NASA imagery public domain.
> Checklist steps (CHECKLISTS tab, `GET /checklists.json`) cite
> svtsim.com/moonjs/checklist.html (CC-BY, siravan/moonjs) and the in-repo
> PTC-ADAPT goldens NOTES.

### Saturn V launch environment (optional)

```bash
./target/release/ragc comanche055 --dsky-web --launch-sim=sv5
# panel shows Enable IMU / Launch / Shut down, gyro angles, MET, live velocity
```

`--launch-sim=sv5` (off by default; zero behavior change when off) starts a
built-in launch environment: an AGCNET-style TCP state injector
(attitude/position/velocity/MET at UltraCop's 2 s cadence, written into
the real era cells — on the CM ROM also the channel-30 hardware word:
ISS TURN-ON / IMU OPERATE / LIFTOFF discretes, driven from sim state, per
the ROM's own IMUMON bit map) plus a scripted Saturn V ascent model.
A bare `--launch-sim` skips the ascent model and only serves the external
simulator socket. The panel's launch checklist requires `comanche055` —
the pad chain V37E01E → P01 is the CM program; Luminary 131 stock-rejects
it. Honesty note: on this engine Enable IMU and the V37E01E program
select are verified (PROG lamp, no OPER ERR), while the gyrocompass
erection through P11 still stalls short and is tracked in
[#61](https://github.com/quartztester/ragc/issues/61) — the sim does
not fake those displays.

### Docker

```bash
docker run --rm ghcr.io/quartztester/ragc validation            # headless
docker run --rm -p 8080:8080 ghcr.io/quartztester/ragc \
  validation --dsky-web --dsky-web-host 0.0.0.0                 # + panel
```

Multi-arch images (amd64/arm64) publish on tag and master pushes
([.github/workflows/docker.yml](.github/workflows/docker.yml)); the image
is `scratch` + one static binary.

## Does it work? The executable proof

`cargo test -j2 --release --workspace --no-fail-fast` runs 1441 tests
in 344 test binaries, all green, 1 ignored (tip-verified on `bf7471b`,
2026-12-21;
ragc-periph takes ~90 s — the fleet
convention is `RUST_TEST_THREADS=1` plus a scratch `CARGO_TARGET_DIR`).
The centerpiece runs the entire Validation ROM in-process:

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

### Every runnable program in the Virtual AGC repo

Not just the Validation Suite — each deterministic program the upstream
tree ships is co-run against the stock C engines with committed byte
goldens:

| Program | Engine | Proof |
|---|---|---|
| Validation Suite (Block II) | ragc-core | in-process ROM test + stock co-run |
| Validation-Block1 (44 instruction-check modules) | yaagcb1-rs | 6.8 MB byte-exact co-run stream + deep endpoint gate |
| TRIVIUM-repaired (Block I demo) | yaagcb1-rs | 2 byte goldens |
| TicTacToe (Block II demo) | ragc-core | byte-exact window golden |
| PTC-ADAPT Self-Test (modified-LVDC ground rig) | yalvdc-rs | golden to natural HALT |
| Luminary 099/116/131, Comanche 055, Retread 50 | ragc-core / rom-diff ports | full-rope differential traces |

Documented skips: GamePack games (Pultorak `.asm` dialect, stock yaYUL
fatals; one is an EXEC fragment, not standalone-bootable) — memo in
`ragc-core/tests/harness/README.md`.

## How it works

| Crate | Role |
|---|---|
| `ragc-core` | CPU, memory map, 15 instructions, timers, `no_std` |
| `ragc-periph` | DSKY + digital-downlink peripherals, TCP |
| `ragc-ropes` | ROM images as zero-copy static arrays + rope-dump corpus |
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

## Workspace inventory

`cargo metadata --no-deps` lists **53 workspace members** — the five
emulator crates above plus 48 #48 port-batch crates and corpora
(`lvdcasm-rs` joined at queue-9). Descriptions are the crates' own
`Cargo.toml` / NOTES first lines.
Verification column: `poison` = a committed mutation-poison matrix log
under `logs/`; `goldens` = committed stock-oracle golden/fixture files;
`rom-diff` = differential harness running the port under real ropes on
this emulator; `corpus` = data corpus, nothing to mutate; `unit` = unit
tests only. Thirty-two crates ship committed poison-matrix logs under
`logs/` (measured from `git ls-files`, queue-12, re-verified on
`e59f9b1`): asm101s-rs, enet-rs, lvdcasm-rs, pultorak-rs, universe-rs,
yaags-rs, yaasm-rs, and
yashuttle-{adta, age, ap101, bus, cpucore, cpuea, cputest, decode,
entryaero, env, fp, halmat-loader, halmat-math, halucp, iop, mdm,
models-io,
models-io2, models-mem, passdata, sensors, support, symtab, timing,
vehdyn}, plus fleet harnesses `scripts/logs/` (sw122, sw142).

| Crate | What it is | Verification committed |
|---|---|---|
| `ragc` | CLI: ROM selection, pacing, logging | unit |
| `ragc-core` | CPU, memory map, 15 instructions, timers, no_std | goldens |
| `ragc-periph` | DSKY + digital-downlink peripherals, TCP | goldens |
| `ragc-ropes` | Rope-Module Dump Library corpus (RAGC #48 row I, batch sw-152) | corpus |
| `yaagc-protocol` | wire structs shared with yaAGC-style clients | unit |
| `agc-sw-support` | Shared support for the PAL-to-Rust rewrite of AGC Block II software (comanche055-rs, luminary099-rs) | unit |
| `comanche055-rs` | Rust rewrite of the Comanche 55 AGC software (CMFDDI for Block II, Apollo 11 era) | rom-diff |
| `luminary099-rs` | Rust rewrite of the Luminary 099 AGC software + differential harness vs ragc under real ROMs | rom-diff |
| `luminary116-rs` | Rust rewrite of the Luminary 116 AGC software (LM guidance, Apollo 12 era) | rom-diff |
| `yayul-rs` | Rust port of yaYUL (VirtualAGC PAL assembler) | goldens |
| `asm101s-rs` | Rust port of ASM101S stdlib cores: IBM hex-float literal conversion (ibmHex.py) + EBCDIC codec (asciiToEbcdic.py) | goldens |
| `dsky-rs` | Rust port of `yaDSKY` (VirtualAGC pinned tree, batch sw-129, tracker #47). | goldens |
| `dskyb1-rs` | Rust port of the yaDSKYb1 Block-1 DSKY deterministic core (wire codec, keycodes, display state machines) | goldens |
| `enet-rs` | Rust port of the VirtualAGC-bundled enet (libenet 1.3.3 fork) wire codec: range coder, CRC32 checksum, packet/command framing, peer state subset | goldens |
| `lemap-rs` | Rust port of VirtualAGC yaLEMAP/binaryLEMAP (AGS AEA assembler), differential-verified against stock | goldens |
| `pultorak-rs` | Rust port of the Pultorak-Simulator-1.16 Block-I AGC pulse-level engine (stock C++ g++-live-oracle differentials) | goldens |
| `ragc-tools` | Rust port of the VirtualAGC Tools module (oct2bin et al.), byte-exact vs stock C binaries | goldens |
| `universe-rs` | Rust port of yaUniverse (JPL ephemeris loader + N-body RK2/RK4 dynamical model), golden vs stock C | goldens |
| `xcom-rs` | Rust port of XCOM-I.py's XPL/I tokenizer (Virtual AGC stock Python, python3-live-oracle differentials) | goldens |
| `yaagcb1-rs` | Rust port of the yaAGCb1 Block 1 AGC engine (differential vs stock yaAGCb1) | goldens |
| `yaags-rs` | Rust port of the yaAGS AEA CPU engine (differential vs stock yaAGS) | goldens |
| `yaasm-rs` | Rust port of the Gemini OBC assembler yaASM (CLI, listing, .bin tape), verified byte-exact against a stock-C oracle (ragc #48 row F, batch sw-152) | poison |
| `yalvdc-rs` | Rust port of yaLVDC's LVDC/PTC CPU engine (tracker #47) | goldens |
| `lvdcasm-rs` | Rust port of yaASM.py (LVDC/PTC assembler): lexer, preprocessor, expression evaluator, defineMacros, discovery+assembly passes, listing/tsv/sym/src emission, `--html` tier (waves 1–3a); live-python-oracle goldens | goldens |
| `yaobc-rs` | Rust port of VirtualAGC yaOBC (Gemini OBC CPU emulator + enet HAL protocol) and yaPanel ENet decoder core, differential-verified against stock | goldens |
| `yashuttle-adta` | Rust port of the yaGPC2 ADTA tier (adtaair.c + adtatables/startable data): air-data transducer encoder, generated tables, golden vs stock C | goldens |
| `yashuttle-age` | Rust port of the yaGPC2 AGEHarness snapshot codec (--dump-state/--state, register snapshot/diff), verified against a stock-C oracle | goldens |
| `yashuttle-ap101` | Rust port of the yaGPC2 AP-101S composition layer (ap101.c: IOP pacing + YAGPC_* timed diagnostics), stock C oracle co-run goldens (ragc #48 row 13, … | poison |
| `yashuttle-bcenet` | Rust port of yaGPC2 BCENet (bcenet_framer + bcenet_transport): bus-message framing, big-endian datagram codec, per-bus FIFO + token-bucket pump, IUA … | goldens |
| `yashuttle-bus` | Rust port of the yaGPC2 MCM/MemoryBus/regmem/PackedBits shared-memory backbone (stock C oracle co-run goldens) | poison |
| `yashuttle-cpucore` | Rust port of the yaGPC2 AP-101S CPU main execution loop + interrupt/trap machinery (stock C oracle co-run goldens) | poison |
| `yashuttle-cpuea` | Rust port of the yaGPC2 AP-101S CPU effective-address + decoded-operand exec path (stock C oracle co-run goldens) | poison |
| `yashuttle-cputest` | Deck-replay acceptance harness for the yaGPC2 CPU functional test corpus (stock-oracle byte goldens, replayed through the held yashuttle-decode / … | poison |
| `yashuttle-decode` | std-only Rust port of the yaGPC2 (yaShuttle) CPU instruction decode table: 135 opcodes, generated hw1->descriptor table, verified by full 65536-entry … | goldens |
| `yashuttle-entryaero` | Rust port of the yaGPC2 entry air-data table tier (entryaero.h + vehdyn.c aero lookup): generated tables, bit-exact interpolation, goldens vs stock C | goldens |
| `yashuttle-env` | yaGPC2 rtpacer tier (ragc #48 row 13), stock-C-oracle Rust port | goldens |
| `yashuttle-fp` | Rust port of the yaGPC2 floatIBM (IBM hex float) tier, golden vs stock C (ragc #48 row 13, batch sw-149) | goldens |
| `yashuttle-goldens` | yaGPC2 stock co-run goldens corpus (59 fixtures): the byte-identity regression spine for the yaShuttle port tiers | corpus |
| `yashuttle-halmat-cli` | Rust port of the yaHALMAT2 H4 tier (main.c CLI: option parsing, companion auto-discovery, @list/linked-archive dispatch, --disasm/--link-only; … | goldens |
| `yashuttle-halmat-loader` | Rust port of the yaHALMAT2 H1 loader/format tier + H3a interp/class-0 tier (loader/opcode/disasm/literal/symtab/srcmap/container + … | goldens |
| `yashuttle-halmat-math` | Rust port of the yaHALMAT2 H2 tier (value.c + hal_fpu/hal_matrix/hal_random/hal_transcendental: IBM hex-float scalar cells + AP-101S builtin math), … | goldens |
| `yashuttle-halucp` | Rust port of yaGPC2 halucp.c + gpcops.c (HAL/S UCP I/O trap layer), stock-oracle byte-golden verified (ragc #48 row 13, batch sw-149) | goldens |
| `yashuttle-iop` | Rust port of the yaGPC2 I/O Processor tier (MSC + 24 BCE + I/O host), verified against a stock-C oracle | goldens |
| `yashuttle-mdm` | Rust port of the yaGPC2 MDM device model + GPC discrete bus (differential vs stock mdmdev.c/discretes.c) | goldens |
| `yashuttle-models-io` | Rust port of the yaGPC2 I/O-model tier (eiumodel, deumodel, iccmodel, lpsmodel, mecmodel, valvemodel): SSME EIUs, MEC pyro controllers, the … | goldens |
| `yashuttle-models-io2` | Rust port of the yaGPC2 iccmodel/deumodel report tier (RAGC #48 row 13 follow-up): the ICC stderr instrumentation (lag histograms, … | goldens |
| `yashuttle-models-mem` | Rust port of yaGPC2 mmumodel.c + mtumodel.c (MMU-2F mass memory + Master Timing Unit device models), stock-oracle byte-golden verified (ragc #48 row … | goldens |
| `yashuttle-passdata` | Pinned yaShuttle PASS-library JSON tier (ported/ACCESS.json, ERRORLIB.json, TEMPLIB.json): verbatim fixtures, sha256 manifest, std-only … | corpus |
| `yashuttle-sensors` | Rust port of the yaGPC2 sensor tier (kuradar.c/h, landaids.c/h, startrk.c/h): Ku rendezvous radar, MLS/TACAN/radar-altimeter landing aids, star … | goldens |
| `yashuttle-support` | Rust port of the yaGPC2 support tier (ebcdic/strfmt/packedbits/json/envcache/compat/opts), golden vs stock C (ragc #48 row 13, batch sw-150) | goldens |
| `yashuttle-symtab` | Rust port of the yaGPC2 symtab tier (symboltable/sourcemap/trace codecs + the debugger pure-parse seam), golden vs stock C (ragc #48 row 13, batch … | goldens |
| `yashuttle-timing` | Rust port of the yaGPC2 (yaShuttle) timing+schedule tier (stock C live-oracle byte-goldens) | goldens |
| `yashuttle-vehdyn` | Rust port of the yaGPC2 vehicle-dynamics tier (vehdyn.c/h): RCS/OMS jets, mass properties, ascent stack, entry aero, landing gear, APDS/docking, … | goldens |

Top-level dirs `gemini-audit`, `gui-ported-verdict`,
`halmat2-fixtures`, `halmat2-recon`, `ledger-sw150`, `pultorak2-recon`,
`yashuttle-RECON`, `yashuttle-sysconfigs` are NOTES/recon memos, not
members. `docs/PORTING_LEDGER.md` tracks the PAL rewrite at routine
level: 775 labels `ported+ROM-diffed` (grep count of ledger rows,
re-measured on `e59f9b1` 2026-12-15). Per-crate clippy census:
`yashuttle-RECON/LINT-POLICY.md` (policy dossier); the full 53-row
inventory TSV is on the pending `docs/lint-inventory` branch
(`scripts/lint-inventory.tsv`, commit a0946a5).

## Status after queue-12 (master e59f9b1)

Last measured on master `e59f9b1`, 2026-12-15: workspace gate 1416
tests / 339 binaries / 0 FAILED; deck parity 28/28 MATCH (rc=0);
opcode coverage OPEN=0.

| Tier | State |
|---|---|
| Poison harness fleet | 34 committed harnesses audited (`yashuttle-RECON/harness-audit-report.md` + `.tsv`); P0 checkout-mutation fixes landed via `fix/harness-p0` + `fix/poison-harness-D` (queue-9) |
| yaHALMAT2 H1 loader + H3a interp class-0 | MERGED (queue-7) — `yashuttle-halmat-loader` |
| yaHALMAT2 H2 math | MERGED (queue-7) — `yashuttle-halmat-math` |
| yaHALMAT2 H4 CLI | MERGED (queue-7) — `yashuttle-halmat-cli` (execution hand-off is a documented seam) |
| yaHALMAT2 H5 fixture decks | MERGED (queue-9) — `halmat2-fixtures/h5` manifest = 28 decks (ORACLE guard restored; grew 15→28 at queue-11/12: arr2d_nonsq, dsub_flat, negwrap, negwrap1d + 9 promoted h3c decks) |
| READ-stdin deck (H3b file-IO) | MERGED (queue-9) — `halmat2-fixtures/readstdin` manifest = 25 cases; opcode-extension corpus = 13 fixtures (179/179 documented opcodes) |
| yaHALMAT2 H3b / H3c interp | MERGED (queue-10) — H3b classes 1–6 (`oracle/h3b`, 57-case deck) + H3c class-7/8 and the scheduler loop, whose run() loop mounts on H3b's engine; H3c private copies re-routed onto the shared H3b helpers; h3c deck table measured at queue-14+ (sw-163 seams merged at q14, re-verified by sw-173 on b75812c): 66 decks = 66 runnable + 0 deferred — sw-163's mid-path EXTN keying + MATRIX-slice + AOM-row-view + INITIAL seams promoted `demo_users_manual` byte-exact (`h3c_engine.rs` DEFERRED is empty; down from 23 at queue-10) |
| yaHALMAT2 opcode coverage (#48 row 15) | CLOSED (queue-12) — stock 179 arms / landed 179 / OPEN=0, measured by `yashuttle-halmat-loader/oracle/h3ops/open_arms.py` on `e59f9b1` (`logs/q12-gate-open-arms-e59f9b1.log`) |
| CLI deck parity (h5 28 decks) | 28/28 MATCH (rc=0) — sw-154-h3int wired CLI Execute→Interp; `yashuttle-halmat-cli/oracle/deck_parity.sh` re-measured on `e59f9b1` (`logs/q12-gate-deck-parity-e59f9b1.log`) |
| lvdcasm-rs waves 1, 2, 3a | MERGED (queue-9) — assembler core, defineMacros + dev tools, `--html` emission tier |
| lvdcasm-rs wave 3b | MERGED (queue-10) — macro half of H5/H8/H10, verified 49/49 + control |

### Oracle env conventions

- `ORACLE` — required by all `halmat2-fixtures/*/scripts/*`: stock
  yaHALMAT2 oracle dir (fleet convention `$SCRATCH_ROOT/halmat2-oracle`).
- `HALMAT2_ORACLE` — HALSFC root for `yashuttle-halmat-cli` oracle
  scripts (with `PORTED_CLI` = release binary).
- `YAGPC2_SRC` — stock yaGPC2 tree for the yashuttle oracle build
  scripts (fleet: `export YAGPC2_SRC=$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2`;
  never the default home path).
- Test convention fleet-wide: `cargo -j2`, `RUST_TEST_THREADS=1`,
  per-task `CARGO_TARGET_DIR` under the scratch root.

## ROMs

`ragc-ropes/res/` ships six ROMs: `LUMINARY131.ROM` and `RETREAD50.ROM`
from virtualagc module dumps, `VALIDATION.ROM`, assembled with
`yaYUL --simulation` and byte-reproducible (md5 above), and
`COMANCHE055.ROM`, `LUMINARY099.ROM`, `LUMINARY116.ROM` pinned for the
software ports. `scripts/fetch_roms.sh` documents provenance.

## Software rewrite

The AGC *software* itself is being ported PAL-to-Rust in this
workspace: `comanche055-rs`, `luminary099-rs`, `luminary116-rs`, and the
shared `agc-sw-support` crate, assembled by `yayul-rs` (Rust port of
yaYUL). Conventions and the differential-test pattern (Rust port vs the
original assembly running under a real rope on this emulator) are in
[docs/SOFTWARE_REWRITE.md](docs/SOFTWARE_REWRITE.md); the routine-level
census (774 labels ported+ROM-diffed) is in
[docs/PORTING_LEDGER.md](docs/PORTING_LEDGER.md). Pilot routine:
`LODSAMPT`, the V16 N65 UPTIME sampler — 16/16 vectors byte-exact.

## Resources

- [Upstream pin](UPSTREAM.md) — this port tracks
  [virtualagc/virtualagc](https://github.com/virtualagc/virtualagc)
  `master`, currently pinned at `357ffb6` (2026-12-18); the drift audit
  and re-sync recipe live there.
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
