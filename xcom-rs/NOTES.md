# xcom-rs — port of XCOM-I.py's XPL/I tokenizer

Task: quartztester/ragc#48 row 10 ("XCOM-I").  Stock tree (READ-ONLY
source of truth): `/home/erik/workspace/agc-tools-virtualagc/XCOM-I/`.

## Recon verdict (module tier)

XCOM-I **is Python-centric** as the tracker's recon-first flag suggested:
`XCOM-I.py` (31 KB) is the driver, the parser/codegen lives in
`DECLARE.py`, `generateC.py` (161 KB), `parseExpression.py`, and the
statement modules (`ASSIGNMENT.py`, `CALL.py`, `DO.py`, `IF.py`, …).  The
`.py` files there are NOT "per-construct ASM101S modules" (they belong to
XCOM-I itself — the tracker row-9/10 grouping is a directory listing, the
construct files are XCOM-I's).  The C files (`runtimeC.c`, `sdfpkg.c`,
`sim360-source/`) are the *emitted-program runtime*, not the compiler.

It is a live, deterministic **text→text compiler front end**: `python3
XCOM-I.py --help` runs on stdlib alone, and it compiled `Tests/HELLO.xpl`
end-to-end on this box with no dependencies.  That puts it in port-policy
tier (a): the stock python runs as a **live oracle**, no compile step.

**Scope ported:** the pseudo-statement tokenizer, `xtokenize.py` (the
stock `xtokenize(scope, pseudoStatement)` function, ported line-for-line:
punctuation, radix numbers `0x/0b/0o/0q`, identifiers with break chars
`_@#$`, reserved/built-in tables with the `--xpl` table shrink, `MOD`→
`mod` operator, `^`→`~`, operator-pair repair (`< =`→`<=`), quoted
strings with `unterminated` flag, `unrecognized` fallback, `/?...?/` +
`/%...%/` directive short-circuit) **plus** the Python-repr dump layer so
differentials are byte-level over the stock objects themselves.

**Scope NOT ported (evidence-skip, named):** the full XPL/I→C compiler —
`generateC.py`, `parseExpression.py`, `DECLARE.py`, statement modules,
`guessINLINE.py`, `callTree.py` — a ~400k-line-of-python WIP whose own
README calls "a work in progress" (milestone #3, inline BAL, explicitly
unreachable).  Its end-to-end output embeds generation timestamps
(`datetime` in `generateC.py`), so it is not byte-differential without a
filtering layer; the tokenizer is the stable deterministic core the rest
sits on.  Also skipped: `XCOM-I.py`'s pseudo-statement splitter (inline
in the driver main loop, macro-expansion-tangled) — differentials drive
the tokenizer **per input line** instead, exactly the stock function's
contract boundary.

## Oracle mechanics (python3-live tier)

* `oracle/tokenize_probe.py` — imports the stock `xtokenize` from the
  pinned stock tree (STOCK env, read-only, runs from any scratch cwd),
  feeds it each line of each corpus file, and prints `repr(tokens)` per
  line; on the stock `int('', radix)` abort it prints `EXC:ValueError`.
  `standardXPL` is frozen at import from `sys.argv` (`parseCommandLine.py:292,346`),
  so the probe rewrites `sys.argv` before importing to drive `--xpl` mode.
  `getAttributes(None, …)` is always None; the `--declared=A,B` mode
  passes a one-level scope dict so the builtin-vs-identifier fork
  (`xtokenize.py:191-195`) is exercised on both sides.
* `oracle/run_goldens.sh` — corpus: every `.xpl` in the stock tree
  (77 files: root, `Tests/`, `Tests-Weaver/`, incl. `SPACELIB.xpl` 90 KB
  and `Tests/XCOM.xpl` 44 KB), the crafted `tests/fixtures/edges.xpl`
  under 3 modes (default, `--xpl`, `--declared`), and 4 stock files under
  `--xpl` (the mode only swaps the two tables; `edges.xpl` covers every
  removed word both ways).  85 goldens, 11 MB.
* `tests/golden.rs` — Rust binary output vs every golden, byte-equal,
  hard 0-diff asserts, first-differing line reported.
* Probe + CLI read with Python universal newlines (`\r\n`, `\r`, `\n`)
  and UTF-8 decode; both abort rc=1 without further files on decode
  failure (stock probe: traceback to stderr).  Stock corpus is 7-bit
  ASCII per the README contract.

## Fidelity notes (quirks ported on purpose)

* Pair formation slices the **raw** statement: `^^` yields
  `{'operator': '~'}` (the `^`→`~` token fix never forms a pair), while
  a *spaced* `< =` repairs the previous token to `<=`.
* `0x` at end-of-line is `[{'number': 0}, {'identifier': 'X'}]` (the
  `i + 1 < len` guard), but `0x;` aborts with ValueError (`int('', 16)`).
* Hex digit set is uppercase-only (`xtokenize.py:107-108`): `0X1f`
  tokenizes as number `0` + identifier `X` + identifier `F`.
* `MOD` check precedes the reserved table in both modes; `PROCEDURE` on
  a line latches `isProcedureDefLine` for the rest of that line, letting
  built-in names appear as identifiers in parameter lists.
* Tab is NOT whitespace to the stock tokenizer (`c == " "` only) →
  `{'unrecognized': '\t'}`.  Fixture line "TAB\tHERE" pins it.
* Python `isdigit`/`isalpha`/`upper` are Unicode-wide; the Rust port uses
  ASCII classes.  Corpus is 7-bit ASCII by README contract (§"Source Code
  of XPL or XPL/I Programs"); non-ASCII input is a documented boundary.

## Mutation kills (poison matrix)

See `~/.hermes/cache/scratch/logs/sw147_poison.log` (batch 119/120 run):
X01 digit-radix table, X02 operator-pair raw-slice, X03 directive
prefix, X04 builtins/declared fork, X05 string repr quoting — each sed
proven to change exactly the intended line and to flip at least one
golden test to FAILED.
Rerun in the sw147 combined matrix (see asm101s-rs/NOTES.md): P18 hex
digit-set case, P19 MOD keyword, P20 caret→tilde emitter — all KILLED
(20/20 matrix, survivors none after corpus retargets).
