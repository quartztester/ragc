# yashuttle-env — yaGPC2 env tier (rtpacer), stock-oracle Rust port

RAGC #48 row 13, batch sw-150. Ports **`rtpacer.c/h`** — the real-time
wait-state pacer (wall-clock→simulated-time conversion with per-pass cap,
lead-sleep, `YAGPC_RATE_FILE` pause/rate knob, `YAGPC_PACETRACE`
accounting). Stock C is the oracle: `oracle/stock/` holds the verbatim
tier files, `oracle/probe.c` drives them by script with a fake clock and
CPU stubs, `tests/golden/*.golden` are the byte transcripts, and
`tests/golden.rs` replays the same scripts against the Rust port.
`#![forbid(unsafe_code)]`, std-only, zero dependencies.

## Scope resolution (check-before-duplicate, per assignment)

- **`envcache.c/h` — ALREADY PORTED by `yashuttle-support`** (branch
  sw-150-support: `oracle/stock/envcache.[ch]` byte-identical to stock,
  `src/envcache.rs`, `envcache.out` golden pinning the negative-cache
  quirk). NOT re-ported here; this crate re-implements only the *contract*
  stock rtpacer depends on (memoised env answers, NULL cached too) as
  per-instance memos. The verbatim `envcache.c` under `oracle/stock/` is
  linked into the probe only (oracle input, not a port).
- **`compat.c` — also support-owned** (monotonic clock/sleep shims); the
  probe never links it — the clock is stubbed (see Build truth).
- **env-parsing residue: none left.** `grep -l getenv src/*.c` shows every
  other call site lives inside a file owned by another tier crate (run.c,
  vehdyn, models — each tier ports its own knobs; `win32/posix_compat.h`
  setenv shim is NMakefile-only, not in the build glob). Recon's envcache+
  compat row is fully consumed by support + this crate.
- **`rtpacer.c/h` — PORTED here, complete** (369+177 stock lines). Recon
  listed rtpacer as EVIDENCE-SKIP ("wall clock"); that verdict assumed the
  clock is unobservable-deterministic. It is not a skip: with a scripted
  fake clock (probe stubs) every branch — cap, throttle, timeout, pause,
  rebase accounting, `%g` notices — is byte-deterministic and fixture-
  gatable, so per the assignment rule "small is fine, skip is not" it got
  the full goldens+poison treatment. No file in the assignment is
  evidence-skipped.

## Port map

| C (oracle/stock/) | Rust | Notes |
|---|---|---|
| rtpacer.c (369 L) | src/rtpacer.rs | `Rtpacer` struct (every stock field incl. all `stat*`), `init`/`pace`/`ahead_ms`/`rebase`/`resync`/`enter_idle`/`advance_idle`/`pause_poll`/`note_*`/`wall_ms`/`set_idle_cap_ns`/`rtpacer_result_name` |
| fprintf(stderr) + compat clock/sleep + getenv + fopen(rate file) | `PacerHost` trait (+`StdPacerHost`) | injected seam; `StdPacerHost` wraps Instant/env/fs for real callers |
| `struct CPU` (elapsedTimeUs, psw wait bit, can_wake, advance_idle_ns) | `PacedCpu` trait | the 4 symbols rtpacer.o actually links; cpu.c itself belongs to the cpuea tier |
| `strtod`/`fscanf("%lf")` semantics | src/cparse.rs | C-lexical prefix scanner incl. hex floats, inf/nan, e-backtrack; full-string rule for `YAGPC_IDLE_CATCHUP_MS` |
| `printf("%g")` prec 6 | src/cfmt.rs | e/f form selection, trailing-zero trim, 2-digit exponent pad |

## Goldens (byte-exact, `bash oracle/run_goldens.sh`, 25 scenarios)

