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

// ---------------------------------------------------------------------------
// Small roots from Luminary 131 `SUBROUTINES`-style modules, ported literally.
// Semantics mirror ragc's own instruction implementations instruction-for-
// instruction (`instr::{ldst, arith, logic, cf}`), which is the reference
// machine the differential tests compare against. Words are 15-bit cells;
// A is the 16-bit ones-complement accumulator.
// ---------------------------------------------------------------------------

/// 16-bit ones-complement add with end-around carry (ragc `ad`/`ads`).
#[inline]
fn s16a(a: u16, b: u16) -> u16 {
    let mut r = a as u32 + b as u32;
    if r & 0xFFFF_0000 != 0 {
        r += 1;
    }
    (r & 0xFFFF) as u16
}

/// MASK k (ragc `mask`): A := C(A) & rd15(cell). The accumulator keeps its
/// full 16-bit ones-complement pattern; only the memory operand is read
/// through the 15-bit sign-extending port (`rd15`), so masking against a
/// -0 cell (`0o77777` -> se -> 0xFFFF) leaves A untouched.
#[inline]
fn mask15(a: u16, cell: u16) -> u16 {
    a & rd15(cell)
}

/// ragc `ts` overflow arms (instr/ldst.rs): when `a & 0xC000` is `0x8000`
/// or `0x4000` the store still happens, but A is clamped to -2 / +1 and the
/// **next** instruction is skipped. Returns the clamped A, if any.
#[inline]
fn ts_ovf(a: u16) -> Option<u16> {
    match a & 0xC000 {
        0x8000 => Some(0xFFFE),
        0x4000 => Some(0o000001),
        _ => None,
    }
}

/// TS k into a memory cell (ragc `ts`, non-register branch, no TS-overflow
/// skip — unreachable from canonical register states).
#[inline]
fn ts15(a: u16) -> u16 {
    wr15(a)
}

/// TS onto the EB register cell (ragc reg 0o3): the write sets
/// `ebank = (v & 0x700) >> 8` and `update_bank_registers` re-encodes the
/// cell as `(ebank&7)<<8 | (fbank&31)<<10`, so with FBANK untouched a
/// read-back sees only bits 8..10 (mask `0o3400`) of the stored word.
#[inline]
fn ts_eb(a: u16) -> u16 {
    ts15(a) & 0o3400
}

/// CS k, memory operand (ragc `cs`): A := ~se(word), 16-bit.
#[inline]
fn cs_cell(word: u16) -> u16 {
    !rd15(word)
}

/// CA/CAF of a constant-pool cell (ragc `ca`): A := se(word).
#[inline]
fn ca_cell(word: u16) -> u16 {
    rd15(word)
}

/// Result of [`zeroicdu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroicduOut {
    pub cdus: u16,
    pub a: u16,
}

/// `ZEROICDU` — zero the ICDU counters (IMU_MODE_SWITCHING_ROUTINES.agc):
/// `CAF ZERO / TS CDUX / TS CDUY / TS CDUZ / TC Q`. All three stores get the
/// same value, so one `cdus` field covers CDUX..CDUZ. `zero_cell` is the live
/// contents of the fixed constant-pool cell `ZERO`.
pub fn zeroicdu(zero_cell: u16) -> ZeroicduOut {
    let a = ca_cell(zero_cell);
    ZeroicduOut { cdus: ts15(a), a }
}

/// Result of [`setncadr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetncadrOut {
    pub nouncadr: u16,
    /// EBANK register cell after `TS EBANK` (15-bit store port onto reg 0o3).
    pub ebank: u16,
    pub nounadd: u16,
    pub a: u16,
}

