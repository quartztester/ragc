# lvdcasm-rs — yaASM.py wave 1 (ragc #48, batch sw-152, recon row G / tier T2 slot 7)

Rust port of the LVDC/PTC assembler package `virtualagc/yaASM.py` — **wave 1
only**: the lexer, expression evaluator, preprocessor, discovery + assembly
passes, listing/`.tsv`/`.sym`/`.src` emission. Wave 2 (arithmetic + PTC flowchart/html half, slot 8) is explicitly
out; see "Wave-2 seam" at the bottom.

## Recon verdict

PORT (recon row G): `yaASM.py` is 7,466 py LoC across 15 files, pure stdlib
(sys/copy/re only), no third-party imports, deterministic byte output →
perfect live-python-oracle territory, exact precedent `asm101s-rs` (also on
master: verbatim stock sources in `oracle/`, generated committed goldens,
byte-diff test harness, mutation poison).

Consumed by name in `docs/yalvdc-rs-plan.md` as the assembled-PTC-program
fixture source for `yalvdc-rs` tests — that plan needs byte-exact listings
and `.tsv` images, which is what this crate produces.

## Scope boundary (what wave 1 ports)

From stock `yaASM.py` (3,694 L) this port transcribes:

- CLI/argv handling (all non-html switches), `# PAGE` handling, stdin
  line-munging (PAGE-number stripping, `*`/`$` col-1 comments, tab/space
  sprinkles, bciLines fixup, trailing-comma strip).
- `yaASMexpression.py` **in full** (it is imported by the preprocessor, so
  wave 1 cannot skip it): tokenizer, shunting-yard, BCD `E`/`B` scale math,
  `hround` (the standalone REPL under `--test-expressions` is not ported —
  it is a dev tool, zero effect on assembly output).
- `yaASMpreprocessor.py` **in full** (EQU/REQ/DEQD/DEQS/CDS/TABLE/TELD/
  TELM/CALL expansion incl. AC1..AC5 registers, SHL/SHR constant folding,
  IF/ELSE/ENDIF conditionals, mangled `#NNN` symbols, unlistSuffix,
  wrong-field errors).
- Pass-3 discovery loop (symbol table, LOC/DLOC allocation, ORG/USE/WORK/
  BLOCK/VEC/MAT/BSS/BCI, checkLOC sector switch, TELD/TELM recording,
  adder/remover tracking for TMI/TNZ).
- Pass-4 assembly + the full listing printer (`lineFieldFormats`, both ptc
  and non-ptc field layouts), errors echo with stock's global
  `errorsPrinted` dedupe quirk, `*` remap marker, W column, `# PAGE` header
  blocks, `.tsv`/`.src`/`.sym` writers, octal-listing tail, all summary
  tables (Symbol/Literal/Constant/Assembly-message summary), unOP/unHOP.

Stock quirks pinned by goldens (do not "fix"):

- `errorsPrinted` reset (yaASM.py:3272) is **dead code** — the sync at 2484
  keeps `lineNumber == lastLineNumber`, so repeated identical error texts
  are suppressed for the whole run. Ported verbatim; `kitchen.lvdc` pins it.
- `addError` counts each message once per line bucket; duplicate texts in
  the same bucket are silent.
