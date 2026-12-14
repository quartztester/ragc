//! yashuttle-cpucore — Rust port of the yaGPC2 AP-101S CPU **main execution
//! loop and interrupt/trap machinery** from stock `cpu.c` (ragc #48 row 13,
//! batch sw-150). `#![forbid(unsafe_code)]`, std-only, no dependencies.
//!
//! Ported surface (the loop around a single instruction + everything that
//! arms, latches, prioritises and dispatches its interrupts):
//! `cpu_exec1` (fetch/monitor/dispatch tail — the opcode bodies arrive as
//! `StepEffect` payloads from the stock oracle, the private decode/exec
//! seam), `cpu_check_interrupts`, `cpu_swap_psw`, the `cpu_signal_*` latch
//! family, `cpu_test_fixed_overflow`/`cpu_load_psw`, `cpu_advance_time_us`
//! + `tick_counter`/`counter_borrow` (interval timers with the masked-
//! borrow deferral), `cpu_store_hw`/`cpu_store_fw`, the IU store-conflict
//! shadow, `cpu_reset`/`cpu_power_on`/`cpu_system_reset`, `cpu_can_wake`,
//! `cpu_next_timer_ns`, `cpu_tick`.
//!
//! Private seams (convergence notes in NOTES.md):
//! * EA path (`cpu_g_ea` family) — owned by `yashuttle-cpuea` (sw-149);
//!   this crate does not re-port it, and exec payloads ride past it.
//! * decode table — owned by `yashuttle-decode` (sw-149); not regenerated.
//! * `mcm`/`membus`/`regmem` — `yashuttle-bus` (sw-150-bus) owns the
//!   canonical backbone; a minimal private copy lives here the same way
//!   cpuea carries one, until the parent unifies them.

#![forbid(unsafe_code)]

pub mod cpu;
pub mod mem;
pub mod pb;
pub mod regmem;
pub mod trace;
