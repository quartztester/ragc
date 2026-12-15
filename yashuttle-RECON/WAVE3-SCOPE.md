# lvdcasm-rs WAVE-3 scope — `--html` fidelity (#48, sw-153 recon)

Recon only, no Rust. Stock source: `$SCRATCH_ROOT/virtualagc/yaASM.py/yaASM.py`
(3,694 L, READ-ONLY copy) + `template.html` (96 L asset). Wave-1 boundary:
`origin/sw-152-lvdcasm:lvdcasm-rs/NOTES.md` §"Wave-2 seam" item 3 declares the
html tier omitted ("~40 `if htmlFile != None` sites ≈250 LoC; flag parsed,
`htmlFile` fixed `None`"). Live counts for reconciliation: 20 `if htmlFile`
branch statements, 54 `htmlFile` token hits, 30 grouped emission sites /
**321 stock LoC** including the colorizer helpers and table machinery (the
"~40/≈250" in NOTES counted branch statements, not helpers).

`--flowcharts` graphics (`yaASMflowchart.py` 581 L + `yaASMflowchart2.py`
964 L — the other ~45 of NEXT-BATCH-2's "75 html grep hits") stay excluded:
EVIDENCE-SKIP candidate per wave-1 NOTES item 2 / NEXT-BATCH-2 rank-4. The two
pure-string flowchart-link sub-branches *inside* the html listing path are
in-scope (they emit deterministic bytes; no graphics generation needed).

## 1. Site inventory (stock yaASM.py unless noted)

Class: **A** = wave-3a (pure function of wave-1 state) / **B** = wave-3b
(blocked-pending, needs wave-2 `defineMacros` state — see §2).

| # | site:line | ~LoC | feature | inputs | class |
|---|---|---|---|---|---|
| H1 | 385, 407–408 | 2 | `--html` → `open("yaASM.html","w")` in cwd | argv | A |
| H2 | 549–562 | 14 | `template.html` header pass-through (3-pass stateful iterator over one file handle: print-to-`<!--`, skip-to-`<!--`, buffer rest as `htmlFooterLines`) + `<a id="source">` heading | asset file only | A |
| H3 | 2073–2076 | 4 | `<a id=aNN>` anchors for `symbols` (insertion order = wave-1 `hops` Vec order) | symbols | A |
| H4 | 2077–2080 | 4 | `constantAnchors` for `constants` (OrderMap order) | constants | A |
| H5 | 2081–2083 | 3 | anchors for `macros` — anchor-number stream interleaves after symbols+constants | **`macros` populated only by `defineMacros` (wave-2)** | **B** |
| H6 | 2084–2087 | 4 | `formAnchors` for `forms` | forms — **already populated wave-1** (`discover.rs:341` FORM handling) | A |
| H7 | 2163–2176 | 14 | `opcodes` set + `applyClass` (span classes `va/sm/cn/ma/fo/op/ps/co/fe/wn/mo/fl/wn`, `<a id>` lhs / `<a href>` rhs) | pure string fn | A |
| H8 | 2178–2190 | 13 | `colorizeSymbol` — symbol/constant/**macro**/form class+anchor lookup | macros branch (2186–87) needs wave-2; rest A | A (branch B) |
| H9 | 2192–2245 | 54 | `colorizeOperand` + regexes: strip `#nnn` REQ suffixes, `=H'…'` prefix, `+/-` offsets, per-field colorize, parenthesized-expression constant colorize | constants/`constantAnchors` | A |
| H10 | 2246–2310 | 65 | `colorize` whole-line: col-71 flow flag (`fl`), `*` full-line comment, lvdc vs lvdc8 column split, lhs class (`cn` on EQU/REQ/DEQD/DEQS, `va/sm`, **`ma` when opcode==MACRO**, `fo` when FORM), opcode class (`op`/**`ma` incl. hardcoded `CALL`,`TELM`**/`fo`/`ps`) | **MACRO-lhs branch 2284–86 + `opcode in macros` 2294**: macros dict; `CALL`/`TELM` list and `fo`/`ps`/`op` paths are wave-1 | A (branches B) |
| H11 | 2312–2343 | 32 | `printLineFields` html branch: re-render fields with `colorize(raw[:71])`, `wn` on W column (`traField`), **flowchart `<img>` link string** (2322–30, 2336–41; pure string fn of raw line + `--flowcharts=` folder, no graphics); unlist-suffix suppression gates html too | lineFields (wave-1 listing path); flowchart link needs `flowchartFolder` flag only | A |
| H12 | 2475–2476 | 2 | `<hr>` on `# PAGE` page break | pageNumber | A |
| H13 | 3284–3294 | 9 | error echo inline into html: `fe` class for Error/Implementation/Mismatch, `wn` for Warning/Rounding | `st.errors` (wave-1) | A |
| H14 | 3313–3314 | 2 | `# PAGE`/module line as `mo`-class, `<` escaped | inputLine | A |
| H15 | 3324–3325 | 2 | PAGE header block re-emitted raw into html | pageTitle/pageNumber | A |
| H16 | 3390–3391 | 2 | WORK ROOF already-filled warning (`wn`) | roofWorkarounds (`--newer` corpora) | A |
| H17 | 3423–3424 | 2 | "Missing octal" mismatch echo (`fe`) | octal cross-check (PTC `.tsv` cases) | A |
| H18 | 3426–3433 | 8 | shared tail: `\f` to stdout vs `<hr>` + `<a id="messages">` heading to html (single interleaved handle) | counts | A |
| H19 | 3457–3488 | 32 | 4-column table machinery `initializeTable/flushTable/printToTable/advanceTable` — **column padding computed from the PLAIN string length, tags not counted** (quirk to pin) | raw+html entry pairs | A |
| H20 | 3493–3496, 3507–3513, 3520–3526 | 18 | Symbol Table html section (`<a id="symbols">`, `va`/`sm` anchored keys, initial-letter `advanceTable` breaks) | symbols | A |
| H21 | 3533–3536, 3548 | 6 | Literal Table html section (html entry == raw entry) | `nameless` | A |
| H22 | 3557–3561, 3581–3588 | 13 | Constant Table html section (`<a id="constants">`, `cn` anchor via `constantAnchors[name.split('#')[0].strip()]`, `Bscale`/DEQD-DEQS loc formats) | constants | A |
| H23 | 3596–3598, 3626–3633, 3664–3665 | 13 | Octal Listing html section: `<a id="octals">`, per-sector `<hr>`+MODULE/SECTOR heading+`heading` row, every `formatLine % rowList` row mirrored to html | memUsed/octals (wave-1) | A |
| H24 | 3670–3673 | 4 | footer: replay `htmlFooterLines`, close | asset file | A |
| H25 | template.html (asset, 96 L) | — | verbatim CSS/legend; legend row 84 references `flowchart.png` (reference only — byte-pinned in html, asset itself out of scope) | file bytes | A |

Not ported (restated): `if False` MACRO-listing dead block 3355–3366; changelog
comment l.124; `yaASMflowchart2.py` html page writers (flowchart mode, excluded).

## 2. Input-dependence / wave-2 coupling

Wave-1 already computes every input the **A** sites read: `symbols` (hops Vec,
insertion order preserved — `state.rs` `symbols: HashMap<String,usize>` + `hops:
Vec<Hop>`), `constants`/`forms` (`OrderMap`), `nameless`, `errors`, `memUsed`,
`octals`, `counts`, `lineFields`. `arithmetic360/IBM`/`lvdcMultiply` have zero
html coupling (never imported by the core — NOTES item 4). `forms` is populated
by wave-1 discovery (`discover.rs:341`), so the `fo` class paths are live in
wave-3a.

The **only** wave-2 dependency is the `macros` dict (populated by
`yaASMdefineMacros.py::defineMacros`, wave-1 NOTES seam item 1): H5 whole site +
the three embedded macro branches of H8/H10 (~9 stock LoC total). Consequence
for the oracle, not just the code: stock `--html` on `sample-1967.lvdc` emits
9 `class="ma"` spans (measured — MACRO-def lhs anchors), which a macros-empty
port cannot reproduce. Anchor numbering runs symbols → constants → macros →
forms, so with empty macros the form anchor ids stay contiguous and every 3a
golden is stable; once wave-2 lands, form anchor ids shift and ALL html goldens
re-pin. Therefore:

- **wave-2 branch fact-check**: `sw-152-lvdcasm2` is NOT pushed to origin
  (`git ls-remote` shows only `sw-152-lvdcasm` @ 751d6e4). Per the task rule the
  macro-dependent sites are **blocked-pending**. (Observed read-only: the live
  agent's local worktree `$SCRATCH_ROOT/ragc-sw152-lvdcasm2` has uncommitted
  wave-2 edits to `lex.rs/main.rs/preprocess.rs` + oracle copies of
  `arithmetic*.py`/`checkDuplex.py` — treated as in-flight, not scope input.)

## 3. Oracle plan (asm101s pattern — already the crate's own pattern)

- Extend `oracle/gen_goldens.py`: html cases = same runs + `--html` in argv;
  the 2-run byte-identical gate already covers `yaASM.html` if the file lands in
  `1.tree/` — `tests/golden.rs` byte-compares **every file** in `1.tree/`
  (auto-enumerated, zero harness change needed; verified by reading golden.rs).
  Vendor `oracle/template.html` verbatim (stock reads `sys.path[0]/template.html`
  → Rust port should `include_str!` it; oracle side just needs the file present).
- 3a goldens on existing macro-free corpora: `ptc` (octal echo H17 + octal
  listing H23 + W column), `past`, `kitchen` (EQU/DEC constants → cn table/anchors,
  errors → H13 fe, `# PAGE` → H14/H15/H12), `ptcsmall` (CALL/TELM `ma` opcode
  class via the hardcoded list — reachable without macros), `probe`, `s1967`
  **without** `--html` stays as-is.
- Corpus addition (one synthetic fixture, e.g. `htmlquirk.lvdc`): FORM def+call
  (H6/H10 `fo`), `=H'…'` operand + parenthesized-constant expr + REQ `#nnn`
  reassign (H9 regex paths), full-line `*` comment, col-71 flow char (`fl`),
  data-memory symbol (`va` vs `sm`), literal `=` pool (H21 non-empty), UNLIST
  suppression interaction with html, long symbol names past column 38 (H19
  pad-quirk). This is the only NEW corpus the 3a tier needs.
- 3b goldens: `s1967 --html` (9 ma spans measured) + any macro-calling deck —
  generate only after wave-2 lands/merges.

## 4. Split proposal

| tier | sites | stock LoC | blocked by |
|---|---|---|---|
| **3a** | 24 whole sites + the non-macro halves of H8/H10 (rows H1–H4, H6–H25) | ≈312 | nothing — wave-1 state sufficient |
| **3b** | H5 + macro branches in H8/H10 (4 sites, ≈9 LoC) + `s1967 --html` golden + macro-calling fixtures | ≈9 + goldens | `defineMacros` on `sw-152-lvdcasm2` — **unpushed** → blocked-pending |

Recommended sequencing: land 3a as wave-3 (one agent, ≈320 LoC transcription +
htmlquirk fixture + 6--8 new golden cases); wave-3b is a ≈9-LoC follow-up that
merges with/after wave-2 and re-pins ALL html goldens anyway (anchor ids shift
once macros enter the numbering stream) — do not pin s1967 --html early.

## 5. Determinism (measured, not deferred)

`lvdcasm-rs` is not on master (branch-only @ sw-152-lvdcasm), but the check is
oracle-side, so it was run directly: stock `python3 yaASM.py --html <
sample-1967.lvdc` run 3× — two runs in separate cwds and one with
`PYTHONHASHSEED=12345` — stdout, stderr and `yaASM.html` (2,036 lines) all
byte-identical. No host-dependent content: no time/os.path/random imports in
stock; the only `sys.path` use is reading `template.html` (contents copied,
path never embedded); `grep` of the emitted html shows no absolute paths; output
filename fixed `yaASM.html` in cwd. `gen_goldens.py`'s existing 2-run gate is
therefore sufficient. Port-side determinism risks to pin in 3a (not stock bugs):
Python dict insertion-order anchor numbering (H3/H4/H6 — Rust must replay
`hops` Vec / OrderMap order, never sort), H19 plain-length pad quirk, and the
single-handle plain/html write interleaving in H13–H18.
