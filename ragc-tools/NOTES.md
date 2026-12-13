# ragc-tools — Rust port of the VirtualAGC `Tools/` module

Tracker: https://github.com/quartztester/ragc/issues/47 (Tools increment).
Oracle: stock C binaries built from the pinned tree
`/home/erik/workspace/agc-tools-virtualagc/Tools/` (READ-ONLY; build the
oracle out-of-tree: copy the dir, `make cc=gcc 'CFLAGS=-O2
-Wno-builtin-macro-redefined -D__DATE__="\"Jan  1 2026\""
-DNVER="\"b101-ort\""'` — the Makefile uses lowercase `cc` and re-adds an
empty `-DNVER=` which wins; the banner consts in `oct2bin.rs` match that
shape (`ver , built Jan  1 2026`). The golden banner test pins it).

## Triage (batch 101)

| Tool | Verdict | Why |
|---|---|---|
| `oct2bin.c` | **PORT — done** | Load-bearing: ragc rope pinning + provenance docs used it (ragc-core/tests/harness/README.md). Normal + `--invert` modes, all switches. |
| `bdiffhead.c` | **PORT — done** | Core-rope diff is a live ragc workflow (rope comparisons vs stock ROMs). |
| `checkdec.c` | **PORT — done** | DEC/2DEC ↔ octal converter, useful for listing archaeology; interactive REPL replicated (incl. its EOF spin). |
| `split-interp.c` | **PORT — done** | Tiny Block-1 interpretive-code decoder; one screen of code. |
| `listing2binsource.c` | **PORT — done** | Octal-columns-from-listing → binsource; feeds oct2bin. Replicated incl. its C index bug at the overwrite check (`rope[bank][offset <= 077777]`). |
| `utils.c/h` | folded into `src/lib.rs` | `addAgc`, `check`, `getBank`, C-`sscanf` emulation. |
| `mapperBlock1.c` | **SKIP-OBSOLETE** | Header calls it "a little private experiment"; dead code paths: `mapEntryPoint` never populates `basicMap` (infinite scan → "Address overflow"), rope loader writes `rope[i]` (argv index!) not `rope[j]`, output never printed. Nothing differential to match beyond error paths. Not used by any ragc workflow. |
| `webb2burkey-rope.c` | **SKIP-OBSOLETE** | One-time format converter between Julian Webb's sim ropes and yaAGC ropes; Webb sim is out of scope on #47 (museum module), so the converter has no ragc consumer. |
| `boxAGC/` | **SKIP-OBSOLETE** | Commented out of the stock Makefile since 2017-08-22 ("isn't needed, and apparently caused problems on some platforms"). |
| `Proofer*` (3 dirs) | **SKIP-PYTHON** | OCR proofing pipeline (Tesseract + PIL image overlays). Human-in-the-loop archaeology tooling, no byte-contract consumers in ragc. |
| `binsourcer.py`, `checkcrc.py`, `check_buggers.py`, `check_sb.py`, `extract_sb.py`, `ropediff.py`, `listing_analyser.py`, `pagecounter.py`, `logsections.py`, `traceDSKY.py`, `create_issues.py`, `update_headers.py` | **SKIP-PYTHON** | Dev-time QA/OCR/CI helper scripts from the data-entry era. Their byte-level jobs (checksum verify, binsource generation) are covered by oct2bin/listing2binsource ports; the rest drive Tesseract/gh and stay Python natively. |

## oct2bin port notes (fidelity decisions vs stock -O2 build)

- I/O contract replicated exactly: stdin → `oct2bin.bin` + `oct2bin.proof`
  in CWD; `--invert`: `oct2bin.bin` → `oct2bin.binsource`. Exit code =
  errorCount. Unknown switch → stderr + exit 1 (no `--help`: even
  `--help`/`-h` take the unknown-switch path — verified).
- `fgets` 127-byte line window replicated (long lines split into multiple
  "lines", each width-checked/parsed separately).
- glibc `sscanf` semantics on bytes: `%o` sign + `[0-7]` longest-run,
  parsing STOPS at the first non-matching item (`00008` in the middle of a
  line truncates the parse); keyword lines need the literal at byte 0.
- Errors are still emitted for lines that then parse to nothing; the
  `%c` illegal-digit message writes the raw byte (non-UTF8-safe).
