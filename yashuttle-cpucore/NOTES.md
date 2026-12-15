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
pend ic chk vecs sig` + `R/S/M` diff pairs. `psw`/`pend`/`ic` are stock's
**post-check** (T-step) values; `M` diffs span the whole step including
interrupt vector stores.

- `chk=hit,pend,ic,mc,psw1,psw2` — the **check-entry state**, captured by a
  two-line `cpu_exec1_end_hook` that `build.sh` injects into a build-time
  copy of cpu.c (oracle/stock/cpu.c stays VERBATIM; the awk anchors on the
  first `cpu_check_interrupts(cpu);` after `cpu_exec1`'s definition).
  WHY: exec bodies poke CPU struct fields that no reg/MEM diff can carry —
  LPSW-class ops write psw directly (instr_stream step ~2465 lands
  psw2=0 opaquely), DIAG 0x9014 `memset`s intPending and latches six
  externals, ICR counter writes clear the clk latches. The port LOADS this
  state before running its OWN check, then asserts post-check psw1/psw2/pend
  against the seam and pins `last_dispatch in vecs` (save-address mutants).
- `vecs=a,b,...` — every candidate vector whose 4-halfword save window
  changed this step (per-halfword OR). A save that fully collides with the
  slot's previous contents is invisible: that case is skipped by the vecs
  pin and fully covered by the psw/pend state asserts (chk= pins inputs,
  so a mutant dispatching differently diverges at the state assert anyway).
- `sig=set/clr` — net intPending deltas of the 11 exported `cpu_signal_*`
  calls, observed via COMPILE-TIME traps: probe.c defines the plain names,
  stock/cpu.c is compiled `-Dcpu_signal_X=real_cpu_signal_X`. (`ld
  --wrap` was tried first and demonstrably does NOT rewrite cpu_instr.o's
  references — objdump-verified on three link shapes.) Subsumed by `chk=`;
  kept as a second-line channel.
- T lines double as **entry-state adoption**: the runner adopts
  psw/pend/ic/mc/e1/c1/c2 from each step's T line. End-of-step IS next
  entry (directives in between act on both engines identically). Kill
  power lives in the end-of-step asserts, not in native drift.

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
(timeout = kill), strictly sequential. Final matrix
(`logs/sw150_cpucore_poison.log`, rerun 2026-12-15 after the hw2-shadow
deck work: control green, **18/18 KILLED, 0 survivors**).

FINAL PER-MUTANT CLASSIFICATION (all killed via fixtures; none needed a
dead-arm proof):
| id | kill vector |
|----|-------------|
| P01–P05 vectors | chk= post-check psw/pend asserts + vecs save-address pins (dfail/mc10/disp/monitor/maskdrop decks) |
| P06/P07/P17/P18 mask bits | `masks.scn` three-pass matrix (only-class-enabled fires; only-class-disabled and all-masked hold) |
| P08 arm protect test | `monitor.scn` tail: mask 0x20 SET + fetch PROTECTED (stock silent; armed mutant dispatches to handler(0,0) — visible because all branch GPRs are pre-set to 0x1020 so stock lands != 0). Kill required a PORT fix first: the chk= pend replace ran between fetch-arm and check and erased the mutant's extra arm — `armed_imon` now survives the replace |
| P09/P10 drop rules | maskdrop.scn (masked class must hold; unmasked must fire) |
| P11 swap +2 | every vector-load deck (new-PSW halfword wrong => T psw differs) |
| P12 mcCode reset | mc10.scn first machine check (ic byte) |
| P13 IU window const | `iwin.scn`: STOREHW IC+23 (d==23 capture) then fetch@IC+24.. — mutant fetches the STORED operand instead of the held one; E fetch pin + r4/r7 T fields |
| P14 d==0x7fff clause | `iwin.scn` tail: IC−1 store captured via the wrap clause, refetch shows held operand vs stored 555 |
| P15 counter init | T c1/c2 fields (instr_icr/counters decks) |
| P16 borrow wrap | counters.scn borrow-at-zero (0xB0/0xB1 + T c-fields) |

Deck gotchas (2026-12-14, cost hours): (1) `E step nia=` is the
POST-increment NIA — the fetch address is `nia − len`; (2) a STOREHW to a
protected word returns 1 and does NOT write (`-> 1` in the fixture), so
shadow decks need `SETSPROTOVR 1`; (3) PSW2F must be set before the
STOREHW whose d-window they size; (4) golden T lines now carry r0..r8 —
operand-level effects (shadow hits, spurious dispatches) are otherwise
invisible: a mutant that fetches the wrong operand word leaves the psw/
timing fields untouched, only the GPRs show it.