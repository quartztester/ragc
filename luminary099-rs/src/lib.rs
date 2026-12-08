//! `luminary099-rs` — Rust rewrite of the Luminary 099 AGC software (the
//! Apollo 11 Lunar Module program; source of record assembled from
//! Comanche 55, kept alongside as `agc-tools-virtualagc/Luminary099/`).
//!
//! Ported routines land here one PAL label at a time under the conventions
//! in `docs/SOFTWARE_REWRITE.md`; shared implementations live in
//! `agc-sw-support`. The differential harness (Rust port vs the original
//! assembly running under a real rope in ragc) lives in
//! `tests/uptime_differential.rs`.

/// Re-export of the shared ported routines.
pub use agc_sw_support::{lodsampt, LodsamptOut};

/// Locations of the UPTIME sampler path, located empirically in the
/// ragc LUMINARY131 rope (`ragc-ropes/res/LUMINARY131.ROM`, the closest
/// already-assembled sibling of Luminary 099 shipped with this repo).
pub mod addr {
    /// `LODSAMPT` (`EXTEND / DCA TIME2 / DXCH SAMPTIME / TC Q`) at ragc
    /// linear address 0o4400 — verified by word-signature scan
    /// `[0o00006, 0o30025, 0o52014, 0o00002]`, unique in the rope, and
    /// matching the yaYUL listing of Luminary 131 (address column 4400).
    pub const LODSAMPT: u16 = 0o4400;

    /// `TIME2` register cell (ragc routes 0o24..=0o31 to the timer module;
    /// TIME2 is the top 14 bits of the packed 28-bit TIME1/TIME2 counter).
    pub const TIME2: usize = 0o24;
    /// `TIME1`, low 15 bits of the same packed counter.
    pub const TIME1: usize = 0o25;
    /// `SAMPTIME` (operand 0o14 minus the extended-op bias of 1). In ragc
    /// this lands on the register file (RUPT save-area shadow cells), which
    /// is where the fixed-erasable aliases sit.
    pub const SAMPTIME: usize = 0o13;
    /// `SAMPTIME + 1`.
    pub const SAMPTIME_1: usize = 0o14;

    /// ragc register-file cells used by the harness.
    pub const REG_A: usize = 0o00;
    pub const REG_L: usize = 0o01;
    pub const REG_Q: usize = 0o02;
}
