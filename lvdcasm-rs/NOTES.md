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

## Wave-2 seam (recon row 8 / tier T2 slot 8 — LATER agent's scope)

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