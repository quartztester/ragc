# yashuttle-symtab — yaGPC2 T6 symtab tier (ragc #48 row 13, batch sw-150)

Rust port of the deterministic symbol/source-mapping codecs:
`symboltable.c`, `sourcemap.c`, `trace.c`, plus the pure-parse seam of
`debugger.c`. `#![forbid(unsafe_code)]`, std-only, zero deps. Byte-exact
against a stock-C oracle (verbatim stock `.c/.h` + argv `probe.c`).

## Scope / seams

- **symboltable.c** → `src/symtab.rs`. Sections sorted by address at
  load (Rust stable sort; glibc qsort on the tiny fixture sizes is
  insertion-sort stable — the 59-file stock corpus has **zero**
  duplicate section addresses, so tie order can never diverge; the
  tiebreak on insertion index makes the port stable by construction).
  `load` diagnostics (verbose "Loaded ..." lines, "Could not load
  symbols:", ENOENT text) go through a caller-supplied `Sink` instead of
  fd 2, making them golden-testable (pattern adopted from
  `yashuttle-support::opts`).
- **sourcemap.c** → `src/sourcemap.rs`. Multi-unit loader, codeRanges
  gate, "nearest addr ≤ query" binary search. Quirk pinned: a statement
  whose JSON lacks `lines`/`halmat` gets count −1 (`json_arr_count` of
  NULL), and `lookup()` *returns* that −1 as its success count —
  `srcmap_edge.json` fixture drives `K EDGE 180` → `rc=-1`.
- **trace.c** → `src/trace.rs`. Line/debug composers + reg-dump
  formatter. All C buffer sizes preserved and **exercised**: the
  changes blob 2048, wrapped blob 4096, `prefix[400]`, disasm rpad
  buffer 256, lpad/as_hex buffers 32/24, per-line 200 — the huge W/D/L
  cases (probe change array raised to 512) truncate *mid-token* at
  exactly those caps in the goldens. `T=%.2f` uses half-to-even ties
  (`0.125 → T=0.12`) matching glibc.
  - **reg-dump seam**: stock pulls bank/R/FP/PSW fields from a live
    `CPU` (`psw_get_reg_set/nia/cc/bsr/dsr`, `regFiles[bank]`). CPU/PSW
    field extraction belongs to the CPU tier (and PackedBits'
    shifted-descriptor quirk is owned by `yashuttle-support`), so the
    port takes a `RegDumpIn` struct; the goldens' `# G` lines record
    the stock accessor outputs as the golden INPUT and the six `G|`
    dump lines as the golden OUTPUT — the seam inputs are themselves
    C-produced, not hand-guessed.
- **debugger.c** → `src/dbg.rs`: the four pure statics only
  (`format_addr_plain`, `format_addr`, `resolve_addr`, `tokenize`,
  `split_digit_suffix`, debugger.c:125–182, 1085–1125). The rest
  (REPL loop, `dispatch_command`, `show_*`/`cmd_*` printf trees,
  AGEHarness/stdin coupling) is DOCUMENT-SKIP per the jWiz precedent.
  The oracle compiles the same five functions byte-for-byte via
  `oracle/support/dbg_extract.c` (diffed against debugger.c at port
  time; two documented surgeries: `static` removed, `age->sym` →
  `*sym`). Pinned quirks: `split_digit_suffix` no-ops at
  `argc >= DEBUGGER_MAX_TOKENS(8)`, the `x32` exclusion, the
  `static char digitBuf[32]` overflow guard, `resolve_addr`'s 63-byte
  upper-case cap and strtoul truncation to low 32 bits
  (`1234567890abcdef → 0x90ABCDEF`).
- **support deps** re-ported privately (json.c, strfmt.c, C-lexical
  strtod/strtoul): same as cpuea/iop carrying private PackedBits
  copies — nothing here edits `yashuttle-support`; adoption can happen
  at a later merge. `strfmt::as_hex` quirk pinned: negatives pad
  BEFORE the sign (`-255 → "00000-ff"`), `str_rpad` multi-char pad
  OVERSHOOTS `length` (the C loop has no JS slice cap).
- **json number scan** (stock json.c): scans a decimal prefix and hands
  it to C-lexical strtod — so `1e` → 1, `1E5`/`1e+2` parse, but a hex
  literal `0x10` fails the scan (the `x`) and aborts the document.
  Verified by probe (`tiny.sym.json` uses all four shapes).

## Layout

- `oracle/stock/` verbatim symboltable/sourcemap/trace `.c/.h`;
  `oracle/support/` verbatim json/strfmt/util/regmem/compat/envcache +
  `dbg_extract.c`; unreachable headers (`cpu.h`, `ageharness.h`,
  `ap101.h`, `iop.h`, `yaGpcIntegration.h`) come from the read-only
  stock checkout via `-I` (`YAGPC2_SRC` override), the yashuttle-iop
  pattern.
- `oracle/probe.c`: argv-driven oracle — `symtab <json> <verbose>
  <cases|->`, `srcmap <json> <cases|->`, `trace <lnk101|none> <cases>`,
  `dbg <lnk101> <cases>`. `|||` separates the disasm tail; `@EMPTY@`
  carries empty argv entries through bash/strtok.
- `oracle/gen_cases.py` → `tests/fixtures/inputs/*` (committed),
  `oracle/run_goldens.sh` → `tests/golden/*.out` (committed).
  `cargo test` never needs gcc.
- Fixtures: 4 real stock `-lnk101.json` (countup, 176-P, hello, roll —
  roll pins `get_label_at` first-match with 4 symbols sharing addr
  336), 2 real `.srcmap.json`, plus hand `tiny.sym.json` (lax numbers,
  dup JSON keys, absent names, nameless sections, `.symtypes.json`
  suffix swap), `selfpollute.json` (non-`.sym.json` path → symtypes
  read from the file's own top-level object), `srcmap_edge.json`,
  `bad.json`, `orphan.sym.json` (missing symtypes file), truncated /
  empty-units srcmaps, ENOENT paths.

## Goldens

`tests/golden/`: symtab 10.4k lines, srcmap 298, trace 147 (+nosym
variant), dbg 47 — merged stdout+stderr with C's buffering order
reproduced (stderr lines flush before block-buffered stdout, so the
Rust replay emits sink lines first).

## Verification

- `cargo test` (RUST_TEST_THREADS=1, `-j2`): 5 golden + 5 unit tests,
  all byte-exact vs committed goldens.
- `oracle/poison.py`: mutation matrix, fresh-scratch sequential,
  hang-counts-as-killed (see `~/.hermes/cache/scratch/logs/
  sw150_poison_symtab.log`).
  Final sweep: **KILLED=72/72** (hang/timeout counts as killed per fleet
  rule). Six further mutants were dropped as provably equivalent with
  call-site proofs below (78 authored → 72 run).

## Poison: dropped mutants — extensional-equivalence proofs

Six mutants were run once, survived, and dropped after being proven
unobservable (iop P06/P07 standard — proof cites the call-site argument,
not silence):

- `tr_2048_offby1` (`*pos < 2048` → `< 2047` inside the changes-append
  closure): at `pos == 2047` the original computes
  `take = min(len, 2047 - 2047) = 0` and appends **zero bytes** —
  byte-identical to the mutant skipping the append; for `pos < 2047`
  both append and for `pos >= 2048` both skip. No input distinguishes.
- `tr_blob4095` (D-line changes-blob cap 4096 → 4095): observable only
  if `prefix_len + min(blob_len, 4094) < 4095 <= prefix_len + 4094`,
  i.e. `prefix_len == 0`; the sole call-site (
  `trace_format_debug_line`) builds `prefix` via
  `"[%s] %s%s%s: %s %s  %s"` — structurally >= 10 bytes. Dead at every
  call site.
- `sm_no_addrs_gate` (drop `addrs.is_empty()` early return): the
  binary search below yields `best = -1` → `None` for an empty vector
  — the defensive gate never changes an output.
- `sf_lpad_window128` (lpad 256-byte window → 128): every `str_lpad`
  caller in this crate passes `step.to_string()` (≤ 20 bytes, i64) —
  no input reaches either window edge; the 256 window is kept purely
  for stock API fidelity.
- `sn_exp_gate` (`if any` → `if any && e > 0` in the strtod exponent
  rollback): the guard can differ only with exponent digits evaluating
  `e == 0`, where `10**0 == 1` and the token strings ("2e0" vs "2")
  parse to the same f64.
- `json_nul_cut` (drop the NUL truncation at `json_parse` entry):
  `Ps::at()` models EOF as byte 0, so a raw NUL and end-of-buffer are
  indistinguishable at every scan position — string scans fail on NUL in
  stock too (json.c:89–94), structural scans fail identically, and bytes
  after a complete top-level value are ignored by the trailing-garbage
  tolerance quirk. The cut rewrites trailing bytes into the EOF they
  already behave as; no result changes. The NUL-inside-string
  parse-fail unit remains as the visible-semantics pin.
  Two NUL-bearing fixtures (`nulafter.json` = valid doc + NUL + a
  second poisoned doc; `nulmid.json` = NUL mid-object) run through the
  stock oracle probe pin Rust==C agreement empirically: stock's
  strlen-based parser sees the prefix (loads ep=5, ignores the
  poisoned tail) and fails the mid-doc NUL — goldens show the Rust
  path byte-identical. And stock-produced inputs never carry embedded
  NULs at all: symtab/symtypes/srcmap JSON is emitted by the linker
  and gen_source_map tooling (pure text), and every C writer on the
  read path uses snprintf with explicit widths that stop at NUL
  themselves — so on the stock corpus the cut never engages.

All other 13 survivors from the first sweep were coverage gaps, not
equivalences: fixed by fixtures/units (`K 123` all-digit token, multi-
token `W 0 PRE`, dup `name` JSON key, `1e+4`/`1E-5` exponent forms,
uppercase `\u00E9` escape in a symbol name, duplicate `stmt` number +
`K EDGE 110`, NUL-inside-string parse-fail unit, 2-byte CESU unit,
uppercase-hex escape unit) and re-run to full kill.

## Dedupe after merge

Private copies in this crate of modules canonically owned by
`yashuttle-support`: `src/json.rs` (stock json.c), `src/strfmt.rs`
(stock strfmt.c) and the C-lexical parsers `src/strnum.rs`
(strtod/strtoul shapes that support's opts also re-derives). Adoption
of support's canonical `json`/`strfmt` (+ possibly a shared `strnum`)
in place of these copies is a later-batch merge item — nothing here
edits `yashuttle-support`, same convention as cpuea/iop's private
PackedBits copies.

## Not done here (deliberate)

- debugger REPL (`cmd_fcm`/`cmd_poison`/`cmd_deposit`…): DOCUMENT-SKIP.
- `sectionColors`/`getSectionColor`: GUI-only (stock header comment).
- ANSI palette exercised only through the `L` color=1 cases.
- Adopting `yashuttle-support::{pb,json,strfmt}` in place of the
  private copies: later batch, same as cpuea/iop.
- root workspace member add: parent does it at merge (fleet rule).

Harness note (fleet hygiene A, #48): poison.py adds whole-table anchor count==1 pre-flight, POISON_EXPECTED-aware survivor exit-gate, and scratch/target placement under $SCRATCH_ROOT.
