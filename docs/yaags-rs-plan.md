# yaags-rs feasibility plan (batch 103 recon, tracker #47)

Recon of `yaAGS/` (VirtualAGC pinned tree) for the next increment:
`yaAGS -> yaags-rs (separate CPU)` — the LM Abort Guidance System
simulator, emulating the AEA CPU (not the AGC CPU).

## Stock-build verdict: FEASIBLE (proven on this box, 2026-12-13)

Single `gcc -O0` invocation, exit 0, binary runs:

```
cd <tree>/yaAGS
gcc -O0 -o yaAGS mainAGS.c symbol_table.c nbfgets.c \
    aea_engine.c aea_engine_init.c DebuggerHookAGS.c SocketAPI_AGS.c \
    ../yaAGC/NormalizeSourceName.c ../yaAGC/agc_utilities.c \
    ../yaAGC/rfopen.c ../yaAGC/SocketAPI.c \
    ../yaAGC/agc_engine.c ../yaAGC/Backtrace.c \
    -I../yaAGC -DNVER='"sw130-recon"' -lm -lpthread
```

- **ncurses-free core claim: CONFIRMED.** Zero `curses` references in
  any yaAGS `.c/.h`; the only TTY-ish dep is GNU `readline` (headers
  present here), used solely by `mainAGS.c` REPL — not by the engine.
- The stock CMake split is `yaAGS` bin + `libyaAGS` lib
  (`aea_engine_init.c aea_engine.c DebuggerHookAGS.c SocketAPI_AGS.c`);
  the lib tier needs no readline.
- Link-chain gotcha: `SocketAPI.c`'s generic channel hooks require
  `agc_engine.c` (which is also the `AGC_ENGINE_C` data-defs TU). Do
  NOT add a second defs TU (duplicate `Sbuffer`/`Clients` symbols).
- `--silent` does not exist; options are only
  `--help --debug --debug-deda --core=F --symtab=F`.

## .c file -> planned Rust module (yaags-rs)

| stock C | LOC | plan |
|---|---|---|
| `aea_engine.c` | 1095 | `aea::cpu` — AEA register set, instruction decode/exec, timing chain. THE core. |
| `aea_engine_init.c` | 238 | `aea::init` — engine struct lifecycle + `--core` load via `rfopen` |
| `nbfgets.c` | 267 | `ropes::lemap_listing` — LEMAP listing reader feeding `--symtab` |
| `symbol_table.c` | 1107 | `symtab` — reuses the `yayul-rs` symtab/`agc_symtab` pattern (same C module family yaAGC uses) |
| `DebuggerHookAGS.c` | 1110 | `debugger` increment-N+1 (REPL commands; defer) |
| `SocketAPI_AGS.c` | 317 | `socket_api` — client-server protocol + `ChannelInput/OutputAGS`, DEDA parsing (increment N+1; needed for co-sim) |
| `mainAGS.c` | 324 | `bin/yaags-cli` — CLI arg surface; readline REPL replaced by plain stdin loop |
| `Backtrace.c`, `ParseSocket.c` | — | debugger-only; defer |

AEA instruction semantics are a fresh table (opcodes 6-bit, 15-bit words
in 18-bit cells, GPRs A/B/C/X/Y, 8K core rope) — ragc-core's AGC engine
transfers structurally (banked mem, instruction fetch cycle) but the
decode table must come from `aea_engine.c` + the AEA Programming
Reference, exactly like the yaAGC engine tier was done (sw-107..115
pattern).

## Test inputs (inventory on the pinned tree)

- **No real AGS mission ROM is shipped.** No `.txt/.bin` AGS ropes under
  any Luminary/Colossus dir (those are AGC), none in `Contributed/`.
- The one runnable program: `yaLEMAP/SampleCodeAGS.{aea,binsource}` —
  Appendix A program of the AEA Programming Reference (Stiverson 1966).
- Core binary generation proven here: `binLEMAP` builds standalone
  (`gcc -O0 binLEMAP.c -lm`), then
  `binLEMAP < SampleCodeAGS.binsource > SampleCodeAGS.bin` (16 KiB =
  8192 x 2-byte little-endian, 16384 octal lines input).
- `yaLEMAP` (the AGS assembler) needs yaYUL's `agc_symtab.c` cluster;
  it's museum-tier on #47 — treat it as oracle-side tooling only, like
  oct2bin was for Tools.
- `Contributed/LM_Simulator` contains AGS-adjacent DEDA wiring docs for
  later DEDA-model work.

## Differential oracle plan (for the next batch)

1. **Golden instruction trace (primary, increment-1 gate).**
   Stock `yaAGS --core=SampleCodeAGS.bin` free-runs with per-instruction
   trace on stdout; two runs share a byte-identical prefix (verified —
   only the wall-clock cutoff differs). Golden = first N lines
   (pattern = `retread50_golden_trace.rs`: bounded window + watchdog
   assert). yaags-rs must reproduce the trace bytes for the same
   bounded step count. Fixtures to commit: `SampleCodeAGS.binsource`
   sha + generated `.bin` sha + golden prefix.
2. **Unit-level decode tables.** For each AEA opcode class, synthetic
   1-word programs at a known address; stock trace lines give the
   register/PC deltas; byte-diff vs the Rust engine (the sw-2c
   synthetic-probe discipline, IR-latching caveat does not apply —
   different engine — but pin the decode via the stock printed
   `opcode` column first).
