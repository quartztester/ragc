# yaobc-rs — yaOBC CPU emulator + yaPanel ENet core port (batch 118)

Tracker: #48 row 6 (`yaOBC`) + #49 (`yaPanel` core). Stock sources:
pinned VirtualAGC `yaOBC/yaOBC.c` + `yaPanel/yaPanel.cpp` (READ-ONLY,
`/home/erik/workspace/agc-tools-virtualagc`). Branch sw-145-obc-panel
off master 5738335.

## Verdicts

| Tier | Verdict | Evidence |
|---|---|---|
| OBC CPU core (all 16 opcodes, HOP-from-contents, PQ countdown, bp/watch macros, HWM) | **ported, golden byte-exact** | `obc_ops` + `obc_drain` goldens vs stock probe |
| enet-HAL protocol state (inbound `R`/`D%02o%1o`/`P%02o` parse, Count/Order int-truncated event queue, drain) | **ported, golden byte-exact** | `obc_queue` + `obc_overflow` (2048-cap drop lines) |
| Transport (enet wire/peer/protocol) | **reuse ladder rung 2** — `enet-rs` on master; stock enetHost rides it 1:1; not reimplemented | protocol twin goldens already on master |
| Snapshot + `.io` files | **ported, golden byte-exact** | `obc_files` (incl. missing-file rc paths) |
| SetCyclesPerTick arithmetic | **ported** | `DUMPCPT` lines in `obc_queue` |
| PRO/CLD MEM+SOCK HAL drivers | **ported** | B-line capture (`P%02o %09o %lu`, `D%02o%c %lu`, `R 0.0`/`S %lu` halt broadcasts) |
| yaPanel TimerEvent RX decoder (yx 030-033/040/041/050-052 only — the *whole* stock yx surface, verified grep) | **ported, golden byte-exact** | `panel_mdr`, `panel_mdk` |
| SendR/SendD/SendP + peer-NULL failure stderr | **ported** | OUT/V lines, `panel_mdk` |
| leftDown/leftUp widget machines (MDK latch gate, power toggles, IVI/PCDP/TRS rotaries+toggles) | **ported, golden byte-exact** | `panel_periph`, `panel_mdk` |
| render-resize integer math | **ported** | `panel_resize`, `panel_init` |
| `yaPanel.coordinates` parser incl. stock `i=i1; i1=i3; i3=i1;` swap bug | **ported verbatim** | `panel_init` F-lines (bh-1 y-flips pinned) |
| Debugger REPL thread, symbol/source listing | **document-skipped** | separate `while(1)` thread over symbol tables; zero state coupling to CPU core (probe drives the CPU with the thread never started, goldens byte-exact) |
| Wall-clock timing loop (`ComputeNeededCycles`, ticks bookkeeping) | **document-skipped** | host-clock nondeterministic; only pure `SetCyclesPerTick` math ported |
| GUI paint compositing, `wxImage` PNG loading, widget `ButtonIsPressed` blits | **document-skipped** | pure drawing — fake-wx shim (sw-144) compiles them to no-ops; no state escapes (DUMP surfaces every decoder-relevant field, all goldens match) |

## Oracle recipe (`oracle/build.sh`)

* **obc_oracle**: stock `yaOBC.c` verbatim (`-Dmain=stock_main`) + real
  vendored libenet. `-Denet_packet_create/host_broadcast/host_flush/
  packet_destroy=shim_*` renames land on the `enet.h` decls in both
  TUs, so `HalSockBroadcastString` emits print `B <string>` and the
  always-NULL file-static `host` is never dereferenced
  (`enet_host_flush(NULL)` would segfault). Inbound parse and main-loop
  drain are transcribed loop drivers (yaOBC.c:2436-2471 / 518-536)
  touching the STOCK queue storage + stock `HalSockEventCmp` qsort.
* **panel_oracle**: stock `yaPanel.cpp` verbatim vs the fake-wx shim
  (sw-144 groundwork + sw-145 scripted hooks: mouse coords, DC size,
  last-constructed panel) + real vendored libenet on loopback. Probe
  plays yaOBC's server side. Verbosity stderr re-injected as `V` lines
  after transport-address noise filtering.
