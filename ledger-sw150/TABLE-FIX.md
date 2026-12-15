# TABLE-FIX — proposed #48 parity-table patch (MEMO ONLY — owner applies to the issue body at batch end)

Batch sw-152 slot 10 (yashuttle-RECON/NEXT-BATCH.md §3, merged to master via
prep5). No agent edits issue #48; this file is the ledger copy of the exact
proposed text. **APPLY-AT-BATCH-END: the owner pastes these rows into the
issue #48 body only at batch end, via the owner-approved issue-edit task —
never mid-batch, so agents reading the table see a stable queue while work is
in flight.**

All LoC/file counts below are live `wc -l` / `find | wc -l` on the READ-ONLY
stock copy `$SCRATCH_ROOT/virtualagc` taken 2026-12-15 for this memo (commands
in §4), measured not copied. Where NEXT-BATCH.md's numbers were wrong, the
corrected figure is used and the discrepancy is listed in §5.

> Status note (honest state at authoring time): the live issue #48 body already
> carries these rows, tagged "(added sw-152 recon e308111)". This memo is the
> auditable ledger source for that text **and proposes two residual wording
> corrections to it** — SyntaxHighlight family count (§2 J) and the
> DebugScripts script breakdown (§2 J) — which are NOT yet in the live body.

## 1. Four missing module rows (gap sweep, NEXT-BATCH §1 F–I)

The issue body uses `- [ ]` bullets under "### Queue" for port candidates and
prose bullets under "### Not module rewrites" for data/skip rows. Rows paste in
as-is in that style.

### F + G — port candidates → append under "### Queue"

```markdown
- [ ] yaASM -> yaasm-rs (Gemini OBC assembler; 2,026 C: yaASM.c 1,922 + yaASM.h 104; zero external deps — stdio/stdlib/ctype/math/time only) — none yet; yaobc-rs already mirrors `Address_t` from yaASM.h (yaobc-rs/src/obc.rs:31); 6 in-tree `.obc` files incl. one original-vs-reimplemented pair (GEMINI_EXECUTOR_and_REENTRY_CODE-original vs 6444540-B-reimplemented) = ready goldens; deterministic 2-pass; stock gcc build = oracle (no shim, per batch113 sw139 recipe) — NEXT-BATCH.md §1 F, sw-152 slot 5
- [ ] yaASM.py -> lvdcasm-rs (LVDC/PTC assembler package; 7,466 py across 14 .py files; py stdlib only) — none yet; **consumed by name** by docs/yalvdc-rs-plan.md (assembled-PTC-program test inputs); python3 live-oracle tier precedent = asm101s-rs (batch120 @ 8de75c9); split ≈4k core (yaASM.py+expression+preprocessor+unOP/unHOP) + ≈3.5k math (arithmetic360/IBM, lvdcMultiply; est.) — NEXT-BATCH.md §1 G, sw-152 slots 7–8
```

### H + I — DATA rows → append under "### Not module rewrites"

```markdown
- GeminiCatchUpandRendezvousProgram (3,868 code LoC: 20 .f FORTRAN IV + 10 .s Gemini BAL + 4 .c; 3,977 incl. Makefile): **DATA row** — program sources consumed by the yaobc-rs runtime; parity = pinned files (+ optional .obc program fixtures assembled via yaasm-rs when row F lands); EVIDENCE-SKIP for Rust per NEXT-BATCH.md §4.
- Rope-Module Dump Library (57 .bin dumps, 976 KB — live `find` count; NEXT-BATCH §1 I's "60" counted the pin-commit's diff files, not .bin; plus README/images): **DATA row + poison-gold pinning** — filenames are literally `BadStrand7_BrokenCore167`, `BadBit2`, `BadStrand6Parity`… = drop-in corrupt-ROM corpus for yaagcb1-rs/ragc-ropes; pin via yashuttle-goldens sha256-deck pattern.
```

## 2. "Contributed-empty" correction (row J — NEXT-BATCH §1 J/§4)

The PAL-tree bullet in "Not module rewrites" lists `Contributed-empty` in its
folder list. **False: Contributed holds 5 populated subfolders, 76 files total.**
Patch: delete the token `Contributed-empty` from that parenthesized list and
add:

```markdown
- Contributed (CORRECTION — PAL row above listed this as "Contributed-empty"; false: 5 populated subfolders, 76 files) — per-subfolder disposition below; NEXT-BATCH.md §1 J / §4:
  - Contributed/GamePack + Contributed/SyntaxHighlight: DATA rows — GamePack = 3 .asm games (agcgames_f, memgame_e, tic_e); SyntaxHighlight = editor configs for **11 editor families** (Atom, CodeBlocks, Eclipse, jEdit, Kate, Prettify, ProgrammersNotepad, SublimeText, TextPad, **Vim, VSCode**) + EnableSyntaxAGC.odt. No code parity work.
  - Contributed/LM_Simulator (3,579 Tcl/tk LoC: lm_simulator.tcl + 7 modules/*.tcl) — EVIDENCE-SKIP: Tcl/tk GUI, no headless deterministic surface; jWiz precedent (batch119 @ d8eff34).
  - Contributed/WireLister (491 py2 LoC: yawl.py — ConfigParser/optparse, py2-only; + 6 agc_wirelist_*/signals/schematic .txt data files + README) — EVIDENCE-SKIP: py2 config-dump tool, no in-repo consumer; data .txt files stay in the stock tree.
  - Contributed/DebugScripts (CodeBlocks/bin: **3 Unix wrapper scripts agc-gdb/agc-yul/agc-lnk + 4 .bat twins (agc-gdb, agc-lnk, agc-yul, lgc-gdb — lgc-gdb.bat has no Unix twin)** + README.txt + doc/CodeBlocksAGC.odt) — EVIDENCE-SKIP: shell wrappers around stock binaries, no logic to port.
```

Residual corrections to the live body's already-applied wording:
1. SyntaxHighlight = **11** editor families (live row says 9, omits Vim, VSCode).
2. DebugScripts = 3 Unix scripts + 4 .bat (live row says "7 wrapper scripts
   agc-gdb/agc-yul/agc-lnk + .bat twins", obscuring that one .bat is lgc-gdb).

## 3. Out of scope for this memo (ruling flags, no rows proposed)

- HAL/S-FC compiler (PASS.REL32V0 XPL + C patches, PASS1.PROCS) needs its own
  #48 row + owner scope ruling — NEXT-BATCH §1 K / §3 hold-over. (The live body
  already carries a "NEW ROW NEEDED — OWNER DECISION PENDING" placeholder.)
- enet row-2 extension: owner ruling; enet-rs/NOTES.md gap statement stands
  until then — NEXT-BATCH §3 hold-over.

## 4. Verification commands + measured outputs (2026-12-15, stock copy)

```
$ cd $SCRATCH_ROOT/virtualagc                      # READ-ONLY authoritative copy
$ wc -l yaASM/yaASM.c yaASM/yaASM.h                # 1,922 + 104 = 2,026 total
$ find yaASM -name '*.obc' | wc -l                 # 6
$ ls yaASM.py/*.py | wc -l                         # 14
$ cat yaASM.py/*.py | wc -l                        # 7,466
$ find GeminiCatchUpandRendezvousProgram \( -name '*.f' -o -name '*.s' -o -name '*.c' \) | wc -l   # 34 files (20/10/4)
$ find GeminiCatchUpandRendezvousProgram \( -name '*.f' -o -name '*.s' -o -name '*.c' \) -exec cat {} + | wc -l   # 3,868 code
$ find GeminiCatchUpandRendezvousProgram -type f -exec cat {} + | wc -l   # 3,977 incl. Makefile (109)
$ find "Rope-Module Dump Library" -name '*.bin' | wc -l   # 57
$ du -sk "Rope-Module Dump Library"                # 976 KB
$ find Contributed -type f | wc -l                 # 76 (DebugScripts GamePack LM_Simulator SyntaxHighlight WireLister)
$ find Contributed/LM_Simulator -name '*.tcl' -exec wc -l {} + | tail -1   # 3,579 (8 files)
$ wc -l Contributed/WireLister/yawl.py             # 491 (+6 .txt +README)
$ ls Contributed/GamePack/*.asm | wc -l            # 3
$ ls Contributed/SyntaxHighlight | wc -l           # 12 entries = 11 editor dirs + 1 .odt
$ ls Contributed/DebugScripts/CodeBlocks/bin | wc -l   # 7 (3 Unix + 4 .bat)
```

## 5. NEXT-BATCH.md numbers corrected by the above measurements

| NEXT-BATCH claim | Measured | used in rows |
|---|---|---|
| yaASM.py "15 files" | 14 .py | 14 |
| GeminiCatchUp "3,977" | 3,868 code (.f+.s+.c); 3,977 only incl. Makefile | 3,868 (+Makefile note) |
| Rope dumps "60 .bin" | 57 .bin ("60" = pin-commit diff files) | 57 |
| yaASM "7 in-tree .obc" | 6 | 6 |

Confirmed as claimed: yaASM 2,026 C; yaASM.py 7,466; LM_Simulator 3,579 Tcl;
WireLister 491 py2; 976 KB rope size; Contributed 5 subfolders / 76 files.
