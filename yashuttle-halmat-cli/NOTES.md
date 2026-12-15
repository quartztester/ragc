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