Each `.in` script is one probe PROCESS with `env -i` + sidecar env (stock
memoises `YAGPC_*` per process; the Rust harness replays with a per-case
env map). All doubles enter the transcript as raw f64 hex bits — no float
formatting rides the golden except the deliberate `%g` battery (16) and
the report/rate lines (14/15), where Rust `{:.N}`/`cfmt::g` reproduce
glibc digit-for-digit. Stub echoes (`>SLEEP`/`>ADV`/`>CANWAKE`) pin the
CPU-side CALL SEQUENCE too.

Scenarios: 00 baseline/dump · 01 lead/sleep thresholds · 02 rebase
accounting per cause (+`-0.0` behind) · 03 pause quirk set (incl.
`ahead_ms` pinned at +0.0 while paused across wall AND sim drift) · 04
resume/`%g` notices (hex float, `-0`, leading-space+junk) · 05 0.5 s
throttle · 06–10 cap rules (default/env/badenv/override/trace) · 11
re-init quirk · 12 masked/timeout/resumed paths · 13 note_* counters ·
14–15 report gating + math · 16 `%g` battery (32 values) · 17 factor
scaling (+NaN/−1/0 guards; owed = deficit×factor, cap-clamped) · 18
strict timeout boundary · 19 idle stats · 20 rate-file edge content ·
21–23 catchup-env parse rules · 24 owed EXACTLY == cap (clock frozen at
wallStart + dyadic µs SIM values make `owed_ns` bit-exact 5e6).

## Pinned quirks (all golden-verified)

- **`rtpacer_init` does NOT clear `paused`** (nor `gpcId`): a paused
  pacer re-inited stays paused (`11-reinit-paused`).
- **`statCappedLostMs` is never accumulated** — stock counts capped
  CALLS but the report's "N ms sim dropped" is always 0.00; port keeps
  the field at 0 like stock.
- **cap vs owed is strict** (`owed > cap`): owed exactly == cap ADVances
  the cap amount but is NOT a capped call (`24-exact-cap` pass 2 —
  reachable only with the clock frozen at wallStart and dyadic-µs SIM
  values; the first attempt via `T+0.010` left owed = 4999999.999…905 due
  to the decimal→binary gap and let the `>=` mutant survive).
- **paused is "neither ahead nor behind"**: `ahead_ms` → +0.0 while paused
  or non-positive/NaN factor.
- **idle timeout compare is strict** (`idle_ms > idleTimeoutMs`); the
  0.1 s f64 boundary lands at 99.999…95 ms → `waiting` (`18`).
- **rebase writes off only a strict positive deficit** — a `-0.0` behind
  counts nothing (`02`).
- **`-0` in the rate file PAUSES** (`v < 0` false, `v == 0` true);
  unparsable/negative/empty files are ignored; a rate equal to the factor
  still RESUMES+re-origins if paused, else silent (`03/04`).
- **glibc `scanf("%lf")` reads hex floats** — `0x1.8p1` → 3.0, pinned by
  golden 04 (and `0x1p` backtracks to 1.0 — unit-tested).
- **rate change re-origins BOTH clocks** (wall+sim+idle starts) BEFORE
  the factor changes; `rtpacer_pace` NEVER rebases when merely behind.
- **wait-state owed = wall-deficit × factor**, capped per pass; the cap
  env knob must parse the WHOLE string (`1.5junk` ignored, ` 0.5` fine,
  `0` rejected — 21–23); an env-set knob disables the code override even
  when the env value is invalid ("the environment still wins", 08).
- **`>CANWAKE` echo before the owed math**; masked return skips the
  idle-wall stat update.

## Deviations from stock (each unobservable through the ported surface)

1. Clock/sleep/stderr/env/rate-file reads behind `PacerHost`; CPU behind
   `PacedCpu` (stock: compat.c, fprintf, envcache, fopen, `struct CPU*`).
2. Knob memos (`YAGPC_*` first-answer caches) are per-instance; stock's
   live in envcache/statics per process. Observable only across two
   pacer instances straddling a `setenv` — no caller does that (stock
   itself asserts nothing calls setenv).
3. `set_idle_cap_ns` stores per-instance; stock's is a file-scope global
   shared by all pacers (run.c sets it once at startup — same behaviour
   for the only in-tree usage).
