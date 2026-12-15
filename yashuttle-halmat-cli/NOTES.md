# yashuttle-halmat-cli — yaHALMAT2 H4 tier (ragc #48 row 15, batch sw-151)

Rust port of the yaHALMAT2 **CLI tier**: `main.c` (1,447 LoC) plus the
part of `debug.c`/`debug.h` (1,088 LoC) the CLI needs — 2,535 LoC per the
recon H4 line. The debugger REPL itself is document-skipped (recon
verdict, jWiz precedent); `debug_color_by_name()` — the only CLI-reachable
piece of debug.c — is ported verbatim-equivalent in `src/color.rs`.

## Scope & seams
- Everything up to (not including) `interp_run()`/`debug_run()` is ported:
  argv parsing (every stock message reproduced byte-for-byte), companion
  auto-discovery, `@list` reading with stock's 1023-byte fgets chunking /
  899-byte entry truncation / trailing `\n\r ` trimming, `--disasm`,
  `--link-only` container writing (via the H1 loader), `--entry`
  resolution, device/RAF maps, colors.
- Execution hand-off is a documented seam: `cli::run` returns a
  `Plan { .. }`; `main` prints `execution of '<path>' awaits the H3
  interpreter tier (#48 row 15)` and exits 2. Two scenarios
  (`litfile_fallback_corrupt_mem`, `memory_explicit_corrupt`) run past
  companion loading into stock execution — pinned exec-seam-only
  (H2 capture-only pattern), `exec: true` in `oracle/scenarios.json`.
- `parse_start_time`: stock uses `mktime` (local TZ). All goldens are
  captured TZ=UTC and the port takes the UTC offset as a parameter
  (`src/start_time.rs`). `shortcut:` DST zones unverified — upgrade when
  a TZ-varying fixture exists.
- Stock quirks reproduced deliberately: the `YYYY-MM-DDTHH:MM:SS` format
  only applies when the space format matched <3 fields (so `T`-dates get
  midnight time); `%[^...]` fails on zero matched chars (`--raf=B,8,1,`
  rejected); `unit_t.dir[900]` + `errbuf[512]` snprintf truncation of
  `@list` error messages (pinned by `list_1024_split`); `--entry` outside
  `@list` silently ignored.

## ORACLE REBUILD — important for later rows
The relocated `/tmp/opencode/workspace/fleet/halmat2-oracle` **binary**
predates the current authoritative `main.c` (no `--time-scale`,
`--start-time`; unknown flags silently skipped), even though its `src/`
matches the stock tree. All H4 goldens come from a fresh build of the
authoritative tree:
`/tmp/opencode/workspace/fleet/h4-oracle-build` (recipe in this dir's
`oracle/build.sh` comment; zlib from `fleet/zlibroot`). Survivor-check
passed: the rebuilt stock prints `          6               5` for the
`repeat` fixture and PROOF-equivalent smoke.

## Goldens (tests/golden/, all from real stock runs, 2-run stable)
- `probe_start_time.out` (3,510 inputs), `probe_unescape.out` (109),
  `probe_color.out` (33) — produced by `oracle/probe`, which #includes
  the VERBATIM stock `main.c` (sha256-pinned, `stock/COPIES.sha256`) and
  links stock `debug.c` with abort-on-call stubs for never-executed
  interp/container symbols.
- `cli_*.txt` — 61 co-run scenarios driven by `oracle/scenarios.json`
  (the Rust test reads the SAME JSON, so inputs cannot drift); stock and
  port run under identical argv[0] (`./yaHALMAT2`, TZ=UTC), stdout+stderr
  +rc byte-compared. Regenerate:
  `python3 oracle/gen_cli_goldens.py --stock <rebuilt-oracle>`.

## Poison (oracle/poison.py)
33 mutants over the ported semantics (civil-date math, escape table,
color table/case, argv validation bounds/caps, list chunking+truncation,
companion order, errbuf clamp, link-only guard). Anchor pre-flight over
the whole table, scratch copy, own CARGO_TARGET_DIR under SCRATCH_ROOT,
killpg-on-timeout, sequential. Result: 33/33 killed, EXPECTED_SURVIVORS
empty (no sweep-proof rows needed — every mutant is golden-observable).
Two mutants were strengthened after their first drafts turned out to be
semantically near-equivalent (guard-only clamp edits that left the
effective constant intact) — lesson: mutate the constant that actually
bounds the output, not the early-exit guard above it.

## Layout note
Registered as a workspace member (one line in the root Cargo.toml, same
as H1/H2 commits). Crate itself has no [workspace] stanza; deps: none
beyond `yashuttle-halmat-loader` (H1).

