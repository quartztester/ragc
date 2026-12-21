# yashuttle-vehdyn — yaGPC2 vehicle-dynamics tier (RAGC #48 row 13, batch sw-149)

## Recon verdict

**PORT (headless, deterministic, no I/O beyond `getenv`).**
`vehdyn.c` (4042 LoC) is the truth-state vehicle model: it flies a rigid
body (`physics.c`, RK4 + EGM96-degree-4 gravity + exponential atmosphere)
under 44 RCS jets, 2 OMS engines, the ascent stack (3 SSMEs + ET + 2 SRBs),
the entry aero tables (`entryaero.h`, generated), the landing gear/chute
ground forces and the pad.  It talks to three sibling yaGPC2 modules —
`physics.c` (the integrator itself), `eiumodel.c` (SSME chamber pressure),
`mecmodel.c` (pyro event times) — and to nothing else; `vehicle.c/h` is a
different thing and is NOT a dependency (confirmed by `#include`s and by
every stock `test_vehdyn*` link line:
`vehdyn.c physics.c envcache.c eiumodel.c mecmodel.c`).  All three siblings
are re-ported privately in-crate (see Port map); nothing here defines an
API for another tier's crate.

## Port map

| stock | rust | notes |
|---|---|---|
| `physics.c/h` | `src/phys.rs` | RK4, EGM96 to 4x4 (Cunningham V/W recursion), exponential atmosphere, cannonball drag, Earth-fixed rotation. `phys_drag_accel` = `drag()` at the state. |
| `eiumodel.c/h` | `src/eiu.rs` | the SSME phase machine + chamber-pressure table the one `eiu_pc_percent` call needs; word protocol mirrored by the probe. |
| `mecmodel.c/h` | `src/mec.rs` | only `fired_at` — the events vehdyn reads. The arm/NCSET/CRIT word interlock (below) lives in the MEC tier, not here. |
| `entryaero.h` | `src/eatables.rs` | generated tables transcribed verbatim, `f32` stored as `f32` (stock `EA_BASE` IS `float` — widening it would change every coefficient). |
| `vehdyn.c` state/tables/env/atmosphere/geometry | `src/vstate.rs` | 44-jet table, ET/SRB/OMS/ME geometry, `CA/CAB/CABF/CNA/AL0` tables, US1976 + Patrick + sounding atmosphere, geodetic helpers, `VehDyn` state. |
| `vehdyn.c` loads/effectors/ground/pad/entry | `src/vloads.rs` | jets, OMS, SSME+SRB ascent loads, aero application, gear/chute/ground forces, mass properties. |
| `vehdyn.c` `vehdyn_advance`/`set_fire_words`/`set_oms`/clock/`state_at` | `src/vstep.rs` | the loop, the pad branch, the Hermite history query, `pass_rnp`. |
| `envcache.c/h` | (in `vstate.rs`) | stock memoizes `getenv` by POINTER of a literal name; that's a pure perf hack — the port just reads its `Env` map, semantically identical. |

Expression association is copied digit-for-digit (the RK4 weight sums, the
`+= mk*((i==j?pp:0.0) - p[i]*p[j])` inertia updates, the Hermite
coefficients), so `f64` results are bit-identical.  Goldens compare raw
IEEE-754 bits in 16 hex digits — no printf formatting is shared.

## Oracle

`oracle/stock/` = verbatim copies of the tier closure from
`yaShuttle/yaGPC2/src` (`vehdyn.c/h physics.c/h envcache.c/h eiumodel.c/h
mecmodel.c/h entryaero.h` — exactly the stock `test_vehdyn` link set plus
the header).  `oracle/probe.c` drives the stock functions verbatim from
argv-selected scenarios and prints state-vector traces; `oracle/build.sh`
compiles with `-std=c11 -D_POSIX_C_SOURCE=200809L -O1` (stock CFLAGS line
minus `-Werror`; `-std=gnu*` breaks the build — the stock source has a
local named `unix`) and regenerates `tests/golden/*.out`.

Scenarios (all five are byte-exact against the Rust port):

