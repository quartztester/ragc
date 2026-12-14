# yaAGC-Block1-Pultorak — recon for #48 row 14 (batch sw-150)

Recon only, no Rust. Extends `yashuttle-RECON/NOTES.md` (row 13) scope discipline.
Stock tree `~/workspace/virtualagc` READ-ONLY (single-commit snapshot f5e749f;
provenance below via GitHub API on virtualagc/virtualagc).

## Verdict: NOT a new module — fork of the row-12 module. Recommend CLOSE row 14 as duplicate of row 12 (pultorak-rs, batch 121 @ fc5ab96), with one follow-up caveat (§4).

## 1. Identity — what the two folders actually are

virtualagc master contains BOTH top-level folders:

| folder | LoC (.cpp+.h) | files | what |
|---|---|---|---|
| `Pultorak-Simulator-1.16/` | 6,127 | 48 | John Pultorak's original drop: MSVC-6 project (`AGCmain.dsp/.dsw/.ncb/.opt/.plg`), `cout` console I/O, **no .hex files** |
| `yaAGC-Block1-Pultorak/` | 7,327 | 57 | Ron Burkey's maintained **g++/ncurses fork of the same codebase**: adds `Makefile`, `loadPads.cpp`, `USE_NCURSES` blocks, and the 9 `.hex` data files (7 CPM EPROMs + agc_H/agc_L test deck) |

Same 17 engine class pairs (ADR/ALU/BUS/CLK/CPM/CRG/CTR/DSP/INP/INT/ISD/KBD/MBF/
MEM/MON/OUT/PAR/reg/SCL/SEQ/TPG), same file names, same v1.16 changelog header in
`AGCmain.cpp` of both trees (ends "1.16 - Changed CPM-A to load and use EPROM
tables…" — identical text). Line-by-line, `diff -rq` differences are dominated by
CRLF→LF + reindent; whitespace-blind diffs (§3 table) are dominated by
`cout`→`printw`/`printf`, `char*`→`const char*`, `assert`→`assertj` renames, and
the console rewrite in `AGCmain.cpp`/`MON.cpp`.

pultorak-rs is unambiguously the row-12 folder's port, not the fork's:
* `pultorak-rs/oracle/build.sh:10` copies engine TUs from
  `"$STOCK"/Pultorak-Simulator-1.16/*.cpp|.h` (never from the Block1 folder).
* `oracle/probe.cpp:1` — "Headless oracle driver for Pultorak-Simulator-1.16".
* `pultorak-rs/src/` contains no `whereGo`/`02030` (fork-only ALU arm, §3) —
  it pins the 1.16 behavior.
* BUT the shipped goldens' data already comes from the fork: all 9 files in
  `pultorak-rs/tests/fixtures/` SHA256-match `yaAGC-Block1-Pultorak/*.hex`
  byte-for-byte (re-verified 2026-12-14; e.g. CPM1_8.hex =
  01f13500aa068418a7c17bc746981d296186287a2d9bbe387ebebbcde193cd6e). The fork is
  the ONLY source of those EPROM/deck files — 1.16 ships none. So pultorak-rs
  already consumes the fork's unique assets; the fork's remaining unique content
  is a build system + ncurses console.

Doc nit: `pultorak-rs/NOTES.md:5` writes "yaAGC-Block1-Pultorak/ (a.k.a.
Pultorak-Simulator-1.16)" — sloppy but harmless: they are two folders, and the
port took code from 1.16 and data from Block1.

## 2. Git-history / README receipts

* Upstream `virtualagc/virtualagc` commit history (GitHub API, per-path):
  * `Pultorak-Simulator-1.16/` — **1 commit ever**: e13bee86 2016-11-08
    'Branch "block1" (i.e., the Block I AGC and DSKY simulations) merged into
    master …' — frozen pristine drop.
  * `yaAGC-Block1-Pultorak/` — **10 commits, same birth e13bee86**, then all
    the maintenance: 2016-11-18 "Various non-functional changes of things that
    were breaking Solaris", 2016-11-18 "Refactored the assert() method, to
    assertj(), because the name confuses…", 2017-08-24 "Now can be built using
    clang rather than gcc…", 2024-12-21 "More Msys2 experimentation".
  * Same merge commit creating both folders = siblings of one drop, not two modules.