3. **Mutation kills.** One poison per ported opcode family reaching an
   asserted sink in the golden/unit test, per the standard gate.
4. **Later increments:** socket-level co-run vs `SocketAPI_AGS`
   (DEDA discrete injection) once `yaags-rs` speaks the client-server
   protocol — oracle = stock binary on the same scripted input stream.

## Open questions / risks

- Sample program hits "Unassigned opcode" fast (it's a fragment); trace
  coverage of assigned opcodes is thin → supplement with hand-assembled
  words via raw octal edits of the binsource (no LEMAP needed).
- Timing chain (`real-time` vs free-run) needs a decision before any
  co-sim tier; bounded-step mode exists in the engine (`Pulse`-style).

## Increment-1 status (batch 104, sw-131): LANDED

- `yaags-rs/` crate: full `aea_engine.c` interpreter port (incl. I/O +
  timing chain) + `aea_engine_init` loader, in `src/lib.rs`.
- Golden harness `oracle/aea_probe.c` (stock engine verbatim + silent
  stubs, dsky-rs pattern); golden = 205-step window on
  `fixtures/SampleCodeAGS.bin` (full reachable reach + one complete
  99-step program cycle). Co-run byte-diff: **0 diff**. 15 mutation
  kills; dormant-tier + masked poison list in `yaags-rs/NOTES.md`.
- FORMAT GOTCHA (correction to this doc's recon): the generated
  binLEMAP.bin is 16384 bytes = 2-byte halves, but stock
  `aea_engine_init` reads 4-byte records → only words 0..010000 load.
  Harmless for this fixture; replicated exactly.
- Increment 2 = wake the dormant opcode/I/O/20ms tiers via synthetic
  one-word probes or an extended fixture (see NOTES.md "next").

## Increment-2 status (batch 105, sw-132): LANDED

- Wake tier: synthetic `fixtures/wake.bin` (hand-assembled words,
  native 4-byte records through the same loader path) + 1408-step
  golden = PC=06000 rule, 20 ms test-failure output, 10 us halt arm,
  20 ms halt-clear sub-arm, and the whole dormant opcode set woken +
  killed (22 kills; 2 documented equivalent-mutant anchors in
  NOTES.md). Co-run 0-diff first try, like increment 1.
- `MakeCoreDumpAGS` + CoreDump load path ported, byte-differential +
  reload-failure differential (stock dump is NOT reloadable: era
  loop bound NUM_IO vs loader's 04000 → RetVal 5 partial apply —
  replicated, pinned). 4 kills.
- CLI: `src/bin/yaags-cli.rs` vs stock `yaAGS` binary, 11-case goldens
  (banner build-stamp line normalized). The recon's assumed flags
  (`nonrealtime`, `--opcode-trace`) do NOT exist in mainAGS.c; full
  real surface + rfopen `--core=` fallback quirk pinned. 4 kills.
- Increment 3 = SocketAPI_AGS co-sim tier + debugger/symtab tiers
  (module "done" bar); yaDEDA-2 pairing out of scope.

## Increment 3 (landed) + increment 4 delta

- `symbol_table.c` + `nbfgets.c` + `NormalizeSourceName.c` ->
  `src/symtab.rs`. `symtab_diff` 0-diff vs stock-linking
  `oracle/symtab_probe.c` over a real yaLEMAP-built `.symtab`. 14 kills.
- `DebuggerHookAGS.c` -> `src/debugger.rs`, stdin-scriptable REPL;
  `debugger_diff` replays `fixtures/syn2/session.txt` (42 commands)
  0-diff vs `oracle/debugger_probe.c` under `DebugModeAGS=2`. 5 kills.
  Hooked at the stock call site via `Aea::step_ex` + the six
  `AddBacktraceAGS` opcode branches + debug-mode writeback message.
  GUI/ncurses documented-skip: the stock AGS debugger is plain
  stdin/stdout (`nbfgets`); curses lives only in the out-of-scope
  `yaDEDA-2.c`.
- `SocketAPI_AGS.c` -> `src/socket.rs`. Not a yaagc-protocol server:
  4-byte AGS IO packet consumer + DEDA shift-register interception,
  no accept loop in the file. Whole tier fits the minimal co-sim
  shape (codec + `channel_input_ags` + `FrameSink`). `socket_diff`
  0-diff vs `oracle/socket_probe.c` (stock `SocketAPI_AGS.c` +
  `agc_utilities.c`, `-Drecv/-Dsend/-Dclose` shims) over 32 scripted
  passes covering all 8 opcode branches, signature resync, hangup,
  DEDA ENTR/READOUT buffering. 8 kills.
- Named gap (not a checkbox gap): TCP transport from
  `yaAGC/SocketAPI.c` (`EstablishSocket`, listen/accept,
  `UpdateAeaPeripheralConnect`, `--periph=`) is not ported, so
  yaags-cli still cannot speak the AGS wire protocol over a socket.
  Pure plumbing, no simulator state. Delta if ever needed: bind /
  listen / accept -> `Cosim::clients[].socket`, swap the in-memory
  `rx` queue for `read()`, call `channel_input_ags` once per
  `Aea::step_ex`.
- Increment 4 delta = that transport item only, plus yaDEDA-2
  terminal pairing (separate museum-tier program per #47 policy).
  Nothing else remains open in the yaAGS module.
