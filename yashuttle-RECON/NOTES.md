# yaShuttle / yaGPC2 — recon for increments 2+ (ragc #48 row 13, batch sw-149)

Recon only, no Rust. Source: stock tree `~/workspace/virtualagc/yaShuttle` (READ-ONLY).
Convention precedent: pultorak-rs NOTES.md (stock-as-oracle) + jWiz evidence-skip
(batch 119, issue #48 body): GUI/widget shells with no deterministic core are
documented and skipped, not ported.

Headline: yaGPC2/src = 55,347 LoC C (98 .c/.h files + 414 LoC win32-only shims).
yaGPC2 is itself a C port of the JS simulator `gpc` (`node dist/gpc.js run`), and
test/gen_*.cjs harvest its fixture goldens from that JS reference. The stock C
binary already carries 59 byte-golden .txt outputs (test/fixtures/*_golden.txt) —
a Rust port gets a two-level oracle chain for free: Rust-vs-stock-C byte goldens,
and the .cjs fixtures pin stock-vs-JS.

## 1. Module map — yaGPC2/src, ledger order

Tier names per the #48 row-13 ledger: floatIBM FP -> timing -> IOP/BCENet ->
MDM/discretes -> halUCP/gpcops -> symtab/debugger. LoC = .c + .h from `wc -l`.

### Ledger tiers

| tier | files | LoC | what | coupling | verdict |
|---|---|---|---|---|---|
| T1 floatIBM FP | floatIBM, q31 | 791+108 | 56-bit IBM float (BigInt-replica via int64, no __int128), Q31 fixed | math.h only | PORT — cheapest tier; .cjs-harvested fixtures + kills already exist in test/ |
| T1 deps | regmem 341, util 224, strfmt 112, busword.h 23, ebcdic 66 | 766 | Register/Memory primitives, packed-bit collapse, pad/trunc formatting, EBCDIC tables | standalone | PORT with T1 (each already fixture-golden in test/) |
| T2 timing | timing | 813 | OBJECTGE.xpl EXECUTION_TIMES port: INST-indexed tables -> 95-entry TIMES() strings | envcache getenv only | PORT — pure table+lookup |
| T3 IOP | iop, iop_bce_instr, iop_msc_instr, fcbustable.h | 3729+830+1148+141 | BCE/MSC IOP processors, bus programs, MIA | cpu, discretes, compat (monotonic clock) | PORT — 3 fixture decks (bce/msc/exec_processors) exist |
| T3 BCENet | bcenet_framer 562, bcenet_transport 1284, win32/ 414 | 2260 | UDP-multicast bus bridge, TX thread (pthread), Winsock shims | sockets, threads, wall clock; only under --bce-network | EVIDENCE-SKIP — no byte determinism (sockets/threads/pacing); co-run harness talks to stock via .fcm/.golden, not the wire |
| T4 MDM/discretes | mdmdev | 2726 | MDM/IDP/CAM device over multicast | sockets, vehdyn reads | PORT-late — deterministic core but needs a bus/clock seam first |
| T4 | discretes | 1383 | GPC discrete-input bus receive (recvmmsg drain), sync-code rotation, staleness | sockets, compat clock, envcache | PORT-late — same seam; note discrete_rotation fixture exists |
| T5 halUCP | halucp | 2651 | HAL/S runtime UCP: READ/WRITE/DATE/CLOCKTIME, error dispatch | host gmtime_r/time (needs clock injection), iohost | PORT — determinism requires injected wall clock |
| T5 | iohost | 218 | HAL/S file channel stdin/stdout/files | stdio | PORT with T5 |
| T5 gpcops | gpcops 262, yaGpcEngineStatus.c 86 | 348 | C-ABI embedding adapters to yaGpcIntegration.h GpcOps shape | engine entry points | EVIDENCE-SKIP — glue for C embedders; a Rust crate exposes a native API instead. Status string byte-identity contract noted only if co-run text needs it |
| T6 symtab | symboltable | 412 | -lnk101.json symbol tables | json.c | DEFER — loader; port when disassembly goldens need names |
| T6 debugger | debugger | 1587 | interactive stdin REPL, poison, trace | readline-ish loop, sourcemap | DOCUMENT-SKIP the REPL (jWiz precedent); the disassembler it rides is in cpu_instr (instr_tostr fixtures) — port that with the CPU tier |
| T6 | sourcemap 299, trace 289 | 588 | HAL source-line mapping JSON; ANSI color tables | json | DEFER / SKIP (trace is display cosmetics) |

### Ledger gap (surprise): the CPU core is not named by any ledger tier

The six tier names never mention cpu/cpu_instr/membus — yet IOP_TEST_DEPS in the
Makefile proves every tier from T2 up links cpu.c + cpu_instr.c + mcm + membus.
Someone must slot the core into the ledger; until then increments treat it as an
unnumbered tier between T2 and T3:

| files | LoC | what | verdict |
|---|---|---|---|
| cpu, cpu_instr, instr.h | 2358+2692+114 | AP-101 CPU, decode/exec, disassembly, program-check/interrupt paths | PORT — biggest single win; cpu_ea/decode/exec/instr_tostr fixture decks already exist |
| mcm 122, membus 152 | 274 | Main Core Memory + halfword bus | PORT (mcm is in the "not in ledger" list in the batch brief but is link-mandatory — flag to ledger owner) |
| schedule | 1663 | TASK/SCHEDULE/WAIT/DEPENDENT mechanics (schedule.h tables) | PORT — test_schedule + test_scheduler.sh (88 golden cases) exist |
| ap101 | 710 | composition struct cpu+iop+mcm+timing | PORT-late trivial |
| main.c | 180 | CLI entry | SKIP |

### Everything NOT in the ledger (all of yaGPC2/src + siblings)

| module | LoC | what | coupling | verdict (increments 2+) |
|---|---|---|---|---|
| run.c (+run.h) | 4675 | batch runner: bus router, pacing (burst/signal, POSIX timers), snapshot save/restore hooks, cmdtrace | everything; sockets, signals, wall clock | EVIDENCE-SKIP — co-run drives the stock binary itself; reimplementing the CLI harness buys nothing |
| opts | 851 | CLI parse + HELP_TEXT captured verbatim from `gpc run --help` for byte-match | — | EVIDENCE-SKIP; steal the help text if the Rust CLI claims parity |
| ageharness | 1469 | AGE = save/restore snapshot codec (JSON), full machine + bus state | json.c, every model header | PORT when snapshot-equivalence is wanted; serde_json replaces json.c in Rust |
| json | 418 | minimal JSON parser | — | SKIP (std lib in Rust) |
| envcache 69, compat 66 | 135 | getenv cache (50 yagpc_* knobs), monotonic clock/sleep | — | SKIP (std/Rust equivalents; keep the knob NAMES as doc) |
| mcm | 122 | (see CPU-core row — link-mandatory despite brief's not-in-ledger list) | — | PORT |
| adtaair | 165 | air-data transducer model, 6 words @25 Hz | vehdyn | PORT with MDM-model tier |
| eiumodel (brief's "eumodel") | 419 | SSME EIU valve/launch-sequence model | FSSR/SOP-sourced constants | PORT with model tier |
| deumodel | 929 | DUs / keyboard protocol (port of meds/deuUnit.coffee) | busword | PORT with model tier (or skip until DSKY goldens exist) |
| iccmodel | 913 | intercomputer bus ICC queue + overflow policy | compat, envcache | PORT — test_icc_queue exists |
| lpsmodel | 395 | Launch Processing System on launch data bus | — | PORT-low-priority with model tier |
| mtumodel | 2476 | Modular Timing Unit incl pthread-internal pacing, BCD packing | vehdyn (GMT/MET), pthreads | PORT with model tier; strip the pthread path |
| mmumodel | 1468 | mass memory unit over volsource tapes | volsource (7z pipes) | DEFER — needs tape data story first |
| kuradar | 406 | Ku rendezvous radar 10-word MFE reads | vehdyn | PORT with model tier |
| landaids | 535 | MLS + radar altimeters, beacon sites via tools/landing_sites.py file | vehdyn, eiumodel | PORT with model tier |
| startrk | 902 | star trackers, FOV test, aberration, catalog (startable.h 108 table) | vehdyn | PORT with model tier |
| mecmodel 169, valvemodel 284 | 453 | MECs, propulsion valves/vent doors via discretes | discretes I/O bits | PORT with model tier |
| vehicle | 1859 | vehicle/bus composition layer | bcenet, mdmdev | EVIDENCE-SKIP with run.c (composition of skipped pieces) |
| vehdyn | 4266 | full flight-dynamics sim (gravity, RCS, drag vs flight data) | physics, envcache | EVIDENCE-SKIP — not GPC logic; separate product, float-physics goldens are yaShuttle-internal |
| physics | 527 | orbits/gravity helpers | — | EVIDENCE-SKIP with vehdyn |
| entryaero.h | 2779 | entry aero data tables | vehdyn | DATA with vehdyn skip |
| volsource | 461 | encrypted 7z volume reader (pipes 7z subprocess) | subprocess | EVIDENCE-SKIP — data pipeline, not emulation |
| rtpacer | 546 | real-time pacing of idle waits | wall clock | EVIDENCE-SKIP |
| yaHALMAT2/ | 26,911 C | separate HAL/S interpreter engine | shared yaGpcIntegration.h | OUT OF SCOPE row-13 — its own ledger row |
| yaHAL-S/, "Source Code/" | data (4.4 MB / 31 MB: 667 .xpl, 509 .asm, 245 .c, 114 .hal + manuals) | original compiler/toolchain sources + docs | — | DATA — parity = pinned files present, not code (per #48 "not module rewrites") |
| yaGpcIntegration/ | 1 header + Makefile + 2 sample C programs | byte-for-byte embed contract shared by yaGPC2+yaHALMAT2 | — | DATA/contract; samples are the co-run embed examples |
| yagpc2-yahalmat2-issues.db | 496 KB SQLite | project issue ledger | — | DATA |

## 2. GUI / document-skip inventory (jWiz precedent, one line each)

- **discretePanel/** — Python 3 + **tkinter, NOT wx** (record corrected: the only
  "wx" grep hits are a GLSL shader vector in portview.py:2956 and window-coordinate
  locals in windowLayout.py; `grep -l "import wx" *.py` = zero hits). ~53,000 LoC
  py + 3,150 py portview/ + 18 MB incl encrypted OI340700-*.7z tapes — EVIDENCE-SKIP:
  GUI + run orchestration, no deterministic core.
- **panelO6/** — 12,893 LoC tkinter glass-cockpit (panelO6.py, MEDS2.py display
  sim, stsKeyboard.py, panelO6-paddle.py) — EVIDENCE-SKIP.
- **shuttleCrewInterface.py** — 440 LoC crew-script GUI driver — EVIDENCE-SKIP.
- **yaPASS.py** — 116 LoC launcher wrapper — EVIDENCE-SKIP.
- **images** (arrow.png, knob.png, MDU.jpg, philips screw head.png,
  ShuttleKeyboard600.jpg) — GUI texture assets — EVIDENCE-SKIP.

## 3. 'ported/' is not a port

ported/ = 203 files: 191 .py + 3 .json + 2 .sh + 2 .md + 3 .hal + 1 PROCS/CURRENT + 1 .txt.
The 3 .json (ACCESS.json, ERRORLIB.json, TEMPLIB.json) are PASS-library DATA; the
191 .py are the author's legacy development-time Python port of HAL/S-FC PASS1
compiler tooling, explicitly superseded by the HALSFC/ folder per ported/README.md.
Nothing in yaGPC2 links or reads any of it at runtime (the 3 .hal include HELLO.hal,
the provenance source of test fixture hello.fcm). State: PASS-library JSON data +
legacy dev tooling, not a port — no parity work owed.

## 4. Dead-code census

- **SVC latch arm: DEAD, confirmed** — but the arm lives in cpu.c, not discretes.c
  (preamble wording corrected): `IntPending.svc` (cpu.h:28) is never set true
  anywhere in src/ (grep of every `intPending.* = true` writes: age, clk1, clk2,
  ext3, ext4, instrMonitor, iopGrp1/2, iopProg, machineCheck, programCheck — no svc).
  cpu.c:362-366 (swap PSW to 0x0058/0x005c) and the cpu.c:1522 pending-test are
  unreachable. The LIVE SVC path is synchronous: exec_SVC (cpu_instr.c:1908) ->
  t->svcNote, wired in run.c:1319-1320 to discretes_note_svc (discretes.c:464),
  which IS live (sync diagnostics only).
- Other obviously-dead/vestigial arms worth recording, all already self-documented
  upstream: `desc.longdisp` never set by any real instruction (cpu_instr.c:2515,
  "dead code, not ported"); cpu.c:1636/1672 arms annotated "unreachable from
  `gpc run`" (upstream JS guards them); deumodel.c:157/187 — model reported PL
  forever, ACK/KYBD MSG bits never set.
- Recommendation: when the Rust port reaches each site, simply omit the arm and
  note it in the module's NOTES section. Do NOT manufacture fake poison kills for
  unreachable code — nothing to observe.

## 5. Build-graph truth for a headless co-run harness

No configure script. One GNU Makefile (Linux/macOS/MSYS2) + NMakefile (MSVC).
Facts a future harness must reproduce:

- CC: `clang` if on PATH, else `gcc` (Makefile `$(origin CC)` dance; overridable).
- CFLAGS: `-std=c11 -Wall -Wextra -Werror=format -O2 -g -I../yaGpcIntegration`
  plus two compile/link probes: `-DHAVE_POSIX_TIMERS` (adds `-lrt` only if needed)
  and `-DHAVE_PTHREADS -pthread`. LDLIBS: `-lm` (+ `-lrt -pthread` when probed).
- Include contract: `../yaGpcIntegration/yaGpcIntegration.h` is mandatory on the
  include path (no local copy in src/).
- Objects: `build/%.o` from the flat glob `src/*.c` (98 files -> src/win32/*.c is
  NOT globbed; it is NMakefile-only Winsock shims). `yaGPC2` = all objects +
  main.o; `libyaGPC2.a` = all objects EXCEPT main.o (the embedding surface;
  gpcops.c is its documented entry). Headless: plain `make CC=gcc` produces
  ./yaGPC2 with no display, no network requirement (sockets only open under
  --bce-network / discrete-panel flags).
- Co-run golden loop already exists in-tree: `./yaGPC2 <prog>.fcm` (with matching
  `<prog>-lnk101.json` symbol table) byte-diffs against `<prog>_golden.txt`, driven
  by test_debugger.sh (7 cases), test_random.sh (4), test_rtl.sh (5),
  test_io_read.sh, test_scheduler.sh (88 run_case incl burst/signal pacing arms).

### Verified on this machine (2026-12-14, gcc 13, Ubuntu)

`cp -r yaGPC2 yaGpcIntegration <root>/` as SIBLINGS (the `-I../yaGpcIntegration`
path is a layout requirement, not optional — first build attempt without the
sibling dir fails on `yaGpcIntegration.h`), then plain `make CC=gcc -j8`: clean
build, probes both yes (`-DHAVE_POSIX_TIMERS -DHAVE_PTHREADS -pthread`, no `-lrt`
needed on this glibc), 49 objects + main.o -> `./yaGPC2` + `libyaGPC2.a`.
Golden loop re-proved byte-exact against that fresh build:

```
./yaGPC2 --interactive --no-trace --no-verbose --symbols test/fixtures/countup-lnk101.json \
  --line-width 240 --max-steps 200000 --time-scale 1000000 --pacing burst \
  test/fixtures/countup.fcm | diff -u test/fixtures/countup_golden.txt -   # 0-diff
```
(dartboard.fcm via the test_random.sh flags: also 0-diff.) So the co-run oracle
harness recipe is exactly: stock binary + these flags + the 59 golden pairs.

### "8 stock example programs" — number does NOT check out

No set of exactly 8 example programs exists in the stock tree. Actual inventories
a co-run goldens tier could drive:
- test/fixtures: **62 .fcm programs, 59 _golden.txt goldens, 52 .hal sources** (the
  real byte-golden corpus, incl HELLO/countup/cancel/dartboard/roll/charactercompare/
  remotevectorcopy and the whole scheduler matrix).
- test/example_gpcops_paced_run.c + yaGpcIntegration/samples/{paced_run,
  multi_gpc_demo}.c = 3 embed-API examples.
- "Source Code/BENCH": 13 bench*.hal (need the external HAL/S toolchain to compile;
  not pre-built).
- discretePanel/examples: 34 crew scripts + 11 flights/*.json — full-mission,
  GUI-coupled, not headless-drivable without panelO6/discretePanel.
Recommend the goldens tier = the 59 stock .fcm/golden pairs; if "8" came from an
older survey, correct the ledger row.

## Tier plan for increments 2+ (proposed order)

1. CPU core (cpu, cpu_instr, membus, mcm, instr tables) — biggest LoC, fixtures exist.
2. schedule + timing tiers (both fixture/golden-backed).
3. IOP trio + fcbustable.
4. halUCP + iohost (with injected clock).
5. discretes/mdmdev + device-model tier (mtu/icc/eiu/deu/mtc/valve/kuradar/landaids/
   startrk/adtaair/lps) behind a bus+clock seam.
6. ageharness snapshot codec last, once state layouts are pinned.
Evidence-skip throughout: run.c, opts.c, bcenet/*, win32, vehicle/vehdyn/physics/
entryaero/rtpacer/volsource, gpcops, debugger REPL, all GUI trees, ported/.

## Batch sw-150 — `yaGpcIntegration/` (row 13, integration tier): EVIDENCE-SKIP

**Crate `yashuttle-integration`: not created. Zero portable logic in scope.**
Full inventory of `yaShuttle/yaGpcIntegration/` (8 files, 64 KB, 825 LoC total) —
it is the embed-contract header + build orchestration the recon row-82 line
predicted ("DATA/contract"), not a glue lib. Per-file verdicts:

| file | LoC | verdict | cited evidence |
|---|---|---|---|
| `yaGpcIntegration.h` | 377 | **SKIP — pure contract header, no code** | sha256 `444ba03d6e81b97fc5834024be672faf4b836d1c3b19b2fc59ba4dccc52a6821`. `grep -n '^[a-zA-Z_].*('` excluding typedefs -> exactly ONE line, and it ends `;`: the `gpc_engine_status_message` prototype (l.160). 0 function bodies; the rest is 7 typedef enums/structs, 9 fn typedefs, `extern const GpcOps yaGPC2_ops/yaHALMAT2_ops`, and rationale comments. A Rust "port" today = type decls with no engine implementing them = dead code. The GpcOps trait shape should instead emerge in the future Rust engine crate (T5 gpcops/halUCP tier). |
| `gpc_engine_status_message` impl | — | **NOT IN SCOPE** | `grep -rln` in stock tree -> defined only in `yaGPC2/src/yaGpcEngineStatus.c` + mirrored `yaHALMAT2/src/yaGpcEngineStatus.c` (out-of-scope dirs). Its ~25-entry message table's byte-identity contract is already ledgered at recon T5/row-33; it gets goldens there, not here. |
| `Makefile` | 61 | **SKIP — orchestration only** | Every recipe is `$(MAKE) -C ../yaGPC2|../yaHALMAT2/src` + `cp` of `.a`/binary (ll.38-49); zero compile logic of its own. |
| `NMakefile` | 64 | **SKIP** | Same orchestration for MSVC; self-documents "NOT build-tested on an actual Windows/MSVC machine" + a known-broken yahalmat2 target. |
| `samples/paced_run.c` | 140 | **SKIP — demo driver, no standalone oracle** | Links `libyaGPC2.a` + `libyaHALMAT2.a` (samples/Makefile `LIBS`); output is whatever the two C engines emit. `grep -c clock_gettime|nanosleep|Sleep(|QueryPerformance` -> 9 hits: wall-clock pacing loop, nondeterministic by construction. |
| `samples/multi_gpc_demo.c` | 79 | **SKIP** | Same two-`.a` dependency; round-robins both engines to completion — observable text is engine output, already golden-covered by yaGPC2's 59 fixture pairs, nothing here adds a diffable surface. |
| `samples/Makefile`, `samples/NMakefile` | 52+28 | **SKIP** | cc-link recipes + zlib/posix-timer probes against the copied `.a`s. |
| `.gitignore` | 24 | **SKIP** | Ignore list for copied build artifacts. |

No oracle buildable headlessly against this directory alone (a sample link needs
both sibling engines' libs — yaHALMAT2 outside row 13 entirely), no stdout
contract independent of those engines, so goldens/poison have nothing to pin.
jWiz precedent (batch 119) applied: documented, not ported. No `cargo` run, no
poison matrix this batch — nothing executed, nothing to kill.
