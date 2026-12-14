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

`tests/golden/`: symtab 10.3k lines, srcmap 296, trace 148 (+nosym
variant), dbg 46 — merged stdout+stderr with C's buffering order
reproduced (stderr lines flush before block-buffered stdout, so the
Rust replay emits sink lines first).

## Verification

- `cargo test` (RUST_TEST_THREADS=1, `-j2`): 5 golden + 5 unit tests,
  all byte-exact vs committed goldens.
- `oracle/poison.py`: mutation matrix, fresh-scratch sequential,
  hang-counts-as-killed (see `~/.hermes/cache/scratch/logs/
  sw150_poison_symtab.log`); KILLED=x/y recorded in the batch ledger.

## Not done here (deliberate)

- debugger REPL (`cmd_fcm`/`cmd_poison`/`cmd_deposit`…): DOCUMENT-SKIP.
- `sectionColors`/`getSectionColor`: GUI-only (stock header comment).
- ANSI palette exercised only through the `L` color=1 cases.
- Adopting `yashuttle-support::{pb,json,strfmt}` in place of the
  private copies: later batch, same as cpuea/iop.
- root workspace member add: parent does it at merge (fleet rule).
