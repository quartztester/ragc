# yashuttle-fp — yaGPC2 floatIBM (IBM hex float) tier port (ragc #48 row 13, batch sw-149)

## Recon verdict: PORT (self-contained pure computation, 1:1 portable)

`yaGPC2/src/floatIBM.c` (698 LoC) + `floatIBM.h` (93 LoC) implement
System/360-style hexadecimal floating point (excess-64 characteristic,
base-16 fraction, 56-bit fraction in `data8[1..7]`) plus the AP-101S/AP-101
C/M extended multiplies, the POO 8.11 compare anomaly, and CVFX/CVFL.
Zero coupling to other yaGPC2 tiers — only `math.h`/`string.h` — so no
sibling-module stubs were needed; the tier ports standalone.

The stock file is itself a verified port of `gpc/floatIBM.coffee`, and
`test/floatIBM_fixtures.h` (73k rows, 12 families) is the coffee-JS-derived
corpus. The stock test binary `test/test_floatIBM.c` is the build/smoke
recipe this crate reuses as its input corpus.

## Port map (stock C -> Rust, `src/lib.rs`)

| C | Rust | note |
|---|---|---|
| `FloatIBM` / `FloatIBMResult` / `FloatIBMCvfxResult` | same names | `data8: [u8;8]` big-endian |
| `fibm_zero/from32/from64/to32/to64x/to64y` | `zero/from32/from64/to32/to64x/to64y` | |
| `fibm_gsign/ssign/gexp/sexp/gfracbits/sfrac/normalize` | `gsign/ssign/gexp/sexp/gfracbits/sfrac/normalize` | |
| `fibm_from_float/to_float` (+ static `gfrac`) | `from_float/to_float` + private `gfrac` | see double-exactness note |
| `fibm_compe_anomalous` | `compe_anomalous` | POO 8.11 anomaly |
| static `pack_addsub_result` / `addsubE` | private `pack_addsub_result` / `addsub_e` | |
| `fibm_addE/subE/compE` | `add_e/sub_e/comp_e` | `comp_e == sub_e().result` |
| static `mul64x64` + `u128_shr_lo` | native `u128` multiply | C avoided `__int128` for MSVC; same 112-bit product |
| static `round_once` | private `round_once` | |
| `fibm_mulE/mulQeS/mulQeE` | `mul_e/mul_qe_s/mul_qe_e` + private `mul_prologue`/`pack_mul` (the three shared prologue/epilogue blocks, transcribed once) |
| `fibm_divE` | `div_e` | shares the mul epilogue shape in C; `pack_mul` reused verbatim |
| `fibm_cvfx/cvfl` | `cvfx/cvfl` | |
| `FP_EXC_*` enum | `pub const` | same values |

`double` handling: the stock `pow(16.0, ±6)` / `pow(16.0, gexp)` are exact
powers of two over the reachable exponent range, so the Rust port divides
by exact `2^24`/`2^56` constants and uses `16f64.powi` — bit-identical,
goldens prove it byte-for-byte (no libm dependence in the Rust build).

## Differential tier (goldens in `tests/golden/`)

Pipeline: `oracle/harvest_inputs.py <stock test/floatIBM_fixtures.h>` ->
`tests/fixtures/inputs/*.txt` (inputs only) -> `oracle/probe` (stock
`oracle/stock/floatIBM.c` compiled as-is + argv-driven `oracle/probe.c`
calling `fibm_*` verbatim) -> `oracle/run_goldens.sh` ->
`tests/golden/*.out` -> `tests/golden.rs` re-formats Rust output with the
same printf layout and byte-compares.

13 golden files, 86,520 rows: accessors/normalize 463, compe 3,600,
six binop goldens 13,456 each (all five stock binop families share one
identical operand-pair list — verified programmatically — so
`binops.txt` drives all six; `mulQeS` has NO stock fixtures and this is
its first golden coverage), cvfx 463, cvfl 211, floatrt 121, tofloat 463.

Independent cross-check (`oracle/crosscheck_fixtures.py`): stock-oracle
goldens vs the fixture header's OWN coffee-JS expectations =
**73,064/73,064 rows, 0 mismatches** on all 12 stock families. Chain:
coffee JS == stock C == Rust, byte-for-byte.

## Stock quirks/bugs pinned

* **POO 8.11 compare anomaly**: prealigned fraction difference exactly
  `0x08000000` reports EQUAL (`compe_anomalous`). Killed by `compe_anom_off`.
