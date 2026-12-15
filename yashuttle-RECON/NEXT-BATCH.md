# NEXT-BATCH — scoping sw-152 against the remaining #48 rows

Recon only, no Rust. Sources: issue #48 body (parity table), `docs/PORTING_LEDGER.md`
(machine-generated PAL-label ledger — read only, never edited; module crates are not
tracked there, coverage notes live in per-crate NOTES.md + issue rows), stock tree
`$SCRATCH_ROOT/virtualagc` (READ-ONLY), prior recon docs (this folder,
`halmat2-recon/`, `pultorak2-recon/`), live `wc -l` on the stock tree (2026-12-15).

## 0. What is actually left

Queue rows 1–12 DONE. The only two unchecked rows are **consumed**:
- Row 13 yaAGC-Block1-Pultorak — duplicate-close memo pending owner sign-off
  (`pultorak2-recon/NOTES.md`); **no agent work**.
- Row 15 yaHALMAT2 — in flight at sw-151 (H1 loader @ c53fd08, H2 math @ 5af7108,
  fixture corpus @ 6da49f7+8ffb73c, H3a WIP @ 2415c06 local). Row 15's *remaining
  tiers* (§1 rows A–D) are the core of sw-152.

**Gap sweep found four module folders missing from the #48 table entirely:**
yaASM (C), yaASM.py (Python package), GeminiCatchUpandRendezvousProgram,
Rope-Module Dump Library. Plus one wrong table statement: `Contributed` is listed
"Contributed-empty" but holds 5 real subfolders (§1 rows H–J). Owner should add
rows on merge of this recon.

## 1. Candidate inventory (measured, not estimated, unless noted)

| id | folder → crate | LoC | lang / ext deps | existing Rust coverage on master | verdict |
|---|---|---|---|---|---|
| A | yaHALMAT2 H3a tail (interp.c class-0/control) → `yashuttle-halmat-loader` | H3 total 17,117 C (interp 15,054 + state/halmat.h); H3a ≈6k est, WIP has 2,148 Rust LoC landed | C99; zlib (HAVE_ZLIB, flate2 seam already in loader) | yashuttle-halmat-loader (H1) + halmat2-fixtures (179/179 opcodes) | PORT — finish/verify in-flight sw-151-h3a first |
| B | H3b interp class-1..6 (arith, logic, WRITE/READ, procedures) → same crate | ≈7,000 est (interp.c split, halmat2-recon §4) | same | none | PORT — best fixture coverage (206 local .hal goldens, baseline.tsv) |
| C | H3c interp class-7/8 + VAC + SCHEDULE/WAIT + pacing → same crate | ≈4,000 est | needs clock-injection seam (virtual_time contract) | none | PORT — realtime/walltime fixtures exist (`--time-scale`) |
| D | H4 CLI + --disasm + --link-only (main 1,447 + debug 1,088) → `yashuttle-halmat-cli` or bin in loader | 2,535 | files only | disasm tables done in loader (H1) | PORT-late (CLI); **debugger REPL DOCUMENT-SKIP** (jWiz precedent) |
| E | enet next tier: Send* queueing, fragment reassembly, verifyConnect accept, `enet_host_service` timer loop, send batching | 1,360 C (host/peer .c+.h; port-relevant subset smaller) | std::net | enet-rs DONE batch114; gap documented verbatim in `enet-rs/NOTES.md` "next" section | PORT-if-owner extends row 2 — golden tier as-is, but timer math is nondeterminism risk |
| F | yaASM → `yaasm-rs` (Gemini OBC assembler) | 2,026 C (yaASM.c 1,922 + .h 104) | pure stdio/stdlib/ctype/math/time — zero external | none; yaobc-rs already mirrors `Address_t` from yaASM.h (obc.rs:31) | PORT — deterministic 2-pass assembler; 7 in-tree `.obc` files (2 original-vs-reimplemented pairs) = ready goldens |
| G | yaASM.py package → `lvdcasm-rs` (LVDC/PTC assembler) | 7,466 py (15 files: yaASM.py, expression, preprocessor, unOP, arithmetic360/IBM, lvdcMultiply…) | py stdlib only | none; **consumed by name** by `docs/yalvdc-rs-plan.md` (assembled-PTC-program test inputs) | PORT — yalvdc plan wants it as a fixture source; python live-oracle tier precedent = asm101s-rs |
| H | GeminiCatchUpandRendezvousProgram | 3,977 (20 .f FORTRAN IV, 10 .s Gemini BAL, 4 .c) | n/a (program sources) | none; yaobc-rs is the runtime | **DATA row** — parity = pinned files + optionally .obc-assembled program fixtures via F |
| I | Rope-Module Dump Library | 60 .bin, 976 KB | n/a | none | **DATA row + poison-gold pinning** — filenames are literally `BadStrand7_BrokenCore167`, `BadBit2`, `BadStrand6Parity`: drop-in corrupt-ROM corpus for yaagcb1-rs/ragc-ropes |
| J | Contributed (table says empty — it is not) | DebugScripts ~7 wrapper scripts; GamePack 3 .asm; LM_Simulator 3,579 Tcl/tk; SyntaxHighlight editor configs; WireLister 491 py2 (ConfigParser/optparse) | tclsh / editor / py2 | none | J1 fix the table + per-subfolder memo (1 agent); LM_Simulator **EVIDENCE-SKIP** (Tcl GUI, jWiz precedent); GamePack+SyntaxHighlight **DATA**; WireLister **EVIDENCE-SKIP** (py2 config-dump tool, no consumer) |
| K | HAL/S-FC compiler (`yaShuttle/Source Code/PASS.REL32V0` + `ported/PASS1.PROCS`) | **147,107 XPL + 11,629 C patches** (245 .c), 31 MB tree | XPL toolchain (XCOM-I, already xcom-rs), zlib | none | **NOT for sw-152** — own future #48 row; recon-only probe if a slot frees (halmat2-recon §2: "its own row") |

