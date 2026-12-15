# yashuttle-cputest — NOTES (ragc #48 row 13, batch sw-150, tier=cpu-instruction-tests)

## Verdict

The stock CPU functional test corpus that runs headlessly today is the unit
deck family the stock Makefile's `make test` stage runs (`test_cpu_instr_decode`
+ the seven `test_cpu_ea` sections + `test_cpu_instr_exec` + `test_instr_tostr`).
This crate replays **all 10 of those decks** through the held Rust seams
(`yashuttle-decode`, `yashuttle-cpuea`, `yashuttle-cpucore`) and byte-diffs
every deck against a committed golden produced by the stock C oracle —
40,266 golden lines, zero diff. The ninth deck (`cpu-instr-exec`) lit up in
the sw-150 batch: the cpucore seam (`yashuttle_cpucore::trace::run_fixture`,
branch `sw-150-cpucore`) registered per DECK-PLAN §4 — transcript in, `T `
state lines out, golden committed pre-filtered so both sides of the diff
carry the same projection. The tenth (`tostr`) registered in sw-153 once
the parent landed the `yashuttle_decode::to_str` seam that the deck2 audit
had evidence-skipped on (registration exactly as the audit predicted:
probe `tostr-pairs` mode beside `decode-pairs`, golden = stock stdout).
No stub remains in the deck table.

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
| tostr | 20000 (`tostr_pairs.txt`, stock `instr_tostr_fixtures.h` pairs) | `yashuttle_decode::to_str` | `tostr.golden` (20000, stock `instr_to_str` stdout) |

`tests/golden/report.golden` pins the harness's own stdout (deck order,
PASS line format, summary arithmetic) — the acceptance spine's contract.

## Oracle provenance (stock-as-oracle, house pattern)

`oracle/decode/` and `oracle/ea/` hold VERBATIM yaGPC2 stock sources
(`cpu_instr.c`/`cpu.c` + tier deps, headers, and the stock test fixture
headers `cpu_instr_decode_fixtures.h` / `cpu_ea_fixtures.h` — all byte-identical
to the read-only stock tree, re-diffed this batch), plus the two argv probes
already accepted with the sw-149 crates:

* `oracle/decode/probe.c` modes used: `decode-pairs` (stdin "hw1 hw2"
  decimal -> one canonical decode line each) and `tostr-pairs` (same
  stdin grammar -> one stock `instr_to_str` line each; the sw-153 link
  adds verbatim `stock/strfmt.c`, so the real `str_rpad`/`as_hex` run —
  the two old abort stubs were dropped from `stubs.c` accordingly).
  Link seam `stubs.c` aborts if any other exec/timing symbol is ever
  entered — goldens cannot run through fake code.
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
mutant runs (17 anchors). 15 mutants over `src/lib.rs`: seam-argument
swaps (decode, tostr), wrong-seam dispatch (ea16, tostr), parser order
swap, comparator inversion, length-guard inversion, diff-index
off-by-one, golden/deck filename corruption (decode, tostr), pass/stub
counter breaks, deck skipping, exec-arm T-filter inversion.

Stub-counter mutant re-anchored this batch (the old anchor died with the
stub deck): the mutant injects a synthetic stub `Deck`, suppresses its
report line, and zeroes the counter, so the kill can only come from
summary arithmetic (`9/10 … 1 failed` vs golden `9/9 … 0 failed`) — the
sweep log shows exactly that: only `golden_report` fails, 11 other tests
pass.

Results (see logs/sw150_poison.log, rerun after sw-153 tostr-deck
registration): **15 mutants, 15 KILLED, 0 survivors** (the sw-150
baseline was 12/12; the 3 added mutants wire the tostr deck).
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

## Phase-2 deck audit (sw-153-deck2, #48 row 13 DEEPEN)