- `getRoof` caps sector 0o17 roof at 0o374 (3 reserved words).
- `%d: ` error prefix actually prints `nn` (the tuple's first element), not
  the line number — `pyfmt("%d: %s", ...)` preserves that.
- Stock `checkLOC`'s "No memory available at current location" is emitted
  during discovery even when the instruction still assembles normally.

## Oracle + goldens

- `oracle/yaASM*.py` — verbatim stock sources (5 modules the core imports;
  `arithmetic*`/`lvdcMultiply`/`flowchart*` NOT needed by wave 1).
- `oracle/gen_goldens.py` — drives **live python3** against the stock
  oracle; every case run twice and must be byte-identical (2-run gate)
  before writing `tests/golden/<case>/1.{args,stdin,rc,stdout,stderr,tree/}`.
  Env `STOCK_YAASM=<path>` points at the authoritative stock tree.
- 8 cases: `s1967` (stock `sample-1967.lvdc`), `ptc`
  (`PTC-ADAPT-Self-Test-Program.lvdc8 --ptc` with its `.tsv` cross-check →
  Mismatches: 0 line pinned), `past` (`PAST.lvdc --ptc --past-bugs`),
  `kitchen` (synthetic: EQU/DEC/OCT/HOP*/TRA/TMI/TNZ/SHL/SHR/EXM/ORG/USE/
  HOP-constant/unknown-op + `# PAGE`), `ptcsmall` (IF/ELSE/ENDIF, TELD/
  TELM, CALL, BCI, HPC, TABLE, ptc SHL), `probe` (two-HOP program),
  `help`/`bogus` (CLI rc/stderr paths). The three real corpora together
  cross-check ~12,000 assembled words against the stock `.tsv` images.
- `tests/golden.rs` byte-compares rc/stdout/stderr and every side file
  (`yaASM.src/.sym/.tsv`) in a fresh scratch cwd; cases sorted, never
  readdir-ordered.
- Macro inputs: stock `sample-1967.lvdc` is assembled **with its MACRO
  bodies inert** (see seam). Verified equal to the full-oracle listing
  (byte-identical, `tests/golden/s1967`), i.e. no macro is ever *called* in
  the wave-1 corpus. Inputs that call macros abort like stock does with
  undefined labels — wave 2 turns `defineMacros` on.

## Poison

`oracle/poison.py` — 12 semantic mutants + 1 comment-only survivor control.
First sweep surfaced three *equivalent* mutants that survived and were
replaced (recorded so wave 2 does not re-propose them):
`& 0o77774 → & 0o77777` (the mask's low two bits are structurally zero after
`value << 2` — a vestigial mask), the sector-`0o17` roof rule (no corpus
fills a sector to word `0o375`), and the `"%d:" → "%o:"` error prefix (the
tuple's `nn` is always 0, stock `addError` default).
Pre-flight asserts every anchor appears exactly once in the pre-sweep copy;
sweep runs in a private `mkdtemp` under SCRATCH_ROOT with its own
`CARGO_TARGET_DIR`, sequential, `preexec_fn=os.setsid` +
`killpg(SIGKILL)` on 600 s timeout; baseline must be green first.
`ONLY=<ids>` for domain-splitting, `SURVIVOR_CHECK=1` runs only the control
(must SURVIVE; proves survivors are reported honestly). Exit 0 only with
zero survivors. Recipe:

    SCRATCH_ROOT=/tmp/opencode/workspace/fleet python3 oracle/poison.py

Result this batch: 12/12 semantic mutants KILLED (rc=101), control SURVIVED
as designed; log at SCRATCH_ROOT/lvdcasm-poison-full.log. Killed-or-written:
the only survivors ever seen were the three equivalents documented above
(then replaced); no semantic mutant survives.

## Wave-2 seam (recon row 8 / tier T2 slot 8) — RESOLVED by wave 2; see Wave-2 record below

Explicit module/function-granularity boundary of everything wave 1
deliberately does NOT port (stubbed or absent — nothing else in the crate
touches these):

1. `yaASMdefineMacros.py::defineMacros` (the whole function) — **the only
   stub**. It would populate `st.macros` (pass 1: MACRO header parsing,
   `SPACE n`, arg bookkeeping, duplicate/illegal-name errors). The macro
   *expansion* branch in `preprocess.rs` (`e.macros` lookup, arg
   substitution, nested `#NNN` mangling) IS ported and byte-exact; since
   `macros` is always empty in wave 1 it is never entered. Wave 2 =
   implement `defineMacros` in `lex.rs` + wire `main.rs` pass 1; nothing
   else changes. (`lineSplit` itself is fully ported in `lex.rs`.)
2. `yaASMflowchart.py` (581 L) + `yaASMflowchart2.py` (964 L) + `--flowcharts`
   flag + `sdl.ps`/`.dot.ps.png` emission — NOT ported, NOT stubbed (flag
   parsed, ignored). EVIDENCE-SKIP candidate per jWiz precedent (needs
   external dot/ps2png); row-8 agent decides.
3. `--html` + `template.html` + colorizer (applyClass/colorizeSymbol/
   constantAnchors/`<a id=` anchors, ~250 L of printLineFields) — the html
   branches inside pass 4 are omitted at ~40 `if htmlFile != None` sites
   (flag parsed, `htmlFile` fixed `None`); wave 2 fills those sites.
4. `arithmetic360.py` (266 L), `arithmeticIBM.py` (284 L),
   `lvdcMultiply.py` (75 L) — NOT imported by the assembler core at all
   (stock's `#import arithmeticIBM` is commented out at yaASM.py:190; they
   are standalone BCD/IBM-float helpers feeding DEC/OCT constant debugging).
   Not ported, not stubbed.
5. `checkDuplex.py` (187 L), `leftSequence.py` (84 L), `unOP.py`/`unHOP.py`
   (67+29 L) — standalone `__main__` dev tools, never imported by the
   assembler core; not ported.
6. `yaASMexpression.py`'s `--test-expressions` REPL driver (evaluator ported).

Anything in `src/` marked `wave-2 seam` in a comment is this agent's only
concession to row 8; wave 2 must not need changes elsewhere.
## Wave-2 record (this batch)

Items 1, 4, 5, 6 of the seam are ported; items 2-3 are EVIDENCE-SKIPped
(receipts below).

### defineMacros (seam item 1)
`lex::define_macros` ports `yaASMdefineMacros::defineMacros` verbatim
(including the leaked loop-variable `n` used for the trailing
"MACRO without ENDMAC" error index and the ASCII-only `py_isdigit`
shortcut), wired at the pass-1 site in `main.rs` (stock yaASM.py:1294).
Two fidelity fixes over wave-1 guesses: only ZERO-arg macro calls are the
no-op at discovery (stock 1480) — wrong-arg-count calls fall through to the
unknown-operator error — and the "Wrong number ... of macro arguments:"
message uses Python's single-quote list repr. Goldens `macros`,
`macroerr`, `ptcmac` exercise CALLed bodies: multi-arg, zero-arg, nested
macro-calls-macro, `SPACE n` bodies, `=expr`/`==expr` fixup propagation,
`&C1`, wrong-arg call, illegal/duplicate/dangling macro names, `--ptc`.
Corpus scan (`$SCRATCH_ROOT/scan_macros.py`): no stock file calls macros
(sample-1967.lvdc defines 6, calls 0), so wave-2 fixtures are synthetic.

### Standalone tools (seam items 4-6) — ported as src/bin/
`unOP`, `unHOP`, `checkDuplex`, `leftSequence`, `arithmetic360`,
`arithmeticIBM`, `lvdcMultiply`, `yaASMexpression` (the
`--test-expressions` REPL; the evaluator itself is wave-1 `expr.rs`).
Stock tool scripts vendored into `oracle/`; the REPL tools (`--test`,
`--test-expressions`) loop `while True: sys.stdin.readline()` and SPIN
FOREVER at EOF, so their goldens run through `oracle/eof_exit.py`
(readline at EOF -> SystemExit(0)); non-REPL tools need no shim.
`tests/golden/<case>/1.bin` selects the Rust binary (golden.rs); cases
whose stock death is a path-dependent Python traceback pin rc=1 + empty
stderr instead of traceback bytes (gen_goldens `TOOLS[...,tb]`).

Stock quirks pinned by these goldens, do NOT "fix":
- lvdcMultiply returns the constant 0o777777776 (the p computation is
  dead; it is pure, so the dead body is not ported — that is the receipt).
- leftSequence reads its TABLE from stdin (queries from argv); its
  "not found" report is dead code (`if i == range(...)` compares int to
  range); empty table + >=1 query dies on the unbound-`i` NameError
  (rc=1). `--check` in arithmeticIBM computes a B-scale then ignores it
  (stock passes default 26 to ibmToOctal); its int() on the B-scale is
  OUTSIDE the try (rc=1 crash).
- checkDuplex: single-arg stderr dies for corrupted data/type fields,
  two-arg dies (trailing space even for empty line) for corrupted line /
  bad address.
- unHOP/leftSequence crash (rc=1, no message) where stock raises an
  uncaught traceback.
- 360 REPL lacks '-' and the --system banner; ibmToOctal XORs negatives
  only in the 7090 variant. The two REPL headers differ by exactly two
  lines (parametrized in `ibm::repl_lines`).
- `py_float_repr` now matches CPython's ties-to-EVEN at exact decimal
  midpoints (ryu ties away). Detected exactly via the 31-digit expansion;
  provably a no-op for every non-midpoint, so no wave-1 output changes
  (full suite re-verified). This fires on IBM-float outputs like
  4063.4920043945312 (P.CSR) — ryu alone gives ...313.

### EVIDENCE-SKIP (seam items 2-3) with receipts
`yaASMflowchart.py` + `yaASMflowchart2.py` (1545 L) and `--flowcharts`:
NOT ported. Receipts: (a) never imported by yaASM.py (grep: the only
mention is a filename-formatting comment at 2326); (b) their purpose is
emitting `.dot` files for the EXTERNAL graphviz toolchain — the script
docstring's own pipeline is `dot -Tps -l sdl.ps` with `sdl.ps` from the
graphviz source tree; `which dot ps2png gs` are all empty on the fleet
host, so nothing downstream is verifiable here; (c) no stock corpus or
oracle path consumes their output. Inside the assembler, `--flowcharts=D`
without `--html` has literally zero output effect (the link text is only
emitted into the html stream).
`--html` + template.html + anchors/colorizer: STAY stubbed (flag parsed,
`htmlFile` fixed `None`, no yaASM.html emitted). Receipts: (a) requires
`sys.path[0]/template.html` and 28 interleaved `file=htmlFile` print
sites inside the pass-4 printer (grep counts them; wave-1 documented the
~40 `if htmlFile != None` omissions); (b) purely cosmetic presentation of
the same listing — none of the assembler's semantic products (.src, .sym,
.tsv, octal cross-check, summary tables) change; (c) no file in the stock
tree invokes `--html`. Porting would be a ~3700-line-file-wide cosmetic
diff with zero golden surface except the decorative file itself. If ever
demanded: golden one kitchen-with---html stock run and fill the sites.

### Wave-2 verification
Goldens: 24 cases total (11 assembler incl. 3 macro fixtures + 13 tool
cases), byte-exact rc/stdout/stderr/tree, 2-run stable via gen_goldens.
Unit: 20 passed. Poison: 27 mutants — all KILLED (rc=101); the
comment-only control SURVIVED as designed. Wave-2 additions cover:
zero-arg-discovery narrowing, SPACE registration, python list repr in the
wrong-args message, str-vs-repr in the shunting-yard error, the CPython
ties-to-even branch of py_float_repr, all three ibmToOctal/toIBM
constants, the lvdcMultiply constant return, unOP op-0o16 dispatch + SHF
mask (fixture carries inputs hitting CDS/SHF-generic/SHL/SHR/EXM), the
unHOP IM field, the leftSequence `<` boundary (fixture queries 200,
exactly a table entry), and two checkDuplex report fields. The arith
fixture pins `0.000467` specifically because its fraction lands at the
rounding boundary where stock's +0.5 is observable (the first candidate
found by brute-force scan against the live stock toIBM).