* Determinism pins: `LINKED` lands on the **2nd Tick after LINK**
  (connect-confirm rides the client service; verified ×3). Sends are
  visible at the server only after the NEXT client service → the Rust
  harness mirrors a wire/inflight two-stage queue (`panel_mdk` OUT
  ordering pins it; poison M10 kills the queue).

## Pitfalls paid in gold

1. **Instruction fetch is module-0-pinned and 13-bit**:
   `Binary[0][word&0400 ? RESIDUAL : Page][Syllable][word&0377]`; the
   HOP register's Module field is ignored by fetch. `HOPRAW 000600`
   pins the 0377 truncation on jump targets.
2. **HOP jumps to contents-at-address**, not the address itself.
3. **fscanf trailing `\n` = whitespace class**: the `.io` reader
   (`"PRO %o %o\n"`) consumes the newline; a scanner that stops at `%o`
   desyncs every subsequent line (poison M07).
4. **Event queue comparator is non-transitive** ((int)-truncated
   64-bit subtraction): `Count` ≥ 2^31 sorts "before" small counts, and
   the drain's first-word gate is an **unsigned** compare, so one huge
   Count stalls the whole queue (`obc_queue` DUMPQ pins the glibc-qsort
   permutation; Rust stable-sort matches on these inputs — flagged as
   a known-fragile equivalence if new fixtures perturb it).
5. **PQ countdown lives in bits 28-30** while the display masks
   `BITS26`; MPY/DIV stamp `0x5000_0000` and it decrements per cycle.
6. **Breakpoint/pause flags latch sticky** in the probe path (no stock
   main loop to clear them) — FLG=011 tails after the first hit; the
   goldens pin exactly that.
7. Probe `STEP`/`RUN`/`VERB` are decimal, all addresses/octals are
   octal (`%lo`); the harness `oct()`/`dec()` split mirrors it.

## Poison matrix (sw145_poison.log)

**9/10 killed** (rc=101 + exact FAILED, each sed proven to change the
line, `git checkout --` restore after every row; run against commit
e1f6a67-era tree, ports committed BEFORE the matrix):

M01 decode-shift, M02 hop-word-mask, M03 pro-ClearAcc, M04 sort
truncation, M05 drain `<=`, M06 PQ timer stamp, M07 io trailing-ws,
M08 panel yx-040 branch, M10 wire-lag queue — all KILLED.

M09 (`i3 = i1;` swap-bug line "fixed") **SURVIVED — provably dead
branch**: no line in the pinned `yaPanel.coordinates` has first-X >
second-X (`awk 'NF==5 && $2+0 > $4+0'` → empty), so the stock bug
never fires on the stock data file; the line is kept verbatim anyway
for parity with other coordinate files. Not a coverage gap in the
port — a data-reachability limit of the pinned fixture.

First matrix run (6/10) exposed the M02/M03/M05 fixture gaps; fixed
in the follow-up commit (HOP on the page it fetches, `obc_drain.in`
boundary pair), matrix re-run 9/10.

## Test surface

`cargo test -p yaobc-rs` = 2 golden-differential tests replaying 10
committed fixtures (5 obc + 5 panel) through the pure-Rust ports,
byte-compared against stock-probe `.out` files (each regenerated
×2-identical). No network, no stock tree, no /tmp (snapshot/io files
go to `CARGO_TARGET_TMPDIR`). Workspace: 995 green (993 + 2).

## GeminiCatchUp `.obc` fixtures (q12 L4) — EVIDENCE-SKIP, no new fixtures

L4 asked: assemble the GeminiCatchUp programs with the stock gcc-yaASM
toolchain (yaasm-rs recipe: `yaasm-rs/oracle/build.sh`, verbatim
`yaASM.c`) and pin byte-exact `.obc` fixtures here. Verdict: **not
assemblable — no assemblable source exists; the 7 real stock `.obc`
programs are already byte-covered in yaasm-rs.** No new fixtures, no
duplication.