## 2. yashuttle infra reuse (probe / golden / poison)

Reusable **as-is** for A–D, E, F, G:
- Stock-binary oracle pattern: halmat2-oracle at `$SCRATCH_ROOT/halmat2-oracle`
  (+ zlibroot) is already built and PROOF'd (halmat2-recon §5); A–D co-run against it.
  F/G: gcc/g++ stock-build per batch113 sw139 fake-header recipe (yaASM needs no shim
  at all — no wx, no sockets).
- Golden spine: `yashuttle-goldens` sha256-pinned deck pattern (sw-150-datetime) =
  exact fit for I (rope dumps) and H (.obc program pins).
- Poison/mutation matrix + `forbid(unsafe_code)` + cargo -j2 / RUST_TEST_THREADS=1
  conventions unchanged; decode/iop/mdm "proof-of-equivalence" escape hatch is the
  documented pattern for unarmable mutants (expect some in interp.c macros).
- halmat2-fixtures (baseline.tsv 258 invocations + 243-source block B, 100%
  deterministic ×2 runs) is the ready differential corpus for A–C; the 9 external
  `run_fixture.sh` FAILs stay evidence-skipped (missing /mnt/STORAGE Halmat repo).

## 3. Ranked sw-152 batch (10 agents)

Tier = risk-adjusted order; T1 = start immediately.

| slot | tier | agent | scope | crate | LoC | risk |
|---|---|---|---|---|---|---|
| 1 | T1 | h3a-closeout | verify/finish sw-151-h3a, poison matrix, merge-ready | yashuttle-halmat-loader | ≈6k C | blocked-ish: row 15 in flight — sequence after sw-151 lands or branch on top |
| 2 | T1 | h3b-arith | interp class-1..3 (arith/logic ops) | yashuttle-halmat-loader | ≈3.5k C | med: interp.c god-file — shared dispatch, coordinate file ownership with slots 1/3 |
| 3 | T1 | h3b-io | interp class-4..6 (I/O WRITE/READ field-width, procedures) | yashuttle-halmat-loader | ≈3.5k C | med: same-file conflict as slot 2; split by opcode class, fixtures pin each class |
| 4 | T1 | h3c-sched | class-7/8, VAC, SCHEDULE/WAIT, pacing, clock seam | yashuttle-halmat-loader | ≈4k C | high: scheduler+pacing = highest state risk; virtual_time currency, --time-scale fixtures |
| 5 | T2 | yaasm-rs | yaASM.c full port + .obc round-trip goldens | yaasm-rs (new) | 2,026 C | low: zero deps, deterministic; stock gcc build = oracle |
| 6 | T2 | rope-dumps-pin | pin 60 rope .bin + wire defect cases into yaagcb1/ropes poison corpus | ragc-ropes fixtures | 976 KB data | low: data-only; verify checksums vs yaagcb1-rs ROM-loaders |
| 7 | T2 | lvdcasm-core | yaASM.py core: yaASM.py+expression+preprocessor+unOP/unHOP | lvdcasm-rs (new) | ≈4k py | med: py live-oracle tier (asm101s precedent); output-format quirks are the product |
| 8 | T2 | lvdcasm-math | arithmetic360/IBM + lvdcMultiply + macros + PTC flowchart modes | lvdcasm-rs | ≈3.5k py | med: feeds yalvdc-rs-plan assembled-program tests; coordinate fixtures with slot 7 |
| 9 | T3 | h4-cli | main.c CLI + --disasm + --link-only bin; REPL + H5 glue EVIDENCE-SKIP memo | yashuttle-halmat-loader (bin) | 2,535 C | low-med: arg-parsing replica; ship H5/REPL skip evidence same branch |
| 10 | T3 | table-fix-memo | add #48 rows F,G,H,I,J; correct "Contributed-empty"; LM_Simulator/WireLister EVIDENCE-SKIP evidence | docs memo | — | low: docs-only PR (owner posts, agent drafts) |

Hold-overs (explicitly not in the 10): enet next tier E — ask owner whether row 2 is
"extended" before spending an agent; PASS compiler K — needs its own #48 row +
XPL-toolchain recon; row 13 close — owner action.

## 4. EVIDENCE-SKIP candidates (explicit)

- HALMAT2 debugger REPL (debug.c/h 1,088) — jWiz precedent; H5 GpcOps glue (450) —
  yaGPC2 gpcops ruling; external Halmat/data derive_expected chain (not in stock tree).
- enet E, only if owner declines row-2 extension (current NOTES gap statement stands).
- Contributed: LM_Simulator (3,579 Tcl/tk GUI), WireLister (491 py2), DebugScripts
  (shell wrappers). GamePack/SyntaxHighlight = DATA.
- GeminiCatchUp = DATA row, no Rust (program sources consumed by yaobc-rs).
- pultorak fork build-glue + TUI (row 13 memo, already ruled).