## Wave-3a record (this batch) — the `--html` emission tier

WAVE3-SCOPE.md sites H1-H25 (no-macro subset) transcribed into new
`src/html.rs` (template asset via `include_str!("../oracle/template.html")`,
3-pass header/footer split, applyClass/colorizeSymbol/colorizeOperand/
colorize, anchor ctx) plus the `file=htmlFile` echoes threaded through
emit.rs (listing re-render + flowchart link + page-break hr + error/mo/PAGE
echoes), tables.rs (summary hr, wn/fe echoes, 4-column table machinery with
html mirror + plain-length pad quirk, symbol/literal/constant/octal html
sections) and main.rs (template header, H24 footer replay, yaASM.html write).

Ground truths worth keeping:
- **Anchor aliasing** (found via pasthtml): `symbols[u] = symbols[original]`
  aliases hop dicts, so the anchor loop's write lands in the SHARED dict —
  last aliased key wins for every sharer (PAST: `VAR1` at dict position 41
  is anchored `a1914`). Replayed by writing anchors into the hop arena,
  then reading back per name. Mutant `html-alias-first` pins it.
- **symbol_order**: python dict insertion order replayed via
  `State::sym_insert` (all six former `symbols.insert` sites).
- Stock opens `yaASM.html` at argv-parse time; we buffer and write at exit —
  only observable if the process dies mid-run (shortcut, no pinned case does).