- **coast** — default 400 km x 51.6 deg orbit, 600 s, 20 s samples.
- **jets** — F1U then L2U 1 s pulses, 30 s; propellant, jet-on-seconds and sensed dV tails.
- **oms** — OMS-2 ignite 3 s at gimbal (1.5, -2.0) deg, tail-off ramp, gimbal servo slew.
- **ascent** — `YAGPC_VEHDYN_PAD=1`; SSME start via the stock EIU word protocol (engine 3, 2, 1, 120 ms apart, `test_eiumodel.c` sequence), MEC1 pyros via the stock word machine (SRM ignition 6.5 s, SRB separation 125.5 s), TVC commanded off-nominal at 30 s and back through the 10 deg/s rate limiter at 100 s.  Covers pad hold-down, liftoff, SSME+SRB thrust, back-pressure, staging, mass properties, air data.  No ET sep: nothing flies a gravity turn here, so the stack is subterranean by 470 s.
- **entry** — cannonball-drag regime above 130 km transitioning into the table regime, air data and q through the transition.

## Stock quirks pinned (carried by the port, NOT fixed)

- **The MEC fires late by design**: `mec_command` NCSET only *sets bits*;
  an event fires when the NEXT critical word finds both its fire words in
  the slots and its set bit in.  The probe reproduces the flight cadence
  (arm words, NCSET, then one CRIT per event carrying its fire pair).  A
  naive "CRIT(arm,f1,f2)+NCSET" fires nothing.
- `vehdyn_advance(t)` with `t <= st.t` returns silently; the first call
  resets the vehicle at that time.  Shared clock is microseconds.
- The pad branch integrates at `min(dt, 0.02)` and never integrates the
  body — `pad_state` pins the vehicle down and only accumulates sensed dV
  from `(v - v0)/dt - g`.
- `maxDt` is 5 ms exactly while any mdot/asc/aero/jet is on, else 1 s —
  the trace cadence of the integrator depends on it, so any firing-window
  change is goldened.
- Drag bookkeeping: while the table regime is live, `phys_set_drag(0, ...)`
  disables the cannonball (the tables apply the axial force in body axes);
  above the tables the cannonball `Cd 2.2 / 40/220/360 m^2` returns.  The
  switch happens on the aeroOn EDGE only.
- `EA_BASE` is stored as **float** in stock — coefficient interpolation
  goes through `f32` precision and must not be widened.
