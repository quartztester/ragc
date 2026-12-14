# yashuttle-sensors — yaGPC2 sensor tier (RAGC #48 row 13, batch sw-150)

Port of `yaGPC2/src/{kuradar,landaids,startrk}.c` (+ `startable.h`) — Ku
rendezvous radar, landing aids (MLS / TACAN / radar altimeter / ground
truth), and the two star trackers — to safe Rust, goldened byte-for-byte
against the stock C.

## Verdict

PORTED. ~1950 LoC of stock C → `src/kuradar.rs` + `src/landaids.rs` +
`src/startrk.rs` (+ `veh.rs` seam, `env.rs` envcache, `startable.rs` table).
`#![forbid(unsafe_code)]`, std-only, no deps. Byte-exact against the stock
oracle on all three scenario scripts, including every noise chain (LCG
gauss, Poisson glitch draw, self-test, bright-object shutter, shadow
boundary). 15/15 poison mutants killed (`scripts/poison.py`).

## Port map

| stock | port | notes |
|---|---|---|
| kuradar.c (354) | src/kuradar.rs | panel words, search→lock timing, wander <3000 ft, HIGH-output saturation <300 ft, MAN SLEW, self-test, truth arm |
| landaids.c (506) | src/landaids.rs | navaids file parse, runway ground blend, MLS az/el/range words, RA (5000 ft, odd parity, pitch term), TACAN nearest-of-shared-channel, 10 s acq, horizon, plasma Mach, hemisphere, elevation sigma ×10, DME flag, 40° glitch |
| startrk.c (848) | src/startrk.rs | 100-star table + 10° rasters, 5 s search, rate degrade/lose, offset scan, self-test LED (pass + fail timer), shutter latch/pulse, BOS sun alert, Lambert centroid, target track + Earth-shadow lit test, sun ephemeris, aberration |
| startable.h (108) | src/startable.rs | 100 entries, code-generated verbatim |
| envcache.c | src/env.rs | memoize-at-first-read == snapshot-at-construction |
| vehdyn.h | src/veh.rs | the nine-entry seam as plain data; oracle links `oracle/vehstub.c` |

## Build truth

Stock tier compiles standalone with just the vehdyn seam:
`gcc -std=c11 -D_POSIX_C_SOURCE=200809L -w -Istock -o probe probe.c
vehstub.c stock/{kuradar,landaids,startrk,envcache}.c -lm` — no POSIX
timers/pthreads needed for these three modules. `oracle/build.sh` does it
and regenerates `tests/golden/{ku,la,st}.out`. Goldens print every double as
raw IEEE-754 bits (`%016llx`), every word as `%04x` — printf-float-format
independent by construction. Regenerate with NO `YAGPC_*` variables in the
environment besides `YAGPC_NAVAIDS` (the modules read knobs through
`envd`); the co-run side hard-codes exactly that env.

`vehdyn_navbase_ef` is stub-defined (place = state r/v, C = qmat(q)); stock
only consumes the triple. `vehdyn_unix(t) = GMT0 + t` when scripted. That
convention is shared by vehstub.c and veh.rs, so both sides stay equal.

## Scenarios (committed fixtures, both sides replay the same bytes)

- `script_ku.txt` — off → search → lock at ≤120 kft → track into wander →
  HIGH saturation → save/load rebase → body-blocked loss → MAN SLEW never
  acquires → self-test → AUTO TRACK reacquire → power off; `REPORT` captures
  both report() outputs.
- `script_la.txt` — ground blend (threshold / between fields / far away),
  MLS coverage edges (lateral, elevation cone, scanner back side), RA valid /
  above 5000 / pitch term, unit guard, GPC power discrete, TACAN tune →
  search → lock, scripted ±40° glitch, Y mode, DME range-only station,
  elevation >45° sigma ×10, beyond radio horizon, plasma Mach 9.7 vs 3.0,
  upper antenna accepting a near-horizontal station, and the genuine
  hemisphere refusal at a tall station (belly refuse → upper lock → belly
  refuse again).
- `script_st.txt` — lock Sirius by 5 s of rasters, rate-degrade band,
  >0.5°/s loss and re-lock, break-track edge, offset scan, self-test pass,
  self-test FAIL timer latch, shutter latch + manual pulse, bright-object
  shutter close/reopen, target lock on a catalog-blank direction, flight into
  Earth's shadow (lit → not lit), TTGT probes, save/load, power/door edges,
  tracker 2, sun/centroid/mount probes.

