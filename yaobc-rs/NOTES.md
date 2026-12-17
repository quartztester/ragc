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
disposition for the folder. Docs-only change; no code, tests, or
fixture touched.

## GeminiCatchUp program corpus pin (sw-176, #48 DATA row)

Pinned the stock `GeminiCatchUpandRendezvousProgram/` folder verbatim into
`testdata/geminicatchup/` (35 files: 20 `.f` FORTRAN IV + 10 `.s` IBM
7090/7094 BAL + 4 `.c` + Makefile; 134,923 B, 3,868 code LoC) with a
`provenance.tsv` sha256 ledger (path/bytes/sha256/upstream/loc/what_it_is,
ragc-ropes `lm131r1` pattern). All 35 sha256s match the gemini-audit/NOTES.md
table (stock @ f5e749fa9e5b) byte-for-byte; `tests/gemini_corpus.rs`
recomputes every hash + size + line count on `cargo test` (dependency-free,
same as ragc-ropes/tests/rope_dump_corpus.rs).

Provenance-only pin per gemini-audit (this is the "provenance-only pin
available on request" of yashuttle-RECON/LEDGER-PASS.md §3a): the corpus is
the 1965 Gemini 7/6 ground simulation for the IBM 7090/7094 — the yaobc-rs
OBC runtime consumes none of it and no `.obc` is derivable (the `.s` files
are IBM BAL, not OBC asm). The Gemini-OBC pair-fixture tier therefore stays
as documented above: `yaasm-rs/tests/decks/GEMINI_EXECUTOR_and_REENTRY_CODE-original.obc`
+ stock-gcc goldens; 0 new yaasm fixtures added here (L4: don't duplicate).
