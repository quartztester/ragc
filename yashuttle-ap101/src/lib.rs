//! yashuttle-ap101 — Rust port of yaGPC2 `ap101.c` (ragc #48 row 13).
//!
//! `ap101.c` is NOT "AP-101S teletype/DCSA interface logic" (the batch
//! brief's label — no DCSA/teletype code exists in it): it is the AP-101S
//! machine *composition layer* — CPU+IOP+MemoryBus wiring, simulated-time
//! IOP pacing, the POO 2.5.3 system reset, and nine env-driven
//! (`YAGPC_*`) timed diagnostic hooks (unprotect/patch/poison/loadbin/
//! snapshot/tracewin/tracetriger/pccount/niaprobe).
//!
//! The CPU and IOP bodies belong to other tiers (yashuttle-cpuea, IOP
//! tier); this crate ports ap101.c's own logic against the `Machine`
//! trait seam, which is exactly the scripted cpu_*/iop_* stub set the
//! stock-C oracle probe links against (oracle/probe.c). Goldens under
//! tests/golden/ are that probe's verbatim-stock output.
//!
//! Bit-15 note: the AP-101S fullword bit-15 rule flagged by the cpuea
//! tier lives in cpu.c, not here — nothing in ap101.c masks or expands
//! bit 15; NIA reaches us through psw_get_nia() verbatim.

#![forbid(unsafe_code)]

use std::fmt::Write;

pub mod cfmt;
pub mod cparse;
pub mod diag;
pub mod machine;
pub mod scenario;

pub use machine::Machine;

/// Composition of cpu/iop/ram + IOP pass clock, mirroring stock `AP101`.
pub struct Ap101 {
    /// Simulated time of the IOP's next slice; 0.0 = "not started yet".
    pub iop_next_pass_us: f64,
    pub diag: diag::Diag,
}

impl Ap101 {
    pub fn new() -> Self {
        Ap101 { iop_next_pass_us: 0.0, diag: diag::Diag::default() }
    }

    /// Re-anchor the IOP pass clock to the CPU's current time.
    pub fn iop_resync<M: Machine>(&mut self, m: &mut M) {
        self.iop_next_pass_us = m.elapsed_us();
    }

    /// Harness restart: zeroes bank 0-2 general regs x0-7, bank 0-1 DSEs
    /// x0-7 and PSW1/PSW2 only (NOT the POO hardware reset — that is
    /// system_reset).
    pub fn reset<M: Machine>(&mut self, m: &mut M) {
        for bank in 0..=2 {
            for i in 0..=7 {
                m.set_reg(bank, i, 0);
            }
        }
        for bank in 0..=1 {
            for i in 0..=7 {
                m.set_dse(bank, i, 0);
            }
        }
        m.set_psw(1, 0);
        m.set_psw(2, 0);
    }

    /// POO 2.5.3 system reset: CPU and I/O channels together.
    pub fn system_reset<M: Machine>(&mut self, m: &mut M) {
        m.cpu_system_reset();
        m.iop_system_reset();
    }

    /// CPU-side counter decrement + one IOP slice (the wait-state pump).
    pub fn tick<M: Machine, W: Write>(&mut self, m: &mut M, _err: &mut W) {
        m.cpu_tick();
        m.iop_exec();
    }

    /// One instruction: all timed diagnostics fire first (in this exact
    /// stock order), then the CPU steps, then the IOP catches up.
    pub fn exec1<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        self.diag.unprotect(m, err);
        self.diag.snapshot(m, err);
        self.diag.pc_count(m);
        self.diag.tracewin(m, err);
        self.diag.tracetriger(m, err);
        self.diag.patch(m, err);
        self.diag.poison(m, err);
        self.diag.loadbin(m, err);
        self.diag.niaprobe(m, err);
        let start_us = m.elapsed_us();
        m.cpu_exec1();
        self.step_iop(m, start_us);
    }

    /// IOP paced by simulated time (0.5 us slices, manual Part III 3.4.1);
    /// each slice runs with the clock set to the time that slice falls at.
    fn step_iop<M: Machine>(&mut self, m: &mut M, start_us: f64) {
        if self.diag.iop_per_instruction() {
            m.iop_exec();
            return;
        }
        let now = m.elapsed_us();
        let pass_us = self.diag.iop_pass_us();
        if self.iop_next_pass_us <= 0.0 {
            self.iop_next_pass_us = start_us;
        }
        let mut n = 0u64;
        while self.iop_next_pass_us <= now && n < diag::IOP_MAX_PASSES_PER_INSTR {
            m.set_elapsed_us(self.iop_next_pass_us); // the IOP's view
            m.iop_exec();
            self.iop_next_pass_us += pass_us;
            n += 1;
        }
        m.set_elapsed_us(now);
        if n >= diag::IOP_MAX_PASSES_PER_INSTR {
            self.iop_next_pass_us = now;
        }
    }

    /// Stock registers this via atexit(); the Rust port exposes it and the
    /// scenario harness calls it at the same transcript position (after
    /// "=== end", where C atexit fires).
    pub fn pccount_report<W: Write>(&self, err: &mut W) {
        self.diag.pccount_report(err);
    }
}

impl Default for Ap101 {
    fn default() -> Self {
        Ap101::new()
    }
}

// ap101_set_servicer is a pure pass-through to iop_set_servicer of an
// opaque C function pointer; it carries zero logic and the safe-Rust
// port drops it with the C ABI seam (documented in NOTES.md).