- C UB replicated where observable:
  - 9th+ well-formed token → `unused[8]` OOB write zeroes the line buffer
    in the stock -O2 layout → whole line parses empty (probes P1/P2; the
    9th-token `@` or bad-width token does NOT trigger it — P3/P4).
  - `octPage`/`octOffset` are **uninitialized** in C until the first
    line starting with `%d`-parsable content; stock -O2 prints stack
    garbage there (observed `-569135104:61235` and run-to-run stability
    dependent). NOT replicated (differential corpus avoids error lines
    before the first octal line).
  - `unused[]` staleness across lines (width-error tokens keep old slot)
    is replicated; initial garbage is not (immaterial without PARITY=1
    first line).
- `--invert` quirks replicated: `count < 04000` compares against octal
  2048 while adding decimal-ish offsets; header template ends without
  trailing newline; odd trailing byte ignored.
- PARITY=1 stripping: parity bit error messages print the STRIPPED value;
  `@`-unused words skip parity entirely; PARITY= lines are excluded from
  the proof file (C `continue`).

## Differential harness

`tests/differential.rs`:
- Gate A (CI): golden fixtures captured from the stock binary (real
  Comanche055/Luminary116 head sections + edge-case corpus, outputs
  sha-pinned) + a checksum-table mutation probe.
- Gate B (local, skipped when the stock tree is absent): runs stock vs
  rust per case, byte-diffs `oct2bin.bin`, `oct2bin.proof`,
  `oct2bin.binsource`, stdout, stderr, exit code.

Batch 101 evidence (stock binaries built 2026-12-13, `b101-ort`): 6 real
ropes (Comanche055, Luminary131/099/116, Retread44, Aurora12) +
Colossus249 ±`--block1` byte-identical bin+proof; 34 synthetic edge inputs;
`--invert` round-trips (page 275, page 0, page -3, block1); CLI matrix
(`--verbose`, `--no-checksums`, `--parity`, `--page=7 --page=x`, `--help`
as unknown-switch, no-arg empty stdin); missing-`oct2bin.bin` invert;
odd-length bin invert. All byte-identical on every stream + exit code.

## Next

- bdiffhead/checkdec/split-interp/listing2binsource ports + diffs (this
  batch, below oct2bin in priority).
- Nothing else in Tools is PORT-classified, so the module closes when the
  four + oct2bin gates land.

## Batch 101 completion (remaining four tools)

All four landed with byte-exact differentials vs the `b101-ort` stock
binaries, plus one mutation kill each:

| tool | differential coverage | mutation probed |
|---|---|---|
| bdiffhead | usage, missing files, super-bit/parity bit-level corpora, block1-size file, odd-length pair, real C055-vs-L099 rope pair, all switches + unknown switch | `no_zero && w2 == 0` → `== 1` (killed via `--no-zero` probe) |
| listing2binsource | error paths (mismatch, out-of-range, parity, overwrite incl. C's `rope[bank][1]` indexing quirk, early words, 132-chunk wrap) + valid-check happy paths (bugger generation, bank order `i^2`, parity encode, gaps, synonyms `:.&+`), ±`-v` | extra `j -= 1` in ProcessAorC (killed on dump) |
| checkdec | full sscanf ladder incl. C's dead `else if (i == 2)` branch, negative-branch `~` masks, `%.10g` incl. negatives/`-0`/NaN/inf, strtod hex/inf/nan, `?` fallthrough, empty lines, 132-byte fgets chunking | `%.10g` digit count 10→9 (killed) |
| split-interp | `%o` signed parse, `~Code` decode, `--reverse`, junk/EOF-no-newline lines | drop `~Code` (killed) |

REPL tools (`checkdec`, `split-interp`) never exit at EOF in C (hot `> `
spinner); fixtures compare the deterministic prefix up to the last real
output line, then kill. Fixture inputs live under
`tests/fixtures/tools/<tool>/<case>/` (`input_*`, `stdin`, `stdout`,
`stderr`, `rc`, `expected_dump_sha256` for 90 KB listing dumps);
`tests/fixtures_diff.rs` is Gate A. `split-interp`'s hyphenated bin name
gets an explicit `[[bin]]`; cargo exposes no underscored
`CARGO_BIN_EXE_split_interp`, so the test resolves the artifact from
`CARGO_BIN_EXE_oct2bin`'s directory.

C quirks replicated, not fixed: ProcessAorC double address semantics
(branch-2 pre-subtract then `j -= BANK_OFFSET`; check line = LAST used
address), overwrite test reads `rope[bank][1]` due to
`rope[bank][offset <= 077777]`, dead `i == 2` branch in checkdec,
`%o`/`%d` sign + saturation via strtoul semantics.

Deferrals: `webb2burkey-rope` (SKIP-OBSOLETE, one-time Webb→Burkey rope
migration), `mapperBlock1` (not in Makefile TARGETS; no stock oracle
target). Python scripts stay as-is (see triage table above).
