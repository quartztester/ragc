# yalvdc-rs feasibility plan + increment-1 record (batch 107, tracker #47)

Recon of `yaLVDC/` (VirtualAGC pinned tree): the LVDC/PTC CPU
emulator — a separate CPU family (28-bit data words, 13-bit
instructions, triple/duplex modules), NOT the AGC/AEA set.

## Stock-build verdict: FEASIBLE (proven on this box, 2026-12-13)

```
gcc -O0 -o yaLVDC debug.c parseCommandLineArguments.c readAssemblies.c \
    runOneInstruction.c yaLVDC.c gdbInterface.c processInterruptsAndIO.c \
    readWriteCore.c virtualWire.c -lm        # exit 0 (CMake SOURCE list)
```

- Zero readline/curses anywhere; only `unistd`/`sys/socket` in
  yaLVDC.c/virtualWire.c/processInterruptsAndIO.c. `lvdcTelemetryDecoder.c`
  is NOT part of the binary (CMake excludes it; the Makefile's `*.c`
  wildcard would wrongly include it).
- Engine-extractable claim CONFIRMED: `runOneInstruction.c` mutates only
  `state` (+ `cycleCount` for PIO logging); the socket tier is isolated
  behind `virtualWire.c` via the single call `pendingVirtualWireActivity()`
  from `processInterruptsAndIO.c`.

## .c file -> planned Rust module (yalvdc-rs)

| stock C | LOC | plan |
|---|---|---|
| `runOneInstruction.c` | 1233 | `src/engine.rs` — HOP parse, fetch/store, decode/exec, MPY/DIV hw-algos, EXM reenter, checkForInterrupts. THE core. |
| `processInterruptsAndIO.c` | 584 | `src/io.rs` — PTC interrupt-latch/PATN/CIOn tier + LVDA RTC/timer tier. Increment 1 needs the PTC path. |
| `readAssemblies.c` | 735 | `src/loader.rs` — .tsv octal-listing parser (pattern classifier, duplex mirror, conflict prints). .sym/.src are debugger-only. |
| `yaLVDC.c` | 621 | `src/bin/yalvdc-cli.rs` — deferred (main loop + pacing + debugger harness) |
| `gdbInterface.c` | 2040 | debugger increment — deferred |
| `virtualWire.c` | 1187 | peripheral sockets — deferred (stubbed silent in oracle) |
| `readWriteCore.c` | 141 | `state` snapshot file I/O — deferred (probe = cold-start path) |
| `parseCommandLineArguments.c` | 175 | cli flag surface — deferred |
| `debug.c`, `lvdcTelemetryDecoder.c` | — | dev-only / python-side; out of port scope |

## CPU facts (drive-by-diff validated, NOT AGC facts)

- Data word 28-bit stored in int32, 26-bit magnitude + sign bit
  `signMask=0200000000`; `convertDataWordToNative` sign-extends.
- Memory model: `core[8 modules][16 sectors][3 syllables][256 loc]`,
  syllables 0/1 = instruction halves (13-bit, -1=empty sentinel),
  syllable 2 = 28-bit data. Residual addressing (a9=1) → sector 017;
  residual loc `0375` ↔ PQ register, `0376/0377` → hopSaver value.
- PC = 26-bit "HOP constant" (im/is/s/loc + dm/ds data-sector env).
  PTC validity check: `hop & 03300003 == 0`; LVDC: `hop & 0100000 == 0`.
- PTC vs LVDC share the decode tree with op remap: PTC op001=PRS
  (LVDC MPY), op003=RSU (LVDC DIV), op005=CIO (LVDC MPH),
  op015=XOR both, op016 splits on a8/a9 into SHF/CDS/EXM (LVDC) vs
  SHF/CDS (PTC).
- MPY/MPH/DIV simulate the hardware delta algorithms (mpyDelta1/2 radix-4,
  non-restoring DIV with sign shortcut) with mpyDivCount PQ-pend timing.

## Stock test program: PAST (unlike yaAGS, real sources shipped)

