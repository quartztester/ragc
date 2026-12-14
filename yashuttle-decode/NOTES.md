# yashuttle-decode — yaGPC2 instruction decode-table port (ragc #48 row 13, sw-149)

Stock sources: `virtualagc/yaShuttle/yaGPC2/src` (READ-ONLY, pinned HEAD
`f5e749f`), tier files `cpu_instr.h` + `instr.h` + `busword.h`; the decode
table itself lives in `cpu_instr.c` (`OPS[]`, `cpu_instr_table_init`,
`DECODE_IX`, `decodef`, `instr_decode`) and compiles through the sibling
`util.c` PackedBits engine.

## Recon verdict: PORT (pure table/logic tier, deterministic, headless)

135 opcodes (`OPS[]`, explicitly counted — build.rs panics otherwise), one
`DECODE_IX[65536]` hw1→descriptor table, and `decodef()` field extraction.
Zero I/O beyond one `getenv` in the self-test display. `execInstr`, timing
rows, and `instr_to_str` (the cpu_instr.h disassembly surface — its strfmt
helpers and `instr_tostr_fixtures` belong to the toStr tier, NOT this one)
are out of scope; only the NM_IAL bit of the `nmBits` perf-binding survives
into `decodef`.

## GENERATED table = anti-transcription guarantee

The sw-148 redo trap: a prior attempt transcribed **ISPB as LPS**. Three
independent guards:

1. `build.rs` **parses the 135 OPS rows out of the verbatim
   `oracle/stock/cpu_instr.c`** at build time (no hand-typed pattern table;
   panics unless it parses exactly 135 rows).
2. `golden_full_table_all_65536_hw1` — full 65536-entry hw1→nm diff vs the
   stock oracle dump: any single-entry pattern/mask/name error fails.
3. `golden_full_decode_sweep_hw2_{0000,ffff}` — 2×65536 full canonical
   decode lines (len/ext/ia/ii/addr/idx/op/pb-type + every present field).

Plus `tests/traps.rs`: opcode count asserted 135 (Rust *and* distinct
mnemonics in the oracle sweep), `ispb_is_not_lps` (e8f8→ISPB, cdf8→LPS),
LM/STM/LPS index-alignment exemptions vs ISPB's deliberate non-exemption.

## Oracle (`oracle/build.sh`)

`probe.c` calls `cpu_instr_table_init()` + `instr_decode()` VERBATIM:
stock `cpu_instr.c` + `util.c` (pb engine, tier-adjacent like universe-rs'
rfopen.c) + `envcache.c` (called by table_init). Sibling-tier headers come
via `-I $STOCK`; **no other sibling .c is linked**. The ~74 symbols only
the exec/toStr paths reference become auto-generated **abort-stubs**
(`stubs.c`, committed): the decode path never touches them, and entering
one aborts the oracle loudly. `instr_timing_bind` is the single deliberate
no-op (timing rows — `decodef` never reads them).

## Port map

| stock | rust |
|---|---|
| `util.c pb_make_desc` (+`collapse_and_strip01`, `make_field_desc`, `js_parse_binary_prefix`) | `pb_make_desc` private (minimal sibling logic this tier calls) |
| `util.c pb_get_field` | inlined `(hw1 & mask) >> shift` |
| `OPS[]` 135 rows | `build.rs` → `OUT_DIR/ops_table.rs` (generated) |
| `cpu_instr_table_init` (DESCS build, qsort `cmp_mask_desc`, `DECODE_IX` fill) | `build_engine()` behind `OnceLock` |
| `instr_decode`/`decodef` | `instr_decode` |
| `DInstr` sparse field bag (`df_has/df_get/df_set`) | `DInstr::df_has/df_get/df_set` |
| `busword.h YAGPC_BUSWORD_CMD_SYNC` | `YAGPC_BUSWORD_CMD_SYNC` |
| `instr.h DInstr/InstrDesc` members unused by decode (nia/timing `pooRow`, `nmBits` except IAL, exec fn ptr) | not ported (other tiers' surfaces) |
| `cpu_instr.h instr_to_str` | **not ported** — toStr fixture tier, see recon |

## Stock quirks pinned

* **Specificity is popcount(mask) desc, ties on mask desc — NOT numeric
  mask order.** The source documents the old bug (mask-value order let
  8-fixed-bit SHW beat 10-bit STXA for R1=010, decoding one STXA as two
  instructions). The Rust comparator matches exactly.
* **Tie groups share an identical mask** (popcount is a function of the
  mask), and no hw1 can match two members, so tie order cannot affect any
  decode; stock `qsort` ties are likewise arbitrary. The goldens therefore
  key on descriptor **nm**, never on the SORTED index.
* `hw2` is field extraction only, never descriptor selection (the table is
  hw1-only and needs no invalidation under PASS overlay loads).
* LM/STM/LPS get `indexWidth=1` by **strcmp in table_init** (POO 14.1 "no
  automatic index alignment"); ISPB is the fourth POO exemption but is
  halfword-addressed (addrWidth 1) so stock gives it **no entry** — porting
  the POO list instead of the stock list breaks the sweeps.
* Extended displacements wrap negative in u32: LFXI `y-=2` and RS
  `((hw1>>2)&0x3f)-2` can underflow; fixtures pin them as `-2u` and `toStr`
  reads them signed (out of tier).
* SRS extended triggers on `d==0x3c/0x3d` plus IAL-only `0x3e/0x3f`, and
  only when `opType != OPTYPE_SHFT`.
* `pb_make_desc` mask parse keeps JS `parseInt(_,2)` **prefix-truncation**
  semantics (upstream's fixed uppercase-field quirk is documented in
  util.c); no CPU pattern exercises it, the port keeps it verbatim.
* `DECODE_NONE=0xff` sentinel fits a byte only because 135 opcodes;
  stock comment records that the pointer-valued 512KB version measured
  *slower* — kept as a simplification, not a speed-up.

## Poison recipe (`oracle/poison.py`, sw142 precedent — list, run per-crate only)

13 mutations; run result: **11 KILL, 2 SURVIVE-EXPECTED** (rc=0). The two
expected survivors are provably unobservable, not missing coverage:
`mask_tie_flip` (tie groups share one mask — decode-equivalent; the
exhaustive sweeps also prove no equal-popcount/different-mask pair
co-matches) and `mask_break_to_continue` (the JS parseInt-truncate path
needs an uppercase field, which only the MSC/BCE IOP tables have — no CPU
pattern reaches it). Killable set:
`popcount_order_flip`, `match_eq_flip`, `lps_index_exempt_drop`,
`field_shift_off`, `lfxi_bias_drop`, `rs_ia_shift`, `srs_ext_3c_flip`,
`srs_ext_3d_flip`, `shft_exempt_drop`, `ri_i_field_drop`,
`ops_addr_op_swap`.
Run with the crate temporarily listed in the root workspace members (the
membership error also exits 101 and would fake the kills otherwise).
Log: `~/.hermes/cache/scratch/logs/sw149_poison.log`.

## Tests

`cargo test`: 9 tests (5 golden + 4 traps), all green.
Goldens: 4 committed stock-oracle dumps (`table.txt`,
`decode_hw2_0000.txt`, `decode_hw2_ffff.txt`, `fixtures.out` — 201k lines
total) + the harvested JS-reference fixture set
(`cpu_instr_decode_fixtures.h` verbatim → `decode_pairs.txt` /
`decode_fixtures.tsv` via `oracle/harvest_fixtures.py`), which pins
Rust+oracle against the *JS reference* expectations too, not just against
each other.
