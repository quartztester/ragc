//! Shared ported routines for the AGC *software* rewrite (PAL -> Rust).
//!
//! One function per PAL label, ported literally under the conventions in
//! `docs/SOFTWARE_REWRITE.md`. Routines that are identical across Luminaries
//! live here; address maps and differential harnesses live in the per-build
//! crates (`luminary099-rs`, `comanche055-rs`).
//!
//! Words are `u16` sign-magnitude (bit 14 = sign, one's complement), exactly
//! as in hardware/ragc. ragc-core's `utils::{sign_extend, overflow_correction}`
//! are the shared helpers for the 15-bit-word / 16-bit-register boundary.
#![no_std]

use ragc_core::utils::{overflow_correction, sign_extend};

/// `read_s16` from a 15-bit word cell: the word sign-extends 15 -> 16 bits.
#[inline]
fn rd15(w15: u16) -> u16 {
    sign_extend(w15 & 0o77777)
}

/// `write_s16` into a 15-bit word cell: overflow-correct the 16-bit register
/// value and drop it through the 15-bit word port.
#[inline]
fn wr15(v16: u16) -> u16 {
    overflow_correction(v16) & 0o77777
}

/// Result of [`lodsampt`]: the new SAMPTIME pair plus the new A and L.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LodsamptOut {
    /// C(SAMPTIME) after the routine.
    pub samptime: u16,
    /// C(SAMPTIME + 1) after the routine.
    pub samptime_1: u16,
    /// Accumulator after the routine (full 16-bit register value).
    pub a: u16,
    /// Link after the routine (as visible through the 15-bit cell write).
    pub l: u16,
}

/// UPTIME sampler `LODSAMPT` (VERB 16 NOUN 65 "SAMPLED AGC TIME", DISPLAY
/// ROUTINES; called from the MARK/keystroke RUPTs), ported from
/// `PINBALL_GAME__BUTTONS_AND_LIGHTS.agc`:
///
/// ```asm
/// LODSAMPT   EXTEND
///            DCA    TIME2       ; operand 0o25, hardware k = 0o24
///            DXCH   SAMPTIME    ; operand 0o14, hardware k = 0o13
///            TC     Q
/// ```
///
/// Literal port of the extended-op semantics (identical in yaAGC
/// `agc_engine.c` case 0130 and ragc `instr::ldst`):
///
/// * `DCA k` loads a double from (k, k+1) into (A, L) — *no complement*:
///   `A := word(k)` sign-extended, `L := word(k+1)` sign-extended then
///   overflow-corrected through the 15-bit store port (the register cells
///   are 15-bit-visible; A and Q are 16-bit).
/// * `DXCH k` swaps `L <-> word(k+1)` then `A <-> word(k)`, same ports.
///   Here `k = SAMPTIME (0o13)`; in fixed erasable that aliases the RUPT
///   save-area shadow cells — harmless with interrupts masked.
///
/// Inputs are live word values, so the harness feeds ROM-routed register
/// contents (timer module, register file) without the port knowing about
/// any machine.
pub fn lodsampt(time2: u16, time1: u16, samptime: u16, samptime_1: u16) -> LodsamptOut {
    // EXTEND / DCA TIME2: A := se(word 0o24); L := wr15(se(word 0o25)).
    let a_pre = rd15(time2);
    let l_pre = wr15(rd15(time1));

    // EXTEND / DXCH SAMPTIME (k = 0o13): L-swap block first, then A-swap.
    let samptime_1_new = wr15(rd15(l_pre));
    let l_new = wr15(rd15(samptime_1));
    let samptime_new = wr15(a_pre);
    let a_new = rd15(samptime);

    LodsamptOut {
        samptime: samptime_new,
        samptime_1: samptime_1_new,
        a: a_new,
        l: l_new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lodsampt_samples_time2_and_sign_extends_time1() {
        // TIME2 = -0 (0o77777) stays -0 through the store port;
        // TIME1 pattern 0o40000 round-trips sign-extension cleanly.
        let out = lodsampt(0o77777, 0o40000, 0o00001, 0o00002);
        assert_eq!(out.samptime, 0o77777); // wr15(se(-0)) == -0
        assert_eq!(out.samptime_1, 0o40000);
        assert_eq!(out.a, sign_extend(0o00001)); // A picks up old SAMPTIME
        assert_eq!(out.l, 0o00002); // L picks up old SAMPTIME + 1
    }

    #[test]
    fn lodsampt_positive_zero_maps_to_negative_zero_on_a_store() {
        // DCA word 0o00000 (+0): A gets +0 (16-bit), SAMPTIME gets wr15(+0) = +0.
        let out = lodsampt(0o00000, 0o00000, 0o77777, 0o77777);
        assert_eq!(out.samptime, 0o00000);
        assert_eq!(out.samptime_1, 0o00000);
        assert_eq!(out.a, 0o177777); // se(-0) fills the 16-bit A
        assert_eq!(out.l, 0o77777);
    }
}