* `yaAGC-Block1-Pultorak/README.txt`: "This directory contains code derived from
  John Pultorak's AGC Block 1 simulator, version 1.15. The *first* commit of it is
  John's unmodified code … intended to be built with Microsoft Visual C++ 6.0.
  Subsequent commits represent a transformation to using GNU g++ …" ("1.15" is
  loose prose — both trees' changelog headers carry the 1.16 entry.)
* Fork's own in-code changelog, `CTR.cpp:10`: "2018-08-24 RSB Added some default
  switch conditions, to avoid compiler warnings with clang."
* Fork's purpose, `PAR.cpp:113-117` (RSB comment): parity generation disabled
  because "it was … messing up my comparisons between yaAGCb1 and
  yaAGC-Block1" — i.e. the fork exists to cross-check against yaAGCb1
  (= yaagcb1-rs, row 3, DONE batch 115), which is exactly the "recon alongside
  Block I work" the row-14 ledger note asked for.

## 3. Fork-vs-1.16 logic diff census (whitespace/CR-blind, per file)

Console/portability bulk: AGCmain.cpp 999, MON.cpp 184, CPM.cpp 146 (printw +
assertj), reg.h 81 (reindent + `using namespace std`), ALU.h 102, SEQ.h 79.
Intentional ENGINE divergences (the only non-cosmetic ones found):

| site (fork) | divergence | class |
|---|---|---|
| `ALU.cpp:22,91` + `AGCmain.cpp:949` | TC GOPROG target = console-settable `whereGo` (default 02030) vs 1.16 hardcoded `\| 0002000` | test hook |
| `PAR.cpp:115-137` | parity generation `#if 0`'d out, returns 0 | deliberate de-feature |
| `ADR.cpp:20-25` | `conv_WBK` slot 11: `BX`→`US` (bank-register write transpose) | model tweak |
| `INT.cpp:16,22` | `NUM_RUPTS` 6 vs 5 (extra RUPT vector) | model tweak |
| `MEM.cpp` | arrays oversized "to make sure that bad AGC instructions don't segfault" | robustness, no behavior change |
| `SEQ.cpp:99+` | added `anyWZ()` helper (console/test use) | additive |
| `CTR/INP/KBD/TPG/reg` small counts | clang default-case fixes, const-ness | non-functional |

## 4. Recommendation for row 14

**CLOSE row 14 as duplicate** of row 12 with this evidence:
1. Same module: one simulator, one v1.16 codebase, born in the same upstream
   commit; the fork adds build glue + TUI, not a new emulation module.
2. Row 12's port already spans both folders — engine from 1.16, EPROM/deck data
   SHA-pinned from the fork (the fork's only exclusive assets).
3. Precedent: ledger already evidence-skips pure UI/shell surfaces (jWiz,
   MessageBox, debugger REPL); the fork's unique code is exactly that class.

One caveat to record in the ledger close-note: the fork carries four deliberate
engine deviations (§3). Byte-identity vs the *fork binary* is NOT owed by
pultorak-rs (row 12 pinned 1.16 goldens). If the owner later wants a Block1-fork
differential, it is a variant-flag ticket inside pultorak-rs
(whereGo / parity-off / US-bank-slot / NUM_RUPTS=6 ≈ a day, no new crate) —
only worth doing if a fork-specific oracle (e.g. vs yaagcb1-rs cross-check)
is actually requested. No separate `pultorak2-rs` crate.

Suggested ledger line edit: mark row 14 `[x] yaAGC-Block1-Pultorak — CLOSED dup
of row 12 batch sw-150 (fork of Pultorak-Simulator-1.16, same e13bee86 drop;
fixtures already SHA-pinned from it; fork engine deviations logged in
pultorak2-recon/NOTES.md §3, optional variant ticket)`.
