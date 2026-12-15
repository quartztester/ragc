# yaasm-rs — Gemini OBC assembler (ragc #48 row F, batch sw-152)

Rust port of stock `virtualagc/yaASM/yaASM.c` (+ `yaASM.h`, ~2,026 LoC,
zero external deps): the Gemini OBC two-pass assembler. `#![forbid(unsafe_code)]`,
std-only, no [workspace] stanza (crate-dir-only batch rule).

## Fidelity model
`src/asm.rs` is a transliteration: same two passes, same sorted symbol
table, same C `printf` sites feeding `Vec<u8>` buffers in order, CRLF
line endings, LE 16-bit `yaASM.bin` tape. Exit code mirrors `ErrorFlag`.
`oracle/stock/` holds the verbatim stock sources; `oracle/build.sh`
builds `yaasm-probe` (`-Dmain=stock_main` + `oracle/probe.c` argv driver);
`oracle/gen_goldens.py` runs REAL stock-C runs over `tests/decks/` and
writes `tests/golden/` (15 decks + 9 invocations; `edge-incsub.obc` is
only reached through `$include`). Goldens are committed → `cargo test`
is gcc-free. Rebuild+re-verify: `sh oracle/build.sh && YAASM_RUST=... python3 oracle/gen_goldens.py`.

## The one nondeterminism
The listing header `Source file X processed <ctime>` embeds the run
timestamp and runner TZ. Goldens store `processed <CTIME>`;
`tests/goldens.rs` normalizes the same payload on produced bytes.
Everything else — full listing, stderr, `.rc`, full binary tape — is
byte-golden. `lib::ctime_utc()` reproduces `ctime(3)` format UTC-only
(std has no localtime); the payload is test-normalized so TZ can never
wedge goldens.

## Stock bugs deliberately reproduced (goldens pin them)
- `HOP/CLA/STO <LHS>7-8chars`: the auto-`(LHS)` constant is **created**
  from the untruncated `Key.Name` but **searched** as `(truncated-to-6)`,
  so lookups legitimately "Symbol used as operand not found." and each
  use allocates another symbol (Sample-AldenMinnick lines 174-177 pin
  this byte-exact).
- Inside an `$include`, error file-names print the *live* first field
  minus its first char (stock `Input` aliases the mutable `Fields[0]`),
  e.g. `NE:1: error:` from field `ONE` (edge-include/edge-incsub).
- Out-of-range DEC keeps the value and just masks 26 bits (edge-decimal).
- `--hwm` can NEVER work, even with `--code=M-P-2-W`: the "Syllable
  must be 2" check runs before the option loop can seed `ip` from
  `--code`, so it fires unconditionally (inv-hwm and inv-hwm-code2
  goldens both pin the same always-error). The working half-word entry
  point is the `HALF` directive inside the source (edge-syn pins it,
  including the 0400000 bit it gives to HOP-constants of later labels).

## Bug found by the poison matrix and fixed
`hop_lhs_opcode_gate` survived round 1: the port compared the STO opcode
as decimal `14` where stock uses `OP_STO` = octal `014` (=12). No stock
deck ever executed `STO <code-label>`, so 23 goldens were blind to it;
`STO LATER` in edge-syn now arms the gate. (Rounds 2-3 additionally
armed the octal range threshold `2<<26`, the variable page-overflow
clamp — note stock parses `DATA` addresses in OCTAL — and the HALF
directive's hop-constant half bit.)

## Stock UB NOT ported (panics with `stock UB:` instead; unreachable
from all 15 decks): `DATA/CODE` syllable 3 or word 256; `--code=M-P-3-W`
then any write; >10-char operands overflowing `Key.Name`; overwrite
aborts triggered inside the auto-`(LHS)` pass-2 path. `diffrun.py`
confirms C==Rust (stdout ctime-normalized, stderr/rc/tape exact).

## Tests
- `tests/goldens.rs`: 14 deck goldens (lst/err/rc/bin) + 9 invocation
  goldens vs committed stock-C artifacts. Deck-count assertion guards
  silent skips. 7 stock decks (incl. the two original-vs-reimplemented
  pairs) + 8 edge decks written here (Public Domain) arming every
  poison row: decimal/octal ranges and fractions, SYN/EQU/HOPC chains,
  half-word mode, residual-sector code + `0400` operand bit, operator
  error paths, duplicate-symbol abort, `$include` alias bug.
- lib unit self-checks: `ctime_utc` format, `lround` ties.

## Poison matrix (fleet v3) — `oracle/poison.py`
49 mutations, whole-table anchor pre-flight (`count == 1`) before any
run; per-mutant `mkdtemp` under `$SCRATCH_ROOT`, throwaway crate copy
with `[workspace]` appended there (root workspace untouched), own
`CARGO_TARGET_DIR`, `start_new_session` + `killpg` SIGKILL at 420 s
(= KILLED), sequential, `-j2`, `RUST_TEST_THREADS=1`. Smoke
(`nl_not_crlf`) KILLED; survivor gate calibrated with a temporary
equivalent mutant (reported SURVIVED, exit 1).

RESULT: 49/49 KILLED, 0 survivors — no equivalence proof needed.
Log: `logs/sw152_poison_yaasm.log`.

## License
GPL-2.0-or-later (derived from stock yaASM.c header). Edge decks are
Public Domain (written for this port).
