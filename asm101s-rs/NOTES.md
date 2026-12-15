# asm101s-rs — ASM101S recon + port notes (ragc #48 row 9, sw-147)

## Recon verdict: PORT (python-centric, deterministic text↔EBCDIC tooling)

`agc-tools-virtualagc/ASM101S/` is pure Python 3 stdlib (no pip, no compile).
It is the toolchain around the AP-101S (X-15 research-aircraft computer) and
its XPL/I-style source language: an `ASM101S.py` driver plus per-construct
modules (ASSIGNMENT.py, DO, IF, ...), `.xpl` example programs, and standalone
conversion utilities. The full ASM101S *assembler* is exploratory /
multi-module and its runnable end-to-end path is not pinned by the repo; the
two utilities with a clean CLI contract and stock test surfaces are the
high-value deterministic cores:

* `ibmHex.py` — IBM System/360 hex-float literal converter (decimal,
  prec=20 context; CLI, `--test`, `--help`, arg-list modes).
* `asciiToEbcdic.py` — ASCII/UTF-8/EBCDIC file converter (`--file`, folder
  mode, `--remove` header stripping, `--columns`, crash paths).

The per-construct ASSIGNMENT/DO/IF modules and `*.db`/notes material are
evidence-skipped: no runnable CLI produces byte-stable output for them
without the (unfinished) driver wiring.

## Port

Crates: `asm101s-rs` with bins `ibmhex` (ibmHex.py) and `a2e`
(asciiToEbcdic.py), plus `oracle/fnprobe.py` + `oracle/gen_goldens.py`
(stock Python 3 as LIVE ORACLE at repo HEAD, read-only, run from scratch cwd).

### Differential tier

* 184 CLI/function goldens (`tests/golden/{ibmhex,fn,a2e}/`): stdout bytes +
  rc must match exactly; `a2e` additionally diffs the whole resulting cwd
  tree byte-for-byte (converted files, `.ebcdic` side files, folder mode).
* Corpus: stock literals harvested from shuttle docs + crafted edges
  (2^53+1, prec-20 ties at half-even, carry-out-of-fraction
  `D'0.232830643653869628E-9'`, e=127/128 overflow boundary literals 2^63 /
  2^64, 9-hex-digit pair fields, bad hex, partial-output-then-crash argv,
  `{:>15}` pad edges), fn-surface probe (toFloatIBM / roundFloatIBMShort /
  fromFloatIBM incl. sweep-found rounding ties), a2e fixtures incl. stock
  `caseDemo.xpl`/`SPACELIB.xpl`, `/*@` header stripping, CRLF, NUL,
  logical-NOT/cent UTF-8 pairs, 0x80 single-error path, bracket/tilde table
  entries, UnicodeDecodeError/TypeError/IndexError crash mirrors
  (flushed stdout, rc=1).

### Quirks pinned (stock-mirrored, with goldens)

* `print("...0x%s" % i + adjustment)` TypeError **before** print flush →
  message never reaches stdout, rc=1.
* `sys.stdout.buffer.write` bypasses the text layer → converted BYTES land
  on the wire before the print() lines in `--file` stdout mode.
* `open(file+".ebcdic","wb")` is evaluated before `convert()` → the empty
  side file exists even on abort/crash paths.
* folder-mode order: stock's `glob` raw `scandir` order is machine/FS
  dependent, so a2e-rs processes in sorted path order and
  `oracle/gen_goldens.py` runs the stock oracle with `sorted()` bound over
  its glob — goldens are deterministic on any filesystem (gate fix, sw-150).
* 128-entry ASCII table (`[`→0xAD, `]`→0xBD, `~`→0x5F), indexing ≥128
  raises IndexError (crash mirror).
* decimal context prec=20 ROUND_HALF_EVEN for `*` and `/`; `hround` is
  ROUND_HALF_UP; carry-out-of-fraction renorm shifts exactly one HEX digit;
  printed floats use CPython `repr()`.

## Mutation (poison) results

`oracle/poison.py` — 20 mutants across both ported cores + xcom-rs:
**20/20 killed, 0 survivors** (`~/.hermes/cache/scratch/logs/sw147_poison.log`).
Two early survivors (round20/round_mantissa half-even tie branches) were
retargeted: `oracle/tiesweep.py` (seed 147, 2601 tie-shaped random literals)
produced concrete divergent literals which are now pinned as fn goldens —
same sweep-argument style as sw146 P07. Two more survivors (EBCDIC table
entry, b>127 boundary) were corpus gaps closed with `brackets.xpl` /
`high128.xpl` fixtures; the `{:>15}` pad mutant survives only because of
stock's double-pad — mutant retargeted to the effective pad15+format pair.

## Poison rc contract

Mutant runs exit with golden-test failure (rc=101 on the test binary) and
exact FAILED case counts are logged per mutant.

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- poison.py mutates a scratch COPY of asm101s-rs+xcom-rs (mkdtemp under
  SCRATCH_ROOT, models-io2 template): zero live-checkout writes — the old
  in-place write + exact-bytes finally-restore corrupted the tree when two
  sweeps overlapped.
- New: baseline gate (unmutated scratch copy must be green, else exit 2),
  name-filter + zero-selection guard (exit 2, never success on 0 mutants),
  unique per-run log `logs/sw155_poison_asm101s.<pid>.log`.
- P05 retargeted `e>128`→`e>126`: `>128` SURVIVED on master (corpus has no
  e==128 value; the sw147 batch's own end2-asm101s-final/rerun logs show the
  same survivor — the "killed every mutant" note above was stale).
- Proof: full sweep 20/20 KILLED rc=0 (logs/sw155_poison_asm101s.2998824.log);
  tracked-file dirty probe every 5 s: zero changes during+after; two
  simultaneous 1-mutant runs (P01‖P02) each kept its own log, both rc=0.