## Quirks found (stock, kept or documented)

- `tacan_command` stores `tTuned` and never reads it anywhere → omitted.
- `ant[i] = rb[i] + (C*off)/FT_M*FT_M` — the divide-then-multiply is a no-op
  in the stock; kept verbatim (it still must not be "cleaned up" or floats
  reorder).
- The nearest-of-shared-channel rule (ledger #380) is load-bearing: the
  fixture puts two 83X stations 255 nmi apart; a first-match port fails.
- A trailing token exactly `DME` marks range-only; a station *named* DME is
  not (`strncmp` over the rest after the eighth number) — mirrored with
  `f.get(9)` (which also requires ≥9 fields, same as the sscanf).
- The star tracker shutter latches closed when the self-test turns off and
  stays closed until the manual 0x1000 pulse or the next self-test.
- kuradar `save()` is 8 doubles, startrk `save()` is 2×121+2; the probe's
  KULOAD/STLOAD feed back exactly what was saved (rebased timers).
- `kuradar_read`'s truth arm (vehdyn_enabled && target_count>0) — the arm
  yashuttle-vehdyn deliberately left unported — is fully ported and goldened
  here (the `K` lines' trailing range/rate/unit triple + flags).

## Port bugs found while co-running (all fixed; kept here as coverage proof)

- tacan rows needed `f.len() >= 10` in the first parser port → non-DME
  stations were silently dropped (sscanf `%n` form accepts 9). Caught by the
  first TACAN lock line diffing.

## Poison

`python3 scripts/poison.py` — 15 source mutants (search need, wander floor,
HIGH saturation, ku antenna offset, acq timer, bearing sigma, hemisphere
threshold (belly side), DME flag, channel-word encoder, RA max, rate lose/degrade, LED
position, self-test fail timer, sun anomaly constant). Unique mkdtemp
scratch + own CARGO_TARGET_DIR per run, `start_new_session` + `killpg` on
the 900 s timeout, sequential. Run prints the table and exits 1 on any
survivor.

Coverage gate worked as designed: two early mutants SURVIVED and the fix
was to extend the fixture, not to fake a kill —
- the hemisphere mutant survived because a reject and a search return the
  same words; P_A sits only ~5° above the station horizon (bz=0.089 < 0.17)
  so the "upper antenna" reads never refused anything. The fixture now adds
  the low-vehicle-at-tall-station case (1000 ft vehicle, 5400 ft FARTAC:
  belly refuses with the timer reset, upper accepts and locks, back-to-belly
  refuses again) — both mutants then die.
- the DME mutant survived because the 10th token exists only on the DME
  line; replaced with `t.dme = false`, which flips the range-only station's
  bearing words.

Remaining un-firable arms, with reachability arguments instead of fake
kills:
- The Poisson *spontaneous* glitch draw needs `u < step/900` with
  `0 < step < 30` ⇒ p ≤ 3.3 %/read; the scripted `TGLITCH` arm is exercised
  and poison-relevant, and the draw itself consumes the shared LCG stream on
  every locked read, so the seed chain around it is goldened even when no
  event fires.
- The `envd` override arms (`YAGPC_TACAN_ANT_UPPER/LOWER`, sigma/acq/mach/
  alt knobs, …) are unreachable under the fixed goldens environment (only
  `YAGPC_NAVAIDS` is set); the `envd` plumbing itself runs on every call via
  the defaults.

## Worktree note

`Cargo.toml` carries an empty `[workspace]` stanza in the dev worktree
(required to build the crate at all inside the ragc tree, whose root
workspace lists members explicitly). Per fleet rule (d) the stanza must NOT
be committed: at merge time add `yashuttle-sensors` to the root
`workspace.members` (as the merge should do for every new crate) and drop
the stanza. Everything in this crate builds with `cargo test -j2`
(`RUST_TEST_THREADS=1`) either way.

## Layout

```
src/{lib,kuradar,landaids,startrk,startable,veh,env}.rs
oracle/{stock/,probe.c,vehstub.c,build.sh}
tests/{co_run.rs,fixtures/script_{ku,la,st}.txt,fixtures/navaids.txt,golden/{ku,la,st}.out}
scripts/poison.py
```
