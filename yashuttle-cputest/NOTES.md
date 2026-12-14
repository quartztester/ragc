# yashuttle-cputest — NOTES (ragc #48 row 13, batch sw-150, tier=cpu-instruction-tests)

## Verdict

The stock CPU functional test corpus that runs headlessly today is the unit
deck family the stock Makefile's `make test` stage runs (`test_cpu_instr_decode`
+ the seven `test_cpu_ea` sections). This crate replays **exactly those 8
decks** through the held Rust seams (`yashuttle-decode`, `yashuttle-cpuea`)
and byte-diffs every deck against a committed golden produced by the stock C
oracle — 16,265 golden lines, zero diff. The ninth stock CPU deck
(`test_cpu_instr_exec`, 135-instruction exec dispatch over
`cpu_instr_exec_fixtures.h`) has NO held Rust seam: `yashuttle-decode` is
decode-only, `yashuttle-cpuea` is EA/EDS-only. It ships as a documented STUB
in the deck table (`DECKS` in `src/lib.rs`) that the harness reports loudly,
never silently. When the cpucore port lands it registers an exec deck +
golden here and the stub line disappears.

## Decks (deck input -> held seam -> golden)

| deck | input lines | seam | golden |
|---|---|---|---|
| decode | 4620 (`decode_pairs.txt`) | `yashuttle_decode::decode_line` | `decode.golden` (4620) |
| ea | 4000 (`ea.in`) | `yashuttle_cpuea::trace::trace_ea` | `ea.golden` |
| ea16 | 4000 | `trace_ea16` | `ea16.golden` |
| expand | 500 | `trace_expand` | `expand.golden` |
| expanddse | 500 | `trace_expanddse` | `expanddse.golden` |
| shift | 500 | `trace_shift` | `shift.golden` |
| ccarith | 2140 | `trace_ccarith` | `ccarith.golden` |
| cclogical | 5 | `trace_cclogical` | `cclogical.golden` |
| cpu-instr-exec | — (stock `EXEC_FIXTURES`, 3.2 MB header) | **STUB — awaits cpucore** | — |

`tests/golden/report.golden` pins the harness's own stdout (deck order,
PASS line format, summary arithmetic) — the acceptance spine's contract.

## Oracle provenance (stock-as-oracle, house pattern)

`oracle/decode/` and `oracle/ea/` hold VERBATIM yaGPC2 stock sources
(`cpu_instr.c`/`cpu.c` + tier deps, headers, and the stock test fixture
headers `cpu_instr_decode_fixtures.h` / `cpu_ea_fixtures.h` — all byte-identical
to the read-only stock tree, re-diffed this batch), plus the two argv probes
already accepted with the sw-149 crates:

* `oracle/decode/probe.c` modes used: `decode-pairs` (stdin "hw1 hw2"
  decimal -> one canonical decode line each). Link seam `stubs.c` aborts
  loudly if any exec/timing symbol is ever entered — goldens cannot run
  through fake code.
* `oracle/ea/probe.c` modes used: `emit <dir>` (fixture inputs -> .in
  decks + baseline.txt) and `trace <section>` (the golden IS what stock C
  prints; the gpc-derived expectations in the stock header are partly
  superseded upstream — AP-101S bit-15 rule, sector-0 expansion defect —
  so, exactly as in yashuttle-cpuea, we compare against stock behaviour,
  never against the stale JS-reference expectations).

`oracle/build.sh` regenerates everything: harvest (python) -> probe builds
(gcc, stock copies only) -> deck inputs + all 8 goldens. The Rust side never
writes goldens. Stock-tree path only needed for -I headers at compile time
(`STOCK=` override).

Deck inputs committed here are byte-identical to the sw-149 crates' fixture
inputs (same stock tables, same probes); duplication is deliberate — this
crate is the acceptance spine and must not path-depend on sibling test dirs.

## Dependencies (merge-time note for the parent)

Cargo.toml path-deps the two HELD crates (`../yashuttle-decode`,
`../yashuttle-cpuea`). At final merge all three sit side-by-side in the root
workspace, so the paths resolve from the root too. Strip my `[workspace]`
stanza at merge (house rule). No sibling crate was edited this batch.

## Poison (harness logic, not the seams — seams die in their own crates)

`python3 scripts/poison.py [idx...]` — sequential; each mutant gets its own
`tempfile.mkdtemp` scratch (crate + both held-dep crates), own
CARGO_TARGET_DIR, own process group, SIGKILL-pgroup on 600 s timeout
(hang = KILLED per v2). 11 mutants over `src/lib.rs`: seam-argument swaps,
wrong-seam dispatch, parser order swap, comparator inversion, length-guard
inversion, diff-index off-by-one, golden/deck filename corruption,
pass/stub counter breaks, deck skipping. Anchor asserts enforce unique
occurrence.

Results (see logs/sw150_poison.log): **11 mutants, 11 KILLED, 0 survivors.**
Anti-vacuity lives in-repo: `comparator_detects_tampering` proves the
comparator reports a one-char tamper and a dropped line, so "always-empty
diff" mutants cannot exist unchallenged even outside the sweep.

## Quirks recorded

* Report line for a stub deck embeds the deck name twice (`STUB  <name>:
  STUB — …`): replay() returns the self-describing message; left verbatim —
  the summary format is the committed contract.
* `cclogical.golden` is 5 lines: that is the entire stock CCLOGICAL fixture
  section. Precision over coverage — no synthetic padding.
* `baseline.txt` (4137 lines) is per-fixture-section shared state emitted by
  the stock probe, matching yashuttle-cpuea's baseline byte-for-byte.
* decode deck includes the stock table's `matched=false` rows; `decode_line`
  prints `UNDEFINED` for them and that is exactly what stock prints — the
  "no match" path is golden-covered too.
