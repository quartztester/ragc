# yashuttle-cpucore — port NOTES (#48 row 13, batch sw-150)

Rust port of the yaGPC2 AP-101S CPU **main execution loop + interrupt/trap
machinery** from `src/cpu.c` (stock, read-only): `cpu_exec1` fetch/decode-
dispatch/timing/NIA loop, `cpu_check_interrupts` (all 14 classes + drop
rules), `cpu_swap_psw`, the `signal_*` latch family, interval-timer model
(`tick_counter`/`counter_borrow`/`cpu_advance_time_us`), reset/power-on, and
the IU store-conflict shadow. `#![forbid(unsafe_code)]`, std-only.

## Scope split (fleet tiers)

| Concern | Owner | How this crate uses it |
|---|---|---|
| EA path (`cpu_g_ea`, `g_ea_16`, `g_expand*`, `g_shift_cnt`) | `yashuttle-cpuea` (sw-149) | not ported here; not needed — operands arrive inside exec payloads |
| decode table + 135 exec bodies | `yashuttle-decode` (sw-149) | "private exec seam": each step's observable effects (reg/dse/mem diffs, PSW, duration, NIA incr, fetch triple) come from the stock decode+exec+timing via the oracle |
| `mcm`/`membus`/`regmem` primitives | `yashuttle-bus` (sw-150-bus) | minimal private in-crate ports (`src/mem.rs`, `src/regmem.rs`, `src/pb.rs`, cpuea precedent) — **convergence note for parent**: shapes match bus; drop these copies when bus lands in the workspace |

## Oracle

`oracle/stock/` — 25 verbatim stock files (diff-verified identical to
`~/workspace/virtualagc/yaShuttle/yaGPC2/src`, plus
`test/cpu_instr_exec_fixtures.h`). `oracle/stubs.c` links the seven `iop_*`
externals. `oracle/probe.c` is a scenario driver: directives (`PSW`, `PSW2F`,
`MEM`, `PROT`, `PEND`, `NIA`, `STEP`, `TICK`, `HARVEST`, `RESET`, `POWERON`,
`GET`, …) replay against the *real* stock CPU; `HARVEST <SEC> base n skip`
plants real `(hw1,hw2)` pairs from the committed fixture header so the loop
fetches genuinely decodable instructions without this crate owning the
decode table. `sh oracle/build.sh && sh oracle/regen.sh` regenerates
`tests/{scenarios,fixtures,golden}` (probe echoes every directive as `#D`;
goldens are the stock output by construction; float fields ride raw
IEEE-754 bits `tb=`/`dur=%llx`).

Seam wire (one `E step` line per STEP): `dfail incr len dur nia psw hw
pend ic` + `R/S/M` diff pairs. `psw`/`pend`/`ic` are stock's **post-check**
(T-step) values; `M` diffs span the whole step including interrupt vector
stores.

## Verdict / quirks (what the stock loop actually does)

1. **Instruction Monitor latches inside `cpu_exec1`** (cpu.c:1772): mask bit
   0x20 set AND the fetched NIA is *unprotected* (PSA reads unprotected, so
   bare-harness steps at NIA 0 arm it every step) → the IMon swap
   (0x0070/0x0074) **outranks SVC/PGM in the same step**. This is why a
   naive port "loses" the svc dispatch: stock consumed IMon first.
2. Mask gates in `check_interrupts` are the literal DESC2 `m` byte
   (`bit set ⇒ class enabled`); the DESC2 comment in regmem.c about a 34-char
   descriptor is stale — `psw_get_int_mask` is the plain 8-bit field,
   `mach_check_mask` is field `c` (psw2 bit 18).
3. POO 2.5.2.3 drop rules: masked machine-check and masked IMon latches are
   **dropped, not kept pending** (masked MC also resets `mcCode` to 0x0008).
4. `cpu_swap_psw`: `set32(oldAddr)`, `set32(oldAddr+2)` then `get32(newAddr)`,
   `get32(newAddr+2)` — 32-bit words span halfwords `a` and `a+1`; the Rust
   port briefly read `newAddr+1` (a real port bug, pinned by fixtures).
5. `intCode` is exec-internal (`signal_fp_divide` = 0x000C etc.) — the loop
   reads it when dispatching, so the seam must carry it per-step (`ic=`).
6. Counter init `0xffff` (down-counters); borrow into a zero high halfword
   writes `0xffff` back and latches the clock pending; only unmasked borrows
   are serviced. `elapsedTimeUs` advances ONLY via `cpu_advance_time_us`
   (timers never touch it), so `dur = ΔelapsedTimeUs` around a step is exact.
7. IU shadow: window `[IC+1, IC+23] ∪ {IC−1}` (`d==0x7fff` wrap), first-value-
   wins, flushed on any fetch discontinuity (branch or interrupt swap).
8. PEND wire form is field order `bits,ic,mc,e1` (the probe once mis-shifted
   them — stock's intCode landed in `e1`; scenario goldens predate the fix
   and are authoritative).

## Poison

`python3 oracle/poison.py [logfile]` — 18 mutants + clean control, each in a
fresh `mkdtemp` crate copy with its own `CARGO_TARGET_DIR`, `cargo test -q
-j2` in a new session (`start_new_session=True`), `killpg(SIGKILL)` at 600 s
(timeout = kill), strictly sequential. Last run: `logs/sw150_cpucore_poison.log`.

Survivor gate: every mutant above is fixture-reachable (all 15 scenarios
green = 11,477 golden lines). If a mutant ever survives: coverage miss ⇒
extend a scenario; genuinely dead arm ⇒ record the reachability proof here,
never fake a kill.

## Reproduce

```
sh oracle/build.sh            # gcc probe (stock verbatim + stubs)
sh oracle/regen.sh            # scenarios -> fixtures -> goldens
RUST_TEST_THREADS=1 cargo test -j2
python3 oracle/poison.py      # ~19 cargo runs, background it
```

Temporary `[workspace]` stanza in Cargo.toml exists only pre-merge — delete
at merge when the parent adds `yashuttle-cpucore` to root members.