- Stock's `# PAGE` echo gate is `pageNumber > 0`; `%1s % ""` = one space, so
  `field[0] == "W"` sees `"W"` only from real traField content.
- Operand `#nnn`-strip (2196-2202) ported but UNPINNABLE per
  lvdc-synth MANIFEST (listings print originalLine; mangled names never
  reach the listing operand text) — deliberately no mutant (would SURVIVE).

### Wave-3b pointer — CLOSED by wave-3b (below)

### Wave-3a verification
Goldens: 30 cases (24 existing byte-unchanged + 6 `--html` cases: kitchen,
probe, ptcsmall, PTC, PAST, htmlquirk; html rides 1.tree/ byte pins, 2-run
stable vs live stock oracle). New fixture htmlquirk.lvdc(+.tsv) covers
mo-escape, col-71 flow flag + flowchart link, FORM fo, `=H'`,
paren-constants, REQ `#nnn`, UNLIST gate, WORK ROOF wn, PAGE hr, tsv
mismatch flood + Missing-octal fe, >38-col table pad quirk; cross-checked
against lvdc-synth MANIFEST fx-html-* fingerprints (fo/=H'/paren/REQ/fl all
fire). Cargo: lvdcasm-rs/Cargo.toml gains an empty `[workspace]` (root
Cargo.toml frozen; crate was not a workspace member, cargo refused to build
in place). Poison: 44 mutants + control — full sweep rc=0, all KILLED,
comment-only control SURVIVED (log: $SCRATCH_ROOT/lvdcasm3-poison-full.log).

