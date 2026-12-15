# yashuttle-goldens — stock yaGPC2 co-run corpus (ragc #48 row 13, batch sw-150)

Data + recipe crate: **no Rust logic is ported here**, so the mutation-poison
gate is **N/A** (nothing to mutate). Deliverables: the vendored headless stock
build recipe (`oracle/build.sh`), the 59 committed byte goldens (`goldens/`),
the co-run harness (`tests/corpus.rs`), and this per-deck ledger. This corpus
is the regression spine every later yaShuttle tier must eventually clear
(Rust-vs-golden once a tier can execute the deck; stock-vs-golden from today).

## Corpus accounting (corrects the old "8 programs" ledger claim)

`yaGPC2/test/fixtures` holds 62 `.fcm` decks and **59 `*_golden.txt` goldens**
— but NOT 59 `.fcm`/golden pairs: 50 goldens pair with a same-name `.fcm`,
3 more (`offerror`/`errordynscope`/`errorpertask`) are second (`_stderr`) goldens
of already-counted decks, and 6 (`debugger_*`) are `--debug` REPL transcripts
driven by `debugger_*_commands.txt` (no `.fcm` pair). 50 + 3 + 6 = 59. The 12
unpaired `.fcm` decks have no stock golden and are out of corpus.

## Pinned co-run recipe (verified 2026-12-14, gcc 13 / Ubuntu, this harness)

    yaGPC2 --interactive --no-trace --no-verbose [--symbols <deck>-lnk101.json] \
           --line-width 240 --max-steps 200000 --time-scale 1000000 \
           --pacing burst <deck>.fcm

Stock binary from `oracle/build.sh`: sibling stage copy of the read-only
`$YAGPC2_SRC` checkout (default `~/workspace/virtualagc/yaShuttle/yaGPC2`) +
`yaGpcIntegration`, then plain `make CC=gcc -j2` (stock Makefile probes add
`-DHAVE_POSIX_TIMERS -DHAVE_PTHREADS -pthread -lm`; headless — sockets only
under `--bce-network`/panel flags). `YAGPC2_BIN=<path>` skips the build.