4. Clock origin = process start (`StdPacerHost::Instant`), stock: boot;
   only deltas are observable (same deviation support's compat.rs took).
5. `dec_exp` out-of-range fallback in cparse is dead on today's rustc
   (`from_str` already returns ±inf/0) but pins glibc semantics if that
   ever regresses; not a poison target.

## Probe CPU/clock stubs

`oracle/cpustub.c` supplies the 3 CPU link symbols (wait flag, can_wake,
advance = `elapsedTimeUs += ns/1000` + echo) and `oracle/clockstub.c`
supplies the 2 compat symbols. The fake clock advances ONLY between
scripted ops (or by a scripted sleep's exact duration), so no observable
depends on how many times either side reads the clock — the port may
fold redundant clock reads without breaking byte-identity.

## Executable poison harness

`python3 oracle/poison.py [logfile]` — 36 mutants across rtpacer/cparse/
cfmt. Fresh mkdtemp copy per mutant, own `CARGO_TARGET_DIR`, sequential,
`start_new_session` + `killpg` on the 300 s budget (timeout = killed),
orphan sweep, repo tree never touched. Result: **KILLED=36/36** (log:
`~/.hermes/cache/scratch/logs/sw150_poison_env.log`).

Survivor-gate history (sweep 1: 33/36): P06 (`> -> >=` at owed==cap),
P09 (`ahead_ms` ignores paused), P32 (owed loses factor-scale) survived —
all three were fixture gaps, not equivalent mutants: owed==cap was
unreachable through decimal clock deltas (fixed by `24-exact-cap` with a
frozen clock + dyadic µs SIM values), the paused-AHEAD pin had zero
deltas (fixed by drift cases in 03), and 17's factor-2 block set the
clock BEHIND `wallStart`, leaving owed negative (fixed: T past origin).
Sweep 2 after fixture/golden regeneration: 36/36.

Not in the matrix (documented equivalent mutants): dropping the
`ns > 0.0` guard on `set_idle_cap_ns` (the `override > 0.0` gate at use
makes any non-positive value unobservable); re-reading
`YAGPC_PACETRACE`/`YAGPC_IDLE_CATCHUP_TRACE` every call instead of
memoising (the env is immutable per process — no fixture can differ);
removing the cparse `dec_exp` fallback (dead on a toolchain whose
`from_str` already saturates).

## Build truth

- Probe: `bash oracle/build.sh` → `gcc -O2 -std=c11 -w -Istock probe.c
  clockstub.c cpustub.c stock/rtpacer.c stock/envcache.c -lm`. No
  `-DHAVE_POSIX_TIMERS/-DHAVE_PTHREADS` needed (clock stubbed). The
  stock headers `cpu.h/instr.h/mcm.h/membus.h/regmem.h/util.h/compat.h`
  are vendored under `oracle/stock/` for the `struct CPU` layout only —
  cpu.c/regmem.c are NOT linked (those symbols are stubbed; their real
  ports belong to the cpuea tier).
- Fixtures: `python3 oracle/gen_fixtures.py` (values enter as raw bits);
  goldens: `bash oracle/run_goldens.sh` (per-case `env -i`, mktemp rate
  file path is never echoed into the golden).
- Tests: standalone from a scratch copy (`cp -r` outside the ragc tree,
  `CARGO_TARGET_DIR=<scratch> RUST_TEST_THREADS=1 cargo test -j2`); the
  root workspace deliberately does NOT list this crate (same layout as
  yashuttle-support/fp; parent adds the member at merge — no `[workspace]`
  stanza committed, ap101 rule).
- `psw_get_wait_state` returns `int` in regmem.h despite the `bool`-style
  usage in rtpacer.c (stock C truth, stub matches the header).

Harness note (fleet hygiene A, #48): poison.py adds whole-table anchor count==1 pre-flight, POISON_EXPECTED-aware survivor exit-gate (sys.exit(main())), and scratch placement under $SCRATCH_ROOT.