Parent brief asked for the "next DECK-PLAN phase-2 deck" (candidates
suggested: agc-branch, scheduler). DECK-PLAN.md is authoritative and
names no phase-2 list: its §1 table holds exactly the 9 CPU-tier decks,
all 9 registered since the deckreg batch (§4 checklist items 1–5 done).
Every unregistered candidate audited against the harness contract (deck
input + held seam + stock-oracle golden) and the batch scope rule (this
crate's dir only — a deck with no held seam stays a stub; the spine
never re-implements a seam). Verdict: **no registerable deck; all
candidates evidence-skipped.** No fixture, golden, poison, or harness
code touched (zero diff on `src/lib.rs` ⇒ committed 12/12 poison log
stands; `cargo test -j2 --release -p yashuttle-cputest` re-run green).

| candidate | receipt | verdict |
|---|---|---|
| "agc-branch" deck | string occurs in zero docs repo-wide, fleet workspaces, or the stock tree (grep 2026-12-15); the branch-mnemonic territory is ALREADY deck-covered: registered `instr_stream.txt` HARVESTs all 14 branch sets (BAL BALR BC BCB BCF BCR BCRE BCT BCTB BCTR BIX BVC BVCF BVCR) | EVIDENCE-SKIP — candidate not grounded in DECK-PLAN or stock; coverage already owned by deck 9 |
| scheduler deck (`test_schedule.c` / `test_scheduler.sh`) | stock Makefile l.296 + file header l.29-30: "no fixture files needed; every program is built directly into MCM by this file" — there is no input deck, and passing stdout is a summary line = vacuous golden per DECK-PLAN §1.2; links schedule.c+ageharness (HAL/S SVC tier), no held-crate seam exists; `test_scheduler.sh` drives countup.hal via yaHALMAT2 (row 15, not row 13) | EVIDENCE-SKIP — no stock deck input, no seam, cross-row |
| instr-tostr (only unregistered CPU-tier corpus: `instr_tostr_fixtures.h`, 20,000 `{hw1,hw2,str}`) | stock oracle verified this batch, rebuilt verbatim from `$YAGPC2_SRC` + yaGpcIntegration include per Makefile CPU_INSTR_DEPS: `20000/20000 toStr fixtures passed`, stdout 2-run sha256-identical (`1e7e2a2c…`) — corpus is deck-shaped and deterministic. BLOCKER: no held seam — `instr_to_str` absent from yashuttle-decode/cpuea/cpucore public surface on master (grep); the decode seam's canonical line is a descriptor dump (`nm len= ext= …`), a different grammar from toStr's `LH   1,X'0038'(1)`. Adding the seam = sibling-crate edit, out of this row's scope | EVIDENCE-SKIP — seam-blocked; parent action: put `to_str(hw1,hw2)` on yashuttle-decode, then registration is mechanical (probe gains a `tostr-pairs` mode beside `decode-pairs`; golden = stock stdout) |
| DECK-PLAN §4's 10 directed cases (8 MVS orderings + 2 multiply-overflow) | named in the plan's deck-content spec but deferred at registration; this NOTES (l.85-88) records the ruling "cpucore's own decks own hand-built scenarios"; harvesting them needs hand-transcribing C-encoded state setups from `test_cpu_instr_exec.c` (the forbidden regex-on-source path) or extending cpucore's probe (sibling crate) | EVIDENCE-SKIP — owned elsewhere by recorded ruling; wrong harvest path otherwise |
| SAMPLE_N=0 full exec re-sample (36,700 fixtures) | measured option on record (l.76-81): 62.5 MB transcript/checkout rejected; same deck name — re-sampling registers nothing new | not a deck; ruling unchanged |

### sw-153 follow-up: the tostr seam landed — deck REGISTERED

Parent put `to_str(hw1,hw2)` on yashuttle-decode (branch `sw-153-tostr`,
stock `instr_to_str` verbatim port, 20k fixtures + 2×65536 sweeps + 8
grammar poison mutants killed there). Registration proceeded exactly as
predicted above: `tostr-pairs` probe mode beside `decode-pairs`,
`tostr_pairs.txt` deck (20,000), `tostr.golden` = stock stdout (2-run
stable, sha256 `108a20e9c363be6d…`), report golden 10/10, poison matrix
12→15 (all KILLED). The blocker row of this audit is CLOSED.
