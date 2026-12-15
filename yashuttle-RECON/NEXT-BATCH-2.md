# NEXT-BATCH-2 — unmapped stock-tree folders + deepen candidates (#48, sw-153 prep)

Recon only, no Rust. Method: `find -type d` on the stock tree top level (102 dirs,
`.git`/`.github` excluded → 100) and all `yaShuttle` subfolders (2 levels, 36 dirs),
each name diffed against every folder token in `yashuttle-RECON/NOTES.md`,
`NEXT-BATCH.md`, issue #48 body (`gh api repos/quartztester/ragc/issues/48`), and
master crate dirs; PAL `*`-glob row counted as covering its families. LoC = live
`wc -l`/`find` on `$SCRATCH_ROOT/virtualagc` (2026-12-15). NEXT-BATCH rows F–J are
now all actioned/ruled (yaasm ported on `sw-152-yaasm`, lvdcasm waves 1+2 on
`sw-152-lvdcasm`, Gemini DATA row, rope dumps pinned @ acefb98, Contributed
per-subfolder rows posted; HAL/S-FC K = owner ruling pending).

Headline: the stock tree is now **almost fully mapped**. Strict-token diff leaves
one top-level folder (LM131R1) plus five yaShuttle subfolders with no doc token;
all classify DATA/EVIDENCE-SKIP — **no new PORT row among the unmapped stock**.
The real sw-153 value is in **deepening the in-progress ledgers**: yaHALMAT2's
H3b/H3c interp core (~13.4k C LoC measured remaining) and lvdcasm's omitted
`--html` fidelity tier.

## 1. Unmapped stock folders (measured, classified)

