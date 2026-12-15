# TABLE-GAP-MEMO — #48 rows F–J: stale-status corrections + EVIDENCE-SKIP receipts

Docs-only memo (branch sw-155-tablememo). Owner posts any issue-body edits; nothing here edits the issue.
All claims below verified live against `origin/master` **0b5548e** and the read-only stock tree
(`virtualagc` @ f5e749fa9e5b) on 2026-12-15. Commands + outputs quoted per row.

## 0. Premise correction

The sw-152 recon gap sweep (NEXT-BATCH §0: "four module folders missing from the #48 table
entirely" + wrong "Contributed-empty") is **already resolved in the live issue body**: rows F, G, H, I, J
and the Contributed correction were added by owner via recon commit `e308111` ("recon: next-batch
scoping for remaining #48 rows"). What remains is not missing rows but **five stale/false row
statements** — four "IN PROGRESS" or claim texts that master has since superseded, and one file-count
error (§5). Per-row verdicts below.

## 1. Row F — yaASM → yaasm-rs: **stale "IN PROGRESS"; already DONE on master**

Body says: "**IN PROGRESS** (local branch sw-152-yaasm, unpushed as of 2026-12-15)". False against master.

```
$ git show origin/master:Cargo.toml | grep -n yaasm
24:    "yaasm-rs",
$ git ls-tree origin/master yaasm-rs
040000 tree eee5febdc4757381a21f9cdbf22f556d70520219  yaasm-rs
$ git log --oneline -1 origin/master -- yaasm-rs
17d9ad9 yaasm-rs: port yaASM.c (Gemini OBC assembler), byte-golden vs stock-C oracle, 49/49 poison kills (#48 sw-152, tier T2 yaASM)
$ git show origin/master:yaasm-rs/logs/sw152_poison_yaasm.log | tail -1
poison: 49 killed, 0 survived
```

**Recommended row state:** `[x]` DONE — landed via `yaasm-rs` @ 17d9ad9 (workspace member
Cargo.toml:24, tree eee5feb on master 0b5548e); 15 `.obc` decks + byte goldens, 49/49 poison kills.

## 2. Row G — yaASM.py → lvdcasm-rs: **stale "IN PROGRESS"; already DONE on master**

Body says: "**IN PROGRESS** (sw-152-lvdcasm, unpushed local WIP; half-1 core in flight, half-2 math pending)". False against master.

```
$ git show origin/master:Cargo.toml | grep -n lvdcasm
12:    "lvdcasm-rs",
$ git ls-tree origin/master lvdcasm-rs
040000 tree a1804b7f48bfbfa0a211302d03e60db1ec81a768  lvdcasm-rs
$ git log --oneline --reverse origin/master -- lvdcasm-rs | head -3
751d6e4 lvdcasm-rs: wave-1 port of yaASM.py LVDC assembler core (#48, batch sw-152)
136c019 lvdcasm-rs: wave-2 defineMacros + standalone dev-tool ports (#48, batch sw-152)
1b082a7 lvdcasm-rs: wave-3a html tier (#48, sw-153)
$ git show origin/master:lvdcasm-rs/logs/sw155_poison_lvdcasm3b.log | tail -1
FINAL killed=48 survived_expected=1 survived=none
```

Stock `yaASM.py`-package modules vendored under `lvdcasm-rs/oracle/` (ls-tree shows yaASM.py,
yaASMexpression.py, yaASMpreprocessor.py, yaASMerrors.py, yaASMdefineMacros.py, unOP/unHOP,
arithmetic360/IBM, lvdcMultiply, checkDuplex, eof_exit, leftSequence, template.html; 13 stock
modules + gen_goldens/poison harnesses = 15 .py total). **Recommended row state:** `[x]` DONE — landed via
`lvdcasm-rs` (waves 751d6e4 → 136c019 → 1b082a7 → wave-3b tip evidence d1f9ad2; tree a1804b7).

## 3. Row H — GeminiCatchUpandRendezvousProgram: **row claim is FALSE; correction already drafted on master, not yet posted**

Body row claims the sources are "consumed by the yaobc-rs runtime; parity = pinned files (+ optional
.obc program fixtures assembled via yaasm-rs)". The landed audit `gemini-audit/NOTES.md` refutes this:

- "**Verdict: FALSE CLAIM.** yaobc-rs consumes none of these files; nothing in ragc does."
- Structural: 1965 IBM 7090/7094 **ground-simulation** software (Makefile/SELFLD.s headers), not OBC
  programs; `.s` files are IBM BAL that even the stock build ignores; no `.obc` is derivable
  (yaASM cannot assemble 7094 BAL).
- Pins: none exist on master — `git ls-tree -r --name-only origin/master | grep -i 'catchup\|rendezvous'`
  returns only unrelated `yashuttle-env` catchup fixtures and `yaasm-rs/tests/decks/GEMINI_EXECUTOR_and_REENTRY_CODE-original.obc`
  (that deck comes from stock `yaASM/`, not from this folder — `find virtualagc -name 'GEMINI_EXECUTOR*'`).

**Recommended:** owner replaces row H with `gemini-audit/NOTES.md` §4 proposed wording
(**EVIDENCE-SKIP**, provenance-only pin set of 35 files / 134,923 B drafted in that NOTES §5,
**not vendored** — draft provenance.tsv awaits owner go). No Rust, no crate.

## 4. Row I — Rope-Module Dump Library: **stale "IN PROGRESS @ acefb98"; pins already landed**

Body says: "pinning IN PROGRESS at sw-152-ropepin @ acefb98 (branch pushed)". `acefb98` no longer
resolves in the repo (lane branch pruned post-merge); the content is on master:

```
$ git ls-tree -r --name-only origin/master ragc-ropes/testdata/ropedump | grep -c '\.bin$'
57
$ git ls-tree origin/master ragc-ropes/testdata/ropedump/provenance.tsv
100644 blob ce118f61dae00c5ad567849e59fe1e2140c4cd3a  ragc-ropes/testdata/ropedump/provenance.tsv
$ git ls-tree --name-only origin/master ragc-ropes/tests/
ragc-ropes/tests/rope_dump_corpus.rs
$ git log --oneline origin/master -- ragc-ropes/testdata/ropedump | tail -1
ade2888 ragc-ropes: rope-module dump corpus vendored + pinned validation (#48 row G, batch sw-152)
```

Stock folder measured live: 57 `.bin` / 976 KB (`find "Rope-Module Dump Library" -name '*.bin' | wc -l`
→ 57; `du -sh` → 976K) — the NEXT-BATCH "60" over-counted README+images, as `ragc-ropes/NOTES.md`
already records (57 dumps, 606,208 B, `provenance.tsv` sha256 ledger, parity goldens incl.
BadStrand7_BrokenCore167 / BadBit2 / BadStrand6Parity defect-vs-repaired word diffs).
**Recommended row state:** `DATA/pinned — landed via ragc-ropes @ ade2888` (tests/rope_dump_corpus.rs
re-proves every sha).

## 5. Row J — Contributed: **correction present and true; one residual count error**

Body correction ("Contributed-empty" removed; "holds 5 populated subfolders, 76 files") verified live:

```
$ ls Contributed          → DebugScripts GamePack LM_Simulator SyntaxHighlight WireLister   (5)
$ find Contributed -type f | wc -l
76
```

Subfolder claims verified too: LM_Simulator `3,579 Tcl/tk LoC … + 7 modules/*.tcl` —
`find Contributed/LM_Simulator -name '*.tcl' | xargs wc -l | tail -1` → `3579 total`; 7 modules/*.tcl ✓.
WireLister `491 py2 LoC` — `wc -l Contributed/WireLister/yawl.py` → 491; line 12 `import ConfigParser`
(py2-only) ✓. GamePack 3 `.asm` (1,332 LoC) ✓. DebugScripts "7 wrapper scripts" — 3 bin
(agc-gdb, agc-yul, agc-lnk) + 4 `.bat` twins ✓.

**Residual error:** body says SyntaxHighlight = "editor configs for 9 editor families (Atom … TextPad)";
live `ls Contributed/SyntaxHighlight` shows **11** subfolders — the list omits **Vim** and **VSCode**.
**Recommended:** fix wording to "11 editor families".

## 6. EVIDENCE-SKIP candidates — verified receipts

- **Contributed/LM_Simulator** — Tcl/tk GUI, 3,579 LoC (above); headless-deterministic surface: none.
  jWiz precedent (issue row 1: "jWiz — EVIDENCE-SKIP batch119 @ d8eff34 (zero printf/socket surface …)",
  NOTES on master at `gui-ported-verdict/NOTES.md` et al.). Skip stands; already in body (verified true).
- **Contributed/WireLister** — 491-line py2-only config-dump tool (`import ConfigParser` line 12;
  ConfigParser/optparse are py2 names), zero consumers in ragc. Skip stands; already in body (verified true).
- **HALMAT2 debugger REPL** — stock `yaShuttle/yaHALMAT2/src/debug.c` 908 + `debug.h` 180 = **1,088 LoC**
  (matches NEXT-BATCH "debug.c/h 1,088"). jWiz precedent; ruling already recorded on master:
  `yashuttle-halmat-cli/NOTES.md:5` "The debugger REPL itself is document-skipped (recon H4 line)"
  and `:127` "debug_run REPL is unported". No issue-table row needed beyond row 15's tier notes.

## 7. Summary for owner

| row | body status | verified truth | recommended edit |
|---|---|---|---|
| F yaASM | IN PROGRESS, unpushed | **landed** — yaasm-rs @ 17d9ad9, 49/49 kills | mark `[x]` DONE |
| G yaASM.py | IN PROGRESS, WIP | **landed** — lvdcasm-rs @ 751d6e4…d1f9ad2, poison FINAL 48/none | mark `[x]` DONE |
| H GeminiCatchUp | DATA, "consumed by yaobc-rs" | **FALSE claim**; no pins; audit on master | post gemini-audit §4 EVIDENCE-SKIP wording |
| I Rope dumps | IN PROGRESS @ acefb98 (dead sha) | **landed** — 57 .bin + provenance.tsv + test @ ade2888 | `DATA/pinned — landed via ragc-ropes` |
| J Contributed | corrected (5 folders, 76 files) | true; SyntaxHighlight is **11** families, not 9 | "9 editor families" → 11 |