Per-deck overrides (from stock's own test scripts): `dartboard` needs
`--max-steps 500000` (test_random.sh arm; Monte Carlo needs ~400K steps);
`ioreadfixes` reads `ioreadfixes_stdin.txt` on stdin (test_io_read.sh arm).

## Result on stock: 53 ready (byte-0) / 6 blocked, sums to 59

Blocked = needs a not-yet-ported tier; named in `manifest.tsv`, asserted
present-but-unrun by the harness (never silently skipped).

| golden | deck | stream | status | note |
|---|---|---|---|---|
| 10|dependent_golden.txt | dependent.fcm | stdout | ready | pinned recipe, byte-0 |
| 11|dependentin_golden.txt | dependentin.fcm | stdout | ready | pinned recipe, byte-0 |
| 12|dependentrepeat_golden.txt | dependentrepeat.fcm | stdout | ready | pinned recipe, byte-0 |
| 13|errordynscope_golden.txt | errordynscope.fcm | stdout | ready | pinned recipe, byte-0 |
| 14|errorpertask_golden.txt | errorpertask.fcm | stdout | ready | pinned recipe, byte-0 |
| 15|exclusivecontend_golden.txt | exclusivecontend.fcm | stdout | ready | pinned recipe, byte-0 |
| 16|exclusive_golden.txt | exclusive.fcm | stdout | ready | pinned recipe, byte-0 |
| 17|exclusivetwo_golden.txt | exclusivetwo.fcm | stdout | ready | pinned recipe, byte-0 |
| 18|ioreadfixes_golden.txt | ioreadfixes.fcm | stdout | ready | pinned recipe, byte-0 (stdin=ioreadfixes_stdin.txt) |
| 19|offerror_golden.txt | offerror.fcm | stdout | ready | pinned recipe, byte-0 |
| 20|prio_golden.txt | prio.fcm | stdout | ready | pinned recipe, byte-0 |
| 21|processboolean_golden.txt | processboolean.fcm | stdout | ready | pinned recipe, byte-0 |
| 22|programprocess_golden.txt | programprocess.fcm | stdout | ready | pinned recipe, byte-0 |
| 23|programprocessrepeat_golden.txt | programprocessrepeat.fcm | stdout | ready | pinned recipe, byte-0 |
| 24|randomsequence_golden.txt | randomsequence.fcm | stdout | ready | pinned recipe, byte-0 |
| 25|reentrantautomatic_golden.txt | reentrantautomatic.fcm | stdout | ready | pinned recipe, byte-0 |
| 26|remotevectorcopy_golden.txt | remotevectorcopy.fcm | stdout | ready | pinned recipe, byte-0 |
| 27|repeataftercancel_golden.txt | repeataftercancel.fcm | stdout | ready | pinned recipe, byte-0 |
| 28|repeatafter_golden.txt | repeatafter.fcm | stdout | ready | pinned recipe, byte-0 |
| 29|repeatbare_golden.txt | repeatbare.fcm | stdout | ready | pinned recipe, byte-0 |
| 2|cancel_golden.txt | cancel.fcm | stdout | ready | pinned recipe, byte-0 |
| 30|repeateveryuntil_golden.txt | repeateveryuntil.fcm | stdout | ready | pinned recipe, byte-0 |
| 31|repeatuntilevent_golden.txt | repeatuntilevent.fcm | stdout | ready | pinned recipe, byte-0 |
| 32|repeatwhilefalse_golden.txt | repeatwhilefalse.fcm | stdout | ready | pinned recipe, byte-0 |
| 33|repeatwhile_golden.txt | repeatwhile.fcm | stdout | ready | pinned recipe, byte-0 |
| 34|roll_golden.txt | roll.fcm | stdout | ready | pinned recipe, byte-0 |
| 35|scheduleat_golden.txt | scheduleat.fcm | stdout | ready | pinned recipe, byte-0 |
| 36|schedulein_golden.txt | schedulein.fcm | stdout | ready | pinned recipe, byte-0 |
| 37|scheduleon_golden.txt | scheduleon.fcm | stdout | ready | pinned recipe, byte-0 |
| 38|schedulerepeat_golden.txt | schedulerepeat.fcm | stdout | ready | pinned recipe, byte-0 |
| 39|selfcancel_golden.txt | selfcancel.fcm | stdout | ready | pinned recipe, byte-0 |
| 3|cancelnamed_golden.txt | cancelnamed.fcm | stdout | ready | pinned recipe, byte-0 |
| 40|selfterminate_golden.txt | selfterminate.fcm | stdout | ready | pinned recipe, byte-0 |
| 41|structurecompare_golden.txt | structurecompare.fcm | stdout | ready | pinned recipe, byte-0 |
| 42|terminate_golden.txt | terminate.fcm | stdout | ready | pinned recipe, byte-0 |
| 43|waitforand_golden.txt | waitforand.fcm | stdout | ready | pinned recipe, byte-0 |
| 44|waitfordependent_golden.txt | waitfordependent.fcm | stdout | ready | pinned recipe, byte-0 |
| 45|waitforeventvarand_golden.txt | waitforeventvarand.fcm | stdout | ready | pinned recipe, byte-0 |
| 46|waitforeventvarblock_golden.txt | waitforeventvarblock.fcm | stdout | ready | pinned recipe, byte-0 |
| 47|waitforeventvar_golden.txt | waitforeventvar.fcm | stdout | ready | pinned recipe, byte-0 |
| 48|waitfor_golden.txt | waitfor.fcm | stdout | ready | pinned recipe, byte-0 |
| 49|waitfornot_golden.txt | waitfornot.fcm | stdout | ready | pinned recipe, byte-0 |
| 4|charactercompare_golden.txt | charactercompare.fcm | stdout | ready | pinned recipe, byte-0 |
| 50|waitforor_golden.txt | waitforor.fcm | stdout | ready | pinned recipe, byte-0 |
| 51|waituntil_golden.txt | waituntil.fcm | stdout | ready | pinned recipe, byte-0 |
| 52|offerror_stderr_golden.txt | offerror.fcm | stderr | ready | pinned recipe, byte-0 |
| 53|errordynscope_stderr_golden.txt | errordynscope.fcm | stderr | ready | pinned recipe, byte-0 |
| 54|errorpertask_stderr_golden.txt | errorpertask.fcm | stderr | ready | pinned recipe, byte-0 |
| 55|debugger_halmat_golden.txt | debugger_halmat_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 56|debugger_hello_golden.txt | debugger_hello_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 57|debugger_multiunit_golden.txt | debugger_multiunit_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 58|debugger_srcmap_golden.txt | debugger_srcmap_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 59|debugger_watch_golden.txt | debugger_watch_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 5|charactersubbit_golden.txt | charactersubbit.fcm | stdout | ready | pinned recipe, byte-0 |
| 60|debugger_wrap_golden.txt | debugger_wrap_commands.txt | stdout | blocked | driven by `debugger_<n>_commands.txt` through the `--debug` stdin REPL — document-skip tier (recon-sw149 T6, jWiz precedent); never asserted from Rust, kept as stock-only transcript goldens |
| 6|countup_golden.txt | countup.fcm | stdout | ready | pinned recipe, byte-0 |
| 7|dartboard_golden.txt | dartboard.fcm | stdout | ready | pinned recipe, byte-0 (--max-steps 500000) |
| 8|datetimefn_golden.txt | datetimefn.fcm | stdout | ready | pinned recipe + clock pin `--date-time-epoch 951912000` (stock's own halUCP clock injection, same epoch as stock test_scheduler.sh's datetimefn arm: 2000-01-01 13:00:00 GMT), byte-0, byte-stable across 2 consecutive runs |
| 9|dependentclose_golden.txt | dependentclose.fcm | stdout | ready | pinned recipe, byte-0 |

## Blocked tiers
- ~~`datetimefn`~~ **unblocked 2026-12-14 (#48 row 13)**: no faketime/LD_PRELOAD
  needed — the stock binary has its own halUCP clock injection,
  `--date-time-epoch <epoch-sec>` (opts.c; anchors `cpu->dateTimeAnchorEpochSec`
  instead of `time(NULL)`; CLOCKTIME/DATE then read deterministic virtual
  time off that anchor). Pinned to `951912000` (stock test_scheduler.sh's own
  datetimefn epoch, = 2000-01-01 13:00:00 GMT → golden `CLOCKTIME 4.6800000E+04`
  / `DATE 61`). Verified: 2 consecutive runs byte-identical AND byte-0 against
  the committed vendored/stock golden. Carried in manifest.tsv `clock_pin`
  column; runner appends `--date-time-epoch <pin>` when it is not `-`.
  The Rust-side port still needs the halUCP clock-injection tier; the
  stock-vs-golden co-run does not.
- `debugger_*` (6): `--debug` REPL transcripts; the REPL is a **document-skip**
  tier (recon-sw149 T6, jWiz precedent) — these goldens stay stock-vs-golden
  forever; no Rust target is promised.

## Poison gate
N/A by design: zero ported Rust logic (empty lib), so no mutants exist. The
harness's own failure modes are asserted live by the byte-0 comparisons plus
ledger invariants (row count == 59, blocked == 6, vendored golden == stock
fixture golden) in `tests/corpus.rs`.

## Run

    RUST_TEST_THREADS=1 cargo test -j2 -p yashuttle-goldens   # ~90 s incl. stock build

Fleet runs must `export YAGPC2_SRC=$SCRATCH_ROOT/virtualagc/yaShuttle/yaGPC2`
explicitly (the `~/workspace/...` default is stale per FLEET-ENV). Without a
stock tree the harness prints SKIP and keeps only the in-repo goldens/manifest
asserts — the CI mode; committed goldens are the authoritative artifact.