/// `SETNCADR` — store ECADR, set EBANK, derive E address into NOUNADD
/// (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc):
/// `TS NOUNCADR / TS EBANK / MASK LOW8 / AD OCT1400 / TS NOUNADD / TC Q`.
/// `TS EBANK` stores through the 15-bit port (`wr15`), not a raw 16-bit
/// register write — ragc routes the register-file cell like any cell here.
/// ragc's ts-overflow arms on the *first* TS clamp A and skip `TS EBANK`
/// (EBANK then reads back as its pre-state, 0 in the harness); the
/// [`ts_ovf`] model here assumes EBANK starts clear, as in a fresh machine.
pub fn setncadr(a_in: u16, low8_cell: u16, oct1400_cell: u16) -> SetncadrOut {
    let nouncadr = ts15(a_in);
    let (ebank, a_cur) = match ts_ovf(a_in) {
        Some(v) => (0, v),
        None => (ts_eb(a_in), a_in),
    };
    let a1 = mask15(a_cur, low8_cell);
    let a2 = s16a(a1, ca_cell(oct1400_cell));
    SetncadrOut { nouncadr, ebank, nounadd: ts15(a2), a: a2 }
}

/// Result of [`setebank`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetebankOut {
    pub ebank: u16,
    pub a: u16,
}

/// `SETEBANK` — like [`setncadr`] without the stores of the ECADR itself:
/// `TS EBANK / MASK LOW8 / AD OCT1400 / TC Q` (PINBALL_GAME…agc). The derived
/// E address is left in A. ragc's ts-overflow arm still performs the EBANK
/// store but clamps A and skips the following `MASK`; AD then runs on the
/// clamped A — modeled here per [`ts_ovf`].
pub fn setebank(a_in: u16, low8_cell: u16, oct1400_cell: u16) -> SetebankOut {
    let ebank = ts_eb(a_in);
    let a1 = match ts_ovf(a_in) {
        Some(v) => v, // MASK skipped, A already clamped by the ts arm
        None => mask15(a_in, low8_cell),
    };
    let a2 = s16a(a1, ca_cell(oct1400_cell));
    SetebankOut { ebank, a: a2 }
}

/// Result of [`makecadr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MakecadrOut {
    pub a: u16,
}

/// `MAKECADR` — rebuild the caller's CADR saved by BANKCALL/SWCALL
/// (INTER-BANK_COMMUNICATION.agc): `CAF LOW10 / MASK BUF2 / AD BUF2+1 / TC Q`.
/// Input A is clobbered unconditionally, so it is not an input here.
pub fn makecadr(low10_cell: u16, buf2: u16, buf2_1: u16) -> MakecadrOut {
    let a = ca_cell(low10_cell);
    let a1 = mask15(a, buf2);
    MakecadrOut { a: s16a(a1, ca_cell(buf2_1)) }
}

/// Result of [`noullage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoullageOut {
    pub dapbools: u16,
    pub a: u16,
}

/// `NOULLAGE` — clear the ullage bit in DAPBOOLS
/// (BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc):
/// `CS ULLAGER / MASK DAPBOOLS / TS DAPBOOLS / TC Q`. `ullager_cell` is the
/// fixed-pool bit-constant cell the named bit `ULLAGER` (= BIT6) points at.
pub fn noullage(ullager_cell: u16, dapbools_in: u16) -> NoullageOut {
    let a = cs_cell(ullager_cell);
    let a1 = mask15(a, dapbools_in);
    NoullageOut { dapbools: ts15(a1), a: a1 }
}

/// Result of [`onullage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnullageOut {
    pub dapbools: u16,
    pub a: u16,
}

/// `ONULLAGE` — set the ullage bit in DAPBOOLS
/// (BURN,_BABY,_BURN_--_MASTER_IGNITION_ROUTINE.agc):
/// `CS DAPBOOLS / MASK ULLAGER / ADS DAPBOOLS / TC Q`. `ADS` reads the cell
/// *before* storing the sum (ragc `ads` reads then writes).
pub fn onullage(dapbools_in: u16, ullager_cell: u16) -> OnullageOut {
    let a = cs_cell(dapbools_in);
    let a1 = mask15(a, ullager_cell);
    let a2 = s16a(a1, ca_cell(dapbools_in));
    OnullageOut { dapbools: ts15(a2), a: a2 }
}

/// Result of [`lastchg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastchgOut {
    pub t6furtha: u16,
    pub a: u16,
}