### Wave-3a follow-up: control-anchor failure in parent repro was env contention, not the anchor
Parent full-sweep repros of 1b082a7 (twice) died on `equiv-control KILLED (control
failed: it changed behavior)`. Root cause, with evidence:
- The control anchor is line 1 of `src/emit.rs`, a pure `//!` doc comment; the
  applied diff touches comment bytes only. `ONLY=equiv-control python3
  oracle/poison.py` on a fresh clone is rc=0 (baseline green + control SURVIVED),
  and a hand-applied edit passes the full golden suite — the edit is provably
  equivalent (no string/regex anchoring, no real code).
- `tests/golden.rs` uses a FIXED scratch dir `$TMPDIR/lvdcasm-gold-<case>`.
  With the fleet's shared `TMPDIR=$SCRATCH_ROOT/tmp`, concurrent poison sweeps
  on this host delete/rewrite each other's scratch dirs mid-compare: two
  hand-run golden binaries sharing TMPDIR panic at `golden.rs:106`
  (read NotFound — a tree file vanished while being compared), impossible
  single-process. The control is the sweep's only run that *requires* rc==0
  (baseline aside), so it is the only place the race surfaces; host was
  running ~27 parallel sweeps and one parent mutant even hit the 600s build
  timeout (`KILLED? rc='TIMEOUT'`).
- Fix (oracle/poison.py only; all 44 real mutant anchors byte-identical):
  per-sweep private `TMPDIR` in `env_for`, every applied edit printed before
  it lands, and the control-failure line now shows the raw rc instead of
  asserting "changed behavior".

## Wave-3b record (this batch) — macro-html sites, tier complete

The four class-B sites (WAVE3-SCOPE §2): H5 macro-anchor loop (stock
2081-2083) added to `build_ctx` between constants and forms — dict order =
defineMacros registration order, no aliasing (each MACRO header builds a
fresh dict, yaASMdefineMacros.py:113, so a flat `mac_anchor` map suffices,
unlike the symbols hop-arena replay); `ma` branch in `colorize_symbol`
(2186-87); MACRO-lhs `ma` + anchor in `colorize` (2284-86); `opcode in
macros` folded into the CALL/TELM `ma` opcode branch (2294).

