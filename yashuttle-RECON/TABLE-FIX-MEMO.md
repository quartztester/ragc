# TABLE-FIX-MEMO — #48 parity table: missing rows F–J + Contributed correction

Docs-only memo, sw-152 slot 10. Owner applies to issue #48; agent does not edit the issue.
Every number below is a live `ls` / `wc -l` / `find` on the stock tree
`$SCRATCH_ROOT/virtualagc` (2026-12-15), not carried over from NEXT-BATCH.md.
Three NEXT-BATCH figures are corrected here: G is **14** `.py` files (not 15 — the
earlier count caught the folder name itself), I is **57** `.bin` dumps (not 60),
SyntaxHighlight has **11** editor subfolders (not 9).

The `Contributed` row correction (§0) plus paste lines F1, G1, H1, I1, J1–J5.

## 0. Contributed row correction (the "Contributed-empty" token)

Verified: `ls Contributed/` → `DebugScripts GamePack LM_Simulator SyntaxHighlight
WireLister` — 5 populated subfolders, 76 files total (`find Contributed -type f | wc -l`).
The current #48 PAL row falsely ends its folder list with `, Contributed-empty`.

**Correction (paste-ready replacement of the PAL line, token removed):**

- PAL source/data trees (Artemis*, Aurora*, Borealis, Colossus*, Comanche*, Corona*, FP6/FP8, LMY/LUM*, Luminary*, Manche*, Retread*, Skylark*, Solarium*, Sunburst*, Sundance*, Sundial*, Sunrise*, SuperJob, TicTacToe, TRIVIUM*, Zerlina56, PTC-ADAPT*, Validation*, YUL, agcSoftwareDocumentation, doc, VirtualAGC, scenarios, scripts, modules, piPeripheral, Docker): consumed by yayul-rs/ragc-ropes as data; parity = pinned files present, not code.

Actual contents of `Contributed/` (all `wc -l` live):

| subfolder | files | contents (enumerated) | class |
|---|---|---|---|
| DebugScripts | 9 | `CodeBlocks/`: shell wrappers `bin/agc-gdb`, `bin/agc-yul`, `bin/agc-lnk` + 4 `.bat` twins (`agc-gdb`, `agc-lnk`, `agc-yul`, `lgc-gdb`) + `README.txt` + `doc/CodeBlocksAGC.odt` | EVIDENCE-SKIP (shell wrappers around stock binaries, no logic) |
| GamePack | 3 | `agcgames_f.asm`, `memgame_e.asm`, `tic_e.asm` | DATA |
| LM_Simulator | 24 | `lm_simulator.tcl` + 7 `modules/AGC_*.tcl` = **3,579 Tcl LoC**; 4 `.ini`; 7 `doc/*.txt`; `Documentation/` (html + 3 images) | EVIDENCE-SKIP (Tcl/tk GUI, no headless deterministic surface; jWiz precedent batch119 @ d8eff34) |
| SyntaxHighlight | 32 | 11 editor subfolders (Atom, CodeBlocks, Eclipse, jEdit, Kate, Prettify, ProgrammersNotepad, SublimeText, TextPad, Vim, VSCode) + `EnableSyntaxAGC.odt` | DATA (editor configs) |
| WireLister | 8 | `yawl.py` **491 LoC py2** (ConfigParser/optparse) + 6 `agc_*`/`agc_wirelist_*` `.txt` data files + `README` | EVIDENCE-SKIP (py2 config-dump tool, no in-repo consumer) |

Paste line for §0 (goes directly under the corrected PAL line):

- Contributed (CORRECTION — the PAL row above previously listed this folder as "Contributed-empty"; false: `Contributed/` holds 5 populated subfolders, 76 files: DebugScripts 9 shell wrappers, GamePack 3 .asm, LM_Simulator 24 files / 3,579 Tcl LoC, SyntaxHighlight 32 editor-config files / 11 editors, WireLister 8 files incl. yawl.py 491 py2 LoC) — per-subfolder rows below; NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 J / §4. (added sw-152 table-fix memo)

## F. yaASM → `yaasm-rs` — PORT