### 1. `GeminiCatchUpandRendezvousProgram/` (35 files) is not OBC source

1965 **ground-based IBM 7090/7094 simulation** software (Gemini 7/6
catch-up/rendezvous study): 20 FORTRAN II `.f` + 10 IBM 7090/7094 BAL
`.s` + 4 `.c` + Makefile, 134,923 B. Full per-file sha256 inventory +
grep evidence: `gemini-audit/NOTES.md` (sw-152; that memo's FALSE-CLAIM
correction of the #48 DATA row stands — this section closes only the
leftover "optional .obc fixtures" clause).

Exact missing inputs:
- **No `.obc` (or `.yul`/`.cards`/`.ba`) source in the folder** — the
  only stock `.obc` files live under `yaASM/` and `yaPanel/`.
- The 10 `.s` files are **IBM 7090/7094 BAL**, not OBC assembler
  grammar. Demonstrated with the stock probe (gcc, verbatim `yaASM.c`,
  `--input=`): `SELFLD.s` 335 errors / `TCTRL.s` 125 / `MEDP3.s` 126 /
  `MAIN7.f` 1366 — all `Unrecognized operator` class errors, rc=1,
  **zero `yaASM.bin` written** on every file.
- The stock build (folder `Makefile`) **ignores the `.s` files even
  itself** ("replaced by FORTRAN work-alikes in ASM.f"); its only
  runtime is gfortran on sed-transformed `.for` files. No OBC program
  to load, nothing for yaobc-rs (yaOBC emulator core; `Obc` has no
  program-deck loader, see Verdicts table) to consume or pin.
- No stock-provided binary/checksum to goldens against: the folder
  ships none; the only binaries derivable from stock are yaASM outputs
  of the `yaASM/*.obc` sources (item 2, already covered).

### 2. All 7 stock `.obc` programs: already covered byte-exact (yaasm-rs)

Vendored in `yaasm-rs/tests/decks/` sha256-identical to stock (verified
q12 L4), each with stock-gcc-yaASM byte-goldens (`tests/golden/`:
listing/stderr/rc + binary tape where produced; only `ctime` header
normalized), enforced by `tests/goldens.rs` deck-count guard (n=14):

