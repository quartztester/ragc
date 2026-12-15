# universe-rs — yaUniverse recon + port notes (ragc #48 row 11, sw-148)

## Recon verdict: PORT (headless deterministic physics CLI, plain C)

`agc-tools-virtualagc/yaUniverse/` is not a GUI orchestrator in this fork:
`yaUniverse.c` + `TimeStep.c` + `FetchEphemerisPlanet.c` (~960 LoC of C99,
`ts_t = double`) form a headless JPL-ephemeris loader + N-body RK2/RK4
dynamical model with a printf-only CLI (`--ephem-read`, `--ephem-int`,
`--planets`, `--runge-kutta`, `--timestep`). No sockets, no windows, no
threads — the whole program surface is deterministic stdout. The
`Ephemeris-Body-Mission.txt` data files (JPL `$$SOE/$$EOE` blocks) are
pinned fixtures. The "GUI" guess in the tracker matches nothing here
(no jWiz/MessageBox residue), so no evidence-skip tier was needed.

## Oracle

Stock C compiled verbatim with `gcc -O1` (`oracle/run.sh`; only `-DNVER`
build string and `rfopen.c`'s vestigial `agc_engine.h` include need flags),
run from the fixtures dir; the 3-line banner (contains `__DATE__`) is
stripped from both sides like the pultorak oracle's banner.

## Port

`universe-rs` — `#![forbid(unsafe_code)]`, no deps:

* `ephemeris.rs` — `FetchEphemerisPlanet` 4-lines-per-datapoint parser
  (timestamp / position AU / velocity AU/day / range), `rfopen` lookup
  order (cwd then INSTALLDIR-style dir).
* `timestep.rs` — `GravAndThrust` pairwise N-body (GM-packed state, 7
  doubles/body) + `TsStep` naive RK2/RK4, stock expression association
  preserved for bit-exactness.
* `fmt_c.rs` — glibc `%+.6E` / `%.2f` replicas (Rust's `{:.6E}` differs
  only in exponent sign/width, re-signed here; both are correctly-rounded).
* `driver.rs` — `main()`'s arg parsing (incl. sscanf `%d` prefix parsing),
  body tables, `--ephem-read`/`--ephem-int` print drivers.

## Differential tier (goldens in `tests/golden/`)

8 goldens, byte-exact stdout: `ephread` (217h × 7 bodies × %-8s+FMT
tables), `int_rk4`, `int_rk2` (2nd-order path), `int_ts7200` (stride 2),
`int_ts1800` (timestep < EPH_STEP: multiple RK steps per printed hour),
`int_p3` (3-body gating), `int_p11` (Europa break line), `int_p15`
(15 bodies, both continuation breaks). Float agreement is bit-exact
throughout: glibc printf and Rust formatting are both correctly-rounded,
and all arithmetic mirrors stock expression order.

## Stock quirks pinned

* `--mission=` is DEAD in the test paths: `--ephem-read`/`--ephem-int`
  force `MissionName = "Apollo8"` after parsing.
* The fetch `||`-chain attempts **all 15 bodies every run** (`&& NumBodies>k`
  gates the return, not the fetch), but the state vector loads only the
  first `NumBodies` — and in `InitialData` **call order** (Earth, Moon,
  Sun, Jupiter, Saturn, Venus, Mars, Galileans, Saturnians), which is NOT
  the alphabetical fetch order. `LOAD_ORDER` vs `BODIES` splits these; a
  port that conflates them silently mis-slots every error metric.
* `PrintEphemerisLine` prints `-i` for every non-Earth body: `-0 == 0`
  takes the numbered gutter on hour 0, as C.
* `PrintNumError` continuation lines break before Jupiter, Mars, Europa,
  Tethys only (gates `>3, >6, >9, >12`).
* `FMT " %+lE"` applied to a `double` — glibc x86-64 reads the promoted
  slot as `%E`; reproduced digit-for-digit.
* `--timestep` validation: must divide or be a multiple of EPH_STEP=3600;
  `TimeStepInc` floors to 1 below EPH_STEP.

## Mutation (poison) results

15 mutants (RK4 weights, k4-from-k3, inverse-cube law, reaction sign, RK2
update, AU scale, /day scale, phase modulo, GM literal, error scale, stride
×2, multi-step loop bound, continuation-break, exponent sign):
**15/15 killed, 0 survivors** on the fixed driver + 8-golden corpus
(`logs/sw148_poison.log` "RE-RUN" section; an earlier pass ran before the
`LOAD_ORDER` fix and was voided). Two first-pass survivors drove corpus
growth: U11 (`timestep_inc.max(2)`) and U13 (`j <= EPH_STEP`) were
unreachable with strides ≥ 2 and single-step inner loops, so the
`--timestep=1800` (`timestep < EPH_STEP`, inc=1, two RK steps per hour)
golden was added — both then killed; U11c (drop the Tethys break) needed
the `--planets=15` golden, which killed it.

## Poison rc contract

Mutant runs exit `rc=101` with exact `test ... FAILED` lists logged to
`~/.hermes/cache/scratch/logs/sw148_poison.log`.

Harness note (fleet hygiene A, #48): poison.py now scratch-copies the crate with per-mutant CARGO_TARGET_DIR, killpg-on-timeout, whole-table anchor count==1 pre-flight, and exits nonzero on survivors outside `POISON_EXPECTED` (was exit(0) + `/home/erik` paths).