Ground truths: macro operands only reach the `ma` href when the name is
not also a symbol — pre-pass-4 `sym_anchor` lacks pass-4 references, so
`T2 M1 M1` (macro arg = macro name) pins 2186-87. MACRO-def lhs anchors and
nested-body macro-name opcodes fire on the def listing itself; s1967
(6 defs, 0 calls) measures 9 `ma` spans, matching the dossier.

Goldens: +3 = 33 (s1967html def-only; macroshtml calls incl. wrong-arg
error path; NEW fixture macform.lvdc pins the symbols->constants->macros->
forms anchor interleave (START/T2/C1 a0-a2, M1 a3, M2 a4, F1 a5) plus the
macro-name operand href `#a3`). The 3a html goldens stay
byte-unchanged (macro-free decks; verified by test suite, no golden dir
modified). 2-run stable vs live stock oracle.

Poison: +5 macro mutants (html-mac-anchor id, html-mac-order reversal,
html-ma-symbol map-swap, html-mac-lhs, html-mac-op) = 49 + control; full
sweep rc=0, all KILLED, control SURVIVED (log:
$SCRATCH_ROOT/lvdcasm3b-poison-full.log). Html tier complete per scope
checklist: all H1-H25 sites ported; only `--flowcharts` graphics stay
excluded (EVIDENCE-SKIP, scope §"Not ported").

## Wave-4 record (this batch) — flowchart generators (yaASMflowchart/2)

Stock `yaASM.py` only injects the flowchart *link* (`--flowcharts=D`,
yaASM.py:2320-2343, ported in wave-3 `emit.rs`); the graph *generators* are
the two standalone scripts, now ported as `src/bin/yaASMflowchart.rs` +
`src/bin/yaASMflowchart2.rs`. Both read stdin, are pure-stdlib deterministic,
and write one `.dot` file per J..H chart into the cwd — the whole emitted
file set rides the `1.tree/` byte-compare.

Stock quirks pinned (mutants `fc1-*`/`fc2-*`): duplicated-Y prints
"Duplicated N" (fc1 508-519); an unrecognized node type prints with the
*previous* node's attribute string (stale `attributes` leak; first-node =
NameError); `startLine = lineNumber` at a duplicated J reads the global the
previous chart's `printFlowchart` advanced (fc2err `.dot`/SECOND_START
chain); `lhs[:0] == "("` (upstream typo) disables FLOW-label uniquification;
empty chart title writes a file literally named ".dot"; `nodes[1]` IndexError
when a chart accumulates <2 nodes (tb-pinned rc=1); `--help` exits 1.
fc1's textwrap subset (hyphen/em-dash chunking, break_long_words=False) and
fc2's custom uniform-line wrap are ported verbatim; fc2 stock's three
SyntaxWarnings (invalid escapes :187-189) embed the script path, so all fc2
cases run under `-W ignore` (gen_goldens `nowarn` flag).

Goldens: +16 = 49 (fc1 kitchen --sdl/--left-justify/--inconsolata, J-blank,
fx-flowchart, empty-J traceback; fc2 kitchen --no-sdl/--simplified,
--print-nodes, FLOW READ/STAR/NODE debug deck, error deck, J-only traceback,
--help). Fixtures are synthetic (`tests/fixtures/fc*.lvdc`, all lines
exactly 71 chars so col-71 marks land where stock reads them) — no stock
deck carries flowchart markup except the 4-line fx-flowchart.lvdc.
2-run stable vs live stock oracle (oracle/yaASMflowchart*.py vendored).

EVIDENCE-SKIP (graphics half): the graphviz render chain
(`dot -Tps -l sdl.ps` -> ps2png, `flowchart.png` asset) is external-binary
territory — deterministic .dot emission is the portable surface and is
fully ported; sdl.ps is a graphviz library asset, not code.

Poison: +19 flowchart mutants (shape tables, node-id format, message texts,
`:s`/`:n` ports, hyphen-wrap step, Q width, font swap, startLine leak,
THRU prefix, "A"-suffix split, <2-node guard, fallthrough=1, self-loop
swap, --help text) = 68 + control; full sweep rc=0, all 68 KILLED, control
SURVIVED (log: $SCRATCH_ROOT/lvdcasm4-poison-full.log). yaASM.py package
half complete: every stock module now has a ported surface except the
graphviz render chain (EVIDENCE-SKIP above).