`PAST.{tsv,sym,src,listing,lvdc}` = the **PTC ADAPT Self-Test Program**
(assembled `yaASM.py --ptc [--past-bugs]`) → must run with `--ptc`
semantics (`ptc=1`). Fixed under the golden contract:
`PAST.tsv` sha256 `88f6ad3a…2384`, `PAST.sym` `7e8a1b17…d79d`,
`PAST.src` `528f1731…b3cf`.

## Oracle probe (increment 1) — `oracle/lvdc_probe.c` + `build.sh`

Links stock `runOneInstruction.c` + `readAssemblies.c` +
`processInterruptsAndIO.c` VERBATIM; stubs: `pendingVirtualWireActivity()`
→ no-op (only socket touchpoint), probe owns globals `ptc=1, runStepN,
cycleCount, pioLogFile/Flags, printerOctalMode, panelPause`.
Boot replicates stock `main()`: `prsParityDelayCount=100` (memset-wipe
included) → `readAssemblies()` → cold-start (readCore skipped) →
`hopSaver=0; hop=0`. Per-step loop = stock free-run inner loop:
`checkForInterrupts(); runOneInstruction(); processInterruptsAndIO();`.
No pacing, no wall-clock, no kbhit, no debugger.

### Stock-UB finding (oracle-affecting)

`runOneInstruction`'s local `saveLOC` is UNINITIALIZED on every non-branch
instruction and flows into `state.hopSaver` → stored into core via
`STO 776/777`. Observed nondeterministic (stack residue) — run-to-run
diff in the SAV column. Fixed on the oracle side ONLY by compiling the
probe with `gcc -O0 -ftrivial-auto-var-init=zero` (gcc 13.3):
`saveLOC=0` on non-branch. Rust engine mirrors: non-branch ⇒ saveLOC=0.
This is a pinning deviation vs an unknown-garbage stock default;
documented, deliberate.

### Golden: `tests/golden/past_ptc_s92.txt`

94 lines = 92 per-step dump lines + interleaved engine printf + `HALT`
line. Dump contract (per step, aea_probe discipline):
`S %05d HOP=%09o ACC=%09o PQ=%09o SAV=%09o INS=%05o CU=%d CY=%lu
PD=%d MPC=%d IIC=%d CK=%09lo PK=%09lo` — CK = fold-sum of ALL
8×16×3×256 core cells (pins every STO/store), PK = fold of `pio[0..01000)`
(pins every PIO write); PD/MPC/IIC expose the pending-interrupt +
mpyDivCount + inhibit-cycle timing counters directly.
Window = 92 steps ending in the stock halt: step 91 `HOP` loads core
word `004040405` (a PAST test pattern in a data cell) as a HOP constant
→ stock prints `Cannot interpret current instruction address
(HOP=004040405)` and returns nonzero → probe `HALT` line.
Determinism: 2×5000-step runs cmp-clean. Golden stream starts at the
first `S 00001` line (load preamble printfs excluded; Rust loader still
reproduces them for the loader kill, see NOTES).

## Increment-1 result (batch 107) — CLOSED

0-diff achieved on the 92-step PAST PTC window (`past_ptc_s92.txt`).
The step-92 "halt" is stock behavior: the HOP at `2-01-0-202` fetches
empty `5-10-214` and the engine errors out per `runOneInstruction.c` —
PAST.tsv simply does not populate module 5. Window boundary accepted
as-is; three loader divergences fixed en route (classifier `k>5`
`pd++`, `parse_oct` two-sided trim, probe fold mask `0777777777` vs
30-bit engine mask). Mutation kills 6/6.

## Increment-2 delta (next batch)

1. Wider windows: oracle takes any `.tsv` — author micro-programs
   (yaASM.py output or handcrafted tsv) to exercise MPY/MPH/DIV,
   CDS/SHF arms, EXM, TCA/TS, interrupt entry, PRS parity-delay chain,
   CIO 154/174 edges; each window golden + killed.
2. Loader fidelity: C aborts load on wrong-length field / unknown type
   / pattern A-B / checkAddress range — port fatal-abort semantics
   (current port prints-and-continues; unreachable by PAST).
3. `readWriteCore.c` snapshot tier + `--core` boot; CLI surface
   (`--ptc --assembly= --cold-start --core=`) vs stock binary parity.
4. `gdbInterface.c` REPL tier (dsky/yaags debugger pattern).