/// `LASTCHG` — negate A into T6FURTHA (Q,R-AXES_RCS_AUTOPILOT.agc):
/// `CS A / AD NEG0 / TS T6FURTHA / TC Q`. `CS A` is the register form
/// (`A := !A` on the raw 16-bit value); `AD NEG0` then adds the fixed-pool
/// -0 cell, which ones-complement end-around carry turns into a sign flip on
/// every pattern *except* A = +0 (ragc `ad`: raw 16-bit add + EAC).
pub fn lastchg(a_in: u16, neg0_cell: u16) -> LastchgOut {
    let a = !a_in;
    let a1 = s16a(a, ca_cell(neg0_cell));
    LastchgOut { t6furtha: ts15(a1), a: a1 }
}

/// Result of [`zaptj`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZaptjOut {
    /// Effective store cell: `(TJU + C(AXISCTR))` via ragc's INDEX
    /// instruction-word add (`s15_add` into the TS word, low 11 bits).
    pub store_cell: u16,
    pub stored: u16,
    pub a: u16,
}

/// Base cell of `TS TJU` inside [`zaptj`] in the LUMINARY131 rope (0o55525).
const ZAPTJ_TS_WORD: u16 = 0o55525;

/// `ZAPTJ` — zero the jet-time counter for the axis selected by AXISCTR
/// (SPS_BACK-UP_RCS_CONTROL.agc): `CA ZERO / INDEX AXISCTR / TS TJU / TC Q`.
/// ragc's INDEX adds C(AXISCTR) to the following instruction word with
/// ones-complement 15-bit add (`utils::s15_add`); the store cell is the low
/// 11 bits of that sum.
pub fn zaptj(zero_cell: u16, axisctr: u16) -> ZaptjOut {
    let a = ca_cell(zero_cell);
    let idx = {
        let mut r = ZAPTJ_TS_WORD as u32 + axisctr as u32;
        if r & 0o100000 != 0 {
            r += 1;
        }
        (r & 0o77777) as u16
    };
    ZaptjOut { store_cell: idx & 0o1777, stored: ts15(a), a }
}

/// Result of [`kilmonon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KilmononOut {
    pub monsave1: u16,
    pub a: u16,
}

/// `KILMONON` — set the kill-monitor bit in MONSAVE1
/// (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc): `CAF BIT15 / TS MONSAVE1 / TC Q`.
pub fn kilmonon(bit15_cell: u16) -> KilmononOut {
    let a = ca_cell(bit15_cell);
    KilmononOut { monsave1: ts15(a), a }
}

/// Result of [`marktype`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarktypeOut {
    /// Q after the routine: INCR Q (ragc register-form increment) iff
    /// `CS FLAGWRD8 / MASK BIT8` leaves A > 0.
    pub q: u16,
    pub a: u16,
}

/// `MARKTYPE` — report whether the mark-in-progress bit (BIT8) is set
/// (AOTMARK.agc): `CS FLAGWRD8 / MASK BIT8 / CCS A / INCR Q / TC Q`.
/// The masked A is always +0 or a positive pattern, so ragc's CCS branches
/// reduce to: A == 0 → skip the INCR (return Q unchanged, A := 0);
/// A > 0 → execute INCR Q (return to caller+1) **and** the positive branch's
/// `A := A - 1` pinch (ragc ccs, cf.rs). ragc's CCS -0 (+3 skip) branch is
/// structurally unreachable here.
pub fn marktype(flagwrd8: u16, bit8_cell: u16, q_in: u16) -> MarktypeOut {
    let a = cs_cell(flagwrd8);
    let a1 = mask15(a, bit8_cell);
    if a1 == 0 {
        return MarktypeOut { q: q_in, a: 0 };
    }
    // ragc `incr` on the Q register.
    let q = match q_in {
        0o77777 => q_in,
        0o177777 => 0o000001,
        v => (v + 1) & 0o177777,
    };
    MarktypeOut { q, a: a1 - 1 }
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
