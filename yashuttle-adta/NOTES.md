# yashuttle-adta — yaGPC2 ADTA air/table tier (RAGC #48 row 13, batch sw-150)

## Recon verdict

**PORT (pure function, headless, no I/O beyond one `getenv`).**
`adtaair.c` (165 LoC) is the air-data transducer encoder: four ADTAs behind
the forward MDMs (card 11 ch 0, six words at 25 Hz) encode the vehicle's
static/total/alpha-port pressures so PASS's GYEADT.hal decodes them back to
the true Mach/alpha/Psc.  Its only couplings are the five `vehdyn_*` truth
reads (air data, wheel altitude, gear position, probe positions) and one
memoised env knob — all lifted to function inputs in the port, so the crate
is a pure f64->u16 function with no state.  The recon note ("PORT with MDM
tier") holds, but nothing in the encoder itself needs the MDM/BCD machinery:
it is exactly the deterministic core of that tier.

`adtatables.h` / `adtatables30.h` (Cps/Cpt/alpha correction tables, PASS
release OI-340600 vs OI-30.17 — eight sign-flipped coefficients) and
`startable.h` (100-star M50 catalog) are pure static data.  Per the ISPB=LPS
lesson, **tables are machine-generated, never hand-transcribed**:
`oracle/gen_tables.py` parses the stock headers and emits `src/tables.rs`
with the literals copied verbatim; the `dump` golden then byte-pins every
double of every generated table against the C compiler's own reading of the
same headers (raw IEEE-754 bits), so a single wrong digit fails.

## Port map

| stock | rust | notes |
|---|---|---|
| `adtaair.c` `adta_words` | `src/adta.rs::adta_words` | `vehdyn_air_data`/`ground_state`/`gear` reads become the `AirData` argument; `!enabled` early-return becomes `Option::None` (six zero words). |
| `adtaair.c` `adta_probe_bits` | `src/adta.rs::adta_probe_bits` | `vehdyn_probes` becomes the `[f64; 2]` argument. |
| `tab_in_use()` + `envcache.c` | `Release::from_env` | stock memoises the one `YAGPC_ADTA_RELEASE=oi30` check per process; a process cannot change it mid-run, same as reading `std::env::var`. |
| `adtatables.h` / `adtatables30.h` / `startable.h` | `src/tables.rs` (GENERATED) | `oracle/gen_tables.py`; star struct mirrors the stock anonymous struct. |
| `seg`/`quartic`/`press_c`/`alpha_of_r`/`cnt` | same names in `adta.rs` | expression association copied digit-for-digit so f64 results are bit-identical (powf/floor both go to the same glibc). |

## Oracle

`oracle/stock/` = verbatim tier closure from `yaGPC2/src`:
`adtaair.c/h`, `adtatables(.30).h`, `startable.h`, `envcache.c/h` plus the
`vehdyn.h`/`physics.h` headers `adtaair.c` includes.  `oracle/probe.c`
stubs the five `vehdyn_*` reads from scenario constants and drives stock
`adta_words`/`adta_probe_bits` verbatim; `oracle/build.sh` compiles with
`-std=c11 -D_POSIX_C_SOURCE=200809L -O1 -lm` and regenerates
`tests/golden/*.out` (14 goldens: 1 full table dump = 400 lines, 11 word
scenarios, 3 more word scenarios under `YAGPC_ADTA_RELEASE=oi30`).

Scenarios: off (no air data), sea-level subsonic, transonic alpha-14,
supersonic M2.2, M-clamp-low (0.05), M-clamp-high+alpha-clamp-high (3.4/30),
gear-down (wheel 4000, gear 0.5), mid-travel probe, negative-pressure
synthetic (drives `cnt` low clamp), M-clamp+gear+alpha-clamp-low+probe
edges (0.95 / 0.0), and a super-ambient synthetic (60 psi-ft drives `cnt`
high clamp on all four pressure words).  Inputs print as raw f64 bits in
every golden, so goldens are self-describing.

## Stock quirks pinned (carried, NOT fixed)

- Pressures are **inches of mercury**, not psi (SF_PS 1.0987e-3, SF_PA
  1.5870e-3 inHg/count); word 1 is status 0x8000 "good", word 4 (total
  temperature) is always sent as 0 (unused by GN&C, GRXADT.hal:301).
- `seg` scans to `n - 2`, and the gear-down increment rows are ADT_KS[18] /
  ADT_KP[15] / ADT_KA[11] — the gear rows ride INSIDE the same matrices,
  and `ADT_MB_*[0]` is duplicated at index 1 in stock (0.1/0.2 rows share
  coefficients); the generator copies the duplication, no dedup.
- Mach is clamped to the PASS table range [0.1, 3.5] and alpha to
  [-4, 20] deg **before** encoding; the R-solver then bisects over the hard
  window [-2.25, 1.75] in exactly 60 iterations, so unattainable alphas
  (e.g. -4 at low Mach) saturate at the window ends, not at a true root.
- Port spread `d = max(0.1·D, 0.02)` inHg — a deliberate floor well above
  PASS's 0.002 discrimination floor; `Pal = Pac - d + R·d/2`.
- Gear increments enter from gear DEPLOYMENT, not wheel-down-on-arrival:
  `wheel <= 5000 && gearPos > 0` (PASS's CGRB_GEAR_DOWN latch, ledger
  #386); `<= 5000` is inclusive (the equality edge is goldened in w7).
- All four ADTAs always send identical words (`unit` unused) — healthy
  probes agree and PASS's FDI passes them; only the probe DEPLOYED/STOWED
  bits differ per side (units 1/3 LEFT, 2/4 RIGHT).
- `beta` and `q` are read from vehdyn but never used; kept in `AirData`
  for interface parity.
- `oi30` selection is read ONCE and memoised by stock (`tab_in_use`),
  mid-process env changes are invisible; the port's explicit `Release`
  argument is strictly more flexible, `from_env` mirrors the stock rule.
- The two synthetic scenarios (negative p, 60 psi-ft ambient) are not
  flight-real: the stock encoder guards nothing on them and its clamps are
  observable behaviour, so a caller feeding our pure `f64` interface can
  hit them.  They exist to golden-pin the `cnt` clamp arms.

## Scope notes

`startable.h` rides this crate as pure data (recon group
'adtaair/startable/adtatables'); the star-tracking algorithms of
`startrk.c` stay in the model tier and will consume `STAR_TABLE` here.
No fake kills: stock has no dead arms in this tier (the SVC-latch dead arm
named in recon lives in cpu.c/discretes).

## Poison recipe (executable)

`oracle/poison.py` — preamble v2(b): each mutant = one literal-token edit to
the Rust port, applied to a **unique mkdtemp copy** with its own
`CARGO_TARGET_DIR`, run **sequentially**, in its own session
(`start_new_session=True`) with `killpg(SIGKILL)` on a 600 s timeout
(timeout/hang = killed).  Anchors assert uniqueness before applying.

Mutant classes: scale factors (SF_PS/SF_PA/PSF_INHG), Mach and alpha
clamps, gear latch (`<=5000`, `gearPos>0`) and the three gear-row indices
(KS[18]/KP[15]/KA[11]), bisection iterations and window ends, port-spread
floor/fraction, status bit, both `cnt` clamp arms, probe deploy/stow
thresholds and unit-side mapping, quartic association, the oi30 env knob,
and one literal from each generated-table class (KS coefficient, gear-row
sign, star magnitude/vector/name) — table mutants are killed by the `dump`
golden, which pins every generated double.

```
python3 oracle/poison.py            # full matrix
python3 oracle/poison.py gear       # subset by name
```

Last run: **30/30 killed, 0 survivors** (/tmp log of record: every class above
plus bisect window ends).  First-pass survivors `mach_lo_clamp`,
`mach_hi_clamp`, `alpha_lo_clamp`, `alpha_hi_clamp`, `d_floor`,
`cnt_hi_clamp`, `cnt_lo_clamp` were all *condition-only* mutations left
equivalent because the assigned clamp constant was unchanged; the matrix now
mutates the assigned constants instead, and scenarios w10 (p unclamped),
w11 (super-ambient, drives the high `cnt` clamp), w12 (transonic alpha-clamp-
low with reachable R below the window floor) and w13 (alpha-clamp-high with
reachable R near the ceiling) were added to make every clamp/bisection arm
observable.  Two table anchors were also moved onto the ADT/ADT30 sign-flip
coefficients, which are the only literals unique per release table.

## Reproduce

```
source ~/.cargo/env
python3 oracle/gen_tables.py   # regenerate src/tables.rs from stock headers
oracle/build.sh                # rebuild probe + tests/golden/*.out from stock C
oracle/run_tests.sh            # cargo test in a throwaway copy (mkdtemp, -j2,
                               # RUST_TEST_THREADS=1, own CARGO_TARGET_DIR)
python3 oracle/poison.py       # mutation matrix (sequential, v2b sandboxes)
```