* **cvfx overflow STORES THE TRUNCATION** (AP-101S sec.8.13, ledger #267):
  on convert-overflow the low 32 bits of the two's-complement value are
  still written; only the exception fires. The stock fixture header is
  hand-patched for these 45 rows (regeneration from gpc regresses them).
  Killed by `cvfx_zero_on_ovf`.
* **mulQeE postnormalize zero-fills** (`target<<4`), it does NOT reach
  back into the product (`prod>>2`) — the stock comment records that doing
  so comes out 1 ulp high on every postnormalizing product. This is the
  same class of transcription trap as the ISPB=LPS decode-table aliasing
  flagged in the fleet preamble; pinned and killed (`mulqee_reachback`).
* **mulQeE overflow branch stores NO fraction** (result stays zero-fraction)
  while mulE/mulQeS/divE store the wrapped mantissa — stock asymmetry,
  transcribed as-is.
* **ssign(0) means NEGATIVE** (`x <= 0`); no golden path reaches 0
  (gsign yields only ±1), pinned by unit test `quirk_ssign_zero_is_negative`.
* **divE divide-by-zero returns the `DEADBEEF DEADBEEF` sentinel** with
  exc `0x000C`, not zero. Killed by `dive_nosentinel`.
* **from_float(-0.0) == zero** (`x == 0` test drops the sign); NaN/Inf
  inputs are unguarded and produce characteristic wraparound — ported
  literally, fixtures contain neither.
* **shift>=14 early-exits** in compe/addsub discard the shifted operand
  entirely (`aMant=0` then copy the other side) rather than rounding;
  transcribed bit-for-bit.
* Alias scan (the ISPB=LPS watch): no duplicated/aliased constants or
  swapped lookalike functions found in this tier — `mulQeE` vs `mulQeS`
  really do differ (31-bit operand rounding vs AC/AD/BC partial products),
  verified by each golden diverging where the algorithms diverge.

## Poison recipe (`oracle/poison.py <crate-dir> [skip-name ...]`)

20 one-line mutants over accessors/normalize/double-conversion/compe/
addsub/mulE window/mulQeE rounding/mulQeS accumulation/divE digits &
prealign/sentinel/cvfx/cvfl; each must turn `cargo test --test golden`
red (rc=101). Two mutants (`top_hex_lowbit`, `normalize_8shift`) HANG
the golden suite (mask mutation turns the normalize loop infinite) and
count as detected via the 240 s per-mutant budget; the harness kills the
mutant's whole process group (start_new_session + killpg) and sweeps
orphan cargo processes referencing the crate dir between mutants, so an
orphaned hung run can never hold the build-dir lock against mutant i+1.
Log: `~/.hermes/cache/scratch/logs/sw149_poison_fp.log`,
`[NAME] rc=N (test)` lines terminated by the `KILLED=` summary.

Result: **20/20 KILLED, 0 survivors** (18 rc=101, 2 via test-hang).
Two kills needed dedicated boundary tests rather than corpus coverage —
equivalence-class gaps in the stock corpus, now pinned in `tests/golden.rs`:
* `ssign(0)` (stock `x <= 0` quirk): no golden path ever passes 0.
* POO 8.11 `0x08000000` constant: no corpus pair reaches that exact
  prealigned fraction difference, so shifting the anomaly constant is
  corpus-invisible; pinned with a hand-built pair (diff exactly
  0x08000000 -> EQUAL, diff 0x10 -> ordered).

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- poison.py mutates a scratch COPY of the crate (mkdtemp under SCRATCH_ROOT,
  models-io2 template): zero live-checkout writes (old exact-bytes
  finally-restore raced a concurrent sweep).  `sweep_orphans()` DELETED —
  it SIGKILLed any process whose cmdline contained the crate path, i.e. it
  murdered a peer sweep's cargo; orphans are now impossible (per-run
  private CARGO_TARGET_DIR + own pgroup + killpg on the 240 s budget).
- New: baseline gate (red baseline -> exit 2), all-skipped/zero-run guard
  (exit 2), unique per-run log
  `<crate>/logs/sw155_poison_fp.<pid>.log` (was append to fixed shared
  ~/.hermes/.../sw149_poison_fp.log).
- Proof: full sweep KILLED=20 SURVIVED=0 BROKEN=0 rc=0
  (logs/sw155_poison_fp.2921688.log; top_hex_lowbit dies by timeout-killpg,
  the normalize loop it breaks never returns); tracked-file dirty probe:
  zero checkout changes during+after.
