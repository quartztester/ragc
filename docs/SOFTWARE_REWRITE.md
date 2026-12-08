# AGC Software Rewrite — Porting Conventions

Rust rewrites of the AGC *software* (PAL sources) live in `comanche055-rs`
(Comanche 55 / Luminary 099 source of record), `luminary099-rs` (Luminary
address maps + differential harnesses), and `agc-sw-support` (routines
identical across Luminaries). Prefer duplicating a few lines into a
per-build crate over inventing abstraction layers; no trait empires.

## Routine-per-function, ported literally

* One PAL label -> one `pub fn`, `snake_case` (`LODSAMPT` -> `lodsampt`).
* Inputs are the **live word values** the routine reads (registers,
  banked erasables); outputs are a plain struct (`LodsamptOut`). The port
  never touches a machine — the harness moves words in and out. This keeps
  the port `no_std` and lets the ROM side supply timer-routed or banked
  values the port need not model.
* Port **quirks as written**, including sign-magnitude ones:
  * `DCA k` / `DCS k` operands are biased +1 in the machine word
    (operand field = hardware address + 1; both yaAGC `agc_engine.c`
    case 0130 and ragc `instr::ldst` subtract the 1 back). `DCA` does
    **not** complement: `A := word(k)`, `L := word(k+1)`.
  * 15-bit word cell vs 16-bit A/Q registers: every crossing goes through
    `ragc_core::utils::{sign_extend, overflow_correction}` —
    `read_s16` = `sign_extend(read)`, `write_s16` =
    `overflow_correction(v) & 0o77777`. Model both hops; `DXCH` round-trips
    through them.
* Fixed-accumulator discipline: model A and L (and where the PAL uses it,
  Q) explicitly in the outputs struct instead of hiding an accumulator —
  register collisions (`SAMPTIME` aliases the RUPT save-area shadow cells)
  then stay visible.

## Memory access API

No Env trait. Ports take/return `u16` words (see above). The harness uses
the machine's direct slice-style API — `AgcCpu::read(addr)` /
`AgcCpu::write(addr, word)` with ragc's linear address map (0o00-0o17
register file, 0o24-0o31 timer module, 0o61-0o1777 erasable/RAM, fixed ROM
from 0o2000; the `0o2000-0o3777` window follows `FBANK`). That is the
smallest API that compiled and covered every case so far; revisit with a
trait only when a second machine (e.g. a yaAGC reader) actually shows up.

## Differential tests

Pattern (`luminary099-rs/tests/uptime_differential.rs`):

1. `AgcCpu` + a real rope (`ragc_ropes::LUMINARY131_ROPE`, the closest
   already-assembled sibling of Luminary 099 shipped in this repo).
   Locate the routine by **unique word-signature scan** (the ragc ropes
   store ragc's own opcode re-encoding, big-endian + parity bit, banks
   reordered — the ROM-side listing address equals ragc's linear index
   only by convention; verify per routine, don't assume).
2. Seed inputs through the machine (timer counters via
   `cpu.fetch_timers().set_timer1_packed`, cells via `cpu.write`).
   No `cpu.reset()`; power-on state keeps `gint = false`, so no RUPTs fire
   during the few-instruction run.
3. Run the ROM routine: writable program words at erasable `0o100`,
   `cpu.update_pc(0o100)`, bounded `cpu.step()` loop with a **data-
   independent** stop condition (e.g. ragc's `TC Q` parks Z on cell 0o2).
4. Read the exact word values the ROM consumed (`cpu.read(TIME2)` etc.),
   feed them to the port, assert outputs identical.

Known ceilings must stay in the test, not in the docs: ragc's TIME2 is the
top 14 bits of the packed 28-bit TIME1/TIME2 counter, so TIME2 sign-bit
patterns cannot appear through the timer; they are injected via TIME1 and
the SAMPTIME cells instead. A mutation of the port by one bit makes the
harness fail — that is the acceptance bar for every new port.