- Path exists: `ls yaASM/` → `yaASM.c yaASM.h Makefile CMakeLists.txt` + 6 `.obc` files.
- LoC: `wc -l yaASM/yaASM.c` = **1,922**; `yaASM.h` = **104**; total **2,026 C**.
- Language / deps: C; includes are only ctype/math/stdint/stdio/stdlib/string/time — zero external.
- Goldens: 6 in-tree `.obc` (Test, Test2, Sample-AldenMinnick, Sample-CharlieLeist,
  GEMINI_EXECUTOR_and_REENTRY_CODE-original, 6444540-B-reimplemented = one
  original-vs-reimplemented pair); 7th tree-wide at `yaPanel/MdiuTest.obc`.
- Crate: **`yaasm-rs`** (new). yaobc-rs already mirrors `Address_t` from yaASM.h
  (yaobc-rs/src/obc.rs:31). Stock gcc build = oracle.

Paste line (append to Queue):

- [ ] yaASM -> yaasm-rs (Gemini OBC assembler; verified `wc -l`: yaASM.c 1,922 + yaASM.h 104 = 2,026 C; includes stdio/stdlib/ctype/math/time/stdint/string only — zero external deps) — none yet; yaobc-rs already mirrors `Address_t` from yaASM.h (yaobc-rs/src/obc.rs:31); 6 in-tree `.obc` files in yaASM/ (original-vs-reimplemented pair: GEMINI_EXECUTOR_and_REENTRY_CODE-original vs 6444540-B-reimplemented) = ready goldens; stock gcc build = oracle — NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 F, sw-152 slot 5. (added sw-152 table-fix memo)

## G. yaASM.py → `lvdcasm-rs` — PORT