| id | folder | size / LoC (receipt) | what it is | verdict + one-line rationale |
|---|---|---|---|---|
| L1 | `LM131R1/` | 1.8 MB, 95 files, 63,871 LoC (`cat *.agc \| wc -l`; 88 `.agc` + Makefile/png/annotation) | LM131 Rev-1 Luminary PAL source drop (BURN BABY BURN master ignition …) | **DATA** — PAL listing tree like its Luminary*/LUM* siblings, which yayul-rs/ragc-ropes consume; the #48 PAL row names `LMY/LUM*` tokens but never `LM131`, so it is literally uncovered. Fix = add token, parity = pinned files present. |
| L2 | `yaShuttle/yaGPC2/tapebuild/` | 116 KB: build.sh 11,350 B + build-oi30.sh 6,390 B + link-and-cut.sh 9,087 B + derive.py 6,494 B (658 LoC total) + source-patches/ + toolchain-patches/ (704 patch lines) + inputs/ (extsyms-13.json, zcon-pool-unlinked.json) | reproduces the OI340700 mass-memory tape volume from source ("Build the OI340700 mass-memory volume from SOURCE, end to end", build.sh header) | **EVIDENCE-SKIP** — tape-data build pipeline for the mmu/volsource tier, already ruled EVIDENCE-SKIP on both sides (volsource skip, models-mem "7z tape-data pipeline stays skipped"); zero Rust runtime consumer. |
| L3 | `yaShuttle/ported/HALINCL/` | 28 `.py` files, 4,935 LoC (`ls \| wc -l`; `cat * \| wc -l`) | HAL include-file emitters (CERRDECL/CERRORS/CHECKDWN/COMROUT…), part of the author's legacy dev-time PASS1 corpus — these 28 are inside ported/'s 191 `.py` recursive count, so the sw-150 legacy-skip count covers them, only the dir name lacked a token | **EVIDENCE-SKIP (legacy-skip, already-ruled set)** — same zero-runtime-consumer grep ruling as ported/ proper; pin the 3 PASS JSONs already landed in yashuttle-passdata, nothing more owed. |
| L4 | `yaShuttle/yaHALMAT2/reengineered-documentation/` + `source-documentation/` | 1.4 MB (182 `.md`) + 2.7 MB | HALMAT2 prose/source docs shipped in-tree | **DATA-DROP memo** — docs, not modules; row 15's parity is the interpreter + fixtures, docs stay pinned-in-tree. |
| L5 | `yaShuttle/discretePanel/textures/` | 96 KB, 2 files (knob/panel images) | GUI texture assets under the discretePanel EVIDENCE-SKIP tree | **EVIDENCE-SKIP** — already named at NOTES §2 "images — GUI texture assets"; subfolder token only. |
| K-sub | `"Source Code"/{BENCH, MISCELLANEOUS, TOOLS.COMPILER.CLIST, TOOLS.PASS.SIMASM, TOOLS.SYSTEM.CLIST, XPL-TWS-1969-03, HAL.HALS.RUNMAC, + 3 manual dirs}` + `ported/PASS1.PROCS/` | constituents of the 31 MB tree already measured in NEXT-BATCH §1 K | HAL/S-FC compiler toolchain + manuals | **owned by row K** (owner decision pending per #48) — do not double-count; when K rules, its row should name these subfolders. |

Also-true note: `Dump`/`Library` appear in naive enumerations only because
`Rope-Module Dump Library` (976 KB, pinned at sw-152-rope-pin @ acefb98) contains
spaces — no separate folders exist. Every other top-level folder has a token in
#48 (module rows or PAL glob row).

## 2. In-progress ledgers worth deepening (honest measured LoC)

Branch fact-check on origin (`git branch -r --merged origin/master`): merged =
`sw-150-cpucore`, `sw-150-cputest`, `sw-151-h3a`, `sw-151-h4`, `sw-151-h5`,
`sw-151-h5-enable`; **unmerged WIP = `sw-152-lvdcasm` (wave 1+2), `sw-152-yaasm`,
`sw-152-ropes-pin`** — no Rust crates for those on master yet.

| id | ledger | remaining (measured) | deepen what |
|---|---|---|---|
| V1 | **yaHALMAT2 H3b** — interp class-1..6 (arith, logic, I/O WRITE/READ, procedures) → `yashuttle-halmat-loader` | interp.c = **15,054** C LoC total (`wc -l`); landed `src/interp.rs` = **1,700** Rust (dispatch + class-0 only) → **13,354 C LoC remaining**, NEXT-BATCH split H3b ≈7k / H3c ≈4k stands as estimate inside that measured envelope | fixtures ready: halmat2-fixtures baseline.tsv now **502 lines** (grew past NEXT-BATCH's 258 via extcorpus/extension), 244 `.hal` under `src/tests/`; stock oracle + shim farm proven (FLEET-ENV v3) |
| V2 | **yaHALMAT2 H3c** — class-7/8 + VAC + SCHEDULE/WAIT + pacing | inside same 13,354 envelope (≈4k est.); needs virtual_time clock-injection seam | highest state risk on row 15; `--time-scale` fixtures exist |
| V3 | **lvdcasm `--html` fidelity** → `lvdcasm-rs` (branch) | wave-1 NOTES omits ~40 `if htmlFile != None` sites ≈**250 LoC** of printLineFields/anchor/colorize logic + `yaASMflowchart2.py` 964 L + `yaASMflowchart.py` 581 L (`wc -l`; 75 html grep hits in yaASM.py+flowchart2) | the `--html` listing branches are output fidelity worth porting (asm101s quirk-pin precedent); `--flowcharts` graphic mode stays EVIDENCE-SKIP candidate per branch NOTES l.120–122 |
| V4 | **lvdcasm/yaasm merge gate** | 0 new LoC — branches sit unmerged on origin | merging unblocks docs/yalvdc-rs-plan.md l.58/116 (assembled-PTC-program inputs) and the Gemini `.obc` fixture loop below |
| V5 | **Gemini `.obc` program goldens** | 7 `.obc` files in tree (`find -name '*.obc'`); 20 `.f` + 10 `.s` Gemini sources in GeminiCatchUp | now that yaasm-rs is ported: assemble GeminiCatchUp sources → pin `.obc` goldens into yaobc-rs fixtures (NEXT-BATCH row H's "optionally … via F" clause, newly actionable) |
| — | goldens blocked-6 | `yashuttle-goldens/manifest.tsv` blocked rows = 6 debugger REPL decks = document-skip | NOT a deepen target — permanently blocked by ruling |
| — | enet next tier (E) | 1,360 C | still hold: owner ruling on row-2 extension outstanding — unchanged from NEXT-BATCH §3 |

## 3. Ranked next batch (parity value / effort, best first)

| rank | id | scope | crate | LoC | value/effort |
|---|---|---|---|---|---|
| 1 | V1 | H3b interp class-1..6 | yashuttle-halmat-loader | ≈7k C of 13,354 measured remaining | **highest** — row 15's product core; biggest fixture corpus (502-line baseline + 244 .hal) already built for it |
| 2 | V2 | H3c class-7/8 + VAC + SCHEDULE/WAIT + pacing (clock seam) | yashuttle-halmat-loader | ≈4k C | high — same row, completes interp.c; risk premium: scheduler state |
| 3 | V4 | merge sw-152-yaasm + sw-152-lvdcasm (parent verify) | — | 0 | cheap unlock — two ported ledgers currently earn nothing while unmerged |
| 4 | V3 | lvdcasm wave-3: `--html` listing branches (~250 LoC sites) | lvdcasm-rs | ≈250 + quirk sweep | medium — completes assembler output fidelity; flowchart graphics excluded |
| 5 | V5 | GeminiCatchUp assembled-`.obc` golden pins | yaobc-rs fixtures | data-only | medium-low — closes F+H loop with one agent-day |
| 6 | L1 | LM131R1 PAL-token fix (+ file pin) | #48 table memo | docs-only | low but ~free |
| 7 | L2+L3 | tapebuild EVIDENCE-SKIP + HALINCL legacy-skip memos (receipts above) | docs memo | docs-only | low but ~free |
| 8 | L4+L5 | HALMAT2 doc dirs + textures DATA-DROP memos | docs memo | docs-only | negligible, closes the unmapped list to zero |

Non-candidates restated: row K HAL/S-FC (owner ruling pending; no agent work),
enet E (owner ruling pending), row 14 close (owner sign-off), debugger REPL and
6 blocked goldens (document-skip), volsource/tapebuild pipeline (EVIDENCE-SKIP).