## Deck parity vs stock (h5 deck, #48 row 15, batch sw-153-cli-deck)
Probe: `oracle/deck_parity.sh` compiles each of the 15 h5 fixtures with
HALSFC (PATH recipe from `halmat2-fixtures/h5/scripts/run.sh`), runs
`PORTED_CLI <wd>/halmat.bin </dev/null`, and byte-compares stdout,
stderr and rc against the committed stock goldens. Required env:
`HALMAT2_ORACLE` (HALSFC root), `PORTED_CLI` (release `yaHALMAT2`
binary); optional `PARITY_OUT` (diff dump dir). Deck = master +
`sw-153-h5ext` @ 932612d fast-forward (9 base + 6 extension fixtures).

Result 2026-12-15: **0/15 MATCH — 15/15 DIFF, all one signature**:

| fixture | rc (port/stock) | stdout | stderr | verdict |
|---|---|---|---|---|
| simple_do, ifelse, while, discrete_for, case, nested, proc, array, matrix, proc_valname, arr2d_ops, char_ops, goto_if, arith_edge, exit_label | 2 / 0 | golden program output absent (empty) | seam line added (stock empty) | DIFF |

Exact diff (identical modulo fixture name and golden lines for all 15;
`array`/`matrix` goldens are silent so only the stderr hunk appears):

```
--- goldens/simple_do.stdout
+++ actual.stdout
@@ -1 +0,0 @@
-X=               2      Y=               1
--- goldens/simple_do.stderr
+++ actual.stderr
@@ -0,0 +1 @@
+yaHALMAT2: execution of '<wd>/halmat.bin' awaits the H3 interpreter tier (#48 row 15)
```

Root cause — NOT an H4 misport: every run reaches `Outcome::Execute`,
so argv parsing, companion auto-discovery and the H1 `.bin` load all
succeed for all 15; the binary then stops at the documented executor
seam in `src/main.rs` (`shortcut: ... upgrade when the H3 interp tier
wires interp_run(&plan) here`). There is no interpreter tier in the
workspace on master, `queue8`, or `queue9` (grep: `interp_run` appears
only in loader code/comments). The "expect MATCH" premise cannot hold
until H3 execution lands; re-run this probe as the H3-wiring acceptance
gate.

Control: same script with `PORTED_CLI` = stock
`$HALMAT2_ORACLE/yaHALMAT2/src/yaHALMAT2` → **15/15 MATCH, exit 0**
(harness and goldens sound; divergence is ported-binary-only).
`cargo test -p yashuttle-halmat-cli` green (unchanged). No product code
or golden was modified.


## sw-154: H3 execution wiring — deck parity 0/15 -> 15/15 (#48 row 15)

`src/main.rs` now executes the single-program hand-off: `Outcome::Execute`
with a loaded program builds `Interp::new(prog, literals, symtab)`, feeds
stdin (stock READ device 5), applies `--raf` maps and runs the H3 tier
(`Interp::run` -> `h3c::run` scheduler). stdout/stderr flush and the
interpreter's rc are the process result. Kept as seam (rc 2, honest
message): linked-archive / `@list` container runs and `--debug` (the
debug_run REPL is unported).

`tests/golden.rs`: the two `exec:true` scenarios now byte-compare stock
output like every other scenario (the seam expectation they pinned is
gone; 61 scenarios unchanged otherwise).

Deck parity (`oracle/deck_parity.sh`, fresh HALSFC builds):
**15/15 MATCH, exit 0** (was 0/15; intermediate after wiring: 13/15).

| fixture | verdict | note |
|---|---|---|
| simple_do ifelse while discrete_for case nested proc array matrix char_ops goto_if arith_edge exit_label | MATCH | direct through scheduler + H3a/H3b tiers |
| proc_valname | MATCH | needed h3c `OP_CLOS` call-frame return (see loader NOTES) |
| arr2d_ops | MATCH | needed 2-D ARRAY rows/cols + DSUB gate + VAC-container XXAR + h3c INITIAL write-through |

Poison: 14 new mutants (8 loader `src/interp.rs`, 3 loader-harness
`src/h3c/*` (poison_h3c.py), 3 cli `src/main.rs` incl. dispatch routing
`h4_exec_route`; see oracle/poison*.py tables). Tally:
loader 8/8 + h3c 3/3 + cli 3/3 killed, survivors/skips 0, all
legs build-gated (cargo test --no-run on the mutated copy first;
build failure = SKIP, never a kill).