| .obc program (stock dir) | sha256 | yaasm-rs goldens |
|---|---|---|
| Test.obc (yaASM/) | c9118391…d219c05 | lst/err/rc/**bin** |
| Test2.obc (yaASM/) | 9740b22c…e8e8635 | lst/err/rc/**bin** |
| Sample-AldenMinnick.obc (yaASM/) | aebbb989…3634e37b | lst/err/rc/**bin** |
| Sample-CharlieLeist.obc (yaASM/) | 3ecd6ef9…44b61b69 | lst/err/rc (aborts pre-bin) |
| 6444540-B-reimplemented.obc (yaASM/) | e67bcb9f…e40ffda | lst/err/rc/**bin** |
| GEMINI_EXECUTOR_and_REENTRY_CODE-original.obc (yaASM/) | 0cbe2cad…8f180916 | lst/err/rc (aborts pre-bin) |
| MdiuTest.obc (yaPanel/) | f62b8c70…211672f1 | lst/err/rc/**bin** |

Per the L4 instruction ("if already covered there, count as covered,
don't duplicate"), the DATA-row completion closes with **0 new
fixtures**; gemini-audit/NOTES.md §4 row wording remains the #48
disposition for the folder. (Docs-only at sw-152; sw-171 below adds the
machine-guarded full sweep — fixture count still 0.)

### 3. Full per-program sweep, machine-guarded (sw-171, q12 L4 completion)

The §1 bullets spot-checked 4 files with error counts that do not
reproduce; this completes the L4 rule ("per-program documented
evidence-skip, assembler error verbatim, never a silent hole") for all
34 sources and makes the evidence machine-checked.

- `/tmp/halmat2-oracle` has **no** GeminiCatchUp dir
  (`find /tmp/halmat2-oracle -iname '*catchup*'` → empty; tree top =
  `ported/`, `Source Code/`, `XCOM-I/`, `yaGpcIntegration/`, `yaHALMAT2/`).
  Sources used: stock virtualagc checkout @ f5e749fa9e5b
  (`GeminiCatchUpandRendezvousProgram/`, the same commit gemini-audit audited).
- Oracle: stock yaASM, gcc per the `yaasm-rs/oracle/build.sh` precedent
  (vendored `yaASM.c` sha256 33522f25cca7a64b… == stock tree, verbatim).
  Sweep script: `oracle/gen_gemini_obc.py` — env `GEMINI_SRC` +
  `YAASM_ORACLE` (both documented in-script); exits nonzero on ANY FATAL,
  timeout, or ledger deviation **before** writing the manifest; `cargo
  test` needs neither env (committed-manifest tier, goldens-free like
  yaasm-rs/tests/goldens.rs).
- Result: **34/34 program sources (every file except `Makefile`) fail to
  assemble** — rc=1, zero `.obc`/tape output ⇒ **0 new .obc fixtures**,
  confirming the verdict above. Per-program verbatim evidence is committed
  in `tests/fixtures/gemini_obc_manifest.tsv` (source sha256s cross-verify
  gemini-audit §1 exactly; count metric pinned = lines containing
  `: error:` over stdout+stderr — the §1 bullet's 335/125/126/1366 figures
  are not reproducible under any stated metric; this column is, by
  rerunning the generator).
- Guards (`tests/gemini_obc.rs`): `gemini_manifest_no_silent_holes` =
  34-row count assertion + every evidence-skip row must have rc≠0,
  bin=none, verbatim `first_error`; every fixture row must sha256-pin its
  committed tape (`yashuttle_passdata::sha256_hex`, deck_hashes.rs
  precedent). `gemini_fixture_roundtrip` = re-assembly through the stock
  oracle ($YAASM_ORACLE + $GEMINI_SRC, skipped per-case when unset, never
  hard-asserted); the yaobc-decode leg stays document-skipped — `Obc` has
  no program-deck loader (Verdicts table). Vacuously green at 0 fixtures;
  becomes the live byte-exact round-trip the moment the generator's ledger
  check lets a clean assembly through.

| program source | bytes | src sha256 (12…) | rc | bin | : error: lines | first error (verbatim) |
|---|---|---|---|---|---|---|
| AGE.f | 756 | a6aa72963e7b… | 1 | none | 15 | `AGE.f:1: error: Unrecognized operator COPYRIGHT.` |
| ALIGNP.f | 1109 | b09912ad7b11… | 1 | none | 22 | `ALIGNP.f:1: error: Unrecognized operator COPYRIGHT.` |
| ASCENT.f | 894 | e39e4ef4a366… | 1 | none | 16 | `ASCENT.f:1: error: Unrecognized operator COPYRIGHT.` |
| ASM.c | 1145 | 051ee4e5b90d… | 1 | none | 26 | `ASM.c:2: error: Unrecognized operator Copyright:.` |
| BENCH7.f | 13280 | 119a3726a095… | 1 | none | 324 | `BENCH7.f:1: error: Unrecognized operator COPYRIGHT.` |
| DSBENB.s | 985 | 368c1222fa6c… | 1 | none | 19 | `DSBENB.s:1: error: Unrecognized operator COPYRIGHT.` |
| ERRANG.f | 1387 | e6a1660c5f56… | 1 | none | 37 | `ERRANG.f:1: error: Unrecognized operator COPYRIGHT.` |
| GANG.f | 1854 | daad725a63e2… | 1 | none | 52 | `GANG.f:1: error: Unrecognized operator COPYRIGHT.` |
| GEXEC.f | 4212 | 6530c8141a40… | 1 | none | 88 | `GEXEC.f:1: error: Unrecognized operator COPYRIGHT.` |
| GEXECB.f | 4129 | 0a1249212df1… | 1 | none | 79 | `GEXECB.f:1: error: Unrecognized operator COPYRIGHT.` |
| GONOGO.f | 765 | 9cc776dfccc9… | 1 | none | 15 | `GONOGO.f:1: error: Unrecognized operator COPYRIGHT.` |
| HDA7.s | 838 | c6d9c8d64a18… | 1 | none | 15 | `HDA7.s:1: error: Unrecognized operator COPYRIGHT.` |
| HDA9.s | 838 | 16c46fc94a3e… | 1 | none | 15 | `HDA9.s:1: error: Unrecognized operator COPYRIGHT.` |
| IDS.f | 1638 | f7b2a75c57a4… | 1 | none | 53 | `IDS.f:1: error: Unrecognized operator COPYRIGHT.` |
| INSERT.f | 914 | 609d1de58570… | 1 | none | 17 | `INSERT.f:1: error: Unrecognized operator COPYRIGHT.` |
| INTRINSIC.f | 1675 | b622d15f6da8… | 1 | none | 37 | `INTRINSIC.f:1: error: Unrecognized operator COPYRIGHT:.` |
| ISZS.f | 1265 | 5999b8afaddc… | 1 | none | 36 | `ISZS.f:1: error: Unrecognized operator COPYRIGHT.` |
| KEYCN.s | 861 | 8db45e1d0e0a… | 1 | none | 16 | `KEYCN.s:1: error: Unrecognized operator COPYRIGHT.` |
| KEYS.s | 1022 | 73870d05a123… | 1 | none | 23 | `KEYS.s:1: error: Unrecognized operator COPYRIGHT.` |
| LDB6.s | 839 | 4af85a84a0c4… | 1 | none | 15 | `LDB6.s:1: error: Unrecognized operator COPYRIGHT.` |
| MAIN7.f | 38458 | 70cf4ed9b6ab… | 1 | none | 1051 | `MAIN7.f:1: error: Unrecognized operator COPYRIGHT.` |
| MEDP3.c | 13248 | fe12c11a81c9… | 1 | none | 383 | `MEDP3.c:2: error: Unrecognized operator Copyright:.` |
| MEDP3.s | 2980 | 4f875e5939b5… | 1 | none | 81 | `MEDP3.s:1: error: Unrecognized operator COPYRIGHT.` |
| QUANT.f | 968 | a316d49a9b27… | 1 | none | 23 | `QUANT.f:1: error: Unrecognized operator COPYRIGHT.` |
| REENT.f | 892 | c4ad9ab75827… | 1 | none | 16 | `REENT.f:1: error: Unrecognized operator COPYRIGHT.` |
| RNDZ.f | 12210 | 1b5ad5af6b5d… | 1 | none | 398 | `RNDZ.f:1: error: Unrecognized operator COPYRIGHT.` |
| SELFLD.s | 8486 | 57dda14f5ecf… | 1 | none | 219 | `SELFLD.s:1: error: Unrecognized operator COPYRIGHT.` |
| SENSE.c | 2189 | 03bf75411325… | 1 | none | 40 | `SENSE.c:2: error: Unrecognized operator Copyright:.` |
| SKIPN.s | 1415 | c3bbcbbfe86b… | 1 | none | 40 | `SKIPN.s:1: error: Unrecognized operator COPYRIGHT.` |
| STATE.f | 2750 | 33fb178e19f0… | 1 | none | 75 | `STATE.f:1: error: Unrecognized operator COPYRIGHT.` |
| TCTRL.c | 1582 | fdfde0d05f27… | 1 | none | 27 | `TCTRL.c:2: error: Unrecognized operator Copyright:.` |
| TCTRL.s | 3420 | 5bdb63448989… | 1 | none | 84 | `TCTRL.s:1: error: Unrecognized operator COPYRIGHT.` |
| TDPRED.f | 894 | 918dc22d27c6… | 1 | none | 16 | `TDPRED.f:1: error: Unrecognized operator COPYRIGHT.` |
| WAIT5.f | 762 | 560a4e1956b8… | 1 | none | 15 | `WAIT5.f:1: error: Unrecognized operator COPYRIGHT.` |