- Path exists: `ls yaASM.py/` → 14 `.py` files + sample-1967.lvdc, sdl.ps, template.html (+ stray `__pycache__/`).
- LoC: `find yaASM.py -type f -name '*.py' -print0 | xargs -0 wc -l` = **7,466**
  across **14** files (NEXT-BATCH's "15" counted the folder itself, not a file):
  yaASM.py, yaASMexpression, yaASMpreprocessor, yaASMerrors, yaASMdefineMacros,
  unOP, unHOP, arithmetic360, arithmeticIBM, checkDuplex, leftSequence, lvdcMultiply,
  yaASMflowchart, yaASMflowchart2.
- Language / deps: Python, stdlib only.
- Crate: **`lvdcasm-rs`** (new); consumed by name by `docs/yalvdc-rs-plan.md`
  (assembled-PTC-program test inputs); live-oracle precedent = asm101s-rs (batch120 @ 8de75c9).

Paste line (append to Queue):

- [ ] yaASM.py -> lvdcasm-rs (LVDC/PTC assembler package; verified `wc -l`: 7,466 py across 14 .py files — NEXT-BATCH's "15 files" miscounted the folder itself; py stdlib only) — none yet; **consumed by name** by docs/yalvdc-rs-plan.md (assembled-PTC-program test inputs); python3 live-oracle tier precedent = asm101s-rs (batch120 @ 8de75c9); split ≈4k core + ≈3.5k math (est.) — NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 G, sw-152 slots 7–8. (added sw-152 table-fix memo)

## H. GeminiCatchUpandRendezvousProgram — DATA row

- Path exists: `ls GeminiCatchUpandRendezvousProgram/` → 35 files.
- LoC: `find … -name '*.f' -o -name '*.s' -o -name '*.c' | xargs wc -l` = **3,868**
  (20 `.f` FORTRAN IV + 10 `.s` Gemini BAL + 4 `.c`); +1 `Makefile` = 35 files.
- Crate: **DATA row**, no Rust — program sources for the yaobc-rs runtime.

Paste line (append under "Not module rewrites"):

- GeminiCatchUpandRendezvousProgram (verified `wc -l`: 3,868 code LoC = 20 .f FORTRAN IV + 10 .s Gemini BAL + 4 .c; 35 files incl. Makefile): **DATA row** — program sources consumed by the yaobc-rs runtime; parity = pinned files (+ optional `.obc` program fixtures assembled via yaasm-rs when that row lands); no Rust. NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 H / §4. (added sw-152 table-fix memo)

## I. Rope-Module Dump Library — DATA row + poison corpus

- Path exists: `ls "Rope-Module Dump Library/"` → verified.
- Count: `find … -name '*.bin' | wc -l` = **57** dumps (NEXT-BATCH's "60" was wrong),
  **976 KB** dir total (`du -sh`, incl. README.md, .gitignore, sunrise.gif, DSPLOCK.png).
- Defect names verified present: `…B28-BadStrand7_BrokenCore167.bin`,
  `…B28-BadStrand6Parity.bin`, `…B22-BadBit2.bin`, `…B21-7BadDiodes.bin`, `…B22-1BadDiode.bin`.
- Crate: **DATA row** — drop-in corrupt-ROM poison corpus for yaagcb1-rs/ragc-ropes.

Paste line (append under "Not module rewrites"):

- Rope-Module Dump Library (verified `find`: **57** .bin dumps — NEXT-BATCH §1 I's "60" miscounted — 976 KB folder incl. README/images; defect-named files confirmed present: BadStrand7_BrokenCore167, BadStrand6Parity, BadBit2, 7BadDiodes, 1BadDiode…): **DATA row** — drop-in corrupt-ROM poison corpus for yaagcb1-rs/ragc-ropes; parity = sha256-pinned files per the yashuttle-goldens pattern. NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 I. (added sw-152 table-fix memo)

## J. Contributed subfolder rows — paste lines J1–J5

Append under "Not module rewrites", after the §0 correction line. All numbers from
the §0 table above.

J1 (GamePack + SyntaxHighlight, DATA):

- Contributed/GamePack + Contributed/SyntaxHighlight: DATA rows — GamePack = 3 .asm games (agcgames_f, memgame_e, tic_e); SyntaxHighlight = editor configs, 11 editor subfolders (Atom, CodeBlocks, Eclipse, jEdit, Kate, Prettify, ProgrammersNotepad, SublimeText, TextPad, Vim, VSCode) + EnableSyntaxAGC.odt, 32 files. No code parity work. NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 J. (added sw-152 table-fix memo)

J2 (LM_Simulator, EVIDENCE-SKIP):

- Contributed/LM_Simulator (verified `wc -l`: 3,579 Tcl LoC = lm_simulator.tcl + 7 modules/AGC_*.tcl; 24 files incl. 4 .ini + doc/) — EVIDENCE-SKIP: Tcl/tk GUI with no headless deterministic surface; jWiz precedent (batch119 @ d8eff34). NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 J / §4. (added sw-152 table-fix memo)

J3 (WireLister, EVIDENCE-SKIP):

- Contributed/WireLister (verified `wc -l`: yawl.py 491 py2 LoC — ConfigParser/optparse, py2-only; + 6 agc_*/agc_wirelist_*.txt data files + README) — EVIDENCE-SKIP: py2 config-dump tool with no in-repo consumer; data .txt files remain available in the stock tree. NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 J / §4. (added sw-152 table-fix memo)

J4 (DebugScripts, EVIDENCE-SKIP):

- Contributed/DebugScripts (9 files: CodeBlocks bin/ shell wrappers agc-gdb/agc-yul/agc-lnk + 4 .bat twins, README.txt, doc/CodeBlocksAGC.odt) — EVIDENCE-SKIP: shell wrappers around stock binaries, no logic to port. NEXT-BATCH.md (yashuttle-RECON @ e308111) §1 J / §4. (added sw-152 table-fix memo)

## Verification commands (reproducible)

```
cd $SCRATCH_ROOT/virtualagc
wc -l yaASM/yaASM.c yaASM/yaASM.h                                   # 1922 + 104 = 2026
find yaASM.py -type f -name '*.py' -print0 | xargs -0 wc -l | tail -1  # 7466, 14 files
find GeminiCatchUpandRendezvousProgram -type f \( -name '*.f' -o -name '*.s' -o -name '*.c' \) -print0 | xargs -0 wc -l | tail -1  # 3868
find "Rope-Module Dump Library" -name '*.bin' | wc -l               # 57
find Contributed -type f | wc -l                                    # 76
find Contributed/LM_Simulator -name '*.tcl' -print0 | xargs -0 wc -l | tail -1  # 3579
wc -l Contributed/WireLister/yawl.py                                # 491
```