- Mach-axis table interpolation is in **log(Mach)**; the other axes linear.
- The flight base-force table `CABF_TAB` (STS-2 flight, ledger #370) is the
  default; `YAGPC_VEHDYN_BASE=ofp` restores the wind-tunnel `CAB_TAB`
  prediction.  `CYB_FRAC` is 0.4, not 1.0 (load-relief divergence through
  max-q at 1.0).
- The forward RCS module does NOT start full: 1178.5+728.1 lb vs the SCOM
  "full" 1464+923, i.e. gauge 69.9/100.7/100.6 (STS-134 Mission Report p38).
- `YAGPC_VEHDYN_ORBITER_KG` only takes if `kg > prop + 50000`; bad values
  in `_OMS_USED_LB`/`_RCS_USED_LB` leave the load untouched.
- The nav-base pad height is the flown I-load error: stock stands the nav
  base 62 m up while the flown `NAVBASE_ALT_ZERO` is -2.4 ft — the real
  62 m pad altitude error is reproduced on purpose (ledger entry).
- The pad flywheels with the Earth: initial velocity is the pad's rotation
  rate (1322 ft/s east-ish at KSC), not zero.
- Jet propellant flow uses NOMINAL 870/24 lbf over Isp 280/228 s even
  where thrust is PASS's *effective* (plume-attenuated) 691/14.3 lbf.
- `jet_delay` (the 15 ms RCS tail-on transient, JSC-10511) is read once and
  defaults to **0** — square-wave jets unless `YAGPC_VEHDYN_JET_DELAY_MS`.

## Scope notes / out-of-tier couplings

- The MEC/EIU word buses belong to their own tiers; this crate ports only
  the answers vehdyn reads (`mec_fired_at`, `eiu_pc_percent` + the start
  phase machine behind it).  The probe drives the STOCK word machines so
  the goldens prove the equivalence of the simplified in-crate mirrors.
- Docking/APDS/targets/save-load: the state machines' gated entry points
  are ported (`docked()`, `dock_contacts()`, `apds_ring()`, `apds_step`'s
  power gate) but the full APDS capture sequencer, the targets-file parser
  and `vehdyn_save/load` are NOT — they need the capture files and the
  targets file that other tiers own, and no golden can reach them headless
  from this tier alone.  With no targets the stock code is idle exactly
  where this port stops.
- `vehdyn_state_at`'s ring query and `pass_rnp`/`set_gmt_zero` are ported
  (used by HALT-restore paths) but are not goldened here; the clock
  restore-coast needs a restored capture, i.e. another tier.

## Poison recipe

`oracle/poison.py` (scripts/sw142_poison.py shape) applies one literal-token
mutation to the Rust port, runs the co_run suite, restores, and reports.
Mutants: RK4 r-weight, mu_earth, jet primary thrust (877.2 is the flight
software's own nominal — a tempting "fix" the port must NOT make), primary
Isp, pad ET mix ratio, OMS yaw cant, cannonball Cd, forward RCS load, SRB
nozzle pivot, sensed-dV trapezoid, dry Iyy, OMS thrust, OMS tail-off time,
to_body Z sign, TVC rate limit.

Last run: **15/15 killed, 0 survivors** (two first-pass survivors —
`cannonball_cd`, `srb_nozzle_pivot` — were golden blind spots: the Cd
mutant initially targeted the `set_drag` call the coast scenario never
re-triggers, and the pivot torque needed SRB gimbal, so the ascent scenario
now commands TVC through the rate limiter and the Cd mutant hits the live
default in `phys.rs`).

## Reproduce

```
source ~/.cargo/env
oracle/build.sh          # rebuild goldens from the stock C
cargo test --release     # 5 co_run byte-comparisons
python3 oracle/poison.py # mutation matrix
```

## 2026-12-15 harness P0 rebuild (#48, fix/harness-p0)

- poison.py mutates a scratch COPY of the crate (mkdtemp under SCRATCH_ROOT,
  models-io2 template): zero live-checkout writes (old in-place write +
  finally byte-restore raced a concurrent sweep); one warm per-run target
  dir replaces per-mutant cold rebuilds.
- New: baseline gate (red baseline -> exit 2), zero-selection guard
  (empty name filter exited 0 before), per-run log
  `logs/sw155_poison_vehdyn.<pid>.log` (harness was stdout-only).
- Proof: full sweep 15/15 killed rc=0
  (logs/sw155_poison_vehdyn.2921696.log); tracked-file dirty probe: zero
  checkout changes during+after; two simultaneous 1-mutant runs
  (mu_earth ‖ rk4) each kept its own log, both rc=0.

## 2026-12-21 sw-177 resync coverage (upstream 83f2031..357ffb6)

The engine delta (exact geodetic height on PASS's ellipsoid 20925741.4698 ft,
MSL atmosphere height via YAGPC_GEOID_DELH_FT, the ground-provider hook, the
runway-table ground through `ground_here`) was already ported at sw-149/150;
the goldens did not exist for the ground/MSL paths.  New oracle scenarios
(stock-C probe, byte goldens, mirrored in `tests/co_run.rs`):

- `land`: test_vehdyn.c's runway block (KSC, gear DN, settle on the 8.3 ft
  plane) then a probe-registered ground provider 20 ft below the plane — the
  first differential exercise of `vehdyn_set_ground_provider`'s use path.
- `geoid`: 60 km skip with YAGPC_GEOID_DELH_FT=1840: air data reads the
  atmosphere DELH ft lower.
- `taxi`: 60 m/s east over the provider's EDW table ground (2250 ft): the
  entry-aero ground-effect strip (`ground_here() - 16`) at real q, 0.1 s
  steps (the gear spring needs them; 1 s steps diverge — a stock quirk too,
  faithful both sides).

Proven-equivalent delta sites (no mutant, cited):

- `geodetic_up_speed`'s ellipsoid constant: the fn has zero callers in the
  port; stock's only callers are `wow_log` (vehdyn.c:1461) and `entry_log`
  (vehdyn.c:1836), both fprintf-only — no word/state output to observe.
- the belly-warn branch (`ground_here() + 30.0`, vehdyn.c:1539): the port
  sets `belly_warned`, which gates only the suppressed fprintf; no golden
  or state can see it (stock: fprintf only).

Mutant-placement notes (sw-177 matrix):

- `ground_dflt_ft` mutates the `_ => 8.3` default in `ground_init`
  (vloads.rs:811, stock vehdyn.c:1496), NOT the `if self.ground_ft < -1e8 { 8.3 }`
  fallback inside `ground_here` (vloads.rs:800): `ground_here` calls
  `ground_init` first on every path, so after that call `ground_ft` can never
  still be < -1e8 — the fallback literal is provably dead (it mirrors stock's
  second copy of the guard, vehdyn.c:1429, which the C compiler keeps for the
  same reason).
- `ground_forces_gate` flips the near-ground gate to `+ 2.0` (not `+ 20`): the
  land seed's c.g. sits ~28 ft up, so a 20 ft gate would stay open and the
  mutant would survive without meaning anything.
