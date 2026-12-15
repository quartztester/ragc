# yaShuttle / yaGPC2 — master recon + outcome doc (ragc #48 row 13, batches sw-149/sw-150)

Recon + port-outcome consolidation. Source: stock tree `~/workspace/virtualagc/yaShuttle` (READ-ONLY).
Convention precedent: pultorak-rs NOTES.md (stock-as-oracle) + jWiz evidence-skip
(batch 119, issue #48 body): GUI/widget shells with no deterministic core are
documented and skipped, not ported.

Headline: yaGPC2/src = 55,347 LoC C (98 .c/.h files + 414 LoC win32-only shims).
yaGPC2 is itself a C port of the JS simulator `gpc` (`node dist/gpc.js run`), and
test/gen_*.cjs harvest its fixture goldens from that JS reference. The stock C
binary already carries 59 byte-golden .txt outputs (test/fixtures/*_golden.txt) —
a Rust port gets a two-level oracle chain for free: Rust-vs-stock-C byte goldens,
and the .cjs fixtures pin stock-vs-JS.

Batch state (refresh #4, master e255b62): every row-13 deliverable is now
MERGED into master — root Cargo.toml carries 25 row-13 yashuttle-* members
(incl. the newly merged yashuttle-cpucore and yashuttle-cputest deck-replay
spine) plus the 2 row-15 HALMAT crates (yashuttle-sysconfigs stays a NOTES-only
SKIP-PHANTOM dir, no member). CI green on master since 6211fc6. Row 15
(yaHALMAT2): H1+H2 merged; H3a+H4 carry origin-branch evidence but are NOT
merged as of e255b62; H3b/H3c split brief merged, no branch on origin. New
sw-152 work (yaasm, rope corpus) is on origin branches, pending merge. The
final section is the consolidated outcome table.

## 1. Module map — yaGPC2/src, ledger order

Tier names per the #48 row-13 ledger: floatIBM FP -> timing -> IOP/BCENet ->
MDM/discretes -> halUCP/gpcops -> symtab/debugger. LoC = .c + .h from `wc -l`.

### Ledger tiers

| tier | files | LoC | what | coupling | verdict |
|---|---|---|---|---|---|
| T1 floatIBM FP | floatIBM, q31 | 791+108 | 56-bit IBM float (BigInt-replica via int64, no __int128), Q31 fixed | math.h only | PORT — cheapest tier; .cjs-harvested fixtures + kills already exist in test/ → done: yashuttle-fp (sw-149-fp) |
| T1 deps | regmem 341, util 224, strfmt 112, busword.h 23, ebcdic 66 | 766 | Register/Memory primitives, packed-bit collapse, pad/trunc formatting, EBCDIC tables | standalone | PORT with T1 (each already fixture-golden in test/) → done: yashuttle-support + yashuttle-bus (sw-150) |
| T2 timing | timing | 813 | OBJECTGE.xpl EXECUTION_TIMES port: INST-indexed tables -> 95-entry TIMES() strings | envcache getenv only | PORT — pure table+lookup → done: yashuttle-timing (sw-149-timing, with schedule) |
| T3 IOP | iop, iop_bce_instr, iop_msc_instr, fcbustable.h | 3729+830+1148+141 | BCE/MSC IOP processors, bus programs, MIA | cpu, discretes, compat (monotonic clock) | PORT — 3 fixture decks (bce/msc/exec_processors) exist → done: yashuttle-iop (sw-149-iop, incl. iohost line semantics) |
| T3 BCENet | bcenet_framer 562, bcenet_transport 1284, win32/ 414 | 2260 | UDP-multicast bus bridge, TX thread (pthread), Winsock shims | sockets, threads, wall clock; only under --bce-network | EVIDENCE-SKIP — no byte determinism (sockets/threads/pacing); co-run harness talks to stock via .fcm/.golden, not the wire → refined+done: yashuttle-bcenet (sw-149-bcenet): framer golden-gated PORTED, transport EVIDENCE-SKIP (ported best-effort, not golden-gated) |
| T4 MDM/discretes | mdmdev | 2726 | MDM/IDP/CAM device over multicast | sockets, vehdyn reads | PORT-late — deterministic core but needs a bus/clock seam first → done: yashuttle-mdm (sw-149-mdm, with discretes) |
| T4 | discretes | 1383 | GPC discrete-input bus receive (recvmmsg drain), sync-code rotation, staleness | sockets, compat clock, envcache | PORT-late — same seam; note discrete_rotation fixture exists → done: yashuttle-mdm (sw-149-mdm) |
| T5 halUCP | halucp | 2651 | HAL/S runtime UCP: READ/WRITE/DATE/CLOCKTIME, error dispatch | host gmtime_r/time (needs clock injection), iohost | PORT — determinism requires injected wall clock → done: yashuttle-halucp (sw-149-halucp) |
| T5 | iohost | 218 | HAL/S file channel stdin/stdout/files | stdio | PORT with T5 → done inside yashuttle-iop (sw-149-iop) |
| T5 gpcops | gpcops 262, yaGpcEngineStatus.c 86 | 348 | C-ABI embedding adapters to yaGpcIntegration.h GpcOps shape | engine entry points | EVIDENCE-SKIP (superseded): sw-149-halucp ported gpcops alongside halucp — status-priority logic is deterministic, so it was ported + goldened, not skipped |
| T6 symtab | symboltable | 412 | -lnk101.json symbol tables | json.c | DEFER — loader; port when disassembly goldens need names → done: yashuttle-symtab (sw-150, merged; +sourcemap/trace + debugger pure-parse seam, poison 72/72 final sweep) |
| T6 debugger | debugger | 1587 | interactive stdin REPL, poison, trace | readline-ish loop, sourcemap | DOCUMENT-SKIP the REPL (jWiz precedent); the disassembler it rides is in cpu_instr (instr_tostr fixtures) — port that with the CPU tier. REPL transcripts are nevertheless preserved as 6 goldens in yashuttle-goldens (sw-150) |
| T6 | sourcemap 299, trace 289 | 588 | HAL source-line mapping JSON; ANSI color tables | json | DEFER / SKIP (trace is display cosmetics) |

### Ledger gap (surprise): the CPU core is not named by any ledger tier

The six tier names never mention cpu/cpu_instr/membus — yet IOP_TEST_DEPS in the
Makefile proves every tier from T2 up links cpu.c + cpu_instr.c + mcm + membus.
Someone must slot the core into the ledger; until then increments treat it as an
unnumbered tier between T2 and T3:

| files | LoC | what | verdict |
|---|---|---|---|
| cpu, cpu_instr, instr.h | 2358+2692+114 | AP-101 CPU, decode/exec, disassembly, program-check/interrupt paths | PORT — biggest single win; cpu_ea/decode/exec/instr_tostr fixture decks already exist → split done: yashuttle-cpuea (EA path, sw-149-cpuea) + yashuttle-decode (decode tables, sw-149-decode); exec-opcode bodies remain (cpucore follow-on, §6) |
| mcm 122, membus 152 | 274 | Main Core Memory + halfword bus | PORT (mcm is in the "not in ledger" list in the batch brief but is link-mandatory — flag to ledger owner) → done: yashuttle-bus (sw-150-bus, with regmem) |
| schedule | 1663 | TASK/SCHEDULE/WAIT/DEPENDENT mechanics (schedule.h tables) | PORT — test_schedule + test_scheduler.sh (88 golden cases) exist → done: yashuttle-timing (sw-149-timing) |
| ap101 | 710 | composition struct cpu+iop+mcm+timing | PORT-late trivial → done: yashuttle-ap101 (sw-150-ap101); "trivial" was wrong — the env-driven diagnostics carry 600+ LoC of observable behavior |
| main.c | 180 | CLI entry | SKIP (opts/CLI parsing itself was ported golden-exact in yashuttle-support) |

### Everything NOT in the ledger (all of yaGPC2/src + siblings)

| module | LoC | what | coupling | verdict (increments 2+) |
|---|---|---|---|---|
| run.c (+run.h) | 4675 | batch runner: bus router, pacing (burst/signal, POSIX timers), snapshot save/restore hooks, cmdtrace | everything; sockets, signals, wall clock | EVIDENCE-SKIP — co-run drives the stock binary itself; reimplementing the CLI harness buys nothing |
| opts | 851 | CLI parse + HELP_TEXT captured verbatim from `gpc run --help` for byte-match | — | EVIDENCE-SKIP (superseded): ported golden-exact in yashuttle-support (46 argv cases, full 241-line help block ×2) |
| ageharness | 1469 | AGE = save/restore snapshot codec (JSON), full machine + bus state | json.c, every model header | PORT when snapshot-equivalence is wanted; serde_json replaces json.c in Rust → done: yashuttle-age (sw-150-age) |
| json | 418 | minimal JSON parser | — | SKIP std lib in Rust → instead ported byte-exact (quirk-pinned) in yashuttle-support, since stock json quirks are observable |
| envcache 69, compat 66 | 135 | getenv cache (50 yagpc_* knobs), monotonic clock/sleep | — | SKIP (std/Rust equivalents; keep the knob NAMES as doc) → the observable knob/pair semantics were goldened in yashuttle-support |
| mcm | 122 | (see CPU-core row — link-mandatory despite brief's not-in-ledger list) | — | PORT → done: yashuttle-bus |
| adtaair | 165 | air-data transducer model, 6 words @25 Hz | vehdyn | PORT with MDM-model tier → done: yashuttle-adta (sw-150-adta) |
| eiumodel (brief's "eumodel") | 419 | SSME EIU valve/launch-sequence model | FSSR/SOP-sourced constants | PORT with model tier → done: yashuttle-models-io (sw-150-models-io) |
| deumodel | 929 | DUs / keyboard protocol (port of meds/deuUnit.coffee) | busword | PORT with model tier (or skip until DSKY goldens exist) → done: yashuttle-models-io |
| iccmodel | 913 | intercomputer bus ICC queue + overflow policy | compat, envcache | PORT — test_icc_queue exists → done: yashuttle-models-io |
| lpsmodel | 395 | Launch Processing System on launch data bus | — | PORT-low-priority with model tier → done: yashuttle-models-io (UDP countdown-socket arms left unported by design) |
| mtumodel | 2476 | Modular Timing Unit incl pthread-internal pacing, BCD packing | vehdyn (GMT/MET), pthreads | PORT with model tier; strip the pthread path → done: yashuttle-models-mem (sw-150-models-mem) |
| mmumodel | 1468 | mass memory unit over volsource tapes | volsource (7z pipes) | DEFER — needs tape data story first → done in-process: yashuttle-models-mem (model logic only; the 7z tape-data pipeline stays skipped) |
| kuradar | 406 | Ku rendezvous radar 10-word MFE reads | vehdyn | PORT with model tier → done: yashuttle-sensors (sw-150-sensors) |
| landaids | 535 | MLS + radar altimeters, beacon sites via tools/landing_sites.py file | vehdyn, eiumodel | PORT with model tier → done: yashuttle-sensors |
| startrk | 902 | star trackers, FOV test, aberration, catalog (startable.h 108 table) | vehdyn | PORT with model tier → done: yashuttle-sensors |
| mecmodel 169, valvemodel 284 | 453 | MECs, propulsion valves/vent doors via discretes | discretes I/O bits | PORT with model tier → done: yashuttle-models-io |
| vehicle | 1859 | vehicle/bus composition layer | bcenet, mdmdev | EVIDENCE-SKIP with run.c (composition of skipped pieces) |
| vehdyn | 4266 | full flight-dynamics sim (gravity, RCS, drag vs flight data) | physics, envcache | EVIDENCE-SKIP (superseded): sw-149-vehdyn found it headless + deterministic (getenv only) → PORTED as yashuttle-vehdyn, stock co-run oracle |
| physics | 527 | orbits/gravity helpers | — | EVIDENCE-SKIP with vehdyn → done inside yashuttle-vehdyn (src/phys.rs: RK4, EGM96 4×4, atmosphere, cannonball drag) |
| entryaero.h | 2779 | entry aero data tables | vehdyn | DATA with vehdyn skip → superseded: dedicated crate yashuttle-entryaero (sw-150) took the DATA + lookup core as the retarget of the phantom "sysconfigs" tier — merged, 24 goldens (dump pins 43,528 values), poison 46/46; the tables also stay mirrored inside yashuttle-vehdyn |
| volsource | 461 | encrypted 7z volume reader (pipes 7z subprocess) | subprocess | EVIDENCE-SKIP — data pipeline, not emulation |
| rtpacer | 546 | real-time pacing of idle waits | wall clock | EVIDENCE-SKIP (superseded): yashuttle-env found the virtual-clock seam headless → PORTED golden-exact, 25 fixtures + poison 36/36 |
| yaHALMAT2/ | 26,911 C | separate HAL/S interpreter engine | shared yaGpcIntegration.h | OUT OF SCOPE row-13 — its own ledger row → recon done on sw-150-halmat2-recon (halmat2-recon/NOTES.md): HALMAT *interpreter* (interp.c 15,054 LoC = 56%), tiers H1–H4 PORT-mappable, run_all.sh = 261-fixture suite. → row 15 OPENED: H1 landed (yashuttle-halmat-loader, sw-151-h1), H2 landed (yashuttle-halmat-math, sw-151-h2 @ 5af7108), H3a interp class-0 in flight (no branch on origin as of 471a213) — see §6 |
| yaAGC-Block1-Pultorak/ | (sibling of yaShuttle) | "new module" claim for row 14 | — | NOT a module — fork of row-12 pultorak-rs. sw-150-pultorak2 recon: pultorak-rs/tests/fixtures/*.hex all SHA-match the fork's files; recommend CLOSE row 14 as duplicate of row 12 (batch 121 @ fc5ab96), caveat: 4 deliberate fork deviations recorded in pultorak2-recon/NOTES.md §4 — recommendation logged, PENDING ledger-owner sign-off |
| yaHAL-S/, "Source Code/" | data (4.4 MB / 31 MB: 667 .xpl, 509 .asm, 245 .c, 114 .hal + manuals) | original compiler/toolchain sources + docs | — | DATA — parity = pinned files present, not code (per #48 "not module rewrites") |
| yaGpcIntegration/ | 8 files, 64 KB, 825 LoC | byte-for-byte embed contract shared by yaGPC2+yaHALMAT2 | — | DATA/contract; samples are the co-run embed examples → EVIDENCE-SKIP finalized (sw-150-integration): yashuttle-integration deliberately NOT created — grep receipts show 0 function bodies in the 377-LoC header (only the `gpc_engine_status_message` prototype); Makefiles are orchestration; samples link both engines' `.a` (yaHALMAT2 out of row 13), so no independent oracle exists. Status-message table's byte contract stays ledgered at T5 |
| yagpc2-yahalmat2-issues.db | 496 KB SQLite | project issue ledger | — | DATA |

## 2. GUI / document-skip inventory (jWiz precedent, one line each)

All finalized EVIDENCE-SKIP by the sw-150-ledger memo (`gui-ported-verdict/NOTES.md`,
fresh counts + grep receipts, 2026-12-14):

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
legacy dev tooling, not a port — no parity work owed. Executed (sw-150): the three
PASS JSONs are pinned with sha256 manifests + normalized byte goldens in
yashuttle-passdata (DATA-PIN crate); the .py corpus stays legacy-skip
(grep: zero runtime consumers — test-side provenance citations only, per gui-ported-verdict §2).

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
  unreachable code — nothing to observe. (Honored fleet-wide: every surviving
  poison mutant in sw-149/sw-150 carries a written unobservability or
  equivalence proof — mdm 3, iop 3, decode 2 — no fake kills claimed.)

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
older survey, correct the ledger row. → executed as yashuttle-goldens (sw-150):
59 goldens = 50 .fcm-stdout pairs + 3 stderr arms (offerror/errordynscope/
errorpertask) + 6 debugger REPL transcripts; superseded by sw-150-datetime,
which pins stock `--date-time-epoch` (no faketime) → 53 ready (byte-0 on stock)
/ 6 blocked (need a not-yet-ported tier; named in manifest.tsv, never silently
skipped).

## 6. Remaining increments (current as of batch sw-150)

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

Done since the original tier plan: T1 fp + support deps, bus backbone, timing +
schedule, IOP trio + iohost, halUCP + gpcops, MDM + discretes, BCENet framer,
vehdyn + physics, ap101 composition, ageharness, all model tiers (adta,
models-io, models-io2 report tier, models-mem, sensors), goldens corpus,
passdata, symtab (+sourcemap/trace + debugger pure-parse seam), env (rtpacer),
entryaero (retarget of the phantom sysconfigs tier). All merged to master
(471a213) and workspace members.

In-flight follow-ons (next PRs, tier plans already sketched in per-crate NOTES):
- **cpucore** — cpu.c exec-opcode bodies + cpu_instr exec side (EA path and decode
  tables already landed via cpuea/decode); instr_tostr/disassembly rides here.
  The deck-replay spine exists as **yashuttle-cputest** on branch `sw-150-cputest`
  (origin, NOT merged as of 471a213): 8 stock-oracle decks byte-0-diff via the
  held decode/cpuea seams, harness poison 11/11 (commit e234389).
- **symtab** — LANDED: yashuttle-symtab merged (poison 72/72 final sweep);
  symbol-named goldens unblocked.
- **env** — LANDED as yashuttle-env (rtpacer pacer + envcache/compat knobs,
  25 fixtures, poison 36/36); remaining yagpc_* knob wiring continues per-tier.
- **sensors follow-on** — remaining sensor seam wiring into the machine
  composition once cpucore executes decks.
- **models-mem-bus follow-ons** — remaining bus/reply-path integration for
  mmu/mtu behind yashuttle-bus.
- Goldens corpus: final split is 53 ready (byte-0) / 6 blocked (manifest.tsv);
  the 6 blocked are the debugger REPL transcripts — document-skip tier per
  yashuttle-goldens/NOTES.md, kept stock-only, never asserted from Rust.
  **Row 15 (yaHALMAT2):** H1 loader landed (yashuttle-halmat-loader: cargo test
  19/19, poison 48/49 + 1 proven-equivalent), H2 values+math landed
  (yashuttle-halmat-math: 14-test suite, poison 33/38 + 5 proven-equivalent),
  **H3a (interp labels + class-0 ops) in flight** — no branch on origin as of
  471a213.

**Next row candidate: yaHALMAT2** — recon complete on sw-150-halmat2-recon
(26,911 LoC HALMAT interpreter; tiers H1 loader/format PORT, H2 values+BFNC math
PORT, H3 interp core PORT, H4 CLI PORT-late / debugger REPL DOCUMENT-SKIP;
run_all.sh 261-fixture local goldens, tests/hal 243 .hal). Row 15 is now open:
H1+H2 merged (see §6/§7), H3a in flight. Row 14 (yaAGC-Block1-Pultorak)
duplicate-of-row-12 close recommendation stands, PENDING ledger-owner sign-off
(see module-map row + pultorak2-recon/NOTES.md §4).

## 7. Batch sw-149/sw-150/sw-152 outcome table

Master consolidated ledger, **refresh #4 as of master e255b62** (merge-queue-6
tip — no queue7 merge or branch visible on origin as of this refresh). Root
Cargo.toml now carries 25 row-13 yashuttle-* members plus the 2 row-15 HALMAT
crates: yashuttle-cpucore (poison 18/18 KILLED, rerun log on master) and the
yashuttle-cputest deck-replay spine (deckreg 1214ce6, member registered 6211fc6)
are MERGED — row 13 has no open deliverable. Of the row-13 poison-matrix crates,
23 are parent-reproduced; bcenet was spot-checked; yashuttle-goldens is DATA
(poison gate N/A). CI green on master since 6211fc6 (runs 49441015141 +
49442498406 success; prior master runs failed). Fleet infra merged in the same
window: poison-harness hygiene A/B/C (24a6cbc, 7703b73, a3f7e77), io2 co_run
ENV_LOCK (99af63b, 6211fc6), reloc-paths (3764566). halmat2-fixtures H5 is
ENABLED (9ad1b58: 9/9 upstream-pinned, see row below). Row 15 (yaHALMAT2):
H1+H2 merged; H3a/H4 have origin-branch evidence but are NOT merged as of
e255b62; H3b/H3c split brief merged (c89411b), no branch on origin yet. Merged
rows below are workspace members and carry their per-crate NOTES.md with full
evidence — tallies are re-cited from those NOTES/log files on master (or on the
cited branch for pending rows).

Poison tallies are now **parent-reproduced**: the parent agent re-ran every
crate's poison matrix independently; the "parent kills" column is that
authoritative result (crate: parent kill count). Verification method column:
every row parent-reproduced except bcenet (spot-checked) and the memo/recon
rows (no poison matrix to reproduce).

| module | crate | branch | verdict | evidence (as written in that crate's NOTES) | parent kills | verification |
|---|---|---|---|---|---|---|
| floatIBM FP | yashuttle-fp | sw-149-fp | PORTED | 13 golden files / 86,520 rows byte-exact vs stock fixtures (chain 73,064/73,064, 0 mismatches); poison 20/20 KILLED, 0 survivors | 20/20 | parent-reproduced |
| timing + schedule | yashuttle-timing | sw-149-timing | PORTED | 11 goldens; poison 24/24 killed, 0 survivors (final rerun) | 24/24 | parent-reproduced |
| CPU EA path (cpu.c addressing) | yashuttle-cpuea | sw-149-cpuea | PORTED | 8 tests = 7 byte-goldens + 1 self-pinned quirk; poison 14/14 KILLED | 14/14 | parent-reproduced |
| instruction decode tables | yashuttle-decode | sw-149-decode | PORTED | 9 tests (5 golden incl full 65536 sweeps + 4 traps), 135 opcodes asserted; poison 11 kill / 2 survive-expected (provably unobservable) | 11/13 + 2 proofs | parent-reproduced |
| IOP (iop/bce/msc) + iohost | yashuttle-iop | sw-149-iop | PORTED | 7 golden tests, stdout+stderr byte-compared, SHA256SUMS pins 14 files (3,236 lines), cargo test 8 pass; poison kills 10/13 — 3 survivors carry written equivalence/dead-arm proofs (P07 confirmed dead stock-side too: zero DMA_WRITE callers in stock) | 10/13 + 3 proofs | parent-reproduced |
| BCENet | yashuttle-bcenet | sw-149-bcenet | PORTED (framer, golden-gated) / EVIDENCE-SKIP (transport, ported best-effort not golden-gated) | cargo test 8 pass — 7 byte-0-diff stock-oracle transcripts + 1 datagram-codec pin; poison = listed recipes, spot-checked (cmd_lo_half_shift killed 5/8) | golden-gated | spot-checked |
| MDM + discretes | yashuttle-mdm | sw-149-mdm | PORTED | probe 19 scenarios, 19 byte-goldens, co_run 19/19 green; poison 22/25 killed, 3 survivors provably-unobservable with proofs | 22/25 + 3 proofs | parent-reproduced |
| halUCP + gpcops | yashuttle-halucp | sw-149-halucp | PORTED | cargo test 7 goldens + 3 unit pins; poison 17/17 killed (rc=101) | 17/17 | parent-reproduced |
| vehdyn + physics (+entryaero DATA) | yashuttle-vehdyn | sw-149-vehdyn | PORTED (recon EVIDENCE-SKIP superseded — headless/deterministic) | cargo test --release: 5 co_run byte-comparisons; poison 15/15 killed, 0 survivors | 15/15 | parent-reproduced |
| support (ebcdic/strfmt/util/json/envcache/compat/opts, canonical PackedBits) | yashuttle-support | sw-150-support | PORTED, complete | 7 goldens byte-exact (ebcdic 512 rows … json 8.0k, opts 3.2k incl full help block); poison 41/41 KILLED | 41/41 | parent-reproduced |
| regmem + mcm + membus backbone | yashuttle-bus | sw-150-bus | PORTED | 10 tests, 2,078 golden lines (busprot 1/3 = stock's deliberate divergence, pinned); poison 40/40 KILLED | 40/40 | parent-reproduced |
| ageharness snapshot codec | yashuttle-age | sw-150-age | PORTED | fresh/legacy snapshot goldens vs real stock archive (gen_goldens regenerates-and-requires); poison 22/22 killed, 0 survived | 22/22 | parent-reproduced |
| adtaair | yashuttle-adta | sw-150-adta | PORTED | 14 goldens (400-line dump + 13 word arms); poison 30/30 killed, 0 survivors | 30/30 | parent-reproduced |
| ap101 composition + diagnostics | yashuttle-ap101 | sw-150-ap101 | PORTED | 21 fixtures byte-for-byte diffed; poison = 21-mutant executable matrix — kill-count gap CLOSED: 21/21 KILLED (log: yashuttle-ap101/logs/sw150_poison.log, head a965b15 after harness fix) | 21/21 | parent-reproduced |
| models-io (eiu/mec/icc/lps/deu/valve) | yashuttle-models-io | sw-150-models-io | PORT, done | 3,703 golden lines (80 KB) byte-for-byte vs stock C; poison 21/21 killed, 0 survivors | 21/21 | parent-reproduced |
| models-mem (mmu + mtu) | yashuttle-models-mem | sw-150-models-mem | PORT, whole | 13 goldens, all byte-0-diff; poison 20 mutants — first run 14/20, six survivors were coverage misses fixed by fixtures | 20/20 | parent-reproduced |
| sensors (kuradar/landaids/startrk) | yashuttle-sensors | sw-150-sensors | PORTED | ~1,950 LoC goldened byte-for-byte vs stock (tests/golden/{ku,la,st}.out); poison 15/15 mutants killed | 15/15 | parent-reproduced |
| stock co-run corpus | yashuttle-goldens | **sw-150-datetime supersedes sw-150-goldens** | DATA (no Rust logic; poison gate N/A) | 59 goldens = 50 .fcm stdout + 3 stderr arms + 6 debugger REPL; **53 ready (byte-0) / 6 blocked**, sums to 59 — determinism via stock `--date-time-epoch` pin, no faketime | N/A (data) | parent-reproduced |
| ported/ PASS JSONs | yashuttle-passdata | sw-150-passdata | DATA-PIN (not a port) | sha256-pinned fixtures + normalized dumps 1/698/6 lines; poison 22/22 killed, 0 survivors | 22/22 | parent-reproduced |
| symboltable + sourcemap/trace + debugger pure-parse seam | yashuttle-symtab | sw-150-symtab | PORTED | 5 golden + 5 unit tests byte-exact (symtab golden 10.4k lines, srcmap 298, trace 147, dbg 47); NOTES: "Final sweep: **KILLED=72/72**" (78 authored → 72 run + call-site proofs) | 72/72 | parent-reproduced (exact match, d226ebf) |
| rtpacer wait-state pacer | yashuttle-env | sw-150-env | PORTED | 25 byte-exact golden scenarios (vs stock-C transcripts); NOTES: "Result: **KILLED=36/36**" | 36/36 | parent-reproduced (exact match, a81e23a) |
| entryaero.h DATA + aero lookup core | yashuttle-entryaero | sw-150-entryaero | PORTED (retarget of the phantom sysconfigs tier) | 24 goldens — `dump` golden bit-pins all 43,528 table values + c1..c14 coefficient scenarios; NOTES: "**46/46 real mutants killed, 0 survivors**" (`smoke_equiv` survives by design) | 46/46 | parent-reproduced (3/3 parent-side green) |
| icc/deu REPORT tier (ICC stderr instrumentation + DEU dumps) | yashuttle-models-io2 | vio2/sw-150-io2 | PORTED | 6 co-run scenarios, 147 golden lines byte-identical; 25-mutant killed-or-proof menu (`oracle/poison.py`) | 25/25 | parent-reproduced (exact match, 2b4c4f8) |
| CPU functional deck-replay spine | yashuttle-cputest | sw-150-cputest — **MERGED** (deckreg 1214ce6 + member registration 6211fc6, master e255b62) | PORTED | all 9 stock-Makefile decks replayed byte-0 vs stock C oracle (20,266 golden lines); cpu-instr-exec deck registered via cpucore seam — `instr_stream.txt` 16,023-line input / 4,001-line golden; poison 12 killed / 0 survivors (`logs/sw150_poison.log` on master) | 12/12 | parent-reproduced (log run from fleet deckreg-merge tree) |
| CPU exec-opcode bodies (cpu.c + cpu_instr exec side) | yashuttle-cpucore | sw-150-cpucore — **MERGED** (via sw-150-deckreg 3777767) | PORTED | check-entry seam + mask-bit/IU-window/hw2 shadow decks, 17 goldens regenerated from stock probe; poison rerun 2026-12-15: anchor preflight 18/18 unique, control green, **18/18 KILLED 0 survivors** (`logs/sw150_cpucore_poison.log`: "ALL MUTANTS KILLED") | 18/18 | parent-reproduced |
| yaHALMAT2 H1 loader/format (**row 15**) | yashuttle-halmat-loader | sw-151-h1 (merged via vh1, verify f456625) | PORTED | `RUST_TEST_THREADS=1 cargo test` 19/19 (13 golden tests / 14 golden files + 6 unit); poison 48/49 killed + 1 proven-equivalent (`st_tabs_6`) | 48/49 + 1 proof | merged-verified |
| yaHALMAT2 H2 values + builtin math (**row 15**) | yashuttle-halmat-math | sw-151-h2 @ 5af7108 (merged 8dc88ba) | PORTED | 14-test suite (5 probe goldens 861 raw-bit lines + 8 HAL replays + 1 corpus pin, 17 HAL byte goldens); poison 33/38 killed + 5 PROVEN EQUIVALENT via stock-vs-stock sweeps | 33/38 + 5 proofs | merged-verified |
| yaHALMAT2 H3a interp labels + class-0 ops (**row 15**) | yashuttle-halmat-loader (extension: `src/interp.rs`) | sw-151-h3a @ 1663e6f — **NOT merged as of e255b62** | IN FLIGHT (branch) | 7 class-0 stock-stdout goldens + BRA-polarity fix; poison 19/19 mutants killed (branch NOTES/log) | 19/19 (branch-side) | pending merge |
| yaHALMAT2 H4 CLI (main.c + debug color) (**row 15**) | yashuttle-halmat-cli (new crate) | sw-151-h4 @ dd8edc6 — **NOT merged as of e255b62** | IN FLIGHT (branch) | stock-oracle byte goldens (color/unescape/start_time corpora); poison 33/33 (branch commit evidence) | 33/33 (branch-side) | pending merge |
| yaHALMAT2 H3b/H3c executable split (**row 15**) | — | no branch on origin as of e255b62 | IN FLIGHT (local only) | split brief with per-class deps + fixture mapping MERGED (c89411b); nothing pushed — the "sw-151-h3b/-h3c in flight" claim is NOT verifiable on origin | N/A | unverified |
| yaHALMAT2 H5 external-data fixtures (**row 15**) | halmat2-fixtures/h5 | sw-151-h5-enable — **MERGED** (9ad1b58 via queue-6) | ENABLED | the 9 previously EVIDENCE-SKIP'd `run_fixture.sh` cases vendored + stock goldens; `provenance.tsv` pins per-file URL+sha256 at `Zaneham/Halmat@e601cc9` (MIT, 1,958 B; 9/9 match); 9/9 byte-stable across two fresh compile+run cycles, 9/9 rc=0, stderr empty | N/A (fixture data) | merged-verified |
| sysconfigs | — (none, deliberately; retarget landed as yashuttle-entryaero above) | sw-150-sysconfigs | SKIP-PHANTOM | named files src/sysconfigs.c/h do not exist in stock tree (cited receipts); NOTES-only dir, no workspace member; NOTES recommended retarget to entryaero.h — executed by yashuttle-entryaero | N/A | memo (no matrix) |
| yaGpcIntegration | — (yashuttle-integration deliberately not created) | sw-150-integration | EVIDENCE-SKIP | 8 files / 825 LoC: header has 0 function bodies (grep receipt), Makefiles orchestration-only, samples need both engines' .a — no buildable oracle, nothing to pin | N/A | memo (no matrix) |
| GUI trees + ported/ .py | — (memo) | sw-150-ledger (gui-ported-verdict/) | EVIDENCE-SKIP | fresh 2026-12-14 counts + grep receipts; tkinter not wx corrected record; ported/ = DATA/legacy-skip, zero runtime consumers | N/A | memo (no matrix) |
| yaHALMAT2 (row 15) | — (recon) | sw-150-halmat2-recon | recon merged; row 15 OPENED | 26,911 LoC interpreter mapped, interp.c 56%; tiers H1–H4 verdicted; run_all.sh = 261 fixture invocations, tests/hal 243 .hal goldens; H1+H2 merged, H3a/H4 pending merge (rows above), H5 fixtures enabled (row above) | N/A | memo (no matrix) |
| yaAGC-Block1-Pultorak (row 14) | — (memo) | sw-150-pultorak2 | EVIDENCE-SKIP as new module | fork of row-12 module; all 9 pultorak-rs fixture .hex SHA-match fork files; recommend CLOSE row 14 duplicate of row 12, caveat = 4 deliberate fork deviations (§4); **pending ledger-owner sign-off** | N/A | memo (no matrix) |
| yaASM (Gemini OBC assembler, batch sw-152) | yaasm-rs | sw-152-yaasm @ 17d9ad9 — **NOT merged as of e255b62** | PORTED (branch) | stock-C oracle byte goldens vs `oracle/stock/yaASM.c`: 24 goldens = 15 deck + 9 invocation; poison log verdict "49 killed, 0 survived" (`yaasm-rs/logs/sw152_poison_yaasm.log`) | 49/49 (branch-side) | pending merge |
| rope corpus pin (batch sw-152) | ragc-ropes corpus | sw-152-ropes-pin @ 50f8db6 (sibling variants sw-152-ropes @ ade2888, sw-152-rope-pin @ 684c498) — **NOT merged as of e255b62** | DATA-PIN (branch) | 57 `.bin` corpus files added under `ragc-ropes/` (+ pinned-corpus harness test) | N/A (data) | pending merge |
| LVDC asm half-1 (batch sw-152) | — | no branch on origin as of e255b62 | IN FLIGHT (local only) | nothing on origin to cite — the "lvdcasm half-1 in flight" claim is NOT verifiable on origin | N/A | unverified |
