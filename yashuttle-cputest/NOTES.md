# yashuttle-cputest — NOTES (ragc #48 row 13, batch sw-150, tier=cpu-instruction-tests)

## Verdict

The stock CPU functional test corpus that runs headlessly today is the unit
deck family the stock Makefile's `make test` stage runs (`test_cpu_instr_decode`
+ the seven `test_cpu_ea` sections + `test_cpu_instr_exec`). This crate
replays **all 9 of those decks** through the held Rust seams
(`yashuttle-decode`, `yashuttle-cpuea`, `yashuttle-cpucore`) and byte-diffs
every deck against a committed golden produced by the stock C oracle —
20,266 golden lines, zero diff. The ninth deck (`cpu-instr-exec`) lit up in
this batch: the cpucore seam (`yashuttle_cpucore::trace::run_fixture`,
branch `sw-150-cpucore`) registered per DECK-PLAN §4 — transcript in, `T `
state lines out, golden committed pre-filtered so both sides of the diff
carry the same projection. No stub remains in the deck table.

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
| cpu-instr-exec | 4001 (`instr_stream.txt`, 1000 sampled fixtures → T-state lines) | `yashuttle_cpucore::trace::run_fixture` | `instr_stream.golden` (4001) |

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

`oracle/exec/gen_exec_deck.py` regenerates the cpu-instr-exec deck using
CPUCORE's stock oracle probe (`CPUCORE_ORACLE=` override; default
`../yashuttle-cpucore/oracle`, the merged layout) — no duplicated stock
copy, the header provenance stays singular inside cpucore's verbatim tree.
Three phases: (1) every sampled fixture runs in its own fresh probe machine
(true per-fixture isolation, stock-style `load_baseline`) and its `E step`
M-deltas are captured; (2) the deck scenario replants `EXEC_BASELINE`
REG/DSE/PSW + a SPARSE mem revert (exactly the words that fixture wrote)
before each step, and each fixture's real `(hw1,hw2)` pair is planted by
the probe's own `HARVEST <SEC> 4096 <idx> 2` directive (take=2 puts
fixture[idx] at 4098; `NIA 4098`; words 4100/4101 zeroed per fixture for
PB-prefixed fetches); (3) one final probe run — fixture = its transcript,
golden = its `T ` lines (stock output by construction). Sample: 8 fixtures
per set, strided (`SAMPLE_N=`; 0 = full harvestable header, 36,700 of the
header's 39,700 cases — the probe's FIXLIST excludes 10 sets whose exec
bodies write unmodeled CPU fields: DIAG, ISPB, PC, DED, DEDR, LECR, LED,
MED, MEDR, SEDR). Deck committed at SAMPLE_N=8: 125 sets x 8 = 1000
fixtures, 4001 golden T lines (1 baseline + 4/fixture), fixture 1.7 MB.
Full-header option (measured, not extrapolated): `SAMPLE_N=0` generates
36,700 fixtures = the probe-replayable half of the header's 39,700 cases;
fixture 62.5 MB, golden 146,801 T lines, debug `run_fixture` replay 8.2 s
and byte-identical to its golden (verified in a scratch copy, not
committed — 62 MB of transcript per checkout is not the price of an
acceptance spine; bump SAMPLE_N at regeneration if the parent wants it).
The generator self-checks header provenance: parsed set lengths must sum
to 39,700 and per-fixture `regDiff+memDiff+2` to the stock driver's
declared 111,441 checks — loud fail on a truncated header copy.
The 10 driver-side directed cases (MVS orderings, multiply overflow) are
NOT part of this deck: they live in `test_cpu_instr_exec.c`, not in the
header, and the deck's contract is the header corpus; cpucore's own decks
own hand-built scenarios. The CVFX hand-patched `psw1After` expectation is
irrelevant here for the same reason this crate's ea goldens ignore stale
header expectations: HARVEST reads only `hw1/hw2` and the golden is stock
stdout — stock output cannot drift from stock output.

Deck inputs committed here are byte-identical to the sw-149 crates' fixture
inputs (same stock tables, same probes); duplication is deliberate — this
crate is the acceptance spine and must not path-depend on sibling test dirs.

## Dependencies (merge-time note for the parent)

Cargo.toml path-deps the three HELD crates (`../yashuttle-decode`,
`../yashuttle-cpuea`, `../yashuttle-cpucore`). At final merge all four sit
side-by-side in the root workspace, so the paths resolve from the root too.
Strip my `[workspace]` stanza at merge (house rule); the sibling crates
carry their own stanzas to strip likewise. Seam export home per the
DECK-PLAN scope flag: exec bodies stay where cpucore put them (their
private exec seam); cputest consumes only the public
`yashuttle_cpucore::trace::run_fixture`. No sibling crate was edited this
batch.

## Poison (harness logic, not the seams — seams die in their own crates)

`python3 scripts/poison.py [idx...]` — sequential; each mutant gets its own
`tempfile.mkdtemp` scratch (crate + all three held-dep crates), own
CARGO_TARGET_DIR, own process group, SIGKILL-pgroup on 600 s timeout
(hang = KILLED per v2); TMPDIR must point under SCRATCH_ROOT (rules v3).
Pre-flight asserts every anchor unique in the live tree before the first
mutant runs (14 anchors). 12 mutants over `src/lib.rs`: seam-argument
swaps, wrong-seam dispatch, parser order swap, comparator inversion,
length-guard inversion, diff-index off-by-one, golden/deck filename
corruption, pass/stub counter breaks, deck skipping, exec-arm T-filter
inversion.

Stub-counter mutant re-anchored this batch (the old anchor died with the
stub deck): the mutant injects a synthetic stub `Deck`, suppresses its
report line, and zeroes the counter, so the kill can only come from
summary arithmetic (`9/10 … 1 failed` vs golden `9/9 … 0 failed`) — the
sweep log shows exactly that: only `golden_report` fails, 11 other tests
pass.

Results (see logs/sw150_poison.log, rerun post-registration):
**12 mutants, 12 KILLED, 0 survivors.**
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
* probe fgets is 8192 bytes: every MEM directive longer than that must be
  chunked (the generator's `mem_lines()`) — an over-long line reads as
  garbage directives after the cut.
* probe `HARVEST sec base skip take` indexes `k*skip` for k<take — no
  start offset; the generator's `skip=idx take=2` trick plants
  fixture[0] then fixture[idx] — the fixture lands at base+2, fetch at
  `NIA base+2`. One wasted plant slot per fixture buys arbitrary-index
  sampling without touching cpucore.
