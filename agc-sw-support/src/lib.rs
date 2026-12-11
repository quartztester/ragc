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
pub fn rd15(w15: u16) -> u16 {
    sign_extend(w15 & 0o77777)
}

/// `write_s16` into a 15-bit word cell: overflow-correct the 16-bit register
/// value and drop it through the 15-bit word port.
#[inline]
pub fn wr15(v16: u16) -> u16 {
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

/// CS k, memory operand (ragc `cs`, se-image port): A := ~se(word).
/// sw-67 finding: the CS operand read is CONTEXT-DEPENDENT in ragc — this
/// se form matches LINUSCHR's era-cell CS; the SETCOARS window-cell pin
/// (0o37400 -> A = 0o140377) matches the raw form `cs_raw` (!word).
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

// ---------------------------------------------------------------------------
// KEYRUPT/UPRUPT + DISPLAY_INTERFACE batch (Luminary 131 pp. 1330-1332 and
// the DISPLAY ROUTINES pages). One fn per PAL label, literal ports against
// ragc's implementations (`instr::{cf,ldst,logic,arith,io}`), which is the
// reference machine. "shared" below means the Comanche 055 transcription of
// the same routine is word-identical (alias symbol names aside); the diff
// was run against `agc-tools-virtualagc/Comanche055/`.
// ---------------------------------------------------------------------------

/// ragc `mask` memory-operand path (`instr::logic::mask`, non-A/Q k):
/// `n := s15(A) & (cell & 0o77777)`; `A := sign_extend(n & 0o77777)`.
/// Differs from [`mask15`] whenever the AND result sets bit 14: ragc
/// re-sign-extends, so bit 15 follows bit 14.
#[inline]
fn mask_mem(a: u16, cell: u16) -> u16 {
    sign_extend(overflow_correction(a) & 0x7FFF & (cell & 0x7FFF))
}

/// ragc INDEX instruction-word add (`cpu::calculate_instr_data`): the
/// indexed k is `(word + C(idx_cell))` ones-complement 15-bit (`s15_add`),
/// then masked by the instruction's own k-field width at the call site.
#[inline]
pub fn s15_idx(word: u16, idx: u16) -> u16 {
    let mut r = word as u32 + idx as u32;
    if r & 0o100000 != 0 {
        r += 1;
    }
    (r & 0o77777) as u16
}

/// ragc `ccs` (`instr::cf::ccs`) on the raw 16-bit A: returns the new A and
/// the number of *following* instructions skipped (PC := own+1+skip, since
/// `step_programmed` pre-advances PC). zero=+1, -0=+3, positive=+0 (A--),
/// negative=+2 (A := (A^0xFFFF)-1).
#[inline]
fn ccs4(a: u16) -> (u16, u8) {
    match a {
        0 => (0, 1),
        0xFFFF => (0, 3),
        1..=0o077777 => (a - 1, 0),
        _ => ((a ^ 0xFFFF) - 1, 2),
    }
}

/// TS k onto a plain 15-bit cell (ragc `ts`): store is `wr15(a)` whatever
/// happens; the overflow arms clamp A and skip the *next* instruction.
/// Returns (new A, stored word, skipped-next).
#[inline]
fn ts_cell(a: u16) -> (u16, u16, bool) {
    let stored = wr15(a);
    match ts_ovf(a) {
        Some(clamped) => (clamped, stored, true),
        None => (a, stored, false),
    }
}

// --- DISPLAY_INTERFACE_ROUTINES.agc (FBANK window row = bank 0o10) ---------

/// Result of [`purrs4`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Purrs4Out {
    pub option1: u16,
    pub playtem1: u16,
    pub a: u16,
}

/// `PURRS4` — stash OPTION1 and the VERB-04/NOUN-06 mask (shared with
/// Comanche 055, word-identical): `TS OPTION1 / CA V04N06 / TS PLAYTEM1 /
/// CA PERF4MSK / TC Q`. Rope: bank 0o10 window @0o2716
/// `[55143,33503,54155,33504,00002]`. Both `TS` overflow arms are modeled
/// (an armed `TS OPTION1` skips `CA V04N06`, so PLAYTEM1 gets the clamp).
pub fn purrs4(a: u16, v04n06: u16, perf4msk: u16) -> Purrs4Out {
    let (a1, option1, skip1) = ts_cell(a);
    let a2 = if skip1 { a1 } else { ca_cell(v04n06) };
    let (a3, playtem1, skip2) = ts_cell(a2);
    let a4 = if skip2 { a3 } else { ca_cell(perf4msk) };
    Purrs4Out {
        option1,
        playtem1,
        a: a4,
    }
}

/// Result of [`skipadd`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkipaddOut {
    /// `TS NVWORD` store cell `(367 + C(COPINDEX)) & 0o1777` (INDEX add).
    pub store_cell: u16,
    pub stored: u16,
    pub a: u16,
}

/// `SKIPADD` — stash PLAYTEM1 at the display-entry slot selected by COPINDEX
/// (shared with Comanche 055, word-identical): `CA PLAYTEM1 / INDEX COPINDEX
/// / TS NVWORD / TCF RELINTQ`. Rope: bank 0o10 window @0o2751
/// `[30155,50164,54367,13232]`; the TCF lands on RELINTQ `[00003,00002]`
/// at 0o3232, so the ROM run ends on `TC Q`.
pub fn skipadd(playtem1: u16, copindex: u16) -> SkipaddOut {
    let a = ca_cell(playtem1);
    let cell = s15_idx(0o54367, copindex) & 0o1777;
    SkipaddOut {
        store_cell: cell,
        stored: ts15(a),
        a,
    }
}

/// Result of [`copypacs`] (also the tail of [`copytogo`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopypacsOut {
    /// `TS GENMASK` store cell `(162 + C(COPINDEX)) & 0o1777` — the INDEX
    /// sits *before* `CAF PRIOOCT`, so this store itself is unindexed only
    /// when C(COPINDEX) is zero; ragc adds idx to each instruction word
    /// individually, and here the word after the indexed CA is un-INDEXed,
    /// giving cell 0o162 exactly.
    pub genmask_cell: u16,
    pub genmask: u16,
    pub tempor2: u16,
    /// EBANK cell 0o3 read-back after `TS EBANK` (bits 8..10 of wr15 only).
    pub eb_cell: u16,
    pub a: u16,
}

/// `COPYPACS` — copy the PACS entry into GENMASK/TEMPOR2/EBANK (Luminary
/// form; Comanche 055 uses `CA` where 131 writes `CAF EBANKSAV`, but the
/// assembled word is the same plain `CA`). Rope: bank 0o10 window @0o2420
/// `[50164,33532,54162,50164,31067,54160,54003,00002]`.
///
/// `prioct_at` / `ebanksav_at` are the live words at the *indexed* cells
/// `s15_idx(0o33532, C(COPINDEX)) & 0o7777` and `s15_idx(0o31067, idx)
/// & 0o7777` (CAF PRIOOCT and CA EBANKSAV each consume the INDEX of the
/// preceding INDEX word; TS words after them are unindexed).
pub fn copypacs(copindex: u16, prioct_at: u16, ebanksav_at: u16) -> CopypacsOut {
    let _ = copindex; // consumed by the caller-side cell computation
    let a = ca_cell(prioct_at);
    let genmask = ts15(a);
    let a2 = ca_cell(ebanksav_at);
    let tempor2 = ts15(a2);
    CopypacsOut {
        genmask_cell: 0o162,
        genmask,
        tempor2,
        eb_cell: ts_eb(a2),
        a: a2,
    }
}

/// Result of [`copytogo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopytogoOut {
    pub mpac2: u16,
    pub body: CopypacsOut,
}

/// `COPYTOGO` — `CA MPAC2SAV / TS MPAC+2` then [`copypacs`] (same rope row,
/// entry 0o2416 `[30165,54156]` + COPYPACS words).
pub fn copytogo(mpac2sav: u16, copindex: u16, prioct_at: u16, ebanksav_at: u16) -> CopytogoOut {
    let a = ca_cell(mpac2sav);
    CopytogoOut {
        mpac2: ts15(a),
        body: copypacs(copindex, prioct_at, ebanksav_at),
    }
}

/// Result of [`xchtoend`] / [`xchnyloc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XchtoendOut {
    pub a: u16,
    pub locctr: u16,
    pub bzmf_taken: bool,
    /// `TS LOC` store cell `(164 + C(LOCCTR)) & 0o1777`; 0 on the BZMF exit
    /// and on the ragc INDEX-overflow arm (see [`xchnyloc`]).
    pub loc_cell: u16,
    pub loc_stored: u16,
    /// Instruction executed for the ragc-decoded `TS LOC` word: 5 = real TS
    /// (store happened), 6 = ragc INDEX-overflow re-decode as AD (no store,
    /// `a` picked up `+ C(07777 & cell)`), 0 = BZMF exit (word never ran).
    pub ts_kind: u8,
    /// Instructions executed up to and including the terminating `TC Q`.
    pub steps: u8,
}

/// `XCHTOEND`/`XCHNYLOC` — park a location constant in LOCCTR, and if
/// positive, relocate it through INDEX into LOC (both shared with Comanche
/// 055, word-identical). Rope: bank 0o10 window; XCHTOEND @0o3223
/// `[34217,56064,000006,63232,56064,50064,54164]`, XCHNYLOC @0o3224 (drops
/// the CAF); the tail is RELINTQ `[00003,00002]` @0o3232 on the BZMF exit.
pub fn xchtoend(endinst: u16, locctr: u16, tsword_cell: u16) -> XchtoendOut {
    let mut o = xchnyloc(ca_cell(endinst), locctr, tsword_cell);
    o.steps += 1; // the CAF ENDINST
    o
}

/// `XCHNYLOC` entry into [`xchtoend`] with A live on entry (word-identical
/// to Comanche 055).
pub fn xchnyloc(a_in: u16, locctr: u16, tsword_cell: u16) -> XchtoendOut {
    // XCH LOCCTR: v := read_s16(cell) (sign-extended), cell := wr15(A).
    let v = rd15(locctr);
    let locctr1 = wr15(a_in);
    // EXTEND BZMF on raw A: not-taken iff 0 < A < 0o100001.
    let taken = !(v != 0 && v < 0x8000);
    if taken {
        // EXT/BZMF -> RELINTQ (RELINT, TC Q) => 5 steps from the XCH.
        return XchtoendOut {
            a: v,
            locctr: locctr1,
            bzmf_taken: true,
            loc_cell: 0,
            loc_stored: 0,
            ts_kind: 0,
            steps: 5,
        };
    }
    let v2 = rd15(locctr1);
    // Second XCH: A := C(LOCCTR) = the CAF'd value; C(LOCCTR) := A before
    // the exchange = the original seed (restored as wr15).
    let locctr2 = wr15(v);
    // ragc applies INDEX by adding idx_val into inst_data BEFORE decode, so
    // a large index shifts the opcode nibble: `TS` (0o54164) + idx stays TS
    // while nibble 5 survives, then re-decodes as `AD (sum & 0o7777)` in
    // nibble 6. Mirror ragc as reference (no store on that arm).
    let sum = 0o54164u16.wrapping_add(locctr2);
    if (sum >> 12) & 7 == 6 {
        let a = v2.wrapping_add(rd15(tsword_cell));
        return XchtoendOut {
            a,
            locctr: locctr2,
            bzmf_taken: false,
            // loc_cell 0 = the A register cell, which equals loc_stored.
            loc_cell: 0,
            loc_stored: a,
            ts_kind: 6,
            steps: 8,
        };
    }
    let cell = sum & 0o1777;
    // se() outputs never arm the ts overflow clamps, so no skip arm here.
    // XCH, EXT, BZMF, XCH, INDEX, TS, then RELINTQ (RELINT, TC Q) => 8.
    XchtoendOut {
        a: v2,
        locctr: locctr2,
        bzmf_taken: false,
        loc_cell: cell,
        loc_stored: wr15(v2),
        ts_kind: 5,
        steps: 8,
    }
}

/// Result of [`witchone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WitchoneOut {
    pub a: u16,
    pub l: u16,
    /// Channel 0o11 (DSALMOUT) after the WAND write-back.
    pub ch11: u16,
    /// `XCH CADRSTOR` cell `(57041 + C(L)) & 0o1777` and stored word.
    pub xch_cell: u16,
    pub xch_stored: u16,
}

/// `WITCHONE` — guard the NVBUSY alarm-out bit before a display store
/// (shared with Comanche 055, word-identical): `CS BIT5 / EXT / WAND
/// DSALMOUT / CA FLAGWRD4 / MASK NVBUSMSK / CCS A / CAF ONE / TS L / CAF
/// ZERO / INDEX L / XCH CADRSTOR / INHINT / TC Q`. Rope: bank 0o10 window
/// @0o3206 `[44747,000006,003011,30100,73517,10000,34753,54001,34755,50001,57041,000004,000002]`.
/// All four ragc CCS arms are reachable: the MASK result can be +0, a
/// positive pattern, a negative pattern (bit 14 survives `mask_mem`'s
/// re-sign-extend), or -0 (cell pattern 0o77777 AND -0).
#[allow(clippy::too_many_arguments)]
pub fn witchone(
    bit5_cell: u16,
    ch11_in: u16,
    flagwrd4: u16,
    nvbusmsk: u16,
    one_cell: u16,
    zero_cell: u16,
    l_in: u16,
    cadrstor: u16,
) -> WitchoneOut {
    let mut a = cs_cell(bit5_cell);
    // EXTEND WAND ch11: n := s15(A) & (io & 0x7FFF); A := se(n); io := n.
    let n = (overflow_correction(a) & 0x7FFF) & (ch11_in & 0x7FFF);
    let ch11 = n & 0x7FFF; // A := se(n), but `CA FLAGWRD4` clobbers it next

    a = ca_cell(flagwrd4);
    a = mask_mem(a, nvbusmsk);
    let (a2, skip) = ccs4(a);
    a = a2;
    let mut l = l_in;
    if skip == 0 {
        a = ca_cell(one_cell);
    }
    if skip < 2 {
        l = wr15(a); // TS L (cell 0o1, write_s16 register path)
    }
    if skip < 3 {
        a = ca_cell(zero_cell);
    }
    let cell = s15_idx(0o57041, l) & 0o1777;
    let stored = wr15(a);
    WitchoneOut {
        a: rd15(cadrstor),
        l,
        ch11,
        xch_cell: cell,
        xch_stored: stored,
    }
}

/// Result of [`blanket`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlanketOut {
    pub mpac6: u16,
    /// `ADS PLAYTEM4` cell `(26160 + C(OUTHERE)) & 0o1777`.
    pub store_cell: u16,
    pub stored: u16,
    pub a: u16,
}

/// `BLANKET` — mask the alarm bits out of the display accumulator and sum
/// back at the OUTHERE-selected slot (word-identical to Comanche 055):
/// `TS MPAC+6 / CS PLAYTEM4 / MASK MPAC+6 / INDEX MPAC+5 / ADS PLAYTEM4 /
/// TC Q`. Rope: fixed bank 2 @0o5464 `[54162,40160,70162,50161,26160,00002]`.
/// `ads_at_idx` is the live word at the indexed store cell.
pub fn blanket(a_in: u16, playtem4: u16, out_here: u16, ads_at_idx: u16) -> BlanketOut {
    let (a1, mpac6, skip) = ts_cell(a_in);
    // CS skipped iff the TS armed; the MASK operand is the cell just stored.
    let a2 = if skip { a1 } else { cs_cell(playtem4) };
    let a3 = mask_mem(a2, mpac6);
    let cell = s15_idx(0o26160, out_here) & 0o1777;
    let a4 = s16a(a3, rd15(ads_at_idx));
    BlanketOut {
        mpac6,
        store_cell: cell,
        stored: wr15(a4),
        a: a4,
    }
}

/// Result of [`clearmrk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearmrkOut {
    pub extvbact: u16,
    pub flagwrd4: u16,
    pub a: u16,
}

/// `CLEARMRK` — clear the external V/B activity state (Comanche 055 names
/// the CS operand BIT1 where 131 uses the XDSPBIT alias; same pool cell):
/// `CAF ZERO / TS EXTVBACT / INHINT / CS XDSPBIT / MASK FLAGWRD4 / TS
/// FLAGWRD4 / RELINT / TC Q`. Rope: fixed bank 2 @0o5474
/// `[34755,55043,000004,44753,70100,54100,000003,000002]`.
pub fn clearmrk(zero_cell: u16, xdspbit: u16, flagwrd4: u16) -> ClearmrkOut {
    let a0 = ca_cell(zero_cell);
    let extvbact = ts15(a0); // EXTVBACT cell 0o43; pool ZERO never arms TS
    let a1 = mask_mem(cs_cell(xdspbit), flagwrd4);
    ClearmrkOut {
        extvbact,
        flagwrd4: ts15(a1),
        a: a1,
    }
}

// --- KEYRUPT, UPRUPT (FBANK window row = bank 4) ---------------------------

/// Result of [`keycom`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeycomOut {
    pub ruptreg4: u16,
    pub flagwrd5: u16,
    pub a: u16,
}

/// `KEYCOM` — record the keystroke RUPT and set the DSKY flag bit (Comanche
/// 055 says BIT15 where 131 uses the DSKYFBIT alias, same pool cell):
/// `TS RUPTREG4 / CS FLAGWRD5 / MASK DSKYFBIT / ADS FLAGWRD5` (falls into
/// ACCEPTUP; the port covers the four KEYCOM instructions, `steps` = 4).
/// Rope: bank 4 window @0o3262 `[54073,40101,74735,26101]`.
pub fn keycom(a_in: u16, flagwrd5: u16, dskyfbit: u16) -> KeycomOut {
    let (a1, ruptreg4, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { cs_cell(flagwrd5) };
    let a3 = mask_mem(a2, dskyfbit);
    let sum = s16a(a3, rd15(flagwrd5));
    KeycomOut {
        ruptreg4,
        flagwrd5: wr15(sum),
        a: sum,
    }
}

/// Result of [`tmfail2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tmfail2Out {
    pub flagwrd7: u16,
    pub a: u16,
}

/// `TMFAIL2` — set UPLOCKFL to lock out further uplink (Comanche 055 names
/// the MASK operand BIT4, same cell): `CS FLAGWRD7 / MASK UPLOCBIT / ADS
/// FLAGWRD7 / TC RESUME`. Rope: bank 4 window @0o3344
/// `[40103,74750,26103,005270]`; the ROM harness stops with PC = 0o5270
/// after the TC (RESUME itself consumes seeded RUPT shadow state).
pub fn tmfail2(flagwrd7: u16, uplocbit: u16) -> Tmfail2Out {
    let a = mask_mem(cs_cell(flagwrd7), uplocbit);
    let sum = s16a(a, rd15(flagwrd7));
    Tmfail2Out {
        flagwrd7: wr15(sum),
        a: sum,
    }
}

/// Result of [`cluplock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CluplockOut {
    pub flagwrd7: u16,
    pub a: u16,
}

/// `CLUPLOCK` — clear UPLOCKFL (Comanche 055 names the alias BIT4):
/// `CS UPLOCBIT / MASK FLAGWRD7 / TS FLAGWRD7 / TC ACCEPTUP`. Rope: bank 4
/// window @0o3340 `[44750,70103,54103,003266]`; harness stops at PC =
/// 0o3266 (ACCEPTUP's NOVAC leg is a deferred routine).
pub fn cluplock(uplocbit: u16, flagwrd7: u16) -> CluplockOut {
    let a = mask_mem(cs_cell(uplocbit), flagwrd7);
    CluplockOut {
        flagwrd7: wr15(a),
        a,
    }
}

/// Result of [`upok`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpokOut {
    pub a: u16,
    pub flagwrd7: u16,
    /// PC after the last executed instruction (RESUME/ACCEPTUP legs stop
    /// before their next instruction executes).
    pub pc: u16,
    pub steps: u8,
}

/// `UPOK` — accept an uplink word unless it is ERROR RESET or UPLOCKFL is
/// set (routine identical in Comanche 055): `CS ELRCODE / AD KEYTEMP1 /
/// EXTEND / BZF CLUPLOCK / CAF UPLOCBIT / MASK FLAGWRD7 / CCS A / TC RESUME
/// / TC ACCEPTUP`. Rope: bank 4 window @0o3327
/// `[43356,60073,000006,13340,34750,70103,10000,005270,003266]`.
/// Legs: BZF-taken (code == ELRCODE) and CCS-zero run CLUPLOCK then stop
/// after ACCEPTUP's `CAF CHRPRIO` (PC 0o3267, NOVAC deferred); CCS-positive
/// stops after `TC RESUME` (PC 0o5270). CCS-negative and -0 are
/// structurally unreachable: the MASK result is 0 or the UPLOCBIT pattern
/// (bit 4 positive), never negative.
pub fn upok(
    elrcode_cell: u16,
    keytemp1: u16,
    flagwrd7: u16,
    uplocbit: u16,
    chrprio: u16,
) -> UpokOut {
    let a = s16a(cs_cell(elrcode_cell), rd15(keytemp1));
    let clup = || {
        let a2 = mask_mem(cs_cell(uplocbit), flagwrd7);
        UpokOut {
            a: ca_cell(chrprio),
            flagwrd7: wr15(a2),
            pc: 0o3267,
            steps: 9,
        }
    };
    if a == 0 || a == 0xFFFF {
        return clup(); // EXTEND BZF -> CLUPLOCK
    }
    let a1 = mask_mem(ca_cell(uplocbit), flagwrd7);
    let (a2, skip) = ccs4(a1);
    match skip {
        0 => UpokOut {
            a: a2,
            flagwrd7,
            pc: 0o5270,
            steps: 8,
        },
        1 => clup(), // zero: TC ACCEPTUP
        _ => UpokOut {
            a: a2,
            flagwrd7,
            pc: u16::MAX, // unreachable sentinel (negative/-0 masked A)
            steps: 0,
        },
    }
}

/// Result of [`uptest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UptestOut {
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `UPTEST` — redundancy check helper: `AD KEYTEMP1 / CCS A / TC TMFAIL2 /
/// (HI10 OCT 77740) / TC TMFAIL2 / TC Q`. Identical in Comanche 055. Rope:
/// bank 4 window @0o3350 `[60073,10000,003344,077740,003344,000002]`.
/// ragc CCS arms from the CCS word @0o3351 (PC pre-advanced to own+1):
/// positive -> `TC TMFAIL2` @3352 (3 steps, PC 0o3344); zero -> skips to
/// @3353, which is the HI10 *data word*: ragc executes it as `MASK 0o77740`
/// (slot 7, plain decode), then `TC TMFAIL2` @3354 (4 steps); negative ->
/// skips to @3354 (3 steps); -0 -> skips to `TC Q` @3355 (3 steps, return).
pub fn uptest(a_in: u16, keytemp1: u16, hi10_cell: u16) -> UptestOut {
    let a1 = s16a(a_in, rd15(keytemp1));
    let (a2, skip) = ccs4(a1);
    match skip {
        0 => UptestOut {
            a: a2,
            pc: 0o3344,
            steps: 3,
        },
        1 => UptestOut {
            a: mask_mem(a2, hi10_cell),
            pc: 0o3344,
            steps: 4,
        },
        2 => UptestOut {
            a: a2,
            pc: 0o3344,
            steps: 3,
        },
        _ => UptestOut {
            a: a2,
            pc: 0o2,
            steps: 3,
        },
    }
}

/// Result of [`keyrupt1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyrupt1Out {
    pub bankrupt: u16,
    pub qrupt: u16,
    pub samptime: u16,
    pub samptime_1: u16,
    pub q: u16,
    pub l: u16,
    pub a: u16,
    pub steps: u8,
    /// PC after the last executed instruction (0o3262 = KEYCOM entry).
    pub pc: u16,
}

/// `KEYRUPT1` — DSKY keystroke RUPT prologue (Comanche 055 differs only in
/// the DSKYFBIT/BIT15 alias downstream): `TS BANKRUPT / XCH Q / TS QRUPT /
/// TC LODSAMPT / CAF LOW5 / EXTEND / RAND MNKEYIN`, falling into KEYCOM.
/// Rope: bank 4 window @0o3253 `[54016,56002,54012,004400,34346,000006,2015]`.
/// The head reuses the [`lodsampt`] port; ragc's `tc(Q)` quirk leaves
/// Q = 0o4404: ragc `tc` writes the executing instruction's own PC+1 into
/// Q, so LODSAMPT's own `TC Q` @0o4403 overwrites the 0o3257 return cell with
/// 0o4404. ragc
/// `ts` arms: an armed `TS BANKRUPT` skips the XCH (Q untouched); an armed
/// `TS QRUPT` skips only the `TC LODSAMPT` call — `CAF LOW5 / EXTEND /
/// RAND` still run. L output = L register after the routine; with no
/// LODSAMPT call L is whatever the caller left (the vectors seed 0).
#[allow(clippy::too_many_arguments)]
pub fn keyrupt1(
    a: u16,
    q: u16,
    a_bankrupt: u16,
    a_qrupt: u16,
    samptime: u16,
    samptime_1: u16,
    time2: u16,
    time1: u16,
    low5_cell: u16,
    mnkeyin: u16,
) -> Keyrupt1Out {
    let _ = (a_bankrupt, a_qrupt); // cells are clobbered; live values unused
    let (a1, bankrupt, skip1) = ts_cell(a);
    // XCH Q: A := raw C(Q), Q := overflow-corrected A (register write).
    let (q1, a2) = if skip1 { (q, a1) } else { (overflow_correction(a1), q) };
    let (a3, qrupt, skip3) = ts_cell(a2);
    let head = 3 - skip1 as u8;
    let ac = ca_cell(low5_cell);
    if skip3 {
        // `TC LODSAMPT` skipped: CAF LOW5 / EXTEND / RAND still run and the
        // routine falls into KEYCOM. ragc never leaves this path.
        // A := se(s15(C(LOW5)) & (io & 0x7FFF)).
        // ragc rand (k != 2): A := write_s15(A, n & 0o7777) = se of the mask.
        let a_r = sign_extend((overflow_correction(ac) & (mnkeyin & 0x7FFF)) & 0o7777);
        let _ = a3;
        return Keyrupt1Out {
            bankrupt,
            qrupt,
            samptime,
            samptime_1,
            q: q1,
            l: 0,
            a: a_r,
            steps: head + 3,
            pc: 0o3262,
        };
    }
    // Called leg: `TC LODSAMPT` -> fixed 0o4400, and LODSAMPT's own `TC Q`
    // parks ragc at PC = 2 (its `tc(Q)` quirk overwrites Q with 0o4404).
    // The CAF LOW5 / RAND tail is NOT ROM-reachable in ragc; the port models
    // state at the park point.
    let lo = lodsampt(time2, time1, samptime, samptime_1);
    let _ = (ac, mnkeyin, a3);
    Keyrupt1Out {
        bankrupt,
        qrupt,
        samptime: lo.samptime,
        samptime_1: lo.samptime_1,
        q: 0o4404,
        l: lo.l,
        a: lo.a,
        steps: head + 5,
        pc: 0o0002,
    }
}

/// Result of [`uprupt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpruptOut {
    pub bankrupt: u16,
    pub qrupt: u16,
    pub samptime: u16,
    pub samptime_1: u16,
    pub q: u16,
    pub l: u16,
    pub inlink: u16,
    pub keytemp1: u16,
    pub ch11: u16,
    pub a: u16,
    pub steps: u8,
    /// PC after the last executed instruction (0o3310 = UPRPT1 entry).
    pub pc: u16,
}

/// `UPRUPT` — uplink data RUPT (identical to Comanche 055): the same head
/// as [`keyrupt1`] (`TS BANKRUPT / XCH Q / TS QRUPT / TC LODSAMPT`), then
/// `CAF ZERO / XCH INLINK / TS KEYTEMP1 / CAF BIT3 / EXTEND / WOR
/// DSALMOUT`, falling into UPRPT1 (redundancy check, deferred; its first
/// word is `CAF LOW5` @0o3310). Rope: bank 4 window @0o3276
/// `[54016,56002,54012,004400 | 34755,56045,54073,34751,000006,005011]`.
/// INLINK (special cell 0o45) reads raw and stores `value & 0o7777` in ragc.
#[allow(clippy::too_many_arguments)]
pub fn uprupt(
    a: u16,
    q: u16,
    samptime: u16,
    samptime_1: u16,
    time2: u16,
    time1: u16,
    zero_cell: u16,
    inlink: u16,
    bit3_cell: u16,
    ch11_in: u16,
) -> UpruptOut {
    let (a1, bankrupt, skip1) = ts_cell(a);
    let (q1, a2) = if skip1 { (q, a1) } else { (overflow_correction(a1), q) };
    let (_, qrupt, skip3) = ts_cell(a2);
    let head = 3 - skip1 as u8;
    if !skip3 {
        // Called leg: LODSAMPT's `TC Q` parks ragc at PC = 2; the CAF ZERO /
        // XCH INLINK / WOR tail is not ROM-reachable. Model the park point.
        let lo = lodsampt(time2, time1, samptime, samptime_1);
        let _ = (zero_cell, inlink, bit3_cell, ch11_in);
        return UpruptOut {
            bankrupt,
            qrupt,
            samptime: lo.samptime,
            samptime_1: lo.samptime_1,
            q: 0o4404,
            l: lo.l,
            inlink,
            keytemp1: 0,
            ch11: ch11_in,
            a: lo.a,
            steps: head + 5,
            pc: 0o0002,
        };
    }
    // `TC LODSAMPT` skipped: the tail runs in full.
    let mut steps = head;
    // CAF ZERO / XCH INLINK / TS KEYTEMP1 / (CAF BIT3 unless armed) / EXT / WOR.
    steps += 3;
    let inlink_st = wr15(ca_cell(zero_cell));
    let (a4, keytemp1, skipk) = ts_cell(rd15(inlink));
    if !skipk {
        steps += 1;
    }
    let aw = if skipk { a4 } else { ca_cell(bit3_cell) };
    steps += 2;
    // EXTEND WOR ch 0o11: n := s15(A) | (io & 0x7FFF); A := se(n); io := n.
    let n = (overflow_correction(aw) & 0x7FFF) | (ch11_in & 0x7FFF);
    UpruptOut {
        bankrupt,
        qrupt,
        samptime,
        samptime_1,
        q: q1,
        l: 0,
        inlink: inlink_st,
        keytemp1,
        ch11: n & 0x7FFF,
        a: sign_extend(n),
        steps,
        pc: 0o3310,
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

// ---------------------------------------------------------------------------
// SINGLE_PRECISION_SUBROUTINES.agc (Luminary 131 p. 1096): shared single
// precision sine/cosine chain `SPCOS -> SPSIN -> SPT -> POLLEY -> ARG90`.
//
// ragc-parked semantics (ROM is the oracle): ragc's `tc(Q)` parks the
// machine at cell 0o2 (Z := 2, Q := return PC), so a `TC Q` return from
// POLLEY never resumes the caller — every differential test compares state
// at the first `TC Q`. The continuation past that park is ported and
// ROM-diffed through mid-routine entries (SPT tail leg @0o5041, ARG90
// @0o5067).
//
// Cells (word-signature scan of ragc LUMINARY131, fixed bank 2):
//   SPCOS @0o5032, SPSIN @0o5033, SPT @0o5036, tail leg @0o5041,
//   POLLEY @0o5051, ARG90 @0o5067; TEMK = 0o1075, SQ = 0o1076. Pool cells
//   HALF = 0o4736, LIMITS (=NEG1/2) = 0o4734, C5/2 = 0o5005, C3/2 = 0o7742,
//   C1/2 = 0o7722. `DOUBLE` assembles to `AD 0` (A := A + A), `COM` to
//   `CS 0`, and `DDOUBL` to one word 0o20001 = ragc `DAS 1`: the operand
//   bias (kaddr_ram - 1) lands its double add on cells (0, 1) = (A, L), so
//   the net effect doubles the (A, L) pair — ragc's interim clamp/L-zero
//   writes are overwritten by the trailing write_s16 pair, mirrored as dead.
//
// Input note: POLLEY never reads the live L or SQ cells (each MP overwrites
// L, `TS SQ` writes SQ before `MP SQ` reads it), so they are outputs only.
// ---------------------------------------------------------------------------

/// ragc `mp` + `write_dp` (EXTEND-prefixed multiply): 14-bit-truncated
/// sign-magnitude product with ragc's zero-result special arms, split back
/// into (A, L) by `write_dp` (`A := se(upper15)`, `L := lower | signbit`).
fn mp_pair(a: u16, k_word: u16) -> (u16, u16) {
    let a15 = overflow_correction(a) & 0x7FFF; // read_s15(REG_A)
    let a_sign = a15 & 0o40000;
    let a_mag = if a_sign != 0 { (!a15) & 0o37777 } else { a15 & 0o37777 };
    let k15 = k_word & 0x7FFF; // read_s15(cell)
    let k_sign = k15 & 0o40000;
    let k_mag = if k_sign != 0 { (!k15) & 0o37777 } else { k15 & 0o37777 };

    let mut res = (a_mag as u32 * k_mag as u32) & 0o1777777777;
    if k_sign != a_sign {
        match res {
            0 | 0o1777777777 => {
                // ragc's check keeps `== 0o77777` although both magnitudes
                // are 14-bit truncated, so only the a_mag == 0 leg can fire.
                if (a_mag == 0 || a_mag == 0o77777) && (k_mag != 0 && k_mag != 0o77777) {
                    res = 0o3777777777;
                } else {
                    res = 0;
                }
            }
            _ => res = (!res) & 0o3777777777,
        }
    }
    // write_dp(REG_A, res): upper = (res >> 14) & 0o77777,
    // lower = (res & 0o37777) | (upper & 0o40000); REG_A via write_s15 is
    // sign-extended, REG_L via write_s15 keeps the stored 15-bit word.
    let upper = ((res >> 14) & 0o77777) as u16;
    let lower = (res as u16 & 0o37777) | (upper & 0o40000);
    (rd15(upper), lower & 0o77777)
}

/// ragc `DAS 1` (DDOUBL): operand bias `k := kaddr_ram - 1` lands on cells
/// (0, 1) = (A, L): res = (A,L) + (A,L) as a sign-magnitude double with the
/// ragc carry-correction arms, then A := raw 16-bit upper, L := oc(lower).
fn das_doubl(a: u16, l: u16) -> (u16, u16) {
    let res_upper = s16a(a, a);
    let mut res_lower = s16a(rd15(l), rd15(l));
    let mut upper = res_upper;
    match res_lower & 0o140000 {
        0o040000 => {
            upper = s16a(upper, 0o000001);
            res_lower = overflow_correction(res_lower);
        }
        0o100000 => {
            upper = s16a(upper, 0o177776);
            res_lower = overflow_correction(res_lower);
        }
        _ => {}
    }
    // write_s16(REG_A, upper) / write_s16(REG_L, lower) overwrite the
    // interim clamp/L-zero writes (k = 0 hits the A and L cells directly).
    (upper, overflow_correction(res_lower) & 0o77777)
}

/// Result of [`polley`] (also the parked-state shape of [`spsin`], [`spcos`]
/// and [`spt`], which all stop on POLLEY's `TC Q`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolleyOut {
    pub a: u16,
    pub l: u16,
    /// C(TEMK) after the final `TS TEMK` store.
    pub temk: u16,
    /// C(SQ) after the `TS SQ` store.
    pub sq: u16,
    /// Instructions executed up to and including the terminating `TC Q`.
    pub steps: u8,
}

/// `POLLEY` — single precision sin polynomial `2u(C1/2 + u^2(C3/2 + u^2 C5/2))`
/// evaluated on `u := C(TEMK)`, result `DDOUBL`ed into TEMK
/// (`EXTEND MP TEMK / TS SQ / EXTEND MP C5/2 / AD C3/2 / EXTEND MP SQ /
/// AD C1/2 / EXTEND MP TEMK / DDOUBL / TS TEMK / TC Q`).
///
/// ragc ceiling (mirrored, not modeled — differential matrix stays clear):
/// a final `TS TEMK` on an accumulator in ragc's ts-overflow bands clamps A
/// and skips `TC Q`, falling through to ARG90 @0o5067. `TS` after each MP
/// stores `se(upper15)` and can never arm the bands.
pub fn polley(a: u16, temk: u16, c5_2: u16, c3_2: u16, c1_2: u16) -> PolleyOut {
    let (a1, _) = mp_pair(a, temk);
    let sq1 = wr15(a1);
    let (a2, _) = mp_pair(a1, c5_2);
    let a3 = s16a(a2, rd15(c3_2));
    let (a4, _) = mp_pair(a3, sq1);
    let a5 = s16a(a4, rd15(c1_2));
    let (a6, l6) = mp_pair(a5, temk);
    let (a7, l7) = das_doubl(a6, l6);
    PolleyOut { a: a7, l: l7, sq: sq1, temk: wr15(a7), steps: 14 }
}

//// Erasable scratch cells (RAM-visible raw index, no EBANK needed).
pub const TEMK_CELL: usize = 0o1075;
/// SQ double-precision scratch cell.
pub const SQ_CELL: usize = 0o1076;
/// L register cell (used to carry the live L through legs that never touch it).
pub const REG_L_CELL: usize = 0o0001;
/// Fixed-bank-2 pool cells used by the singles chain.
pub const HALF_CELL: usize = 0o4736;
pub const LIMITS_CELL: usize = 0o4734;
pub const C52_CELL: usize = 0o5005;
pub const C32_CELL: usize = 0o7742;
pub const C12_CELL: usize = 0o7722;

/// Result of [`arg90`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arg90Out {
    pub a: u16,
    /// Re-decoded operand cell the `INDEX A` sum aims at (`& 0o7777`).
    pub look_cell: u16,
    /// ragc-decoded opcode nibble of `s15_idx(0o44734, A)`; 4 = CS arm.
    pub kind: u8,
    pub steps: u8,
}

/// `ARG90` @0o5067 — `INDEX A / CS LIMITS / TC Q`. ragc adds the INDEX
/// offset into inst_data *before* decode, so `CS 4734` re-decodes by the raw
/// A word: nibble stays 4 (CS of cell `4734 + A`) only while the sum stays
/// in range. Two-phase use: call once to learn `look_cell`, read that cell,
/// call again with the live word. Matrix ceiling: nibbles != 4 run other
/// ragc ops (unmodeled); differential seeds stay in the CS band.
pub fn arg90(a: u16, look_val: u16) -> Arg90Out {
    let inst1 = s15_idx(0o44734, a); // INDEX A: idx = raw C(0) = A
    let kind = ((inst1 >> 12) & 7) as u8;
    let look_cell = inst1 & 0o7777;
    let a = if kind == 4 { !rd15(look_val) & 0xFFFF } else { a };
    Arg90Out { a, look_cell, kind, steps: 3 }
}

// Full-chain outcome of [`spsin`], [`spcos`], [`spt`] and [`spt_tail`] —
/// the live state where ragc parks (first `TC Q` executed: POLLEY's or, on a
/// final-`TS` overflow leg, ARG90's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SptOut {
    pub a: u16,
    pub l: u16,
    pub temk: u16,
    pub sq: u16,
    /// Instructions executed through the parked `TC Q` inclusive.
    pub steps: u8,
    /// Q cell after parking: 0o5067 (POLLEY `TC Q`) or 0o5072 (ARG90 leg).
    pub park: u16,
    /// True when SPSIN/SPCOS's head `TS TEMK` armed ragc's ts-overflow skip
    /// (`TCF SPT` skipped; the fall-through `CS TEMK` complemented the
    /// just-stored word, whose clamped A was clobbered before it mattered).
    pub head_skipped: bool,
    /// Re-decoded operand cell of the tail leg's `INDEX TEMK`-ed word
    /// (0 for legs that never reach the tail).
    pub ad_cell: u16,
    /// ragc-decoded opcode nibble of that re-decode (4 CS / 6 AD / 7 MASK).
    pub ad_kind: u8,
    /// True when the tail `AD`/`CS`/`MASK` word re-decoded to a nibble the
    /// port does not model (ragc's INDEX re-decode into CA/INDEX/jump/
    /// octal-0..3 space). `a`..`sq` are then meaningless; tests assert
    /// `false` for every matrix seed. Ceiling: modeling those arms would
    /// make this port an instruction interpreter.
    pub unmodeled: bool,
}

/// Shared SPT body from `AD 0` (`DOUBLE`): `AD 0 / TS TEMK / TCF POLLEY`,
/// following ragc through every downstream leg.
fn spt_run(a_entry: u16, head_steps: u8, head_skipped: bool, cell: &dyn Fn(usize) -> u16) -> SptOut {
    let mut steps = head_steps;
    let ad = s16a(a_entry, a_entry); // DOUBLE = AD 0 on the raw A
    steps += 1;
    let u = wr15(ad);
    if let Some(cl) = ts_ovf(ad) {
        // `TS` clamps and skips `TCF POLLEY` — fall straight into the tail.
        steps += 1;
        return tail_run(cl, u, steps, head_skipped, cell);
    }
    steps += 2; // TS + TCF POLLEY
    polley_run(ad, u, steps, head_skipped, cell)
}

/// Tail leg @0o5041 (`XCH TEMK / INDEX TEMK / AD' LIMITS / COM / AD TEMK /
/// TS TEMK / TCF POLLEY`) entered with the raw A about to be exchanged and
/// C(TEMK) as the TS/XCH left it. `idx` post-XCH is `wr15(a)`; ragc's fetch
/// pipeline preloads `ir = read(word+1)`, so the AD word @0o5043 is the one
/// the armed INDEX re-decodes (measured against the ROM).
fn tail_run(a_xch: u16, temk: u16, mut steps: u8, head_skipped: bool, cell: &dyn Fn(usize) -> u16) -> SptOut {
    let mut out = SptOut {
        a: 0, l: 0, temk: 0, sq: 0, steps: 0, park: 0, head_skipped,
        ad_cell: 0, ad_kind: 0, unmodeled: false,
    };
    let xch_a = rd15(temk);
    let idx = wr15(a_xch); // C(TEMK) after XCH
    steps += 1; // XCH
    let inst = s15_idx(0o64734, idx);
    out.ad_kind = ((inst >> 12) & 7) as u8;
    out.ad_cell = inst & 0o7777;
    steps += 2; // INDEX + the re-decoded word
    let look = cell(out.ad_cell as usize);
    let a2 = match out.ad_kind {
        4 => !rd15(look) & 0xFFFF,
        // ragc mask (non-register K): A := se(oc(A) & (cell & 0x7FFF)).
        7 => rd15(overflow_correction(xch_a) & 0x7FFF & (look & 0x7FFF)),
        6 => s16a(xch_a, rd15(look)),
        _ => {
            out.unmodeled = true;
            out.a = a_xch;
            out.steps = steps;
            return out;
        }
    };
    let a3 = !a2 & 0xFFFF; // COM = CS 0 on the raw A
    steps += 1;
    let a4 = s16a(a3, rd15(idx)); // AD TEMK (cell holds wr15(a_xch))
    steps += 1;
    let u = wr15(a4);
    if let Some(cl) = ts_ovf(a4) {
        // `TS` clamps and skips `TCF POLLEY`; then TCF ARG90 + INDEX/CS/TC Q.
        steps += 5;
        let (a, l) = arg90_leg(cl, cell(REG_L_CELL), cell);
        out.a = a;
        out.l = l;
        out.temk = u;
        out.sq = cell(SQ_CELL);
        out.steps = steps;
        out.park = 0o5072;
        return out;
    }
    steps += 2; // TS + TCF POLLEY
    polley_run(a4, u, steps, head_skipped, cell)
}

/// POLLEY + parked-`TC Q` OR the final-`TS` overflow leg
/// (`TS` clamps, skips `TC Q`, INDEX/CS/TC park at ARG90).
fn polley_run(a: u16, u: u16, mut steps: u8, head_skipped: bool, cell: &dyn Fn(usize) -> u16) -> SptOut {
    let p = polley(a, u, cell(C52_CELL), cell(C32_CELL), cell(C12_CELL));
    let (a, l, temk, park, add) = match ts_ovf(p.a) {
        Some(cl) => {
            let (a, l) = arg90_leg(cl, p.l, cell);
            (a, l, p.temk, 0o5072u16, 13u8 + 3) // TS + INDEX/CS/TC Q (skipped TC Q never runs)
        }
        None => (p.a, p.l, p.temk, 0o5067u16, p.steps),
    };
    steps += add;
    SptOut { a, l, temk, sq: p.sq, steps, park, head_skipped, ad_cell: 0, ad_kind: 0, unmodeled: false }
}

/// ARG90 continuation (`INDEX A / CS <pool> / TC Q`) for the clamp values
/// ragc's `ts` arms produce (1 -> CS 0o4735, -2 -> CS 0o4732; both re-decode
/// into the CS band, so the leg is total for clamp inputs).
fn arg90_leg(clamped: u16, l: u16, cell: &dyn Fn(usize) -> u16) -> (u16, u16) {
    let inst = s15_idx(0o44734, clamped);
    let look = cell((inst & 0o7777) as usize);
    (!rd15(look) & 0xFFFF, l)
}

/// `SPSIN` — `TS TEMK / TCF SPT / +SPT body`, ragc ts-overflow head skip
/// included. `cell(k)` must return the live 15-bit C(k) (0 for RAM cells).
pub fn spsin(a: u16, cell: &dyn Fn(usize) -> u16) -> SptOut {
    let (a0, skipped) = match ts_ovf(a) {
        Some(_) => (!rd15(wr15(a)) & 0xFFFF, true), // skip TCF; CS TEMK runs
        None => (a, false),
    };
    spt_run(a0, 2, skipped, cell)
}

/// `SPCOS` — `AD HALF` ahead of [`spsin`] (`HALF` = pool BIT14 cell 0o4736).
pub fn spcos(a: u16, cell: &dyn Fn(usize) -> u16) -> SptOut {
    let x = s16a(a, rd15(cell(HALF_CELL)));
    let (a0, skipped) = match ts_ovf(x) {
        Some(_) => (!rd15(wr15(x)) & 0xFFFF, true),
        None => (x, false),
    };
    spt_run(a0, 3, skipped, cell) // 1 (AD HALF) + head 2
}

/// `SPT` @0o5036 — shared body entry (label rides the `DOUBLE` pseudo-op,
/// so the ledger's routine-entry count does not include it).
pub fn spt(a: u16, cell: &dyn Fn(usize) -> u16) -> SptOut {
    spt_run(a, 0, false, cell)
}

/// SPT tail leg @0o5041 — the unlabeled segment between the two
/// `TCF POLLEY` calls, ROM-diffed via a mid-routine entry.
pub fn spt_tail(a: u16, cell: &dyn Fn(usize) -> u16) -> SptOut {
    tail_run(a, cell(TEMK_CELL), 0, false, cell)
}

// --- DISPLAY_INTERFACE_ROUTINES.agc, second wave (bank 0o10 window) --------
// All sections below were comment/whitespace-stripped diffed against
// Comanche055/DISPLAY_INTERFACE_ROUTINES.agc: word-identical (ledger
// marks them "shared, verbatim"). Landing-PC convention: the port models
// through the last instruction of the label's own section (or the leg TCF/
// TC it takes); legs that jump into *other* labels assert the landing PC
// without executing the target.

/// Result of [`endout`] (also carries the OKTOENT/TERMATE/PROCEED chains).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndoutOut {
    /// word stored into OUTHERE by the entry `TS`.
    pub outhere: u16,
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `ENDOUT` @0o3313 — shared with Comanche055, word-identical.
/// Rope (bank 0o10 window): `[54161,30100,74101,10000,13322,13430,13414]`.
/// `TS OUTHERE / CA FLAGWRD4 / MASK OCT60000 / CCS A /
///  TCF TIMECHEK / TCF NORMRET / TCF MARKRET`.
/// Both `TS` overflow arms are modeled: an armed TS skips `CA FLAGWRD4`, so
/// the MASK runs against the clamped A. The `CCS` -0 arm (PC := TIMECHEK
/// entry itself, one step short of the `TCF` arm) is structural — with an
/// unskipped TS the MASK cell `OCT 60000` caps the AND result at `0o6000`,
/// so A can never be -0 there; it stays modeled for the clamped-TS leg
/// (clamped `+1` masks to 0, clamped `-2` masks to a negative).
pub fn endout(a_in: u16, flagwrd4: u16, oct60000: u16) -> EndoutOut {
    let (a1, outhere, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(flagwrd4) };
    let a3 = mask_mem(a2, oct60000);
    let (a4, sc) = ccs4(a3);
    // CCS@0o3316 pre-advances PC to 0o3317; arm skip counts land the TCFs.
    let (pc, extra) = match sc {
        0 => (0o3322, 1), // TCF TIMECHEK
        1 => (0o3430, 1), // TCF NORMRET
        2 => (0o3414, 1), // TCF MARKRET
        _ => (0o3322, 0), // -0: CCS lands the TIMECHEK entry directly
    };
    EndoutOut { outhere, a: a4, pc, steps: 4 - skip as u8 + extra }
}

/// `OKTOENT` @0o3312 — `CAF TWO` then falls into [`endout`]. Shared verbatim.
pub fn oktoent(two_cell: u16, flagwrd4: u16, oct60000: u16) -> EndoutOut {
    let mut o = endout(ca_cell(two_cell), flagwrd4, oct60000);
    o.steps += 1;
    o
}

/// `TERMATE` @0o3373 — `CAF ZERO / TCF ENDOUT`, then the ENDOUT chain.
/// Shared verbatim.
pub fn termate(zero_cell: u16, flagwrd4: u16, oct60000: u16) -> EndoutOut {
    let mut o = endout(ca_cell(zero_cell), flagwrd4, oct60000);
    o.steps += 2;
    o
}

/// `PROCEED` @0o3412 — `CAF ONE / TCF ENDOUT`, then the ENDOUT chain.
/// Shared verbatim.
pub fn proceed(one_cell: u16, flagwrd4: u16, oct60000: u16) -> EndoutOut {
    let mut o = endout(ca_cell(one_cell), flagwrd4, oct60000);
    o.steps += 2;
    o
}

/// Result of [`timechek`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimechekOut {
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `TIMECHEK` @0o3322 — shared with Comanche055, word-identical.
/// Rope: `[40025,61164,10000,40000,67734,64753,63571,6,62545,13430]`.
/// `CS TIME1 / AD PRIOTIME / CCS A / COM / AD OCT37776 / AD ONE /
///  AD -2SEC / EXTEND / BZMF KEEPPRIO / TCF NORMRET`.
/// The `CCS` arms enter the arithmetic chain at different words (the
/// complement trick): pos -> COM, +0 -> AD OCT37776, neg -> AD ONE,
/// -0 -> AD -2SEC. `BZMF` legs to `KEEPPRIO` @0o2545 or falls to `NORMRET`.
/// TIME1 is the live timer cell (ragc's timer does not tick over the
/// handful of steps this chain runs, per the uptime harness precedent).
pub fn timechek(
    time1: u16,
    priotime: u16,
    oct37776_cell: u16,
    one_cell: u16,
    m2sec_cell: u16,
) -> TimechekOut {
    let a1 = s16a(cs_cell(time1), rd15(priotime));
    let (mut a, sc) = ccs4(a1);
    if sc == 0 {
        a = !a; // COM @0o3325 (CS cell 0 reads A raw)
    }
    if sc <= 1 {
        a = s16a(a, rd15(oct37776_cell));
    }
    if sc <= 2 {
        a = s16a(a, rd15(one_cell));
    }
    a = s16a(a, rd15(m2sec_cell));
    // ragc bzmf: taken unless 1 <= A(raw) <= 0o77777.
    let taken = !(a >= 1 && a < 0x8000);
    // steps: CS,AD,CCS + arm words + EXTEND + BZMF (+TCF when not taken)
    let steps = match sc {
        0 => 9,
        1 => 8,
        2 => 7,
        _ => 6,
    };
    TimechekOut { a, pc: if taken { 0o2545 } else { 0o3430 }, steps: steps + !taken as u8 }
}

/// Result of [`markret`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkretOut {
    pub flagwrd4: u16,
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `MARKRET` @0o3414 — shared with Comanche055, word-identical.
/// Rope: `[46245,70100,00004,54100,00003,13336]`.
/// `CS SIX / MASK FLAGWRD4 / INHINT / TS FLAGWRD4 / RELINT / TCF ENDRET`.
/// The `TS` clamp arms are modeled generically (they'd skip `RELINT`); a
/// `mask_mem` result is always `<0o40000` or `>=0o140000` in raw terms, so
/// neither clamp band is actually reachable from this chain — flagged in the
/// ledger as ragc-conservative.
pub fn markret(six_cell: u16, flagwrd4_in: u16) -> MarkretOut {
    let a = cs_cell(six_cell);
    let a1 = mask_mem(a, flagwrd4_in);
    let (a2, stored, skip) = ts_cell(a1);
    MarkretOut { flagwrd4: stored, a: a2, pc: 0o3336, steps: 6 - skip as u8 }
}

/// Result of [`markover`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkoverOut {
    pub outhere: u16,
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `MARKOVER` @0o3422 — shared with Comanche055, word-identical.
/// Rope: `[37752,54161,30100,74355,10000,13062]`.
/// `CAF MINUS1 / TS OUTHERE / CA FLAGWRD4 / MASK PRIO30 / CCS A /
///  TCF NORMBNCH`. The +0 arm lands on `NORMRET` @0o3430 (fall-through,
/// ported separately); the neg/-0 arms would land *inside* NORMRET at
/// 0o3431/0o3432 (adjacent-label adjacency quirk, modeled, ledger-flagged)
/// but the positive-pattern PRIO30 cell makes them structurally
/// unreachable — see the differential note.
pub fn markover(minus1_cell: u16, flagwrd4: u16, prio30_cell: u16) -> MarkoverOut {
    let (a1, outhere, skip) = ts_cell(ca_cell(minus1_cell));
    let a2 = if skip { a1 } else { ca_cell(flagwrd4) };
    let a3 = mask_mem(a2, prio30_cell);
    let (a4, sc) = ccs4(a3);
    let (pc, extra) = match sc {
        0 => (0o3062, 1), // TCF NORMBNCH
        1 => (0o3430, 0), // +0: land on NORMRET entry
        2 => (0o3431, 0), // neg: land mid-NORMRET (unreachable)
        _ => (0o3432, 0), // -0: land mid-NORMRET (unreachable)
    };
    MarkoverOut { outhere, a: a4, pc, steps: 5 - skip as u8 + extra }
}

/// Result of [`normret`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormretOut {
    pub a: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `NORMRET` @0o3430 — shared with Comanche055, word-identical.
/// Rope: `[30100,73525,10000,13024,30100,73526,10000,13334,31071,74771,
/// 10000,13336,30371,00006,13336,35025,00004,5072]` (2CADR tail dead).
/// Three `MASK`+`CCS` priority tests then `CA NVSAVE / EXTEND / BZF ENDRET`,
/// else `CAF PRIO15 / INHINT / TC NOVAC`. All MASK cells are positive
/// patterns so the CCS neg/-0 arms are structurally unreachable (modeled as
/// sentinel pc 0xFFFF).
pub fn normret(
    flagwrd4: u16,
    bits511_cell: u16,
    bits410_cell: u16,
    ebanktem: u16,
    oct50_cell: u16,
    nvsave: u16,
    prio15_cell: u16,
) -> NormretOut {
    let (a1, s1) = ccs4(mask_mem(ca_cell(flagwrd4), bits511_cell));
    if s1 == 0 {
        return NormretOut { a: a1, pc: 0o3024, steps: 4 }; // TCF MARKWAKE
    }
    if s1 > 1 {
        return NormretOut { a: a1, pc: 0xFFFF, steps: 3 };
    }
    let (a2, s2) = ccs4(mask_mem(ca_cell(flagwrd4), bits410_cell));
    if s2 == 0 {
        return NormretOut { a: a2, pc: 0o3334, steps: 7 }; // TCF NORMWAKE
    }
    if s2 > 1 {
        return NormretOut { a: a2, pc: 0xFFFF, steps: 6 };
    }
    let (a3, s3) = ccs4(mask_mem(ca_cell(ebanktem), oct50_cell));
    if s3 == 0 {
        return NormretOut { a: a3, pc: 0o3336, steps: 10 }; // TCF ENDRET
    }
    if s3 > 1 {
        return NormretOut { a: a3, pc: 0xFFFF, steps: 9 };
    }
    let a4 = ca_cell(nvsave);
    if a4 == 0 || a4 == 0xFFFF {
        return NormretOut { a: a4, pc: 0o3336, steps: 12 }; // EXTEND+BZF ENDRET
    }
    // CAF PRIO15 / INHINT / TC NOVAC
    NormretOut { a: ca_cell(prio15_cell), pc: 0o5072, steps: 15 }
}

/// `MARSLEEP` @0o3455 — shared with Comanche055, word-identical.
/// Rope: `[30100,73525,10000,15155,12755]`.
/// `CA FLAGWRD4 / MASK BITS5+11 / CCS A / TCF ENDOFJOB / TCF GOSLEEPS`.
/// MASK cell is a positive pattern: neg/-0 CCS arms structurally
/// unreachable, modeled with sentinel pc.
pub fn marsleep(flagwrd4: u16, bits511_cell: u16) -> NormretOut {
    let (a, sc) = ccs4(mask_mem(ca_cell(flagwrd4), bits511_cell));
    let pc = match sc {
        0 => 0o5155, // TCF ENDOFJOB
        1 => 0o2755, // +0: TCF GOSLEEPS
        _ => 0xFFFF,
    };
    NormretOut { a, pc, steps: if sc < 2 { 4 } else { 3 } }
}

/// `ISITPRIO` @0o3241 — shared with Comanche055, word-identical.
/// Rope: `[30100,73267,00006,12576,15155]`.
/// `CA FLAGWRD4 / MASK ITISMASK / EXTEND / BZF PRIOBORT / TCF ENDOFJOB`.
/// ITISMASK is `OCT 40040` — bit 14 set, so a negative FLAGWRD4 makes the
/// mask result negative (not zero) and the BZF *not* taken: covered arm.
/// The -0 mask result needs AND == 0o77777, impossible under the 0o40040
/// pattern; structurally unreachable.
pub fn isitprio(flagwrd4: u16, itismask_cell: u16) -> NormretOut {
    let a = mask_mem(ca_cell(flagwrd4), itismask_cell);
    let taken = a == 0 || a == 0xFFFF;
    NormretOut {
        a,
        pc: if taken { 0o2576 } else { 0o5155 },
        steps: if taken { 4 } else { 5 },
    }
}

/// `REST` @0o3246 — shared with Comanche055, word-identical.
/// Rope: `[11041,15155,13252,15155]`. `CCS CADRSTOR / TCF ENDOFJOB /
/// TCF RESTSLEP / TCF ENDOFJOB`. All four CCS arms reachable (CADRSTOR is
/// raw seedable): the -0 arm lands on the `RESTSLEP` entry (adjacent label,
/// one step earlier than the +0 arm's jump — the step count distinguishes).
pub fn rest(cadrstor: u16) -> NormretOut {
    let (a, sc) = ccs4(rd15(cadrstor));
    let (pc, steps) = match sc {
        0 => (0o5155, 2), // pos: TCF ENDOFJOB
        1 => (0o3252, 2), // +0: TCF RESTSLEP
        2 => (0o5155, 2), // neg: TCF ENDOFJOB (+2 word)
        _ => (0o3252, 1), // -0: lands RESTSLEP entry, nothing runs
    };
    NormretOut { a, pc, steps }
}

/// Result of [`isitn00`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Isitn00Out {
    pub a: u16,
    pub cell: usize,
    pub pc: u16,
    pub steps: u8,
}

/// `ISITN00` @0o3156 — shared with Comanche055, word-identical.
/// Rope: `[50164,30367,76077,00006,13261,15155]`.
/// `INDEX COPINDEX / CA NVWORD / MASK LOW7 / EXTEND / BZF FLASHSUB /
/// TCF ENDOFJOB`. ragc mask widths mirrored: `ca`/`cs`/`mask`/`ad` read the
/// operand via `get_data_bits`/`get_kaddr` (12-bit) -> indexed cell =
/// `(0o367 + COPINDEX) & 0o7777`; `ts`/`ccs`/`ads`/`lxch` use `get_kaddr_ram`
/// (11-bit). Seed matrix stays in the band where the indexed sum keeps the
/// CA opcode nibble (ragc re-decodes the word; same ceiling as the
/// witchone/copypacs ports).
pub fn isitn00(copindex: u16, nvword_at: u16, low7_cell: u16) -> Isitn00Out {
    let cell = (s15_idx(0o30367, copindex) & 0o7777) as usize;
    let a = mask_mem(ca_cell(nvword_at), low7_cell);
    let taken = a == 0 || a == 0xFFFF;
    Isitn00Out {
        a,
        cell,
        pc: if taken { 0o3261 } else { 0o5155 },
        steps: if taken { 5 } else { 6 },
    }
}

/// `PERFCHEK` @0o3136 — shared with Comanche055, word-identical.
/// Rope: `[34747,70160,10000,13164]`.
/// `CAF BIT5 / MASK TEMPOR2 / CCS A / TCF 1STOR2ND` — the +0 arm falls
/// through into `GOANIDLE` @0o3142 (adjacent label, no jump). BIT5 is a
/// positive pattern: neg/-0 arms structurally unreachable (sentinel).
pub fn perfchek(tempor2: u16, bit5_cell: u16) -> NormretOut {
    let (a, sc) = ccs4(mask_mem(ca_cell(bit5_cell), tempor2));
    let (pc, steps) = match sc {
        0 => (0o3164, 4), // TCF 1STOR2ND runs
        1 => (0o3142, 3), // +0: CCS lands GOANIDLE entry, nothing runs
        _ => (0xFFFF, 3),
    };
    NormretOut { a, pc, steps }
}

/// Result of [`goanidle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoanidleOut {
    pub a: u16,
    pub cell: usize,
    pub copmpac: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `GOANIDLE` @0o3142 — shared with Comanche055, word-identical.
/// Rope: `[34750,70160,10000,13261,40160,74746,10000,13156,50164,30372,
/// 54157,13354]`.
/// `CAF BIT4 / MASK TEMPOR2 / CCS A / TCF FLASHSUB / CS TEMPOR2 / MASK BIT6
///  / CCS A / TCF ISITN00 / INDEX COPINDEX / CA CADRFLSH / TS COPMPAC /
/// TCF ENDIT`. An armed `TS COPMPAC` skips `TCF ENDIT`, landing on the
/// adjacent `ISITN00` entry @0o3156 one step earlier (modeled). Indexed CA
/// band ceiling as in [`isitn00`]. MASK cells positive: CCS neg/-0 arms
/// structurally unreachable (sentinel).
pub fn goanidle(
    tempor2: u16,
    bit4_cell: u16,
    bit6_cell: u16,
    copindex: u16,
    cadrflsh_at: u16,
) -> GoanidleOut {
    let (a1, s1) = ccs4(mask_mem(ca_cell(bit4_cell), tempor2));
    if s1 == 0 {
        return GoanidleOut { a: a1, cell: 0, copmpac: 0, pc: 0o3261, steps: 4 };
    }
    if s1 > 1 {
        return GoanidleOut { a: a1, cell: 0, copmpac: 0, pc: 0xFFFF, steps: 3 };
    }
    let (a2, s2) = ccs4(mask_mem(cs_cell(tempor2), bit6_cell));
    if s2 == 0 {
        return GoanidleOut { a: a2, cell: 0, copmpac: 0, pc: 0o3156, steps: 7 };
    }
    if s2 > 1 {
        return GoanidleOut { a: a2, cell: 0, copmpac: 0, pc: 0xFFFF, steps: 6 };
    }
    let cell = (s15_idx(0o30372, copindex) & 0o7777) as usize;
    let (a3, stored, skip) = ts_cell(ca_cell(cadrflsh_at));
    if skip {
        return GoanidleOut { a: a3, cell, copmpac: stored, pc: 0o3156, steps: 9 };
    }
    GoanidleOut { a: a3, cell, copmpac: stored, pc: 0o3354, steps: 10 }
}

/// Result of [`stor2nd`] (`1STOR2ND`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stor2ndOut {
    pub a: u16,
    /// DSPFLG cell the indexed `ADS` hits (11-bit RAM k, ragc quirk); 0 on
    /// the leg that never reaches ADS.
    pub cell: usize,
    /// new DSPFLG word written by the read-then-write `ADS` (0 = leg never
    /// reaches ADS).
    pub dspflg: u16,
    /// L after the leg: `ZL` (ragc `LXCH`, 11-bit k -> cell 7 = REG_ZERO,
    /// writes dropped) zeroes L on every leg that reaches it; `u16::MAX`
    /// sentinel = leg lands before ZL.
    pub l: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `1STOR2ND` @0o3164 - shared with Comanche055, word-identical.
/// Rope: `[30160,74737,10000,13142,34737,50164,27067,22007,00006,62441,
/// 74740,00006,13204,41066,63542,13121]`.
/// `CA TEMPOR2 / MASK BIT13 / CCS A / TCF GOANIDLE / CAF BIT13 / INDEX
///  COPINDEX / ADS DSPFLG / ZL / EXTEND / BZMF MARKPERF / MASK BIT12 /
///  EXTEND / BZF V50PASTE / (CS NVWORD1 / AD V97N00) / TCF NV50DSP`.
/// Ragc quirks mirrored (never patched):
/// * `ADS` is a RAM op: k masked `DATA_MASK_RAM = 0o1777` (the PAL 12-bit
///   operand field is truncated), read-then-write with end-around carry.
/// * ragc `bzmf` tests the *raw* A: fall-through only for
///   `0x0000 < A < 0x8000`; the BIT13-overflowed sums and -0 jump to
///   MARKPERF @0o2441 (9 steps).
/// * BZF-taken lands on `V50PASTE` @0o3204 (ROM `CA 0o3501` = V50N00, the
///   PAL `CAF V50N00` assembled as a CA of the constant cell) then `TCF
///   NV50DSP` @0o3121: 14 steps.
/// * ragc `tc` (word @0o3121 after landing) is one step past the model;
///   both continue legs stop at NV50DSP entry @0o3121 (15 steps).
/// BIT13 is a positive constant: CCS neg/-0 arms structurally
/// unreachable (sentinel pc 0xFFFF).
pub fn stor2nd(
    tempor2: u16,
    bit13_cell: u16,
    copindex: u16,
    dspflg_at: u16,
    bit12_cell: u16,
    nvword1: u16,
    v97n00_cell: u16,
    v50n00_cell: u16,
) -> Stor2ndOut {
    let (a1, sc) = ccs4(mask_mem(ca_cell(tempor2), bit13_cell));
    if sc == 0 {
        return Stor2ndOut {
            a: a1, cell: 0, dspflg: 0, l: u16::MAX, pc: 0o3142, steps: 4,
        };
    }
    if sc > 1 {
        return Stor2ndOut {
            a: a1, cell: 0, dspflg: 0, l: u16::MAX, pc: 0xFFFF, steps: 3,
        };
    }
    // ADS (ragc `ads`): RAM op, 11-bit k; A := C(A) + C(k) end-around, the
    // same word lands back in the cell (overflow-corrected).
    let cell = (s15_idx(0o27067, copindex) & 0o1777) as usize;
    let a2 = s16a(ca_cell(bit13_cell), rd15(dspflg_at));
    let dspflg = wr15(a2);
    let l = 0u16; // ZL = ragc LXCH -> REG_ZERO: L := 0.
    if !(0x0000 < a2 && a2 < 0x8000) {
        return Stor2ndOut { a: a2, cell, dspflg, l, pc: 0o2441, steps: 9 }; // BZMF MARKPERF
    }
    let a3 = mask_mem(a2, bit12_cell); // MASK BIT12
    if a3 == 0 || a3 == 0xFFFF {
        // BZF V50PASTE: CA V50N00 then TCF NV50DSP (14 steps).
        return Stor2ndOut {
            a: ca_cell(v50n00_cell), cell, dspflg, l, pc: 0o3121, steps: 14,
        };
    }
    let a4 = s16a(cs_cell(nvword1), rd15(v97n00_cell)); // CS NVWORD1 / AD V97N00
    Stor2ndOut { a: a4, cell, dspflg, l, pc: 0o3121, steps: 15 }
}

/// Result of [`linuschr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinuschrOut {
    pub a: u16,
    pub cell: usize,
    /// Q after the leg (ragc `TC` writes the executing PC+1 into Q — quirk
    /// mirror; -1 sentinel = leg never runs a TC).
    pub q: i32,
    pub pc: u16,
    pub steps: u8,
}

/// `LINUSCHR` @0o3375 — shared with Comanche055, word-identical.
/// Rope: `[40160,74736,10000,16742,40157,50164,60372,00006,13407,00002,
/// 11011,5155,00002]`.
/// `CS PLAYTEM4 / MASK BIT14 / CCS A / TCF Q+1 / CS PLAYTEM3 / INDEX
///  COPINDEX / AD CADRFLSH / EXTEND / BZF +2 / TC Q / CCS DSPLOCK /
///  TC ENDOFJOB / TC Q`.
/// ragc quirks mirrored (never patched): the source's `TCF Q+1` decodes to
/// `TCF 0o6742` (ragc takes the 12-bit data verbatim — landing PC 0o6742
/// asserted without stepping through the BANK_IDX_REF path); *every* `TC`
/// (not just `TC Q`) writes executing-PC+1 into Q; the `CCS DSPLOCK` -0
/// arm lands on the adjacent `PROCEED` entry @0o3412 (word after the
/// second `TC Q`). Indexed AD cell is 12-bit (`get_kaddr`).
/// BIT14 positive: CCS neg/-0 arms structurally unreachable (sentinel).
pub fn linuschr(
    playtem4: u16,
    bit14_cell: u16,
    playtem3: u16,
    copindex: u16,
    cadrflsh_at: u16,
    dsplock: u16,
) -> LinuschrOut {
    let (a1, sc) = ccs4(mask_mem(cs_cell(playtem4), bit14_cell));
    if sc == 0 {
        return LinuschrOut { a: a1, cell: 0, q: -1, pc: 0o6742, steps: 4 };
    }
    if sc > 1 {
        return LinuschrOut { a: a1, cell: 0, q: -1, pc: 0xFFFF, steps: 3 };
    }
    let cell = (s15_idx(0o60372, copindex) & 0o7777) as usize;
    let a2 = s16a(cs_cell(playtem3), rd15(cadrflsh_at));
    if !(a2 == 0 || a2 == 0xFFFF) {
        // BZF not taken -> TC Q @0o3406 (Q := 0o3407), 9 steps.
        return LinuschrOut { a: a2, cell, q: 0o3407, pc: 0o0002, steps: 9 };
    }
    let (a3, sc2) = ccs4(rd15(dsplock));
    match sc2 {
        0 => LinuschrOut { a: a3, cell, q: 0o3411, pc: 0o5155, steps: 10 },
        1 => LinuschrOut { a: a3, cell, q: 0o3412, pc: 0o0002, steps: 10 },
        // - : lands on PROCEED head @0o3412; -0: ragc's extra skip lands
        // mid-PROCEED @0o3413 (adjacent-label over-skip, quirk mirrored).
        2 => LinuschrOut { a: a3, cell, q: -1, pc: 0o3412, steps: 9 },
        _ => LinuschrOut { a: a3, cell, q: -1, pc: 0o3413, steps: 9 },
    }
}

/// `LOADITIS` @0o3462 — shared with Comanche055, word-identical.
/// Rope: `[50157,30367,76077,40000,60155,00006,13312,13051]`.
/// `INDEX COPMPAC / CA NVWORD / MASK LOW7 / COM / AD NOUNREG / EXTEND /
///  BZF OKTOENT / TCF PINBRNCH`. Indexed band ceiling as in [`isitn00`].
pub fn loaditis(copmpac: u16, nvword_at: u16, low7_cell: u16, nounreg: u16) -> Isitn00Out {
    let cell = (s15_idx(0o30367, copmpac) & 0o7777) as usize;
    let a = s16a(!mask_mem(ca_cell(nvword_at), low7_cell), rd15(nounreg));
    let taken = a == 0 || a == 0xFFFF;
    Isitn00Out {
        a,
        cell,
        pc: if taken { 0o3312 } else { 0o3051 },
        steps: if taken { 7 } else { 8 },
    }
}

/// `NVDSP1` @0o3120 — shared with Comanche055, word-identical.
/// Rope: `[64753,44155]`. `AD ONE / TC NVMONOPT`.
pub fn nvdsp1(a_in: u16, one_cell: u16) -> NormretOut {
    NormretOut { a: s16a(a_in, rd15(one_cell)), pc: 0o4155, steps: 2 }
}

/// `NV50DSP` @0o3121 — shared with Comanche055, word-identical.
/// Rope: `[44155]`. `TC NVMONOPT` (1 word; the DOWNFLAG legs below belong
/// to the NVDSP chain, not this label's ported path).
pub fn nv50dsp(a_in: u16) -> NormretOut {
    NormretOut { a: a_in, pc: 0o4155, steps: 1 }
}

/// `V50PASTE` @0o3204 — shared with Comanche055, word-identical.
/// Rope: `[33501,13121]`. `CAF V50N00 / TCF NV50DSP` then the NV50DSP leg
/// (`TC NVMONOPT`), full chain.
pub fn v50paste(v50n00_cell: u16) -> NormretOut {
    NormretOut { a: ca_cell(v50n00_cell), pc: 0o4155, steps: 3 }
}

/// Result of [`unsetr1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsetr1Out {
    pub a: u16,
    pub r1save: u16,
    pub pc: u16,
    pub steps: u8,
}

/// `UNSETR1` @0o3361 — shared with Comanche055, word-identical.
/// Rope: `[50164,44751,71073,55073,34755,44727]`.
/// `INDEX COPINDEX / CS BIT3 / MASK R1SAVE / TS R1SAVE / CAF ZERO /
/// Literal ragc semantics: the `INDEX` applies only to the
/// *next* instruction, so the complement operand is the indexed pool cell
/// `(0o4751 + COPINDEX) & 0o7777` (`cs` reads via `get_data_bits`, 12-bit
/// — fixed pool operand), while MASK/TS hit R1SAVE @0o1073 plain (plain
/// 0o1073 RAM, unindexed).
/// A masked complement value re-sign-extends to >= 0o140000 raw, so both TS
/// clamp bands are structurally unreachable (modeled: an armed clamp would
/// skip `CAF ZERO`, one step shorter). Indexed band ceiling as in
/// [`isitn00`].
pub fn unsetr1(bit3_at: u16, r1save: u16, copindex: u16, zero_cell: u16) -> Unsetr1Out {
    let a1 = mask_mem(cs_cell(bit3_at), r1save);
    let (a2, stored, skip) = ts_cell(a1);
    let _ = copindex; // cell probe happens harness-side: s15_idx(0o44751, idx)
    // CAF ZERO is the final A change unless an armed TS clamp skipped it.
    let a = if skip { a2 } else { ca_cell(zero_cell) };
    Unsetr1Out { a, r1save: stored, pc: 0o4727, steps: 6 - skip as u8 }
}

/// `IMMEDRET` @0o3370 — shared with Comanche055, word-identical.
/// Rope: `[50164,60372,14640]`. `INDEX COPINDEX / AD CADRFLSH /
///  TCF BANKJUMP`. Indexed band ceiling as in [`isitn00`].
pub fn immedret(a_in: u16, copindex: u16, cadrflsh_at: u16) -> Isitn00Out {
    let cell = (s15_idx(0o60372, copindex) & 0o7777) as usize;
    Isitn00Out { a: s16a(a_in, rd15(cadrflsh_at)), cell, pc: 0o4640, steps: 3 }
}

// ===================================================================================
// SERVICER.agc (Luminary131) — READACCS/PIPASR family, phase-change helpers,
// Servicer housekeeping.  Rope entries via the FBANK window (NEVER 0o6000+):
//   READACCS bank37 0o3437 | PIPASR bank37 0o3536 | BIBIBIAS 0o3541 |
//   REPIP1 0o3554 | REPIP3 0o3562 | DODELVZ 0o3565 | REPIP4 0o3566 |
//   GNUTFAZ5 0o3523 | GNUFAZE5 0o3527 | TMPTOSPT bank33 0o2440 |
//   GNURVST bank33 0o3474 | QUIKFAZ5 bank33 0o3512 | R29NODES bank33 0o2567.
// ragc quirks mirrored (ragc-core is never patched):
//   * PIPA/CDU counter cells (0o32-0o34, 0o37, 0o40, 0o41) are peripheral regs
//     with no seeding accessor: reads yield 0, writes are dropped.  Ports
//     hard-wire those reads to 0.
//   * `XCH EBANK` (E-field 0o6003) reads fixed-ROM cell 0o6003 and its write is
//     silently dropped — it does NOT touch the EB register; `TS/LXCH EBANK`
//     mask the field to 11 bits and DO hit the EB register.  QUIKFAZ5 mirrors
//     both halves.
//   * DCS writes A/L RAW (bit-15 possible); DCA/DXCH/LXCH/TS write through the
//     15-bit overflow-correcting port.
// ===================================================================================

/// Result of [`readaccs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadaccsOut {
    /// TIME5 after `ADS TIME5` (15-bit write port).
    pub time5: u16,
    /// A after ADS (ragc writes the raw 16-bit sum onto the A port).
    pub a: u16,
    /// Q: `TC PIPASR` return slot.
    pub q: u16,
    /// Instructions executed: 7 - (skipped between CCS and ADS):
    /// +0 arm 7, zero arm 6, negative arm 6, -0 arm 5.
    pub steps: u8,
}

/// `READACCS` @bank37:0o3437 — TIME5/PIPA-rupt sync:
/// `CS OCT37771 / AD TIME5 / CCS A / CS ONE / TCF +2 / CA ONE / +2 ADS TIME5 /
/// TC PIPASR`.  All four CCS arms converge on ADS with A ∈ {~ONE, 0, ONE, 0};
/// only the step counts differ, so the final tuple models all arms.
pub fn readaccs(time5: u16, oct37771_cell: u16, one_cell: u16) -> ReadaccsOut {
    let a0 = cs_cell(oct37771_cell);
    let a1 = s16a(a0, rd15(time5));
    let (a2, skip) = ccs4(a1);
    let a3 = match skip {
        0 => cs_cell(one_cell), // +0: CS ONE ran, TCF taken
        2 => ca_cell(one_cell), // neg: CS ONE + TCF skipped, CA ONE ran
        _ => a2,                // +0skip(1): TCF ran keeping A=0; -0(3): straight
    };
    let s = s16a(a3, rd15(time5));
    ReadaccsOut { time5: wr15(s), a: s, q: 0o3447, steps: [7, 6, 6, 5][skip as usize] }
}

/// Live-cell snapshot for the PIPASR family.  Cells are 15-bit reads; `a`/`l`
/// are the raw register-cell contents as the harness reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipasrState {
    pub a: u16,
    pub l: u16,
    pub time2: u16,
    pub time1: u16,
    pub zero_cell: u16,
    pub temx: u16,
    pub temy: u16,
    pub temz: u16,
    pub pipage: u16,
    pub piptime1: u16,
    pub piptime1_1: u16,
    pub piptime: u16,
    pub piptime_1: u16,
    pub pguide: u16,
    pub pguide_1: u16,
    pub delvx: u16,
    pub delvx_1: u16,
    pub delvy: u16,
    pub delvy_1: u16,
    pub delvz: u16,
    pub delvz_1: u16,
    pub cdutempx: u16,
    pub cdutempy: u16,
    pub cdutempz: u16,
    pub pipatmpx: u16,
    pub pipatmpy: u16,
    pub pipatmpz: u16,
}

/// Post-run tuple of every cell the PIPASR family touches (untouched fields
/// carry through from [`PipasrState`]).
pub type PipasrOut = PipasrState;

/// ragc `dxch` on a RAM pair (k, k+1).  Returns (a', l', ck', ck1').
#[inline]
fn dxch_pair(a: u16, l: u16, ck: u16, ck1: u16) -> (u16, u16, u16, u16) {
    let l_new = wr15(rd15(ck1));
    let ck1_new = wr15(rd15(l));
    let k1 = rd15(ck);
    let ck_new = wr15(a);
    (k1, l_new, ck_new, ck1_new)
}

/// ragc `dcs` pair read: A/L := !se(cell) written RAW via `self.write`
/// (bit-15 may be set — no overflow correction on register ports here).
#[inline]
fn dcs_pair(ck: u16, ck1: u16) -> (u16, u16) {
    (!rd15(ck) & 0xFFFF, !rd15(ck1) & 0xFFFF)
}

/// ragc `das` on pair (k, k+1).  Returns (a', l', ck', ck1').
#[inline]
fn das_pair(a_raw: u16, l_raw: u16, ck: u16, ck1: u16) -> (u16, u16, u16, u16) {
    let mut upper = s16a(a_raw, rd15(ck));
    let mut lower = s16a(rd15(l_raw), rd15(ck1));
    match lower & 0o140000 {
        0o040000 => {
            upper = s16a(upper, 1);
            lower = wr15(lower);
        }
        0o100000 => {
            upper = s16a(upper, 0o177776);
            lower = wr15(lower);
        }
        _ => {}
    }
    let a_out = match upper & 0o140000 {
        0o040000 => 1,
        0o100000 => 0o177776,
        _ => 0,
    };
    (a_out, 0, wr15(upper), wr15(lower))
}

/// Shared PIPASR-family suffix.  `stage`: 0 = PIPASR head, 1 = BIBIBIAS
/// (CS ZERO), 2 = REPIP1, 3 = REPIP3 (incl. DODELVZ's TS DELVZ), 4 = REPIP4.
/// ragc TS-overflow clamps arm a skip of exactly the *next* instruction; the
/// DELVX/DELVY/DELVZ re-store chain in stage 4 is the only place reachable
/// clamp bands can appear from harness seeds, so every TS there threads the
/// skip explicitly.  PIPA/CDU counter reads are hard-wired 0 and their writes
/// dropped (ragc special regs, see file note).
fn pipasr_core(mut s: PipasrState, stage: u8) -> PipasrOut {
    if stage == 0 {
        // EXTEND / DCA TIME2 / DXCH PIPTIME1 (PIPASR's +3 skips CS ZERO)
        let a = rd15(s.time2);
        let l = wr15(rd15(s.time1));
        let (a, l, c0, c1) = dxch_pair(a, l, s.piptime1, s.piptime1_1);
        s.a = a;
        s.l = l;
        s.piptime1 = c0;
        s.piptime1_1 = c1;
    }
    if stage <= 1 {
        // CS ZERO / TS TEMX, TEMY, TEMZ — !rd15(x) can never sit in a TS clamp
        // band ((x&0xC000 in {0x8000,0x4000} requires the complement to have
        // bits 15..14 == 10 or 01, i.e. the source bits == 01 or 10 — then
        // !v has them flipped: unreachable), so no skip threads into this chain.
        let mut a = cs_cell(s.zero_cell);
        for cell in [&mut s.temx, &mut s.temy, &mut s.temz] {
            let (_c, stored, _skip) = ts_cell(a);
            *cell = stored;
        }
        // CA ZERO / TS DELVZ, DELVZ+1, DELVY, DELVY+1, DELVX+1, PIPAGE (A = 0)
        a = ca_cell(s.zero_cell);
        for cell in [
            &mut s.delvz,
            &mut s.delvz_1,
            &mut s.delvy,
            &mut s.delvy_1,
            &mut s.delvx_1,
            &mut s.pipage,
        ] {
            let (_c, stored, _skip) = ts_cell(a);
            *cell = stored;
        }
        s.a = a;
    }
    if stage <= 2 {
        // REPIP1: EXTEND / DCS PIPAX / DXCH TEMX / DXCH PIPAX / TS DELVX /
        // LXCH DELVY.  PIPAX pair (0o37,0o40) reads 0, writes dropped.
        let (a, l) = dcs_pair(0, 0);
        s.a = a;
        s.l = l;
        let (a, l, tx, ty) = dxch_pair(s.a, s.l, s.temx, s.temy);
        s.a = a;
        s.l = l;
        s.temx = tx;
        s.temy = ty;
        let (_a, l, _cx, _cy) = dxch_pair(s.a, s.l, 0, 0); // DXCH PIPAX
        s.a = 0;
        s.l = l;
        s.delvx = wr15(s.a); // TS DELVX: A = rd15(0) = 0, clamp unreachable
        s.l = wr15(rd15(s.delvy)); // LXCH DELVY (DELVY := wr15(L_old) = 0)
        s.delvy = 0;
    }
    if stage <= 3 {
        // REPIP3: CS PIPAZ / XCH TEMZ / XCH PIPAZ / (DODELVZ:) TS DELVZ.
        let a = cs_cell(0); // !se(0) & 0xFFFF = 0xFFFF
        s.a = a;
        let v = rd15(s.temz); // XCH TEMZ
        s.temz = wr15(s.a);
        s.a = v;
        s.a = 0; // XCH PIPAZ: store dropped, A := rd15(PIPAZ) = 0
        s.delvz = wr15(s.a); // DODELVZ TS DELVZ (never clamps: A = 0)
    }
    // REPIP4: EXTEND / DCA PIPTIME1 / DXCH PGUIDE / EXTEND / DCS PIPTIME /
    // DAS PGUIDE / CA-CDU x3 + TS-CDUTEMP x3 / CA-DELV x3 + TS-PIPATMP x3 / TC Q
    s.l = wr15(rd15(s.piptime1_1)); // DCA PIPTIME1 (k = 0o1560 pair)
    s.a = rd15(s.piptime1);
    let (a, l, pg, pg1) = dxch_pair(s.a, s.l, s.pguide, s.pguide_1);
    s.a = a;
    s.l = l;
    s.pguide = pg;
    s.pguide_1 = pg1;
    let (a, l) = dcs_pair(s.piptime, s.piptime_1); // DCS PIPTIME (k = 0o1233)
    s.a = a;
    s.l = l;
    let (a, l, pg, pg1) = das_pair(s.a, s.l, s.pguide, s.pguide_1); // DAS PGUIDE
    s.a = a;
    s.l = l;
    s.pguide = pg;
    s.pguide_1 = pg1;
    // CA CDUX/Y/Z (special: 0) with TS CDUTEMPX/Y/Z — A = 0, no clamps.
    let (_c, st, _skip) = ts_cell(0);
    s.cdutempx = st;
    s.cdutempy = st;
    s.cdutempz = st;
    // CA DELVX / TS PIPATMPX etc with skip threading (DELV cells are vectors).
    let mut skipped = false;
    for (src, dst) in [
        (s.delvx, &mut s.pipatmpx as &mut u16),
        (s.delvy, &mut s.pipatmpy),
        (s.delvz, &mut s.pipatmpz),
    ] {
        if !skipped {
            s.a = rd15(src); // CA DELV?
        }
        let (clamped, stored, skip) = ts_cell(s.a);
        *dst = stored;
        s.a = clamped;
        skipped = skip;
    }
    s
}

/// `PIPASR` @bank37:0o3536 — read the PIPAS and compute the guidance period.
pub fn pipasr(s: PipasrState) -> PipasrOut {
    pipasr_core(s, 0)
}

/// `BIBIBIAS` @bank37:0o3541 — PIPASR re-entry that does run `CS ZERO`.
pub fn bibibias(s: PipasrState) -> PipasrOut {
    pipasr_core(s, 1)
}

/// `REPIP1` @bank37:0o3554 — re-read X/Y PIP legs.
pub fn repip1(s: PipasrState) -> PipasrOut {
    pipasr_core(s, 2)
}

/// `REPIP3` @bank37:0o3562 — re-read the Z PIP leg (includes DODELVZ).
pub fn repip3(s: PipasrState) -> PipasrOut {
    pipasr_core(s, 3)
}

/// `DODELVZ` @bank37:0o3565 — `TS DELVZ` then REPIP4.
pub fn dodelvz(s: PipasrState) -> PipasrOut {
    let mut s = s;
    let (_c, stored, _skip) = ts_cell(s.a);
    s.delvz = stored;
    s.a = _c;
    pipasr_core(s, 4)
}

/// `REPIP4` @bank37:0o3566 — guidance-period computation + CDU/DELV temps.
pub fn repip4(s: PipasrState) -> PipasrOut {
    pipasr_core(s, 4)
}

/// Result of [`gnutfaz5`] / [`gnufaze5`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Faze5Out {
    pub l: u16,
    pub tbase5: u16,
    pub negphase5: u16,
    pub phase5: u16,
    pub a: u16,
    /// Q written by the closing `TC Q`.
    pub q: u16,
}

/// `GNUTFAZ5` @bank37:0o3523 — `TS L / CS TIME1 / TS TBASE5 / TCF 0o3530`
/// landing on GNUFAZE5's `CS L / DXCH -PHASE5 / TC Q`.  On RAGC `TCF` is an
/// unconditional jump (cf.rs ignores A): GNUFAZE5's `TS L` is dead code from
/// this entry unless `TS TBASE5` clamp-skips the TCF itself.  A TS-overflow
/// on `TS L` skips `CS TIME1`.  All reachable arms modelled; ragc quirk
/// flagged in the ledger.
pub fn gnutfaz5(a_in: u16, l_in: u16, time1: u16, negphase5: u16, phase5: u16) -> Faze5Out {
    // ragc quirks (machine-verified):
    // * `tcf` in cf.rs is an UNCONDITIONAL jump (no A test): TCF 013530 at
    //   0o3526 always lands on 0o3530 = GNUFAZE5's `CS L`.  GNUFAZE5's own
    //   `TS L` at 0o3527 is only reached when TS TBASE5 overflows (skip =
    //   PC+1 lands exactly on it).
    // * ragc's TIME1 word is `(timer1 & 0o37777)`: a seed above 0o37777
    //   reads back masked (and TIME2 = timer1 >> 14, unreachable here).
    let (a2, lcell, skip1) = ts_cell(a_in); // TS L @0o3523 (store always)
    let a3 = if skip1 { a2 } else { cs_cell(time1 & 0o37777) }; // CS TIME1
    let (a4, tbase5, skip3) = ts_cell(a3); // TS TBASE5 (cell 0o1062)
    let (lcell, a5) = if skip3 {
        let (_, l2, _) = ts_cell(a4); // clamp-skip executes GNUFAZE5 TS L
        (l2, cs_cell(l2))
    } else {
        (lcell, cs_cell(lcell)) // TCF lands on CS L, which reads cell 1
    };
    let (a6, l_new, c761, c762) = dxch_pair(a5, lcell, negphase5, phase5);
    let _ = l_in; // L register is stored by TS L before DXCH ever reads it
    Faze5Out { l: l_new, tbase5, negphase5: c761, phase5: c762, a: a6, q: 0o3533 }
}

/// `GNUFAZE5` @bank37:0o3527 — set the PHASE5/(-PHASE5) pair: `TS L / CS L /
/// DXCH -PHASE5 / TC Q`.  `CS L` reads the cell `TS L` just wrote; a
/// TS-overflow on `TS L` skips `CS L` (then A = clamped value feeds the DXCH).
pub fn gnufaze5(a_in: u16, negphase5: u16, phase5: u16) -> Faze5Out {
    let (clamped, lcell, skip) = ts_cell(a_in);
    let a2 = if skip { clamped } else { cs_cell(lcell) };
    let (a3, l_new, c761, c762) = dxch_pair(a2, lcell, negphase5, phase5);
    Faze5Out { l: l_new, tbase5: 0, negphase5: c761, phase5: c762, a: a3, q: 0o3533 }
}

/// Result of [`tmptospt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TmptosptOut {
    pub cduspoty: u16,
    pub cduspotz: u16,
    pub cduspotx: u16,
    pub a: u16,
}

/// `TMPTOSPT` @bank33:0o2440 — copy CDUTEMPS (cells 0o1154-0o1156, the same
/// cells PIPASR's masked `TS CDUTEMPS` write) into CDUSPOT.  TS-overflow
/// skips thread (the skipped `CA` leaves the clamped A to be stored by the
/// next TS).
pub fn tmptospt(cdutempy: u16, cdutempz: u16, cdutempx: u16) -> TmptosptOut {
    let mut out = TmptosptOut { cduspoty: 0, cduspotz: 0, cduspotx: 0, a: 0 };
    let mut skipped = false;
    for (src, dst) in [
        (cdutempy, &mut out.cduspoty as &mut u16),
        (cdutempz, &mut out.cduspotz),
        (cdutempx, &mut out.cduspotx),
    ] {
        if !skipped {
            out.a = rd15(src);
        }
        let (clamped, stored, skip) = ts_cell(out.a);
        *dst = stored;
        out.a = clamped;
        skipped = skip;
    }
    out
}

/// Result of [`gnurvst`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GnurvstOut {
    pub buf: u16,
    /// R1S cells 0o572..0o577.
    pub r1s: [u16; 6],
    /// V1S cells 0o1600..0o1605 (reached via the DXCH E-field wrap).
    pub v1s: [u16; 6],
    pub a: u16,
    pub l: u16,
}

/// `GNURVST` @bank33:0o3474 — store GNUR/GNUV into R1S or V1S: `TS BUF /
/// EXTEND / DCA GNUR / INDEX BUF / DXCH R1S / … x3 / TC Q`.  The INDEX adds
/// C(BUF) into the whole DXCH word before the 11-bit `get_kaddr_ram` mask, so
/// idx=0 pairs sit at 0o1572/74/76 (R1S) and idx=6 wraps 0o53573+6 ->
/// 0o53601 -> k 0o1601 -> pair base 0o1600 (V1S).  The `TS BUF` clamp would
/// skip the EXTEND and re-decode the DCA word — NOT modelled; harness vectors
/// stay out of that band (real callers pass A = 0 or 6).
pub fn gnurvst(a_in: u16, gnur: [u16; 6], mut r1s: [u16; 6], mut v1s: [u16; 6]) -> GnurvstOut {
    let (_c, buf, _skip) = ts_cell(a_in);
    let idx = buf as usize;
    let mut a = 0u16;
    let mut l = 0u16;
    for leg in 0..3usize {
        l = wr15(rd15(gnur[2 * leg + 1])); // DCA GNUR + 2*leg
        a = rd15(gnur[2 * leg]);
        // ragc: s15_add into the full word, then get_kaddr_ram (11 bits) - 1.
        let mut w = [0o53573, 0o53575, 0o53577][leg] as usize + idx;
        if w & 0o100000 != 0 {
            w = (w + 1) & 0o77777; // s15_add end-around carry
        }
        let e = (w & 0o1777) - 1; // pair base cell
        let r1 = e < 0o1600;
        let (arr, off) = if r1 { (&mut r1s, e - 0o1572) } else { (&mut v1s, e - 0o1600) };
        let (na, nl, c0, c1) = dxch_pair(a, l, arr[off], arr[off + 1]);
        a = na;
        l = nl;
        arr[off] = c0;
        arr[off + 1] = c1;
        let _ = r1;
    }
    GnurvstOut { buf, r1s, v1s, a, l }
}

/// Result of [`quikfaz5`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quikfaz5Out {
    pub phsname5: u16,
    /// EB register cell 0o3 read-back after the closing `LXCH EBANK`.
    pub ebank: u16,
    /// L cell (0o1) after the DXCH/LXCH sequence.
    pub l_cell: u16,
    /// Q cell (0o2) after the DXCH.
    pub q_cell: u16,
    pub a: u16,
    /// Q register after the TC-0 park chain (ragc writes the return PC).
    pub q: u16,
}

/// `QUIKFAZ5` @bank33:0o3512 — set PHASE5NAME from Q, restore EBANK, jump to
/// A: `CA EBANK3 / XCH EBANK / DXCH L / TS PHSNAME5 / LXCH EBANK / TC A`.
/// ragc quirks mirrored: `XCH EBANK` (E = 0o6003) reads fixed cell 0o6003 and
/// drops its write; `DXCH L` (E = 0o2) masks to pair (cell1, cell2) = (L, Q);
/// `LXCH EBANK` masks to cell 0o3, the real EB register.  `TC A` parks when
/// Q = 0o102: the A cell re-executes as `TC 0o102`, leaving Q = 0o103.
pub fn quikfaz5(c5007: u16, l0: u16, q0: u16, eb0: u16) -> Quikfaz5Out {
    // ragc quirks (machine-verified against the ROM step-by-step):
    // * XCH/LXCH mask the E-field (`get_kaddr_ram`, 0o1777): `XCH EBANK`
    //   (056003) and `LXCH EBANK` (022003) both hit the real EB cell 0o3;
    //   fixed-ROM 0o6003 is never touched.  `LXCH` exchanges the L REG,
    //   not A (cf. ldst.rs lxch).
    // * XCH (056003, E >= 0o6000) additionally fires ragc's bank-index/
    //   editing side effects: bank-index cell 0o6 becomes ...003, the old
    //   C(1446) path is zeroed, and the ram-alias of the park cell
    //   (0o1502 == 0o102, ragc AgcRam ignores the bank index) is cleared.
    //   The closing LXCH RESTORES 0o6, 0o1446 and 0o1502 to their pre-XCH
    //   values depending on bank state, so the `TS PHSNAME5` store is
    //   transient and 0o1446's final value is NOT an observable of this
    //   routine on ragc (harness asserts the stable cells only).
    //   Flagged in the ledger.
    // * DXCH (052002) pair = (cell 1, cell 2) and re-reads cell 1 AFTER
    //   REG_L was written: A := new L contents, L cell := old A.
    // * closing `TC 0` jumps to PC 0; the landing word is the machine's A
    //   cell (0o102 for harness vectors) = `TC 0o102`, parking with Q := 0o1.
    let _ = rd15(c5007); // CA 0o5007 -> A (clobbered by XCH before use)
    let eb1 = wr15(rd15(c5007)); // XCH: C(3) := oc(A)
    let a2 = rd15(eb0); //          A := read_s16(3)
    let l_r = rd15(l0); // DXCH: read_s16(REG_L)
    let l_new1 = wr15(rd15(q0)); //  REG_L := oc(read_s16(C(2)))
    let q_cell = wr15(l_r); //       C(2) := oc(l)
    let a3 = rd15(l_new1); //        A := read_s16(cell 1 after the write)
    let l2 = wr15(a2); //            C(1) := oc(A)
    let (a4, phs_transient, skip) = ts_cell(a3); // TS PHSNAME5 (cell 0o1446)
    if skip {
        // clamp band skips the LXCH: no restore, no final swap.  TC 0
        // still lands on C(0) = A = 0o102 = `TC 0o102`: Q cell := 0o1.
        return Quikfaz5Out {
            phsname5: phs_transient,
            ebank: eb1,
            l_cell: l2,
            q_cell: 0o1,
            a: a4,
            q: 0o1,
        };
    }
    // LXCH cell 0o3: L <-> C(3) ... then the editing restore (above).
    let l_final = wr15(rd15(eb1));
    let ebank = wr15(l2);
    // The park word `TC 0o102` executed at PC 0 stores Q := PC+1 = 0o1 back
    // over cell 2, so the DXCH's C(2) value is transient as well.
    let _ = q_cell;
    Quikfaz5Out { phsname5: phs_transient, ebank, l_cell: l_final, q_cell: 0o1, a: a4, q: 0o1 }
}

/// Result of [`r29nodes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R29nodesOut {
    pub radmodes: u16,
    pub a: u16,
}

/// `R29NODES` @bank33:0o2567 — clear the RADAR designation bit: `INHINT /
/// CS DESIGBIT / MASK RADMODES / TS RADMODES` (then `TC INTPRET`, 0o6042 —
/// harness stops at the TS).  INHINT has no observable cell effect here.
pub fn r29nodes(desigbit_cell: u16, radmodes: u16) -> R29nodesOut {
    let a1 = cs_cell(desigbit_cell);
    let a2 = mask_mem(a1, radmodes);
    let (a3, stored, _skip) = ts_cell(a2);
    R29nodesOut { radmodes: stored, a: a3 }
}

// ===========================================================================
// WAITLIST.agc + PINBALL executive queue-plumbing batch (branch sw-7b):
// KILLMON/MONREQ (FBANK window 0o41, superbank I/O write bit 0o100
// UNSHIFTED), TASKOVER/RESUME/DLY2/FIXDELAY/VARDELAY/WAITLIST fixed bank.
// All semantics re-derived from live rope traces (sw-7 recorded its
// landings through a broken shifted superbank write; nothing reused there).
// ===========================================================================

/// ragc BBANK store port: `TS/XCH BBANK` lands the overflow-corrected word
/// through the bank register port, which masks bits 3..5 of the raw value
/// (observed: C(WAITBB) 0o002063 stores as 0o002003).
#[inline]
fn bbank_store(a: u16) -> u16 {
    wr15(a) & !0o000070
}

/// CCS arms as ragc's `ccs` sees them on the raw word of an erasable cell
/// (`luminary099` CCS idiom: the 4 following TCs are the arm table):
/// skip index 0 = +, 1 = +0, 2 = -, 3 = -0.
#[inline]
fn ccs4_cell(word: u16) -> (u16, u8) {
    ccs4(rd15(word))
}

/// Result of [`killmon`]: the two MONSAVE stores and the `TC TASKOVER`
/// boundary (Z = 0o5261, Q parked at 0o3345 by the TC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KillmonOut {
    pub monsave: u16,
    pub monsave1: u16,
    pub a: u16,
    pub q_park: u16,
    pub z: u16,
    pub steps: u8,
}

/// `KILLMON` @b41 0o3341 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc):
/// `CAF ZERO / TS MONSAVE / TS MONSAVE1 / TC TASKOVER`. ragc decodes the
/// rope's `CAF ZERO` word as a plain CA of the ZERO pool cell (same finding
/// as `zeroicdu`), so A = se(live ZERO cell) and both stores are `wr15` of
/// it. Stops at the `TC 0o5261` fixed-bank TASKOVER stub (z = 0o5261).
pub fn killmon(zero_cell: u16) -> KillmonOut {
    let a = ca_cell(zero_cell);
    let monsave = wr15(a);
    let monsave1 = wr15(a);
    KillmonOut { monsave, monsave1, a, q_park: 0o3345, z: 0o5261, steps: 4 }
}

/// Result of [`monreq`]: which CCS arm was taken plus the landing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonreqOut {
    /// True = the KILLMON leg (arms - and -0); false = the pass leg
    /// (arms + and +0) which ends at `TC WAITLIST` (z = 0o5203).
    pub killed: bool,
    pub ls: LodsamptOut,
    pub monsave: u16,
    pub monsave1: u16,
    pub a: u16,
    pub q_park: u16,
    pub z: u16,
    pub steps: u8,
}

/// `MONREQ` @b41 0o3322 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc), the monitor
/// waitlist task: `TC LODSAMPT / CCS MONSAVE1 / TC +4 / TC +3 /
/// TC KILLMON x2 / CAF MONDEL / TC WAITLIST`. ragc inlines LODSAMPT (its
/// `TC Q` costs 2 steps: unprogrammed re-issue of the parked word). Arms:
/// + -> TC 0o3330, +0 -> TC 0o3330, - -> TC 0o3341, -0 -> TC 0o3341.
/// Pass leg stops at `TC WAITLIST` (z = 0o5203, Q := 0o3332); kill leg
/// stops at KILLMON's `TC TASKOVER` (z = 0o5261, Q := 0o3345). The kill leg
/// zeroes MONSAVE/MONSAVE1 through the live ZERO cell.
#[allow(clippy::too_many_arguments)]
pub fn monreq(
    time2: u16,
    time1: u16,
    samptime: u16,
    samptime_1: u16,
    monsave1: u16,
    zero_cell: u16,
    mondel_cell: u16,
) -> MonreqOut {
    let ls = lodsampt(time2, time1, samptime, samptime_1);
    let (_a, skip) = ccs4_cell(monsave1);
    if skip >= 2 {
        let km = killmon(zero_cell);
        // TC LODSAMPT + LODSAMPT(5 incl. 2-step TC Q) + CCS + TC KILLMON
        // + KILLMON(4) = 12 to the TASKOVER boundary.
        MonreqOut {
            killed: true,
            ls,
            monsave: km.monsave,
            monsave1: km.monsave1,
            a: km.a,
            q_park: km.q_park,
            z: km.z,
            steps: 12,
        }
    } else {
        // +/+0: TC 0o3330 / CAF MONDEL / TC WAITLIST => z = 0o5203,
        // A = se(MONDEL), Q parked at the 2CADR word by the TC.
        MonreqOut {
            killed: false,
            ls,
            monsave: monsave1,
            monsave1,
            a: ca_cell(mondel_cell),
            q_park: 0o3332,
            z: 0o5203,
            steps: 10,
        }
    }
}

/// Result of [`taskover`]: one of the four CCS RUPTAGN arms of the shared
/// TASKOVER/RESUME rope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskoverOut {
    /// True = -0 arm ran the RESUME tail (Z = C(ZRUPT 0o15) - 1).
    pub resumed: bool,
    pub bbank: u16,
    pub qrupt: u16,
    pub q: u16,
    pub arupt: u16,
    pub arupt1: u16,
    pub l: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `TASKOVER` @fixed 0o5261 + `RESUME` leg (WAITLIST.agc):
/// `CCS RUPTAGN / CAF WAITBB / TS BBANK / TCF T3RUPT2`, -0 arm
/// `CA BANKRUPT / EXTEND WRITE SUPERBNK / RESUME: EXTEND QXCH QRUPT /
/// NOQRSM CA BANKRUPT / XCH BBANK / NOQBRSM DXCH ARUPT / RELINT / RESUME`.
/// ragc `ccs` arms (traced): + -> own+1, +0 -> own+2, - -> own+3,
/// -0 -> own+4. + arm: A = C(WAITBB), BBANK = bbank_store(A), z = TCF
/// target 0o3415, 4 steps. +0: TS stores A = 0, 3 steps. -: BBANK
/// untouched, 2 steps. -0: RESUME tail, 11 steps, ragc `resume` sets
/// PC := C(0o15) - 1; `EXTEND WRITE SUPERBNK` flips ragc's internal flag
/// only (cell-invisible). The -0 arm composes [`resume`].
/// Result of [`resume`]: the RESUME tail's final cell/register views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeOut {
    pub qrupt: u16,
    pub q: u16,
    pub bbank: u16,
    pub arupt: u16,
    pub arupt1: u16,
    pub l: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `RESUME` @fixed 0o5274 (WAITLIST.agc): `EXTEND QXCH QRUPT / NOQRSM
/// CA BANKRUPT / XCH BBANK / NOQBRSM DXCH ARUPT / RELINT / RESUME`.
/// ragc's `resume` lands PC := C(0o15) - 1 (ZRUPT shadow). Inputs are the
/// live words: c12/c10/c11 = QRUPT/ARUPT/ARUPT+1, c6 = BBANK,
/// `bank_cell` = BANKRUPT (cell 0o16), `l_in`/`q_in` = L/Q regs,
/// `zrupt` = cell 0o15. 7 instructions, 11 steps (EXTEND pairs).
#[allow(clippy::too_many_arguments)]
pub fn resume(
    c12: u16,
    c10: u16,
    c11: u16,
    c6: u16,
    bank_cell: u16,
    l_in: u16,
    q_in: u16,
    zrupt: u16,
) -> ResumeOut {
    // QXCH QRUPT: cell 12 := oc(C(Q)); Q := se(C12).
    let qrupt = wr15(q_in);
    let q = sign_extend(c12);
    let a1 = sign_extend(bank_cell); // CA BANKRUPT
    let bbank = bbank_store(a1); // XCH BBANK
    let a2 = sign_extend(c6); // A := old BBANK
    // DXCH ARUPT (operand 0o11 -> pair 0o10/0o11): L block first.
    let l = wr15(sign_extend(c11));
    let arupt1 = wr15(sign_extend(l_in));
    let arupt = wr15(a2);
    let a = sign_extend(c10);
    ResumeOut {
        qrupt,
        q,
        bbank,
        arupt,
        arupt1,
        l,
        a,
        z: zrupt.wrapping_sub(1),
        steps: 11,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn taskover(
    ruptagn: u16,
    waitbb: u16,
    bank_cell: u16,
    c6: u16,
    c12: u16,
    c10: u16,
    c11: u16,
    l_in: u16,
    q_in: u16,
    zrupt: u16,
) -> TaskoverOut {
    let (a_ccs, skip) = ccs4_cell(ruptagn);
    match skip {
        0 => {
            let a = ca_cell(waitbb);
            TaskoverOut {
                resumed: false,
                bbank: bbank_store(a),
                qrupt: c12,
                q: q_in,
                arupt: c10,
                arupt1: c11,
                l: l_in,
                a,
                z: 0o3415,
                steps: 4,
            }
        }
        1 => TaskoverOut {
            resumed: false,
            bbank: 0,
            qrupt: c12,
            q: q_in,
            arupt: c10,
            arupt1: c11,
            l: l_in,
            a: a_ccs,
            z: 0o3415,
            steps: 3,
        },
        2 => TaskoverOut {
            resumed: false,
            bbank: bbank_store(c6),
            qrupt: c12,
            q: q_in,
            arupt: c10,
            arupt1: c11,
            l: l_in,
            a: a_ccs,
            z: 0o3415,
            steps: 2,
        },
        _ => {
            let r = resume(c12, c10, c11, c6, bank_cell, l_in, q_in, zrupt);
            TaskoverOut {
                resumed: true,
                bbank: r.bbank,
                qrupt: r.qrupt,
                q: r.q,
                arupt: r.arupt,
                arupt1: r.arupt1,
                l: r.l,
                a: r.a,
                z: r.z,
                steps: r.steps,
            }
        }
    }
}

/// Result of [`dly2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dly2Out {
    pub bbank: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DLY2` @fixed 0o5212 (WAITLIST.agc): `CAF WAITBB / XCH BBANK /
/// TCF WAIT2`. Shared entry from FIXDELAY/VARDELAY after the task cell is
/// staged. Stops at the TCF landing (z = 0o3232, WAIT2 list-scan DEFER).
pub fn dly2(waitbb: u16, c6: u16) -> Dly2Out {
    let a = ca_cell(waitbb);
    Dly2Out {
        bbank: bbank_store(a),
        a: sign_extend(c6),
        z: 0o3232,
        steps: 3,
    }
}

/// Result of [`vardelay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VardelayOut {
    /// C(Q) after the opening `XCH Q` (the DT).
    pub q: u16,
    pub waitadr: u16,
    /// C(L) after `TS L` (post ROR SUPERBNK, overflow-corrected).
    pub l: u16,
    pub waitexit: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `VARDELAY` @fixed 0o5224 (WAITLIST.agc): `XCH Q / TS WAITADR /
/// CA BBANK / EXTEND / ROR SUPERBNK / TS L / CAF DELAYEX / TS WAITEXIT /
/// TCF DLY2`. ragc `ROR SUPERBNK` ORs the live channel-7 view into A
/// (`n = s15(A) | (io & 0o77777)`), so `c6` (live BBANK word) feeds L too.
/// `delayex` is the live DELAYEX pool word (0o5235 = `TCF TASKOVER-2`).
/// Stops at the `TCF DLY2` landing z = 0o5212; the DLY2 leg is [`dly2`]
/// composition.
pub fn vardelay(a_in: u16, q_in: u16, c6: u16, io7: u16, delayex: u16) -> VardelayOut {
    let q = wr15(a_in); // XCH Q: cell 2 := oc(A)
    let a1 = sign_extend(q_in); // A := old Q (the DT)
    let waitadr = wr15(a1); // TS WAITADR
    // CA BBANK -> EXTEND ROR SUPERBNK: ragc `ror` is an OR, not an
    // overwrite: n := s15(A) | (read_io(7) & 0o77777) -> se -> TS L.
    let l = wr15(sign_extend((c6 | io7) & 0o77777));
    let a4 = rd15(delayex); // CAF DELAYEX (ragc: plain CA of the word)
    let waitexit = wr15(a4); // TS WAITEXIT
    VardelayOut { q, waitadr, l, waitexit, a: a4, z: 0o5212, steps: 9 }
}

/// Result of [`fixdelay`]: INDEX/CAF/INCR legs then the VARDELAY tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixdelayOut {
    pub vd: VardelayOut,
    /// C(Q) entering VARDELAY (indexed CAF + INCR Q already applied).
    pub q_after_incr: u16,
    pub steps: u8,
}

/// `FIXDELAY` @fixed 0o5221 (WAITLIST.agc): `INDEX Q / CAF 0 / INCR Q`
/// then falls into VARDELAY. ragc adds C(Q) into the CAF word before
/// decode (`s15_idx`), so the operand becomes the raw Q cell value: A :=
/// se(C(Q)). `INCR Q` increments Q before VARDELAY's `XCH Q`.
/// `dt_cell` is the live word at the (old) Q address: the caller's
/// embedded DT. Stops inside VARDELAY at z = 0o5212, 12 steps total.
pub fn fixdelay(q_in: u16, dt_cell: u16, c6: u16, io7: u16, delayex: u16) -> FixdelayOut {
    // INDEX Q (step 1); indexed CAF: A := se(C((0 + C(Q)) & 0o7777)).
    let a_after_caf = rd15(dt_cell);
    // INCR Q: ones-complement +1 of the 15-bit cell.
    let q_after_incr = {
        let mut r = q_in as u32 + 1;
        if r & 0o100000 != 0 {
            r = (r & 0o77777) + 1;
        }
        r as u16
    };
    let vd = vardelay(a_after_caf, q_after_incr, c6, io7, delayex);
    FixdelayOut { vd, q_after_incr, steps: 12 }
}

/// Result of [`waitlist`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitlistOut {
    pub q: u16,
    pub waitexit: u16,
    pub waitadr: u16,
    /// A after `DCA 0`: se(C(k)) with k = (1 + C(WAITEXIT)) & 0o7777.
    pub dca_a: u16,
    /// L after `DCA 0`: wr15(se(C(k + 1))).
    pub dca_l: u16,
    pub dly: Dly2Out,
    /// Indexed 2CADR operand the DCA read (for harness pinning).
    pub k: u16,
    pub a_final: u16,
    pub z: u16,
    pub steps: u8,
}

/// `WAITLIST` @fixed 0o5203 (WAITLIST.agc) — the queue root:
/// `INHINT / XCH Q / TS WAITEXIT / EXTEND / INDEX WAITEXIT / DCA 0 /
/// TS WAITADR` then DLY2 (`CAF WAITBB / XCH BBANK / TCF WAIT2`). ragc
/// INDEX adds C(WAITEXIT) into the DCA word (`s15_idx`, word 0o00001 + idx),
/// so the pair read is k = (1 + C(WAITEXIT)) & 0o7777 (window-visible
/// 2CADR word of the task). Stops at the TCF landing z = 0o3232, 10 steps.
/// Full TIME6 -> JOBSTART live dispatch stays DEFER (multi-timer loop).
#[allow(clippy::too_many_arguments)]
pub fn waitlist(
    a_in: u16,
    q_in: u16,
    waitexit_seed: u16,
    cadr: u16,
    cadr1: u16,
    waitbb: u16,
    c6: u16,
) -> WaitlistOut {
    let q = wr15(a_in); // XCH Q
    let a1 = sign_extend(q_in); // A := old Q (2CADR address of task)
    let waitexit = wr15(a1); // TS WAITEXIT
    let _ = waitexit_seed; // INDEX reads the *stored* word: a1
    let k = s15_idx(0o00001, wr15(a1)) & 0o7777;
    let dca_a = rd15(cadr); // DCA k: hardware pair (k, k+1)
    let dca_l = wr15(sign_extend(cadr1));
    let waitadr = wr15(dca_a); // TS WAITADR
    let dly = dly2(waitbb, c6);
    WaitlistOut {
        q,
        waitexit,
        waitadr,
        dca_a,
        dca_l,
        dly,
        k,
        a_final: dly.a,
        z: 0o3232,
        steps: 10,
    }
}

// --- WAITLIST/EXECUTIVE second wave (branch sw-8-executive2) --------------
// Fixed-bank-2 roots TWIDDLE/SUPDXCHZ/SVCT3X/ENDOFJOB/ENDFIND and bank-01
// window roots GETCADR/LONGPOOH/WAITPOOH/SETLOC. ragc quirks mirrored:
// `TC L` (word 000001) jumps to cell *1*, not to C(L); DTCB (word 052006)
// is a DXCH of the Z/BB register pair that additionally loads IR from
// C(new Z) without moving PC.

/// ragc BB (reg cell 0o6) *readback*: the write branch sets
/// `ebank = v & 7` and `fbank = (v & 0x7C00) >> 10` and `update_bank_registers`
/// re-encodes the cell as `(ebank & 7) | ((fbank & 31) << 10)` — bits 3..9 and
/// any other bits of the stored word are gone (and the window banks move!).
#[inline]
fn bb_port_read(v: u16) -> u16 {
    (v & 0x7C00) | (v & 7)
}

/// Result of [`twiddle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwiddleOut {
    /// C(L) after the closing `XCH L` (the BBCON-style L the leg builds).
    pub l: u16,
    /// Q after `ADS Q` (ragc stores the sum into the Q register too).
    pub q: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `TWIDDLE` @fixed 0o5173 (WAITLIST.agc): `INHINT / TS L / CA POSMAX /
/// ADS Q / CA BBANK / EXTEND / ROR SUPERBNK / XCH L`. ragc `ADS Q` (word
/// 026002) kaddr-masks to the Q *register*: A and Q both take the
/// end-around-carry sum. `CA POSMAX` reads pool cell 0o4733 live. The
/// `TS L` overflow clamp skips the `CA POSMAX` (A = +1/-2 feeds the ADS).
/// Falls into WAITLIST: z = 0o5203.
pub fn twiddle(a_in: u16, q_in: u16, posmax: u16, c6: u16, io7: u16) -> TwiddleOut {
    let (a1, _l_stored, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(posmax) };
    // ADS Q: k = 0o2 (Q register). A := s16a(A, Q_raw); Q := A (raw port).
    let a3 = s16a(a2, q_in);
    let a4 = ca_cell(c6); // CA BBANK (masking bank-port read feeds the ROR)
    let n = (wr15(a4) | (io7 & 0o77777)) & 0o77777; // ROR SUPERBNK (ragc OR)
    let a5 = rd15(n);
    let l = wr15(a5); // XCH L: cell 1 := oc(A); A := old stored L
    TwiddleOut {
        l,
        q: a3,
        a: rd15(wr15(a_in)), // A := C(1) = what TS L just stored
        z: 0o5203,
        steps: if skip { 7 } else { 8 },
    }
}

/// Result of [`supdxchz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupdxchzOut {
    pub l: u16,
    pub bbank: u16,
    /// Live channel-7 readback after `EXTEND WRITE SUPERBNK`.
    pub io7: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SUPDXCHZ` @fixed 0o5165 (EXECUTIVE.agc): `XCH L / EXTEND / WRITE
/// SUPERBNK / TS BBANK / TC L`. ragc quirks: the closing `TC L` word is
/// 000001 — op0 with data&0xFFF = 1 decodes as plain `TC` (jumps to the
/// *operand cell* 0o0001, so Z lands on 1 and the next fetch decodes C(1)
/// = the fresh L as instruction), and op0 `TC` *does* park Q := pc+1 =
/// 0o5172 (ragc REG_LR ≡ REG_Q). The TS-BBANK overflow arm skips the TC.
pub fn supdxchz(a_in: u16, l_seed: u16) -> SupdxchzOut {
    let l = wr15(a_in); // XCH L
    let a1 = rd15(l_seed); // A := se(old C(1))
    let io7 = wr15(a1); // WRITE SUPERBNK: store oc(A) to ch 7 (superbank bit)
    let (a2, _st, skip) = ts_cell(a1); // TS BBANK (cell 6 port)
    SupdxchzOut {
        l,
        bbank: bb_port_read(a1),
        io7,
        a: a2,
        z: if skip { 0o5172 } else { 0o0001 },
        steps: if skip { 4 } else { 5 },
    }
}

/// Result of [`svct3x`]: the full FIXDELAY→VARDELAY→DLY2 chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Svct3xOut {
    pub fix: FixdelayOut,
    pub dly: Dly2Out,
    pub steps: u8,
}

/// `SVCT3X` @fixed 0o5256 (WAITLIST.agc): `TC FIXDELAY / DEC 500 /
/// TC SVCT3`. The opening op0 `TC` (word 005221) parks Q at 0o5257 (the
/// DT word 0o764 follows, read by FIXDELAY's `INDEX Q`/`CAF 0`), then the
/// real FIXDELAY→VARDELAY→DLY2 chain runs (DLY2's `CAF WAITBB` reads its
/// own instruction cell 0o5220 as the constant, `XCH BBANK` reads the
/// post-VARDELAY C(6)). 1 + 12 + 3 = 16 steps; stops at the TCF WAIT2
/// boundary z = 0o3232 (WAIT2 list-scan stays DEFER).
pub fn svct3x(dt_cell: u16, c6: u16, io7: u16, delayex: u16, waitbb: u16) -> Svct3xOut {
    let fix = fixdelay(0o5257, dt_cell, c6, io7, delayex);
    let dly = dly2(waitbb, c6); // vardelay never writes cell 6
    Svct3xOut { fix, dly, steps: 16 }
}

/// Result of [`endofjob`] / [`endfind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndfndOut {
    pub a: u16,
    /// FBANK register cell 0o4 readback: `(C(4) & 0x7C00)` (the write
    /// re-encodes cell 4 as `(fbank & 31) << 10`).
    pub fbank: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ENDOFJOB` @fixed 0o5155 (EXECUTIVE.agc): `CAF EXECBANK / TS FBANK /
/// TCF ENDJOB1`. The EXECBANK constant word (pool cell 0o5163) holds the
/// *window address* of FINDVAC2 (0o2602 in the bank-01 window), so ragc
/// stores that raw cell address into FBANK — window reads afterwards
/// index an out-of-range "bank" and read 0 (mirrored, never patched).
/// z = 0o5104 (ENDJOB1 `INHINT`).
pub fn endofjob(execbank_word: u16) -> EndfndOut {
    let a = ca_cell(execbank_word);
    EndfndOut { a, fbank: ts15(a) & 0x7C00, z: 0o3104, steps: 3 }
}

/// `ENDFIND` @fixed 0o5160 (EXECUTIVE.agc): `CA EXECTEM1 / TS FBANK /
/// TCF Q+2`. ragc decodes `TCF Q+2` as the fixed 12-bit literal 0o6744
/// (word 016744) and lands there unconditionally.
pub fn endfind(exectem1: u16) -> EndfndOut {
    let a = ca_cell(exectem1);
    EndfndOut { a, fbank: ts15(a) & 0x7C00, z: 0o6744, steps: 3 }
}

/// Result of [`getcadr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetcadrOut {
    pub l: u16,
    /// ragc alias: REG_Z *is* REG_PC (reg cell 0o5), so the DTCB pair read
    /// pulls the *already-incremented PC* (0o3512) into A.
    pub a: u16,
    /// C(0o1434) after the DXCH (old A, 15-bit port). Also the new PC: the
    /// DTCB pair write lands on the PC/Z register.
    pub cadr: u16,
    /// C(0o1435) after the DXCH (old L).
    pub cadr_1: u16,
    /// C(6) after the DTCB: the masked BBANK port write of the post-DXCH L.
    pub bbank: u16,
    /// Z/PC: the DTCB pair write lands the *DXCH'd A* (old LONGCADR word)
    /// onto the PC register cell.
    pub z: u16,
    /// ragc leaves IR = C(new Z) without moving PC (DTCB quirk).
    pub next_ir: u16,
    pub steps: u8,
}

/// `GETCADR` @window b01:0o3510 (WAITLIST.agc): `DXCH LONGCADR / DTCB`.
/// ragc kaddr_ram for the DXCH word 053435 masks to 0o1435: the pair is
/// cells 0o1434/0o1435. DTCB (052006 → kaddr_ram 0o6) is a DXCH of reg
/// cells 5/6 — but ragc's cell 5 *is* PC/Z, so it reads PC (incremented
/// to 0o3512) into A, overwrites PC with the old A (the DXCH result),
/// swaps L↔C(6) through the masked bank port, and re-arms IR from C(new
/// PC) — the next fetch executes C(DXCH-result).
pub fn getcadr(a: u16, l: u16, cadr: u16, cadr_1: u16, c6: u16, ir_at: u16) -> GetcadrOut {
    // DXCH pair (0o1434, 0o1435).
    let (a1, l1, c0, c1) = dxch_pair(a, l, cadr, cadr_1);
    // DTCB: DXCH pair (reg 5 = Z/PC alias, reg 6 = BB port).
    let l2 = wr15(rd15(c6)); // L := C(6) (masked bank-port word)
    let bbank = bb_port_read(l1); // C(6) := old L: ebank/fbank re-encode
    let _ = a1; // C(5) := oc(A) = the 15-bit DXCH result (= new PC/Z)
    GetcadrOut {
        l: l2,
        a: 0o3512, // read_s16(reg 5) with PC pre-incremented to entry+2
        cadr: c0,
        cadr_1: c1,
        bbank,
        z: cadr, // PC := oc(se(old C(0o1434)))
        next_ir: ir_at, // ragc IR := C(new Z) = C(DXCH-result cell)
        steps: 2,
    }
}

/// `LONGPOOH` @window b01:0o3522 (WAITLIST.agc): `DXCH LONGEXIT / TCF +2`
/// (word 013525). Pair cells 0o1434/0o1435. ragc's TCF (op1) moves PC only
/// — *no* Q park (unlike op0 `TC`): Q keeps the caller's value.
pub fn longpooh(a: u16, l: u16, leoh: u16, leoh_1: u16) -> (u16, u16, u16, u16, u16) {
    let (a1, l1, c0, c1) = dxch_pair(a, l, leoh, leoh_1);
    (a1, l1, c0, c1, 0o3525)
}

/// Result of [`waitpooh`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitpoohOut {
    pub l: u16,
    pub a: u16,
    /// C(0o61) after the DXCH (old A).
    pub waitexit: u16,
    /// C(0o62) after the DXCH (old L).
    pub waitexit_1: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `WAITPOOH` @window b01:0o3524 (WAITLIST.agc): `DXCH WAITEXIT /
/// TC POODOO1`. DXCH word 052062 → kaddr_ram 0o1062: pair cells
/// 0o1061/0o1062, the 0o1000-shifted WAITEXIT alias (TS writes 0o61).
/// `TC POODOO1` (word 005716) lands Z on 0o5716 (fixed bank 2) and
/// (op0 TC) parks Q := TC-pc+1 = 0o3526.
pub fn waitpooh(a: u16, l: u16, wx: u16, wx_1: u16) -> WaitpoohOut {
    let (a1, l1, c0, c1) = dxch_pair(a, l, wx, wx_1);
    WaitpoohOut {
        l: l1,
        a: a1,
        waitexit: c0,
        waitexit_1: c1,
        z: 0o5716,
        q: 0o3526,
        steps: 2,
    }
}

/// Result of [`setloc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetlocOut {
    pub a: u16,
    pub l: u16,
    /// C(0o65)/C(0o66) after `DXCH NEWLOC`.
    pub newloc: u16,
    pub newloc_1: u16,
    /// Indexed `DXCH LOC` pair values (cells computed by the caller:
    /// base = `(0o2165 + C(0o64)) & 0o1777`, pair (base-1, base)).
    pub loc: u16,
    pub loc_1: u16,
    /// C(0o67) after `TS NEWJOB` (store executes on both arms).
    pub newjob: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SETLOC` @window b01:0o2662 (EXECUTIVE.agc):
/// `DXCH NEWLOC / INDEX LOCCTR / DXCH LOC / INDEX NEWJOB / CS PRIORITY /
/// AD NEWPRIO / EXTEND / BZMF ENDFIND / CA LOCCTR / TS NEWJOB /
/// TCF ENDFIND`. ragc folds each INDEX into the *next* instruction word
/// (`s15_idx`), so the LOC pair is `(0o2165 + C(0o64)) & 0o1777`-based and
/// the CS operand is `0o0167 + C(0o67)`. BZMF jumps on zero/-0/negative
/// (8 steps, no Q park); the TS NEWJOB overflow arm skips the TCF.
#[allow(clippy::too_many_arguments)]
pub fn setloc(
    a: u16,
    l: u16,
    newloc: u16,
    newloc_1: u16,
    locctr: u16, // live C(0o64): INDEX cell + `CA LOCCTR` operand
    loc_pair: [u16; 2],
    priority_at: u16,
    newprio: u16,
    newjob_seed: u16,
) -> SetlocOut {
    let (a1, l1, nl0, nl1) = dxch_pair(a, l, newloc, newloc_1);
    // Indexed DXCH LOC: pair base = s15_idx(0o52165, idx) & 0o1777, pair
    // cells (base-1, base). The harness computes the cells and feeds the
    // live pair; the port mirrors the swap only.
    let (_a2, l2, lc0, lc1) = dxch_pair(a1, l1, loc_pair[0], loc_pair[1]);
    let _ = loc_pair;
    let a3 = cs_cell(priority_at); // CS PRIORITY (indexed cell)
    let a4 = s16a(a3, rd15(newprio)); // AD NEWPRIO
    if !(a4 > 0 && a4 < 0x8000) {
        // BZMF ENDFIND: PC := 0o5160 (direct write, no Q park).
        return SetlocOut {
            a: a4,
            l: l2,
            newloc: nl0,
            newloc_1: nl1,
            loc: lc0,
            loc_1: lc1,
            newjob: newjob_seed,
            z: 0o5160,
            steps: 8,
        };
    }
    let a5 = ca_cell(locctr); // CA LOCCTR
    let (a6, _st, skip) = ts_cell(a5); // TS NEWJOB (cell 0o67)
    SetlocOut {
        a: a6,
        l: l2,
        newloc: nl0,
        newloc_1: nl1,
        loc: lc0,
        loc_1: lc1,
        newjob: ts15(a5), // the TS store executes on both arms
        z: if skip { 0o2675 } else { 0o5160 },
        steps: if skip { 10 } else { 11 },
    }
}

// --- INTERPRETER.agc (Luminary131, fixed bank 3, cells 0o6000-0o6777) -----
//
// The interpreter *dispatch roots* (INTPRET/NEWOPS/DANZIG head, the TC/TS/
// ADS re-decode legs inside DLOAD/INDJUMP/MISCJUMP) are subsumed by
// ragc-core's own instruction decode: they only run as hardware TC/TS/ADS
// re-issue, which ragc models directly. What IS portable software are the
// helper legs around the dispatch loop: NETZERO, IERASTST, GEADDR, DLOAD,
// ADDRESS, DIRADRES, PUSHUP, DOSTORE and the STARTSTO store leg. Cells
// 0o6xxx are the fixed-bank-3 window: `cpu.read(0o6xxx)` reaches them with
// no superbank dance (BANK_IDX_REF row 1). All ports read 15-bit cells via
// `rd15` (ragc `read_s16` sign-extends every non-A/Q source) and store via
// `wr15` (ragc `write_s16` = overflow-correct, 15-bit port).

/// ragc `AgcEditRegs` CYR (cell 0o20) write: rotate-right one bit.
#[inline]
pub fn cyr_write(v: u16) -> u16 {
    let newval = v & 0x7FFF;
    (newval >> 1) | ((newval & 0x1) << 14)
}

/// NETZERO @0o6124: `CA FIXLOC / ADS ADDRWD`. (+ITR15 `INDEX CYR` re-decode
/// leg is hardware, subsumed.) 2 steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetzeroOut {
    pub a: u16,
    pub addrwd: u16,
}
pub fn interp_netzero(fixloc: u16, addrwd: u16) -> NetzeroOut {
    let a = rd15(fixloc); // CA FIXLOC
    let a1 = s16a(a, rd15(addrwd)); // ADS ADDRWD
    NetzeroOut { a: a1, addrwd: wr15(a1) }
}

/// IERASTST @0o6130: `EXTEND / BZMF GEADDR / MASK LOW10 / AD LOW10 /
/// XCH ADDRWD / AD INTBIT15 / TS FBANK`. ragc BZMF stays put iff
/// `0 < A < 0x8000`; the TS FBANK store lands on the bank-register port
/// (cell 0o4 view = `wr15(a) & 0o74000`). A TS-overflow clamp skips the
/// following `INDEX CYR` (subsumed re-decode leg).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IeraststOut {
    pub a: u16,
    pub addrwd: u16,
    pub fb_view: u16, // cell 0o4 after TS FBANK
    pub z: u16,       // 0o6141 jumped, 0o6137 run-through, 0o6140 clamp-skip
    pub steps: u8,
}
pub fn interp_ierastst(a: u16, addrwd: u16, low10: u16, intbit15: u16) -> IeraststOut {
    if !(a > 0 && a < 0x8000) {
        // ragc bzmf: stay-on-sequence iff 0 < A < 0x8000 (A read raw);
        // zero / -0 / negative all branch to GEADDR after 2 steps.
        return IeraststOut { a, addrwd, fb_view: 0, z: 0o6141, steps: 2 }; // BZMF GEADDR
    }
    let a1 = mask_mem(a, low10); // MASK LOW10 (cell 0o5012)
    let a2 = s16a(a1, rd15(low10)); // AD LOW10
    let a3 = rd15(addrwd); // XCH ADDRWD: A := rd15(AW)
    let aw1 = wr15(a2); // ... AW := wr15(sum)
    let a4 = s16a(a3, rd15(intbit15)); // AD INTBIT15 (cell 0o115)
    let (a5, skip) = match ts_ovf(a4) {
        Some(c) => (c, true),
        None => (a4, false),
    };
    IeraststOut {
        a: a5,
        addrwd: aw1,
        fb_view: wr15(a4) & 0o76000, // store uses the unclamped A
        z: if skip { 0o6140 } else { 0o6137 },
        steps: if skip { 8 } else { 7 },
    }
}

/// GEADDR @0o6141: `MASK LOW8 / AD OCT1400 / XCH ADDRWD / TS EBANK`. The TS
/// lands on the EBANK port: `ebank = (wr15(a) & 0o3400) >> 8`, cell view
/// re-encoded as `(ebank & 7) << 8`. (+ITR `INDEX CYR` leg subsumed.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeaddrOut {
    pub a: u16,
    pub addrwd: u16,
    pub ebank: usize,
    pub eb_view: u16, // cell 0o3 after TS EBANK
}
pub fn interp_geaddr(a: u16, addrwd: u16, low8: u16, oct1400: u16) -> GeaddrOut {
    let a1 = mask_mem(a, low8); // MASK LOW8 (cell 0o4357)
    let a2 = s16a(a1, rd15(oct1400)); // AD OCT1400 (cell 0o5007)
    let a3 = rd15(addrwd); // XCH ADDRWD
    let aw1 = wr15(a2);
    let stored = wr15(a3); // TS EBANK
    let ebank = ((stored & 0o3400) >> 8) as usize;
    GeaddrOut { a: a3, addrwd: aw1, ebank, eb_view: ((ebank & 7) << 8) as u16 }
}

/// DLOAD @0o6055: `EXTEND / INDEX ADDRWD / DCA 0 / DXCH MPAC / CAF ZERO /
/// TS MPAC+2 / TS MODE`. ragc DCA loads `A := C(data-1), L := C(data)` with
/// `data = (1 + C(ADDRWD)) & 0o7777`. Tail exits into DANZIG (subsumed CCS
/// EDOP / TCF OPJUMP legs). 7 steps, Z = 0o6064.
#[allow(clippy::too_many_arguments)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DloadOut {
    pub a: u16,
    pub l: u16,
    pub kaddr: u16,
    pub mpac0: u16,
    pub mpac1: u16,
    pub mpac2: u16,
    pub mode: u16,
}
pub fn interp_dload(
    addrwd: u16,
    c_lo: u16, // C(kaddr-1)
    c_hi: u16, // C(kaddr)
    mpac0: u16,
    mpac1: u16,
    _mpac2: u16,
    zero: u16,
    _mode: u16,
) -> DloadOut {
    let kaddr = s15_idx(0o30001, rd15(addrwd) & 0o7777) & 0o7777; // INDEX ADDRWD folds in
    let a0 = rd15(c_lo); // DCA: A := C(kaddr-1)
    let l0 = rd15(c_hi); //      L := C(kaddr)
    let (_a1, l1, mp0, mp1) = dxch_pair(a0, l0, mpac0, mpac1); // DXCH MPAC (pair 0o154/0o155)
    let a2 = ca_cell(zero); // CAF ZERO -> plain CA of cell 0o4755
    DloadOut {
        a: a2,
        l: l1,
        kaddr,
        mpac0: mp0,
        mpac1: mp1,
        mpac2: wr15(a2), // TS MPAC+2
        mode: wr15(a2),  // TS MODE (cell 0o163)
    }
}

/// ADDRESS @0o6106: `MASK NEG0 / CCS A / TCF 15BITADR-leg`. Only the + and
/// +0 arms are reachable (mask result is 0 or 1); +0 lands straight on
/// DIRADRES, + executes the TCF (ragc parks Q at pc+1 = 0o6111).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}
pub fn interp_address(a: u16, q: u16, neg0_cell: u16) -> AddressOut {
    let a1 = mask_mem(a, neg0_cell); // MASK NEG0 (cell 0o4753 = +1)
    let (a2, skip) = ccs4(a1); // CCS A @0o6107
    let z = 0o6107 + 1 + skip as u16;
    if z == 0o6110 {
        // TCF 0o6151: Z := data only — ragc `tcf` never parks LR (machine
        // trace: Q keeps its seed across the TCF; only `TC` parks).
        return AddressOut { a: a2, z: 0o6151, q, steps: 3 };
    }
    AddressOut { a: a2, z, q, steps: 2 }
}

/// DIRADRES @0o6111: `INDEX LOC / CS 1 / CCS A / [TCF PUSHUP | INCR LOC /
/// TS ADDRWD / AD pool-0o6254 / CCS A]`. The CS operand cell is
/// `(1 + C(LOC))` once-complement; `-0` skips the INCR. Exit at 0o6220
/// (PUSHUP), or after the second CCS at the 0o6122..0o6125 boundary
/// (ADCAF tail deferred — ragc re-decode territory).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiradresOut {
    pub a: u16,
    pub loc: u16,
    pub addrwd: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}
pub fn interp_diradres(
    _a: u16, // entry A is irrelevant — CS redefines it
    q: u16,
    loc: u16,
    cs_at: u16, // C((1+loc) & 0o7777)
    ad55: u16,  // pool cell 0o6254 (= -55 ones-complement)
    addrwd: u16,
) -> DiradresOut {
    let _ = s15_idx(0o40001, loc); // INDEX LOC folds into the CS word
    let a1 = cs_cell(cs_at); // CS (1+loc)
    let (a2, skip) = ccs4(a1); // CCS A @0o6113
    if skip == 0 {
        // TCF PUSHUP @0o6114: Z := 0o6220; TCF does not park Q (machine).
        return DiradresOut { a: a2, loc, addrwd, q, z: 0o6220, steps: 4 };
    }
    // negative / zero legs. Arms (octal!): +0 lands on 0o6115 = pool word
    // 077773 executing as MASK (keeps A = 0), - on 0o6116 INCR LOC, -0 on
    // 0o6117 TS ADDRWD directly.
    let mut a3 = a2;
    let mut loc1 = loc;
    let mut steps = 3u8; // INDEX LOC, CS, CCS already executed
    if skip == 1 {
        steps += 1; // MASK quirk at 0o6115 (A stays 0)
    }
    if skip != 3 {
        loc1 = loc.wrapping_add(1); // INCR LOC @0o6116 (plain u16 increment)
        steps += 1;
    }
    let aw1 = wr15(a3); // TS ADDRWD @0o6117 (no clamp arms reachable here)
    steps += 1;
    a3 = s16a(a3, rd15(ad55)); // AD pool 0o6254 @0o6120
    steps += 1;
    let (a4, skip2) = ccs4(a3); // CCS A @0o6121
    DiradresOut { a: a4, loc: loc1, addrwd: aw1, q, z: 0o6122 + skip2 as u16, steps: steps + 1 }
}

/// PUSHUP @0o6220 (+REGUP @0o6236 tail): the MODE/NO.WDS pool lookup leg of
/// the interpreter up-argument push. `cell` reads live cells (pool words
/// 0o4360/0o6115/0o6225/0o6247+ and the dispatch pool at 0o6276+CYR). The
/// final re-decoded MASK at 0o6243 is the dispatch boundary; the INDEX CYR
/// re-edit leaves `cyr' = cyr_write(cyr)`.
#[allow(clippy::too_many_arguments)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushupOut {
    pub a: u16,
    pub cyr: u16,
    pub pushloc: u16,
    pub addrwd: u16,
    pub z: u16,
    pub steps: u8,
}
pub fn interp_pushup(
    cyr_seed: u16,
    mode: u16,
    pushloc: u16,
    _addrwd: u16, // entry ADDRWD is irrelevant — TS ADDRWD overwrites it
    cell: &dyn Fn(usize) -> u16,
) -> PushupOut {
    let cyr = cyr_write(cyr_seed);
    let mut a = ca_cell(cell(0o4360)); // CA OCT23 pool
    a = mask_mem(a, cyr); // MASK CYR (edit-cell raw read)
    a = s16a(a, rd15(cell(0o6225))); // AD -OCT10 pool
    let (mut a, skip) = ccs4(a); // CCS A @0o6223
    let mut steps: u8 = 4;
    if skip == 0 {
        // + arm: TCF REGUP, INDEX MODE, CS (0o6247+MODE)
        steps += 3;
        let idx = mode; // INDEX MODE (erasable raw, <= 15-bit by seeding)
        a = cs_cell(cell(s15_idx(0o46247, idx) as usize & 0o7777));
    } else {
        if skip == 1 {
            // +0 arm: own+2 = 0o6225 = MASK pool-0o7767 (zeroes A), falls
            // through into the AD NEG4 leg.
            a = mask_mem(a, cell(0o7767));
            steps += 1;
        }
        a = s16a(a, rd15(cell(0o6115))); // AD NEG4 pool @0o6226
        steps += 1;
        let (a2, skip2) = ccs4(a); // CCS A @0o6227
        a = a2;
        steps += 1;
        match 0o6230 + skip2 as u16 {
            // +: INDEX A then CS (0o6247+A)
            0o6230 => {
                steps += 3; // INDEX A, CS, TCF 0o6240
                a = cs_cell(cell(s15_idx(0o46247, a) as usize & 0o7777));
            }
            // +0: straight into CS with the entry idx_val (0 on a fresh
            // machine) folded into 0o46247 -> cell 0o6247.
            0o6231 => {
                steps += 2; // CS, TCF 0o6240
                a = cs_cell(cell(0o6247));
            }
            // -: straight TCF, clamped |A| flows into ADS PUSHLOC.
            0o6232 => {
                steps += 1;
            }
            // -0: 0o6233 INDEX MODE / 0o6234 CS (0o6245+MODE) / TCF
            _ => {
                steps += 3;
                a = cs_cell(cell(s15_idx(0o46245, mode) as usize & 0o7777));
            }
        }
    }
    // 0o6240 ADS PUSHLOC / 0o6241 TS ADDRWD / 0o6242 INDEX CYR — boundary
    // at 0o6243. The 0o76276+CYR re-decode at 0o6243 (MASK for CYR = -1,
    // XCH for CYR = 0o40000, ...) is ragc-core's own instruction decode:
    // subsumed, see docs/PORTING_LEDGER.md.
    a = s16a(a, pushloc); // ADS PUSHLOC
    let pushloc1 = wr15(a);
    let addrwd1 = wr15(a); // TS ADDRWD
    steps += 2;
    let (a, cyr1) = if let Some(c) = ts_ovf(a) {
        // TS clamp skips INDEX CYR: A clamped, CYR not rotated.
        (c, cyr)
    } else {
        (a, cyr_write(cyr)) // INDEX CYR rotates the edit cell
    };
    PushupOut { a, cyr: cyr1, pushloc: pushloc1, addrwd: addrwd1, z: 0o6243, steps: steps + 1 }
}

/// DOSTORE @0o6365: `TS ADDRWD / MASK 0o4356 / XCH ADDRWD / MASK MODEMASK /
/// EXTEND` — boundary at 0o6372, the EXTEND-ed MP word itself (the multiply
/// dispatch is ragc-core's decode, subsumed). TS clamp skips the first
/// MASK (4 steps instead of 5); both arms XCH-swap against ADDRWD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DostoreOut {
    pub a: u16,
    pub addrwd: u16,
    pub z: u16,
    pub steps: u8,
}
pub fn interp_dostore(a: u16, _addrwd: u16, low11: u16, modemask: u16) -> DostoreOut {
    let aw1 = wr15(a); // TS ADDRWD @0o6365
    let (mut a1, skip) = match ts_ovf(a) {
        Some(c) => (c, true),
        None => (a, false),
    };
    if !skip {
        a1 = mask_mem(a1, low11); // MASK cell 0o4356 (= 0o03777)
    }
    let aw2 = wr15(a1); // XCH ADDRWD @0o6367: AW := wr15(A)
    a1 = rd15(aw1); // ... A := rd15(old AW)
    let a2 = mask_mem(a1, modemask); // MASK MODEMASK (cell 0o7725 = 0o34000)
    // 0o6371 EXTEND lands on 0o6372 = MP (extended 7 in ragc's decode) —
    // the multiply/dispatch beyond is ragc-core's own decode (subsumed).
    let n = if skip { 4 } else { 5 };
    DostoreOut { a: a2, addrwd: aw2, z: 0o6372, steps: n }
}

/// STARTSTO `STORE` leg @0o6425: `CS ADDRWD / AD DEC45 / CCS A` then per
/// arm: `CA FIXLOC -> TCF ADS`, `+0`: TCF ADS direct, `-`: `CA OCT1400 /
/// XCH ADDRWD / TS EBANK`, `-0`: XCH direct; all converge on `ADS ADDRWD /
/// EXTEND / DCA MPAC / INDEX ADDRWD / no-op re-decode / CCS MODE / [TCF
/// TSTORE | TC Q]` (machine-verified; MPAC pair reported unchanged).
#[allow(clippy::too_many_arguments)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreLegOut {
    pub a: u16,
    pub l: u16,
    pub addrwd: u16,
    pub ebank: usize,
    pub pair: [u16; 2],
    pub pair_cells: [usize; 2],
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}
pub fn interp_store(
    _a: u16,  // entry A/L irrelevant: CS redefines A, DCA redefines L
    _l: u16,
    q: u16,
    addrwd: u16,
    fixloc: u16,
    mode: u16,
    dec45: u16,
    oct1400: u16,
    low8: u16,
    mpac0: u16,
    mpac1: u16,
    cell: &dyn Fn(usize) -> u16,
) -> StoreLegOut {
    let _ = cell;
    let mut a1 = cs_cell(addrwd); // CS ADDRWD @0o6425
    a1 = s16a(a1, rd15(dec45)); // AD DEC45 (pool 0o4772) @0o6426
    let (mut a2, skip) = ccs4(a1); // CCS A @0o6427
    let mut steps: u8 = 3;
    let mut aw = addrwd;
    let mut ebank: usize = 0; // + / +0 arms never touch the EBANK port
    match 0o6427 + 1 + skip as u16 {
        0o6430 => {
            // + : CA FIXLOC @0o6430, TCF 0o6436 @0o6431 — jumps OVER the
            // TS EBANK / MASK pair (machine: EB cell untouched).
            a2 = rd15(fixloc);
            steps += 2;
        }
        0o6431 => steps += 1, // +0: straight into the TCF, same skip
        0o6432 => {
            // - : CA OCT1400 @0o6432, XCH ADDRWD @0o6433, then fall
            // through 0o6434 TS EBANK / 0o6435 MASK LOW8.
            a2 = ca_cell(oct1400);
            let tmp = wr15(a2);
            a2 = rd15(aw);
            aw = tmp;
            let stored = wr15(a2);
            ebank = ((stored & 0o3400) >> 8) as usize;
            a2 = mask_mem(a2, low8);
            steps += 4;
        }
        _ => {
            // -0 : XCH ADDRWD @0o6433 (no CA), TS EBANK / MASK follow
            let tmp = wr15(a2);
            a2 = rd15(aw);
            aw = tmp;
            let stored = wr15(a2);
            ebank = ((stored & 0o3400) >> 8) as usize;
            a2 = mask_mem(a2, low8);
            steps += 3;
        }
    }
    a2 = s16a(a2, rd15(aw)); // 0o6436 ADS ADDRWD: A += rd15(AW), AW := A
    aw = wr15(a2);
    steps += 1;
    // 0o6437 EXTEND / 0o6440 DCA MPAC (A := MPAC0, L := MPAC1, raw) /
    // 0o6441 INDEX ADDRWD — on the + / +0 arms ADDRWD >= 0o40000 makes
    // 0o6442 re-decode (052001 + INDEX) into a JUMP into fixed-bank pool
    // (machine: pc -> 0o2402). That re-decode is ragc-core's own decode
    // (subsumed), so those arms stop here at 0o6442, A/L = DCA pair.
    a2 = rd15(mpac0);
    let l1 = rd15(mpac1);
    let pair = [mpac0, mpac1];
    let pair_cells = [0o154usize, 0o155];
    steps += 3; // EXTEND, DCA, INDEX
    if skip <= 1 {
        return StoreLegOut {
            a: a2, l: l1, addrwd: aw, ebank, pair, pair_cells,
            z: 0o6442, q, steps,
        };
    }
    // (machine: A/L/AW unchanged through the 0o6442 no-op re-decode)
    steps += 1;
    // 0o6443 CCS MODE
    let (a4, mskip) = ccs4(rd15(mode));
    steps += 1;
    let zraw = 0o6443 + 1 + mskip as u16;
    let (z, q1, st) = match zraw {
        0o6444 => (0o6457, q, steps + 1), // TCF TSTORE
        0o6445 => (2, 0o6446, steps + 1), // TC Q: Z := 2, Q parks at 0o6446
        other => (other, q, steps),       // EXTEND/VSTORE legs deferred
    };
    StoreLegOut {
        a: a4,
        l: l1,
        addrwd: aw,
        ebank,
        pair,
        pair_cells,
        z,
        q: q1,
        steps: st,
    }
}

// ===========================================================================
// WAITLIST.agc third wave (branch sw-10-executive3): the T3RUPT dispatch and
// the whole list-scan/insertion machine, bank-01 window code. All entries
// located from the rope (scripts note in luminary099-rs/src/addr): WAIT2
// 0o3232, WTLST4 0o3261, WTLST5 0o3311, WTABORT 0o3364, FILLED 0o3372,
// WTLST2 0o3375, T3RUPT 0o3410, T3RUPT2 0o3415, LNGCALL2 0o3453, LONGCYCL
// 0o3467, LASTTIME 0o3502, LONGRTRN 0o3507, MUCHTIME 0o3512 (+ LVWTLIST at
// fixed 0o5215). Cells: WAITEXIT 0o61 (WAITBANK aliases its DXCH hi half at
// 0o62), WAITADR 0o63, WAITTEMP 0o64, TIME3 0o26, LST1 0o1400(+0..7),
// LST2 0o1410 (DXCH pairs (1410,1411)..(1430,1431)), LONGTIME 0o1152,
// LONGCADR 0o1146, LONGEXIT 0o1434. Pool/const cells are OPAQUE live reads
// (code-image cells read through the bank-01 window): BIT8 0o4744,
// OCT40001 0o6112, OCT40201 0o3371, POS1/2 0o4736 (also LASTTIME/MUCHTIME
// BIT14), NEGMAX 0o4735, NEG1/2 0o4734, POSMAX 0o4733, ONE 0o4753,
// TWO 0o4752, ZERO 0o4755, DPBIT14 pair (0o3500,0o3501).
// ragc decode facts mirrored (never patched): DXCH word masks to kaddr_ram
// 0o1777 and swaps A<->cell(k-1), L<->cell(k); DTCB is the DXCH of reg cells
// 5/6 (PC/BB — see `getcadr`); BZF jumps on +0/-0 to data&0o7777; BZMF jumps
// unless 0 < oc(A)&0o7FFF < 0o8000; CCS arms own+1/+2/+3/+4 (pos/0/neg/-0)
// with ccs4 A transforms; INDEX folds the FULL next word (s15_idx) — a
// folded TCF moves its TARGET (WTLST2's `TCF WTLST4` enters the shuffle at
// LST1+C(Q), its `TCF +1` inside WTLST4 enters the DXCH run at pair C(Q));
// TS overflow skips the next word but extended words (nibble 2/7 self-
// decode) keep their op; BZF/BZMF/TCF/TC move PC with no Q park except op0
// TC (Q := own+1).
// ===========================================================================

/// ragc `xch` on a plain 15-bit cell: returns (new A, stored word).
#[inline]
fn xch_cell(a: u16, cellv: u16) -> (u16, u16) {
    (rd15(cellv), wr15(a))
}

/// ragc `ad` on a live cell: A := s16a(A, se(word)).
#[inline]
fn ad_cell(a: u16, cellv: u16) -> u16 {
    s16a(a, rd15(cellv))
}

/// ragc `ads` on a live cell: returns (new A, stored word).
#[inline]
fn ads_cell(a: u16, cellv: u16) -> (u16, u16) {
    let s = s16a(a, rd15(cellv));
    (s, wr15(s))
}

/// ragc DTCB (DXCH of reg pair 5/6) applied to the (a, l, c6) state at the
/// DTCB word: L := C(6), C(6) := oc(old L) through the bank port, PC/Z :=
/// oc(A). `pc_at` is the DTCB word address (A afterwards reads the
/// incremented PC alias at pc_at+1). Returns (l', bbank', z', a_after').
#[inline]
fn dtcb(a: u16, l: u16, c6: u16, pc_at: u16) -> (u16, u16, u16, u16) {
    let l2 = wr15(rd15(c6));
    let c6n = bb_port_read(wr15(l));
    let z = wr15(a);
    (l2, c6n, z, rd15(pc_at + 1))
}

/// Result of [`wait2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait2Out {
    pub a: u16,
    pub q: u16,
    /// C(0o26) TIME3 after the XCH arm (seed passes through on other legs).
    pub time3: u16,
    /// C(0o62) WAITBANK after the opening `TS WAITBANK`.
    pub waitbank: u16,
    /// C(0o7) after the closing `EXTEND / QXCH 7` (gets old Q; only the
    /// fall-through leg reaches it).
    pub cell7: u16,
    pub z: u16,
    pub steps: u8,
}

/// `WAIT2` @window b01:0o3232 (WAITLIST.agc): the T3/TASKOVER list-scan head.
/// `TS WAITBANK / CA Q / EXTEND BZMF WAITPOOH / CS TIME3 / AD BIT8 / CCS A /
/// AD OCT40001 / CS A / AD OCT40201 / AD Q / CCS A / AD LST1 / TCF WTLST5 /
/// TCF +2 / CS Q / AD POS1/2 / AD POS1/2 / XCH TIME3 / AD NEGMAX / AD Q /
/// EXTEND QXCH 7` then falls into WTLST4. Pool operands are live cells
/// (BIT8 0o4744, OCT40001 0o6112, OCT40201 0o3371, POS1/2 0o4736, NEGMAX
/// 0o4735, cell 7). Legs: BZMF -> WAITPOOH 0o3524 (no Q park); TCF -> WTLST5
/// 0o3311; fall-through -> WTLST4 0o3261. ragc `QXCH 7` = EXTEND QXCH with
/// kaddr_ram 0o7: Q <-> C(7) through s15 ports.
#[allow(clippy::too_many_arguments)]
pub fn wait2(
    a_in: u16,
    q_in: u16,
    time3: u16,
    bit8: u16,
    oct40001: u16,
    oct40201: u16,
    pos12: u16,
    negmax: u16,
    cell7: u16,
    lst1_0: u16,
) -> Wait2Out {
    let mut steps: u8 = 1;
    let (a1, waitbank, skip) = ts_cell(a_in);
    let mut a = a1;
    if !skip {
        a = ca_cell(q_in); // CA Q (cell 2)
        steps += 1; // ragc TS skip consumes NO step for the skipped word
    }
    steps += 1; // EXTEND
    // EXTEND/BZMF WAITPOOH: ragc reads REG_A RAW; jumps unless 0 < A < 0o8000.
    if !(a > 0 && a < 0x2000) {
        steps += 1;
        return Wait2Out {
            a,
            q: q_in,
            time3,
            waitbank,
            cell7,
            z: 0o3524,
            steps,
        };
    }
    steps += 1;
    a = cs_cell(time3); // CS TIME3
    a = ad_cell(a, bit8); // AD BIT8 pool
    steps += 2;
    let (a2, sk) = ccs4(a);
    a = a2;
    steps += 1;
    match sk {
        0 => {
            a = ad_cell(a, oct40001); // AD OCT40001 (pool 0o6112)
            a = cs_cell(a); // CS A
            steps += 2;
        }
        1 => {
            a = cs_cell(a); // +0 arm skips the AD, lands on CS A
            steps += 1;
        }
        2 => {}  // negative: straight to AD OCT40201
        _ => {
            // -0 arm skips AD/CS/AD40201 too (A := 0, lands on AD Q)
            a = ad_cell(a, q_in);
            steps += 1;
        }
    }
    // (the -0 arm already did AD Q; the others need AD OCT40201 then AD Q)
    if sk != 3 {
        a = ad_cell(a, oct40201);
        a = ad_cell(a, q_in);
        steps += 2;
    }
    // CCS A #2: test TD - T1 + 1.
    let (a3, sk2) = ccs4(a);
    a = a3;
    steps += 1;
    if sk2 == 0 {
        a = ad_cell(a, lst1_0); // AD LST1 (cell 0o1400, EBANK window)
        steps += 1;
    }
    if sk2 <= 1 {
        // +0/positive arms end on `TCF WTLST5`.
        steps += 1;
        return Wait2Out {
            a,
            q: q_in,
            time3,
            waitbank,
            cell7,
            z: 0o3311,
            steps,
        };
    }
    if sk2 == 2 {
        steps += 1; // negative arm lands on the `TCF 0o3251` word itself
    }
    // CS Q / AD POS1/2 x2 / XCH TIME3 / AD NEGMAX / AD Q / EXTEND / QXCH 7.
    a = cs_cell(q_in);
    a = ad_cell(a, pos12);
    a = ad_cell(a, pos12);
    let (a4, time3n) = xch_cell(a, time3);
    a = a4;
    a = ad_cell(a, negmax);
    a = ad_cell(a, q_in);
    let cell7n = wr15(q_in);
    let qn = rd15(cell7);
    steps += 8;
    Wait2Out {
        a,
        q: qn,
        time3: time3n,
        waitbank,
        cell7: cell7n,
        z: 0o3261,
        steps,
    }
}

/// Result of [`wtlst4`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wtlst4Out {
    pub a: u16,
    pub l: u16,
    pub lst1: [u16; 8],
    pub lst2: [u16; 18],
    pub z: u16,
    pub steps: u8,
}

/// `WTLST4` @window b01:0o3261: shuffle head. Eight `XCH LST1+i` swap the
/// scan delta down the list; `CA WAITADR / INDEX Q / TCF +1` re-enters the
/// nine-`DXCH LST2+2i` 2CADR cascade at pair C(Q) (folded target 0o3274 +
/// C(Q); `entry` mirrors the same fold for the XCH head when reached from a
/// `WTLST2` insertion). `AD ENDTASK / EXTEND BZF LVWTLIST / TCF WTABORT`.
/// `endtask` is the live C(0o5236). ragc: XCH words 0574xx mask to kaddr_ram
/// 14xx; the DXCH pairs are cells (0o1410+2j, 0o1411+2j).
#[allow(clippy::too_many_arguments)]
pub fn wtlst4(
    a_in: u16,
    l_in: u16,
    c_q: u16,
    entry: u8,
    lst1_in: [u16; 8],
    lst2_in: [u16; 18],
    waitadr: u16,
    endtask: u16,
) -> Wtlst4Out {
    let mut a = a_in;
    let mut l = l_in;
    let mut lst1 = lst1_in;
    let mut lst2 = lst2_in;
    let mut steps: u8 = 0;
    for i in entry as usize..8 {
        let (na, stored) = xch_cell(a, lst1[i]);
        lst1[i] = stored;
        a = na;
        steps += 1;
    }
    a = ca_cell(waitadr); // CA WAITADR (cell 0o63)
    steps += 2; // CA + INDEX Q
    steps += 1; // TCF +1 (folded target 0o3274 + C(Q))
    if c_q <= 9 {
        for j in c_q as usize..9 {
            let (na, nl, w0, w1) = dxch_pair(a, l, lst2[2 * j], lst2[2 * j + 1]);
            lst2[2 * j] = w0;
            lst2[2 * j + 1] = w1;
            a = na;
            l = nl;
            steps += 1;
        }
    }
    if c_q <= 9 {
        a = ad_cell(a, endtask); // AD ENDTASK (fixed cell 0o5236)
        steps += 1;
    }
    steps += 2; // EXTEND + BZF LVWTLIST (ragc: EXTEND is its own step)
    if a == 0 || a == 0xFFFF {
        return Wtlst4Out {
            a,
            l,
            lst1,
            lst2,
            z: 0o5215,
            steps,
        };
    }
    Wtlst4Out {
        a,
        l,
        lst1,
        lst2,
        z: 0o3364, // TCF WTABORT
        steps: steps + 1,
    }
}

/// Result of [`wtlst5`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wtlst5Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `WTLST5` @window b01:0o3311: the eight-arm insertion-time comparison
/// ladder. Arms 1..7 (base 0o3311 + 6(n-1)) run `CCS A / AD LST1+n /
/// TCF next / AD ONE / TC WTLST2 / OCT n`: positive shifts the scan time
/// into the next arm, +0 drops straight to it, negative/-0 insert (Q parked
/// on the arm's OCT cell). The eighth arm @0o3363 ends in `TC FILLED`
/// (park cell 0o3365) or the OCT 10 fallback @0o3370. `one` is the live
/// C(0o4753) pool cell; `lst1`[n] is the live C(0o1400+n).
#[must_use]
pub fn wtlst5(a_in: u16, lst1: [u16; 8], one: u16) -> Wtlst5Out {
    let mut a = a_in;
    let mut steps: u8 = 0;
    for n in 1..8usize {
        let base = 0o3311 + 6 * (n - 1);
        let (na, sk) = ccs4(a);
        a = na;
        steps += 1;
        match sk {
            0 => {
                a = ad_cell(a, lst1[n]);
                steps += 2; // AD + TCF next
            }
            1 => steps += 1, // TCF next
            2 => {
                a = ad_cell(a, one);
                steps += 2; // AD ONE + TC WTLST2
                return Wtlst5Out {
                    a,
                    q: (base + 5) as u16,
                    z: 0o3375,
                    steps,
                };
            }
            _ => {
                steps += 1; // TC WTLST2
                return Wtlst5Out {
                    a,
                    q: (base + 5) as u16,
                    z: 0o3375,
                    steps,
                };
            }
        }
    }
    // eighth arm @0o3363
    let (na, sk) = ccs4(a);
    a = na;
    steps += 1;
    match sk {
        0 => Wtlst5Out {
            a,
            q: 0o3365,
            z: 0o3372, // TC FILLED
            steps: steps + 1,
        },
        1 => {
            steps += 1; // TCF 0o3366
            a = ad_cell(a, one);
            steps += 2; // AD ONE + TC WTLST2
            Wtlst5Out {
                a,
                q: 0o3370,
                z: 0o3375,
                steps,
            }
        }
        2 => {
            a = ad_cell(a, one);
            steps += 2;
            Wtlst5Out {
                a,
                q: 0o3370,
                z: 0o3375,
                steps,
            }
        }
        _ => Wtlst5Out {
            a,
            q: 0o3370,
            z: 0o3375,
            steps: steps + 1,
        },
    }
}

/// Result of [`wtlst2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wtlst2Out {
    pub a: u16,
    pub q: u16,
    pub waittemp: u16,
    /// C(0o1377+n) after the indexed `ADS LST1 - 1` (list slot shifted).
    pub slot: u16,
    pub z: u16,
    pub steps: u8,
}

/// `WTLST2` @window b01:0o3375: the waitlist insert leg. `TS WAITTEMP /
/// INDEX Q / CAF <parked OCT n>` reads the slot count from the cell Q was
/// parked on (rope word 030000 + C(Q)); `TS Q` makes it live; `CA ONE /
/// AD WAITTEMP / INDEX Q / ADS LST1-1` shifts list slot n by ONE; `CS
/// WAITTEMP / INDEX Q / TCF WTLST4` re-enters the shuffle at LST1+n.
/// `slot_in` is the live C(0o1377+n).
pub fn wtlst2(
    a_in: u16,
    octn: u16,
    one: u16,
    slot_in: u16,
) -> Wtlst2Out {
    let mut steps: u8 = 1;
    let (a1, waittemp, skip) = ts_cell(a_in);
    let mut a = if skip {
        steps += 1; // INDEX skipped; CAF 0 then re-reads cell 0 (A itself)
        ca_cell(a1)
    } else {
        steps += 2; // INDEX Q + CAF <parked cell> reads the OCT constant
        rd15(octn)
    };
    let q = wr15(a); // TS Q
    steps += 1;
    a = ca_cell(one); // CA ONE
    a = ad_cell(a, waittemp); // AD WAITTEMP
    steps += 2;
    let (a2, stored) = ads_cell(a, slot_in); // INDEX Q + ADS LST1-1
    let _ = a2; // ADS's A result is overwritten by the CS WAITTEMP below
    steps += 2;
    a = cs_cell(waittemp); // CS WAITTEMP
    steps += 1;
    let z = 0o3261 + (q & 0o7777); // INDEX Q + folded TCF WTLST4
    steps += 2; // INDEX word + TCF
    Wtlst2Out {
        a,
        q,
        waittemp,
        slot: stored,
        z,
        steps,
    }
}

/// Result of [`wtabort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WtabortOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `WTABORT` @window b01:0o3364: entry is one word, `TC FILLED` (Q parks on
/// 0o3365). The `+2` leg (reached from `WTLST5`'s +0/negative arms via the
/// `TCF +2` at arm eight) runs `AD ONE / TC WTLST2`, parking Q on the OCT 10
/// cell 0o3370. `one` is the live C(0o4753).
#[must_use]
pub fn wtabort(a_in: u16, one: u16, shifted: bool) -> WtabortOut {
    if shifted {
        let a = ad_cell(a_in, one);
        return WtabortOut {
            a,
            q: 0o3370,
            z: 0o3375,
            steps: 2,
        };
    }
    WtabortOut {
        a: a_in,
        q: 0o3365,
        z: 0o3372,
        steps: 1,
    }
}

/// Result of [`filled`] / [`lvwtlist`] / [`longrtrn`]: DXCH-pair leg plus a
/// DTCB tail (or TC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoohOut {
    pub a: u16,
    pub l: u16,
    /// C(0o61)/C(0o62) (or LONGEXIT pair) after the DXCH.
    pub pair: [u16; 2],
    /// C(0o6) BBANK after the DTCB bank-port re-encode (pair legs only).
    pub bbank: u16,
    pub z: u16,
    pub steps: u8,
}

/// `FILLED` @window b01:0o3372: `DXCH WAITEXIT` (pair 0o61/0o62 — cell 0o62
/// is the WAITBANK alias) then `TC 0o5706` (NOQRSM — no Q park; Q keeps the
/// parked value from the TC into FILLED, which the harness models by seeding
/// REG_Q itself; the port reports the park cell 0o3374 that ragc's `TC`
/// *word* would have parked... ragc `tc` DOES park Q := own+1). One TC, so
/// Q := 0o3374 and Z := 0o5706.
#[must_use]
pub fn filled(a_in: u16, l_in: u16, wx1: u16, wx2: u16) -> PoohOut {
    let (a, l, w0, w1) = dxch_pair(a_in, l_in, wx1, wx2);
    PoohOut {
        a,
        l,
        pair: [w0, w1],
        bbank: 0,
        z: 0o5706,
        steps: 2,
    }
}

/// Result of [`lvwtlist`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LvwtlistOut {
    pub a: u16,
    pub l: u16,
    pub pair: [u16; 2],
    pub bbank: u16,
    /// IR to execute = C(z) — harness reads the live cell.
    pub next_ir: u16,
    pub z: u16,
    pub steps: u8,
}

/// `LVWTLIST` @fixed 0o5215: live-list re-entry — `DXCH WAITEXIT / AD TWO /
/// DTCB`. `two` is the live pool cell C(0o4752) (OPAQUE, code-image read);
/// `c6` the live BBANK; `next_ir` must be C(z) from the harness (z is the
/// list cadr the DXCH just installed as PC). DTCB = DXCH of reg cells 5/6,
/// PC/Z := oc(A) after the AD (`getcadr` semantics).
#[must_use]
pub fn lvwtlist(a_in: u16, l_in: u16, wx1: u16, wx2: u16, two: u16, c6: u16, next_ir: u16) -> LvwtlistOut {
    let (a1, l1, w0, w1) = dxch_pair(a_in, l_in, wx1, wx2);
    let a2 = ad_cell(a1, two); // AD TWO
    let (l2, bbank, z, a_after) = dtcb(a2, l1, c6, 0o5217);
    LvwtlistOut {
        a: a_after,
        l: l2,
        pair: [w0, w1],
        bbank,
        next_ir,
        z,
        steps: 3,
    }
}

/// Result of [`t3rupt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct T3ruptOut {
    pub a: u16,
    pub q: u16,
    /// C(0o16) BANKRUPT after `TS`.
    pub bankrupt: u16,
    /// C(0o12) QRUPT after `EXTEND QXCH QRUPT`.
    pub qrupt: u16,
    pub z: u16,
    pub steps: u8,
}

/// `T3RUPT` @window b01:0o3410: `EXTEND ROR SUPERBNK / TS BANKRUPT / EXTEND
/// QXCH QRUPT`, falling into T3RUPT2. The ROR ORs the live channel-7
/// SUPERBNK latch into A (ragc n = se(A) | (io & 0o77777) re-encoded); the
/// QXCH parks the caller's Q (holding the vector-return PC) into cell 0o12
/// and loads Q with the old BANKRUPT... precisely: Q <-> C(12) through the
/// s15 ports. A TS overflow skips only the duplicate EXTEND word (the QXCH
/// word 022012 self-decodes extended in ragc), so behaviour is unchanged.
#[must_use]
pub fn t3rupt(a_in: u16, q_in: u16, io7: u16, qrupt_seed: u16) -> T3ruptOut {
    let a1 = rd15(wr15(a_in) | (io7 & 0o77777));
    let (a2, bankrupt, _skip) = ts_cell(a1);
    let q = rd15(qrupt_seed);
    let qrupt = wr15(q_in);
    T3ruptOut {
        a: a2,
        q,
        bankrupt,
        qrupt,
        z: 0o3415,
        steps: 5, // EXTEND, ROR, TS, EXTEND, QXCH (EXTEND is its own step)
    }
}

/// Result of [`t3rupt2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct T3rupt2Out {
    pub a: u16,
    pub l: u16,
    pub lst1: [u16; 8],
    pub lst2: [u16; 18],
    pub time3: u16,
    pub ruptagn: u16,
    pub io7: u16,
    pub bbank: u16,
    pub next_ir: u16,
    pub z: u16,
    pub steps: u8,
}

/// `T3RUPT2` @window b01:0o3415: the list commit. `CA NEG1/2 / XCH LST1+7
/// .. LST1 / AD POSMAX / ADS TIME3` rotate the scan times; double `TS
/// RUPTAGN` bracketing `CS ZERO` sets RUPTAGN = -0 when any slot was
/// pending (ragc: the first TS's overflow skips the CS ZERO word — the test
/// vectors avoid the second TS overflowing; ragc would skip the following
/// EXTEND word there and decode 045237 as plain CS, a quirk the ports
/// documents rather than vectorizes). Then `EXTEND DCS ENDTASK` / nine
/// `DXCH LST2+2i` descending (pairs (1410,1411)..(1430,1431)) / `XCH L /
/// EXTEND WRITE SUPERBNK / XCH L / DTCB`. Pool operands: neg12 C(0o4734),
/// posmax C(0o4733), zero C(0o4755), endtask pair C(0o5236)/C(0o5237).
#[allow(clippy::too_many_arguments)]
pub fn t3rupt2(
    lst1_in: [u16; 8],
    lst2_in: [u16; 18],
    _l_seed: u16, // dead: the EXTEND DCS ENDTASK overwrites L before use
    neg12: u16,
    posmax: u16,
    zero: u16,
    time3_seed: u16,
    endtask: [u16; 2],
    c6: u16,
    next_ir: u16,
) -> T3rupt2Out {
    let mut a = ca_cell(neg12); // CA NEG1/2 (pool 0o4734)
    let mut lst1 = lst1_in;
    let mut lst2 = lst2_in;
    let mut steps: u8 = 1;
    for j in (0..8).rev() {
        let (na, stored) = xch_cell(a, lst1[j]); // XCH LST1+7-j
        lst1[j] = stored;
        a = na;
        steps += 1;
    }
    a = ad_cell(a, posmax); // AD POSMAX
    let (a1, time3) = ads_cell(a, time3_seed); // ADS TIME3
    a = a1;
    steps += 2;
    let (a2, _c332a, skip) = ts_cell(a); // TS RUPTAGN
    a = a2;
    steps += 1;
    if !skip {
        a = cs_cell(zero); // CS ZERO
        steps += 1;
    }
    let (a3, ruptagn, _skip2) = ts_cell(a); // TS RUPTAGN
    let _ = a3; // DCS below overwrites A with the ENDTASK complement
    steps += 3; // TS + EXTEND + DCS ENDTASK
    let (a4, mut l) = dcs_pair(endtask[0], endtask[1]);
    a = a4;
    for j in (0..9).rev() {
        // DXCH LST2+16D .. LST2 descending
        let (na, nl, w0, w1) = dxch_pair(a, l, lst2[2 * j], lst2[2 * j + 1]);
        lst2[2 * j] = w0;
        lst2[2 * j + 1] = w1;
        a = na;
        l = nl;
        steps += 1;
    }
    let (a5, lc1) = xch_cell(a, l); // XCH L (live L from the DXCH cascade)
    a = a5;
    steps += 2; // EXTEND + WRITE SUPERBNK
    let io7 = wr15(a);
    let (a6, lc2) = xch_cell(a, lc1); // XCH L
    a = a6;
    steps += 1;
    let (l2, bbank, z, a_after) = dtcb(a, lc2, c6, 0o3452);
    steps += 1; // the DTCB word itself
    T3rupt2Out {
        a: a_after,
        l: l2,
        lst1,
        lst2,
        time3,
        ruptagn,
        io7,
        bbank,
        next_ir,
        z,
        steps: steps + 1,
    }
}

/// Result of [`lngcall2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lngcall2Out {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    /// C(0o1434)/C(0o1435) LONGEXIT pair after TS/LXCH.
    pub longexit: [u16; 2],
    pub z: u16,
    pub steps: u8,
}

/// `LNGCALL2` @window b01:0o3453: LONGCALL return-address setup. `LXCH
/// LONGEXIT+1` (ragc LXCH kaddr_ram 0o1435: L <-> C(1435)) saves the return
/// bank; `CA TWO / ADS Q` folds the 2CADR offset (two words past the TC)
/// into the parked Q and re-parks it; `TS LONGEXIT` stores the return PC.
/// `CA LONGTIME / CCS A` validates the delta hi word: positive -> `TCF
/// LONGCYCL`; +0 -> `TCF +2` re-checks the lo word at 0o3464 (`CA
/// LONGTIME+1 / EXTEND BZMF LONGPOOH`, BZMF-aborts on <=0 else falls into
/// LONGCYCL at 0o3467); negative -> `TCF LONGPOOH`. ragc TS overflow skips
/// the `CA LONGTIME` word (A keeps the clamped TS value). `two` is the live
/// pool cell C(0o4752).
pub fn lngcall2(
    l_in: u16,
    q_in: u16,
    le1435: u16,
    two: u16,
    lt1152: u16,
    lt1153: u16,
) -> Lngcall2Out {
    let mut steps: u8 = 1;
    let l = rd15(le1435); // LXCH LONGEXIT+1
    let le1435n = wr15(l_in);
    let a1 = ca_cell(two); // CA TWO
    let a2 = s16a(a1, q_in); // ADS Q
    let q = wr15(a2);
    steps += 2;
    let (a3, le1434, skip) = ts_cell(a2); // TS LONGEXIT
    let mut a = if skip {
        a3 // overflow skipped the CA LONGTIME word
    } else {
        steps += 1;
        ca_cell(lt1152) // CA LONGTIME
    };
    steps += 1;
    let (a4, sk) = ccs4(a);
    a = a4;
    steps += 1; // the CCS word itself
    match sk {
        0 => Lngcall2Out {
            a,
            l,
            q,
            longexit: [le1434, le1435n],
            z: 0o3467, // TCF LONGCYCL
            steps: steps + 1,
        },
        1 | 3 => {
            // +0 lands on `TCF +2` (one more step); -0 drops on CA +1.
            if sk == 1 {
                steps += 1;
            }
            steps += 1; // CA LONGTIME+1
            let a5 = ca_cell(lt1153);
            steps += 2; // EXTEND + BZMF
            // ragc bzmf tests the RAW register value (a -0 cell CA's to 0xFFFF).
            Lngcall2Out {
                a: a5,
                l,
                q,
                longexit: [le1434, le1435n],
                z: if a5 > 0 && a5 < 0x8000 { 0o3467 } else { 0o3522 },
                steps,
            }
        }
        _ => Lngcall2Out {
            a,
            l,
            q,
            longexit: [le1434, le1435n],
            z: 0o3522, // TCF LONGPOOH (negative delta hi)
            steps: steps + 1,
        },
    }
}

/// Result of [`lasttime`] / [`muchtime`]: the CA/ADS leg plus the parked
/// 2CADR Q, final Z and step count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CycleLegOut {
    pub a: u16,
    /// C(0o1153) after the ADS (0 for legs without one).
    pub lt_lo: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `LASTTIME` @window b01:0o3502: `CA BIT14 / ADS LONGTIME+1 / TC WAITLIST`
/// — put the 1.25 min back for the next cycle; Q parks on the 2CADR cell
/// 0o3505 (`GETCADR` entry + bank). `bit14` is the live pool cell C(0o4736).
#[must_use]
pub fn lasttime(bit14: u16, lt_lo_in: u16) -> CycleLegOut {
    let a = ca_cell(bit14);
    let (a, lt_lo) = ads_cell(a, lt_lo_in);
    CycleLegOut {
        a,
        lt_lo,
        q: 0o3505,
        z: 0o5203,
        steps: 3,
    }
}

/// `MUCHTIME` @window b01:0o3512: `CA BIT14 / TC WAITLIST` — over the slice,
/// re-queue with Q parked on the LONGCYCL 2CADR cell 0o3514. The trailing
/// `TCF LONGRTRN` at 0o3516 is dead code after the TC.
#[must_use]
pub fn muchtime(bit14: u16) -> CycleLegOut {
    let a = ca_cell(bit14);
    CycleLegOut {
        a,
        lt_lo: 0,
        q: 0o3514,
        z: 0o5203,
        steps: 2,
    }
}

/// `LONGRTRN` @window b01:0o3507: `CA TSKOVCDR / DXCH LONGEXIT / DTCB` —
/// first LONGCALL exit goes to the caller (cadr swapped in from LONGEXIT),
/// every later pass takes the fresh TSKOVCDR GENADR TASKOVER word.
#[must_use]
pub fn longrtrn(l_in: u16, tsokov: u16, le: [u16; 2], c6: u16, next_ir: u16) -> LvwtlistOut {
    let a1 = ca_cell(tsokov); // CA TSKOVCDR (cell 0o3521)
    let (a2, l1, w0, w1) = dxch_pair(a1, l_in, le[0], le[1]);
    let (l2, bbank, z, a_after) = dtcb(a2, l1, c6, 0o3511);
    LvwtlistOut {
        a: a_after,
        l: l2,
        pair: [w0, w1],
        bbank,
        next_ir,
        z,
        steps: 3,
    }
}

// --- EXTENDED_VERBS.agc (SUPERBANK bank 0o43: write_io ch7 0o100 unshifted
//     + FBANK cell 0o4 := 0o33<<10, so window fetch reads row 35) ------------

/// Result of the EXTENDED VERB guard/helper legs: final raw A, parked Q, the
/// PC ragc would fetch next (after a TC/TCF/BZF the `z` cell is a live read —
/// several targets sit outside ragc's memory map and read back as 0), and
/// executed instruction steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerbLegOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `CHKPOOH` @b43:0o2121: `CA MODREG / EXTEND / BZF TCQ / TC ALM/END` —
/// refuse the extended verb unless MODE is registered. ragc `bzf` jumps on
/// raw A == 0 **or** -0 (0xFFFF), and the TCQ target cell 0o6745 lies beyond
/// ragc's memory map, so the next fetch reads 0. The data word `OCT 24100`
/// at 0o2125 doubles as OC24100 for `TESTXACT`'s MASK (live cell read).
#[must_use]
pub fn chkpooh(modreg: u16, q_in: u16) -> VerbLegOut {
    let a = ca_cell(modreg);
    if a == 0 || a == 0xFFFF {
        VerbLegOut {
            a,
            q: q_in,
            z: 0o6745,
            steps: 3,
        }
    } else {
        VerbLegOut {
            a,
            q: 0o2125,
            z: 0o2116,
            steps: 4,
        }
    }
}

/// `CKMODCAD` @b43:0o2436 (word-identical to Comanche055): `CA MODECADR /
/// EXTEND / BZF TCQ / TC ALM/END`. Same ragc -0 BZF arm as [`chkpooh`].
#[must_use]
pub fn ckmodcad(modecadr: u16, q_in: u16) -> VerbLegOut {
    let a = ca_cell(modecadr);
    if a == 0 || a == 0xFFFF {
        VerbLegOut {
            a,
            q: q_in,
            z: 0o6745,
            steps: 3,
        }
    } else {
        VerbLegOut {
            a,
            q: 0o2442,
            z: 0o2116,
            steps: 4,
        }
    }
}

/// `OP/INERT` @b43:0o2203: `CS OCT24 / AD NOUNREG / EXTEND / BZF TCQ /
/// AD RRIMUDIF / EXTEND / BZF Q+1 / TC ALM/END`. Luminary restructured this
/// from Comanche's `INCR Q / AD OPIMDIFF` shape. ragc quirk: OCT24 lives at
/// code cell 0o6007, *beyond* ragc's fixed-window end (0o5777), so the CS
/// operand reads 0 and A starts at 0o177777 whatever the seed. RRIMUDIF
/// (0o2213, DEC -52) is a window cell read through the fbank 0o33 superbunk.
#[must_use]
pub fn op_inert(oct24: u16, nounreg: u16, rrimudif: u16, q_in: u16) -> VerbLegOut {
    let a = s16a(cs_cell(oct24), rd15(nounreg));
    if a == 0 || a == 0xFFFF {
        return VerbLegOut {
            a,
            q: q_in,
            z: 0o6745,
            steps: 4,
        };
    }
    let a = s16a(a, rd15(rrimudif));
    if a == 0 || a == 0xFFFF {
        return VerbLegOut {
            a,
            q: q_in,
            z: 0o6742,
            steps: 7,
        };
    }
    VerbLegOut {
        a,
        q: 0o2213,
        z: 0o2116,
        steps: 8,
    }
}

/// Result of [`testxact`]: legs terminate at a TC word, `z` = next fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestxactOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    /// C(0o155) after the leg (the 0o155 seed passes through on legs that
    /// miss the TS; the store itself is always `wr15(a)`).
    pub cell155: u16,
    /// C(0o1043) after the leg: the `TS EXTVBACT` store (TS E word 55043
    /// lands on 0o1043 through ragc's 0o1777 RAM-k mask); seed passes
    /// through on legs that never reach 0o2105.
    pub extvbact: u16,
    pub steps: u8,
}

/// `TESTXACT` @b43:0o2076, `SETXTACT` @0o2105 (`entry = 5`, A from caller)
/// and the `CCS NEWJOB` tail @0o2113 (`entry = 0o15`):
/// `CCS EXTVBACT / TC ALM/END / CA FLAGWRD4 / MASK OC24100 / CCS A /
/// TC ALM/END / CAF OCT25 / TS EXTVBACT / CA Q / TS MPAC+1 / CS TWO /
/// TC NVSUB` (+ tail `CCS NEWJOB / TC CHANG1 / TC MPAC+1`).
/// ragc notes: all CCS skips are own+1+skip, including the -0 -> own+4
/// re-test arms; `TS EXTVBACT` is a TS **E**-variant word (55043) and ragc
/// masks store operands with `DATA_MASK_RAM` (0o1777), so it stores to the
/// live RAM cell 0o1043 (the very cell the head CCS reads). `TS MPAC+1`
/// (0o155), both stores, clamps and overflow skips are modeled. Cell 0o67
/// (NEWJOB) CCS reads through the normal RAM path (the real-hardware
/// nightwatch counter bump has no ragc cell effect).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn testxact(
    a_in: u16,
    q_in: u16,
    extvbact: u16,
    flagwrd4: u16,
    oc24100: u16,
    oct25: u16,
    two: u16,
    newjob: u16,
    c155: u16,
    entry: u8,
) -> TestxactOut {
    let mut a = a_in;
    let mut cell155 = c155;
    let mut extvbact_cell = extvbact; // C(0o1043), seed passes through
    let mut steps: u8 = 0;
    let mut pc: u16 = match entry {
        0 => {
            let (na, sk) = ccs4(rd15(extvbact));
            a = na;
            steps = 1;
            0o2077 + u16::from(sk)
        }
        5 => 0o2105,
        _ => 0o2113,
    };
    loop {
        match pc {
            0o2077 => {
                return TestxactOut {
                    a,
                    q: 0o2100,
                    z: 0o2116,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            0o2100 => {
                a = ca_cell(flagwrd4);
                steps += 1;
                pc = 0o2101;
            }
            0o2101 => {
                a = mask_mem(a, oc24100);
                steps += 1;
                pc = 0o2102;
            }
            0o2102 => {
                let (na, sk) = ccs4(a);
                a = na;
                steps += 1;
                pc = 0o2103 + u16::from(sk);
            }
            0o2103 => {
                return TestxactOut {
                    a,
                    q: 0o2104,
                    z: 0o2116,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            0o2104 => {
                a = ca_cell(oct25);
                steps += 1;
                pc = 0o2105;
            }
            0o2105 => {
                // TS EXTVBACT: word 55043 is the TS **E** variant; ragc
                // masks `ts` operands with DATA_MASK_RAM (0o1777), so
                // 0o5043 lands on cell 0o1043 — the *same* live RAM cell the
                // head CCS read. Store always lands; clamp arms rewrite A.
                let (na, st, sk) = ts_cell(a);
                a = na;
                extvbact_cell = st;
                steps += 1;
                pc = 0o2106 + u16::from(u8::from(sk));
            }
            0o2106 => {
                a = q_in; // CA Q (raw 16-bit register read)
                steps += 1;
                pc = 0o2107;
            }
            0o2107 => {
                let (na, st, sk) = ts_cell(a);
                a = na;
                cell155 = st;
                steps += 1;
                pc = 0o2110 + u16::from(u8::from(sk));
            }
            0o2110 => {
                a = cs_cell(two);
                steps += 1;
                pc = 0o2111;
            }
            0o2111 => {
                return TestxactOut {
                    a,
                    q: 0o2112,
                    z: 0o4154,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            0o2112 => {
                return TestxactOut {
                    a,
                    q: 0o2113,
                    z: 0o2113,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            0o2113 => {
                let (na, sk) = ccs4(rd15(newjob));
                a = na;
                steps += 1;
                pc = 0o2114 + u16::from(sk);
            }
            0o2114 => {
                // TC CHANG1 (word 05122: fixed-bank cell, full 12-bit data).
                return TestxactOut {
                    a,
                    q: 0o2115,
                    z: 0o5122,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            0o2115 => {
                return TestxactOut {
                    a,
                    q: 0o2116,
                    z: 0o155,
                    cell155,
                    extvbact: extvbact_cell,
                    steps: steps + 1,
                }
            }
            // CCS NEWJOB negative / -0 arms land mid ALM/END (0o2116) or
            // GOPIN (0o2117): boundary, word not executed here.
            z => {
                return TestxactOut {
                    a,
                    q: q_in,
                    z,
                    cell155,
                    extvbact: extvbact_cell,
                    steps,
                }
            }
        }
    }
}

/// `RDRUSECK` @b43:0o2700 (new in Luminary, no Comanche055 counterpart):
/// DSKY-redundancy guards on FLAGWRD3/5/7/11 masked against the pool words
/// NR29FBIT/R77FLBIT 0o4741, V37FLBIT 0o4746, LRBYBIT 0o4735. All CCS skips
/// are own+1+skip. The `TCF CHECKRR` word 12720 is plain op1-TCF (no EXTEND
/// arms it). The `BZF ALM/END` word is 12116 — EXTEND-armed, so ragc decodes
/// it as BZF with 12-bit target 0o2116 (the ALM/END cell itself); a
/// non-jump falls through to the CHECKRR head 0o2720 (leg stops there, the
/// CHECKRR root models the body).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn rdruseck(
    q_in: u16,
    f3: u16,
    f5: u16,
    f7: u16,
    f11: u16,
    nr29: u16,
    r77: u16,
    v37: u16,
    lrby: u16,
) -> VerbLegOut {
    let mut a = cs_cell(f3);
    let mut steps: u8 = 1;
    a = mask_mem(a, nr29);
    steps += 1;
    let (na, sk) = ccs4(a);
    a = na;
    steps += 1;
    let mut pc = 0o2703 + u16::from(sk);
    loop {
        match pc {
            0o2703 => {
                return VerbLegOut {
                    a,
                    q: 0o2704,
                    z: 0o2116,
                    steps: steps + 1,
                }
            }
            0o2704 => {
                a = ca_cell(f5);
                steps += 1;
                pc = 0o2705;
            }
            0o2705 => {
                a = mask_mem(a, r77);
                steps += 1;
                pc = 0o2706;
            }
            0o2706 => {
                let (na, sk2) = ccs4(a);
                a = na;
                steps += 1;
                pc = 0o2707 + u16::from(sk2);
            }
            0o2707 => {
                return VerbLegOut {
                    a,
                    q: 0o2710,
                    z: 0o2116,
                    steps: steps + 1,
                }
            }
            0o2710 => {
                a = cs_cell(f7);
                steps += 1;
                pc = 0o2711;
            }
            0o2711 => {
                a = mask_mem(a, v37);
                steps += 1;
                pc = 0o2712;
            }
            0o2712 => {
                let (na, sk3) = ccs4(a);
                a = na;
                steps += 1;
                pc = 0o2713 + u16::from(sk3);
            }
            0o2713 => {
                // TCF CHECKRR parks no Q; z = 0o2720 is the live CHECKRR
                // head word.
                return VerbLegOut {
                    a,
                    q: q_in,
                    z: 0o2720,
                    steps: steps + 1,
                };
            }
            0o2714 => {
                a = ca_cell(f11);
                steps += 1;
                pc = 0o2715;
            }
            0o2715 => {
                a = mask_mem(a, lrby);
                steps += 1;
                pc = 0o2716;
            }
            0o2716 => {
                steps += 1; // EXTEND
                pc = 0o2717;
            }
            0o2717 => {
                steps += 1; // BZF ALM/END (word 12116, target cell 0o2116)
                return if a == 0 || a == 0xFFFF {
                    VerbLegOut {
                        a,
                        q: q_in,
                        z: 0o2116,
                        steps,
                    }
                } else {
                    // Non-jump: fall through and run the CHECKRR body.
                    VerbLegOut {
                        a,
                        q: q_in,
                        z: 0o2720,
                        steps,
                    }
                };
            }
            z => {
                return VerbLegOut {
                    a,
                    q: q_in,
                    z,
                    steps,
                }
            }
        }
    }
}

/// `CHECKRR` @b43:0o2720: `CS FLAGWRD1 / MASK TRACKBIT / CCS A / TC Q /
/// TC ALM/END`. The TC Q word's 12-bit data is 0o2 — Z lands on code cell
/// 0o2 and parks Q on 0o2724. Negative / -0 CCS arms skip past the body into
/// the VB64 root (`TC TESTXACT` @0o2725 / `CAF PRIO4` @0o2726): boundary
/// stops, words not executed.
#[must_use]
pub fn checkrr(q_in: u16, f1: u16, trackbit: u16) -> VerbLegOut {
    let mut a = cs_cell(f1);
    let mut steps: u8 = 1;
    a = mask_mem(a, trackbit);
    steps += 1;
    let (a, sk) = ccs4(a);
    steps += 1;
    match sk {
        0 => VerbLegOut {
            a,
            q: 0o2724,
            z: 0o0002,
            steps: steps + 1,
        },
        1 => VerbLegOut {
            a,
            q: 0o2725,
            z: 0o2116,
            steps: steps + 1,
        },
        2 => VerbLegOut {
            a,
            q: q_in,
            z: 0o2725,
            steps,
        },
        _ => VerbLegOut {
            a,
            q: q_in,
            z: 0o2726,
            steps,
        },
    }
}

/// `ALM/END` @b43:0o2116 (= `TERMEXTV` = `ENDEXTVB` EQUALS aliases):
/// `TC FALTON` — word 04364: Z := 0o4364 is a *fixed-window* cell
/// (FBANK-visible, live read 0o34745), Q parks on the GOPIN word 0o2117.
/// One step; the FALTON body is bank-0 window code handled elsewhere.
#[must_use]
pub fn almend(a_in: u16, q_in: u16) -> VerbLegOut {
    let _ = q_in;
    VerbLegOut {
        a: a_in,
        q: 0o2117,
        z: 0o4364,
        steps: 1,
    }
}

/// `GOPIN` @b43:0o2117: `TC POSTJUMP` — word 04635, Z := 0o4635 (the real
/// fixed-visible POSTJUMP head, live read 0o56002), Q parks on 0o2120
/// (`OCT 21051` word). One step.
#[must_use]
pub fn gopin(a_in: u16, q_in: u16) -> VerbLegOut {
    let _ = q_in;
    VerbLegOut {
        a: a_in,
        q: 0o2120,
        z: 0o4635,
        steps: 1,
    }
}

// ===========================================================================
// sw-12 batch (branch sw-12-sweep): WAITLIST/EXECUTIVE tails + FORCEONE +
// PINBALL faze legs. ROM-diffed in executive/verbs/servicer_differential.rs.
// ===========================================================================

/// Result of [`delayex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayexOut {
    pub z: u16,
    pub steps: u8,
}

/// `DELAYEX` @fixed 0o5235 (WAITLIST.agc): `TCF TASKOVER -2` — the WAITEXIT
/// target installed by VARDELAY/SVCT3X. ragc `tcf` never parks Q (only
/// `tc` does). One step; lands on TASKOVER-2 (0o5257), whose words fall
/// through into TASKOVER itself.
#[must_use]
pub fn delayex() -> DelayexOut {
    DelayexOut { z: 0o5257, steps: 1 }
}

/// Result of [`noqrsm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoqrsmOut {
    /// BB (cell 0o6) readback after `XCH BBANK`.
    pub bbank: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `NOQRSM` @fixed 0o5272 (WAITLIST.agc): `CA BANKRUPT / XCH BBANK`.
/// Standalone root (also the tail legs of the RESUME port's chain).
/// `bank_cell` = live C(0o16); `c6` = the live BB read-back entering XCH
/// (bank-register port view of the seed). 2 steps.
#[must_use]
pub fn noqrsm(bank_cell: u16, c6: u16) -> NoqrsmOut {
    let a1 = sign_extend(bank_cell); // CA BANKRUPT
    NoqrsmOut {
        bbank: bb_port_read(wr15(a1)), // XCH BBANK
        a: sign_extend(c6),            // A := old live BB word
        z: 0o5274,
        steps: 2,
    }
}

/// Result of [`noqbrsm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoqbrsmOut {
    pub a: u16,
    pub l: u16,
    pub arupt: u16,
    pub arupt1: u16,
    pub z: u16,
    pub steps: u8,
}

/// `NOQBRSM` @fixed 0o5274 (WAITLIST.agc): `DXCH ARUPT / RELINT / RESUME`.
/// Standalone root; ragc `dxch` uses pair (operand-1, operand) = (0o10,
/// 0o11) with the L block first; `RELINT` is cell-invisible; ragc `resume`
/// lands Z := C(0o15) - 1. 3 steps (one per instruction).
#[must_use]
pub fn noqbrsm(a_in: u16, l_in: u16, c10: u16, c11: u16, zrupt: u16) -> NoqbrsmOut {
    // ragc `dxch`: L leg first — C(k+1) := write_s16(old read_s16(REG_L))
    // = oc(se(raw-L-cell)) (the 16-bit L view, not the raw seed word).
    NoqbrsmOut {
        a: sign_extend(c10),                  // DXCH: A := se(C(ARUPT))
        l: wr15(sign_extend(c11)),            //     L := oc(se(C(ARUPT+1)))
        arupt: wr15(a_in),                    //     C(ARUPT)   := oc(old raw A)
        arupt1: wr15(sign_extend(l_in)),      //     C(ARUPT+1) := oc(se(old L))
        z: zrupt.wrapping_sub(1), // RESUME
        steps: 3,
    }
}

/// Result of [`spvacin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpvacinOut {
    pub newloc: u16,
    pub newloc1: u16,
    /// FB cell 0o4 read-back after `XCH FBANK`.
    pub fbank: u16,
    /// BB cell 0o6 read-back after the same bank-register update.
    pub bb_read: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SPVACIN` @fixed 0o5112 (EXECUTIVE.agc): `DXCH NEWLOC / CAF EXECBANK /
/// XCH FBANK / TCF FINDVAC2`. `DXCH` word operand 0o66 -> pair (0o65, 0o66)
/// (yaYUL emits operand+1). `CAF EXECBANK` is a plain CA of the fixed
/// constant word at 0o5163 (2CADR `0o2602`). `XCH FBANK` moves the bank
/// register: cell 0o4 re-encodes as `w & 0x7C00`, BB as
/// `(w & 0x7C00) | (ebank & 7)` with the live EB cell 0o3 as the source of
/// ebank. Stops at the windowed `TCF FINDVAC2` landing 0o2602 (banked
/// FINDVAC2 scan DEFER). 4 steps.
#[must_use]
pub fn spvacin(
    a_in: u16,
    l_in: u16,
    c65: u16,
    c66: u16,
    execb_word: u16,
    c4: u16,
    ecell: u16,
) -> SpvacinOut {
    let newloc = wr15(a_in); // DXCH pair, A leg (RAM cell: oc & 0o77777)
    let newloc1 = wr15(sign_extend(l_in)); // L leg: oc of the 16-bit L view
    let a2 = sign_extend(execb_word); // CAF EXECBANK (live constant)
    let w = wr15(a2);
    SpvacinOut {
        newloc,
        newloc1,
        fbank: w & 0x7C00,
        bb_read: (w & 0x7C00) | ((ecell >> 8) & 7),
        a: sign_extend(c4), // XCH FBANK: A := old live cell-4 word
        z: 0o2602,
        steps: 4,
    }
}

/// Result of [`spvac`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpvacOut {
    /// C(Q cell) after the closing `XCH Q`.
    pub q: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SPVAC` @fixed 0o5116 (EXECUTIVE.agc): `XCH Q / AD NEG2 / XCH Q /
/// TCF SPVACIN`. `NEG2` is the fixed constant word at cell 0o7751
/// (-2 ones-complement, live read). Q becomes the 2CADR pointer bumped
/// past the `TC SPVAC` word; A resumes as the old Q. Stops at the
/// SPVACIN landing 0o5112 ([`spvacin`] composes the tail). 4 steps.
#[must_use]
pub fn spvac(a_in: u16, q_in: u16, neg2_word: u16) -> SpvacOut {
    // ragc `xch` on Q (REG cell 0o2): cell := write_s16(2, oc(A)) — the
    // REG_Q arm is a RAW 16-bit write — and A := raw C(0o2) (read_s16 on
    // REG_Q skips sign-extension). ragc's `overflow_correction` treats bit
    // 14 as the sign (mirrored, never patched).
    let a1 = s16a(q_in, rd15(neg2_word)); // raw A after XCH Q, then AD NEG2
    SpvacOut {
        q: overflow_correction(a1), // closing XCH Q: C(0o2) := oc(A) raw
        a: overflow_correction(a_in), // A := old raw Q seed
        z: 0o5112,
        steps: 4,
    }
}

/// Result of [`chang1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chang1Out {
    /// C(Q cell) after `LXCH Q` (ragc `lxch` swaps the L reg, not A).
    pub qcell: u16,
    pub l: u16,
    /// BB cell 0o6 read-back after `XCH BBANK`.
    pub bbank: u16,
    /// FB cell 0o4 read-back after the same bank update.
    pub fbank: u16,
    /// EB cell 0o3 read-back after the same bank update.
    pub ecell: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `CHANG1` @fixed 0o5122 (EXECUTIVE.agc): `LXCH Q / CAF EXECBANK /
/// XCH BBANK / TCF CHANJOB`. ragc `lxch` exchanges the L reg (A is left
/// alone); the `XCH BBANK` store (0o2602) re-encodes cell 0o6 as
/// `(w & 0x7C00) | (w & 7)`, moves the window (cell 0o4 := `w & 0x7C00`)
/// and re-encodes EB cell 0o3 as `(w & 7) << 8`. Stops at the windowed
/// `TCF CHANJOB` landing 0o2707 (CHANJOB body DEFER). 4 steps.
#[must_use]
pub fn chang1(l_in: u16, q_in: u16, execb_word: u16, c6: u16) -> Chang1Out {
    let a2 = sign_extend(execb_word); // CAF EXECBANK
    let w = wr15(a2);
    // ragc `lxch` on Q: write_s16(2, read_s16(REG_L)) — REG_Q arm is a raw
    // write of the sign-extended L view; L := oc(raw C(0o2)).
    Chang1Out {
        qcell: sign_extend(l_in), // LXCH Q
        l: wr15(q_in),
        bbank: bb_port_read(w), // XCH BBANK
        fbank: w & 0x7C00,
        ecell: (w & 7) << 8,
        a: sign_extend(c6), // A := old live BB word
        z: 0o2707,
        steps: 4,
    }
}

/// Result of [`forceone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForceoneOut {
    pub dapdatr1: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `FORCEONE` @bank 0o20 window 0o2034 (EXTENDED_VERBS.agc): `CAF BIT13 /
/// ADS DAPDATR1 / TCF MSKDATR1`. `CAF BIT13` is the live pool read of cell
/// 0o4737 (value 0o10000 in the LUMINARY131 rope); `ADS` is ragc
/// `ads_cell` (end-around-carry sum, cell takes `oc(sum)`). Stops at the
/// `TCF MSKDATR1` landing 0o2021. 3 steps.
#[must_use]
pub fn forceone(bit13_word: u16, dapdatr1: u16) -> ForceoneOut {
    let a1 = sign_extend(bit13_word); // CAF BIT13
    let (a2, cell) = ads_cell(a1, dapdatr1); // ADS DAPDATR1
    ForceoneOut {
        dapdatr1: cell,
        a: a2,
        z: 0o2021,
        steps: 3,
    }
}

/// Result of [`pipsdone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipsdoneOut {
    pub a: u16,
    pub q_park: u16,
    pub z: u16,
    pub steps: u8,
}

/// `PIPSDONE` @bank 0o37 window 0o3447 (SERVICER.agc): `CA FIVE /
/// TC GNUFAZE5`. `FIVE` is the live pool cell 0o4756. ragc `tc` parks the
/// return at the executing pc+1 = 0o3451. Stops at the GNUFAZE5 landing
/// 0o3527 (its `CS L / DXCH -PHASE5 / TC Q` body is the existing
/// [`gnufaze5`] port). 2 steps.
#[must_use]
pub fn pipsdone(five_word: u16) -> PipsdoneOut {
    PipsdoneOut {
        a: sign_extend(five_word),
        q_park: 0o3451,
        z: 0o3527,
        steps: 2,
    }
}

/// Result of [`makeaccs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MakeaccsOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `MAKEACCS` @bank 0o37 window 0o3513 (SERVICER.agc): `CA FOUR /
/// TCF GOREADAX`. `FOUR` is the live pool cell 0o4751; ragc `tcf` never
/// parks Q. Stops at the GOREADAX landing 0o3434 (the READACCS phase-
/// change head, existing [`readaccs`] port). 2 steps.
#[must_use]
pub fn makeaccs(four_word: u16) -> MakeaccsOut {
    MakeaccsOut {
        a: sign_extend(four_word),
        z: 0o3434,
        steps: 2,
    }
}


// ===========================================================================
// sw-13 sweep-2 batch (branch sw-13-sweep2): twelve smallest self-contained
// unported roots across INTERPRETER / WAITLIST / PINBALL / DISPLAY modules.
// ===========================================================================

/// Result of [`setovf2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setovf2Out {
    /// C(OVFIND) after the TS (15-bit store port).
    pub ovfind: u16,
    /// A after the routine (unchanged unless a TS-overflow arm clamps).
    pub a: u16,
}

/// `SETOVF2` @bank 3 window 0o3155 (INTERPRETER.agc): `TS OVFIND / TC Q`.
/// Sets the overflow indicator cell non-zero (the caller arrives with the
/// overflow sign pattern in A). ragc `ts` overflow arms clamp A and skip
/// `TC Q` — vectors stay in the non-overflow bands ([`ts15`] models the
/// store port). 2 steps, stops at `Z == 2` (ragc `tc(Q)` lands PC on
/// operand 2).
#[must_use]
pub fn setovf2(a_in: u16) -> Setovf2Out {
    Setovf2Out { ovfind: ts15(a_in), a: a_in }
}

/// Result of [`argzero2`] / [`fixroot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsPairOut {
    /// C(MPAC) after the routine.
    pub mpac: u16,
    /// C(MPAC + 1) after the routine.
    pub mpac_1: u16,
    /// A after the routine (TS leaves it, absent an overflow clamp).
    pub a: u16,
}

/// `ARGZERO2` @bank 3 window 0o3305 (INTERPRETER.agc): `TS MPAC /
/// TS MPAC +1 / TC L`. Sets the double precision accumulator to A (zero
/// in normal use) and RETURNS VIA THE L REGISTER: ragc `tc` lands PC on the
/// *operand* 1 and parks the return pc in Q ([`REG_LR` quirk, sw-3]), then
/// re-reads the L cell as the next instruction — the harness seeds L with
/// the word `TC Q` so execution stops two steps later with `Z == 2`,
/// `Q == 0o00002`, L untouched. 4 steps.
#[must_use]
pub fn argzero2(a_in: u16) -> TsPairOut {
    let v = ts15(a_in);
    TsPairOut { mpac: v, mpac_1: v, a: a_in }
}

/// `FIXROOT` @bank 0 window 0o3453 (INTERPRETER.agc sqrt tail): `TS MPAC /
/// TS MPAC +1`, then falls into `TCQBNK00` (`TC Q`) at 0o3455. Same store
/// ports as [`argzero2`], ordinary Q-return: `Q == 0o3456`, 3 steps.
#[must_use]
pub fn fixroot(a_in: u16) -> TsPairOut {
    argzero2(a_in)
}

/// `TCQBNK00` @bank 0 window 0o3455 (INTERPRETER.agc): the bare `TC Q`
/// landing word FIXROOT falls through into. ragc: `Z := 2`, `Q := 0o3456`
/// (executing pc cell), A/L unchanged. 1 step.
#[must_use]
pub fn tcqbnk00(a_in: u16) -> u16 {
    a_in
}

/// Result of [`svct3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Svct3Out {
    /// A after the ragc `ccs` perturbation (+ -> A-1, +0/-0 -> 0,
    /// - -> ^A-1, all on the read_s16 image of the cell).
    pub a: u16,
    /// PC (Z cell) once the leg's own jumps have run: 0o5261 TASKOVER for
    /// the + / +0 arms (existing [`taskover`] port takes over there),
    /// 0o5244 = the `TCF +1` landing (CKIMUSE head) for the - arm; for the
    /// -0 arm CCS itself lands one word short, Z = 0o5244 directly with
    /// the CKIMUSE `CCS IMUCADR` word pre-loaded as IR (not executed).
    pub z: u16,
    /// Executed steps to that observation point (1 for -0, else 2).
    pub steps: u8,
}

/// `SVCT3` @fixed 0o5240 (WAITLIST.agc): `CCS FLAGWRD2 / TCF TASKOVER /
/// TCF TASKOVER / TCF +1` (words 0o10076 0o15261 0o15261 0o15244). The
/// drift-flag sign dispatch, riding ragc's `ccs` jump-table arms
/// (+ -> own+1, +0 -> own+2, - -> own+3, -0 -> own+4 of the CCS word).
#[must_use]
pub fn svct3(flagwrd2_word: u16) -> Svct3Out {
    let a = rd15(flagwrd2_word);
    match a {
        0o000000 => Svct3Out { a: 0, z: 0o5261, steps: 2 },
        0o000001..=0o077777 => Svct3Out { a: a - 1, z: 0o5261, steps: 2 },
        0o100000..=0o177776 => Svct3Out { a: (!a) - 1, z: 0o5244, steps: 2 },
        _ => Svct3Out { a: 0, z: 0o5244, steps: 1 },
    }
}

/// `RELINTQ` @bank 0o10 window 0o3232 (DISPLAY_INTERFACE_ROUTINES.agc):
/// `RELINT / TC Q`. ragc `relint` flips only the (cell-invisible) global
/// interrupt-enable; the observable differential is the pass-through of
/// A/Q plus the 2-step count, `Z == 2`, `Q == 0o3233`.
#[must_use]
pub fn relintq(a_in: u16) -> u16 {
    a_in
}

/// Result of [`setnadd`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetnaddOut {
    pub ebank: u16,
    pub nounadd: u16,
    pub a: u16,
}

/// `SETNADD` @fixed 0o4311 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc):
/// `CA NOUNCADR / TCF SETNCADR +1` — loads the live NOUNCADR cell into A
/// (ragc CA = `se(word)`, the 0o4000 operand bit is part of the k value,
/// never an F flag) then enters SETNCADR one word in: the [`setebank`]
/// tail (`TS EBANK / MASK LOW8 / AD OCT1400 / TS NOUNADD / TC Q`). The
/// TS-overflow clamp skips `MASK` exactly as in [`setebank`].
#[must_use]
pub fn setnadd(nouncadr_word: u16, low8_cell: u16, oct1400_cell: u16) -> SetnaddOut {
    let a_in = ca_cell(nouncadr_word);
    let ebank = ts_eb(a_in);
    let a1 = match ts_ovf(a_in) {
        Some(v) => v,
        None => mask15(a_in, low8_cell),
    };
    let a2 = s16a(a1, ca_cell(oct1400_cell));
    SetnaddOut { ebank, nounadd: ts15(a2), a: a2 }
}

/// Result of the channel-11 alarm-lamp roots ([`falton`], [`faltof`],
/// [`reldspon`], [`flashon`], [`flashoff`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DskyLampOut {
    /// A after the ragc accumulate-style `wor`/`wand` (`write_s15` =
    /// sign-extend of the 15-bit result).
    pub a: u16,
    /// Channel 11 (io_mem cell) after the write-back.
    pub chan11: u16,
}

/// ragc `wor` (non-Q branch): `n = read_s15(A) | (io & 0o7777)`;
/// `A := sign_extend(n)`, `io := n & 0o7777`.
#[inline]
fn wor15(a: u16, io: u16) -> DskyLampOut {
    let n = (overflow_correction(a) & 0o7777) | (io & 0o7777);
    DskyLampOut { a: sign_extend(n), chan11: n & 0o7777 }
}

/// ragc `wand` (non-Q branch): `n = read_s15(A) & (io & 0o7777)`;
/// same write ports as [`wor15`].
#[inline]
fn wand15(a: u16, io: u16) -> DskyLampOut {
    let n = (overflow_correction(a) & 0o7777) & (io & 0o7777);
    DskyLampOut { a: sign_extend(n), chan11: n & 0o7777 }
}

/// `FALTON` @fixed 0o4364 (PINBALL…agc): `CA BIT7 / EXTEND / WOR
/// DSALMOUT / TC Q` — operator-error lamp ON, channel 11. `BIT7` is the
/// live pool cell 0o4745; ragc CA/Cs read the operand *including* the
/// 0o4000 bit position as part of k, here just the pool word.
#[must_use]
pub fn falton(bit7_word: u16, chan11: u16) -> DskyLampOut {
    wor15(ca_cell(bit7_word), chan11)
}

/// `FALTOF` @fixed 0o4370 (PINBALL…agc): `CS BIT7 / EXTEND / WAND
/// DSALMOUT / TC Q` — lamp OFF (bit cleared via ones-complement mask).
#[must_use]
pub fn faltof(bit7_word: u16, chan11: u16) -> DskyLampOut {
    wand15(cs_cell(bit7_word), chan11)
}

/// `RELDSPON` @fixed 0o4374 (PINBALL…agc): `CAF BIT5 / EXTEND / WOR
/// DSALMOUT / TC Q` — key-release lamp ON (BIT5 = pool 0o4747).
#[must_use]
pub fn reldspon(bit5_word: u16, chan11: u16) -> DskyLampOut {
    wor15(ca_cell(bit5_word), chan11)
}

/// `FLASHON` @fixed 0o4427 (PINBALL…agc): `CAF BIT6 / EXTEND / WOR
/// DSALMOUT / TC Q` — V/N flash ON (BIT6 = pool 0o4746).
#[must_use]
pub fn flashon(bit6_word: u16, chan11: u16) -> DskyLampOut {
    wor15(ca_cell(bit6_word), chan11)
}

/// `FLASHOFF` @fixed 0o4433 (PINBALL…agc): `CS BIT6 / EXTEND / WAND
/// DSALMOUT / TC Q` — V/N flash OFF.
#[must_use]
pub fn flashoff(bit6_word: u16, chan11: u16) -> DskyLampOut {
    wand15(cs_cell(bit6_word), chan11)
}

// --- sw-14 sweep-3 batch (PINBALL/DISPLAY/INTERPRETER/SERVICER/EXTVB) ------

/// `GOQ` @b41:0o3050 (PINBALL): the bare `TC Q` the DISPLACE-computed
/// `TC GOQ` word lands on (`CAF DISPLACE / AD DECOUNT / TS L` builds it).
/// ragc parks the executing pc (0o3051) in Q and lands Z on operand 2.
/// 1 step; A/L unchanged.
#[must_use]
pub fn goq(a_in: u16) -> u16 {
    a_in
}

/// `MONBUSY` @b41:0o3376 (PINBALL): `TC RELDSPON / TC ENDOFJOB`.
/// RELDSPON @fixed 0o4374 (`CAF BIT5 / EXTEND / WOR DSALMOUT / TC Q`) ends
/// on ragc's `TC Q` which parks PC := 2 and never returns: the second word
/// `TC ENDOFJOB` is DEAD on ragc (mirrored, never patched). The lamp leg is
/// exactly [`reldspon`]; Q ends at 0o4400 (RELDSPON's parked pc), 5 steps.
#[must_use]
pub fn monbusy(bit5_word: u16, chan11: u16) -> DskyLampOut {
    wor15(ca_cell(bit5_word), chan11)
}

/// `ENDALL` @b40:0o2263 (PINBALL): `CS DSPCOUNT / TC MORNUM +1`. A takes the
/// CS image of the live DSPCOUNT cell (0o776); the TC parks Q := 0o2265 and
/// lands Z on the window word `TS DSPCOUNT` at 0o2313 (executed by the
/// MORNUM caller, not by this root). 2 steps.
#[must_use]
pub fn endall(dspcount: u16) -> u16 {
    cs_cell(dspcount)
}

/// Result of [`clr5`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clr5Out {
    /// L after the `LXCH Q` swap (ragc LXCH swaps L, never A).
    pub l: u16,
    /// Q: the swap's L-seed is immediately overwritten by the TC park.
    pub q: u16,
    /// A passthrough.
    pub a: u16,
}

/// `CLR5` @b40:0o2525 (PINBALL): `LXCH Q / TC 5BLANK +2`. `LXCH Q` swaps the
/// L and Q cells; the TC then parks the executing pc 0o2527 over Q and lands
/// Z on 5BLANK's `CAF ZERO` word at 0o2540 (the comment's point: it enters
/// 5BLANK *after* its `TC GETINREL`). 2 steps.
#[must_use]
pub fn clr5(a_in: u16, q_in: u16) -> Clr5Out {
    Clr5Out {
        l: q_in,
        q: 0o2527,
        a: a_in,
    }
}

/// `REQDATX` @b41:0o2305 (PINBALL): `CAF R1D1 / TCF REQCOM`. A := live
/// fixed-cell R1D1 (0o4317) image; ragc `tcf` (unconditional, ignores A)
/// lands Z on REQCOM 0o2312 without executing it. 2 steps. REQDATY/Y/Z and
/// the REQCOM verb-request chain (BANKCALL) stay with that live chain.
#[must_use]
pub fn reqdatx(r1d1_word: u16) -> u16 {
    ca_cell(r1d1_word)
}

/// `GOPERF4` @b10:0o2634 (DISPLAY): `TC PURRS4 / TCF GOFLASH2`. PURRS4
/// @0o2716 ends on ragc's `TC Q` (Z := 2, Q := 0o2723), so the `TCF
/// GOFLASH2` tail never runs (mirrored quirk). Body is exactly [`purrs4`],
/// 6 steps; GOFLASH2 joins its MAKEPLAY live chain.
#[must_use]
pub fn goperf4(a: u16, v04n06: u16, perf4msk: u16) -> Purrs4Out {
    purrs4(a, v04n06, perf4msk)
}

/// `MARKEND` @b10:0o2326 (DISPLAY): `TC CLEARMRK / TCF MARKOVER`. CLEARMRK
/// @fixed 0o5474 ends on ragc's `TC Q` (Z := 2, Q := 0o5504), so the
/// `TCF MARKOVER` tail never runs (mirrored quirk). Body is exactly
/// [`clearmrk`], 9 steps.
#[must_use]
pub fn markend(zero_cell: u16, xdspbit: u16, flagwrd4: u16) -> ClearmrkOut {
    clearmrk(zero_cell, xdspbit, flagwrd4)
}

/// Result of [`rounds`] / [`vround`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundsOut {
    /// C(MODE) after the `TS MODE` leg ([`vround`] never touches it: 0 seed
    /// flows through as the seed the test supplies back).
    pub mode: u16,
    /// C(MPAC+2) after the `XCH MPAC +2` swap.
    pub mpac2: u16,
    /// L after the closing `TS L`.
    pub l: u16,
    /// A at the `TC Q`.
    pub a: u16,
}

/// `VROUND` @b7:0o2143 (INTERPRETER): `XCH MPAC +2 / DOUBLE / TS L / TC Q`.
/// DOUBLE assembles to `AD A` (word 0o60000 — cell 0 is the A register, so
/// A := A + s15(A) doubles it). ragc XCH store port = `wr15(A)`; the A read
/// by AD goes through `overflow_correction` (rd15). 4 steps. Real roots:
/// six `TC VROUND` sites; both roots live in the fixed-high cells
/// 0o7141-0o7146, which ragc reads *and* fetches fine (only the 0o6000+
/// BANK_IDX_REF *index-word* path is suspect, issue #19).
#[must_use]
pub fn vround(a_in: u16, mpac2: u16) -> RoundsOut {
    let cell_new = wr15(a_in); // XCH stores the A image into MPAC+2
    let ad = s16a(mpac2, rd15(mpac2)); // A takes the cell, DOUBLE folds
    let (a2, l, _skip) = ts_cell(ad); // TS L (vectors stay out of clamp arms)
    RoundsOut {
        mode: 0,
        mpac2: cell_new,
        l,
        a: a2,
    }
}

/// `ROUNDSUB` @0o7141 (fixed-high INTERPRETER): `CAF ZERO / TS MODE`, then
/// falls into [`vround`]. CAF reads pool cell 0o4755 live (ragc has no F
/// flag). Pool cells are ROM-backed on ragc (writes don't stick), so the
/// cell always holds +0 and the ragc TS clamp-skip arm is unreachable from
/// the real words — no branch modeled. 6 steps.
#[must_use]
pub fn rounds(zero_cell: u16, mpac2: u16) -> RoundsOut {
    let (a1, mode, _skip) = ts_cell(ca_cell(zero_cell));
    RoundsOut {
        mode,
        ..vround(a1, mpac2)
    }
}

/// `GOREADAX` @b37:0o3434 (SERVICER): `TC GNUTFAZ5 / CA 2SECS / TC VARDELAY`.
/// The GNUTFAZ5 chain (TS L / CS TIME1 / TS TBASE5 / TCF → GNUFAZE5's
/// CS L / DXCH -PHASE5 / TC Q) ends on ragc's `TC Q` (Z := 2, Q := 0o3533),
/// so `CA 2SECS / TC VARDELAY` is DEAD on ragc (mirrored). Body is exactly
/// [`gnutfaz5`], one extra TC step.
#[must_use]
pub fn goreadax(a_in: u16, time1: u16, negphase5: u16, phase5: u16) -> Faze5Out {
    gnutfaz5(a_in, 0, time1, negphase5, phase5)
}

/// `NORMLIZ2` @b33:0o2420 (SERVICER, job entry via `CADR NORMLIZ2`):
/// `CA EIGHTEEN / TC COPYCYC +1 / TC ENDOFJOB`. A := live cell 0o2437
/// (DEC 18 scaled); the TC parks Q := 0o2422 and lands Z on COPYCYC's INHINT
/// word at 0o2424 (COPYCYC itself stays with the NORMLIZE live chain).
/// 2 steps.
#[must_use]
pub fn normliz2(eighteen_word: u16) -> u16 {
    ca_cell(eighteen_word)
}

/// `LRON` @b43:0o2325 (EXTENDED_VERBS, superbunk): the bare `TC TESTXACT`
/// VB57 entry. ragc lands Z on TESTXACT 0o2076 (its own port takes over
/// there) with Q parked at 0o2326. 1 step; A/Q/cells unchanged.
#[must_use]
pub fn lron(a_in: u16) -> u16 {
    a_in
}

// ===========================================================================
// sw-15 sweep-4 batch: twelve smallest self-contained roots — INTERPRETER
// arithmetic leaves (UPPOS, UPNEG, TSTORE, VSTORE, MPACVBUF) and
// PINBALL display leaves (GETINREL, SETAUG, GETCOMP, RIGHT5, LEFT5,
// RRSPTODP). Pure ports; the machine side lives in
// luminary099-rs/tests/sweep15_differential.rs.
// ===========================================================================

/// ragc edit-register CYL (cell 0o22) write port: rotate LEFT one bit
/// (mem/edit.rs `SG_CYL`); the CYR mirror is [`cyr_write`].
#[inline]
fn cyl_rot_l(v: u16) -> u16 {
    let newval = v & 0x7FFF;
    ((newval << 1) & 0x7FFF) | (newval >> 14)
}

/// Shared tail of [`uppos`]/[`upneg`]: `TS A / TCF +2 / INCR L / XCH L /
/// TC Q` from the state after the AD pair. Ragc TS clamp arms skip the TCF,
/// so the INCR arm is live exactly when `ts_ovf(a)` fires; the TCF (and the
/// executed INCR) then land Z on own+2, i.e. entry+6. Q parks at entry+8
/// (`tc`), Z ends at 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpOut {
    /// Final A register image.
    pub a: u16,
    /// Final L cell image.
    pub l: u16,
    /// True when the TS-A clamp fired (INCR arm taken).
    pub clamp: bool,
}

/// ragc `arith.rs::incr` cell arm verbatim on the raw cell image.
fn ragc_incr(v: u16) -> u16 {
    match v {
        0o37777 => 0,
        0o77777 => 1,
        _ => (v + 1) & 0o77777,
    }
}

fn up_tail(a2: u16, lcell: u16, l_final_after: bool) -> UpOut {
    // `TS A` (word 54000) arms the ragc clamp+skip, but its final
    // self-store `write_s16(REG_A, a)` lands AFTER the clamp write and
    // restores the pre-clamp A (probe: A stays at the AD-pair sum) — only
    // the skip is observable. `l_final_after` marks UPNEG's extra `COM`
    // handled by the caller; here the tail ends at the closing XCH L.
    let skip = ts_ovf(a2).is_some();
    let l_mid = if skip { ragc_incr(lcell) } else { lcell };
    let _ = l_final_after;
    UpOut {
        a: rd15(l_mid), // closing XCH L: A := se(cell)
        l: wr15(a2),    // ... and the cell takes wr15(A)
        clamp: skip,
    }
}

/// `UPPOS` @b3:0o3554 (INTERPRETER, FBANK-3 window): round the double in
/// A:L back toward 15 bits by adding HALF twice. Literal sequence
/// `XCH L / AD HALF / AD HALF / TS A / TCF +2 / INCR L / XCH L / TC Q`.
/// ragc `xch` on a register cell reads se(cell) into A raw, stores
/// `wr15(A)` into the cell; HALF (pool 0o4736) reads through the window
/// (0o20000 = +bit13). The `TCF +2` is ragc-absolute on data12 and lands
/// directly on the `XCH L` cell, so the INCR runs ONLY on the TS-clamp
/// skip arm (probe-verified). 7 executed words per arm; `TC Q` parks Q
/// at 0o3564.
#[must_use]
pub fn uppos(a_in: u16, l_seed: u16, half: u16) -> UpOut {
    let a1 = rd15(l_seed); // XCH L: A := se(L cell)
    let lcell = wr15(a_in); // opening XCH L store into the cell
    let a2 = ad_cell(ad_cell(a1, half), half);
    up_tail(a2, lcell, false)
}

/// `UPNEG` @b3:0o3564: negative-side mirror, `AD NEGMAX / AD NEGONE`
/// (pool 0o4735 = 0o40000, cell 0o7752 = -1 after the window read).
/// Layout `XCH L / AD / AD / TS A / TCF +2 / INCR L / XCH L / COM / TC Q`:
/// the `TCF +2` lands on the `XCH L` cell (own+2 = 0o3572), so BOTH arms
/// run `XCH L` then the `COM` (word 0o40000 = `CS A`: A := ~raw & 0xFFFF).
/// COM mutates A only; the L cell keeps the pre-COM `wr15` image.
#[must_use]
pub fn upneg(a_in: u16, l_seed: u16, negmax: u16, negone: u16) -> UpOut {
    let a1 = rd15(l_seed); // XCH L
    let lcell = wr15(a_in);
    let a2 = ad_cell(ad_cell(a1, negmax), negone);
    let skip = ts_ovf(a2).is_some();
    let l_mid = if skip { ragc_incr(lcell) } else { lcell };
    let a_xch = rd15(l_mid); // XCH L: A := se(cell), cell := wr15(a2)
    UpOut {
        a: !a_xch & 0xFFFF, // COM
        l: wr15(a2),
        clamp: skip,
    }
}

/// `TSTORE` @b3:0o2457: `CA MPAC+2 / INDEX ADDRWD / TS 2 / TC Q`. ragc
/// folds the INDEX into inst_data *before* decode (`s15_add`), and `ts`
/// stores through `get_kaddr_ram` = 11-bit mask, so the target is
/// `(2 + ADDRWD) & 0o1777` (harness asserts the cell live). Returns
/// (final A, stored word). TS clamp arms stay unreachable for the vector
/// set (MPAC+2 words are plain 15-bit cells).
#[must_use]
pub fn tstore(mpac2: u16, addrwd: u16) -> (u16, u16) {
    let a = ca_cell(mpac2);
    let _tgt = s15_idx(2, addrwd) & 0o1777; // asserted by the harness
    let (_a2, stored, _skip) = ts_cell(a);
    (a, stored)
}

/// `VSTORE` @b3:0o2446: `EXTEND DCA MPAC+3 / INDEX ADDRWD / DXCH 2 /
/// EXTEND DCA MPAC+5 / INDEX ADDRWD / DXCH 4 / TC Q`. DXCH operands land
/// as pairs (3+ADDRWD-1, 3+ADDRWD) and (5+ADDRWD-1, 5+ADDRWD), each
/// masked 11 bits; L-swap first, then A-swap, all through the
/// rd15/wr15 ports (mirrors `lodsampt`).
#[must_use]
pub fn vstore(mpac3: u16, mpac4: u16, mpac5: u16, mpac6: u16, addrwd: u16, t0: u16, t1: u16, t2: u16, t3: u16) -> (u16, u16, u16, u16, u16, u16) {
    let _ = addrwd; // targets asserted by the harness
    // DCA MPAC+3 (k = 0o157): L := se(0o160), A := se(0o157).
    let a1 = rd15(mpac3);
    let l1 = rd15(mpac4);
    // DXCH pair (t0, t1): L<->t1 then A<->t0.
    let t1n = wr15(l1);
    let l2 = rd15(t1);
    let t0n = wr15(a1);
    let a2 = rd15(t0);
    // DCA MPAC+5 (k = 0o161): L := se(0o162), A := se(0o161).
    let a3 = rd15(mpac5);
    let l3 = rd15(mpac6);
    // DXCH pair (t2, t3).
    let t3n = wr15(l3);
    let l4 = rd15(t3);
    let t2n = wr15(a3);
    let a4 = rd15(t2);
    // REG_L lands through write_s16's oc mask (REG_L is not in the A|Q
    // raw arm), so the cell-visible L is `wr15` of the register image.
    (a4, wr15(l4), t0n, t1n, t2n, t3n)
}

/// `MPACVBUF` @b3:0o3535 (INTERPRETER): copy MPAC into VBUF. Three
/// `EXTEND / DCA / DXCH` legs: DCA operand k lands on pair (k-1, k),
/// DXCH operand VBUF+2i+1 lands on pair (VBUF+2i, VBUF+2i+1) with the
/// L-swap first, then the A-swap, all through the ragc read_s16/
/// write_s16 ports (mirrors [`lodsampt`]). 10 words.
#[must_use]
pub fn mpacvbuf(mpac: [u16; 6], vbuf: [u16; 6]) -> ([u16; 6], [u16; 6], u16, u16) {
    let mut v = vbuf;
    let mut a = 0u16;
    let mut l = 0u16;
    for i in 0..3 {
        // DCA pair (mpac[2i], mpac[2i+1]): L := se(lower); A := se(upper).
        l = rd15(mpac[2 * i + 1]);
        a = rd15(mpac[2 * i]);
        // DXCH pair: L <-> v[2i+1], then A <-> v[2i] (store = wr15 of the
        // register image — a -0 register image stores as -1).
        let vhi = v[2 * i + 1];
        v[2 * i + 1] = wr15(l);
        l = rd15(vhi);
        let vlo = v[2 * i];
        v[2 * i] = wr15(a);
        a = rd15(vlo);
    }
    (mpac, v, a, l)
}

/// `GETINREL` @b40:0o2324 (PINBALL): `INDEX DSPCOUNT / CAF INRELTAB /
/// TS INREL / TC Q`. The INDEX folds into the CAF word before decode;
/// ragc has no F flag so the CAF executes as a plain CA of the folded
/// operand. Returns (A = CA result, INREL cell after the TS).
#[must_use]
pub fn getinrel(dspcount: u16, caf_operand: u16, inrel_seed: u16) -> (u16, u16) {
    let _ = dspcount; // folding asserted harness-side (live folded read)
    let a = ca_cell(caf_operand);
    let (a2, stored, _skip) = ts_cell(a);
    let _ = inrel_seed;
    (a2, stored)
}

/// `SETAUG` @b40:0o2701 (PINBALL): `EXTEND / INDEX MPAC+2 / DCA DEGTAB /
/// DXCH SFTEMP1 / TC Q` — load the double AUGMENTER constant selected by
/// C(MPAC+2) into SFTEMP1/2. Harness feeds the live folded DEGTAB pair;
/// the DXCH pair is (0o123, 0o124): L <-> 0o124, A <-> 0o123.
#[must_use]
pub fn setaug(deg: (u16, u16), sftemp: (u16, u16)) -> (u16, u16, u16, u16) {
    // DCA pair (deg.0, deg.1): L := se(hi); A := se(lo).
    let l1 = rd15(deg.1);
    let a1 = rd15(deg.0);
    // DXCH (0o123, 0o124).
    let s1n = wr15(l1);
    let l2 = rd15(sftemp.1);
    let s0n = wr15(a1);
    let a2 = rd15(sftemp.0);
    (a2, l2, s0n, s1n)
}

/// `2ROUND` @b40:0o3217 (PINBALL, FBANK-40 window): double-round MPAC.
/// `XCH MPAC+1 / DOUBLE / TS MPAC+1 / TC Q / AD MPAC / TS MPAC / TC Q /
/// TS MPAC+6 / TC Q(2RNDEND)`. Each TS clamp skips only the immediately
/// following word, so the arms chain: TS1 no-clamp returns after 4 words;
/// TS1 clamp runs the AD/TS2 leg; TS2 clamp adds the TS MPAC+6 leg.
/// DOUBLE is `AD A` (word 0o60000, operand = raw A). The TS clamp
/// mutates A (ragc `ts`), which feeds AD and the later stores. The
/// third TS never clamps in the vector set (clamp would skip into
/// TESTOFUF past 2RNDEND). Returns (A, cell0o155, cell0o154, cell0o162,
/// steps).
#[must_use]
pub fn twround(a_in: u16, c155: u16, mpac: u16, c162: u16) -> (u16, u16, u16, u16, u32) {
    // XCH MPAC+1: A := se(cell); cell := wr15(A_old) (TS re-stores next).
    let _ = wr15(a_in);
    let a1 = rd15(c155);
    // DOUBLE = AD A (word 0o60000, operand = raw A).
    let a2 = s16a(a1, a1);
    // TS MPAC+1: store = wr15(a2) (oc-masked), clamp mutates A.
    let (a3, c155n, skip1) = ts_cell(a2);
    if !skip1 {
        return (a3, c155n, mpac, c162, 4);
    }
    // AD MPAC (cell 0o154) then TS MPAC.
    let a4 = ad_cell(a3, mpac);
    let (a5, c154n, skip2) = ts_cell(a4);
    if !skip2 {
        return (a5, c155n, c154n, c162, 6);
    }
    // TS MPAC+6 (a5 is already clamped in-band -> no third skip) then TC Q.
    let (a6, c162n, _skip3) = ts_cell(a5);
    (a6, c155n, c154n, c162n, 8)
}

/// `RIGHT5` @b2:0o4322 (fixed): rotate A right 5 through the CYR edit
/// cell. ragc edit ports: every write to cell 0o20 rotates right one bit;
/// `CS CYR` reads the pre-rotation cell then `check_editing` rotates once
/// more; `XCH CYR` (no check_editing) leaves the store rotated once.
/// Returns (A, CYR cell).
#[must_use]
pub fn right5(a_in: u16, _cyr_seed: u16) -> (u16, u16, u32) {
    // TS CYR: `write_s16(SG_CYR, a)` = edit rotr of `wr15(a)`; an armed
    // TS clamp sets A := 1 / 0xFFFE and skips the FIRST CS (7 steps
    // normally, 6 on the clamp arm — probe-verified).
    let clamp = ts_ovf(a_in);
    let skip = clamp.is_some();
    let mut a = clamp.unwrap_or(a_in);
    let mut cyr = cyr_write(wr15(a_in));
    let first = usize::from(skip);
    for _ in first..4 {
        a = !rd15(cyr) & 0xFFFF; // CS CYR: A := ~se(cell)
        cyr = cyr_write(cyr); // check_editing re-writes the cell
    }
    // XCH CYR: A := se(cyr); CYR := rotr(wr15-of-oc(A_old)).
    let a_new = rd15(cyr);
    let cyr_new = cyr_write(wr15(a));
    (a_new, cyr_new, if skip { 6 } else { 7 })
}

/// `LEFT5` @b2:0o4331 (fixed): the CYL mirror — writes to cell 0o22
/// rotate LEFT one bit (mem/edit.rs `SG_CYL`). Returns (A, CYL cell).
#[must_use]
pub fn left5(a_in: u16, _cyl_seed: u16) -> (u16, u16, u32) {
    // TS CYL: mirror of [`right5`] through the CYL rotate-left edit port
    // (edit.rs: rotl over 15 bits), same clamp-skip arm.
    let clamp = ts_ovf(a_in);
    let skip = clamp.is_some();
    let mut a = clamp.unwrap_or(a_in);
    let mut cyl = cyl_rot_l(wr15(a_in));
    let first = usize::from(skip);
    for _ in first..4 {
        a = !rd15(cyl) & 0xFFFF; // CS CYL
        cyl = cyl_rot_l(cyl); // check_editing
    }
    let a_new = rd15(cyl);
    let cyl_new = cyl_rot_l(wr15(a));
    (a_new, cyl_new, if skip { 6 } else { 7 })
}

/// `RRSPTODP` @b40:0o2671 (PINBALL): convert the SP magnitude in MPAC to
/// DP. `CAF POSMAX / MASK MPAC / TS MPAC+1 / CA MPAC / DOUBLE / MASK BIT1
/// / TS MPAC / TC Q`. POSMAX = pool 0o4733 (ROM 0o37777), BIT1 = pool
/// 0o4753 (ROM 0o1). DOUBLE = `AD A` = word 0o60000 (cell 0 is the A
/// register: A := A + se(A)). ragc erasable writes alias mod 0o2000, so
/// `TS MPAC+1` (cell 0o355) lands on 0o155. Returns (A, MPAC, MPAC+1
/// alias cell).
#[must_use]
pub fn rrsptodp(posmax: u16, mpac: u16, bit1: u16) -> (u16, u16, u16) {
    let a1 = mask15(ca_cell(posmax), mpac);
    let (_a2, mpac1, _skip) = ts_cell(a1); // TS MPAC+1 (alias 0o155)
    let a3 = ca_cell(mpac);
    let a4 = s16a(a3, rd15(mpac)); // DOUBLE = AD A
    let a5 = mask15(a4, bit1); // MASK BIT1 (ROM 1): keep bit 0
    let (a6, mpacn, _skip2) = ts_cell(a5);
    let _ = a6;
    (a5, mpacn, mpac1)
}

// --- sw-16 sweep-5 batch (sweep16_differential.rs): P20-P25, R60/R62,
// UPDATE_PROGRAM, IMU_MODE_SWITCHING, T4RUPT, INTERPRETER(b1), SELF-CHECK,
// ALARM_AND_ABORT small roots. All operands fed as LIVE cell reads.

/// `SETTRKF` @b2:0o4564 (P20-P25): `CAF BIT1 / MASK IMODES33 / CCS A / TC Q`.
/// Returns (A after CCS, ccs skip count: 0 = TC Q fires, 1 = +0 arm).
#[must_use]
pub fn settrkf(bit1_cell: u16, imodes33: u16) -> (u16, u8) {
    let a1 = ca_cell(bit1_cell);
    let a2 = mask_mem(a1, imodes33);
    ccs4(a2)
}

/// `UPACTOFF` @b2:0o4370 (UPDATE_PROGRAM): `CS FOUR / EXTEND / WAND DSALMOUT
/// / TC Q`. ragc `wand` (io.rs): n = A & (io & 0o7777) written to BOTH A and
/// channel 0o11 (plain io_mem cell in ragc). Returns (A, ch11).
#[must_use]
pub fn upactoff(four_cell: u16, ch11: u16) -> (u16, u16) {
    let a1 = cs_cell(four_cell);
    let n = a1 & (ch11 & 0o7777);
    (n, n)
}

/// `NOATTOFF` @b7:0o3257 (IMU_MODE_SWITCHING): `CS OCT40010 / MASK DSPTAB+11D
/// / AD BIT15 / TS DSPTAB+11D / TC Q`. CS operand 0o3200 is a WINDOW ROM read
/// (live). AD NEGMAX = +(-0): ragc ones-complement -0 identity. The TS clamp
/// arm is structurally unreachable: `mask_mem` leaves A <= 0o37777 or -0, and
/// `s16a(_,0xC000)` lands A in the 0xC000 band (no clamp) — probe-verified.
/// Returns (A, cell-after-TS).
#[must_use]
pub fn noattoff(c3200: u16, dsptab11: u16, negmax: u16) -> (u16, u16) {
    let a1 = cs_cell(c3200);
    let a2 = mask_mem(a1, dsptab11);
    let a3 = s16a(a2, rd15(negmax));
    (a3, wr15(a3))
}

/// `CAGETEST` @b7:0o3632 (IMU_MODE_SWITCHING): `CAF BIT6 / MASK IMODES30 /
/// CCS A / TCF IMUBAD / TC Q`. CCS+ arm runs the TCF (boundary Z = raw data12
/// 0o3630); +0 skips it and TC Q returns. Returns (A, skip).
#[must_use]
pub fn cagetest(bit6_cell: u16, imodes30: u16) -> (u16, u8) {
    let a1 = ca_cell(bit6_cell);
    let a2 = mask_mem(a1, imodes30);
    ccs4(a2)
}

/// `CAGETSTQ` @b7:0o3637: `CS IMODES30 / MASK BIT6 / CCS A / INCR Q / TC Q`.
/// ragc INCR on the Q register cell is a raw 16-bit +1 — but the trailing
/// `TC Q` then PARKS the return address (own pc cell + 1 = entry+5) into Q,
/// overwriting the INCR result on both arms (ragc: `tc` always writes the
/// executing pc cell to Q). CCS+ runs INCR then TC Q (5 steps); +0 skips
/// INCR (4 steps). Returns (A, steps); Q == entry+5 on both arms.
#[must_use]
pub fn cagetstq(imodes30: u16, bit6_cell: u16) -> (u16, u8) {
    let a1 = cs_cell(imodes30);
    let a2 = mask_mem(a1, bit6_cell);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        (a3, 5)
    } else {
        (a3, 4)
    }
}

/// `LAMPTEST` @b6:0o2766 (T4RUPT_PROGRAM): the IMODES33/BIT1 mirror of
/// [`cagetstq`]: `CS IMODES33 / MASK BIT1 / CCS A / INCR Q / TC Q`.
#[must_use]
pub fn lamptest(imodes33: u16, bit1_cell: u16) -> (u16, u8) {
    let a1 = cs_cell(imodes33);
    let a2 = mask_mem(a1, bit1_cell);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        (a3, 5)
    } else {
        (a3, 4)
    }
}

/// `G+N,AUTO` @b26:0o2261 (R60,R62): `EXTEND / READ CHAN30 / MASK BIT10 /
/// CCS A / TC Q`. ragc HARD-CODES channel 30 (`handle_channel30_read`:
/// 0o37775 | engine-bit) — `write_io(0o30, _)` is a dead seed (mirrored,
/// never patched). `chan30` is the live `read_io(0o30)` value.
#[must_use]
pub fn gnauto(chan30: u16, bit10_cell: u16) -> (u16, u8) {
    let a2 = mask_mem(chan30, bit10_cell);
    ccs4(a2)
}

/// ragc edit-register CYR write port (`mem/edit.rs`): rotr one bit, 15-bit.
#[inline]
fn cyr_rot_r(v: u16) -> u16 {
    (v >> 1) | if v & 1 != 0 { 0o40000 } else { 0 }
}

/// `TAGSUB` @b1:0o2442 (INTERPRETER): `CA FIXLOC / TS INDEXLOC / CCS CYR /
/// INCR INDEXLOC / TC Q / TC Q`. CCS CYR arms off the CELL value and rotates
/// the CYR edit cell once (check_editing). skip0: INCR runs, TC Q (5 steps);
/// skip1: +0 skips INCR, TC Q (4); skip2: - skips to the SECOND TC Q (4,
/// ragc falls through into it); skip3: -0 boundary, Z = entry+6.
/// `cyr_seed` is the live cell read after the harness write-through-the-port.
#[must_use]
pub fn tagsub(fixloc: u16, cyr_seed: u16) -> (u16, u16, u16, u8) {
    let a1 = ca_cell(fixloc);
    let idx0 = wr15(a1);
    let (a2, skip) = ccs4(rd15(cyr_seed));
    let idx = if skip == 0 { idx0 + 1 } else { idx0 };
    (a2, idx, cyr_rot_r(cyr_seed), skip)
}

/// `CAGESUB2` @b6:0o2746 (T4RUPT_PROGRAM): `CS IMODES30 / MASK OCT75 /
/// ADS IMODES30 / CS IMODES33 / MASK BIT6 / ADS IMODES33 / TC Q`. ragc `ads`
/// (arith.rs): A := ones-complement sum, then the SAME sum is stored to the
/// cell (`write_s16` = `wr15`). `oct75` is the live 0o2775 window-ROM read.
/// Returns (A, imodes30, imodes33).
#[must_use]
pub fn cagesub2(imodes30: u16, oct75: u16, bit6_cell: u16, imodes33: u16) -> (u16, u16, u16) {
    let a1 = cs_cell(imodes30);
    let a2 = mask_mem(a1, oct75);
    let x1 = s16a(a2, rd15(imodes30));
    let i30 = wr15(x1);
    let a3 = cs_cell(imodes33);
    let a4 = mask_mem(a3, bit6_cell);
    let a5 = s16a(a4, rd15(imodes33));
    let i33 = wr15(a5);
    (a5, i30, i33)
}

/// `ISSWOFF` @b6:0o2716 (T4RUPT_PROGRAM): `CAF BIT1 / MASK IMODES33 / CCS A /
/// TC Q / CS BIT1 / EXTEND / WAND DSALMOUT / TC Q`. Only + and +0 arms are
/// reachable (mask result is 0 or 1). +0 leg re-CS's the (windowed) BIT1 pool
/// cell, then ragc `wand`: n = A & (io & 0o7777) into A and ch 0o11.
/// Returns (A, ch11, skip, steps).
#[must_use]
pub fn isswoff(bit1_cell: u16, imodes33: u16, ch11: u16) -> (u16, u16, u8, u8) {
    let a1 = ca_cell(bit1_cell);
    let a2 = mask_mem(a1, imodes33);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        (a3, ch11, skip, 4)
    } else {
        let c2 = cs_cell(bit1_cell);
        let n = c2 & (ch11 & 0o7777);
        (n, n, skip, 7)
    }
}

/// `ADSUM` @b43:0o3610 (AGC_BLOCK_TWO_SELF-CHECK, superbank):
/// `TS SKEEP2 / AD SKEEP1 / TS SKEEP1 / CAF ZERO / AD SKEEP1 / TS SKEEP1 /
/// CS SKEEP2 / AD SKEEP3 / TC Q`. TS clamp arms (a & 0xC000 == 0x4000) clamp
/// A to +1 and skip the following AD. The double-clamp cascade (A := -2)
/// re-decodes through ragc's post-clamp corner (see test header) and is not
/// modeled. Returns (A, skeep1, skeep2, skeep3, steps).
#[must_use]
pub fn adsum(a_in: u16, skeep1: u16, skeep2: u16, skeep3: u16, zero_cell: u16) -> (u16, u16, u16, u16, u8) {
    let _ = skeep2; // TS SKEEP2 overwrites it at step 0
    let (a1, s2, sk1) = ts_cell(a_in);
    let a2 = if sk1 { a1 } else { s16a(a1, rd15(skeep1)) };
    let (a3, s1, sk2) = ts_cell(a2);
    debug_assert!(!sk2, "second TS clamp not probe-modeled");
    let _ = a3;
    let a4 = ca_cell(zero_cell);
    let a5 = s16a(a4, rd15(s1));
    let (a6, _, _) = ts_cell(a5);
    let _ = a6;
    let a7 = cs_cell(s2);
    let a8 = s16a(a7, rd15(skeep3));
    (a8, s1, s2, skeep3, if sk1 { 8 } else { 9 })
}

/// `FLAGS` @b13:0o3746 (ALARM_AND_ABORT): three `CS <pool> / MASK <flagwr> /
/// TS <flagwr>` copies, then `TC Q`. Pool operands are windowed ROM reads
/// (live). Returns (A, flagwrd3, flgwrd10, flagwrd2).
#[must_use]
pub fn flags(
    p4747: u16,
    p4745: u16,
    p4753: u16,
    flagwrd3: u16,
    flgwrd10: u16,
    flagwrd2: u16,
) -> (u16, u16, u16, u16) {
    let a1 = cs_cell(p4747);
    let a2 = mask_mem(a1, flagwrd3);
    let f3 = wr15(a2);
    let a3 = cs_cell(p4745);
    let a4 = mask_mem(a3, flgwrd10);
    let f10 = wr15(a4);
    let a5 = cs_cell(p4753);
    let a6 = mask_mem(a5, flagwrd2);
    let _f2 = wr15(a6);
    (a6, f3, f10, _f2)
}

// --- sw-17 sweep-6 batch (branch sw-17-sweep6, sweep17_differential.rs) ---
// INTERPRETER bank-3 leftovers located in the rope: MPAC+2 = cell 0o156,
// DANZIG @0o6064 (NEWMODE @0o6063), BRANCH @0o6726.

/// `DCOMP` @b3:0o7710 (INTERPRETER): `CS MPAC+2 / TS MPAC+2 / TCF DANZIG`
/// (complement the MPAC scalar word). ragc `ts` clamp arms need A bits
/// 15..14 == 01 or 10-with-pattern; `A = ~rd15(w)` never produces them
/// (rd15 always has bit15 == bit14) — the clamp arm is structurally
/// unreachable here, exactly as with ROUNDSUB. Returns (A, c156, Z).
#[must_use]
pub fn dcomp(m156: u16) -> (u16, u16, u16) {
    let a = cs_cell(m156);
    (a, ts15(a), 0o6064)
}

/// `ENDDPUSH` @b3:0o6553 (INTERPRETER): `TS MPAC+2 / TCF DANZIG` — the
/// pushdown tail storing A into the scalar cell. A is a *register* seed, so
/// the ragc TS overflow arms ARE reachable: clamp A to +1/-2, store
/// `wr15(pre-clamp)`, skip the `TCF` (Z = 0o6555 = own+2).
/// Returns (A, c156, Z).
#[must_use]
pub fn endpush(a_in: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_in);
    (a, stored, if skip { 0o6555 } else { 0o6064 })
}

/// `DPAGREE` @b3:0o7260 (INTERPRETER): `CAF ZERO / TS MPAC+2`, falling
/// through into `TPAGREE` @0o7262 (boundary). A := se(C(zero_cell)) = 0, so
/// the TS clamp arm is unreachable. Returns (A, c156, Z).
#[must_use]
pub fn dpagree(zero_cell: u16) -> (u16, u16, u16) {
    let a = ca_cell(zero_cell);
        (a, ts15(a), 0o7262)
}

/// `TPAGREE` @b3:0o7262 (INTERPRETER): `LXCH Q / TC BRANCH`. ragc `lxch`
/// swaps the **L register** with the cell (never A) through the `rd15`
/// sign-extend port; ragc `tc` then parks Q
/// := own+1 (0o7263), clobbering whatever cell 2 held, and lands Z on the
/// raw operand 0o6726 (BRANCH). A is untouched. Returns (A, Q, L, Z).
#[must_use]
pub fn tpagree(a_in: u16, q_seed: u16, l_seed: u16) -> (u16, u16, u16, u16) {
    let _ = (a_in, l_seed);
    (a_in, 0o7264, wr15(q_seed), 0o6726)
    // (L := old Q; the seeded L value moved nowhere visible to A.)
}


// --- sw-18 sweep-7 batch (branch sw-18-symtab, sweep18_differential.rs) ---
// Roots resolved by `scripts/rom_locate.py --symtab` (yaYUL symtab anchor +
// ROM self-check), the batch that motivated the symtab tooling: signature
// pinning could not disambiguate them. SUBTR (bank 0 win 0o3702) was
// REJECTED by the self-check: the module-dump rope there reads 0o6 0o40155
// where the reconstructed .agc assembles EXTEND / DCS MPAC.

/// `TPUSH` @b0:0o3272 (INTERPRETER, FBANK-window bank 0 = rope row 2):
/// `CA MPAC +2 / TCF ENDTPUSH +2`. The `TCF` lands on the raw operand
/// 0o6557 (ENDTPUSH+2 in fixed bank 3, directly visible) and — unlike
/// `TC` — does NOT park Q. Returns (A, Z).
#[must_use]
pub fn tpush(m156: u16) -> (u16, u16) {
    (ca_cell(m156), 0o6557)
}

/// `ENDTPUSH` @b3:0o6555 (INTERPRETER): `TS MODE / XCH MPAC+2 /
/// INDEX PUSHLOC / XCH 0-1 / TCF DANZIG`. ragc decodes the tail word
/// 0o53777 (exb = 1) as DXCH with `k = get_kaddr_ram() - 1` = 0o1776:
/// swaps L <-> C(0o1777) then A <-> C(0o1776) — NOT the plain
/// `XCH 0-1` the .agc listing suggests; the ragc-side pair lands on
/// 1776/1777 (mirror, never patch). A clamped `TS MODE`
/// (0x4000/0x8000 bands) skips the MPAC+2 XCH. The INDEX is modeled
/// with C(PUSHLOC) = 0 (non-zero index shifts the tail decode: no test
/// vector — ponytail: model idx=0 only, extend if a live caller seeds
/// PUSHLOC). Returns (A, L, c156, c163 MODE, c1776, c1777, Z) with
/// post-state 15-bit cell views.
#[must_use]
pub fn endtpush(
    a_in: u16,
    l_in: u16,
    m156: u16,
    c1776: u16,
    c1777: u16,
) -> (u16, u16, u16, u16, u16, u16, u16) {
    let (a1, mode, skip) = ts_cell(a_in);
    let (a2, m156) = if skip {
        (a1, m156)
    } else {
        xch_cell(a1, m156)
    };
    // DXCH k = 0o1776: L <-> C(1777), then A <-> C(1776).
    let l_out = c1777;
    let a3 = c1776;
    let c1776 = wr15(a2);
    let c1777 = wr15(l_in);
    (a3, l_out, m156, mode, c1776, c1777, 0o6064)
}

/// `SIZETST` @b0o42:0o3561 (PINBALL_GAME__BUTTONS_AND_LIGHTS, superbank):
/// `TS MPAC+2 / CCS MPAC+1 / AD ONE / TCF +2 / AD ONE / AD MPAC+2 /
/// EXTEND / BZMF +2 / TC ALMCYCLE / TC Q`. `one` is the live read of the
/// constant-pool cell ONE (0o4753). BZMF takes the ALMCYCLE leg when
/// 0 < A < 0x8000 (TC parks Q := 0o3572, Z = raw operand 0o4145 =
/// ragc-lands-on-raw-k, into bank-2 visible code); otherwise it lands on
/// 0o3572 = `TC Q` (Z = 0o2, Q parked 0o3573). A clamped TS skips the
/// CCS. Returns (A, c156, Z, Q).
#[must_use]
pub fn sizetst(a_in: u16, c155: u16, c156: u16, one: u16) -> (u16, u16, u16, u16) {
    let (a1, m156, skip) = ts_cell(a_in);
    let a2 = if skip {
        // CCS skipped: AD ONE @3563, TCF @3564 -> AD MPAC+2 @3566.
        ad_cell(ad_cell(a1, one), m156)
    } else {
        let (ac, armskip) = ccs4_cell(c155);
        match armskip {
            // +: AD ONE then TCF->AD m156; -: AD ONE then AD m156 (no TCF)
            0 | 2 => ad_cell(ad_cell(ac, one), m156),
            // +0 / -0: land on TCF / AD MPAC+2: only AD m156 runs.
            _ => ad_cell(ac, m156),
        }
    };
    if a2 > 0 && a2 < 0x8000 {
        (a2, m156, 0o4145, 0o3572)
    } else {
        (a2, m156, 0o2, 0o3573)
    }
}

/// `BLANKCHK` @b0o10:0o3133 (DISPLAY_INTERFACE_ROUTINES, FBANK window):
/// `CA TEMPOR2 / TC BLANKSUB / TCF NVDSP`. The `TCF` is DEAD behind the
/// unconditional `TC` (ragc TCF would be unconditional anyway). ragc `tc`
/// parks Q := own+1 = 0o3135 and lands Z on the raw operand 0o4255
/// (BLANKSUB, bank-2 visible). Returns (A, Z, Q).
#[must_use]
pub fn blankchk(tempor2: u16) -> (u16, u16, u16) {
    (ca_cell(tempor2), 0o4255, 0o3135)
}

/// `SUBTR` @b0:0o3702 (INTERPRETER, FBANK-window bank 0): `EXTEND /
/// DCS MPAC / AD HALF / DXCH MPAC / TC ESCAPE2`. Rejected by the
/// sw-18 initial self-check, then RE-ADMITTED after `rom_locate.py`
/// learned EXTEND = word 0o6 (cls 0) and EXTEND-prefixed ops carry
/// their own 15-bit opbits (DCS cls 4). ragc quirks mirrored: `dcs`
/// reads cells k-1/k+1 = 0o154/0o155 with `k = get_kaddr()`; `dxch`
/// swaps through `get_kaddr_ram() - 1`; A keeps the raw 16-bit
/// complement while the L register (cells 0o00..0o17 path) is masked
/// to 15 bits; `tc` lands Z on the raw operand 0o0137 (erasable!) and
/// parks Q := own+1 = 0o3707. `half` is the live read of pool cell
/// HALF (0o4736). Returns (A, L, c154, c155, Z, Q).
#[must_use]
pub fn subtr(m154: u16, m155: u16, half: u16) -> (u16, u16, u16, u16, u16, u16) {
    let se15 = |w: u16| -> u16 {
        if w & 0o40000 != 0 {
            w | 0o100000
        } else {
            w
        }
    };
    let a1 = !se15(m154);
    let l1 = wr15(!se15(m155));
    let a2 = ad_cell(a1, half);
    (se15(m154), m155, wr15(a2), l1, 0o137, 0o3707)
}


// ===========================================================================
// --- sw-19 sweep-8 batch (branch sw-19-symtab2, sweep19_differential.rs) ---
// Twelve self-contained roots located by `scripts/rom_locate.py --symtab`
// SELFCHECK over the unported-label sweep (1965 selfcheck-passing labels
// ranked by section size; NOVAC/INTPRET-tail legs skipped as subsumed,
// OVERSUB/OVERSUB2/STARTSTO skipped for the INDEX-fold re-decode corner,
// SYNCT4 skipped for packed-timer ADS). ragc quirks mirrored, never patched.
// ===========================================================================

/// `ZEROOT` @b21:0o3450 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window):
/// `CA ZERO / TS SHFTFLAG / TC Q`. `zero_cell` is the live pool read of
/// ZERO (0o4755). A := se(word) keeps bit15 == bit14, so both TS clamp
/// arms are structurally unreachable (arm dropped, no test vector).
/// ragc `tc` parks Q := own+1 = 0o3453 and lands Z on the raw operand 0o2.
/// Returns (A, c1740, Z, Q).
#[must_use]
pub fn zeroot(zero_cell: u16) -> (u16, u16, u16, u16) {
    let a = ca_cell(zero_cell);
    (a, wr15(a), 0o000002, 0o3453)
}

/// `CONTABRT` @b5:0o3413 (P70-P71, FBANK window): `CAF ABRTJADR /
/// TS BRUPT / RESUME`. ragc decodes CAF as a plain CA of the operand word
/// (live read of the bank-5 window cell 0o3416 = `TCF ABRTJASK`, 0o13417);
/// seeding BBANK (cell 6) zeroes the FBANK window, so harnesses must set
/// the window AFTER the BB seed. The tail word 0o50017 is ragc's RESUME
/// OPCODE (yaAGC parity: INDEX 17): Z := C(0o13) - 1 (ragc's ZRUPT shadow
/// is cell 0oD), reloads IR from cell 0oF and clears InIsr — it does NOT
/// run the WAITLIST `RESUME` label shuffle (that is the separate, already
/// ported 7-instruction sequence). TS clamp unreachable (A = se read).
/// 3 steps. Returns (C(BRUPT) written by the TS, Z = ZRUPT-1).
#[must_use]
pub fn contabrt(abtjad_word: u16, zrupt: u16) -> (u16, u16) {
    let a = ca_cell(abtjad_word);
    // Z is a 12-bit PC cell in ragc: writes mask 0o17777.
    (wr15(a), zrupt.wrapping_sub(1) & 0o7777)
}

/// `TSL&TCQ` @b30:0o3610 (FINDCDUW_-_GUIDAP_INTERFACE, FBANK window):
/// `TS L / LXCH TEM1 / TC Q`. ragc `ts` stores `wr15(A)` into the L cell
/// BEFORE clamping (stored value = pre-clamp A) and its overflow arms skip
/// the LXCH. ragc `lxch` swaps the L register with the cell through the
/// se/oc ports. ragc `tc` parks Q := own+1 = 0o3613. Returns (A, L,
/// C(TEM1), Z, Q).
#[must_use]
pub fn tsl_tcq(a_in: u16, tem1: u16) -> (u16, u16, u16, u16, u16) {
    let stored = wr15(a_in);
    match ts_ovf(a_in) {
        Some(clamped) => (clamped, stored, tem1, 0o000002, 0o3613),
        None => {
            // LXCH 0o141: L := oc(se(c141)) = the 15-bit cell; c141 :=
            // oc(L_post-TS) = stored.
            (a_in, tem1 & 0o77777, stored, 0o000002, 0o3613)
        }
    }
}

/// `SUPERSW` @fixed 0o4727 (INTER-BANK_COMMUNICATION): `EXTEND /
/// WRITE SUPERBNK / TC Q`. ragc `write` to channel 7 stores
/// `overflow_correction(A) & 0o7777`; the memory-map side sets the
/// superbank flag on bit 0o100 of the WRITTEN value, and the io-space
/// read-back masks to 0o0160. ragc `tc` parks Q := own+1 = 0o4731.
/// Returns (io7 readback, superbank flag, Z, Q).
#[must_use]
pub fn supersw(a_in: u16) -> (u16, bool, u16, u16) {
    let v = overflow_correction(a_in) & 0o7777;
    (v & 0o0160, v & 0o0100 != 0, 0o000002, 0o4732)
}

/// `CA+ECE` @b7:0o3131 (IMU_MODE_SWITCHING_ROUTINES, FBANK window):
/// `CAF BIT6 / EXTEND / WOR CHAN12 / TC TASKOVER`. ragc `wor` is
/// accumulate-style: A := se(s15(A) | io12), io12 := the same 15-bit sum
/// (channel 12 reads io_mem, seedable). `TC TASKOVER` lands Z on the raw
/// operand 0o5261 and parks Q := own+1 = 0o3135. Returns (A, io12, Z, Q).
#[must_use]
pub fn ca_ece(bit6_cell: u16, io12: u16) -> (u16, u16, u16, u16) {
    let a = ca_cell(bit6_cell);
    let n = (overflow_correction(a) & 0o77777) | (io12 & 0o77777);
    (sign_extend(n), n, 0o05261, 0o3135)
}

/// `RMODINV` @b25:0o2244 (P20-P25, FBANK window): `LXCH RADMODES /
/// CAF ANTENBIT / EXTEND / RXOR LCHAN / TS RADMODES / TC Q`. ragc quirk:
/// channel 1 IS the L register (memory-map CHANNEL_L), so `RXOR LCHAN`
/// XORs against the live L — not io_mem. LXCH moves L into the cell first.
/// The intermediate cell write is overwritten by the tail TS. ragc `tc`
/// parks Q := own+1 = 0o2252. Returns (A, C(RADMODES), L, Z, Q).
#[must_use]
pub fn rmodinv(c110: u16, l_in: u16, antenbit: u16) -> (u16, u16, u16, u16, u16) {
    // LXCH: L := oc(se(c110)) = the 15-bit cell (REG_L is oc'd on write,
    // unlike A/Q); cell := oc(l_in) (overwritten by the tail TS).
    let _ = l_in;
    let l1 = c110 & 0o77777;
    let a1 = ca_cell(antenbit);
    let n = (overflow_correction(a1) & 0o77777) ^ (l1 & 0o77777);
    let a2 = sign_extend(n & 0o77777); // se(15-bit): TS clamp arms unreachable
    (a2, wr15(a2), l1, 0o000002, 0o2252)
}

/// `ALTSYST` @b16:0o3435 (P-AXIS_RCS_AUTOPILOT, FBANK window): `CA FLAGWRD5
/// / TS L / CA AORBSYST / EXTEND / RXOR LCHAN / TS FLAGWRD5 / RELINT /
/// TC Q`. Both A values come from `se` pool/erasable reads, so neither TS
/// clamp arm is reachable (arms dropped, no test vector). ch1 = L register.
/// RELINT only flips ragc's `gint` flag (asserted CPU-side). ragc `tc`
/// parks Q := own+1 = 0o3445. Returns (A, C(FLAGWRD5), L, Z, Q).
#[must_use]
pub fn altsyst(flagwrd5: u16, aorbsyst: u16) -> (u16, u16, u16, u16, u16) {
    let a1 = ca_cell(flagwrd5);
    let l1 = wr15(a1);
    let a3 = ca_cell(aorbsyst);
    let n = (overflow_correction(a3) & 0o77777) ^ (l1 & 0o77777);
    let a4 = sign_extend(n & 0o77777);
    (a4, wr15(a4), l1, 0o000002, 0o3445)
}

/// `CLRADMOD` @b3:0o6011 (P20-P25, fixed bank 3; entered through
/// window(3) at 0o2011): `CS 0o6021 / INHINT / MASK RADMODES /
/// TS RADMODES / CS BIT2 / EXTEND / WAND CHAN12 / TC Q`. The TS clamp arms
/// are structurally unreachable after `MASK`: A & se(cell) can never
/// disagree on bits 15 vs 14 (arm dropped). ragc `wand` is
/// accumulate-style (A AND io12 stored to BOTH). INHINT flips ragc's
/// `gint` flag only. ragc `tc` parks Q := own+1 = 0o2021.
/// Returns (A, C(RADMODES), io12, Z, Q).
#[must_use]
pub fn clradmod(c6021: u16, radmodes: u16, bit2_cell: u16, io12: u16) -> (u16, u16, u16, u16, u16) {
    let a1 = cs_cell(c6021);
    let a2 = a1 & rd15(radmodes);
    let c110 = wr15(a2);
    let a4 = cs_cell(bit2_cell); // se complement: bits15==bit14, no TS skip possible above
    let n = (overflow_correction(a4) & 0o77777) & (io12 & 0o77777);
    (sign_extend(n), c110, n, 0o000002, 0o2021)
}

/// `GOODMANU` @b22:0o3234 (KALCMANU_STEERING, FBANK window): `CA ATTPRIO /
/// TS NEWPRIO / CA ZERO / DXCH ATTCADR / TC SPVAC / TC TASKOVER`. yaYUL
/// assembles `DXCH ATTCADR` (0o3304) as operand+1; ragc `dxch` then
/// computes k = 0o1305 - 1 = 0o1304: swaps L <-> C(0o1305) THEN A <->
/// C(0o1304). TS clamp unreachable (A = se read). ragc `tc` lands Z on the
/// raw operand 0o5116 (SPVAC, fixed bank 2) and parks Q := own+1 = 0o3241;
/// the tail `TC TASKOVER` is DEAD behind it. Returns (A, C(NEWPRIO),
/// C(ATTCADR), C(ATTCADR+1), L, Z, Q).
#[must_use]
pub fn goodmanu(attpr: u16, zero_pool: u16, c1304: u16, c1305: u16, l_in: u16) -> GoodmanuOut {
    let a1 = ca_cell(attpr);
    let c63 = wr15(a1); // TS NEWPRIO (clamp unreachable: se read)
    let a3 = ca_cell(zero_pool);
    // DXCH k = 0o1304: L block first, then A block. L := oc(se(c1305))
    // = the masked cell (REG_L writes are oc'd; A/Q are exempt).
    let l1 = c1305 & 0o77777;
    // Cell := oc(read_s16(L)) = oc(se(L_raw)) (L is re-signed on read).
    let c1305o = overflow_correction(sign_extend(l_in)) & 0o77777;
    let a4 = rd15(c1304);
    let c1304o = wr15(a3);
    GoodmanuOut {
        a: a4,
        newprio: c63,
        attcad: c1304o,
        attcad1: c1305o,
        l: l1,
        z: 0o05116,
        q: 0o3241,
    }
}

/// [`goodmanu`] output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoodmanuOut {
    pub a: u16,
    pub newprio: u16,
    pub attcad: u16,
    pub attcad1: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
}

/// `MIDORLST` @b17:0o3163 (Q,R-AXES_RCS_AUTOPILOT, FBANK window): `AD
/// T6NEXT / EXTEND / BZMF LASTCHG / LXCH T6NEXT+1 / DXCH T6FURTHA /
/// EXTEND / SU TIME6 / DXCH T6NEXT / TC Q`. ragc `bzmf` falls through for
/// 0 < A < 0x8000, else lands Z on the RAW operand 0o3174 (in-window
/// LASTCHG) with NO Q park. DXCH pair math per the ATTCADR note:
/// T6FURTHA 0o1470 -> pair (1470,1471); T6NEXT 0o1465 -> word operand
/// 0o1466 -> k 0o1466 -> pair (1466,1467) — the LXCH already moved cell
/// 1467. `time6` is the LIVE read of cell 0o31 (timer-shadowed).
/// Returns final (A, L, T6NEXT, T6NEXT+1, T6FURTHA, T6FURTHA+1, Z, Q)
/// plus `branched` for the BZMF leg (on the branch only AD's A is visible
/// and Q keeps its seed).
#[must_use]
pub fn midorlst(a_in: u16, t6n: u16, t6n1: u16, t6f: u16, t6f1: u16, time6: u16, l_in: u16, q_in: u16) -> MidorlstOut {
    let a1 = ad_cell(a_in, t6n);
    if !(a1 > 0 && a1 < 0x8000) {
        return MidorlstOut {
            a: a1,
            l: l_in,
            t6next: t6n,
            t6next1: t6n1,
            t6furtha: t6f,
            t6furthb: t6f1,
            z: 0o03174,
            q: q_in,
            branched: true,
        };
    }
    // LXCH 0o1467: L := the t6n1 cell (oc(se(cell)) = cell); t6n1 :=
    // oc(se(L_raw)) (L is re-signed on read).
    let l1 = rd15(t6n1);
    let e1 = overflow_correction(sign_extend(l_in)) & 0o77777;
    // DXCH k=0o1470: L <-> (1471), A <-> (1470).
    let l2 = rd15(t6f1);
    let fb = wr15(l1);
    let a2 = rd15(t6f);
    let fa = wr15(a1);
    // SU TIME6: A := a2 + !se(time6) with end-around carry (raw 16-bit A).
    let a3 = s16a(a2, !rd15(time6));
    // DXCH k=0o1466: L <-> (1467 post-LXCH), A <-> (1466). L := the
    // masked 1467 cell; A := se(1466).
    let l3 = e1 & 0o77777;
    let n1 = wr15(l2);
    let a4 = rd15(t6n);
    let n0 = wr15(a3);
    MidorlstOut {
        a: a4,
        l: l3,
        t6next: n0,
        t6next1: n1,
        t6furtha: fa,
        t6furthb: fb,
        z: 0o000002,
        q: 0o3174, // ragc tc @0o3173 parks own+1
        branched: false,
    }
}

/// [`midorlst`] output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidorlstOut {
    pub a: u16,
    pub l: u16,
    pub t6next: u16,
    pub t6next1: u16,
    pub t6furtha: u16,
    pub t6furthb: u16,
    pub z: u16,
    pub q: u16,
    pub branched: bool,
}

/// `GOESTIMS` @b37:0o2113 (IMU_PERFORMANCE_TESTS_2, FBANK window): `CA
/// ESTICADR / TC JOBWAKE / TC TASKOVER`. The tail `TC TASKOVER` is DEAD
/// behind the unconditional `TC`. ragc `tc` lands Z on the raw operand
/// 0o5137 (JOBWAKE, fixed bank 2) and parks Q := own+1 = 0o2115.
/// Returns (A, Z, Q).
#[must_use]
pub fn goestims(esticadr: u16) -> (u16, u16, u16) {
    (ca_cell(esticadr), 0o05137, 0o2115)
}

/// `AVEGOUT` @b37:0o3515 (SERVICER, FBANK window): `EXTEND / DCA AVOUTCAD
/// / DXCH AVGEXIT / CA FOUR / TC GNUTFAZ5 / TC TASKOVER`. `dca` uses
/// `get_kaddr() - 1`: operand 0o3534 -> L := se(C(0o3534)), A :=
/// se(C(0o3533)) (AVOUTCAD pair hi/lo through the se port). yaYUL
/// assembles `DXCH AVGEXIT` (0o1251) as operand 0o1252; ragc `dxch` then
/// computes k = 0o1252 - 1 = 0o1251: swaps L <-> C(0o1252) THEN A <->
/// C(0o1251). ragc `tc` lands Z on
/// the raw operand 0o3523 (GNUTFAZ5, same window) and parks Q := own+1 =
/// 0o3522; the `TC TASKOVER` tail is DEAD. Returns (A, L, C(AVGEXIT),
/// C(AVGEXIT+1), Z, Q).
#[must_use]
pub fn avegout(avlo: u16, avhi: u16, avg1251: u16, avg1252: u16, four: u16) -> (u16, u16, u16, u16, u16, u16) {
    let l1 = rd15(avhi);
    let a1 = rd15(avlo);
    let l2 = avg1252 & 0o77777; // L := oc(se(cell)) = masked cell
    let c1252 = wr15(l1);
    let a2 = rd15(avg1251);
    let c1251 = wr15(a1);
    let a3 = ca_cell(four);
    let _ = a2;
    (a3, l2, c1251, c1252, 0o03523, 0o3522)
}



// ===========================================================================
// --- sw-20 sweep-9 batch (branch sw-20-symtab3, sweep20_differential.rs) ---
// Twelve smallest selfcheck-passing unported roots from the symtab sweep
// (1951 SELFCHECK-OK labels ranked by section size). Skipped by design:
// OVERSUB2/STARTSTO (INDEX-fold re-decode corner, issue #19 class),
// ACCEPTUP/R21LEM1/CALCRGVG/REDOMANC/REDOMANN (legs reached only through
// live NOVAC/INTPRET chains), TPSL1 (ADS-into-MPAC re-decode corner, the
// ADSUM issue class), R21LEM9 (TC KILLTASK head, chain). ragc quirks
// mirrored, never patched.
// ===========================================================================

/// `2RNDEND` @b40:0o3227 (PINBALL_GAME__BUTTONS_AND_LIGHTS, superbank row
/// 32 = fbank 0o30 + superbunk bit): bare `TC Q`. ragc `tc` lands Z on the
/// raw operand 0o2 and parks Q := own+1 = 0o3230. 1 step. Returns (Z, Q).
#[must_use]
pub fn two_rndend() -> (u16, u16) {
    (0o000002, 0o3230)
}

/// `ENGOFTSK` @b36:0o3546 (P40-P47, FBANK window): `TC IBNKCALL /
/// CADR ENGINOFF / TC TASKOVER`. Only word 1 runs: ragc `tc` lands Z on
/// the raw operand 0o4674 (IBNKCALL, fixed bank 2) and parks Q := own+1 =
/// 0o3547; the CADR data word and the tail `TC TASKOVER` are DEAD.
/// 1 step. Returns (Z, Q).
#[must_use]
pub fn engoftsk() -> (u16, u16) {
    (0o04674, 0o3547)
}

/// `P20LEMD2` @b24:0o2277 (P20-P25, FBANK window): `CAF PRIO26 /
/// TC FINDVAC / EBANK= LOSCOUNT / 2CADR / TC TASKOVER`. The CAF decodes
/// as a plain CA of the live pool word at visible cell 0o7717; the tail
/// words are DEAD behind the unconditional `TC`. ragc `tc` lands Z on the
/// raw operand 0o5105 (FINDVAC, fixed bank 2) and parks Q := own+1 =
/// 0o2301. 2 steps. Returns (A, Z, Q).
#[must_use]
pub fn p20lemd2(prio26_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio26_word), 0o05105, 0o2301)
}

/// `P25LEM2` @b24:0o2437 (P20-P25, FBANK window): `CAF PRIO14 /
/// TC FINDVAC / EBANK= / 2CADR / TC TASKOVER` — same dead-tail shape as
/// [`p20lemd2`]; pool cell 0o5024. `tc` parks Q := own+1 = 0o2441.
/// Returns (A, Z, Q).
#[must_use]
pub fn p25lem2(prio14_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio14_word), 0o05105, 0o2441)
}

/// `R61C+L2` @b23:0o2275 (P20-P25, FBANK window): `CAF PRIO26 /
/// TC FINDVAC / EBANK= / 2CADR / TC TASKOVER` — dead-tail shape as
/// [`p20lemd2`]. `tc` parks Q := own+1 = 0o2277. Returns (A, Z, Q).
#[must_use]
pub fn r61c_l2(prio26_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio26_word), 0o05105, 0o2277)
}

/// `STARTPIP` @b37:0o2161 (IMU_PERFORMANCE_TESTS_2, FBANK window): `CAF
/// PRIO20 / TC FINDVAC / EBANK= / 2CADR / TC TASKOVER` — dead-tail shape
/// as [`p20lemd2`]; pool cell 0o4736. `tc` parks Q := own+1 = 0o2163.
/// Returns (A, Z, Q).
#[must_use]
pub fn startpip(prio20_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio20_word), 0o05105, 0o2163)
}

/// `SURFJOB` @b7:0o2603 (AOTMARK, FBANK window): `CAF PRIO15 / TC NOVAC /
/// EBANK= / 2CADR / TC RESUME` — dead-tail shape as [`p20lemd2`] but
/// landing on NOVAC (0o5072). `tc` parks Q := own+1 = 0o2605.
/// Returns (A, Z, Q).
#[must_use]
pub fn surfjob(prio15_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio15_word), 0o05072, 0o2605)
}

/// `TSTLTS2` @b41:0o3700 (PINBALL_GAME__BUTTONS_AND_LIGHTS, superbank
/// row 33 = fbank 0o31 + superbunk bit): `CAF CHRPRIO / TC NOVAC / EBANK=
/// / 2CADR / TC TASKOVER` — dead-tail shape as [`p20lemd2`] landing on
/// NOVAC. `tc` parks Q := own+1 = 0o3702. Returns (A, Z, Q).
#[must_use]
pub fn tstlts2(chrprio_word: u16) -> (u16, u16, u16) {
    (ca_cell(chrprio_word), 0o05072, 0o3702)
}

/// `UPDTCALL` @b22:0o3206 (KALCMANU_STEERING, FBANK window): `CAF PRIO26
/// / TC FINDVAC / EBANK= / 2CADR / TC TASKOVER` — dead-tail shape as
/// [`p20lemd2`]. `tc` parks Q := own+1 = 0o3210. Returns (A, Z, Q).
#[must_use]
pub fn updtcall(prio26_word: u16) -> (u16, u16, u16) {
    (ca_cell(prio26_word), 0o05105, 0o3210)
}

/// [`flip`] output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlipOut {
    pub a: u16,
    pub dtab: u16,
    pub z: u16,
    pub q: u16,
    pub clamped: bool,
}

/// `FLIP` @fixed 0o4606 (P20-P25, fixed bank 2): `CA DSPTAB+11D / EXTEND
/// / RXOR LCHAN / MASK POSMAX / AD BIT15 / TS DSPTAB+11D / TC Q`. ragc
/// quirk: channel 1 IS the L register, so RXOR XORs against live L (same
/// as [`rmodinv`]). MASK reads the live pool word POSMAX through the
/// rd15 port; AD BIT15 can arm the TS clamp (A bits15..14 = 01 -> A := +1,
/// 10 -> A := -2) — an armed clamp stores the PRE-CLAMP wr15(A) and skips
/// the tail `TC Q`, leaving Z at 0o4615 with Q at its seed. ragc `tc`
/// parks Q := own+1 = 0o4615. Returns (A, C(DSPTAB+11), Z, Q, clamped).
#[must_use]
pub fn flip(c1035: u16, l_in: u16, posmax_word: u16, bit15_word: u16, q_seed: u16) -> FlipOut {
    let a1 = rd15(c1035);
    let n = (overflow_correction(a1) & 0o77777) ^ (l_in & 0o77777);
    let a2 = sign_extend(n & 0o77777);
    let a3 = mask15(a2, posmax_word);
    let a4 = ad_cell(a3, bit15_word);
    let stored = wr15(a4);
    match ts_ovf(a4) {
        Some(clamped) => FlipOut {
            a: clamped,
            dtab: stored,
            z: 0o4615,
            q: q_seed,
            clamped: true,
        },
        None => FlipOut {
            a: a4,
            dtab: stored,
            z: 0o000002,
            q: 0o4615,
            clamped: false,
        },
    }
}

/// `TICKTEST` @b22:0o3430 (R30, FBANK window): `CAF BIT5 / MASK EXTVBACT
/// / CCS A / TC DOTICK / CAF PRIO25 / TC NOVAC / EBANK= / 2CADR /
/// TC TASKOVER`. ragc quirk: `ccs` is implemented as a skip-armed scanner
/// — `read_s16(A) == 0` skips the NEXT instruction (PC pre-armed to
/// own+2, IR reloaded) leaving A := 0; `read_s16(A)` in `0o1..0o77777`
/// DECREMENTS A (`A := A - 1`) without skipping; only then does `TC`
/// land Z on the raw operand 0o3441 (DOTICK) and park Q := own+1 = 0o3434
/// (4 steps). With the mask zeroed, the skip makes `CAF PRIO25` load the
/// live pool word 0o7716 (`prio25_word`) and the unconditional `TC NOVAC`
/// raw-lands Z on 0o5072 with Q := own+1 = 0o3436 (5 steps; `TC TASKOVER`
/// DEAD). MASK reads the live cell through the rd15 port.
/// Returns (A, Z, Q, zeroed).
#[must_use]
pub fn ticktest(bit5_word: u16, c1043: u16, prio25_word: u16) -> (u16, u16, u16, bool) {
    let a1 = ca_cell(bit5_word);
    let a2 = sign_extend(mask15(a1, c1043) & 0o77777);
    if a2 == 0 {
        (ca_cell(prio25_word), 0o05072, 0o3436, true)
    } else {
        (a2 - 1, 0o03441, 0o3434, false)
    }
}

/// [`rollover`] output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RolloverOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub branched: bool,
}

/// `ROLLOVER` @b27:0o3247 (P40-P47, FBANK window): `CA FLAGWRD6 / MASK
/// GMBDRBIT / EXTEND / BZF PITCHOFF+4 / CAF PRIO10 / TC NOVAC / EBANK= /
/// 2CADR / TC TASKOVER`. ragc extended `bzf` lands Z on the RAW operand
/// 0o3264 (in-window, PITCHOFF+4) with NO Q park when A is zero; else the
/// CAF feeds the live pool word 0o4737 and the unconditional `TC NOVAC`
/// lands Z on 0o5072, parking Q := own+1 = 0o3255 (the `TC TASKOVER` tail
/// is DEAD). MASK reads the live pool word GMBDRBIT through rd15.
/// Returns (A, Z, Q, branched).
#[must_use]
pub fn rollover(flagwrd6: u16, gmbdr_word: u16, prio10_word: u16, q_seed: u16) -> RolloverOut {
    let a2 = mask15(rd15(flagwrd6), gmbdr_word);
    if a2 == 0 {
        RolloverOut {
            a: a2,
            z: 0o03264,
            q: q_seed,
            branched: true,
        }
    } else {
        RolloverOut {
            a: ca_cell(prio10_word),
            z: 0o05072,
            q: 0o3255,
            branched: false,
        }
    }
}


// ===========================================================================
// --- sw-21 sweep-4 batch (branch sw-21-symtab4, sweep21_differential.rs) ---
// Twelve smallest selfcheck-passing unported roots of the 1929 SELFCHECK-OK
// labels (symtab-anchored `scripts/rom_locate.py`, ranked by section size).
// Skipped by design: the sw-20 carry-overs OVERSUB2/STARTSTO (INDEX-fold
// re-decode, issue #19 class), ACCEPTUP/R21LEM1/CALCRGVG/REDOMANC/REDOMANN
// (live NOVAC/INTPRET legs), TPSL1 (ADS re-decode corner), the P51-P53
// chains. ragc quirks mirrored, never patched.
// ===========================================================================

/// ragc 15-bit ones-complement add (INDEX fold, `utils::s15_add`).
#[inline]
fn s15w_add(a: u16, b: u16) -> u16 {
    let mut res = a as u32 + b as u32;
    if res & 0o100000 == 0o100000 {
        res += 1;
    }
    (res & 0o77777) as u16
}

/// `ABRTJADR` @b5:0o3416 (P70-P71, FBANK window): bare `TCF ABRTJASK`.
/// Word 0o13417: cls 1, exb nibble (bits 11-10) = 3 -> ragc disassembles
/// ANY cls-1 word with exb != 0 as TCF, which is UNCONDITIONAL and lands Z
/// on `inst_data & 0o7777` = 0o3417 (ABRTJASK, in-window). A and Q keep
/// their seeds. 1 step. Returns Z.
#[must_use]
pub fn abrtjadr() -> u16 {
    0o03417
}

/// `ASCTERM3` @b30:0o2755 (ASCENT_GUIDANCE, FBANK window, straight-through
/// read: no superbunk remap below fbank 0o30): bare `TCF ENDOFJOB`. Word
/// 0o15155, exb = 1 -> unconditional TCF, Z := 0o5155 (ENDOFJOB, fixed
/// bank 3 visible). 1 step. Returns Z.
#[must_use]
pub fn ascterm3() -> u16 {
    0o05155
}

/// `PRIO12` @fixed 0o4644 (INTER-BANK_COMMUNICATION): a CONSTANT used as
/// an entry, `TCF 10000` (comment in source: "= 12000"). Word 0o12000
/// has its exb nibble (bits 11-10) set by bit10 of the operand field, so
/// ragc dispatches it as the unconditional TCF, landing Z on the RAW
/// 13-bit data 0o2000 — the intended 0o10000 target is unreachable in
/// ragc's 15-bit decode. A and Q keep their seeds. 1 step. Returns Z.
#[must_use]
pub fn prio12() -> u16 {
    0o02000
}

/// `TCFINDVC` @fixed 0o4354 (PINBALL_GAME__BUTTONS_AND_LIGHTS): bare
/// `TC FINDVAC`. ragc `tc` lands Z on the raw operand 0o5105 and parks
/// Q := own+1 = 0o4355 regardless of the Q seed. 1 step. Returns (Z, Q).
#[must_use]
pub fn tcfindvc() -> (u16, u16) {
    (0o05105, 0o04355)
}

/// `+RMIN` @b17:0o2314 (Q,R-AXES_RCS_AUTOPILOT, FBANK window): `CA 14MS /
/// TCF +2`. The CA operand is `0o33136 & 0o7777` = 0o3136, an IN-WINDOW
/// ROM constant cell (windowed-ROM cells drop writes — feed the live
/// word), loaded into A as `se(word)`; the ragc cls-1 word 0o12317 (exb 2)
/// is the unconditional TCF landing Z on 0o2317. 2 steps. Returns (A, Z).
#[must_use]
pub fn plus_rmin(ms14_word: u16) -> (u16, u16) {
    (ca_cell(ms14_word), 0o02317)
}

/// `-XMIN` @b16:0o3062 (P-AXIS_RCS_AUTOPILOT, FBANK window): `CS TEN /
/// TCF +2`. The CS operand is the FIXED-visible constant cell 0o4363
/// (live word 0o12); CS complements its sign-extended value into A; the
/// TCF (word 0o13065, exb 3) lands Z on 0o3065. 2 steps. Returns (A, Z).
#[must_use]
pub fn minus_xmin(ten_word: u16) -> (u16, u16) {
    (cs_cell(ten_word), 0o03065)
}

/// `COMFAIL3` @b36:0o2616 (BURN,_BABY,_BURN_, FBANK window): `CA Z /
/// TCF +2`. The CA operand 0o5 IS the Z/PC cell, which holds own+1 DURING
/// the CA's execution, so A always loads 0o2617 whatever was seeded; the
/// TCF lands Z on 0o2621. 2 steps. Returns (A, Z).
#[must_use]
pub fn comfail3() -> (u16, u16) {
    (0o02617, 0o02621)
}

/// `GODSP2` @b10:0o2445 (DISPLAY_INTERFACE_ROUTINES, FBANK window):
/// `CAF ZERO / TCF GOFLASH2`. The CAF decodes as a plain CA of the live
/// pool word at visible cell 0o4755 (ROM-backed, feed the live read); the
/// TCF lands Z on 0o2501. 2 steps. Returns (A, Z).
#[must_use]
pub fn godsp2(zero_word: u16) -> (u16, u16) {
    (ca_cell(zero_word), 0o02501)
}

/// [`decqtimr`] output: (C(cell), A, Z, clamped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsTcfOut {
    pub cell: u16,
    pub a: u16,
    pub z: u16,
    pub clamped: bool,
}

/// `DECQTIMR` @b16:0o2710 (P-AXIS_RCS_AUTOPILOT, FBANK window): `TS
/// QGIMTIMR / TCF CHKRTIMR`. ragc `ts` stores the PRE-CLAMP `wr15(A)` into
/// the erasable cell and its overflow arms (A bits 15..14 = 10 -> A := -2,
/// 01 -> A := +1) skip ONLY the next word, pre-arming Z past it at
/// own+2 = 0o2712. Unarmed, the unconditional TCF lands Z on 0o2672. Q is
/// untouched either way (ragc `tcf` never parks). 1-2 steps.
#[must_use]
pub fn decqtimr(a_seed: u16) -> TsTcfOut {
    let stored = wr15(a_seed);
    match ts_ovf(a_seed) {
        Some(clamped) => TsTcfOut {
            cell: stored,
            a: clamped,
            z: 0o02712,
            clamped: true,
        },
        None => TsTcfOut {
            cell: stored,
            a: a_seed,
            z: 0o02672,
            clamped: false,
        },
    }
}

/// `DECRTIMR` @b16:0o2712 (P-AXIS_RCS_AUTOPILOT, FBANK window): `TS
/// RGIMTIMR / TCF CHKRTIMR + 3` — same TS+TCF shape as [`decqtimr`], cell
/// 0o1633, TCF landing 0o2675, armed park 0o2714.
#[must_use]
pub fn decrtimr(a_seed: u16) -> TsTcfOut {
    let stored = wr15(a_seed);
    match ts_ovf(a_seed) {
        Some(clamped) => TsTcfOut {
            cell: stored,
            a: clamped,
            z: 0o02714,
            clamped: true,
        },
        None => TsTcfOut {
            cell: stored,
            a: a_seed,
            z: 0o02675,
            clamped: false,
        },
    }
}

/// `NEGSHAFT` @b25:0o2601 (P20-P25, FBANK window): `AD 20.5DEGS /
/// TCF SHAFTLIM`. The AD operand 0o2603 is an in-window ROM cell (the
/// 20.5DEGS constant, rope word 0o3512): windowed-ROM operand cells drop
/// writes, so the harness feeds the LIVE rope word and the port takes it
/// as input. ragc `ad`: A := A + se(word) with end-around carry. The TCF
/// lands Z on 0o2575. 2 steps. Returns (A, Z).
#[must_use]
pub fn negshaft(a_seed: u16, degs_word: u16) -> (u16, u16) {
    (ad_cell(a_seed, degs_word), 0o02575)
}

/// `BRSPOT1` @b31:0o2545 (LUNAR_LANDING_GUIDANCE_EQUATIONS, FBANK
/// window): `INDEX WCHPHASE / TCF NEWPHASE`. ragc loads
/// `idx_val := C(0o1346)` then folds it into the NEXT instruction with the
/// 15-bit ones-complement `s15_add` BEFORE decoding: word 0o12362 + idx
/// stays in the cls-1/exb-2 TCF bucket for the realistic phase values
/// 0..4, landing Z on (0o12362 + idx) & 0o7777. 2 steps. Returns Z.
/// (The huge-idx arms that re-decode into another class are the issue #19
/// fold corner, skipped by design.)
#[must_use]
pub fn brspot1(wchphase: u16) -> u16 {
    s15w_add(0o12362, wchphase) & 0o7777
}

// ===========================================================================
// --- sw-22 sweep-5 batch (branch sw-22-symtab5, sweep22_differential.rs) ---
// Twelve smallest selfcheck-passing unported roots of the 1917 SELFCHECK-OK
// labels (symtab-anchored `scripts/rom_locate.py`, ranked by section size).
// Skipped by design: the INDEX-fold roots BRSPOT2/BRSPOT3/BRSPOT4/COMFAIL1/
// EXITSPOT/FRSTZERO (issue #19/#20 re-decode class), TCNOVAC (live NOVAC
// leg), the P51-P53 chains, ADS re-decode corners. ragc quirks mirrored,
// never patched: every cls-1 word with nonzero exb nibble is an
// unconditional TCF raw-landing on inst_data & 0o7777; `tc` lands on the
// RAW operand (TC Q -> Z = 0o2, the Q register cell itself) and parks
// Q := own+1; CAF/CS pool operands read the live 0o47xx ROM-backed cells.
// ===========================================================================

/// `360-CDUE` @b40:0o2634 (PINBALL_GAME__BUTTONS_AND_LIGHTS, superbank:
/// rope row 32, fbank 0o30 + superbank flag): bare `TC Q`. ragc `tc`
/// lands Z on the RAW operand, which for `TC Q` is the Q register CELL
/// itself (0o2), NOT C(Q); Q is parked own+1 = 0o2635. The next fetch
/// would read the Q cell as an instruction. 1 step. Returns (Z, Q).
#[must_use]
pub fn c360_cdue() -> (u16, u16) {
    (0o00002, 0o02635)
}

/// `ACCHERE` @b20:0o3435 (AOSTASK_AND_AOSJOB, FBANK window): bare `TCF
/// ACCTHERE`. Word 0o13467: cls 1, exb nibble = 1 -> unconditional TCF,
/// Z lands on inst_data & 0o7777 = 0o3467 (in-window). A and Q keep their
/// seeds (ragc `tcf` never parks Q). 1 step. Returns Z.
#[must_use]
pub fn acchere() -> u16 {
    0o03467
}

/// `ADR77770` @fixed 0o5731 (ALARM_AND_ABORT): bare `TCF OCT77770`. Word
/// 0o15650, exb = 2 -> unconditional TCF, Z := 0o5650, the fixed-visible
/// OCT77770 constant cell (the landing is the ADDRESS, not the constant).
/// A and Q keep their seeds. 1 step. Returns Z.
#[must_use]
pub fn adr77770() -> u16 {
    0o05650
}

/// `DISPNOT` @b36:0o3016 (BURN,_BABY,_BURN_, FBANK window): bare `TCF
/// ENDOFJOB`. Word 0o15155 (same encoding as ASCTERM3), exb = 2 ->
/// unconditional TCF, Z := 0o5155 (ENDOFJOB, fixed bank 3 visible). 1
/// step. Returns Z.
#[must_use]
pub fn dispnot() -> u16 {
    0o05155
}

/// `ENTERDAT` @b7:0o2073 (AOTMARK, FBANK window): bare `TCF GETDAT`. Word
/// 0o12063, exb = 1 -> unconditional TCF, Z lands BACKWARD on 0o2063
/// (GETDAT sits before ENTERDAT in the same window). 1 step. Returns Z.
#[must_use]
pub fn enterdat() -> u16 {
    0o02063
}

/// `IMUGOOD` @b7:0o3627 (IMU_MODE_SWITCHING_ROUTINES, FBANK window): bare
/// `TCF GOODEND`. Word 0o13656, exb = 1 -> unconditional TCF, Z := 0o3656.
/// 1 step. Returns Z.
#[must_use]
pub fn imugood() -> u16 {
    0o03656
}

/// `SNAPEND` @b5:0o3664 (DOWN-TELEMETRY_PROGRAM, FBANK window): bare `TCF
/// DNTMEXIT`. Word 0o13713, exb = 1 -> unconditional TCF, Z := 0o3713.
/// 1 step. Returns Z.
#[must_use]
pub fn snapend() -> u16 {
    0o03713
}

/// `STARTSW` @b5:0o2451 (FRESH_START_AND_RESTART, FBANK window): bare
/// `TCF SKIPSIM`. Word 0o12456, exb = 1 -> unconditional TCF, Z := 0o2456.
/// 1 step. Returns Z.
#[must_use]
pub fn startsw() -> u16 {
    0o02456
}

/// `TCTSKOVR` @fixed 0o4353 (PINBALL_GAME__BUTTONS_AND_LIGHTS): bare `TC
/// TASKOVER`. ragc `tc` lands Z on the raw operand 0o5261 (the fixed-bank
/// TASKOVER entry) and parks Q := own+1 = 0o4354 regardless of the Q seed.
/// 1 step. Returns (Z, Q).
#[must_use]
pub fn tctskovr() -> (u16, u16) {
    (0o05261, 0o04354)
}

/// `IMUBAD` @b7:0o3630 (IMU_MODE_SWITCHING_ROUTINES, FBANK window): `CAF
/// ZERO / TCF BADEND`. The CAF decodes as a plain CA of the live pool word
/// at ROM-backed cell 0o4755 (feed the live read — erasable seeds alias
/// only on writes); the TCF (word 0o13653, exb 1) lands Z on 0o3653.
/// 2 steps. Returns (A, Z).
#[must_use]
pub fn imubad(zero_word: u16) -> (u16, u16) {
    (ca_cell(zero_word), 0o03653)
}

/// `GOMARS` @b10:0o2331 (DISPLAY_INTERFACE_ROUTINES, FBANK window): `CAF
/// BIT15 / TCF GOFLASH2`. The CAF reads the live pool word at cell 0o4735
/// (BIT15) into A; the TCF (word 0o12501, exb 2) lands Z on 0o2501, the
/// same GOFLASH2 landing as GODSP2. 2 steps. Returns (A, Z).
#[must_use]
pub fn gomars(bit15_word: u16) -> (u16, u16) {
    (ca_cell(bit15_word), 0o02501)
}

/// `P70A` @b21:0o2070 (P70-P71, FBANK window): `CS ZERO / TCF +3`. The CS
/// complements the live pool word at cell 0o4755 (ZERO, ROM-backed) into
/// A; the TCF (word 0o12074, exb 2) lands Z on 0o2074. 2 steps.
/// Returns (A, Z).
#[must_use]
pub fn p70a(zero_word: u16) -> (u16, u16) {
    (cs_cell(zero_word), 0o02074)
}

// --- sw-25 sweep-6 batch (branch sw-23-symtab6, sweep25_differential.rs) ---
// Twelve smallest selfcheck-passing unported roots of the 1898 SELFCHECK-OK
// labels (symtab-anchored `scripts/rom_locate.py`, ranked by section size).
// Skipped by design: the INDEX-fold/EXT-MP re-decode class (issue #19/#20),
// live NOVAC/INTPRET legs (STARTSIM, GENMARK, SGNAGREE, RRZ2, IMUFINED,
// STOPCLOK, ...), the P51-P53 chains, ADS re-decode corners. ragc quirks
// mirrored, never patched: CAF/CA of a pool or in-window ROM cell reads the
// live cell and loads `se(word)` into A (erasable seeds alias only on
// writes); every cls-1 word with nonzero exb nibble is an unconditional
// TCF landing Z on `inst_data & 0o7777` (offset operands `+2`, `X+1`,
// `X-2` are already resolved into the word by yaYUL); `TS k` stores
// `wr15(pre-clamp A)` and its overflow arms clamp A and SKIP the following
// TCF, so the armed path lands Z on own+2 instead.
// ===========================================================================

/// `KEEPPRIO` @b10:0o2545 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF ZERO / TCF PRIOPLAY`. CAF reads the live
/// ROM-backed pool cell 0o4755 into A; the TCF (word 0o12617, exb 1)
/// lands Z on 0o2617. 2 steps. Returns (A, Z).
#[must_use]
pub fn keepprio(zero_word: u16) -> (u16, u16) {
    (ca_cell(zero_word), 0o02617)
}

/// `MARKCOP` @b10:0o2414 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF ONE / TCF PRIOPLAY`. CAF reads the live
/// pool cell 0o4753 (ONE); the TCF (word 0o12617, exb 1) lands Z on
/// 0o2617. 2 steps. Returns (A, Z).
#[must_use]
pub fn markcop(one_word: u16) -> (u16, u16) {
    (ca_cell(one_word), 0o02617)
}

/// `SETPRIO` @b10:0o2511 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF BITS7+4 / TCF GOFLASH2`. CAF reads the
/// live fixed cell 0o3524 into A; the TCF (word 0o12501, exb 2) lands Z
/// on 0o2501. 2 steps. Returns (A, Z).
#[must_use]
pub fn setprio(bits74_word: u16) -> (u16, u16) {
    (ca_cell(bits74_word), 0o02501)
}

/// `MARKFORM` @b10:0o2340 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF MPERFMSK / TCF GOFLASH2`. CAF reads the
/// live fixed cell 0o3521 into A; the TCF (word 0o12501, exb 2) lands Z
/// on 0o2501. 2 steps. Returns (A, Z).
#[must_use]
pub fn markform(mperfmsk_word: u16) -> (u16, u16) {
    (ca_cell(mperfmsk_word), 0o02501)
}

/// `PRIOPLAY` @b10:0o2617 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `TS COPINDEX / TCF GOPLAY`. TS stores
/// `wr15(pre-clamp A)` into erasable 0o164; non-armed A passes through
/// and the TCF (word 0o13071, exb 1) lands Z on 0o3071; an armed clamp
/// (A bits 15-14 = 10 -> 0xFFFE, 01 -> 1) SKIPS the TCF, landing Z on
/// own+2 = 0o2621. 1-2 steps. Returns (A, C(COPINDEX), Z).
#[must_use]
pub fn prioplay(a_seed: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (a, stored, if skip { 0o02621 } else { 0o03071 })
}

/// `NEGDRIVE` @b21:0o3572 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window;
/// no Comanche055 counterpart): `CA BIT1 / TCF +2`. The CA word 0o34753
/// reads the live pool cell 0o4753 into A; the TCF (word 0o13575, exb 3)
/// lands Z on the yaYUL-resolved 0o3575 (own+3 — the second word of
/// POSDRIVE, skipping its CS BIT1). 2 steps. Returns (A, Z).
#[must_use]
pub fn negdrive(bit1_word: u16) -> (u16, u16) {
    (ca_cell(bit1_word), 0o03575)
}

/// `POS1CHK` @b33:0o2536 (SERVICER, FBANK window; no Comanche055
/// counterpart): `CAF BIT6 / TCF +2`. CAF reads the live pool cell
/// 0o4746 into A; the TCF (word 0o12541, exb 2) lands Z on 0o2541
/// (own+3, second word of POS2CHK). 2 steps. Returns (A, Z).
#[must_use]
pub fn pos1chk(bit6_word: u16) -> (u16, u16) {
    (ca_cell(bit6_word), 0o02541)
}

/// `GUIDSUB` @b31:0o2421 (LUNAR_LANDING_GUIDANCE_EQUATIONS, FBANK
/// window; no Comanche055 counterpart): `TS NGUIDSUB / TCF CALCRGVG`.
/// TS stores `wr15(pre-clamp A)` into erasable 0o1647; the TCF (word
/// 0o12753, exb 1) lands Z on 0o2753, or own+2 = 0o2423 when the clamp
/// skips it. 1-2 steps. Returns (A, C(NGUIDSUB), Z).
#[must_use]
pub fn guidsub(a_seed: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (a, stored, if skip { 0o02423 } else { 0o02753 })
}

/// `JOBSLP2` @b1:0o3010 (EXECUTIVE, FBANK window; Comanche055 VERBATIM):
/// `TS BUF+1 / TCF EJSCAN`. TS stores `wr15(pre-clamp A)` into erasable
/// 0o131; the TCF (word 0o13121, exb 3) lands Z on 0o3121, or own+2 =
/// 0o3012 when the clamp skips it. 1-2 steps. Returns (A, C(BUF+1), Z).
#[must_use]
pub fn jobslp2(a_seed: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (a, stored, if skip { 0o03012 } else { 0o03121 })
}

/// `NOSHIFT` @b10:0o3771 (RTB_OP_CODES, FBANK window; Comanche055
/// VERBATIM): `CAF ZERO / TCF OFFTUNIT-2`. CAF reads the live pool cell
/// 0o4755 into A; the TCF (word 0o13765, exb 3) lands BACKWARD on the
/// yaYUL-resolved 0o3765. 2 steps. Returns (A, Z).
#[must_use]
pub fn noshift(zero_word: u16) -> (u16, u16) {
    (ca_cell(zero_word), 0o03765)
}

/// `NORMUNX1` @b10:0o3725 (RTB_OP_CODES, FBANK window; Comanche055
/// VERBATIM): `CAF ONE / TCF NORMUNIT+1`. CAF reads the live pool cell
/// 0o4753 into A; the TCF (word 0o13730, exb 3) lands MID-ROUTINE on
/// 0o3730 (NORMUNIT sits at 0o3727 — the landing skips its CAF ZERO).
/// 2 steps. Returns (A, Z).
#[must_use]
pub fn normunx1(one_word: u16) -> (u16, u16) {
    (ca_cell(one_word), 0o03730)
}

/// `SETMINDB` @b20:0o2141 (DAP_INTERFACE_SUBROUTINES, FBANK window; the
/// Comanche055 SETMINDB label heads a different routine — DIFFERS):
/// `CAF NARROWDB / TCF SETMAXDB+1`. CAF reads the live in-window ROM
/// cell 0o2151 (windowed-ROM cells drop writes — feed the live read)
/// into A; the TCF (word 0o12131, exb 2) lands on 0o2131, BACKWARD past
/// the SETMAXDB entry. 2 steps. Returns (A, Z).
#[must_use]
pub fn setmindb(narrowdb_word: u16) -> (u16, u16) {
    (ca_cell(narrowdb_word), 0o02131)
}

// --- sw-26 sweep-7 batch (branch sw-24-symtab7, sweep26_differential.rs) ---
// Twelve smallest remaining selfcheck-passing unported roots of the 1880
// SELFCHECK-OK labels (symtab-anchored `scripts/rom_locate.py`, ranked by
// section size).  Skipped by design: the INDEX-fold/EXT-MP re-decode class
// (issue #19/#20), live NOVAC/INTPRET legs, the P51-P53 chains, ADS
// re-decode corners, plus two size-2 candidates in ragc corner classes
// (ZDATA2 `DXCH ALTSAVE` extended kaddr, ZEROING `TS L` register clamp).
// Quirks mirrored, never patched: CAF/CA of pool cells (UP70/UP71/UP72
// alias the ZERO/ONE/TWO pool cells 0o4755/0o4753/0o4752, BIT1 aliases ONE
// at 0o4753) or of fixed cells (FOURTEEN 0o4317) reads the LIVE cell;
// `CA FUNCTION` targets erasable 0o1750 — seed it, reads do NOT alias;
// cls-1 words with nonzero exb nibble are unconditional TCFs landing Z on
// `inst_data & 0o7777` — including FORWARD into fixed bank 3 (TPMODE ->
// NEWMODE 0o6063) and yaYUL-resolved offset operands (`TCF +2` -> own+2,
// `GOQTRIMG +1` -> own+3); `TS k` stores `wr15(pre-clamp A)` and its armed
// clamp skips the following TCF, landing Z on own+2.  V7xUPDAT entries sit
// in SUPERBANK 0o43 (row 0o43): arm via write_io(0o7, 0o000100) unshifted,
// cell 0o4 = (0o43 - 0o10) << 10.
// ===========================================================================

/// `GTSGO+ON` @b21:0o3112 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window; no
/// Comanche055 counterpart): `CAF TWO / TCF GOQTRIMG +1`. CAF reads the
/// live pool cell 0o4752 into A; the TCF (word 0o13115, exb 1) lands Z on
/// 0o3115, skipping GOQTRIMG's head. 2 steps. Returns (A, Z).
#[must_use]
pub fn gtsgo_on(two_word: u16) -> (u16, u16) {
    (ca_cell(two_word), 0o03115)
}

/// `LRPOSCAN` @b25:0o3526 (P20-P25, FBANK window; no Comanche055
/// counterpart): `CAF FOURTEEN / TCF LRPOSNXT`. CAF reads the live fixed
/// constant cell 0o4317 into A; the TCF (word 0o13475, exb 1) lands Z on
/// 0o3475. 2 steps. Returns (A, Z).
#[must_use]
pub fn lrposcan(fourteen_word: u16) -> (u16, u16) {
    (ca_cell(fourteen_word), 0o03475)
}

/// `POSFNCT1` @b21:0o3227 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window; no
/// Comanche055 counterpart): `CAF BIT1 / TCF +2`. CAF reads the live pool
/// cell 0o4753 (BIT1 aliases ONE) into A; the TCF (word 0o13232, exb 1)
/// lands Z on the yaYUL-resolved own+2 = 0o3232. 2 steps. Returns (A, Z).
#[must_use]
pub fn posfnct1(bit1_word: u16) -> (u16, u16) {
    (ca_cell(bit1_word), 0o03232)
}

/// `SCALSTRT` @b21:0o3464 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window; no
/// Comanche055 counterpart): `CA FUNCTION / TCF SCALDONE`. CA reads
/// erasable 0o1750 into A (seedable: plain RAM reads do not alias); the
/// TCF (word 0o13506, exb 1) lands Z on 0o3506. 2 steps. Returns (A, Z).
#[must_use]
pub fn scalstrt(function_word: u16) -> (u16, u16) {
    (ca_cell(function_word), 0o03506)
}

/// `SETMARK` @b10:0o2527 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF ZERO / TCF JOBXCHS`. CAF reads the live
/// pool cell 0o4755 into A; the TCF (word 0o12775, exb 1) lands Z on
/// 0o2775. 2 steps. Returns (A, Z).
#[must_use]
pub fn setmark(zero_word: u16) -> (u16, u16) {
    (ca_cell(zero_word), 0o02775)
}

/// `SETNORM` @b10:0o2535 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `CAF ONE / TCF JOBXCHS`. CAF reads the live
/// pool cell 0o4753 into A; the TCF (word 0o12775, exb 1) lands Z on
/// 0o2775. 2 steps. Returns (A, Z).
#[must_use]
pub fn setnorm(one_word: u16) -> (u16, u16) {
    (ca_cell(one_word), 0o02775)
}

/// `TPMODE` @b10:0o3634 (RTB_OP_CODES, FBANK window; Comanche055
/// VERBATIM): `CAF ONE / TCF NEWMODE`. CAF reads the live pool cell
/// 0o4753 into A; the TCF (word 0o16063, exb 3) lands Z FORWARD into the
/// unbanked fixed bank 3 at 0o6063. 2 steps. Returns (A, Z).
#[must_use]
pub fn tpmode(one_word: u16) -> (u16, u16) {
    (ca_cell(one_word), 0o06063)
}

/// `TRANS4` @b17:0o2352 (Q,R-AXES_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `CA FOUR / TCF TSNUMBRT`. CA reads the live
/// pool cell 0o4751 into A; the TCF (word 0o12216, exb 1) lands Z on
/// 0o2216. 2 steps. Returns (A, Z).
#[must_use]
pub fn trans4(four_word: u16) -> (u16, u16) {
    (ca_cell(four_word), 0o02216)
}

/// `TSENSE` @b17:0o2176 (Q,R-AXES_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `TS SENSETYP / TCF QRCONTRL`. TS stores
/// `wr15(pre-clamp A)` into erasable 0o1500; the TCF (word 0o12232, exb
/// 1) lands Z on 0o2232, or own+2 = 0o2200 when the clamp skips it. 1-2
/// steps. Returns (A, C(SENSETYP), Z).
#[must_use]
pub fn tsense(a_seed: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (a, stored, if skip { 0o02200 } else { 0o02232 })
}

/// `V70UPDAT` @b43:0o3751 (UPDATE_PROGRAM, SUPERBANK 0o43; Comanche055
/// VERBATIM): `CAF UP70 / TCF V73UPDAT +1`. CAF reads the live pool cell
/// 0o4755 (UP70 aliases ZERO) into A; the TCF (word 0o13760, exb 3) lands
/// Z on 0o3760, mid-UPDATE past the V73UPDAT head. 2 steps. Returns
/// (A, Z).
#[must_use]
pub fn v70updat(up70_word: u16) -> (u16, u16) {
    (ca_cell(up70_word), 0o03760)
}

/// `V71UPDAT` @b43:0o3753 (UPDATE_PROGRAM, SUPERBANK 0o43; Comanche055
/// VERBATIM): `CAF UP71 / TCF V73UPDAT +1`. CAF reads the live pool cell
/// 0o4753 (UP71 aliases ONE); the TCF (word 0o13760) lands Z on 0o3760.
/// 2 steps. Returns (A, Z).
#[must_use]
pub fn v71updat(up71_word: u16) -> (u16, u16) {
    (ca_cell(up71_word), 0o03760)
}

/// `V72UPDAT` @b43:0o3755 (UPDATE_PROGRAM, SUPERBANK 0o43; Comanche055
/// VERBATIM): `CAF UP72 / TCF V73UPDAT +1`. CAF reads the live pool cell
/// 0o4752 (UP72 aliases TWO); the TCF (word 0o13760) lands Z on 0o3760.
/// 2 steps. Returns (A, Z).
#[must_use]
pub fn v72updat(up72_word: u16) -> (u16, u16) {
    (ca_cell(up72_word), 0o03760)
}

// --- sw-27 symtab sweep-8: DISPLAY_INTERFACE size-3 TS+CAF+TCF roots ------
// All live in FBANK window row = bank 0o10, share `TS PLAYTEM1` (erasable
// 0o155, rope word 0o54155) and land on GOFLASH2 0o2501 / GODSPRS 0o2640 /
// GODSPR2 0o2454. One armed-TS root helper: the clamp skips the CAF, but
// the TCF at own+2 still runs, so Z = land on BOTH arms.

/// Shared shape: `TS PLAYTEM1 / CAF <op> / TCF <land>` (ragc `ts`+`ca`+TCF).
/// Armed clamp skips the CAF (A stays clamped); unarmed CAF overwrites A
/// with `se(live op word)`. Store is always `wr15(pre-clamp A)`.
#[inline]
fn ts_caf_tcf(a_seed: u16, op_word: u16, land: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (if skip { a } else { ca_cell(op_word) }, stored, land)
}

/// `GOMARK3` @b10:0o2342 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `TS PLAYTEM1 / CAF MARK3MSK / TCF GOFLASH2`.
/// MARK3MSK = windowed cell 0o3506, live. 3 steps unarmed, 2 armed.
/// Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomark3(a_seed: u16, mark3msk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, mark3msk_word, 0o02501)
}

/// `GOMARK4` @b10:0o2345 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// MARK4MSK / TCF GOFLASH2`. MARK4MSK = 0o3507. Same shape as
/// [`gomark3`]. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomark4(a_seed: u16, mark4msk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, mark4msk_word, 0o02501)
}

/// `GOMARKF` @b10:0o2334 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// MARKFMSK / TCF GOFLASH2`. MARKFMSK = 0o3032. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomarkf(a_seed: u16, markfmsk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, markfmsk_word, 0o02501)
}

/// `GOMARK3R` @b10:0o2362 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// MARK3MSK / TCF GODSPRS` (0o2640). Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomark3r(a_seed: u16, mark3msk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, mark3msk_word, 0o02640)
}

/// `GOMARKFR` @b10:0o2353 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// MARKFMSK / TCF GODSPRS` (0o2640). Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomarkfr(a_seed: u16, markfmsk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, markfmsk_word, 0o02640)
}

/// `GOMARKR` @b10:0o2350 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF BIT15
/// / TCF GODSPR2` (0o2454). BIT15 = pool cell 0o4735, live. Returns
/// (A, C(PLAYTEM1), Z).
#[must_use]
pub fn gomarkr(a_seed: u16, bit15_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bit15_word, 0o02454)
}

/// `GOPERF2` @b10:0o2631 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// PERF2MSK / TCF GOFLASH2`. PERF2MSK = 0o3502. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn goperf2(a_seed: u16, perf2msk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, perf2msk_word, 0o02501)
}

/// `GOPERFS` @b10:0o2626 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// PERFMASK / TCF GOFLASH2`. PERFMASK = 0o3476. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn goperfs(a_seed: u16, perfmasks_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, perfmasks_word, 0o02501)
}

/// `REFLASH` @b10:0o2460 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// REDOMASK / TCF GOFLASH2`. REDOMASK = 0o3505. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn reflash(a_seed: u16, redomask_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, redomask_word, 0o02501)
}

/// `REFLASHR` @b10:0o2463 (no Comanche055 counterpart): `TS PLAYTEM1 / CAF
/// REDOMASK / TCF GODSPRS` (0o2640). Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn reflashr(a_seed: u16, redomask_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, redomask_word, 0o02640)
}

/// `REGODSP` @b10:0o2466 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF BIT14
/// / TCF GOFLASH2`. BIT14 = pool cell 0o4736, live. Returns (A,
/// C(PLAYTEM1), Z).
#[must_use]
pub fn regodsp(a_seed: u16, bit14_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bit14_word, 0o02501)
}

/// `REGODSPR` @b10:0o2471 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF BIT14
/// / TCF GODSPR2` (0o2454). Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn regodspr(a_seed: u16, bit14_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bit14_word, 0o02454)
}

// --- sw-28 symtab sweep-9: size-3 TS/CAF/TCF + CAF/TS/TCF roots -----------
// Seven DISPLAY_INTERFACE roots stay in the bank 0o10 FBANK window and
// reuse the sweep-8 `ts_caf_tcf` shape (TS store cell parameterized:
// PLAYTEM1 0o155 / PLAYTEM4 0o160 / RDES 0o1313). Four roots in other
// banks invert the order (CAF/CA first, then TS): the CA loads A with
// `se(live op word)`, whose bit15 == bit14 makes the TS clamp arms
// structurally unreachable, so all 3 steps always run.
// Skipped by design: GOPERF4R/WHATEXIT/C33JMP (TC tail jumps away, second
// word never executes — not self-contained), MARKPERF (standalone MASK
// re-decode corner), POSCHECK/SETTIME/ENDMODE (INDEX-fold, issue #19
// class), EXTEND-BZMF/EXTEND-DCA roots (re-decode corners).

/// Shared shape: `CA/CAF <op> / TS <cell> / TCF <land>`. The CA loads A
/// with `se(live op word)`; the following TS stores `wr15(A)` and its
/// clamp never arms on a sign-extended value (bit15 == bit14), so the
/// TCF at own+2 always runs: Z = land. 3 steps. Returns (A, C(cell), Z).
#[inline]
fn caf_ts_tcf(op_word: u16, land: u16) -> (u16, u16, u16) {
    let a = ca_cell(op_word);
    let (a, stored, _skip) = ts_cell(a);
    (a, stored, land)
}

/// `CLOCPLAY` @b10:0o2474 (DISPLAY_INTERFACE_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `TS PLAYTEM1 / CAF CLOCKCON / TCF GOFLASH2`
/// (0o2501). CLOCKCON = windowed cell 0o3544, live. Returns (A,
/// C(PLAYTEM1), Z).
#[must_use]
pub fn clocplay(a_seed: u16, clockcon_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, clockcon_word, 0o02501)
}

/// `EXDSPRET` @b10:0o2621 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// BIT15+6 / TCF GOFLASH2` (0o2501). BIT15+6 = fixed cell 0o7737, live.
/// Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn exdspret(a_seed: u16, bit15p6_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bit15p6_word, 0o02501)
}

/// `GODSPRET` @b10:0o2447 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// BIT6 / TCF GOFLASH2` (0o2501). BIT6 = ROM-backed pool cell 0o4746,
/// read live. Returns (A, C(PLAYTEM1), Z).
#[must_use]
pub fn godspret(a_seed: u16, bit6_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bit6_word, 0o02501)
}

/// `PRIODSPR` @b10:0o2505 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// BITS7+4 / TCF GODSPRS` (0o2640). BITS7+4 = windowed 0o3524. Returns
/// (A, C(PLAYTEM1), Z).
#[must_use]
pub fn priodspr(a_seed: u16, bits7p4_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, bits7p4_word, 0o02640)
}

/// `GOPERF2R` @b10:0o2711 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// PERF2MSK / TCF GODSPRS` (0o2640). PERF2MSK = windowed 0o3502. Returns
/// (A, C(PLAYTEM1), Z).
#[must_use]
pub fn goperf2r(a_seed: u16, perf2msk_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, perf2msk_word, 0o02640)
}

/// `GOPERFRS` @b10:0o2706 (Comanche055 VERBATIM): `TS PLAYTEM1 / CAF
/// PERFMASK / TCF GODSPRS` (0o2640). PERFMASK = windowed 0o3476. Returns
/// (A, C(PLAYTEM1), Z).
#[must_use]
pub fn goperfrs(a_seed: u16, perfmasks_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, perfmasks_word, 0o02640)
}

/// `GODSPR2` @b10:0o2454 (Comanche055 VERBATIM): `TS PLAYTEM4 / CAF ZERO
/// / TCF GODSPRS1` (0o2642). PLAYTEM4 = erasable 0o160 (word 0o54160);
/// ZERO = pool cell 0o4755, live. Returns (A, C(PLAYTEM4), Z).
#[must_use]
pub fn godspr2(a_seed: u16, zero_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, zero_word, 0o02642)
}

/// `RRTONLY` @b25:0o2252 (P20-P25, FBANK window; no Comanche055
/// counterpart): `TS RDES / CAF ZERO / TCF RR1AXIS` (0o2257). RDES =
/// erasable 0o1313 (word 0o55313); ZERO = pool 0o4755. Returns (A,
/// C(RDES), Z).
#[must_use]
pub fn rrtonly(a_seed: u16, zero_word: u16) -> (u16, u16, u16) {
    ts_caf_tcf(a_seed, zero_word, 0o02257)
}

/// `NORDSTAL` @b25:0o2467 (P20-P25, FBANK window; no Comanche055
/// counterpart): `CAF ZERO / TS RADCADR / TCF DESRTRN` (0o2463). ZERO =
/// pool 0o4755 live; RADCADR = erasable 0o1303. 3 steps, clamp cannot
/// arm. Returns (A, C(RADCADR), Z).
#[must_use]
pub fn nordstal(zero_word: u16) -> (u16, u16, u16) {
    caf_ts_tcf(zero_word, 0o02463)
}

/// `RATEDAMP` @b16:0o3220 (P-AXIS_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `CA ZERO / TS P-RHCCTR / TCF RATERROR`
/// (0o3232). ZERO = pool 0o4755 live; P-RHCCTR = erasable 0o0043.
/// Returns (A, C(P-RHCCTR), Z).
#[must_use]
pub fn ratedamp(zero_word: u16) -> (u16, u16, u16) {
    caf_ts_tcf(zero_word, 0o03232)
}

/// `NORLITE` @b33:0o3532 (SERVICER, FBANK window; no Comanche055
/// counterpart): `CA LRLCTR / TS LRRCTR / TCF VMEASCHK` (0o3250). LRLCTR
/// = erasable 0o1670, LRRCTR = 0o1671, both live. Returns (A,
/// C(LRRCTR), Z).
#[must_use]
pub fn norlite(lrlctr_word: u16) -> (u16, u16, u16) {
    caf_ts_tcf(lrlctr_word, 0o03250)
}

/// `POOFIZZ` @b4:0o2263 (FRESH_START_AND_RESTART, FBANK window; the
/// Comanche055 POOFIZZ section is a DIFFERENT routine): `CAF V37QCAD /
/// TS TEMPFLSH / TCF GOGOPROG` (0o2230). V37QCAD = windowed 0o2370,
/// live; TEMPFLSH = erasable 0o0374. Returns (A, C(TEMPFLSH), Z).
#[must_use]
pub fn poofizz(v37qcad_word: u16) -> (u16, u16, u16) {
    caf_ts_tcf(v37qcad_word, 0o02230)
}

/// `ENDLRH` @b34:0o3617 (SERVICER, FBANK window; no Comanche055
/// counterpart): `TC ENDOFJOB` (0o5155). One step: ragc `tc` lands Z on
/// `word & 0o7777` and parks the executing pc cell (own+1) into the
/// L/Q cell; A untouched. Returns (Z, Q).
#[must_use]
pub fn endlrh(pc_park: u16) -> (u16, u16) {
    (0o05155, pc_park)
}

/// `ENDPASTE` @fixed:0o4143 (PINBALL_GAME__BUTTONS_AND_LIGHTS; no
/// Comanche055 counterpart): `TC ENDOFJOB` (0o5155). Same one-step
/// shape as `endlrh`. Returns (Z, Q).
#[must_use]
pub fn endpaste(pc_park: u16) -> (u16, u16) {
    (0o05155, pc_park)
}

/// `UPDTMEND` @b42-super:0o2032 (EXTENDED_VERBS, SUPERBANK window; no
/// Comanche055 counterpart): `TC ENDEXT` (0o5472). Returns (Z, Q).
#[must_use]
pub fn updtmend(pc_park: u16) -> (u16, u16) {
    (0o05472, pc_park)
}

/// `THDUMP` @b31:0o2326 (THROTTLE_CONTROL_ROUTINES, FBANK window; no
/// Comanche055 counterpart): `TC RTNHOLD` (0o1607). Returns (Z, Q).
#[must_use]
pub fn thdump(pc_park: u16) -> (u16, u16) {
    (0o01607, pc_park)
}

/// `ULLAGOFF` @b36:0o2566 (BURN BABY BURN, FBANK window; no Comanche055
/// counterpart): `TC NOULLAGE` (0o2657). Returns (Z, Q).
#[must_use]
pub fn ullagoff(pc_park: u16) -> (u16, u16) {
    (0o02657, pc_park)
}

/// `P72` @b35:0o2036 (P32-P35_P72-P75, FBANK window; no Comanche055
/// counterpart): `TC AVFLAGP` (0o2361). Returns (Z, Q).
#[must_use]
pub fn p72(pc_park: u16) -> (u16, u16) {
    (0o02361, pc_park)
}

/// `P73` @b35:0o2225 (P32-P35_P72-P75, FBANK window; no Comanche055
/// counterpart): `TC AVFLAGP` (0o2361), the second AVFLAGP bounce.
/// Returns (Z, Q).
#[must_use]
pub fn p73(pc_park: u16) -> (u16, u16) {
    (0o02361, pc_park)
}

/// `MIXAD` @b41-super:0o2260 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; no Comanche055 counterpart): `TC MIXTEMP`
/// (0o0125). Returns (Z, Q).
#[must_use]
pub fn mixad(pc_park: u16) -> (u16, u16) {
    (0o00125, pc_park)
}

/// `TCWAIT` @fixed:0o4352 (PINBALL_GAME__BUTTONS_AND_LIGHTS; no
/// Comanche055 counterpart): `TC WAITLIST` (0o5203). Returns (Z, Q).
#[must_use]
pub fn tcwait(pc_park: u16) -> (u16, u16) {
    (0o05203, pc_park)
}

/// `SELFCHK` @b43-super:0o3363 (AGC_BLOCK_TWO_SELF-CHECK, SUPERBANK
/// window; no Comanche055 counterpart): `TC SMODECHK` (0o3326).
/// Returns (Z, Q).
#[must_use]
pub fn selfchk(pc_park: u16) -> (u16, u16) {
    (0o03326, pc_park)
}

/// `GEOIMUTT` @b37:0o2004 (IMU_PERFORMANCE_TESTS_2, FBANK window; no
/// Comanche055 counterpart): `TC IMUZERR` (0o2325). Returns (Z, Q).
#[must_use]
pub fn geoimutt(pc_park: u16) -> (u16, u16) {
    (0o02325, pc_park)
}

/// `GOALMCYC` @b41-super:0o2352 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; no Comanche055 counterpart): `TC ALMCYCLE`
/// (0o4145). Returns (Z, Q).
#[must_use]
pub fn goalmcyc(pc_park: u16) -> (u16, u16) {
    (0o04145, pc_park)
}


// --- sw-28 symtab sweep-11: size-3/4 CS-family + double-TS roots ----------
// Twelve SYMTAB-anchored roots (all SELFCHECK-OK) whose bodies run to
// completion before the tail TCF: no INDEX folds, no EXTEND re-decode, no
// dead mid-body jumps. ragc quirks mirrored:
// * A CS-loaded A is the ones-complement of a `se` image, so bit15 ==
//   bit14 survives the complement: any TS fed by CS|CA|CAF has its clamp
//   arms structurally unreachable (generalizes the sw-17 CAF note) and
//   always runs all words.
// * Only roots starting with a raw-A `TS` have armable clamps; the armed
//   skip eats exactly the word at own+1 and the TCF at own+2 still runs
//   (sw-27), so Z = land on both arms.
// * MASK is the standalone cls-7 op through the read_s15 port
//   (`mask_mem`); pool operand cells 0o47xx are ROM-backed and read live.

/// Shared shape: `TS <cell> / CS <op> / TCF <land>`. Armed clamp skips the
/// CS (A stays clamped); unarmed CS loads `~se(op)`. Store is always
/// `wr15(pre-clamp A)`, Z = land on both arms.
#[inline]
fn ts_cs_tcf(a_seed: u16, op_word: u16, land: u16) -> (u16, u16, u16) {
    let (a, stored, skip) = ts_cell(a_seed);
    (if skip { a } else { cs_cell(op_word) }, stored, land)
}

/// Shared shape: `CS <op> / TS <cell> / ...`. The CS image cannot arm the
/// TS clamp; returns (A-after-TS, stored, never-skipped).
#[inline]
fn cs_ts(op_word: u16) -> (u16, u16) {
    let (a, stored, _) = ts_cell(cs_cell(op_word));
    (a, stored)
}

/// `BADEND` @b7:0o3653 (IMU_MODE_SWITCHING_ROUTINES, FBANK window;
/// Comanche055 VERBATIM): `TS RUPTREG2 / CS ZERO / TCF GOODEND + 2`
/// (0o3660). ZERO = pool cell 0o4755, ROM-backed, read live. RUPTREG2 =
/// erasable 0o071. 3 steps unarmed, 2 armed. Returns (A, C(RUPTREG2), Z).
#[must_use]
pub fn badend(a_seed: u16, zero_word: u16) -> (u16, u16, u16) {
    ts_cs_tcf(a_seed, zero_word, 0o03660)
}

/// `IGNITE1` @b36:0o3122 (BURN BABY BURN MASTER IGNITION ROUTINE, FBANK
/// window; no Comanche055 counterpart): `CS CNTDNDEX / TS DISPDEX / TCF
/// ENDOFJOB` (fixed 0o5155). CNTDNDEX = pool cell 0o4762, ROM-backed,
/// read live; DISPDEX = erasable 0o1162. Clamp cannot arm: 3 steps.
/// Returns (A, C(DISPDEX), Z).
#[must_use]
pub fn ignite1(cntdndex_word: u16) -> (u16, u16, u16) {
    let (a, stored) = cs_ts(cntdndex_word);
    (a, stored, 0o05155)
}

/// `DEFUNCT` @b21:0o3237 (TRIM_GIMBAL_CONTROL_SYSTEM, FBANK window; no
/// Comanche055 counterpart): `TS K2CNTRAL / TS K2CNTRAL + 1 / TCF FUNCT2`
/// (0o3246). Stores to erasables 0o1741/0o1742. Armed clamp skips the
/// second TS: its cell keeps the harness's fresh-zero value (3rd return
/// is the expected C(K2CNTRAL + 1)). Returns (A, C0, C1, Z).
#[must_use]
pub fn defunct(a_seed: u16) -> (u16, u16, u16, u16) {
    let (a1, st0, skip) = ts_cell(a_seed);
    if skip {
        (a1, st0, 0, 0o03246)
    } else {
        let (a2, st1, _) = ts_cell(a1);
        (a2, st0, st1, 0o03246)
    }
}

/// `FCOMPSET` @b31:0o2226 (THROTTLE_CONTROL_ROUTINES, FBANK window; no
/// Comanche055 counterpart): `CS FMAXODD / AD FP / TCF FLATOUT2`
/// (0o2240). FMAXODD = windowed ROM cell 0o2002 (read live); FP =
/// erasable 0o1467. AD adds `se(fp word)` with end-around carry. 3 steps.
/// Returns (A, Z).
#[must_use]
pub fn fcompset(fmaxodd_word: u16, fp_word: u16) -> (u16, u16) {
    (s16a(cs_cell(fmaxodd_word), ca_cell(fp_word)), 0o02240)
}

/// `POS2CHK` @b33:0o2540 (SERVICER, FBANK window; no Comanche055
/// counterpart): `CAF BIT7 / TC POSTST` (0o3674). BIT7 = pool cell
/// 0o4745, ROM-backed, read live. The trailing `TCF UPDATCHK` is a dead
/// tail (TC jumps away, never executes). ragc `tc` parks the executing pc
/// cell (own+2 = entry + 2) into Q. 2 steps. Returns (A, Z, Q).
#[must_use]
pub fn pos2chk(bit7_word: u16, pc_park: u16) -> (u16, u16, u16) {
    (ca_cell(bit7_word), 0o03674, pc_park)
}

/// `ZERODATA` @b21:0o3047 (LANDING_ANALOG_DISPLAYS, FBANK window; no
/// Comanche055 counterpart): `CAF ZERO / TS L / TCF ZDATA2` (0o2261).
/// ZERO = pool 0o4755 live; the TS targets the L register cell 0o1
/// through the plain wr15 cell port (ragc routes register-file cells
/// like any cell). Clamp cannot arm: 3 steps. Returns (A, C(L), Z).
#[must_use]
pub fn zerodata(zero_word: u16) -> (u16, u16, u16) {
    caf_ts_tcf(zero_word, 0o02261)
}


/// `+QMIN` @b17:0o2304 (Q,R-AXES_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `CA 14MS / TS TJU / CS 14MS / TCF MINQR`
/// (0o2320). 14MS = windowed ROM cell 0o3136 (operand bit 11 set: the
/// class digit only carries the opcode, `k = word & 0o7777` — read
/// LIVE); TJU = erasable 0o1525. Store is `wr15(se(14MS))`; final A =
/// `~se(14MS)` (the trailing CS). 4 steps.
/// Returns (A, C(TJU), Z).
#[must_use]
pub fn plus_qmin(ms14_word: u16) -> (u16, u16, u16) {
    let (_, stored, _) = ts_cell(ca_cell(ms14_word));
    (cs_cell(ms14_word), stored, 0o02320)
}

/// `-QMIN` @b17:0o2310 (same module; no Comanche055 counterpart):
/// `CS 14MS / TS TJU / CA 14MS / TCF MINQR` (0o2320). Mirror of
/// [`plus_qmin`]: store is `wr15(~se(14MS))` (ragc `wr15` folds bit 15
/// out through the bit-14-as-sign correction), final A = `se(14MS)`.
/// 4 steps. Returns (A, C(TJU), Z).
#[must_use]
pub fn minus_qmin(ms14_word: u16) -> (u16, u16, u16) {
    let (_, stored) = cs_ts(ms14_word);
    (ca_cell(ms14_word), stored, 0o02320)
}

/// `DOWNGTS` @b20:0o3712 (AOSTASK_AND_AOSJOB, FBANK window; no
/// Comanche055 counterpart): `CAF ZERO / TS ALLOWGTS / TS INGTS / TCF
/// DOCKTEST` (0o2777). ZERO = pool 0o4755 live; ALLOWGTS = erasable
/// 0o1502, INGTS = 0o1632 (distinct mod 0o2000, no alias collision).
/// Clamp cannot arm: both stores = `wr15(se(zero))`, 4 steps.
/// Returns (A, C(ALLOWGTS), C(INGTS), Z).
#[must_use]
pub fn downgts(zero_word: u16) -> (u16, u16, u16, u16) {
    let a = ca_cell(zero_word);
    let (a, st0, _) = ts_cell(a);
    let (a, st1, _) = ts_cell(a);
    (a, st0, st1, 0o02777)
}

/// Shared shape: `CS <op> / MASK <mcell> / TS <cell> / TCF <land>`. CS
/// image cannot arm the MASK (A := `se(oc(A) & 0o7777 & (mcell & 0o7777))`)
/// keeps bit15 == bit14, so the TS clamp cannot arm: 4 steps on every
/// seed. Returns (A, C(cell), Z).
#[inline]
fn cs_mask_ts_tcf(op_word: u16, mask_word: u16, land: u16) -> (u16, u16, u16) {
    let (a, stored, _) = ts_cell(mask_mem(cs_cell(op_word), mask_word));
    (a, stored, land)
}

/// `CHECKIN` @b17:0o2300 (Q,R-AXES_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `CS TEMP31 / MASK OCT63 / TS OLDQRMIN / TCF
/// XTRANS` (0o3112). TEMP31 = erasable 0o1736; OCT63 = windowed ROM cell
/// 0o2351 (read live); OLDQRMIN = erasable 0o1461. Returns (A,
/// C(OLDQRMIN), Z).
#[must_use]
pub fn checkin(temp31_word: u16, oct63_word: u16) -> (u16, u16, u16) {
    cs_mask_ts_tcf(temp31_word, oct63_word, 0o03112)
}

/// `NODVMON1` @b33:0o2342 (SERVICER, FBANK window; no Comanche055
/// counterpart): `CS AUXFLBIT / MASK FLAGWRD6 / TS FLAGWRD6 / TCF
/// USEJETS` (0o2375). AUXFLBIT = pool 0o4752 (ROM-backed, live); the
/// MASK reads FLAGWRD6 (erasable 0o102) *before* the TS overwrites it.
/// Returns (A, C(FLAGWRD6), Z).
#[must_use]
pub fn nodvmon1(auxflbit_word: u16, flagwr6_seed: u16) -> (u16, u16, u16) {
    cs_mask_ts_tcf(auxflbit_word, flagwr6_seed, 0o02375)
}

/// `USEGTS` @b33:0o2336 (SERVICER, FBANK window; no Comanche055
/// counterpart): `CS USEQRJTS / MASK DAPBOOLS / TS DAPBOOLS / TCF
/// SERVOUT` (0o2400). USEQRJTS = pool 0o4736 (ROM-backed, live);
/// DAPBOOLS = erasable 0o111, read by the MASK before the TS overwrites.
/// Returns (A, C(DAPBOOLS), Z).
#[must_use]
pub fn usegts(useqrjts_word: u16, dapbools_seed: u16) -> (u16, u16, u16) {
    cs_mask_ts_tcf(useqrjts_word, dapbools_seed, 0o02400)
}

// ---- sw-29 symtab sweep-12 batch (sweep31_differential.rs): twelve
// SIZE-1 `TC <land>` roots, the smallest remaining SELFCHECK-OK unported
// sections. All share the sweep-10 one-step shape: ragc `tc` lands Z on
// `inst_data & 0o7777` and ALWAYS parks the executing pc cell (own+1)
// into the L/Q cell; A untouched.

/// `CL1/NET+` @b20:0o3466 (AOSTASK_AND_AOSJOB, FBANK window; no
/// Comanche055 counterpart): `TC DO1/NET+` (0o3730). One step: Z lands
/// on the raw operand, Q cell parks own+1; A untouched. Returns (Z, Q).
#[must_use]
pub fn cl1_net_plus(pc_park: u16) -> (u16, u16) {
    (0o03730, pc_park)
}

/// `DKALT` @b16:0o3445 (P-AXIS_RCS_AUTOPILOT, FBANK window; no
/// Comanche055 counterpart): `TC ALTSYST` (0o3435). Same one-step TC
/// shape as `endlrh`. Returns (Z, Q).
#[must_use]
pub fn dkalt(pc_park: u16) -> (u16, u16) {
    (0o03435, pc_park)
}

/// `DP1OUTSF` @b40-super:0o2744 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; shared verbatim with Comanche055): `TC DPOUT`
/// (0o2757). Returns (Z, Q).
#[must_use]
pub fn dp1outsf(pc_park: u16) -> (u16, u16) {
    (0o02757, pc_park)
}

/// `END2DEC` @b40-super:0o3341 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; shared verbatim with Comanche055): `TC DSPDCWD1`
/// (0o3267). Returns (Z, Q).
#[must_use]
pub fn end2dec(pc_park: u16) -> (u16, u16) {
    (0o03267, pc_park)
}

/// `ENDCHKG` @b37:0o2366 (IMU_PERFORMANCE_TESTS_2, FBANK window; the
/// Comanche055 IMU_CALIBRATION_AND_ALIGNMENT section is verbatim):
/// `TC QPLACE` (0o1417). Returns (Z, Q).
#[must_use]
pub fn endchkg(pc_park: u16) -> (u16, u16) {
    (0o01417, pc_park)
}

/// `GOPROG2` @b5:0o2766 (FRESH_START_AND_RESTART, FBANK window; the
/// Comanche055 GOPROG2 heads a different routine - name collision):
/// `TC STARTSB2` (0o3157). Returns (Z, Q).
#[must_use]
pub fn goprog2(pc_park: u16) -> (u16, u16) {
    (0o03157, pc_park)
}

/// `LOADLV1` @b41-super:0o2001 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; shared verbatim with Comanche055): `TC LOADLV`
/// (0o3020). Returns (Z, Q).
#[must_use]
pub fn loadlv1(pc_park: u16) -> (u16, u16) {
    (0o03020, pc_park)
}

/// `LRALT` @b25:0o3102 (P20-P25, FBANK window; no Comanche055
/// counterpart): `TC INITREAD -1` (0o3122, the assembled predecessor
/// cell - ragc lands Z on the raw operand field). Returns (Z, Q).
#[must_use]
pub fn lralt(pc_park: u16) -> (u16, u16) {
    (0o03122, pc_park)
}

/// `NVSUBB` @b41-super:0o2000 (PINBALL_GAME__BUTTONS_AND_LIGHTS,
/// SUPERBANK window; shared verbatim with Comanche055): `TC NVSUB1`
/// (0o3557). Returns (Z, Q).
#[must_use]
pub fn nvsubb(pc_park: u16) -> (u16, u16) {
    (0o03557, pc_park)
}

/// `P70` @b21:0o2067 (P70-P71, FBANK window; no Comanche055
/// counterpart): `TC LEGAL?` (0o2105). Returns (Z, Q).
#[must_use]
pub fn p70(pc_park: u16) -> (u16, u16) {
    (0o02105, pc_park)
}

/// `P71` @b21:0o2072 (P70-P71, FBANK window; no Comanche055
/// counterpart): `TC LEGAL?` (0o2105), the second LEGAL? bounce.
/// Returns (Z, Q).
#[must_use]
pub fn p71(pc_park: u16) -> (u16, u16) {
    (0o02105, pc_park)
}

/// `P74` @b35:0o2457 (P34-P35,_P74-P75, FBANK window; shared verbatim
/// with Comanche055): `TC AVFLAGP` (0o2361), third AVFLAGP bounce
/// after P72/P73. Returns (Z, Q).
#[must_use]
pub fn p74(pc_park: u16) -> (u16, u16) {
    (0o02361, pc_park)
}

// ===========================================================================
// sw-30 REAL-LOGIC tier: size-4..8 self-contained arithmetic/logic bodies
// (INDEX fold, CA/CS/AD/ADS/TS/XCH math, CCS-cell scanner, EXT BZMF arms).
// Every landing is the raw TC/TCF/BZMF operand field — a ledger-verified
// label cell (NEXTCDU, LVMINLM, ZEROLSTY(+3), POSALPH(+2), GOODARG+1,
// FUNCT2/DEFUNCT/NEGFNCT2, C13STALL-via-RESETRPT) — the root never executes
// past the jump. ragc quirks mirrored, ragc-core NEVER patched:
// * ragc `cs` complements INTO A (not L): the `CS`-class word of cell 0
//   (source `COM`) is a full 16-bit ones-complement of A;
// * `xch`/`ts`/`ccs`/`ads` address through `get_kaddr_ram` (11-bit field),
//   `ca`/`cs`/`ad` through `get_data_bits` (12-bit): bit11 IS address;
// * `ccs` on a cell scans C(k), NOT A: positive arm stores C(k)-1 into A,
//   zero arm A:=0 & own+2, negative arm (C(k)^0xFFFF)-1 & own+3,
//   -0-cell arm A:=0 & own+4 (PC cell reads own+1 during the step);
// * EXT BZMF (cls-6 word after EXTEND) falls through only for
//   0 < A_raw < 0o100000, taking Z := raw 12-bit operand with NO Q park;
// * `ts` overflow arms clamp A and skip the NEXT word, storing the
//   PRE-clamp value; a CS/COM-fed TS is structurally UNARMABLE (~x keeps
//   bit15==bit14, so ~x & 0xC000 is 0x0000 or 0xC000, never 0x4000/0x8000
//   bands);
// * pool cells 0o47xx are fixed-bank-2 ROM: harness feeds the LIVE words.
// ===========================================================================

/// Output of [`comneg`]: final A, the COMMAND-cell store (`None` when the
/// BZMF arm left early), the landed Z, the TC Q-park (`None` on the BZMF
/// arm — it does not park) and the executed instruction count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComnegOut {
    pub a: u16,
    pub command: Option<u16>,
    pub z: u16,
    pub park: Option<u16>,
    pub steps: u8,
}

/// `COMZERO` @b7:0o3120 (IMU_MODE_SWITCHING): `CAF ZERO / INDEX CDUIND /
/// XCH COMMAND / TC NEXTCDU`. The CAF reads pool cell 0o4755 LIVE (ragc
/// has no F flag: plain CA of the operand word); the INDEX folds
/// `s15_idx(0o57471, C(0o1474))` into the XCH word before decode (harness
/// asserts the folded cell live); the XCH swaps A with that cell through
/// the rd15/wr15 ports; TC lands Z on 0o3051 and parks own+1 = 0o3124.
/// Returns (stored COMMAND word, final A, Z, parked Q).
#[must_use]
pub fn comzero(zero_pool: u16, command_seed: u16) -> (u16, u16, u16, u16) {
    let a = ca_cell(zero_pool);
    let stored = wr15(a); // COMMAND := wr15(C(0o4755))
    let a_new = rd15(command_seed); // A := se(C(folded COMMAND+idx))
    (stored, a_new, 0o03051, 0o03124)
}

/// `COMNEG` @b7:0o3110 (IMU_MODE_SWITCHING): `AD -COMMAX / EXTEND /
/// BZMF COMZERO / COM / INDEX CDUIND / TS COMMAND / CA -COMMAX- /
/// TC NEXTCDU`. AD adds the windowed-ROM word at cell 0o3736 (harness
/// feeds it LIVE); the EXT BZMF takes Z := 0o3120 (the just-above COMZERO
/// label — the sibling ported this batch) unless 0 < A < 0o100000. The
/// ragc COM word 0o40000 is `CS` of cell 0 = full 16-bit complement of A.
/// The TS store folds `(0o1471 + C(CDUIND)) & 0o1777`; its clamp is
/// structurally UNARMABLE on the fall-through path (A comes from ~x, so
/// A & 0xC000 == 0xC000). The clamp-skip path is modeled generically.
#[must_use]
pub fn comneg(a_seed: u16, negcommax: u16, command_seed: u16, commax_underscore: u16) -> ComnegOut {
    let a1 = ad_cell(a_seed, negcommax);
    if !(a1 > 0 && a1 < 0o100000) {
        // EXT BZMF taken: Z := operand field, A unchanged, no park, no store.
        return ComnegOut { a: a1, command: None, z: 0o03120, park: None, steps: 3 };
    }
    let a2 = !a1; // CS 0 (source COM): ones-complement A, raw write_s16.
    let (a3, stored, skip) = ts_cell(a2);
    // skip == true (unarmable here) would jump over the CA word.
    let a4 = if skip { a3 } else { ca_cell(commax_underscore) };
    ComnegOut {
        a: a4,
        command: Some(stored),
        z: 0o03051,
        park: Some(0o03120), // TC @0o3117 parks own+1
        steps: if skip { 7 } else { 8 },
    }
}

/// `LATVNEG` @b21:0o2765 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5 / CA
/// LATVEL / EXTEND / BZMF LVMINLM / INDEX ITEMP5 / CS LATVMETR /
/// TCF ZEROLSTY`. Both CA/CS fold `C(0o065)` into the 12-bit operand
/// (cells 0o1700+i / 0o1676+i, harness asserts live). EXT BZMF taken
/// leaves A = se(C(LATVEL+i)) with Z := 0o3017 (LVMINLM label cell);
/// the fall-through ends A := ~se(C(LATVMETR+i)), Z := 0o3023.
/// Returns (A, Z, steps).
#[must_use]
pub fn latvneg(idx: u16, latvel: u16, latvmetr: u16) -> (u16, u16, u8) {
    let _ = idx; // fold targets asserted harness-side
    let a = ca_cell(latvel);
    if !(a > 0 && a < 0o100000) {
        return (a, 0o03017, 4);
    }
    (cs_cell(latvmetr), 0o03023, 7)
}

/// `NEGVMAXY` @b21:0o2717 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5 / CA
/// LATVMETR / AD MAXVBITS / COM / INDEX ITEMP5 / XCH RUPTREG3 / CS ONE
/// / TCF ZEROLSTY+3`. Straight-line fixed-point math: load, ones-complement
/// add of the WINDOWED ROM constant at cell 0o2005 (NO INDEX before
/// the AD word — only CA/XCH fold ITEMP5; harness feeds it live),
/// 16-bit complement, XCH swap through cell (0o72+i) & 0o1777 — the
/// 11-bit kaddr_ram mask puts RUPTREG3 at 0o72, ragc-side — then the pool
/// CS overwrites A with ~se(C(0o4753)); TCF lands Z := 0o3026. The A seed
/// is dead (XCH replaces A one word later — a ROM-path-dead input, skew
/// survives by design). Returns (final A, stored RUPTREG3 word, Z).
#[must_use]
pub fn negvmaxy(a_seed: u16, latvmetr: u16, maxvbits: u16, ruptreg: u16, three_pool: u16) -> (u16, u16, u16) {
    let _ = a_seed; // overwritten by the XCH load
    let a1 = ca_cell(latvmetr);
    let a2 = ad_cell(a1, maxvbits);
    let a3 = !a2; // CS 0 (COM)
    let stored = wr15(a3); // XCH store through the oc/wr15 port
    let a4 = rd15(ruptreg); // A := se(cell) — overwritten next word
    let _ = a4;
    (cs_cell(three_pool), stored, 0o03026)
}

/// `SETNEGU` @b21:0o3362 (TRIM_GIMBAL_CONTROL_SYSTEM): `EXTEND / BZMF
/// POSALPH / COM / TS ITEMP2 / CS BIT1 / TCF POSALPH+2` (pool
/// cell 0o4753, source alias BIT1/ONE = 1). BZMF taken:
/// A and ITEMP2 untouched, Z := 0o3370, no park. Fall-through: A is
/// complemented, stored to ITEMP2 (cell 0o62) through wr15, then the pool
/// CS overwrites A with ~se(C(0o4753)) = 0xFFFE. A TS clamp arms in the
/// 0x8000 band (COM result bit pattern 10xxxx): it then SKIPS the pool CS,
/// A keeps the clamp value, and the root runs one step less — observable
/// through the step count. Returns (A, ITEMP2 store, Z, steps).
#[must_use]
pub fn setnegu(a_seed: u16, three_pool: u16) -> (u16, Option<u16>, u16, u8) {
    if !(a_seed > 0 && a_seed < 0o100000) {
        return (a_seed, None, 0o03370, 2);
    }
    let a1 = !a_seed; // CS 0 (COM)
    let (a2, stored, skip) = ts_cell(a1);
    // Clamp-skipped CS: A keeps the clamp value and the step count drops.
    // (With the live ONE pool 0o4753 = 1 the -2 clamp equals ~se(1), so
    // the arm is only observable through the step count and the skip of
    // the CS word — vector-seeded below.)
    let a3 = if skip { a2 } else { cs_cell(three_pool) };
    (a3, Some(stored), 0o03372, if skip { 5 } else { 6 })
}

/// `ZEROHIGH` @b21:0o3453 (TRIM_GIMBAL_CONTROL_SYSTEM): `XCH FUNCTION /
/// XCH FUNCTION+1 / CA SEVEN / TCF GOODARG+1`. A two-cell exchange chain:
/// FUNCTION := wr15(A_seed), A := se(C(FUNCTION)); FUNCTION+1 := wr15(that
/// A), A := se(C(FUNCTION+1)) — then the pool CA (cell 0o4757 LIVE)
/// overwrites A. TCF lands Z := 0o3460. Returns (FUNCTION after,
/// FUNCTION+1 after, final A, Z).
#[must_use]
pub fn zerohigh(a_seed: u16, function: u16, function1: u16, seven_pool: u16) -> (u16, u16, u16, u16) {
    let s0 = wr15(a_seed);
    let a1 = rd15(function);
    let s1 = wr15(a1);
    let _a2 = rd15(function1); // loaded, then overwritten by the CA
    (s0, s1, ca_cell(seven_pool), 0o03460)
}

/// `+EL` @b11:0o2376 (LUNAR_LANDING_GUIDANCE_EQUATIONS, DAP elevation
/// increment): `CA AZEACH / ADS ELINCR1 / TCF RESETRPT`. The CA operand
/// 0o2403 is an in-window ROM cell (harness feeds the live b11 word); the
/// ADS word 0o27446 (cls-2 exb-3, ragc `ads`) adds through the 11-bit
/// port: cell (0o27446 & 0o1777) = 0o1446 is read se, ones-complement
/// 16-bit added to A, and the SUM is stored back (ragc `ads` read-then-
/// write, link untouched). TCF lands Z := 0o2342. Returns (A, ELINCR1
/// after, Z).
#[must_use]
pub fn plus_el(azeach_word: u16, elincr1_seed: u16) -> (u16, u16, u16) {
    let a = ca_cell(azeach_word);
    let (a2, stored) = ads_cell(a, elincr1_seed);
    (a2, stored, 0o02342)
}

/// `NEGFNCT1` @b21:0o3231 (TRIM_GIMBAL_CONTROL_SYSTEM): `CS BIT1 /
/// TS DEL / CCS DEL / TCF FUNCT2 / TCF DEFUNCT / TCF NEGFNCT2`. The
/// three trailing TCFs are the CCS skip arms. ragc `ccs` scans the CELL,
/// not A: TS stores wr15(~se(C(0o4753))) = wr15(0xFFFE) = 0o77776 into
/// DEL for EVERY seed, so the stored -1 cell always takes the negative
/// arm — A := (0o77776 se ^ 0xFFFF) - 1 = 0 and PC := own+3, executing the
/// last word `TCF NEGFNCT2` (Z := 0o3243). The pre-run DEL seed is
/// ROM-path-dead (TS overwrites it before CCS reads — skew survives by
/// design), and the zero/-0/positive CCS arms are structurally UNREACHABLE
/// (documented, no vector). Returns (A, DEL after, Z).
#[must_use]
pub fn negfnct1(three_pool: u16) -> (u16, u16, u16) {
    let a1 = cs_cell(three_pool);
    let (_a2, stored, _skip) = ts_cell(a1);
    let a3 = (rd15(stored) ^ 0xFFFF) - 1; // CCS negative arm
    (a3, stored, 0o03243)
}

// ===========================================================================
// sw-31 REAL-LOGIC tier batch 2: seven more self-contained size-4..8 roots,
// all in bank 0o21 (SPS_BACK-UP_RCS_CONTROL / TRIM_GIMBAL_CONTROL_SYSTEM /
// LANDING_ANALOG_DISPLAYS), siblings of the sw-30 batch: EXT BZMF arms, the
// ragc `ccs` cell/A scanner (four skip bands straight from instr/cf.rs),
// the ONE-SHOT nature of the INDEX fold (idx_val clears at the next
// fetch — probe-proven, so only the word right after INDEX folds), and
// deterministic straight-line
// fall-through tails into the ported ZAPTJ. Landings are raw TC/TCF/BZMF
// operand fields at ledger-verified cells (NEGVMAXY ported sw-30, POSVMAXY
// ported here, DONEYET 0o3426, ZEROLSTY 0o3023/0o3026, SETCTR 0o3672,
// ZAPTJ 0o3676, TC Q -> 0o0002, PLUSFIRE+3 0o3725).
// ===========================================================================

/// `POSVMAXY` @b21:0o2702 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5 / CS
/// LATVMETR / AD MAXVBITS / INDEX ITEMP5 / XCH RUPTREG3 / CAF ONE /
/// TCF ZEROLSTY+3`. NEGVMAXY's positive twin: load ~se(C(0o1676+i)), add
/// the live windowed-ROM word at FIXED cell 0o2005 (no INDEX precedes the
/// AD), swap through cell (0o72+i)&0o1777, then the pool CAF ONE (cell
/// 0o4753 LIVE) overwrites A. Returns (final A, stored RUPTREG3 word, Z).
#[must_use]
pub fn posvmaxy(latvmetr: u16, maxvbits: u16, ruptreg: u16, one_pool: u16) -> (u16, u16, u16) {
    let a1 = cs_cell(latvmetr);
    let a2 = ad_cell(a1, maxvbits);
    let (a3, stored) = xch_cell(a2, ruptreg);
    let _ = a3; // loaded, then overwritten by the CAF
    (ca_cell(one_pool), stored, 0o03026)
}

/// `LASTNEGY` @b21:0o2711 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5 / CA
/// LATVEL / EXTEND / BZMF NEGVMAXY / CA MAXVBITS / TCF ZEROLSTY`. EXT BZMF
/// taken (A raw 0 or 0xFFFF after the folded CA): Z := 0o2717, the ported
/// NEGVMAXY label cell, A unchanged, no park. Fall-through loads the live
/// windowed-ROM word at fixed cell 0o2005: Z := 0o3023.
/// Returns (A, Z, steps).
#[must_use]
pub fn lastnegy(latvel: u16, maxvbits: u16) -> (u16, u16, u8) {
    let a = ca_cell(latvel);
    if !(a > 0 && a < 0o100000) {
        return (a, 0o02717, 4);
    }
    (ca_cell(maxvbits), 0o03023, 6)
}

/// `LASTPOSY` @b21:0o2673 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5 / CA
/// LATVEL / EXTEND / BZMF +2 / TCF POSVMAXY / CS MAXVBITS / TCF ZEROLSTY`.
/// The BZMF `+2` operand is the root's OWN `CS MAXVBITS` word at 0o2700:
/// taken, Z lands there and the tail runs IN-ROOT — A := ~se(word@0o2005),
/// Z := 0o3023 after two more steps. Fall-through: Z := 0o2702 (POSVMAXY,
/// ported in this batch), A = the loaded se(LATVEL+i). Returns (A, Z, steps).
#[must_use]
pub fn lastposy(latvel: u16, maxvbits: u16) -> (u16, u16, u8) {
    let a = ca_cell(latvel);
    if !(a > 0 && a < 0o100000) {
        // BZMF leg lands on word 0o2700 (asserted mid-run harness-side),
        // then the CS/TCF tail: A := ~se(MAXVBITS), Z := 0o3023.
        return (cs_cell(maxvbits), 0o03023, 6);
    }
    (a, 0o02702, 5)
}

/// `TGOFFNOW` @b21:0o3412 (TRIM_GIMBAL_CONTROL_SYSTEM): `CAF ZERO / INDEX
/// QRNDXER / TS NEGUQ / TCF DONEYET`. The pool CAF reads cell 0o4755 LIVE;
/// the TS folds `(0o1501 + C(0o066)) & 0o1777` (ragc 11-bit kaddr_ram). The
/// clamp is structurally UNARMABLE: the pool ZERO word is 0, so A = se(0)
/// = 0 and `a & 0xC000 == 0` — no skip arm, no vector. Returns (A, stored
/// NEGUQ word, Z).
#[must_use]
pub fn tgoffnow(zero_pool: u16) -> (u16, u16, u16) {
    let a = ca_cell(zero_pool);
    let (a2, stored, _skip) = ts_cell(a); // skip structurally unreachable
    (a2, stored, 0o03426)
}

/// `NEGFIRE` @b21:0o3716 (SPS_BACK-UP_RCS_CONTROL): `CS ONE / TS OLDSENSE /
/// CA EDOT / TCF +4`. CS ONE is the pool cell 0o4753 LIVE; the TS stores
/// ~se(C(0o4753)) into OLDSENSE = DAPTREG1 (cell 0o1744, ragc 11-bit port)
/// — structurally UNARMABLE clamp (CS-fed A keeps bit15==bit14). The CA
/// loads EDOT (cell 0o1427, harness seeds); TCF lands Z := 0o3725 (the raw
/// `+4` operand, mid-PLUSFIRE — never executed). Returns (OLDSENSE store,
/// final A, Z).
#[must_use]
pub fn negfire(one_pool: u16, edot: u16) -> (u16, u16, u16) {
    let a1 = cs_cell(one_pool);
    let (_a2, stored, _skip) = ts_cell(a1);
    (stored, ca_cell(edot), 0o03725)
}

/// Output of [`ctrcheck`] / the arms of the ragc `ccs` scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CcsLeg {
    /// Accumulator after the CCS arm (ragc stores per band, cf.rs).
    pub a: u16,
    /// Landed Z (raw TC/TCF operand field after the skip).
    pub z: u16,
    /// Q park (`Some` only on a `TC Q` arm).
    pub park: Option<u16>,
    /// Executed instruction count (INDEX included).
    pub steps: u8,
}

/// `CTRCHECK` @b21:0o3705 (SPS_BACK-UP_RCS_CONTROL): `INDEX AXISCTR / CCS
/// UJETCTR / TCF +2 / TC Q / TCF ZAPTJ / TC Q / OCT 00004`. The INDEX
/// folds `C(0o1505)` into the CCS inst_data BEFORE the kaddr mask: scanned
/// cell = (0o1767+i)&0o1777. ragc `ccs` bands on `se(C(k))` (cf.rs):
/// `1..=0o77777` A := a-1 no skip -> `TCF +2` lands 0o3711, which IS the
/// `TCF ZAPTJ` word and runs: Z := 0o3676, 4 steps; `0` -> TC Q@0o3710:
/// Z := 2, park 0o3711, 3 steps; `0o100000..=0o177776` A := (a^0xFFFF)-1
/// -> own+3 = `TCF ZAPTJ`: Z := 0o3676, 3 steps; `0o177777` (-0) ->
/// own+4 = the SECOND `TC Q`@0o3712: Z := 2, park 0o3713, 3 steps. The
/// trailing `OCT 00004` data word is never fetched. Takes the LIVE stored
/// word of the folded cell.
#[must_use]
pub fn ctrcheck(cell_seed: u16) -> CcsLeg {
    match rd15(cell_seed) {
        0 => CcsLeg { a: 0, z: 0o000002, park: Some(0o03711), steps: 3 },
        0o177777 => CcsLeg { a: 0, z: 0o000002, park: Some(0o03713), steps: 3 },
        a @ 0o000001..=0o077777 => CcsLeg { a: a - 1, z: 0o03676, park: None, steps: 4 },
        a => CcsLeg { a: (a ^ 0xFFFF) - 1, z: 0o03676, park: None, steps: 3 },
    }
}

/// Output of [`negcheck`]: the CCS leg plus the deterministic SETCTR/ZAPTJ
/// tail stores taken by the -0 arm (`Some` only there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegcheckOut {
    /// CCS-leg state (a / z / park / steps at the leg's landing).
    pub leg: CcsLeg,
    /// UJETCTR store through cell (0o1767+i)&0o1777 (-0 arm only).
    pub ujetctr: Option<u16>,
    /// TJU store through cell (0o1525+i)&0o1777 (-0 arm only).
    pub tju: Option<u16>,
}

/// `NEGCHECK` @b21:0o3664 (SPS_BACK-UP_RCS_CONTROL): `INDEX AXISCTR / CS
/// TJU / CCS A / TC Q / TCF +2 / TCF +1` + the -0 arm falls THROUGH into
/// `SETCTR` @0o3672 `INDEX / CA UTIME / INDEX / TS UJETCTR` and the ported
/// `ZAPTJ` @0o3676 `CAF ZERO / INDEX / TS TJU / TC Q`. ragc quirks
/// mirrored: the INDEX fold is ONE-SHOT (idx_val clears at the following
/// fetch), so only the CS word folds — it reads cell (0o1525+i)&0o7777
/// (12-bit) — and `CCS A` scans the RAW A. Bands (cf.rs): positive ->
/// A := s-1 then `TC Q` (Z := 2, park
/// 0o3670); zero -> own+2 `TCF +2` -> Z := 0o3672; negative -> A :=
/// (s^0xFFFF)-1, own+3 `TCF +1` -> Z := 0o3672; -0 -> own+4 = SETCTR runs
/// the straight-line 8-word tail (clamps structurally unarmable: A = se
/// of the UTIME ROM word 0o12 and of pool ZERO 0) ending `TC Q`@0o3701:
/// Z := 2, park 0o3702, 11 steps total.
#[must_use]
pub fn negcheck(tju: u16, utime: u16, zero_pool: u16) -> NegcheckOut {
    // The INDEX fold is ONE-SHOT: `idx_val` clears when the following word
    // is fetched (probe-proven), so by the `CCS A` fetch kaddr_ram = 0 —
    // it always scans the RAW A left by the folded `CS TJU`.
    let scanned = cs_cell(tju);
    let leg = match scanned {
        0 => CcsLeg { a: 0, z: 0o03672, park: None, steps: 4 },
        0o177777 => CcsLeg { a: 0, z: 0o000002, park: Some(0o03702), steps: 11 },
        a @ 0o000001..=0o077777 => CcsLeg { a: a - 1, z: 0o000002, park: Some(0o03670), steps: 4 },
        a => CcsLeg { a: (a ^ 0xFFFF) - 1, z: 0o03672, park: None, steps: 4 },
    };
    if scanned == 0o177777 {
        // SETCTR: CA UTIME (folded cell 0o3714+i, harness feeds live word),
        // TS UJETCTR; ZAPTJ: CAF ZERO (pool live), TS TJU, TC Q. The final
        // A is the CAF ZERO load, not the CCS-arm 0.
        let (_, uj_store, _s1) = ts_cell(ca_cell(utime));
        let a_fin = ca_cell(zero_pool);
        let (_, tju_store, _s2) = ts_cell(a_fin);
        NegcheckOut {
            leg: CcsLeg { a: a_fin, ..leg },
            ujetctr: Some(uj_store),
            tju: Some(tju_store),
        }
    } else {
        NegcheckOut { leg, ujetctr: None, tju: None }
    }
}

// ===========================================================================
// sw-32 REAL-LOGIC tier batch 3: eight self-contained roots (picker size
// tier 4..8), widened BEYOND bank 0o21 to the TJET_LAW DAP bank 0o17
// (CHKMINTJ/MAXJETS), the PINBALL displays bank 0o25 (RADLITES/VLIGHT),
// the SERVICER bank 0o33 (USEVF, ONE-SHOT INDEX-folded CA landing a ported
// label) and the executive-verbs superbank 0o43 (ENDSUMS, shared verbatim
// with Comanche055 EXTENDED_VERBS), plus the two trivial pool roots
// TJZERO. Earlier-culled entries (POSTHRST, +XMIN: ledger
// #19/#20-class / unported-chain legs) stayed culled — swapped out of
// this batch before commit. Ragc is the reference: EXT
// BZF/BZMF test the RAW A and never park; `ccs` is the four-band scanner
// (instr/cf.rs); `ts` clamp arms clamp A to -2/+1 and skip the NEXT word
// while still storing the pre-clamp `wr15(A)`; the INDEX fold is ONE-SHOT.
// Landings are raw TC/TCF operand fields at symtab-anchored, SELFCHECK-OK
// cells (COASTTJ=0o3455, RETURNTJ=0o3521, TJCALC=0o3402, VLIGHT=0o3646,
// RRTRKF=0o4570, BOTHLITS=0o3624, SELFCHK=0o3363, STSHOSUM=0o3547,
// WSTOR=0o3432, POSTHRST+1=0o3657) or raw PC landings past the root that
// are NEVER executed (RADLITES -0 own+4=0o3620).
// ===========================================================================

/// `CHKMINTJ` @b17:0o3656 (TJET_LAW): `AD -TJMIN / EXTEND / BZMF COASTTJ /
/// AD TJMIN / TCF RETURNTJ`. The AD operands 0o3775/0o3774 are IN-WINDOW
/// ROM constant cells of bank 0o17 (harness feeds the live words). ragc
/// `bzmf` takes unless the RAW A is in `0 < a < 0x8000` (instr/cf.rs),
/// lands Z on the 12-bit operand 0o3455 (COASTTJ, ported? no: landed only,
/// never executed), A unchanged, no park. Fall-through restores the
/// subtracted minimum and TCFs RETURNTJ @0o3521. Returns (A, Z, steps).
#[must_use]
pub fn chkmintj(a_seed: u16, negtjmin: u16, tjmin: u16) -> (u16, u16, u8) {
    let a1 = ad_cell(a_seed, negtjmin);
    if !(a1 > 0 && a1 < 0x8000) {
        return (a1, 0o03455, 3);
    }
    (ad_cell(a1, tjmin), 0o03521, 5)
}

/// `MAXJETS` @b17:0o3373 (TJET_LAW): `CAF TWO / ADS ADRSDIF2 / CAF FOUR /
/// TCF TJCALC`. `CAF TWO`/`CAF FOUR` read the pool cells 0o4752/0o4751
/// LIVE. `ADS` (cls-2 exb-3, ragc `ads`) adds through the 11-bit port:
/// cell 0o1743 = ADRSDIF2 is read se, ones-complement 16-bit added to A,
/// SUM written back; the CAF FOUR then overwrites A. TCF lands the raw
/// operand 0o3402 = TJCALC. Returns (ADRSDIF2 after, final A, Z).
#[must_use]
pub fn maxjets(two_pool: u16, four_pool: u16, adrsdif2: u16) -> (u16, u16, u16) {
    let (s, stored) = ads_cell(ca_cell(two_pool), adrsdif2);
    let _ = s; // overwritten by the CAF FOUR
    (stored, ca_cell(four_pool), 0o03402)
}

/// Output of [`radlites`]: CCS-A leg state at the landing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadlitesOut {
    /// A at the landing (CS ONE result / CCS-arm store / 0).
    pub a: u16,
    /// Landed Z (TCF operand cell, or the raw unexecuted PC on -0).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `RADLITES` @b25:0o3612 (P20-P25): `CS BIT5 / AD ITEMP1 / CCS A / CS ONE
/// / TCF VLIGHT / TCF RRTRKF`. Pool 0o4747/0o4753 LIVE; ITEMP1 cell 0o61.
/// ragc `ccs` (cf.rs, PC cell reads own+1 mid-step): positive A := a-1,
/// no skip -> CS ONE runs (A := ~se(ONE)), TCF VLIGHT: Z := 0o3646, 5
/// steps; zero -> skip CS ONE, TCF VLIGHT runs: Z := 0o3646, 4 steps;
/// negative -> A := (a^0xFFFF)-1, lands TCF RRTRKF own+3 which runs:
/// Z := 0o4570, 4 steps; -0 -> A := 0, PC := own+4 = 0o3620 past the root
/// (NEVER executed, raw PC landing), 3 steps. The zero band is
/// vector-UNREACHABLE: ragc `ad` (end-around carry) cannot sum nonzero
/// addends to 0 (0x10000 wraps to 1) and `a1 = ~se(BIT5) != 0` — the arm
/// is modeled from cf.rs banding but no seed exists (mutation N/A).
#[must_use]
pub fn radlites(a_seed: u16, bit5_pool: u16, one_pool: u16, itemp1: u16) -> RadlitesOut {
    let a2 = ad_cell(cs_cell(bit5_pool), itemp1);
    let (a3, skip) = ccs4(a2);
    match skip {
        0 => RadlitesOut { a: cs_cell(one_pool), z: 0o03646, steps: 5 },
        1 => RadlitesOut { a: a3, z: 0o03646, steps: 4 },
        2 => RadlitesOut { a: a3, z: 0o04570, steps: 4 },
        _ => RadlitesOut { a: a3, z: 0o03620, steps: 3 },
    }
}

/// Output of [`vlight`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VlightOut {
    /// ITEMP5 store through cell 0o65 (pre-clamp `wr15(A)`).
    pub itemp5: u16,
    /// L cell after the `TS L` (pre-clamp `wr15(A)`; L is NOT oc-exempt).
    pub l: u16,
    /// Final A.
    pub a: u16,
    /// Landed Z (raw TCF operand 0o3624 = BOTHLITS; own+1 = 0o3651 if the
    /// armed `TS L` skipped the TCF word itself — structurally unreachable
    /// with the live positive VLITE word, no vector).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `VLIGHT` @b25:0o3646 (P20-P25): `TS ITEMP5 / CA VLITE / TS L / CA BIT8 /
/// TCF BOTHLITS`. A RAW-A TS-first root: both clamp arms of `TS ITEMP5`
/// (bands `a & 0xC000` == 0x8000 / 0x4000) are LIVE — an armed TS clamps A
/// to -2/+1, stores the pre-clamp word, and skips the `CA VLITE` word, so
/// the `TS L` then scans the CLAMPED value (which never re-arms: -2 has
/// band 0xC000, +1 band 0x0000). `CA VLITE` reads fixed cell 0o4751 LIVE
/// (positive -> the second TS arm unarmable on that path, modeled anyway);
/// `CA BIT8` reads pool 0o4744 LIVE. TCF lands 0o3624 = BOTHLITS.
#[must_use]
pub fn vlight(a_seed: u16, vlite: u16, bit8_pool: u16) -> VlightOut {
    let (a1, itemp5, skip1) = ts_cell(a_seed);
    if skip1 {
        // CA VLITE skipped: TS L scans the clamped A (never re-arms:
        // -2 has band 0xC000, +1 band 0x0000), then CA BIT8 and TCF run.
        let (a2, l, _s2) = ts_cell(a1);
        let _ = a2;
        return VlightOut { itemp5, l, a: ca_cell(bit8_pool), z: 0o03624, steps: 4 };
    }
    let a2 = ca_cell(vlite);
    let (a3, l, skip2) = ts_cell(a2);
    if skip2 {
        return VlightOut { itemp5, l, a: a3, z: 0o03624, steps: 4 };
    }
    VlightOut { itemp5, l, a: ca_cell(bit8_pool), z: 0o03624, steps: 5 }
}

/// `ENDSUMS` @b43:0o3152 (EXTENDED_VERBS, shared VERBATIM with Comanche055
/// EXTENDED_VERBS.agc): `CA SKEEP6 / EXTEND / BZF SELFCHK / TC STSHOSUM`.
/// ragc decodes the EXTEND-prefixed cls-1 word as `BZF` (disasm.rs extb
/// path — the SAME word without EXTEND is a TCF): taken on RAW A == 0 or
/// 0xFFFF, lands Z on the 12-bit operand 0o3363 = SELFCHK, A unchanged, no
/// park, 3 steps. Fall-through: `TC STSHOSUM` parks Q := own+1 = 0o3156
/// (ragc `tc` ALWAYS parks) and lands Z := 0o3547, 4 steps. Returns
/// (A, Z, park, steps).
#[must_use]
pub fn endsums(skeep6: u16) -> (u16, u16, Option<u16>, u8) {
    let a = ca_cell(skeep6);
    if a == 0 || a == 0xFFFF {
        return (a, 0o03363, None, 3);
    }
    (a, 0o03547, Some(0o03156), 4)
}

/// Output of [`verifymk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifymkOut {
    /// A at the landing (CCS-arm store).
    pub a: u16,
    /// Landed Z (raw TCF operand cell).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// ragc `mask` (logic.rs memory path): A := sign_extend(oc(A) & 0x7FFF &
/// (C(MARKSTAT) & 0x7FFF)). `read_s15` masks bit 15 and the overflow-
/// corrected value never sets bit 14 above 0x3FFF, so the AND result is
/// always in `0..=0o37777`: the CCS NEGATIVE and -0 bands are structurally
/// UNREACHABLE (branches dropped per the dead-branch rule, mutation N/A).
/// Positive: A := a-1, no skip, `TCF +2` (operand resolves to 0o2450):
/// Z := 0o2450, 4 steps. Zero: A := 0, skip the TCF +2 word, `TCF
/// VACSTOR` @0o2447 runs: Z := 0o2525, 4 steps.
#[must_use]
pub fn verifymk(xymark: u16, markstat: u16) -> VerifymkOut {
    let masked = mask_mem(ca_cell(xymark), markstat);
    if masked == 0 {
        return VerifymkOut { a: 0, z: 0o02525, steps: 4 };
    }
    VerifymkOut { a: masked - 1, z: 0o02450, steps: 4 }
}

/// `USEVF` @b33:0o3426 (SERVICER): `INDEX VSELECT* / CA LRWVFZ /
/// TCF WSTOR`. The ONE-SHOT INDEX fold (idx_val clears at the next fetch,
/// probe-proven) adds C(0o131) into the CA inst_data BEFORE decode; the
/// CA k-mask is 12 bits, so the load cell is `(0o31533 + C(0o131)) &
/// 0o7777` — erasable LRWVFZ + VSELECT* offset (the "appropriate constant
/// weight" vector entry). TCF lands the raw operand 0o3432 = the symtab-
/// anchored WSTOR label cell (never executed). `lrwvfz_entry` is the live
/// word at the harness-computed fold cell (same split the sw-31 harness
/// uses). Returns (A, Z, steps).
#[must_use]
pub fn usevf(lrwvfz_entry: u16) -> (u16, u16, u8) {
    (ca_cell(lrwvfz_entry), 0o03432, 3)
}

/// `TJZERO` @b21:0o3775 (SPS_BACK-UP_RCS_CONTROL): `CA ZERO / TCF
/// POSTHRST+1`. The pool CA reads cell 0o4755 LIVE; the TCF operand is the
/// assembled absolute 0o3657 (the NDX AXISCTR word of the unported
/// POSTHRST — landed on, NEVER executed, raw operand per ragc `tcf`).
/// Returns (A, Z).
#[must_use]
pub fn tjzero(zero_pool: u16) -> (u16, u16) {
    (ca_cell(zero_pool), 0o03657)
}

// ===========================================================================
// sw-33 REAL-LOGIC tier batch 4: eight self-contained roots (picker size
// tier 4..8) in the TJET_LAW DAP bank 0o17 (RUFLAW1/SMALRATE/RUFLAW2 — the
// TC-RUFSETUP subroutine CHAIN family, whose ragc `tc Q` is a TWO-STEP hop:
// step 1 parks Q := own+1 and lands PC on cell 2, step 2 decodes cell 2
// (the Q register) as a fresh TC and lands on the return address with
// Q := 3), the P20-P25 light banks 0o25 (LITIT/ONLITES, twins of RADLITES/
// VLIGHT: ragc `qxch` swaps Q<->cell through wr15, ONE-SHOT INDEX fold on
// the CS word, ragc `mask` via the s15 port), and AOTMARK b7 (GETMKS/
// ENDMARKS/SURFEND, siblings of VERIFYMK: pool CAF, MASK, straight-line,
// INHINT, TC-WAITLIST park). Landings are raw TC/TCF/BZMF operand fields
// at symtab-anchored SELFCHECK-OK cells (SMALRATE 0o3707 ported here,
// RUFSETUP 0o3745, RUFLAW12 0o3671, FULLTIME 0o3520, LITIT 0o3634 ported
// here) or pinned-never-executed NDX landings (TRKFLON+1 0o4602,
// WAITLIST-word 0o5203, TJZERO class). Ragc quirks mirrored, never
// patched: `ts` self-store (TS A) ALWAYS leaves A = the raw pre-clamp
// value — only the skip is observable; SURFEND/RUFLAW2 clamp arms arm
// only where the mask/AD bands permit (dead arms documented, no vectors);
// `tc` parks Q := own+1 even through the chain hop; pool/ROM operands
// read LIVE.
// ===========================================================================

/// Output of [`surfend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfendOut {
    /// A after the TS (unclamped — no arm vector exists, see docs).
    pub a: u16,
    /// MARKSTAT store through cell 0o1307 (`wr15` of the AD result).
    pub markstat: u16,
}

/// `SURFEND` @b7:0o2640 (AOTMARK): `CS BIT14 / MASK MARKSTAT / AD BIT14 /
/// TS MARKSTAT`. Straight-line bit-set: the ragc `mask` s15 port ANDs
/// `oc(~se(BIT14)) & 0x7FFF` (bit13 of that pattern is 0 — BIT14's own
/// bit) into C(MARKSTAT), so the masked A is `< 0o4000` or `>= 0o140000`
/// after sign-extension and `+ BIT14` can never land in the TS clamp
/// bands `0o40000..0o77777` / `0o100000..0o137777`: the armed TS skip is
/// STRUCTURALLY UNREACHABLE (branch dropped, no vector, mutation N/A —
/// probe-proven across 7 seeds). Z falls through to 0o2644 (the SURFAGAN
/// `CA CURSOR` word, fetched never — the root stops at 4 steps).
#[must_use]
pub fn surfend(bit14_pool: u16, markstat: u16) -> SurfendOut {
    let a1 = cs_cell(bit14_pool);
    let a2 = mask_mem(a1, markstat);
    let a3 = ad_cell(a2, bit14_pool);
    let (a, markstat_stored, _skip) = ts_cell(a3); // skip structurally dead
    SurfendOut { a, markstat: markstat_stored }
}

/// Output of [`getmks`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetmksOut {
    /// XYMARK store (wr15 of the pool-ZERO load).
    pub xymark: u16,
    /// MARKCNTR store.
    pub markcntr: u16,
    /// MARKSTAT store: `LOW9 & C(MARKSTAT)` through the mask s15 port.
    pub markstat: u16,
    /// Final A: the MKVB54* window-ROM word (cell 0o2620, LIVE).
    pub a: u16,
}

/// `GETMKS` @b7:0o2202 (AOTMARK): `CAF ZERO / TS XYMARK / TS MARKCNTR /
/// CAF LOW9 / MASK MARKSTAT / TS MARKSTAT / CAF MKVB54*`. Straight-line
/// 7-word init: the pool CAF reads 0o4755 LIVE; `CAF LOW9` word 0o35004
/// loads the fixed-bank-2 cell 0o5004 (bit11-is-address, LIVE 0o777); the
/// MASK keeps only the low 9 bits of MARKSTAT; the final CAF loads the
/// bank-7 window ROM cell 0o2620. Z = 0o2211 after 7 steps (the PASTIT
/// `TC BANKCALL` word, never fetched).
#[must_use]
pub fn getmks(zero_pool: u16, low9: u16, markstat: u16, mkvb54: u16) -> GetmksOut {
    let a0 = ca_cell(zero_pool);
    let masked = mask_mem(ca_cell(low9), markstat);
    GetmksOut {
        xymark: wr15(a0),
        markcntr: wr15(a0),
        markstat: wr15(masked),
        a: ca_cell(mkvb54),
    }
}

/// `ENDMARKS` @b7:0o2317 (AOTMARK): `CAF FIVE / INHINT / TC WAITLIST`
/// (the `EBANK= XYMARK` + 2CADR tail words are never fetched). The pool
/// CAF reads FIVE 0o4756 LIVE; ragc `inhint` (instr/intrpt.rs) just
/// clears `gint` in 1 step; ragc `tc` parks Q := own+1 = 0o2322 and lands
/// the raw 12-bit operand 0o5203 (the fixed-bank word there is pinned
/// live and NEVER executed). Returns (A, Z, park).
#[must_use]
pub fn endmarks(five_pool: u16) -> (u16, u16, u16) {
    (ca_cell(five_pool), 0o05203, 0o02322)
}

/// Output of [`litit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LititOut {
    /// ITEMP6 after the QXCH: `wr15(old Q)` (ragc `qxch` store port).
    pub itemp6: u16,
    /// Q after the QXCH (before the TC destroys it): `se(live ITEMP6)`.
    pub q_mid: u16,
    /// Landed Z (raw operand TRKFLON+1, NEVER executed).
    pub z: u16,
    /// TC park: Q := own+1 = 0o3637.
    pub park: u16,
}

/// `LITIT` @b25:0o3634 (P20-P25): `EXTEND / QXCH ITEMP6 / TC TRKFLON +1`
/// (the trailing `TC ITEMP6` word is another entry's tail, never fetched
/// from here). ragc `qxch` swaps Q with the 11-bit-kaddr cell: ITEMP6
/// (cell 0o66) receives `wr15(Q)`, Q receives the raw cell word; then the
/// TC overwrites Q with its park own+1 = 0o3637 and lands 0o4602 — the
/// +1 word INSIDE the fixed-bank TRKFLON (`AD` word, pinned, NEVER
/// executed; the caller resumes there in real AGC — here it is a
/// TJZERO-class landing). 3 steps.
#[must_use]
pub fn litit(itemp6: u16, q_seed: u16) -> LititOut {
    LititOut { itemp6: wr15(q_seed), q_mid: rd15(itemp6), z: 0o04602, park: 0o03637 }
}

/// Output of [`onlites`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlitesOut {
    /// FLGWRD11 store through cell 0o107 (`wr15` of the masked word).
    pub flgwrds11: u16,
    /// Final A: the L register load (`CA L`, k=1 raw read).
    pub a: u16,
}

/// `ONLITES` @b25:0o3640 (P20-P25): `INDEX ITEMP5 / CS HFLSHBIT / MASK
/// FLGWRD11 / TS FLGWRD11 / CA L / TCF LITIT`. ONE-SHOT INDEX fold (the
/// sw-31 probe-proven rule): only the CS word folds
/// `(0o44753 + C(0o65))` before decode, so the load cell is
/// `0o4753 + C(ITEMP5)` — pool ROM 0o4753..0o4756 (ONE, -0, ZERO, FIVE
/// words, harness reads them LIVE). The MASK result is sign-extended
/// (bit15 == bit14), so the TS clamp bands 0x4000/0x8000 are
/// structurally UNREACHABLE (no vector, mutation N/A). `CA L` loads the L
/// register (k = 1); TCF lands the in-batch-ported LITIT label 0o3634,
/// NEVER executed. 6 steps.
#[must_use]
pub fn onlites(fold_word: u16, flgwrds11: u16, l_seed: u16) -> OnlitesOut {
    let a1 = cs_cell(fold_word);
    let a2 = mask_mem(a1, flgwrds11);
    let (_a3, store, _skip) = ts_cell(a2); // skip structurally dead
    OnlitesOut { flgwrds11: store, a: ca_cell(l_seed) }
}

/// Output of [`ruflaw1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ruflaw1Out {
    /// A after the ADS (sum), unchanged by the branch.
    pub a: u16,
    /// EDOT store through the 11-bit kaddr_ram port (cell 0o1427).
    pub edot: u16,
    /// Landed Z: 0o3707 SMALRATE (ported here) or 0o3745 RUFSETUP.
    pub z: u16,
    /// Q park (`Some` only on the TC fall leg).
    pub park: Option<u16>,
    /// Executed instruction count.
    pub steps: u8,
}

/// `RUFLAW1` @b17:0o3663 (TJET_LAW): `CS RUFRATE / ADS EDOT / EXTEND /
/// BZMF SMALRATE / TC RUFSETUP` (the `CAE EDOT` tail is never fetched).
/// CS loads `~se(C(0o3776))` (in-window ROM, LIVE); ADS adds the 11-bit
/// cell 0o1427 (EDOT) and stores `wr15(sum)` back. ragc `bzmf` takes
/// unless RAW A is `0 < a < 0x8000` (instr/cf.rs): taken lands Z := 0o3707
/// (SMALRATE, ported this batch), 4 steps, no park — reachable both by a
/// big-EDOT overflow and by the -0 sum (`EDOT := 0o4476`, the very
/// RUFRATE word). Fall-through: `TC RUFSETUP` parks own+1 = 0o3670,
/// lands 0o3745 (RUFSETUP cell, SELFCHECK-OK, NEVER executed from this
/// root), 5 steps.
#[must_use]
pub fn ruflaw1(rufrate: u16, edot: u16) -> Ruflaw1Out {
    let (a, edot_store) = ads_cell(cs_cell(rufrate), edot);
    if !(a > 0 && a < 0x8000) {
        return Ruflaw1Out { a, edot: edot_store, z: 0o03707, park: None, steps: 4 };
    }
    Ruflaw1Out { a, edot: edot_store, z: 0o03745, park: Some(0o03670), steps: 5 }
}

/// Output of [`smalrate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmalrateOut {
    /// A at the landing: the `CS EDOT` result.
    pub a: u16,
    /// ADRSDIF2 store (cell 0o1743 through the 11-bit port).
    pub adrsdif2: u16,
    /// NUMBERT store from the RUFSETUP chain (pool FOUR).
    pub numbert: u16,
    /// FIREFCT store (pool NEGMAX, `wr15` of its se() load).
    pub firefct: u16,
    /// Landed Z (raw TCF operand 0o3671 = RUFLAW12, SELFCHECK-OK).
    pub z: u16,
    /// Q at the landing: 3 — the ragc `tc Q` hop decodes cell 2 as a
    /// fresh TC which parks Q := 2+1.
    pub q: u16,
    /// Executed instruction count (TC Q hop = 2 steps; INDEX/CCS arms).
    pub steps: u8,
}

/// `SMALRATE` @b17:0o3707 (TJET_LAW): `TC RUFSETUP+2 / CCS ROTSENSE / CAF
/// ONE / TCF +2 / CAF NEGONE / ADS ADRSDIF2 / CS EDOT / TCF RUFLAW12`.
/// The TC opens the RUFSETUP subroutine at its `+2` pseudo-label (CAF
/// FOUR), the chain's `TC Q` returns to 0o3710 — via the ragc TWO-STEP
/// cell-2 hop that leaves Q := 3. `ccs4` bands on `se(C(0o1737))`
/// (instr/cf.rs): positive — no skip, `CAF ONE` overwrites the
/// decremented A, 13 steps; zero — skips only CAF ONE, TCF still runs
/// (sw-27 rule), 12 steps; negative — skips CAF ONE *and* the TCF, so
/// `CAF NEGONE` (pool cell 0o7752 LIVE) runs, 12 steps; -0 — skips three,
/// lands on the ADS with A := 0, 11 steps. The ADS store hits
/// `wr15(sum)`; `CS EDOT` leaves the final A. TCF lands the raw operand
/// 0o3671 = RUFLAW12 (SELFCHECK-OK, pinned, NEVER executed).
#[must_use]
pub fn smalrate(
    rot: u16,
    adrsdif2: u16,
    edot: u16,
    one_pool: u16,
    four_pool: u16,
    negmax_pool: u16,
    negone_pool: u16,
) -> SmalrateOut {
    let numbert = wr15(ca_cell(four_pool));
    let firefct = wr15(ca_cell(negmax_pool));
    let (a_ccs, skip) = ccs4(rd15(rot));
    let a_ads = match skip {
        0 => ca_cell(one_pool),            // CAF ONE runs after the decrement
        2 => ca_cell(negone_pool),         // negative arm skipped the TCF too
        _ => a_ccs,                        // zero/-0 arm: A := 0
    };
    let (_a2, adrs_store) = ads_cell(a_ads, adrsdif2);
    let steps = match skip {
        0 => 13,
        1 | 2 => 12,
        _ => 11,
    };
    SmalrateOut {
        a: cs_cell(edot),
        adrsdif2: adrs_store,
        numbert,
        firefct,
        z: 0o03671,
        q: 3,
        steps,
    }
}

/// Output of [`ruflaw2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ruflaw2Out {
    /// ROTSENSE after the chain's `CS`+`TS` flip (wr15 of ~se(seed)).
    pub rotsense: u16,
    /// NUMBERT store (pool FOUR).
    pub numbert: u16,
    /// FIREFCT store (pool NEGMAX).
    pub firefct: u16,
    /// Final A: the raw pre-clamp AD result — ragc `ts` self-stores
    /// `write_s16(REG_A, a)` AFTER the clamp write, so TS A ALWAYS leaves
    /// A unchanged; only the skip is observable.
    pub a: u16,
    /// Landed Z: 0o3671 RUFLAW12, or 0o3520 FULLTIME on the armed leg.
    pub z: u16,
    /// Q at the landing: 3 (the TC Q hop's second decode parks 2+1).
    pub q: u16,
    /// Executed instruction count (13 on BOTH legs — the armed TS skips
    /// the first TCF, the second TCF runs, sw-27 rule).
    pub steps: u8,
}

/// `RUFLAW2` @b17:0o3717 (TJET_LAW): `TC RUFSETUP / CAF RUFRATE / AD EDOT
/// / TS A / TCF RUFLAW12 / TCF FULLTIME`. Full-subroutine entry: the
/// chain flips ROTSENSE, sets NUMBERT/FIREFCT and returns through the
/// two-step cell-2 hop (Q := 3). `CAF RUFRATE` loads the in-window ROM
/// word (LIVE); the AD adds `se(EDOT)` — the sum lands in the TS clamp
/// band 0x4000 only for `se(EDOT)` addends that keep it below 0o100000
/// (EDOT = 0o37776 arms); the -2/0x8000 band is STRUCTURALLY UNREACHABLE
/// through the rd15 port — documented, no vector. The armed TS skips
/// `TCF RUFLAW12` so `TCF FULLTIME` runs: Z := 0o3520 (SELFCHECK-OK
/// landing, pinned, NEVER executed); unarmed: Z := 0o3671. 13 steps
/// either way.
#[must_use]
pub fn ruflaw2(
    rot: u16,
    edot: u16,
    rufrate: u16,
    four_pool: u16,
    negmax_pool: u16,
) -> Ruflaw2Out {
    let rotsense = wr15(cs_cell(rd15(rot)));
    let numbert = wr15(ca_cell(four_pool));
    let firefct = wr15(ca_cell(negmax_pool));
    let a2 = ad_cell(ca_cell(rufrate), edot);
    let (_clamped, _stored, skip) = ts_cell(a2); // TS A: self-store restores a2
    Ruflaw2Out {
        rotsense,
        numbert,
        firefct,
        a: a2,
        z: if skip { 0o03520 } else { 0o03671 },
        q: 3,
        steps: 13,
    }
}


// ===========================================================================
// sw-34 REAL-LOGIC tier batch 5: eight self-contained roots across six
// banks (0o11/0o20/0o17/0o16/0o21/0o7), all SELFCHECK-OK against the .agc
// opcode classes via `scripts/rom_locate.py --symtab`:
//   * +AZ/-AZ/-EL  b11 sign/bit scanners (siblings of sw-30 +EL): CA/CS of
//     an in-window ROM constant, ADS through the 11-bit port, CA L (k=1 reg
//     load), the standalone cls-7 MASK on a pool BIT cell, and CCS A as the
//     final word — ragc `ccs` scans RAW A: the single-bit mask image is 0 or
//     se(bit) < 0o40000, so only the zero (Z := own+2, A := 0) and positive
//     (A := a-1, Z := own+1) arms are reachable; -0 (own+4) and negative
//     (own+3) are structurally DEAD (no vector).
//   * SETMAXDB     b20: CAF of the WIDEDB ROM constant (window cell 0o2152,
//     LIVE), TS DB (se-fed clamp dead), EXTEND + ragc `qxch` swap:
//     RUPTREG1(0o70) := wr15(Q), Q := rd15(old cell); Z falls to 0o2134
//     (CALLACCS `CAF PRIO27` word 0o37720, pinned, NEVER fetched).
//   * TSNEXTS      b17: raw-A-entry TS NEXTU (the ONLY live clamp arm in
//     this batch: armed A&0xC000 in {0x4000,0x8000} stores wr15(pre-clamp A)
//     and skips the CS), MASK POLYTEMP, TS NEXTV (masked se image: clamp
//     structurally dead). CS operand cell 0o5764 is a FIXED-bank ROM cell
//     (bit11-is-address) holding 0o314, read LIVE.
//   * SKIPPAXS     b16: CS RCSFLAGS / MASK pool BIT12 / ADS RCSFLAGS
//     (read-modify-write ones-complement sum) / TCF QRAXIS 0o3630 (pinned).
//   * DATAOUT      b21: TS ALTM — ragc routes cell 0o60 to the SPECIAL
//     peripheral file, so the store is INVISIBLE through the memory map
//     (mirrored, never patched); raw-A clamp arms SKIP the CAF BIT3
//     (0o34751 pool 0o4751 LIVE); EXT WOR ch 0o14 through NoPeriph reads 0
//     (accumulate-style OR into A); TCF TASKOVER 0o5261 (pinned, never run).
//   * XMKRUPT      b7: CAF ZERO pool 0o4755 / TS RUPTREG1 0o70 (se-fed,
//     clamp dead) / CAF BIT10 pool 0o4742 / TCF +4 -> 0o2424 (pinned).
// Culled this batch: JETSOFF b16:0o3446 (entry word is `TC WRITEP-1`; the
// ragc TC-Q quirk parks the continuation at PC=2 instead of returning to
// 0o3447, so the root tail is a DEAD mid-call tail — not self-contained).
// ragc quirks mirrored, never patched: 11-bit get_kaddr_ram stores, pool
// cells read LIVE, windowed-ROM operand words fed as live seeds,
// `ts` stores wr15(pre-clamp A), `ccs` raw-A scanner, `qxch` store port,
// special-cell stores vanish, hex printed next to octal in the harness.
// ===========================================================================

/// Output of the sw-34 batch-5 sign/bit scanners (`plus_az`, `minus_az`,
/// `minus_el`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AzelOut {
    /// A at the CCS landing (zero arm: 0; positive arm: `bit - 1`).
    pub a: u16,
    /// AZINCR1/ELINCR1 store through the 11-bit ADS port (`wr15` of the
    /// ones-complement sum).
    pub incr: u16,
    /// Landed Z after the CCS A word (own + 1 + skip).
    pub z: u16,
    /// Skipped instructions reported by the raw-A `ccs4` scanner.
    pub skip: u8,
}

/// Shared model: `[CA|CS] <each-word> / ADS <incr> / CA L / MASK <bit pool>
/// / CCS A` (CCS word 0o10000 scans RAW A). Only zero/positive CCS arms
/// exist — see the batch header.
#[must_use]
fn azel_scan(each_word: u16, is_cs: bool, incr_seed: u16, l_seed: u16, bit_pool: u16, ccs_own: u16) -> AzelOut {
    let a1 = if is_cs { cs_cell(each_word) } else { ca_cell(each_word) };
    let (a2, incr) = ads_cell(a1, incr_seed);
    let _ = a2; // loaded, then overwritten by `CA L`
    let a3 = ca_cell(l_seed);
    let a4 = mask_mem(a3, bit_pool);
    let (a5, skip) = ccs4(a4);
    AzelOut { a: a5, incr, z: ccs_own + 1 + skip as u16, skip }
}

/// `+AZ` @b11:0o2364 (LUNAR_LANDING_GUIDANCE_EQUATIONS, azimuth increment
/// flag-set): `CA AZEACH(0o2402 window, LIVE) / ADS AZINCR1(0o1445) / CA L /
/// MASK -ELBIT(pool 0o4753 = BIT1, LIVE) / CCS A@0o2370`. Zero arm lands
/// 0o2372 (mid -EL, pinned NEVER executed), positive arm lands the -EL
/// label word 0o2371 (in-batch ported, also never executed from here).
/// 5 steps both legs.
#[must_use]
pub fn plus_az(azeach_word: u16, azincr1_seed: u16, l_seed: u16, bit1_pool: u16) -> AzelOut {
    azel_scan(azeach_word, false, azincr1_seed, l_seed, bit1_pool, 0o02370)
}

/// `-AZ` @b11:0o2357: `CS AZEACH / ADS AZINCR1 / CA L / MASK +AZBIT(pool
/// 0o4747 = BIT5, LIVE) / CCS A@0o2363`. Zero arm lands 0o2365, positive arm
/// the +AZ label word 0o2364 (in-batch ported). 5 steps both legs.
#[must_use]
pub fn minus_az(azeach_word: u16, azincr1_seed: u16, l_seed: u16, bit5_pool: u16) -> AzelOut {
    azel_scan(azeach_word, true, azincr1_seed, l_seed, bit5_pool, 0o02363)
}

/// `-EL` @b11:0o2371: `CS ELEACH(0o2403 window, LIVE) / ADS ELINCR1(0o1446)
/// / CA L / MASK +ELBIT(pool 0o4752 = BIT2, LIVE) / CCS A@0o2375`. Zero arm
/// lands 0o2377, positive arm the +EL label word 0o2376 (sw-30 ported,
/// pinned). 5 steps both legs.
#[must_use]
pub fn minus_el(eleach_word: u16, elincr1_seed: u16, l_seed: u16, bit2_pool: u16) -> AzelOut {
    azel_scan(eleach_word, true, elincr1_seed, l_seed, bit2_pool, 0o02375)
}

/// Output of [`setmaxdb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetmaxdbOut {
    /// DB cell 0o1343 store (`wr15` of the LIVE WIDEDB window word; se-fed
    /// TS clamp structurally dead).
    pub db: u16,
    /// RUPTREG1 (cell 0o70) after the ragc `qxch`: `wr15(old Q)`.
    pub ruptreg1: u16,
    /// Q after the swap: `rd15(old RUPTREG1)`.
    pub q: u16,
}

/// `SETMAXDB` @b20:0o2130 (DAP_INTERFACE_SUBROUTINES): `CAF WIDEDB(0o2152
/// window ROM = 0o3434, LIVE) / TS DB / EXTEND / QXCH RUPTREG1`. Z := 0o2134
/// after 4 steps (the CALLACCS `CAF PRIO27` word 0o37720, pinned, NEVER
/// fetched). The QXCH operand uses the 11-bit `get_kaddr_ram`: cell 0o70.
#[must_use]
pub fn setmaxdb(widedb_word: u16, ruptreg1_seed: u16, q_seed: u16) -> SetmaxdbOut {
    let a = ca_cell(widedb_word);
    SetmaxdbOut {
        db: wr15(a),
        ruptreg1: wr15(q_seed),
        q: rd15(ruptreg1_seed),
    }
}

/// Output of [`tsnexts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsnextsOut {
    /// NEXTU cell 0o1473 store: `wr15(raw A seed)` whatever the clamp does.
    pub nextu: u16,
    /// NEXTV cell 0o1474 store: `wr15(masked A)`.
    pub nextv: u16,
    /// A at the tail.
    pub a: u16,
    /// Executed instruction count (3 when the TS clamp skipped the CS).
    pub steps: u8,
}

/// `TSNEXTS` @b17:0o2226 (Q,R-AXES_RCS_AUTOPILOT): `TS NEXTU / CS
/// 00314OCT(fixed-bank cell 0o5764 = 0o314, LIVE bit11-is-address) / MASK
/// POLYTEMP(0o1740) / TS NEXTV`. Raw-A entry: an armed clamp (A&0xC000 in
/// {0x4000, 0x8000}) clamps A (0o000001 / 0o177776), stores `wr15(pre-clamp
/// A)` into NEXTU and SKIPS the CS (3 steps vs 4); the MASK then sees the
/// clamped A. The second TS is se-fed (mask image) — clamp dead, no vector.
/// Both legs land Z := 0o2232 (next label `CAF BIT10` word 0o34737, pinned).
#[must_use]
pub fn tsnexts(a_seed: u16, oct314_word: u16, polytemp: u16) -> TsnextsOut {
    let (a1, nextu, skip) = ts_cell(a_seed);
    let a2 = if skip { a1 } else { cs_cell(oct314_word) };
    let a3 = mask_mem(a2, polytemp);
    let (a4, nextv, _skip2) = ts_cell(a3); // se-fed: clamp dead
    TsnextsOut { nextu, nextv, a: a4, steps: if skip { 3 } else { 4 } }
}

/// `SKIPPAXS` @b16:0o2734 (P-AXIS_RCS_AUTOPILOT): `CS RCSFLAGS(0o1262) /
/// MASK BIT12(pool 0o4740 = 0o4000, LIVE) / ADS RCSFLAGS / TCF QRAXIS`. The
/// ragc `ads` read-modify-writes the ones-complement sum back through the
/// 11-bit port. TCF lands Z := 0o3630 (QRAXIS `CS PERROR` word 0o41644,
/// pinned, NEVER executed). 4 steps. Returns (A, RCSFLAGS after, Z).
#[must_use]
pub fn skippaxs(rcsflags: u16, bit12_pool: u16) -> (u16, u16, u16) {
    let a1 = cs_cell(rcsflags);
    let a2 = mask_mem(a1, bit12_pool);
    let (a3, stored) = ads_cell(a2, rcsflags);
    (a3, stored, 0o03630)
}

/// Output of [`dataout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataoutOut {
    /// A at the TCF landing: WOR ORs `read_s15(A)` with the (always-zero
    /// under NoPeriph) CHAN14 read and sign-extends.
    pub a: u16,
    /// Executed instruction count (4 when the TS clamp skipped the CAF BIT3).
    pub steps: u8,
    /// True when the raw-A TS clamp armed (CAF BIT3 skipped).
    pub clamped: bool,
}

/// `DATAOUT` @b21:0o2224 (LANDING_ANALOG_DISPLAYS): `TS ALTM / CAF BIT3(pool
/// 0o4751 = 0o4, LIVE) / EXTEND / WOR CHAN14(word 0o5014 -> io ch 0o14) /
/// TCF TASKOVER`. ragc quirks mirrored: cell 0o60 falls in the SPECIAL
/// peripheral window (0o32..=0o60), so the TS ALTM store is invisible on
/// re-read; an armed raw-A clamp skips the CAF and WOR ORs the CLAMPED A;
/// `wor` is accumulate-style (A := se(s15(A) | io), NoPeriph io = 0). TCF
/// lands Z := 0o5261 (TASKOVER `CCS` word 0o10332, pinned, NEVER executed).
#[must_use]
pub fn dataout(a_seed: u16, bit3_pool: u16, io14: u16) -> DataoutOut {
    let (a1, _altm_store, skip) = ts_cell(a_seed);
    let a2 = if skip { a1 } else { ca_cell(bit3_pool) };
    let n = (overflow_correction(a2) & 0x7FFF) | (io14 & 0x7FFF);
    let a3 = sign_extend(n & 0x7FFF);
    DataoutOut { a: a3, steps: if skip { 4 } else { 5 }, clamped: skip }
}

/// Output of [`xmkrupt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XmkruptOut {
    /// RUPTREG1 (cell 0o70) store: `wr15` of the pool-ZERO load (se-fed,
    /// clamp dead).
    pub ruptreg1: u16,
    /// Final A: the pool BIT10 word (cell 0o4742, LIVE).
    pub a: u16,
}

/// `XMKRUPT` @b7:0o2415 (AOTMARK): `CAF ZERO(0o4755 LIVE) / TS RUPTREG1 /
/// CAF BIT10(0o4742 LIVE) / TCF +4`. TCF decodes the 12-bit operand 0o2424
/// (the next section's `CAF BIT1` word 0o34753, pinned, NEVER executed).
/// 4 steps. Z := 0o2424.
#[must_use]
pub fn xmkrupt(zero_pool: u16, bit10_pool: u16) -> XmkruptOut {
    let a0 = ca_cell(zero_pool);
    XmkruptOut { ruptreg1: wr15(a0), a: ca_cell(bit10_pool) }
}

// ---------------------------------------------------------------------------
// sw-35 real-logic tier batch 6 (sweep37): eight self-contained roots —
// TJET_LAW b17 (SETSENSE/SCALEE/ZONE4,4/FORMULA1), P-AXIS b16 (TURNOFFR/
// RUTH/TSNEXTP), DAP_INTERFACE b20 (ZATTEROR).
// ---------------------------------------------------------------------------

/// ragc `dv` (`instr::arith::dv`): DP `(A, L)` divided by `read_s15` of the
/// divisor word. Returns the new (raw-16 A, L-cell) pair, mirroring ragc's
/// zero-dividend and equal-magnitude special arms, the `convert_to_dp`
/// one's-complement DP view, and the remainder-sign rules.
fn dv_pair(a: u16, l: u16, divisor_word: u16) -> (u16, u16) {
    let zero_list = [0o77777u16, 0u16];
    let divisor = divisor_word & 0x7FFF;
    let dividend_upper = overflow_correction(a) & 0x7FFF;
    let dividend_lower = l & 0x7FFF;

    let divisor_sign = divisor & 0o40000;
    let dividend_sign = if zero_list.contains(&dividend_upper) {
        dividend_lower & 0o40000
    } else {
        dividend_upper & 0o40000
    };

    // L after the arms below (write_s15(REG_L, v) masks to 15 bits).
    let mut lout = l & 0o77777;

    if zero_list.contains(&dividend_upper) && zero_list.contains(&dividend_lower) {
        let aout = if !zero_list.contains(&divisor) {
            if dividend_sign ^ divisor_sign == 0 { 0o00000 } else { 0o77777 }
        } else if dividend_sign ^ divisor_sign == 0 {
            0o37777
        } else {
            0o40000
        };
        // write_s15(REG_A, v): sign-extend into the raw 16-bit register.
        return (sign_extend(aout), lout);
    }

    fn s15_abs(v: u16) -> u16 {
        if v & 0o40000 == 0o40000 { !v & 0o77777 } else { v & 0o77777 }
    }
    if s15_abs(dividend_upper) == s15_abs(divisor) {
        if zero_list.contains(&dividend_lower) {
            let aout = if dividend_sign ^ divisor_sign == 0 { 0o37777 } else { 0o40000 };
            return (sign_extend(aout), dividend_upper);
        }
        // ragc: undefined-behavior warn, A/L unchanged.
        return (a, lout);
    }

    // convert_to_dp verbatim (ragc arith.rs): one's-complement DP view.
    let dividend: u32 = {
        let (upper, lower) = (dividend_upper, dividend_lower);
        if zero_list.contains(&upper) {
            if lower & 0o40000 == 0o40000 { lower as u32 | 0o17777700000 } else { lower as u32 }
        } else if (upper & 0o40000) == (lower & 0o40000) {
            (upper as u32) << 14 | (lower & 0o37777) as u32
        } else {
            let mut res = if lower & 0o40000 == 0o40000 {
                let mut val = ragc_core::utils::s15_add(upper, 0o77776) as u32;
                val <<= 14;
                val |= ragc_core::utils::s15_add(lower, 0o40000) as u32;
                val
            } else {
                let mut val = ragc_core::utils::s15_add(upper, 0o00001) as u32;
                val <<= 14;
                val |= ragc_core::utils::s15_add(lower, 0o37777) as u32;
                val
            };
            if res & 0o4000000000 == 0o4000000000 {
                res += 1;
            }
            res & 0o3777777777
        }
    };
    let cpu_dividend = agc_dp_to_cpu(dividend);
    let cpu_divisor = agc_sp_to_cpu(divisor);
    let cpu_quotient = cpu_dividend / cpu_divisor as i32;
    let cpu_remainder = cpu_dividend % cpu_divisor as i32;
    let aout = cpu_to_agc_sp(cpu_quotient as i16); // raw write_s16 into A
    if cpu_remainder != 0 {
        lout = cpu_to_agc_sp(cpu_remainder as i16) & 0o77777;
    } else if dividend_sign == 0o40000 {
        lout = 0o77777;
    } else {
        lout = 0;
    }
    (aout, lout)
}

// ragc utils conversions mirrored verbatim (no_std copies of utils.rs).
fn agc_sp_to_cpu(agc_val: u16) -> i16 {
    if agc_val & 0o40000 != 0 {
        -(((!agc_val) & 0o37777) as i16)
    } else {
        (agc_val & 0o37777) as i16
    }
}
fn agc_dp_to_cpu(agc_val: u32) -> i32 {
    if agc_val & 0o2000000000 != 0 {
        -(((!agc_val) & 0o1777777777) as i32)
    } else {
        (agc_val & 0o1777777777) as i32
    }
}
fn cpu_to_agc_sp(cpu_val: i16) -> u16 {
    if cpu_val <= 0 {
        !((cpu_val * -1) as u16)
    } else {
        cpu_val as u16
    }
}

/// Output of [`setsense`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetsenseOut {
    /// ROTSENSE (cell 0o1737) store: `wr15(raw A seed)` whatever the clamp does.
    pub rotstore: u16,
    /// A at the landing (the `ccs4` band result).
    pub a: u16,
    /// Landed Z (TCF operand or the CCS direct land cell).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `SETSENSE` @b17:0o3330 (TJET_LAW): `TS ROTSENSE / CAE E / EXTEND / MP
/// BIT5(pool 0o4747 LIVE) / CCS A / TCF RUFLAW2 / TCF SCALEE / TCF RUFLAW1`.
/// Raw-A entry: an armed clamp stores `wr15(pre-clamp A)`, clamps A and skips
/// the `CAE E`, so the MP rides the clamped value. `ccs4` on the raw MP A:
/// positive lands TCF RUFLAW2 (0o3717, ported), zero lands TCF SCALEE
/// (0o3340, ported this batch), negative lands TCF RUFLAW1 (0o3663, ported),
/// -0 lands DIRECTLY on 0o3340 (SCALEE entry word 0o34737, pinned, NEVER
/// fetched).
#[must_use]
pub fn setsense(a_seed: u16, e_word: u16, bit5_pool: u16) -> SetsenseOut {
    let (a1, rotstore, skip) = ts_cell(a_seed);
    let a2 = if skip { a1 } else { ca_cell(e_word) };
    let (a3, _l) = mp_pair(a2, bit5_pool);
    let (a4, cskip) = ccs4(a3);
    let (z, st) = match cskip {
        0 => (0o03717u16, 6u8),
        1 => (0o03340, 6),
        2 => (0o03663, 6),
        _ => (0o03340, 5), // -0: direct land on the SCALEE CAF word
    };
    SetsenseOut { rotstore, a: a4, z, steps: st - u8::from(skip) }
}

/// Output of [`scalee`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaleeOut {
    /// E (cell 0o1751) store: `wr15` of the first MP upper (se-fed, clamp dead).
    pub e_store: u16,
    /// A at the landing (second MP upper, se image).
    pub a: u16,
    /// L at the landing (second MP lower).
    pub l: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `SCALEE` @b17:0o3340 (TJET_LAW): `CAF BIT13(0o4737 LIVE) / EXTEND / MP
/// L(cell 1, raw read_s15) / TS E(0o1751) / CAE EDOT(0o1427) / EXTEND / MP
/// BIT4(0o4750 LIVE) / EXTEND / BZF SCALEDOT / TCF RUFLAW3`. ragc `bzf` tests
/// the RAW A: an MP upper of +0 (A=0) or -0 (A=0xFFFF) lands Z := 0o3352 raw
/// (the own+10 word, `LXCH 23427`, SELFCHECK-pinned, NEVER executed); else the
/// TCF lands Z := 0o3725 (RUFLAW3 `CAF FOUR` word 0o3745, pinned). Every
/// store is se-fed — TS clamp structurally dead.
#[must_use]
pub fn scalee(bit13_pool: u16, l_seed: u16, edot_word: u16, bit4_pool: u16) -> ScaleeOut {
    let a1 = ca_cell(bit13_pool);
    let (a2, _l2) = mp_pair(a1, l_seed & 0o77777); // MP k=1: read_s15(L) raw
    let (_a3, e_store, _sk) = ts_cell(a2); // se-fed: clamp dead
    let a4 = ca_cell(edot_word);
    let (a5, l5) = mp_pair(a4, bit4_pool);
    let taken = a5 == 0 || a5 == 0xFFFF;
    ScaleeOut {
        e_store,
        a: a5,
        l: l5,
        z: if taken { 0o03352 } else { 0o03725 },
        steps: if taken { 9 } else { 10 },
    }
}

/// Output of [`zone44`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone44Out {
    /// A at the landing (folded sum, raw 16-bit).
    pub a: u16,
    /// L from the EXT MP (lower word).
    pub l: u16,
    /// Landed Z: BZMF raw land 0o3461 (taken) or fall 0o3425.
    pub z: u16,
}

/// `ZONE4,4` @b17:0o3416 (TJET_LAW): `INDEX ADRSDIF1(0o1745) / CAE
/// 1/ACOAST(0o1572 window) / EXTEND / MP EDOTSQ(0o1736) / AD E(0o1751) /
/// INDEX ADRSDIF1 / AD COASTDB(0o1602) / EXTEND / BZMF ZONE5(0o3461)`. Both
/// INDEX folds are ONE-SHOT `s15_add` into inst_data before decode (k field
/// = low 12 bits; tested idx 0..=2 keeps the class digits). ragc `bzmf`
/// takes when the raw A is 0, -0 or negative: Z := 0o3461 raw (ZONE5 `TS A`
/// word 0o54001, pinned, NEVER executed); fall-through lands the own+11
/// word 0o3427 (BZMF sits at 0o3426, octal numbering). 9 steps both arms.
#[must_use]
pub fn zone44(idx: u16, acoast: [u16; 3], edotsq: u16, e_word: u16, coastdb: [u16; 3]) -> Zone44Out {
    let fold0 = s15_idx(0o31572, idx) & 0o7777; // = 0o1572 + idx for small idx
    let fold1 = s15_idx(0o61602, idx) & 0o7777; // = 0o1602 + idx
    let a1 = ca_cell(acoast[(fold0 - 0o1572) as usize]);
    let (a2, l) = mp_pair(a1, edotsq);
    let a3 = ad_cell(a2, e_word);
    let a4 = ad_cell(a3, coastdb[(fold1 - 0o1602) as usize]);
    let taken = !(a4 > 0 && a4 < 0x8000);
    Zone44Out { a: a4, l, z: if taken { 0o03461 } else { 0o03427 } }
}

/// Output of [`formula1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formula1Out {
    /// A at the landing (after the rescale MP).
    pub a: u16,
    /// L at the landing.
    pub l: u16,
    /// HH (cell 0o1746) after the DXCH: `wr15` of the denominator upper.
    pub hh: u16,
    /// HH+1 (cell 0o1747) after the DXCH: `wr15` of the old L.
    pub hh1: u16,
}

/// `FORMULA1` @b17:0o3536 (TJET_LAW): `CS -.025AT4 / AD TTOAXIS(0o1741) /
/// DXCH HH(yaYUL operand 0o1747, ragc pair (0o1746, 0o1747)) / EXTEND / DV
/// HH(get_kaddr_ram 0o1746) / EXTEND / MP BIT14(0o4736 LIVE) / TCF
/// CHKMINTJ(0o3656, ported sw-32)`. ragc CS carries an 11-bit field: the
/// 0o43766 operand decodes to cell 0o3766 = the LIVE FBANK-window ROM word
/// (write-protected), NOT the erasable 0o1766 — `m025_word` is that live
/// read. The DXCH stores the (A, L) denominator into the HH pair and picks
/// up the old HH pair as the dividend; `dv` then divides it by the FRESH HH
/// upper (ragc reads the cell AFTER the DXCH write — live readback, not the
/// seed). 8 steps, Z := 0o3656.
#[must_use]
pub fn formula1(m025_word: u16, ttoaxis_word: u16, hh0: u16, hh1: u16, l_seed: u16, bit14_pool: u16) -> Formula1Out {
    let a1 = cs_cell(m025_word);
    let a2 = ad_cell(a1, ttoaxis_word);
    // DXCH pair (0o1746, 0o1747): L <-> C(0o1747) then A <-> C(0o1746), all
    // through `read_s16` = se() ports: the L->cell store is `wr15(se(seed L))`
    // (ragc `dxch` reads L with read_s16's raw arm then write_s16's oc arm).
    let (a3, l3) = (rd15(hh0), rd15(hh1));
    let (hh_new, hh1_new) = (wr15(a2), wr15(rd15(l_seed)));
    let (a4, l4) = dv_pair(a3, l3, hh_new);
    let (a5, l5) = mp_pair(a4, bit14_pool);
    Formula1Out { a: a5, l: l5, hh: hh_new, hh1: hh1_new }
}

/// Output of [`turnoffr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnoffrOut {
    /// NEGUR (cell 0o1503) store: `wr15(raw A)`.
    pub negur: u16,
    /// RACCDOT (cell 0o1512): `wr15(A)` when the clamp did NOT skip it,
    /// else the untouched seed.
    pub raccdot: u16,
    /// A at the landing.
    pub a: u16,
    /// io channel 12 after the accumulate-style WAND (`n & 0o7777`).
    pub chan12: u16,
    /// RGIMTIMR (cell 0o1633) store (se-fed, clamp dead).
    pub rgimtimr: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `TURNOFFR` @b16:0o2724 (P-AXIS_RCS_AUTOPILOT): `TS NEGUR / TS RACCDOT /
/// CS RGIMBITS(fixed 0o5020 LIVE) / EXTEND / WAND CHAN12(word 0o3012) / CAF
/// NEGMAX(pool 0o4735 LIVE) / TS RGIMTIMR / TCF CHKRTIMR+3`. An armed raw-A
/// clamp SKIPS the second TS (RACCDOT keeps its seed, 7 steps vs 8). ragc
/// `wand` is accumulate-style AND through the 0o7777 io mask: A :=
/// se(s15(A) & io), io := same. TCF decodes 12-bit 0o2675 (CHKRTIMR+3
/// `EXTEND` word 0o00006, pinned, NEVER executed). Z := 0o2675.
#[must_use]
pub fn turnoffr(a_seed: u16, rgimb_word: u16, io12: u16, negmax_pool: u16, racc_seed: u16) -> TurnoffrOut {
    let (a1, negur, skip) = ts_cell(a_seed);
    let raccdot = if skip { racc_seed } else { wr15(a1) };
    let a3 = cs_cell(rgimb_word);
    let w = wand15(a3, io12);
    let a5 = ca_cell(negmax_pool);
    let (_a6, rgimtimr, _sk) = ts_cell(a5); // se-fed: clamp dead
    TurnoffrOut { negur, raccdot, a: a5, chan12: w.chan11, rgimtimr, steps: if skip { 7 } else { 8 } }
}

/// Output of [`ruth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuthOut {
    /// A at the landing (the tested MASK result).
    pub a: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `RUTH` @b16:0o3120 (P-AXIS_RCS_AUTOPILOT): `CA RCSFLAGS(0o1262) / MASK
/// PBIT(0o4742 LIVE) / EXTEND / BZF +2 / TCF RATEDAMP / CA RCSFLAGS / MASK
/// QRBIT(0o4741 LIVE) / EXTEND / BZF RATEDONE / TCF RATEDAMP`. ragc `bzf`
/// raw-A arms: first bit clear -> Z := 0o3125, falling THROUGH into the
/// QRBIT re-test (4 steps to that word); PBIT set -> TCF RATEDAMP Z :=
/// 0o3220 (5 steps). From the QRBIT block: bit clear -> Z := 0o3134
/// (RATEDONE `CS BIT12` word 0o44740, pinned, 8 steps); else TCF RATEDAMP
/// Z := 0o3220 (9 steps). The pool bits are single-bit (0o1000 / 0o2000),
/// so the raw-A -0 arm is structurally dead.
#[must_use]
pub fn ruth(rcsflags: u16, pbit_pool: u16, qrbit_pool: u16) -> RuthOut {
    let a1 = mask_mem(rcsflags, pbit_pool);
    if a1 != 0 && a1 != 0xFFFF {
        return RuthOut { a: a1, z: 0o03220, steps: 5 };
    }
    let a2 = mask_mem(rcsflags, qrbit_pool);
    if a2 == 0 || a2 == 0xFFFF {
        return RuthOut { a: a2, z: 0o03134, steps: 8 };
    }
    RuthOut { a: a2, z: 0o03220, steps: 9 }
}

/// Output of [`tsnextp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsnextpOut {
    /// NEXTP (cell 0o1472) store: `wr15(raw A seed)`.
    pub nextp: u16,
    /// A at the landing (CCS band result or the BZF-branching RAND result).
    pub a: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `TSNEXTP` @b16:0o3014 (P-AXIS_RCS_AUTOPILOT): `TS NEXTP / CA
/// BIT13(0o4737 LIVE) / EXTEND / RAND CHAN31(word 0o2031) / EXTEND / BZF
/// MANMODE(0o3027) / CA DAPBOOLS(0o1111) / MASK XOVINHIB(0o4743 LIVE) /
/// CCS A / TCF PURGENCY(0o3467) / TCF DETENTCK(0o3071)`. ragc `rand` is
/// accumulate-style AND through the 0o7777 io mask. ragc HARDWIRES the
/// CHAN31 read to 0o77777 (`AgcIoSpace::read`), so RAND never zeroes A: the
/// MANMODE landing (0o3027, pinned) is a documented dead arm in ragc.
/// `ccs4` zero lands TCF DETENTCK, positive/negative land TCF PURGENCY; the
/// -0 direct land is capped by the single-bit XOVINHIB mask (dead arm).
#[must_use]
pub fn tsnextp(a_seed: u16, bit13_pool: u16, io31: u16, dapbools: u16, xov_pool: u16) -> TsnextpOut {
    let (a1, nextp, skip) = ts_cell(a_seed);
    let base = if skip { 4u8 } else { 5 };
    let a2 = if skip { a1 } else { ca_cell(bit13_pool) };
    let a3 = sign_extend(overflow_correction(a2) & 0x7FFF & (io31 & 0x7FFF));
    if a3 == 0 || a3 == 0xFFFF {
        return TsnextpOut { nextp, a: a3, z: 0o03027, steps: base + 1 };
    }
    let a4 = ca_cell(dapbools);
    let a5 = mask_mem(a4, xov_pool);
    let (a6, cskip) = ccs4(a5);
    let (z, st) = match cskip {
        0 => (0o03467u16, 5u8),
        1 => (0o03071, 5),
        _ => (0o03467, 5),
    };
    TsnextpOut { nextp, a: a6, z, steps: base + st }
}

/// Output of [`zatteror`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZatterorOut {
    /// EBANK cell 0o3 readback after the XCH: `(written & 7) << 8` port.
    pub ebank: u16,
    /// L cell 1 after `TS L`: `wr15` of the old EBANK readback (se-fed,
    /// clamp structurally dead: EB readbacks are <= 0o700).
    pub l: u16,
    /// CDUXD/CDUYD/CDUZD stores (cells 0o1634..0o1636).
    pub cduxd: u16,
    pub cduyd: u16,
    pub cduzd: u16,
    /// A at the landing (`se(C(CDUZ))`).
    pub a: u16,
}

/// `ZATTEROR` @b20:0o2154 (DAP_INTERFACE_SUBROUTINES): `CAF EBANK6(fixed
/// cell 0o5015 LIVE) / XCH EBANK(word 0o6003 -> 11-bit mask hits EB cell 3)
/// / TS L / CAE CDUX(0o32) / TS CDUXD / CAE CDUY(0o33) / TS CDUYD / CAE
/// CDUZ(0o34) / TS CDUZD / TCF STOPRATE+3`. EB cell 3 keeps `(w & 7) << 8`
/// on readback, so A after the XCH and the L save are the ported old-EBANK
/// readback, NOT the raw seed; the CDUX trio lives in low erasable (below
/// 0o2000) so the fresh EBANK does not gate the reads. TCF decodes 0o2171
/// (STOPRATE+3 `CAF ZERO` word 0o34755, pinned, NEVER executed). 10 steps,
/// Z := 0o2171.
#[must_use]
pub fn zatteror(ebank6_word: u16, eb_seed: u16, cdux: u16, cduy: u16, cduz: u16) -> ZatterorOut {
    let a1 = ca_cell(ebank6_word);
    let eb_old = rd15(eb_seed & 0x0700); // REG_EB write resyncs cell 3 to (e&7)<<8
    let ebank = (wr15(a1) & 0x0700) >> 8; // write REG_EB: ebank := (v & 0x0700) >> 8
    let (_a2, l, _sk) = ts_cell(eb_old); // <=0o700: clamp dead
    ZatterorOut {
        ebank,
        l,
        cduxd: wr15(ca_cell(cdux)),
        cduyd: wr15(ca_cell(cduy)),
        cduzd: wr15(ca_cell(cduz)),
        a: ca_cell(cduz),
    }
}

// ---------------------------------------------------------------------------
// sw-36 real-logic tier batch 7 (sweep38): eight self-contained roots —
// Q,R-AXES b17 (MINQR/MINRTN/TOPSEUDO/MIMRET/FEEDBACK), TRIM-GTS b21
// (POSDRIVE/NEGATE/GOODARG). PRODUCT b21 CULLED: both `ADS` words are
// cls-2 EXT-encoded with no EXTEND consumer (the preceding EXTEND is eaten
// by `MP L`) — suspect EXTEND-sticky re-decode (#19/#20 class), not ported.
// MANMODE b16 not SELFCHECK-OK. CULLS honored: JETSOFF (FIREP stays culled
// via its TCF), NOROTAT `TC WRITEP-1` shape, MOREIDLE/CHECKUP/PFLITEDB
// dead-tail (`TC` mid-root parks Q and jumps the tail away), CALLACCS
// live-NOVAC.
// ---------------------------------------------------------------------------

/// ragc `ccs` (`instr::cf::ccs`) on a *cell* operand: ragc reads
/// `read_s16(k)` = `sign_extend(C(k))` (11-bit `get_kaddr_ram` field, so a
/// raw cell holding 0o77777 images as -0 = 0xFFFF) and applies the band
/// table to the READ IMAGE, writing A from the image formula — never from
/// the old register A. Callers pass `rd15(raw_word)` directly.
#[inline]
fn ccs_cell(raw_word: u16) -> (u16, u8) {
    ccs4(rd15(raw_word))
}

/// ragc `bzf` raw-A test (`instr::cf::bzf`): taken iff A is +0 or -0.
#[inline]
fn bzf_raw(a: u16) -> bool {
    a == 0 || a == 0xFFFF
}

/// ragc `bzm f` raw-A test (`instr::cf::bzmf`, k bits 11-10 nonzero so the
/// error-leg never fires): branch iff A is zero or raw-negative — i.e. NOT
/// `0 < A < 0x8000`.
#[inline]
fn bzmf_raw(a: u16) -> bool {
    !(a > 0 && a < 0x8000)
}

/// Output of [`minqr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinqrOut {
    /// TJV (cell 0o1526) store: `wr15(raw A seed)`.
    pub tjv: u16,
    /// RETJADR (cell 0o1477) store: `wr15(A)` after the CA (or clamp).
    pub retjadr: u16,
    /// OLDQRMIN (cell 0o1461) store: `wr15(ONE pool image)`.
    pub oldqrmin: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (fall-through fetch of cell 0o2325, the MINRTN entry).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `MINQR` @b17:0o2320 (Q,R-AXES_RCS_AUTOPILOT): `TS TJV / CA MINADR
/// (windowed ROM cell 0o2350, LIVE) / TS RETJADR / CAF ONE(0o4753 LIVE) /
/// TS OLDQRMIN`, falls through to MINRTN @0o2325. Raw-A entry: an armed
/// first TS clamps A, skips the `CA MINADR`, and every downstream store
/// rides the clamp. The second/third TS clamp arms are structurally dead
/// (CA/CAF-fed `se()` images keep bit15==bit14), so Z is always 0o2325.
#[must_use]
pub fn minqr(a_seed: u16, minadr_word: u16, one_pool: u16) -> MinqrOut {
    let (a1, tjv, sk1) = ts_cell(a_seed);
    let a2 = if sk1 { a1 } else { ca_cell(minadr_word) };
    let (_a3, retjadr, _sk2) = ts_cell(a2);
    let a4 = ca_cell(one_pool);
    let (a5, oldqrmin, _sk3) = ts_cell(a4);
    MinqrOut {
        tjv,
        retjadr,
        oldqrmin,
        a: a5,
        z: 0o02325,
        steps: 5 - u8::from(sk1),
    }
}

/// Output of [`minrtn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinrtnOut {
    /// AXISCTR (cell 0o1505) store: `wr15(se(DAPBOOLS))` — clamp dead.
    pub axisctr: u16,
    /// True when the CSMDOCKD bit survived the MASK (root did NOT BZF).
    pub docked: bool,
    /// TJU-fold store cell `(0o55525 + idx) & 0o1777` (INDEX one-shot).
    pub foldcell: u16,
    /// Store into the fold cell (`wr15(A)` at the TS); 0 when BZF taken.
    pub tju_store: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (BZF leg 0o2341 = MIMRET; docked legs fall into 0o2341).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// Raw-A entry: the leading `TS AXISCTR` stores `wr15(A_in)` and, when
/// armed, clamps A and skips the `CA DAPBOOLS` (the MASK still runs on the
/// clamped A — mask+CSMDOCKD almost always zeroes it, landing BZF). The
/// `TS` also makes the AXISCTR seed DEAD: both INDEX legs fold the just-
/// stored `wr15(A_in)` word, never the pre-seeded cell.
/// `MINRTN` @b17:0o2325 (Q,R-AXES): `TS AXISCTR / CA DAPBOOLS(0o111) / MASK
/// CSMDOCKD(0o4737 LIVE) / EXTEND / BZF MIMRET / INDEX AXISCTR(one-shot) /
/// CCS TJU+idx / CAF 60MS(0o4776 LIVE) / TCF +2(0o2337) / CS 60MS /
/// INDEX AXISCTR / TS TJU+idx`. ragc `ccs` bands on the TJU+idx read image:
/// +0 skips the `CAF 60MS` (lands the `TCF +2`, stores 0), positive lands
/// the CAF (stores the 60MS image), negative skips to the `CS 60MS` leg
/// (stores `wr15(!se(60MS))`), -0 (a raw 0o77777 cell images through
/// `sign_extend`) skips all three and lands the second INDEX with A := 0.
/// Every TS clamp after the first is se/pool-fed or band-cleared: dead.
#[must_use]
pub fn minrtn(a_in: u16, dap_cell: u16, csmdockd_word: u16, tju_word: u16, ms60_word: u16) -> MinrtnOut {
    let (a1, axisctr, sk1) = ts_cell(a_in);
    // the leading TS overwrites the INDEX cell: C(AXISCTR) at the INDEX is
    // the just-stored word, so the fold offset is `axisctr` itself.
    let idx = axisctr & 0o1777;
    let a_c = if sk1 { a1 } else { ca_cell(dap_cell) };
    let a2 = mask_mem(a_c, csmdockd_word);
    if bzf_raw(a2) {
        return MinrtnOut {
            axisctr,
            docked: false,
            foldcell: (0o55525u16.wrapping_add(idx)) & 0o1777,
            tju_store: 0,
            a: a2,
            z: 0o02341,
            steps: 5 - u8::from(sk1),
        };
    }
    let (_adec, skip) = ccs_cell(tju_word);
    let (a, steps) = match skip {
        0 => (ca_cell(ms60_word), 11u8),
        1 => (0, 10),
        2 => (cs_cell(ms60_word), 10),
        _ => (0, 9), // -0: lands the second INDEX directly, A := 0
    };
    let (af, store, _sk) = ts_cell(a); // every A band above: clamp dead
    MinrtnOut {
        axisctr,
        docked: true,
        foldcell: (0o55525u16.wrapping_add(idx)) & 0o1777,
        tju_store: store,
        a: af,
        z: 0o02341,
        steps,
    }
}

/// Output of [`topseudo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopseudoOut {
    /// RCSFLAGS (cell 0o1262) store after the QRBIT clear-and-mask.
    pub rcsflags: u16,
    /// RETJADR (cell 0o1477) store: `wr15(HANDADR window word image)`.
    pub retjadr: u16,
    /// A at the landing (ONE pool image).
    pub a: u16,
    /// Landed Z (fall-through into 0o2561).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `TOPSEUDO` @b17:0o2553 (Q,R-AXES): `CS QRBIT(0o4741 LIVE) / MASK
/// RCSFLAGS(0o1262) / TS RCSFLAGS / CA HANDADR(windowed ROM 0o2622, LIVE) /
/// TS RETJADR / CAF ONE(0o4753 LIVE)`, falls through to 0o2561. Clears bit
/// 11 of RCSFLAGS the ragc way: complement of the live QRBIT pool word,
/// `MASK` via the `read_s15` oc port. All TS feeds are se/pool-shaped:
/// clamp structurally dead, single path.
#[must_use]
pub fn topseudo(qrbit_pool: u16, rcsflags: u16, handadr_word: u16, one_pool: u16) -> TopseudoOut {
    let a1 = cs_cell(qrbit_pool);
    let a2 = mask_mem(a1, rcsflags);
    let (a3, rcsflags, _sk1) = ts_cell(a2);
    let a4 = ca_cell(handadr_word);
    let (_a5, retjadr, _sk2) = ts_cell(a4);
    let a6 = ca_cell(one_pool);
    let _ = a3;
    TopseudoOut { rcsflags, retjadr, a: a6, z: 0o02561, steps: 6 }
}

/// Output of [`mimret`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MimretOut {
    /// NUMBERT (cell 0o1742) store.
    pub numbert: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (TCF AFTERTJ 0o2756).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `MIMRET` @b17:0o2341 (Q,R-AXES): `CA DAPBOOLS(0o111) / MASK
/// AORBTRAN(0o4742 LIVE) / CCS A / CAF ONE(0o4753 LIVE) / AD TWO(0o4752
/// LIVE) / TS NUMBERT / TCF AFTERTJ`. MASK output is `se()`-shaped (max
/// 0o3777): the -0/- bands of `ccs4` are unreachable, so the CCS legs are
/// exactly two — nonzero decrements A (invisible, CAF ONE overwrites) and
/// zero lands the `CAF ONE` skip. TS clamp dead (pool sums below the 01
/// band).
#[must_use]
pub fn mimret(dap_cell: u16, aorbtran_pool: u16, one_pool: u16, two_pool: u16) -> MimretOut {
    let a1 = ca_cell(dap_cell);
    let a2 = mask_mem(a1, aorbtran_pool);
    let (_adec, skip) = ccs_cell(a2);
    let a4 = if skip == 0 { ca_cell(one_pool) } else { 0 };
    let a5 = ad_cell(a4, two_pool);
    let (a6, numbert, _sk) = ts_cell(a5);
    MimretOut { numbert, a: a6, z: 0o02756, steps: 7 - u8::from(skip != 0) }
}

/// Output of [`feedback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedbackOut {
    /// NO.UJETS-fold store cell `(0o55522 + idx) & 0o1777` (INDEX one-shot).
    pub foldcell: u16,
    /// Store into the fold cell (`wr15(pool image)`).
    pub store: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (TCF LOOPER 0o3034).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `FEEDBACK` @b17:0o3100 (Q,R-AXES): `CS THREE(fixed cell 0o6250, LIVE) /
/// AD NUMBERT(0o1742) / EXTEND / BZMF +3(0o3106) / CAF TWO(0o4752 LIVE) /
/// TCF +2(0o3107) / CAF ONE(0o4753 LIVE) / INDEX AXISCTR(one-shot) /
/// TS NO.UJETS+idx / TCF LOOPER`. ragc `bzm f` branches on RAW A: fall
/// (positive) takes the TWO leg through the `TCF +2` hop; zero-or-negative
/// lands directly on the ONE leg. The folded `TS` store cell passes
/// through the 11-bit `get_kaddr_ram` mask. TS clamp dead (pool CAF feeds).
#[must_use]
pub fn feedback(num_word: u16, idx: u16, three_word: u16, two_pool: u16, one_pool: u16) -> FeedbackOut {
    let a1 = cs_cell(three_word);
    let a2 = ad_cell(a1, num_word);
    let taken = bzmf_raw(a2);
    let a3 = if taken { ca_cell(one_pool) } else { ca_cell(two_pool) };
    let (a4, store, _sk) = ts_cell(a3);
    FeedbackOut {
        foldcell: (0o55522u16.wrapping_add(idx)) & 0o1777,
        store,
        a: a4,
        z: 0o03034,
        steps: if taken { 8 } else { 9 },
    }
}

/// Output of [`posdrive`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosdriveOut {
    /// XCH-fold swap cell `(0o57501 + idx) & 0o1777` (INDEX one-shot).
    pub foldcell: u16,
    /// Store into the fold cell (`wr15(!se(BIT1) image)`).
    pub store: u16,
    /// L after the EXT MP (ccs reads the oc image of THIS).
    pub l: u16,
    /// A at the landing (ccs image formula / zero).
    pub a: u16,
    /// Landed Z (one of the three TCF targets).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `POSDRIVE` @b21:0o3574 (TRIM_GIMBAL_CONTROL_SYSTEM): `CS BIT1(0o4753
/// LIVE) / TS L / INDEX QRCNTR(one-shot) / XCH NEGUQ+idx / EXTEND / MP L /
/// CCS L / TCF LOUPE / TCF ZEROLOUP / TCF REVERSAL / TCF ZEROLOUP`. The
/// XCH swap cell goes through the 11-bit `get_kaddr_ram` mask. ragc `ccs`
/// on L uses the sign_extend image: positive -> TCF LOUPE 0o3620, +0 -> the second
/// TCF (skips LOUPE) lands ZEROLOUP 0o3615, negative -> TCF REVERSAL
/// 0o3607, -0 -> the last TCF lands ZEROLOUP. The image-positive leg is
/// structurally dead for this operand pair (documented in the test). Every
/// leg executes exactly one TCF before landing.
#[must_use]
pub fn posdrive(bit1_pool: u16, neq_word: u16, idx: u16) -> PosdriveOut {
    let a1 = cs_cell(bit1_pool);
    let l1 = wr15(a1); // TS L (write_s16 -> oc port, masked 15-bit here)
    let foldcell = (0o57501u16.wrapping_add(idx)) & 0o1777;
    let (a2, store) = xch_cell(a1, neq_word);
    let (_a3, l2) = mp_pair(a2, l1 & 0o77777); // MP k=1: read_s15(L)
    let (a4, skip) = ccs_cell(l2); // read_s16(L) = sign_extend(l2)
    let z = match skip {
        0 => 0o03620, // TCF LOUPE
        2 => 0o03607, // TCF REVERSAL
        _ => 0o03615, // +0/-0: a TCF ZEROLOUP either way
    };
    PosdriveOut { foldcell, store, l: l2, a: a4, z, steps: 8 }
}

/// Output of [`negate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegateOut {
    /// Cell 0o1741 after the DCS/DXCH pair (complement of its old word).
    pub k0: u16,
    /// Cell 0o1742 after the pair.
    pub k1: u16,
    /// A at the landing: old C(0o1741) `se` image.
    pub a: u16,
    /// L at the landing: old C(0o1742) `se` image.
    pub l: u16,
    /// Landed Z (TCF RSTOFGTS 0o3523).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `NEGATE` @b21:0o3322 (TRIM_GIMBAL_CONTROL_SYSTEM): `EXTEND / DCS
/// K2CNTRAL / DXCH K2CNTRAL / TCF RSTOFGTS`. ragc `dcs`/`dxch` operand
/// biases (`get_kaddr - 1`, `get_kaddr_ram - 1` with the 11-bit RAM mask)
/// both land on the pair (0o1741, 0o1742): DCS writes the RAW one's
/// complements into (A, L); DXCH then swaps (A, L) with the pair, so the
/// cells keep the complements and the registers keep the originals.
#[must_use]
pub fn negate(k0_word: u16, k1_word: u16) -> NegateOut {
    let (a_dc, l_dc) = dcs_pair(k0_word, k1_word);
    let (a, l, k0, k1) = dxch_pair(a_dc, l_dc, k0_word, k1_word);
    NegateOut { k0, k1, a, l, z: 0o03523, steps: 4 }
}

/// Output of [`goodarg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoodargOut {
    /// SHFTFLAG (cell 0o1740) store: `wr15(ZERO pool image)`.
    pub shftflag: u16,
    /// ININDEX (cell 0o1743) store: `wr15(TWELVE image)`.
    pub inindex: u16,
    /// A at the landing (TWELVE image).
    pub a: u16,
    /// Landed Z (TCF SCALLOOP 0o3472).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `GOODARG` @b21:0o3457 (TRIM_GIMBAL_CONTROL_SYSTEM): `CAF ZERO(0o4755
/// LIVE) / TS SHFTFLAG / CAF TWELVE(fixed cell 0o5741, LIVE — ragc reads
/// the full 12-bit `get_data_bits` field, the unbanked-fixed cell) /
/// TS ININDEX / TCF SCALLOOP`. Single path: pool/fixed images keep
/// bit15==bit14, both TS clamps structurally dead.
#[must_use]
pub fn goodarg(zero_pool: u16, twelve_word: u16) -> GoodargOut {
    let (a1, shftflag, _sk1) = ts_cell(ca_cell(zero_pool));
    let a2 = ca_cell(twelve_word);
    let (a3, inindex, _sk2) = ts_cell(a2);
    let _ = a1;
    GoodargOut { shftflag, inindex, a: a3, z: 0o03472, steps: 5 }
}

// --- sw-39 real-logic batch 8: TJET_LAW b17 + P-AXIS b16 roots ------------

/// Output of [`zone2_3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone23Out {
    /// A at the landing.
    pub a: u16,
    /// Landed Z (BZMF ZONE3 0o3610 raw, or TCF RETURNTJ 0o3521 raw).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `ZONE2,3` @b17:0o3602 (TJET_LAW): `CS ZONE3LIM(0o1555) / AD TTOAXIS
/// (0o1741) / EXTEND / BZMF ZONE3(0o3610)`, fall-through `CAE TTOAXIS /
/// TCF RETURNTJ(0o3521)`. ragc `bzm f` branches on RAW A; both legs land
/// raw with no Q park (the ZONE3 and RETURNTJ words are pinned, never
/// executed).
#[must_use]
pub fn zone2_3(zone3lim: u16, tto: u16) -> Zone23Out {
    let a1 = cs_cell(zone3lim);
    let a2 = ad_cell(a1, tto);
    if bzmf_raw(a2) {
        Zone23Out { a: a2, z: 0o03610, steps: 4 }
    } else {
        Zone23Out { a: ca_cell(tto), z: 0o03521, steps: 6 }
    }
}

/// Output of [`rhcmoved`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RhcmovedOut {
    /// RCSFLAGS (0o1262) after the BIT9 ADS read-modify-write.
    pub rcsflags: u16,
    /// A at the boundary (MASK DAPBOOLS image).
    pub a: u16,
    /// Landed Z (EXT BZF JUSTOUT-1 0o3154 raw, or fall into 0o3232).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `RHCMOVED` @b16:0o3223 (P-AXIS): `CS RCSFLAGS(0o1262) / MASK
/// BIT9(0o4743 LIVE) / ADS RCSFLAGS / CA OURRCBIT(0o4740 LIVE) / MASK
/// DAPBOOLS(0o111) / EXTEND / BZF JUSTOUT-1(0o3154)`. The CS/MASK/ADS trio
/// sets bit 9 of RCSFLAGS the ragc way (complement image, s15 MASK port,
/// oc-store); the EXT BZF lands raw, no Q park.
#[must_use]
pub fn rhcmoved(rcsflags: u16, dapbools: u16, bit9_pool: u16, ourrc_pool: u16) -> RhcmovedOut {
    let a1 = cs_cell(rcsflags);
    let a2 = mask_mem(a1, bit9_pool);
    let (a3, rcsflags) = ads_cell(a2, rcsflags);
    let a4 = ca_cell(ourrc_pool);
    let a5 = mask_mem(a4, dapbools);
    RhcmovedOut {
        rcsflags,
        a: a5,
        z: if bzf_raw(a5) { 0o03154 } else { 0o03232 },
        steps: 7,
    }
}

/// Output of [`qrtime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrtimeOut {
    /// RCSFLAGS (0o1262) after the QRBIT ADS (unchanged on the BZMF leg).
    pub rcsflags: u16,
    /// A at the boundary.
    pub a: u16,
    /// Q (0o2553 parked by the `TC +4` only; unchanged 0 on the BZMF leg).
    pub q: u16,
    /// Landed Z (BZMF +5 0o2553 raw, or TC +4 0o2556 raw).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `QRTIME` @b17:0o2544 (Q,R-AXES): `CA TCQR(0o1457) / EXTEND / BZMF
/// +5(0o2553) / CS RCSFLAGS(0o1262) / MASK QRBIT(0o4741 LIVE) / ADS
/// RCSFLAGS / TC +4(0o2556)`. ragc `bzm f` branches on RAW A; the TC parks
/// its own+1 (0o2553) into Q and lands the raw operand cell — both landing
/// words pinned, never executed.
#[must_use]
pub fn qrtime(tcqr: u16, rcsflags: u16, qrbit_pool: u16) -> QrtimeOut {
    let a1 = ca_cell(tcqr);
    if bzmf_raw(a1) {
        QrtimeOut { rcsflags, a: a1, q: 0, z: 0o02553, steps: 3 }
    } else {
        let a2 = cs_cell(rcsflags);
        let a3 = mask_mem(a2, qrbit_pool);
        let (a4, rcsflags) = ads_cell(a3, rcsflags);
        QrtimeOut { rcsflags, a: a4, q: 0o02553, z: 0o02556, steps: 7 }
    }
}

/// Output of [`alteryz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlteryzOut {
    /// RCSFLAGS (0o1262) TS store after the RXOR inversion.
    pub rcsflags: u16,
    /// ROTINDEX (11-bit `get_kaddr_ram` field 0o3743 -> cell 0o1743) ADS store.
    pub rotindex: u16,
    /// A at the landing (ROTINDEX sum).
    pub a: u16,
    /// L after the LXCH: `rd15(old RCSFLAGS)`.
    pub l: u16,
    /// Landed Z (TCF TRYUORV 0o2753 raw).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `ALTERYZ` @b16:0o3002 (P-AXIS): `CA BIT1(0o4753 LIVE) / LXCH
/// RCSFLAGS(0o1262) / EXTEND / RXOR 1 / TS RCSFLAGS / MASK BIT1(0o4753
/// LIVE) / AD FOUR(0o4751 LIVE) / ADS ROTINDEX / TCF TRYUORV(0o2753)`.
/// ragc `rxor` on a non-Q channel: `A := se(oc(A) ^ (io & 0o77777))`; the
/// LXCH cell store is overwritten by the TS (the clamp stays dead on
/// se-shaped feeds). The `CA POLYTEMP` word after the TCF is a dead tail.
#[must_use]
pub fn alteryz(bit1_pool: u16, four_pool: u16, rcsflags: u16, rotindex: u16) -> AlteryzOut {
    let a1 = ca_cell(bit1_pool);
    let l = rd15(rcsflags); // LXCH: L := read_s16(cell), A untouched
    // ragc RXOR operand 1 is I/O CHANNEL_L (`read_io(0o1)` = the live L reg,
    // so the swap above feeds the XOR): `A := se(oc(A) ^ (L & 0o77777))`.
    let n = (overflow_correction(a1) & 0x7FFF) ^ (l & 0x7FFF);
    let a2 = sign_extend(n & 0x7FFF);
    let (a3, rcsflags, _sk) = ts_cell(a2); // clamp dead (se-shaped)
    let a4 = mask_mem(a3, bit1_pool);
    let a5 = ad_cell(a4, four_pool);
    let (a, rotindex) = ads_cell(a5, rotindex);
    AlteryzOut { rcsflags, rotindex, a, l, z: 0o02753, steps: 9 }
}

/// Output of [`selctsub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelctsubOut {
    /// POLYTEMP (0o1740) TS store.
    pub polytemp: u16,
    /// A at the boundary (ccs image).
    pub a: u16,
    /// Q (0o3236 parked by `TC Q` on the zero leg; else unchanged 0).
    pub q: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `SELCTSUB` @b17:0o3225 (Q,R-AXES): `INDEX ROTINDEX(one-shot) / CA
/// ALLJETS(windowed 0o3257+idx, LIVE) / INDEX NUMBERT(one-shot) / MASK
/// TYPEPOLY(windowed 0o3263+idx, LIVE) / TS POLYTEMP / MASK CH5MASK(0o1257)
/// / CCS A / TCF +2(0o3236) / TC Q`. ragc `ccs` on A: positive decrements
/// and runs the TCF (raw land 0o3236); zero skips it and runs `TC Q` (Q :=
/// own+1 = 0o3236, Z := raw operand 2); negative skips both (PC 0o3236);
/// -0 skips three (PC 0o3237). MASK output is se-shaped: the TS clamp is
/// structurally dead.
#[must_use]
pub fn selctsub(alljets_word: u16, typepoly_word: u16, ch5mask: u16) -> SelctsubOut {
    let a1 = ca_cell(alljets_word);
    let a2 = mask_mem(a1, typepoly_word);
    let (a3, polytemp, _sk) = ts_cell(a2); // clamp dead (mask-shaped feed)
    let a4 = mask_mem(a3, ch5mask);
    let (a, skip) = ccs4(a4); // CCS A: read_s16(REG_A) = raw A (se-shaped)
    let (q, z, steps) = match skip {
        0 => (0, 0o03236, 8u8),        // positive: TCF raw land
        1 => (0o03236, 0o00002, 8),    // zero: TC Q parks, Z := raw operand
        2 => (0, 0o03236, 7),          // negative: ccs PC lands 0o3236
        _ => (0, 0o03237, 7),          // -0: ccs PC lands 0o3237
    };
    SelctsubOut { polytemp, a, q, z, steps }
}

/// Output of [`jtlst`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JtlstOut {
    /// C(0o1465) NXT6ADR after both LXCHs.
    pub nxt6adr: u16,
    /// C(0o1466) (DXCH T6NEXT A-swap cell).
    pub t6next_lo: u16,
    /// C(0o1467) T6NEXT (DXCH L-swap cell).
    pub t6next: u16,
    /// C(0o1470) T6FURTHA (DXCH T6FURTHA A-swap cell).
    pub t6furtha: u16,
    /// C(0o1471) (DXCH T6FURTHA L-swap cell).
    pub t6furtha_hi: u16,
    /// C(0o31) TIME6 TS store.
    pub time6_store: u16,
    /// A at the boundary.
    pub a: u16,
    /// L at the boundary.
    pub l: u16,
    /// Landed Z (BZMF MIDORLST 0o3163 raw, or fall into 0o3152).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `JTLST` @b17:0o3143 (Q,R-AXES): `CS T6FURTHA(0o1470) / AD TIME6(0o31) /
/// EXTEND / BZMF MIDORLST(0o3163) / LXCH NXT6ADR / DXCH T6NEXT / DXCH
/// T6FURTHA / TS TIME6 / LXCH NXT6ADR`, falls through to 0o3152. ragc
/// `dxch` pair bias (`get_kaddr_ram() - 1`): T6NEXT swaps L<->C(0o1467)
/// then A<->C(0o1466); T6FURTHA swaps L<->C(0o1471) then A<->C(0o1470).
/// The final TS rides `rd15(old T6FURTHA)` (se-shaped: clamp dead).
#[must_use]
pub fn jtlst(t6furtha: u16, time6: u16, nxt6adr: u16, t6next_lo: u16, t6next: u16, t6furtha_hi: u16, l_seed: u16) -> JtlstOut {
    let a1 = cs_cell(t6furtha);
    let a2 = ad_cell(a1, time6);
    if bzmf_raw(a2) {
        return JtlstOut {
            nxt6adr, t6next_lo, t6next, t6furtha, t6furtha_hi,
            time6_store: time6, a: a2, l: l_seed, z: 0o03163, steps: 4,
        };
    }
    // LXCH NXT6ADR: L := read_s16(0o1465); cell := write_s16(L seed).
    let l1 = rd15(nxt6adr);
    let c1465_1 = wr15(l_seed);
    // DXCH T6NEXT (kaddr 0o1466): L<->C(0o1467), A<->C(0o1466).
    let l2 = wr15(rd15(t6next));
    let c1467 = wr15(l1);
    let a3 = rd15(t6next_lo);
    let c1466 = wr15(a2);
    // DXCH T6FURTHA (kaddr 0o1470): L<->C(0o1471), A<->C(0o1470).
    let l3 = wr15(rd15(t6furtha_hi));
    let c1471 = wr15(l2);
    let a4 = rd15(t6furtha);
    let c1470 = wr15(a3);
    // TS TIME6 (cell 0o31, clamp dead on the se-shaped swap).
    let (_a5, time6_store, _sk) = ts_cell(a4);
    // LXCH NXT6ADR again.
    let l = rd15(c1465_1);
    JtlstOut {
        nxt6adr: l3, // final LXCH stores the L3 swap value into 0o1465
        t6next_lo: c1466,
        t6next: c1467,
        t6furtha: c1470,
        t6furtha_hi: c1471,
        time6_store,
        a: a4,
        l,
        z: 0o03154,
        steps: 9,
    }
}

/// Output of [`z123comp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Z123CompOut {
    /// ROTSENSE (0o1737) TS store.
    pub rotstore: u16,
    /// MP operand fold cell `(0o71566 data 0o1566 + idx) & 0o1777`.
    pub foldcell: u16,
    /// TTOAXIS (0o1741) TS store.
    pub ttostore: u16,
    /// A at the boundary.
    pub a: u16,
    /// L after the MP.
    pub l: u16,
    /// Landed Z (BZMF +2 0o3574 raw, or TCF FULLTIME 0o3520 raw).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `Z123COMP` @b17:0o3561 (TJET_LAW): `CS ROTSENSE(0o1737) / TS ROTSENSE /
/// CAE EDOT(0o1427) / EXTEND / INDEX ADRSDIF2(one-shot) / MP 1/ANETX
/// (0o1566+idx) / TS TTOAXIS / AD -TJMAX(windowed 0o3773, LIVE) / EXTEND /
/// BZMF +2(0o3574) / TCF FULLTIME(0o3520) / RETURN`. The first TS clamp is
/// CS-fed (dead); the TTOAXIS TS rides the MP result and CAN arm — an
/// armed clamp skips the AD (3-word tail: EXT/BZMF land BZMF or TCF). The
/// BZMF leg lands the TCF word raw and the RETURN is never executed.
#[must_use]
pub fn z123comp(rotsense: u16, edot: u16, idx: u16, mp_word: u16, tjmax_word: u16) -> Z123CompOut {
    let a1 = cs_cell(rotsense);
    let (a2, rotstore, _sk1) = ts_cell(a1); // CS-fed: clamp dead
    let a3 = ca_cell(edot);
    let foldcell = (0o01566u16.wrapping_add(idx)) & 0o1777;
    let (a4, l) = mp_pair(a3, mp_word);
    // TS clamp structurally dead: mp_pair returns an `rd15` image (bit15 ==
    // bit14), so neither overflow band can arm; the AD always runs.
    let (a5, ttostore, _armed) = ts_cell(a4);
    let a6 = ad_cell(a5, tjmax_word);
    if bzmf_raw(a6) {
        Z123CompOut { rotstore, foldcell, ttostore, a: a6, l, z: 0o03574, steps: 10 }
    } else {
        Z123CompOut { rotstore, foldcell, ttostore, a: a6, l, z: 0o03520, steps: 11 }
    }
}

/// Output of [`formula2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formula2Out {
    /// C(0o1746) HH low cell after the DAS/DXCH chain.
    pub hh0: u16,
    /// C(0o1747) HH high cell after the chain.
    pub hh1: u16,
    /// A at the landing.
    pub a: u16,
    /// L (DV remainder) at the landing.
    pub l: u16,
    /// Landed Z (TCF RETURNTJ 0o3521 raw).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `FORMULA2` @b17:0o3546 (TJET_LAW): `EXTEND / DCA .00375A8(pair
/// 0o3771,0o3772 windowed LIVE) / DAS HH(k=0o1746 pair) / CAE
/// TTOAXIS(0o1741) / AD .1AT4(windowed 0o3762, LIVE) / DXCH HH / EXTEND /
/// DV HH(divisor 0o1746) / EXTEND / MP BIT14(0o4736 LIVE) / TCF
/// RETURNTJ(0o3521)`. ragc operand biases: DCA pair (get_kaddr-1, +1),
/// DAS/DXCH/DV pairs through `get_kaddr_ram - 1` -> the (0o1746, 0o1747)
/// pair. DV reads the divisor AFTER the DXCH wrote the denominator.
#[must_use]
pub fn formula2(hh0: u16, hh1: u16, tto: u16, dca0: u16, dca1: u16, at4_word: u16, bit14_pool: u16) -> Formula2Out {
    // EXT DCA (k = 0o3772-1): L := write_s16(read_s16(0o3772)); A := read_s16(0o3771).
    let l1 = wr15(rd15(dca1));
    let a1 = rd15(dca0);
    // DAS HH (pair 0o1746/0o1747): A/L clamped result, pair holds the DP sum.
    let (a2, l2, hh0_1, hh1_1) = das_pair(a1, l1, hh0, hh1);
    let _ = (a2, l2);
    // CAE TTOAXIS / AD .1AT4.
    let a3 = ca_cell(tto);
    let a4 = ad_cell(a3, at4_word);
    // DXCH HH: L<->C(0o1747), A<->C(0o1746).
    let l3 = wr15(rd15(hh1_1));
    let hh1_2 = wr15(rd15(l2)); // L after DAS is the raw 0/clamp write
    let a5 = rd15(hh0_1);
    let hh0_2 = wr15(a4);
    // EXT DV HH: divisor = read_s15(C(0o1746)) — the just-stored denominator.
    let (a6, l6) = dv_pair(a5, l3, hh0_2);
    // EXT MP BIT14.
    let (a7, l7) = mp_pair(a6, bit14_pool);
    Formula2Out { hh0: hh0_2, hh1: hh1_2, a: a7, l: l7, z: 0o03521, steps: 11 }
}

/// Output of [`aftertj`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AftertjOut {
    /// A at the landing (last MASK/CA image).
    pub a: u16,
    /// Landed Z (DOROTAT 0o2772, XTRANS 0o3112 raw, or fall into 0o2756+12).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `AFTERTJ` @b17:0o2756 (Q,R-AXES): `CA FLAGWRD5(0o101) / MASK
/// SNUFFBIT(0o4737 LIVE) / EXTEND / BZF DOROTAT(0o2772) / CS
/// FLGWRD10(0o106) / MASK APSFLBIT(0o4737 LIVE) / EXTEND / BZF
/// DOROTAT(0o2772) / CA DAPBOOLS(0o111) / MASK DRIFTBIT(0o4744 LIVE) /
/// EXTEND / BZF XTRANS(0o3112)`, falls through to 0o2772 (DOROTAT — the
/// root's words run 0o2756..=0o2771). Every BZF lands raw (no Q park); the
/// fall-through word is pinned, never executed.
#[must_use]
pub fn aftertj(flagwrd5: u16, flgwrd10: u16, dapbools: u16, mask_pool: u16, drift_pool: u16) -> AftertjOut {
    let a1 = mask_mem(ca_cell(flagwrd5), mask_pool);
    if bzf_raw(a1) {
        return AftertjOut { a: a1, z: 0o02772, steps: 4 };
    }
    let a2 = mask_mem(cs_cell(flgwrd10), mask_pool);
    if bzf_raw(a2) {
        return AftertjOut { a: a2, z: 0o02772, steps: 8 };
    }
    let a3 = mask_mem(ca_cell(dapbools), drift_pool);
    if bzf_raw(a3) {
        AftertjOut { a: a3, z: 0o03112, steps: 12 }
    } else {
        // all three tests pass through: PC falls into 0o2772, the DOROTAT
        // word (pinned in the diff test, never executed).
        AftertjOut { a: a3, z: 0o02772, steps: 12 }
    }
}

// --- sw-40 real-logic batch 9: KALCMANU b22 / AOSTASK b20 / IMU b37 /
//     ALARM_AND_ABORT + SERVICE_ROUTINES fixed-bank roots -------------------

/// Output of [`endroll`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndrollOut {
    /// CDUXD (cell 0o1634) TS store: `rd15(CPHI)` image.
    pub cduxd: u16,
    /// OMEGAPD/DELDCDU/DELPEROR stores (all the ZERO-pool image).
    pub zero_store: u16,
    /// A at the landing (ZERO pool image).
    pub a: u16,
    /// Landed Z (fall-through into 0o3234, the next section first word).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `ENDROLL` @b22:0o3226 (KALCMANU_STEERING): `CA CPHI(0o321) / TS CDUXD
/// (0o1634) / CAF ZERO(0o4755 LIVE) / TS OMEGAPD(0o1642) / TS
/// DELDCDU(0o1637) / TS DELPEROR(0o1274)`, falls through to 0o3234. All TS
/// feeds are se-shaped: clamps structurally dead, single path.
#[must_use]
pub fn endroll(cphi: u16, zero_pool: u16) -> EndrollOut {
    let a1 = ca_cell(cphi);
    let (a2, cduxd, _sk) = ts_cell(a1);
    let _ = a2;
    let a3 = ca_cell(zero_pool);
    let (_a4, zero_store, _sk2) = ts_cell(a3);
    EndrollOut { cduxd, zero_store, a: a3, z: 0o03234, steps: 6 }
}

/// Output of [`manustop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManustopOut {
    /// Six zero-rate stores (DELDCDU2/OMEGARD/DELREROR/DELDCDU1/OMEGAQD/
    /// DELQEROR, cells 0o1641/0o1644/0o1276/0o1640/0o1643/0o1275).
    pub zero_store: u16,
    /// CDUZD (0o1636) store: CPSI image.
    pub cduzd: u16,
    /// CDUYD (0o1635) store: CTHETA image.
    pub cduyd: u16,
    /// A at the landing (CTHETA image).
    pub a: u16,
    /// Landed Z (fall-through into ENDROLL @0o3226).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `MANUSTOP` @b22:0o3213 (KALCMANU_STEERING): `CAF ZERO(0o4755 LIVE) / TS
/// DELDCDU2 / TS OMEGARD / TS DELREROR / TS DELDCDU1 / TS OMEGAQD / TS
/// DELQEROR / CA CPSI(0o323) / TS CDUZD / CA CTHETA(0o322) / TS CDUYD`,
/// falls through to ENDROLL @0o3226. Clamps dead (se-shaped feeds).
#[must_use]
pub fn manustop(cpsi: u16, ctheta: u16, zero_pool: u16) -> ManustopOut {
    let a0 = ca_cell(zero_pool);
    let (_a1, zero_store, _sk) = ts_cell(a0);
    let a2 = ca_cell(cpsi);
    let (_a3, cduzd, _sk2) = ts_cell(a2);
    let a4 = ca_cell(ctheta);
    let (_a5, cduyd, _sk3) = ts_cell(a4);
    ManustopOut { zero_store, cduzd, cduyd, a: a4, z: 0o03226, steps: 11 }
}

/// Output of [`skipdb2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipdb2Out {
    /// ANET (cell 0o157) TS store (`wr15` of the double AD, clamp-masked
    /// when the TS arms).
    pub anet: u16,
    /// A at the landing (AD-sum image).
    pub a: u16,
    /// True when the raw-A double AD armed the TS clamp (0xC000 band).
    pub clamp: bool,
    /// Landed Z (fall-through 0o3466, or 0o3467 when the clamp skipped the
    /// section end one word further).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `SKIPDB2` @b20:0o3462 (AOSTASK_AND_AOSJOB): `CA ABSAOS(0o162) / AD
/// 1JACCU(0o1533) / AD 1JACCU / TS ANET(0o157)`, falls through to 0o3466.
/// The double AD can leave A in the positive-overflow band; the ragc `ts`
/// then stores `oc(A)` (bit-14 band masked out), clamps A to +1/-2 and
/// skips the following word, landing at 0o3467.
#[must_use]
pub fn skipdb2(absaos: u16, jac: u16) -> Skipdb2Out {
    let a1 = ca_cell(absaos);
    let a2 = ad_cell(a1, jac);
    let a3 = ad_cell(a2, jac);
    let (a4, anet, sk) = ts_cell(a3);
    Skipdb2Out {
        anet,
        a: a4,
        clamp: sk,
        z: if sk { 0o03467 } else { 0o03466 },
        steps: 4,
    }
}

/// Output of [`guess1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guess1Out {
    /// TORQNDX / TORQNDX+1 (cells 0o1440/0o1441) stores: POSMAX image.
    pub torqndx: u16,
    /// LOSVEC (cell 0o1413) store: CDUX image.
    pub losvec: u16,
    /// A at the landing (CDUX image).
    pub a: u16,
    /// Q parked by `TC ESTIMS` (own+1 = 0o2263).
    pub q: u16,
    /// Landed Z (raw ESTIMS cell 0o2500).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `GUESS1` @b37:0o2255 (IMU_PERFORMANCE_TESTS_2, plain FBANK window):
/// `CAF POSMAX(0o4733 LIVE) / TS TORQNDX / TS TORQNDX+1 / CA CDUX(0o32 —
/// ragc SPECIAL-reg cell, live view) / TS LOSVEC / TC ESTIMS(0o2500)`.
/// The TC parks own+1 into Q and lands the raw operand cell; the ESTIMS
/// entry word is pinned, never executed. Clamps dead (se-shaped feeds).
#[must_use]
pub fn guess1(posmax_pool: u16, cdux: u16) -> Guess1Out {
    let a1 = ca_cell(posmax_pool);
    let (_a2, torqndx, _sk) = ts_cell(a1);
    let a3 = ca_cell(cdux);
    let (_a4, losvec, _sk2) = ts_cell(a3);
    Guess1Out { torqndx, losvec, a: a3, q: 0o02263, z: 0o02500, steps: 6 }
}

/// Output of [`abort2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abort2Out {
    /// ALMCADR (cell 0o1363) store: `wr15(raw A seed)`.
    pub almcadr: u16,
    /// Folded CAF cell `q & 0o7777` (INDEX Q one-shot); 0 on the
    /// clamp-skipped leg (the CAF ran unindexed at cell 0 = A).
    pub fold_cell: u16,
    /// A at the landing (folded CA image, or the clamp image on the
    /// skipped leg).
    pub a: u16,
    /// Q parked by `TC BORTENT` (own+1 = 0o5650).
    pub q: u16,
    /// Landed Z (raw BORTENT cell 0o5574 on both legs).
    pub z: u16,
    /// Executed instruction count (4, or 3 when the TS clamp skipped the
    /// INDEX).
    pub steps: u8,
}

/// `ABORT2` @fixed2:0o5644 (ALARM_AND_ABORT): `TS ALMCADR(0o1363) / INDEX
/// Q(one-shot) / CAF 0 / TC BORTENT(0o5574)`. Raw-A entry: an armed TS
/// clamp (ragc arms on `A & 0xC000 in {0x4000, 0x8000}`, clamps A to +1 /
/// -2 raw and skips the INDEX) makes the `CAF 0` read cell 0 = A itself.
/// Not skipped: the folded `CAF` operand is `q & 0o7777`, and ragc reads
/// the live cell through the `se` port. Store rides `oc(raw A)` (both arm
/// bands mask to 0).
#[must_use]
pub fn abort2(a_seed: u16, q_in: u16, fold_word: u16) -> Abort2Out {
    let (a1, almcadr, sk) = ts_cell(a_seed);
    if sk {
        // CAF 0 -> read_s16(cell 0) = raw A: the clamp image survives.
        Abort2Out { almcadr, fold_cell: 0, a: a1, q: 0o05650, z: 0o05574, steps: 3 }
    } else {
        let a = ca_cell(fold_word);
        Abort2Out { almcadr, fold_cell: s15_idx(0o030000, q_in) & 0o7777, a, q: 0o05650, z: 0o05574, steps: 4 }
    }
}

/// Output of [`bothabrt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BothabrtOut {
    /// ITEMP1 (cell 0o61) store: `wr15(raw A seed)`.
    pub itemp1: u16,
    /// Folded CAF cell `q & 0o7777` (INDEX Q one-shot); 0 when skipped.
    pub fold_cell: u16,
    /// L after the `TS L`: the ragc `write_s16` oc-store of A (clamped
    /// image on the skipped leg).
    pub l: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (TCF CHKFAIL1 0o5603 raw, no Q park, both legs).
    pub z: u16,
    /// Executed instruction count (5, or 4 when the clamp skipped INDEX).
    pub steps: u8,
}

/// `BOTHABRT` @fixed2:0o5711 (ALARM_AND_ABORT): `TS ITEMP1(0o61) / INDEX
/// Q(one-shot) / CAF 0 / TS L(0o1) / TCF CHKFAIL1(0o5603)`. Same
/// raw-A-clamp / INDEX-fold split as [`abort2`]; `TS L` stores through the
/// oc port, `TCF` ignores A and lands the raw operand cell.
#[must_use]
pub fn bothabrt(a_seed: u16, q_in: u16, fold_word: u16) -> BothabrtOut {
    let (a1, itemp1, sk) = ts_cell(a_seed);
    let (a, fold_cell, steps) = if sk {
        (a1, 0u16, 4u8)
    } else {
        (ca_cell(fold_word), s15_idx(0o030000, q_in) & 0o7777, 5u8)
    };
    let l = wr15(a); // TS L (write_s16 through the oc port)
    BothabrtOut { itemp1, fold_cell, l, a, z: 0o05603, steps }
}

/// Output of [`whimper`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhimperOut {
    /// BRUPT (cell 0o17) TS store: the `TWO + Z` sum image.
    pub brupt: u16,
    /// A at the landing (BRUPT sum).
    pub a: u16,
    /// Landed Z: `C(0o15) - 1` masked 0o7777 (ragc `resume` shadow read).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `WHIMPER` @fixed2:0o5634 (ALARM_AND_ABORT): `CA TWO(0o4752 LIVE) / AD
/// Z(cell 5) / TS BRUPT(0o17) / RESUME`. `AD Z` adds the LIVE Z register
/// (PC = own+1 during the AD = 0o5636 at this fixed position), so BRUPT
/// always ends up 0o5640 and the TS clamp is structurally dead. `RESUME`
/// lands PC := C(0o15)-1 (ragc REG_PC_SHADOW, 12-bit write mask); the
/// trailing `TC POSTJUMP / CADR ENEMA` words are the dead tail behind the
/// landing (pinned, never executed).
#[must_use]
pub fn whimper(two_pool: u16, zrupt: u16) -> WhimperOut {
    let a1 = ca_cell(two_pool);
    let a2 = ad_cell(a1, 0o05636); // AD Z: live PC image during this step
    let (a, brupt, _sk) = ts_cell(a2); // clamp dead: 2 + 0o5636 in-band
    WhimperOut { brupt, a, z: (zrupt.wrapping_sub(1)) & 0o7777, steps: 4 }
}

/// Output of [`comflag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComflagOut {
    /// Folded TS store cell `(0o4074 + C(ITEMP1))` through the 11-bit
    /// `get_kaddr_ram` mask -> `(0o74 + idx) & 0o1777`.
    pub fold_cell: u16,
    /// Store into the fold cell (`wr15(A)`; clamp image when armed).
    pub store: u16,
    /// ITEMP3 (cell 0o63) after the LXCH swap: `wr15(L seed)`.
    pub itemp3: u16,
    /// L after the LXCH (`rd15(C(0o63))`); unchanged raw seed when the
    /// clamp skipped the LXCH.
    pub l: u16,
    /// A at the landing (seed or clamp image: LXCH moves L, not A).
    pub a: u16,
    /// Q parked by `TC L` (own+1 = 0o5516).
    pub q: u16,
    /// Landed Z: TC raw-lands the operand cell 0o1 (the L cell itself,
    /// ragc-style, not its contents).
    pub z: u16,
    /// Executed instruction count (5, or 4 when the clamp skipped LXCH).
    pub steps: u8,
}

/// `COMFLAG` @fixed2:0o5511 (SERVICE_ROUTINES): `INDEX ITEMP1(one-shot) /
/// TS FLAGWRD0+idx (word 0o54074 folded, 11-bit kaddr) / LXCH ITEMP3(0o63) /
/// RELINT / TC L`. Raw-A entry: an armed clamp clamps A, stores through oc
/// and skips the LXCH (L/ITEMP3 then keep their seeds). `TC L` parks
/// own+1 in Q and raw-lands PC on cell 1 (next fetch would decode the L
/// contents — the landing cell IS the L register, asserted via `l`).
#[must_use]
pub fn comflag(idx: u16, a_seed: u16, l_seed: u16, itemp3_word: u16) -> ComflagOut {
    let (a, store, sk) = ts_cell(a_seed);
    let fold_cell = s15_idx(0o054074, idx) & 0o1777;
    let (itemp3, l, steps) = if sk {
        (itemp3_word, l_seed, 4u8)
    } else {
        (wr15(l_seed), rd15(itemp3_word), 5u8)
    };
    ComflagOut { fold_cell, store, itemp3, l, a, q: 0o05516, z: 0o00001, steps }
}

// ---------------------------------------------------------------------------
// sw-41 real-logic tier batch 10 (Luminary 131): COARSERR AUG2 (IMU mode
// switching), LATVPOS (landing analog displays), DBONE (AOSTASK), CHANG2
// (EXECUTIVE fixed bank 2), ONEPIPA (IMU compensation), CDUTRIGS (PFS).
// ---------------------------------------------------------------------------

/// Output of [`coarserr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoarserrOut {
    /// A after the double-precision-free `AD COARSTOL` (raw ones-complement).
    pub a: u16,
    /// Q parked by `TC ALARM` (own+1 = 0o3105); 0 on the BZMF branch leg
    /// (the vectors seed Q clear).
    pub q: u16,
    /// Landed Z: ALARM entry 0o5567 (fall-through leg) or CORSCHK2 0o3076.
    pub z: u16,
    /// True when the extended `BZMF` branched (raw A not in 1..=0x7FFF).
    pub branch: bool,
    /// Executed instruction count (EXTEND counts one).
    pub steps: u8,
}

/// `COARSERR` @b7:0o3101 (IMU_MODE_SWITCHING_ROUTINES): `AD
/// COARSTOL(0o3107 window cell, live rope word 0o77511) / EXTEND / BZMF
/// CORSCHK2(0o3076) / TC ALARM(0o5567)`. ragc extended `bzf` branches on raw
/// A outside 1..=0x7FFF (zero, -0, negative); the branch landing words are
/// pinned, never executed. `TC ALARM` parks own+1 into Q and raw-lands the
/// fixed-bank ALARM entry.
#[must_use]
pub fn coarserr(a_seed: u16, coarstol_word: u16) -> CoarserrOut {
    let a = ad_cell(a_seed, coarstol_word);
    let branch = !(a > 0 && a < 0x8000);
    if branch {
        CoarserrOut { a, q: 0, z: 0o03076, branch, steps: 3 }
    } else {
        CoarserrOut { a, q: 0o03105, z: 0o05567, branch, steps: 4 }
    }
}

/// Output of [`latvpos`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatvposOut {
    /// Folded CS operand cell `(0o41700 + C(ITEMP5))` through the 12-bit
    /// data mask: `(0o1700 + C(ITEMP5)) & 0o7777` (the symtab says LATVEL
    /// 0o3700 but the rope word's k field is 0o1700 — word truth wins).
    pub fold_cell: u16,
    /// A after `CS` (complement through the se port, raw).
    pub a: u16,
    /// Landed Z: LVMINLM 0o3017 (branch) or the `TCF +5` cell 0o2771.
    pub z: u16,
    /// True when the extended `BZMF` branched (CS left A outside 1..=0x7FFF:
    /// cell >= 0 complements to negative, +/-0 complement to -0/zero).
    pub branch: bool,
    /// Executed instruction count (EXTEND counts one).
    pub steps: u8,
}

/// `LATVPOS` @b21:0o2760 (LANDING_ANALOG_DISPLAYS): `INDEX ITEMP5(0o65) /
/// CS LATVEL(0o1700, INDEX-folded) / EXTEND / BZMF LVMINLM(0o3017) / TCF
/// +5(0o2771)`. One-shot INDEX fold (no preceding TS touches 0o65); the
/// complement flips the sign test: non-negative cells BRANCH to LVMINLM,
/// strictly negative cells fall through to the relative `TCF`.
#[must_use]
pub fn latvpos(idx: u16, cell_word: u16) -> LatvposOut {
    let fold_cell = s15_idx(0o041700, idx) & 0o7777;
    let a = cs_cell(cell_word);
    let branch = !(a > 0 && a < 0x8000);
    if branch {
        LatvposOut { fold_cell, a, z: 0o03017, branch, steps: 4 }
    } else {
        LatvposOut { fold_cell, a, z: 0o02771, branch, steps: 5 }
    }
}

/// Output of [`dbone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DboneOut {
    /// Store into `DBB1 + C(SIGNAOS)` (11-bit kaddr after the fold):
    /// `wr15(raw A seed)`.
    pub store1: u16,
    /// Store into `DBB3 - C(SIGNAOS)` (second INDEX fold).
    pub store2: u16,
    /// First folded store cell `(0o54143 + C(0o163)) & 0o1777`.
    pub fold1: u16,
    /// Second folded store cell `(0o54146 + C(0o164)) & 0o1777`.
    pub fold2: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z (fall-through 0o3376).
    pub z: u16,
    /// True when the first raw-A `TS` armed the clamp (then it skips
    /// `CA DBVAL2` and both stores carry the clamp path).
    pub clamp: bool,
    /// Executed instruction count (5, or 4 when the clamp skipped the CA).
    pub steps: u8,
}

/// `DBONE` @b20:0o3371 (AOSTASK_AND_AOSJOB): `INDEX SIGNAOS(0o163) / TS
/// DBB1(0o143) / CA DBVAL2(0o114) / INDEX -SIGNAOS(0o164) / TS DBB3(0o146)`,
/// falls through to 0o3376. Two one-shot INDEX folds; the raw-A entry makes
/// the first `TS` clamp live — clamped, it skips `CA DBVAL2` so the second
/// store repeats the clamp image instead of the DBVAL2 value. Fold sums stay
/// class-5 for seeds below 0o455 (larger idx re-decodes: issue #20 class,
/// out of scope, seeds constrained in the vectors).
#[must_use]
pub fn dbone(a_seed: u16, signaos: u16, neg_signaos: u16, dbval2: u16) -> DboneOut {
    let (a1, store1, clamp) = ts_cell(a_seed);
    let fold1 = s15_idx(0o054143, signaos) & 0o1777;
    let fold2 = s15_idx(0o054146, neg_signaos) & 0o1777;
    let a2 = if clamp { a1 } else { ca_cell(dbval2) };
    let (a, store2, _sk) = ts_cell(a2);
    DboneOut {
        store1,
        store2,
        fold1,
        fold2,
        a,
        z: 0o03376,
        clamp,
        steps: if clamp { 4 } else { 5 },
    }
}

/// Output of [`chang2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chang2Out {
    /// L after `TS L`: oc store of the CS image (clamp structurally dead on
    /// a CS-fed A).
    pub l: u16,
    /// BB cell 0o6 readback after `TS BBANK`: `(store & 0x7C00) | ebank`.
    pub bb: u16,
    /// EB cell 0o3 readback after `TS BBANK`: `(store & 7) << 8`.
    pub eb: u16,
    /// A at the landing (`CAF EXECBANK` image).
    pub a: u16,
    /// Landed Z: `TCF CHANJOB-1` raw-lands 0o2706 through the NEW fbank
    /// window (bank 1: the pin word there is 0o30165).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `CHANG2` @fixed2:0o5126 (EXECUTIVE): `CS LOC(0o164) / TS L(0o1) / CAF
/// EXECBANK(0o5163 live fixed cell) / TS BBANK(0o6) / TCF CHANJOB-1`. The
/// BBANK store is a PORT: it moves BOTH bank windows (FBANK cell 4 :=
/// store & 0x7C00, EBANK := store & 7) and the trailing `TCF` lands through
/// the remapped window. CS/CAF feeds leave A se-shaped: both `TS` clamps
/// structurally dead.
#[must_use]
pub fn chang2(loc_word: u16, execbank_word: u16) -> Chang2Out {
    let a1 = cs_cell(loc_word);
    let l = wr15(a1);
    let a2 = ca_cell(execbank_word);
    let store = wr15(a2);
    Chang2Out {
        l,
        bb: (store & 0x7C00) | (store & 7),
        eb: (store & 7) << 8,
        a: a2,
        z: 0o02706,
        steps: 5,
    }
}

/// Output of [`onepipa`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnepipaOut {
    /// MODE (cell 0o163) store: `wr15(A after XCH EBANK)` — the old EBANK
    /// cell image (0 in the harness), not the CAF value (that goes the
    /// other way, INTO the EBANK cell).
    pub mode: u16,
    /// A at the landing (`CCS` band image).
    pub a: u16,
    /// Landed Z: both `TCF +3` and `TCF +2` decode data 0o3300; the
    /// negative leg runs `TCF IRIG1` -> 0o3361; the -0 leg PC+3 lands
    /// 0o3300 without running any TCF.
    pub z: u16,
    /// CCS leg: 0 positive (A--), 1 zero (A:=0, skip one), 2 negative
    /// (A := (^A)-1, skip two), 3 minus-zero (A:=0, straight land).
    pub leg: u8,
    /// Executed instruction count (5, or 4 on the minus-zero leg).
    pub steps: u8,
}

/// `1/PIPA` @b6:0o3271 (IMU_COMPENSATION_PACKAGE): `CAF LGCOMP(0o3537
/// window ROM live) / XCH EBANK / TS MODE(0o163) / CCS GCOMPSW(0o1477) /
/// TCF +3 / TCF +2 / TCF IRIG1(0o3361)`. The `XCH` swaps the CAF value into
/// the EBANK register (window base moves — GCOMPSW at 0o1477 sits INSIDE the
/// EBANK window, so the harness seeds it through the post-XCH window and
/// feeds the live value back) and old-EBANK(0) into A, arming the `CCS`
/// scan on the cell: ragc `ccs` zero skips one, -0 (0xFFFF through se)
/// lands PC+3 directly, positive decrements A, negative complements.
#[must_use]
pub fn onepipa(lgcomp_word: u16, gcompsw: u16) -> OnepipaOut {
    let a1 = ca_cell(lgcomp_word);
    let _ = a1; // goes into the EBANK cell through the XCH (bank port, transient)
    let a2 = 0u16; // A := old EBANK cell image (se(0) in the harness)
    let mode = wr15(a2);
    let (a, skip) = ccs4(rd15(gcompsw));
    match skip {
        0 => OnepipaOut { mode, a, z: 0o03300, leg: 0, steps: 5 },
        1 => OnepipaOut { mode, a, z: 0o03300, leg: 1, steps: 5 },
        2 => OnepipaOut { mode, a, z: 0o03361, leg: 2, steps: 5 },
        _ => OnepipaOut { mode, a: 0, z: 0o03300, leg: 3, steps: 4 },
    }
}

/// Output of [`cdutrigs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CdutrigsOut {
    /// Common store image `wr15(ca_cell(...))` (all three CDU words).
    pub store: u16,
    /// A at the landing (CDUZ image).
    pub a: u16,
    /// Landed Z (fall-through 0o3557, pinned).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `CDUTRIGS` @b23:0o3551 (POWERED_FLIGHT_SUBROUTINES): `CA CDUX(0o32) / TS
/// CDUSPOT+4(0o771) / CA CDUY(0o33) / TS CDUSPOT(0o765) / CA CDUZ(0o34) / TS
/// CDUSPOT+2(0o767)`. CDUX/Y/Z live in ragc's SPECIAL-reg window 0o32..0o60:
/// seeds are invisible, the harness feeds the LIVE `read()` views (0 on a
/// fresh machine). CA feeds leave A se-shaped: all three `TS` clamps dead.
#[must_use]
pub fn cdutrigs(cdux: u16, cduy: u16, cduz: u16) -> CdutrigsOut {
    let _s1 = wr15(ca_cell(cdux));
    let _s2 = wr15(ca_cell(cduy));
    let a = ca_cell(cduz);
    let store = wr15(a);
    CdutrigsOut { store, a, z: 0o03557, steps: 6 }
}

/// Output of [`aug2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aug2Out {
    /// Folded TS store cell `(0o55400 + C(ITEMP1)) & 0o1777` — an EBANK
    /// window cell (0o1400-0o1577), visible through the window.
    pub fold_cell: u16,
    /// Store into the fold cell: `wr15(raw A seed)` (clamp image masked).
    pub store: u16,
    /// A after `ADS GYROCMD`: sum of the CAF/clamp image with the LIVE
    /// GYROCMD(0o47, SPECIAL-reg window: read OK, store invisible).
    pub a: u16,
    /// Landed Z: `TCF AUG3` raw operand 0o3541 (pinned, no Q park).
    pub z: u16,
    /// True when the raw-A `TS` clamp armed (skips `CAF BIT14`).
    pub clamp: bool,
    /// Executed instruction count (5, or 4 when the clamp skipped the CAF).
    pub steps: u8,
}

/// `AUG2` @b7:0o3570 (IMU_MODE_SWITCHING_ROUTINES): `INDEX ITEMP1(0o61) /
/// TS 1400(folded, EBANK window) / CAF BIT14(0o4736 live pool cell) / ADS
/// GYROCMD(0o47, SPECIAL window) / TCF AUG3(0o3541)`. The clamp leg skips
/// the CAF: A enters `ADS` as the +1/-2 clamp image. The `ADS` store into
/// the SPECIAL window is invisible (ragc quirk); only the A sum is asserted.
#[must_use]
pub fn aug2(a_seed: u16, itemp1: u16, bit14: u16, gyro: u16) -> Aug2Out {
    let (a1, store, clamp) = ts_cell(a_seed);
    let fold_cell = s15_idx(0o055400, itemp1) & 0o1777;
    let a_in = if clamp { a1 } else { ca_cell(bit14) };
    let (a, _ads_store) = ads_cell(a_in, gyro); // 0o47 store invisible
    Aug2Out { fold_cell, store, a, z: 0o03541, clamp, steps: if clamp { 4 } else { 5 } }
}

// --- sw-42 real-logic batch 11 (sweep42_differential.rs) ------------------

/// ragc `msu` memory-operand form (`instr::arith::msu`, MSU15 leg):
/// `aval := oc(A) & 0x7FFF`, `kval := !(C(k) & 0o77777)` (memory reads are
/// raw-masked; overflow_correction is REG_A/REG_Q only), `res := (kval + 1 +
/// aval) & 0o77777`, and when bit 14 (0o40000) is set `res := (res +
/// 0o77777) & 0o77777` (the ragc 15-bit end-around leg); A := se(res).
/// L is untouched.
#[inline]
fn msu15(a: u16, cell_raw: u16) -> u16 {
    let aval = overflow_correction(a) & 0x7FFF;
    let kval = (!(cell_raw & 0o77777)) & 0o77777;
    let mut res = (kval + 1 + aval) & 0o77777;
    if res & 0o40000 != 0 {
        res = (res + 0o77777) & 0o77777;
    }
    rd15(res)
}

/// Output of [`cdu360`] (rope label `360-CDU`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cdu360Out {
    /// A at the landing: the masked value (branch arm) or the computed
    /// 360-minus-angle sum (fall-through arm).
    pub a: u16,
    /// New C(MPAC) — only the fall-through arm stores (`wr15`).
    pub mpac: u16,
    /// Landed Z: `TC Q` cell 0o2634 on BOTH arms (4 vs 7 steps).
    pub z: u16,
    /// True when the extended `BZF` branched (A raw 0 or 0xFFFF).
    pub branch: bool,
    /// Executed instruction count (EXTEND counts one).
    pub steps: u8,
}

/// `360-CDU` @b40(superbank row 32):0o2625 (PINBALL_GAME): `CA MPAC / MASK
/// POSMAX(0o4733 pool) / EXTEND / BZF 360-CDUE(0o2634) / CS MPAC / AD
/// ONE(0o4753 pool) / TS MPAC / (360-CDUE) TC Q`. MASK is the read_s15
/// (`oc & 0x7FFF`) port; `POSMAX = 0o37777` masks A to its 14 magnitude
/// bits, so A = 0o40000 masks to +0 and BRANCHES.
#[must_use]
pub fn cdu360(mpac: u16, posmax: u16, one: u16) -> Cdu360Out {
    let a1 = rd15(mpac);
    let a2 = mask_mem(a1, posmax);
    let branch = bzf_raw(a2);
    if branch {
        Cdu360Out { a: a2, mpac, z: 0o02634, branch, steps: 4 }
    } else {
        let a3 = cs_cell(mpac);
        let a4 = s16a(a3, rd15(one));
        Cdu360Out { a: a4, mpac: wr15(a4), z: 0o02634, branch, steps: 7 }
    }
}

/// Output of [`rotorque`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotorqueOut {
    /// Final A (upper word of the JACCQ product, sign-extended).
    pub a: u16,
    /// Final L (lower word of the JACCQ product).
    pub l: u16,
    /// C(JETRATER) 0o1746: `TS` of the first MP upper word.
    pub jetr: u16,
    /// C(JETRATEQ) 0o1745: `TS` of the second MP upper word.
    pub jetq: u16,
    /// Landed Z: `TCF BACKP` raw operand 0o2316.
    pub z: u16,
    /// Executed instruction count (always 11, no branches).
    pub steps: u8,
}

/// `ROTORQUE` @b16:0o3722 (KALMAN_FILTER): `CA DAPTEMP2 / AD DAPTEMP3 /
/// EXTEND / MP 1JACCR / TS JETRATER / CS DAPTEMP3 / AD DAPTEMP2 / EXTEND /
/// MP 1JACCQ / TS JETRATEQ / TCF BACKP`. Straight-line DP product chain;
/// the `MP` products sign-extend their upper word into A (`write_s15`),
/// so a `TS` clamp can never arm.
#[must_use]
pub fn rotorque(d2: u16, d3: u16, jaccr: u16, jaccq: u16) -> RotorqueOut {
    let a1 = rd15(d2);
    let a2 = s16a(a1, rd15(d3));
    let (a3, _l3) = mp_pair(a2, jaccr);
    let jetr = wr15(a3);
    let a4 = cs_cell(d3);
    let a5 = s16a(a4, rd15(d2));
    let (a6, l6) = mp_pair(a5, jaccq);
    let jetq = wr15(a6);
    RotorqueOut { a: a6, l: l6, jetr, jetq, z: 0o02316, steps: 11 }
}

/// Output of [`smalltju`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmalltjuOut {
    /// Folded `XCH TJP` k field: `(0o57524 + C(DAPTEMP6))` end-around,
    /// `& 0o7777`; the engine reads the low-alias cell `fold & 0o1777`.
    pub fold: u16,
    /// What the `XCH` leaves in the folded TJP cell (`wr15` of the CAF).
    pub tjp_store: u16,
    /// Final A: `CA L` copies the MP lower word through `se`.
    pub a: u16,
    /// Final L: lower word of `MP ELEVEN`.
    pub l: u16,
    /// Landed Z: `TCF LOOPRATE` raw operand 0o3674.
    pub z: u16,
    /// Executed instruction count (always 7).
    pub steps: u8,
}

/// `SMALLTJU` @b16:0o3713 (KALMAN_FILTER): `CA ZERO(0o4755 pool) / INDEX
/// DAPTEMP6(0o1743) / XCH TJP(0o1524+idx) / EXTEND / MP ELEVEN(0o4760
/// pool) / CA L / TCF LOOPRATE`. One-shot INDEX fold; the `XCH` zeroes the
/// indexed TJP slot and steals its value, `MP ELEVEN` keeps the LOW word
/// (L) for the `CA L`.
#[must_use]
pub fn smalltju(zero_pool: u16, idx: u16, tjp_word: u16, eleven_pool: u16) -> SmalltjuOut {
    let a1 = rd15(zero_pool);
    let fold = s15_idx(0o057524, idx) & 0o7777;
    let (a2, tjp_store) = xch_cell(a1, tjp_word);
    let (_a3, l3) = mp_pair(a2, eleven_pool);
    let a4 = rd15(l3);
    SmalltjuOut { fold, tjp_store, a: a4, l: l3, z: 0o03674, steps: 7 }
}

/// Output of [`calcperr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalcperrOut {
    /// Final A: `XCH PERROR` leaves C(PERROR) sign-extended.
    pub a: u16,
    /// L: lower word of the surviving `MP M11` product (MSU/AD/ADS are
    /// single-precision and never touch L).
    pub l: u16,
    /// Final C(E) 0o1751: the `ADS E` store (`wr15` of the sum).
    pub e: u16,
    /// Final C(PERROR) 0o1464: the `XCH` store of the `ADS` result.
    pub perror: u16,
    /// Parked Q: `TC Q` parks own+1 = 0o3467.
    pub q: u16,
    /// Landed Z: `TC Q` raw operand 0o2.
    pub z: u16,
    /// Executed instruction count (always 13).
    pub steps: u8,
}

/// `CALCPERR` @b16:0o3452 (P-AXIS_RCS_AUTOPILOT): `CA CDUY(0o33) / EXTEND /
/// MSU CDUYD(0o1635) / EXTEND / MP M11(0o1414) / XCH E(0o3751 -> alias
/// 0o1751) / CA CDUX(0o32) / EXTEND / MSU CDUXD(0o1634) / AD DELPEROR / ADS
/// E / XCH PERROR(0o3464 -> alias 0o1464) / TC Q`. CDUX/CDUY are ragc's
/// special-window cells: seed-impossible, feed the live `read()` views.
/// `XCH`/`ADS` use the 11-bit `get_kaddr_ram` field; AgcRam aliases their
/// stores back into the low window slot.
#[must_use]
pub fn calcperr(
    cduy: u16,
    cduyd: u16,
    m11: u16,
    cdux: u16,
    cduxd: u16,
    delperor: u16,
    e_seed: u16,
    perror_seed: u16,
) -> CalcperrOut {
    let a1 = rd15(cduy);
    let a2 = msu15(a1, cduyd);
    let (a3, l3) = mp_pair(a2, m11);
    let (_a4, e1) = xch_cell(a3, e_seed);
    let a5 = rd15(cdux);
    let a6 = msu15(a5, cduxd);
    let a7 = s16a(a6, rd15(delperor));
    let (a8, e2) = ads_cell(a7, e1); // E cell now holds the XCH store e1
    let (a9, perr) = xch_cell(a8, perror_seed);
    CalcperrOut { a: a9, l: l3, e: e2, perror: perr, q: 0o03467, z: 0o000002, steps: 13 }
}

/// Output of [`nbd2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nbd2Out {
    /// Final A after both `XCH L` round-trips.
    pub a: u16,
    /// Final raw C(L cell): each `XCH` stores `oc(A) & 0o77777`.
    pub l: u16,
    /// Landed Z after the 4th word: fall-through into NBD3's EXTEND cell.
    pub z: u16,
    /// Executed instruction count (always 4).
    pub steps: u8,
}

/// `NBD2` @b6:0o3610 (IMU_COMPENSATION): `AD HALF(0o4736 pool) / AD HALF /
/// XCH L / XCH L`, falls into NBD3 (0o3614, PIN only). The double `XCH L`
/// scrubs accumulator overflow: the store `oc(A) & 0o77777` drops the
/// overflowed bit-15 pattern (raw 0o40000 round-trips through the L cell
/// as 0o140000).
#[must_use]
pub fn nbd2(a_seed: u16, l_seed: u16, half_pool: u16) -> Nbd2Out {
    let a1 = s16a(a_seed, rd15(half_pool));
    let a2 = s16a(a1, rd15(half_pool));
    let l1 = wr15(a2);
    let a3 = rd15(l_seed);
    let l2 = wr15(a3);
    let a4 = rd15(l1);
    Nbd2Out { a: a4, l: l2, z: 0o03614, steps: 4 }
}

/// Output of [`drftsub2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drftsub2Out {
    /// New C(BUF) 0o130: `XCH` store of `2 + C(BUF)` (`wr15`).
    pub buf: u16,
    /// Folded `CCS GCOMP` k field: `(0o11471 + old C(BUF)) & 0o7777`. A -0
    /// BUF feeds ragc `s15_add` the RAW 16-bit 0o177777: the bit-16 carry
    /// hides the bit-15 fold test, so the fold lands on 0o1470, NOT 0o1471.
    pub fold: u16,
    /// Final A.
    pub a: u16,
    /// C(GCOMPSW) 0o1477 after the root (`wr15` when `gcompsw_set`).
    pub gcompsw: u16,
    /// True when the `TS GCOMPSW` executed.
    pub gcompsw_set: bool,
    /// Parked Q: 0 (TCF leg), 0o3511 (first `TC BUF+1`) or 0o3515.
    pub q: u16,
    /// Landed Z: 0o3511 (TCF leg) or the raw `TC` operand 0o131.
    pub z: u16,
    /// Executed instruction count: 6, 7, 8 or 9.
    pub steps: u8,
}

/// `DRFTSUB2` @b6:0o3502 (IMU_COMPENSATION, ALIAS-ONLY shared with Comanche
/// `MASK NEGONE`): `CAF TWO / AD BUF / XCH BUF / INDEX A / CCS GCOMP / TCF
/// +2 / TC BUF+1 / MASK COMPCHK / CCS A / TS GCOMPSW / TC BUF+1`. One-shot
/// `INDEX A` folds the live A (= old C(BUF)) into the CCS k field.
/// ragc-CCS legs: positive -> `TCF +2` lands on the MASK cell (6 steps);
/// zero -> MASK skipped, first `TC` parks 0o3511 (6); negative -> MASK runs
/// (read_s15 port; against `DEC -1` this keeps 14 magnitude bits, so the
/// second `CCS A` never skips twice here); -0 skips TCF+TC+MASK (7);
/// second-CCS zero skips the `TS` (8); otherwise `TS` then `TC` (9). The
/// `TC BUF+1` words land on raw cell 0o131 — the computed return target is
/// NEVER executed, only pinned.
#[must_use]
pub fn drftsub2(two: u16, buf_seed: u16, gcomp_word: u16, compchk_word: u16) -> Drftsub2Out {
    let a1 = rd15(two);
    let a2 = s16a(a1, rd15(buf_seed));
    let buf = wr15(a2);
    let a3 = rd15(buf_seed);
    let fold = s15_idx(0o011471, a3) & 0o7777;
    let (a4, skip) = ccs_cell(gcomp_word);
    if skip == 0 {
        // TCF +2 lands on the MASK cell; MASK never runs.
        return Drftsub2Out {
            buf, fold, a: a4, gcompsw: wr15(a4), gcompsw_set: false, q: 0, z: 0o03511, steps: 6,
        };
    }
    if skip == 1 {
        // CCS +0 skipped the TCF only: the FIRST TC BUF+1 parks 0o3511.
        return Drftsub2Out {
            buf, fold, a: a4, gcompsw: wr15(a4), gcompsw_set: false, q: 0o03511, z: 0o000131,
            steps: 6,
        };
    }
    let a5 = if skip >= 3 {
        a4 // -0 leg: MASK skipped, A = 0 from the CCS arm
    } else {
        mask_mem(a4, compchk_word)
    };
    let (a6, skip2) = ccs4(a5);
    if skip2 >= 1 {
        // TS skipped; second TC BUF+1 runs.
        return Drftsub2Out {
            buf, fold, a: a6, gcompsw: wr15(a6), gcompsw_set: false, q: 0o03515, z: 0o000131,
            steps: if skip >= 3 { 7 } else { 8 },
        };
    }
    // TS GCOMPSW + second TC BUF+1.
    Drftsub2Out {
        buf, fold, a: a6, gcompsw: wr15(a6), gcompsw_set: true, q: 0o03515, z: 0o000131, steps: 9,
    }
}

// ---------------------------------------------------------------------------
// sw-41 batch 12 (sweep43): TIMECHK, SLEEPIE, REPOSRPT, NOMORE, -XTRANS,
// R297, NOTMUCH, LRSCK — landing-pin roots. Mid-root `TC Q` returns are
// broken in ragc (`tc` never reloads the IR from REG_LR), so every leg
// here lands on a pinned label head, parks in Q/Z, or stops *after* the
// branch word that wrote PC (engine fact, asserted by vectors).
// ---------------------------------------------------------------------------

/// Output of [`timechk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimechkOut {
    pub a: u16,
    pub l: u16,
    /// TTEMP (0o1706) after the run.
    pub t0: u16,
    /// TTEMP+1 (0o1707) after the run.
    pub t1: u16,
    /// Q (only `TC Q` legs park it).
    pub q: u16,
    /// Final PC (landing cell, never executed).
    pub z: u16,
    pub steps: usize,
}

/// `TIMECHK` @b0o22 0o3075 (KALCMANU_STEERING.agc):
/// `EXTEND / DCS TIME2 / DXCH TTEMP / EXTEND / DCA TM / DAS TTEMP /
/// CCS TTEMP / TC Q / TCF +2 / TCF 2NDRETRN / CCS TTEMP+1 / TC Q /
/// TCF MANUOFF / COMPLEMENT`.
///
/// `time2`/`time1` are the live ragc timer-window reads (cells 0o24 /
/// 0o25 — frozen `timer2`/`timer1` packed words, seeded via
/// `fetch_timers().set_timer1_packed`). `t0`/`t1` = live TTEMP pair
/// (0o1706/0o1707), `tm0`/`tm1` = live TM pair (0o1732/0o1733).
/// Cell layout: CCS1 @0o3103, TC Q @0o3104, TCF+2 @0o3105, TCF 2NDRETRN
/// @0o3106, CCS2 @0o3107, TC Q @0o3110, TCF MANUOFF @0o3111.
/// Legs (7 steps run before CCS1 branches): pos → `TC Q` parks Q :=
/// 0o3105, Z := 2; neg → 2NDRETRN head 0o3117 (pinned); zero → TCF+2 →
/// CCS2; -0 → skip-3 lands *on* CCS2 (octal adjacency, ragc pc := own+4).
/// CCS2 legs: pos → `TC Q` Q := 0o3111, Z := 2; zero → MANUOFF head
/// 0o3113 (pinned); neg → stop after CCS2, Z := 0o3112 (COM word cell,
/// execution would continue there); -0 → stop, Z := 0o3113.
#[must_use]
pub fn timechk(time2: u16, time1: u16, t0: u16, t1: u16, tm0: u16, tm1: u16) -> TimechkOut {
    let (mut a, mut l) = dcs_pair(time2, time1);
    let (mut t0, mut t1) = (t0, t1);
    (a, l, t0, t1) = dxch_pair(a, l, t0, t1);
    a = rd15(tm0);
    l = wr15(rd15(tm1)); // DCA TM pair overwrites the DXCH L
    (a, l, t0, t1) = das_pair(a, l, t0, t1);
    let (a1, arm1) = ccs_cell(t0);
    a = a1;
    match arm1 {
        0 => TimechkOut { a, l, t0, t1, q: 0o3105, z: 2, steps: 8 },
        2 => TimechkOut { a, l, t0, t1, q: 0, z: 0o3117, steps: 8 },
        _ => {
            // zero: TCF+2 executed (step 8) then CCS2 (step 9).
            // -0: CCS2 word executed directly as step 8.
            let (a2, arm2) = ccs_cell(t1);
            a = a2;
            let steps_ccs2 = if arm1 == 3 { 8 } else { 9 };
            match arm2 {
                0 => TimechkOut { a, l, t0, t1, q: 0o3111, z: 2, steps: steps_ccs2 + 1 },
                1 => TimechkOut { a, l, t0, t1, q: 0, z: 0o3113, steps: steps_ccs2 + 1 },
                2 => TimechkOut { a, l, t0, t1, q: 0, z: 0o3112, steps: steps_ccs2 },
                _ => TimechkOut { a, l, t0, t1, q: 0, z: 0o3113, steps: steps_ccs2 },
            }
        }
    }
}

/// Output of [`sleepie`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepieOut {
    pub a: u16,
    /// LENGTHOT window slot (0o1412) after the `TS`.
    pub lengthot: u16,
    pub q: u16,
    pub z: u16,
    pub steps: usize,
}

/// `SLEEPIE` @b0o37 0o3034 (IMU_PERFORMANCE_TESTS_4.agc):
/// `TS LENGTHOT / CCS TORQNDX / TC EARTHR* / TC ENDOFJOB`.
///
/// `lengthot`/`torqndx` are the live EBANK-0 window-slot cells 0o1412 /
/// 0o1440 (word k-fields, 11-bit). The `TS` clamp (armable from a raw
/// seed) skips `CCS TORQNDX` and drops into `TC EARTHR*` (2 steps, Q :=
/// 0o3037, Z := 0o2447 pinned head). CCS arms (own 0o3035, pc := 0o3036):
/// pos → EARTHR* (3 steps); zero → skip-1 lands on `TC ENDOFJOB` which
/// runs: Z := 0o5155 pinned exec head, Q := 0o3040; neg/-0 → stop after
/// CCS at 0o3040 / 0o3041 (next-section word cells).
#[must_use]
pub fn sleepie(a_seed: u16, torqndx: u16) -> SleepieOut {
    let (a, store, skip) = ts_cell(a_seed);
    if skip {
        return SleepieOut { a, lengthot: store, q: 0o3037, z: 0o2447, steps: 2 };
    }
    let (a, arm) = ccs_cell(torqndx);
    match arm {
        0 => SleepieOut { a, lengthot: store, q: 0o3037, z: 0o2447, steps: 3 },
        1 => SleepieOut { a, lengthot: store, q: 0o3040, z: 0o5155, steps: 3 },
        2 => SleepieOut { a, lengthot: store, q: 0, z: 0o3040, steps: 2 },
        _ => SleepieOut { a, lengthot: store, q: 0, z: 0o3041, steps: 2 },
    }
}

/// Output of [`reposrpt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReposrptOut {
    pub a: u16,
    /// RADMODES (0o110) after the `TS`.
    pub radmodes: u16,
    /// Channel 12 (io cell) after the `WAND` legs (0 on legs that skip it).
    pub chan12: u16,
    pub q: u16,
    pub z: u16,
    pub steps: usize,
}

/// `REPOSRPT` @b0o25 0o2155 (P20-P25.agc):
/// `CS REPOSBIT / MASK RADMODES / TS RADMODES / MASK DESIGBIT / CCS A /
/// TCF BEGDES / CS BIT2 / EXTEND / WAND CHAN12 / TCF TASKOVER`.
///
/// `mask_mem` output is always sign-extended ⇒ the `TS RADMODES` clamp
/// can never arm (documented). CCS-A arms (own 0o2161, pc := 0o2162):
/// pos → pinned BEGDES 0o2604 (6 steps); zero → `CS BIT2 / EXTEND /
/// WAND` full leg → pinned TASKOVER 0o5261 (9 steps); neg → skip-2 lands
/// on the EXTEND word, `WAND`-ing the *complemented* CCS result (8
/// steps); -0 → skip-3 lands on the `WAND` word with the EXTEND latch
/// clear, which ragc decodes as `TC 0o3012` — quirk leg: Z := 0o3012,
/// Q parks at 0o2166, 6 steps.
#[must_use]
pub fn reposrpt(radmodes: u16, reposbit: u16, desigbit: u16, bit2: u16, chan12_in: u16) -> ReposrptOut {
    let a = mask_mem(cs_cell(reposbit), radmodes);
    let (a, rad_store, _no_clamp) = ts_cell(a);
    let a = mask_mem(a, desigbit);
    let (a, arm) = ccs4(a);
    match arm {
        0 => ReposrptOut { a, radmodes: rad_store, chan12: chan12_in, q: 0, z: 0o2604, steps: 6 },
        // engine-probed WAND (ch != 2): `write_s15(REG_A)` leaves A's raw
        // bits untouched, and the channel gets `(A & 0x7FFF) & (io & 0x7FFF)`.
        1 => {
            // `CS BIT2` re-loads A (over the CCS zero write), then WAND.
            let a2 = cs_cell(bit2);
            ReposrptOut { a: a2, radmodes: rad_store, chan12: (a2 & 0x7FFF) & (chan12_in & 0x7FFF), q: 0, z: 0o5261, steps: 9 }
        }
        2 => ReposrptOut { a, radmodes: rad_store, chan12: (a & 0x7FFF) & (chan12_in & 0x7FFF), q: 0, z: 0o5261, steps: 8 },
        _ => ReposrptOut { a, radmodes: rad_store, chan12: chan12_in, q: 0o2166, z: 0o3012, steps: 6 },
    }
}

/// Output of [`nomore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NomoreOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: usize,
}

/// `NOMORE` @b0o25 0o3206 (P20-P25.agc):
/// `CA FLGWRD11 / MASK LRBYBIT / EXTEND / BZF BADRAD / CS FLAGWRD3 /
/// MASK R04FLBIT / EXTEND / BZF BADRAD / TC ALARM / OCT 521`.
///
/// Legs: first BZF taken → pinned BADRAD 0o3220 (4 steps, EXTEND latch
/// cleared by the taken branch); second taken → BADRAD (8 steps); fall
/// through to `TC ALARM` → pinned executive 0o5567, Q := 0o3217 (the
/// `OCT 521` data cell is jumped over), 9 steps.
#[must_use]
pub fn nomore(flgwrd11: u16, flagwrd3: u16, lrbybit: u16, r04flbit: u16) -> NomoreOut {
    let a = mask_mem(ca_cell(flgwrd11), lrbybit);
    if bzf_raw(a) {
        return NomoreOut { a, q: 0, z: 0o3220, steps: 4 };
    }
    let a = mask_mem(cs_cell(flagwrd3), r04flbit);
    if bzf_raw(a) {
        return NomoreOut { a, q: 0, z: 0o3220, steps: 8 };
    }
    NomoreOut { a, q: 0o3217, z: 0o5567, steps: 9 }
}

/// Output of [`negxtrans`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegxtransOut {
    pub a: u16,
    /// ROTINDEX window slot (0o1743) after the root.
    pub rotindex: u16,
    /// SENSETYP window slot (0o1500) after the root.
    pub sensetyp: u16,
    pub z: u16,
    pub steps: usize,
}

/// `-XTRANS` @b0o17 0o2201 (Q,R-AXES_RCS_AUTOPILOT.agc):
/// `AD FOUR / TS ROTINDEX / AD NEG3 / TS SENSETYP / CA DAPBOOLS /
/// MASK ACC4OR2X / CCS A / TCF TRANS4 / CA DAPBOOLS / MASK AORBTRAN /
/// CCS A / CA ONE / AD TWO` + fall into the pinned head cell 0o2216.
///
/// ROTINDEX/SENSETYP are era cells reached through their EBANK-0 window
/// slots 0o1743/0o1500 (11-bit word k-fields; "word truth wins"). Both
/// `TS` clamps are armable from a raw seed; an armed clamp skips only
/// the next word (`AD NEG3` resp. `CA DAPBOOLS`) — the MASK still runs
/// on the stale A. CCS1 (own 0o2207, pc := 0o2210): pos → TCF TRANS4
/// 0o2352; zero → `CA DAPBOOLS` re-read; neg → skip-2 onto `MASK
/// AORBTRAN` with the complemented A; -0 → skip-3 onto the second CCS
/// with A := 0. CCS2 (own 0o2213, pc := 0o2214): pos → `CA ONE / AD
/// TWO` → Z := 0o2216; zero → `AD TWO` only → Z := 0o2216; neg → stop,
/// Z := 0o2216; -0 → stop, Z := 0o2217.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn negxtrans(
    a_seed: u16,
    four: u16,
    neg3: u16,
    dapbools: u16,
    acc4or2x: u16,
    aorbtran: u16,
    one: u16,
    two: u16,
) -> NegxtransOut {
    let (a1, rotindex, clamp1) = ts_cell(s16a(a_seed, rd15(four)));
    let mut steps = 2usize; // AD FOUR, TS ROTINDEX
    let a2 = if clamp1 { a1 } else { steps += 1; s16a(a1, rd15(neg3)) };
    let (a3, sensetyp, clamp2) = ts_cell(a2);
    steps += 1; // TS SENSETYP
    let a4 = if clamp2 { a3 } else { steps += 1; rd15(dapbools) };
    let a5 = mask_mem(a4, acc4or2x);
    steps += 2; // MASK, CCS A
    let (a6, arm1) = ccs4(a5);
    if arm1 == 0 {
        return NegxtransOut { a: a6, rotindex, sensetyp, z: 0o2352, steps: steps + 1 };
    }
    // zero re-runs CA+MASK; neg masks the complemented A; -0 lands on the
    // second CCS with A := 0 (its decrement/zero write is the CCS step).
    let (a7, arm2) = match arm1 {
        1 => { steps += 3; ccs4(mask_mem(rd15(dapbools), aorbtran)) }
        2 => { steps += 2; ccs4(mask_mem(a6, aorbtran)) }
        _ => { steps += 1; ccs4(0) }
    };
    match arm2 {
        0 => NegxtransOut { a: s16a(s16a(a7, rd15(one)), rd15(two)), rotindex, sensetyp, z: 0o2216, steps: steps + 2 },
        1 => NegxtransOut { a: s16a(a7, rd15(two)), rotindex, sensetyp, z: 0o2216, steps: steps + 1 },
        2 => NegxtransOut { a: a7, rotindex, sensetyp, z: 0o2216, steps },
        _ => NegxtransOut { a: a7, rotindex, sensetyp, z: 0o2217, steps },
    }
}

/// Output of [`r297`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R297Out {
    pub a: u16,
    pub z: u16,
    pub steps: usize,
}

/// `R297` @b0o33 0o2552 (P20-P25.agc): three-stage CCS-A ladder over
/// `FLAGWRD3 & NR29&RDR`, `RADMODES & OCT10002`, `RADMODES & PRIO22`
/// PRIO22 = live cell 0o7713, OCT10002 = live window cell 0o2250
/// (12-bit MASK kaddr, engine-probed).
///
/// CCS own cells 0o2554 / 0o2560 / 0o2564 (pc := own+1 during each).
/// Landing set: pinned heads R29NODES 0o2567, NOR29NOW 0o2573, R29
/// 0o2045; the third-stage neg/-0 arms *stop on* the branch step with
/// Z := 0o2567 / 0o2570 (0o2567 is the pinned R29NODES head cell — the
/// engine loads its word as IR and halts there; engine fact). Second
/// stage neg masks the complemented A; -0 lands on the third CCS with
/// A := 0. With the LUMINARY131 constants (OCT10002 = 0o10002 bits 1+12,
/// PRIO22 = 0o22000 bits 9+13) any word surviving stage 2's mask also
/// survives stage 3's, so the third CCS never takes its positive arm and
/// NOR29NOW 0o2573 is unreachable at runtime (the leg is implemented,
/// just not vectorable); stage-3 zero ⇒ R29 0o2045, neg/-0 stop legs
/// ride the pinned R29NODES cell / one word past it.
#[must_use]
pub fn r297(flagwrd3: u16, radmodes: u16, nr29rdr: u16, oct10002: u16, prio22: u16) -> R297Out {
    let (a1, arm1) = ccs4(mask_mem(ca_cell(flagwrd3), nr29rdr));
    if arm1 == 0 {
        return R297Out { a: a1, z: 0o2567, steps: 4 }; // TCF R29NODES
    }
    let (a2, arm2, mut steps) = match arm1 {
        1 => { let (av, sk) = ccs4(mask_mem(ca_cell(radmodes), oct10002)); (av, sk, 6usize) }
        2 => { let (av, sk) = ccs4(mask_mem(a1, oct10002)); (av, sk, 5usize) }
        _ => (0, ccs4(0).1, 4usize),
    };
    if arm2 == 0 {
        return R297Out { a: a2, z: 0o2567, steps: steps + 1 };
    }
    let (a3, arm3) = match arm2 {
        1 => { steps += 3; ccs4(mask_mem(ca_cell(radmodes), prio22)) }
        2 => { steps += 2; ccs4(mask_mem(a2, prio22)) }
        _ => { steps += 1; ccs4(0) }
    };
    match arm3 {
        0 => R297Out { a: a3, z: 0o2573, steps: steps + 1 }, // TCF NOR29NOW
        1 => R297Out { a: a3, z: 0o2045, steps: steps + 1 }, // TCF R29 (NOR29NOW skipped)
        2 => R297Out { a: a3, z: 0o2567, steps },            // stop on R29NODES head cell
        _ => R297Out { a: a3, z: 0o2570, steps },            // stop past it
    }
}

/// Output of [`notmuch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotmuchOut {
    pub a: u16,
    /// L cell after the `TS L`.
    pub l: u16,
    /// 1/ACOSTT (0o127) after the root.
    pub acostt: u16,
    /// 1/ACOSTT+1 (0o130) after the root.
    pub acostt1: u16,
    pub z: u16,
    pub steps: usize,
}

/// `NOTMUCH` @b0o20 0o3436 (AOSTASK_AND_AOSJOB.agc):
/// `TS L / CA 1/.03 / TS 1/ACOSTT / TS 1/ACOSTT+1 / CCS FLATEMP /
/// TCF SKIPDB2 / CA .023R/S2 / AD L / EXTEND / BZMF NOAOS`.
///
/// The `TS L` clamp is armable from a raw seed (skips `CA 1/.03`; the
/// clamped ±1 shapes never re-arm). CCS-FLATEMP arms (own 0o3442, pc :=
/// 0o3443): pos → `TCF SKIPDB2` pinned 0o3462; zero → CA `.023R/S2`
/// runs; neg → skip-2 onto `AD L` with the complemented A (CA skipped);
/// -0 → skip-3 onto the EXTEND word with A := 0 (`AD L` skipped ⇒
/// BZMF always taken). BZMF taken → pinned NOAOS 0o3457; not taken →
/// fall onto the pinned next-head cell 0o3450 (no extra step).
#[must_use]
pub fn notmuch(a_seed: u16, flatemp: u16, one_over_03: u16, o023: u16) -> NotmuchOut {
    let (a1, l_store, clamp) = ts_cell(a_seed);
    let mut steps = 1usize;
    let (a2, acostt, _) = if clamp {
        ts_cell(a1)
    } else {
        steps += 1; // CA 1/.03
        ts_cell(rd15(one_over_03))
    };
    steps += 1; // TS 1/ACOSTT
    let (_a3, acostt1, _) = ts_cell(a2);
    steps += 1; // TS 1/ACOSTT+1
    let (a4, arm) = ccs_cell(flatemp);
    steps += 1; // CCS FLATEMP
    if arm == 0 {
        return NotmuchOut { a: a4, l: l_store, acostt, acostt1, z: 0o3462, steps: steps + 1 };
    }
    let (a5, adv) = match arm {
        1 => (s16a(rd15(o023), rd15(l_store)), 2), // CA + AD L
        2 => (s16a(a4, rd15(l_store)), 1),          // AD L only
        _ => (0, 0),                                // EXTEND only, A := 0
    };
    steps += adv + 2; // EXTEND, BZMF
    let z = if bzmf_raw(a5) { 0o3457 } else { 0o3450 };
    NotmuchOut { a: a5, l: l_store, acostt, acostt1, z, steps }
}

/// Output of [`lrsck`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LrsckOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub steps: usize,
}

/// `LRSCK` @b0o25 0o3420 (P20-P25.agc):
/// `EXTEND / DCA ITEMP3 / DDOUBL / DDOUBL / TCF DASAMPL`.
///
/// `DCA ITEMP3` reads the live pair (0o63, 0o64) = (`itemp0`, `itemp1`).
/// Two `DDOUBL` register-pair doubles, land on pinned DASAMPL 0o3345.
/// 5 steps, cells untouched.
#[must_use]
pub fn lrsck(itemp0: u16, itemp1: u16) -> LrsckOut {
    let a = rd15(itemp0);
    let l = wr15(rd15(itemp1));
    let (a, l) = das_doubl(a, l);
    let (a, l) = das_doubl(a, l);
    LrsckOut { a, l, z: 0o3345, steps: 5 }
}

// --- sw-43 real-logic batch 13: Q,R-AXES b17 + IMU_COMPENSATION b6 +
// THROTTLE b31 + PHASE_TABLE b2 + DAPIDLER b20 landing-pin roots ----------

/// Result of [`trygts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrygtsOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `TRYGTS` (Q,R-AXES_RCS_AUTOPILOT.agc, LUMINARY131 b17 @0o2623, 11 words):
/// ```asm
/// TRYGTS   CAF  USEQRJTS
///          MASK DAPBOOLS
///          CCS  A
///          TCF  RCS
///          CCS  ALLOWGTS
///          TCF  +2
///          TCF  RCS
///          EXTEND
///          READ CHAN5
///          CCS  A
///          TCF  CHKINGTS
/// ```
/// Comanche-absent (LM-DAP module, zero col-1 defs in Comanche055).
/// Quirks mirrored (engine-probed sweep44): `CCS ALLOWGTS` is a memory
/// operand — the cell rides through `rd15` first (−0 cell `0o77777` becomes
/// `0xFFFF` and hits the −0 skip-3 arm; `0o40001` reaches the negative arm).
/// The −0 skip lands on the bare `READ CHAN5` word with the EXTEND latch
/// clear, where ragc decodes `0o000005` as a TC: Z := `0o5`, Q parks
/// `0o2634` (broken mid-root TC family, sw-41). `TCF` never parks Q. The
/// CCS-A **negative/-0** arms of the second CCS chain are unreachable with
/// the pool cells at hand (READ CHAN5 is `rd15`, CHAN12-style masking);
/// modeled per ccs4, untested.
/// Landed on (pinned, never executed): RCS@0o2141 `0o034755`,
/// GOTOGTS@0o2636 `0o000006`, CHKINGTS@0o2641 `0o011632`.
#[must_use]
pub fn trygts(useqrjts_cell: u16, dapbools_cell: u16, allowgts_cell: u16, chan5: u16) -> TrygtsOut {
    let a1 = ca_cell(useqrjts_cell);
    let a2 = mask15(a1, dapbools_cell);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        // TCF RCS executed (step 4).
        return TrygtsOut { a: a3, z: 0o2141, q: 0, steps: 4 };
    }
    let (a4, arm) = ccs4(rd15(allowgts_cell));
    let mut steps = 4usize; // CAF, MASK, CCS A, CCS ALLOWGTS executed
    match arm {
        0 => steps += 1, // TCF +2 executed, lands on EXTEND
        1 => return TrygtsOut { a: a4, z: 0o2141, q: 0, steps: 5 }, // TCF RCS
        2 => {}        // skip 2 -> EXTEND directly
        _ => {
            // -0: skip 3 onto the EXTEND-less READ word -> raw TC decode.
            return TrygtsOut { a: 0, z: 0o000005, q: 0o2634, steps: 5 };
        }
    }
    steps += 2; // EXTEND, READ CHAN5
    let a5 = rd15(chan5);
    let (a6, arm3) = ccs4(a5);
    steps += 1; // CCS A
    match arm3 {
        0 | 2 => TrygtsOut { a: a6, z: 0o2641, q: 0, steps: (steps + 1) as u8 }, // TCF CHKINGTS
        1 => TrygtsOut { a: a6, z: 0o2636, q: 0, steps: steps as u8 },           // fall GOTOGTS
        _ => TrygtsOut { a: 0, z: 0o2640, q: 0, steps: steps as u8 },            // skip 3 (unt.)
    }
}

/// Result of [`gcompzer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcompzerOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub mode: u16,
    pub gcomp_sw: u16,
    pub gcomp0: u16,
    pub gcomp5: u16,
    pub eb_cell: u16,
    pub bb_cell: u16,
}

/// `GCOMPZER` (IMU_COMPENSATION_PACKAGE.agc, LUMINARY131 b6 @0o3707, 12 words):
/// ```asm
/// GCOMPZER CAF  LGCOMP
///          XCH  EBANK
///          TS   MODE
///          CAF  ZERO
///          TS   GCOMPSW
///          TS   GCOMP .. TS GCOMP+5   (6 more)
///          TCF  IRIG1
/// ```
/// Comanche-absent. `XCH EBANK` = XCH onto the EB register cell: A := old
/// EB raw, `ebank := (v & 0o700) >> 8`, cell 3 re-encodes through `ts_eb`
/// (engine: LGCOMP word `0o1471` -> ebank 3, EB cell `0o1400`), and the BB
/// window cell re-encodes as `(fbank<<10)|(ebank&7)` = `0o14003`.
/// Landed on: IRIG1@0o3361 `0o030163` (restores EBANK, never executed).
#[must_use]
pub fn gcompzer(lgcomp_cell: u16, eb_old: u16, zero_cell: u16, fbank: u16) -> GcompzerOut {
    let _a1 = ca_cell(lgcomp_cell);      // CAF LGCOMP (A consumed by XCH)
    let a = eb_old;                       // XCH EBANK: A := old EB raw
    let eb = (lgcomp_cell & 0x700) >> 8;  // EBANK bits of the LGCOMP word
    let z0 = ca_cell(zero_cell);
    let mode = wr15(a);
    let zero_st = wr15(z0);
    // final A after CAF ZERO (TS words leave A alone)
    let _ = zero_st;
    GcompzerOut {
        a: z0, // CAF ZERO overwrote A; TS words leave it alone
        z: 0o3361,
        q: 0,
        steps: 12,
        mode,
        gcomp_sw: zero_st,
        gcomp0: zero_st,
        gcomp5: zero_st,
        eb_cell: ts_eb(lgcomp_cell),
        bb_cell: (fbank << 10) | (eb & 7),
    }
}

/// Result of [`lowfcold`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LowfcoldOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `LOWFCOLD` (THROTTLE_CONTROL_ROUTINES.agc, LUMINARY131 b31 @0o2231,
/// 5 words): `CS H*GHCR*T / AD FCODD / EXTEND / BZMF DOPIF / CA FMAXPOS`.
/// Comanche-absent. `AD` is ones-complement over `rd15(cell)` (`s16a`):
/// `-1 + 1 = -0 (0xFFFF)`, `-2 + -1 (0xFFFE) = 0xFFFD` — engine-probed.
/// BZMF raw test: taken unless A is a raw positive `1..=0o77777` (sw-20).
/// Landed on: DOPIF@0o2241 `0o003677`, FLATOUT1@0o2236 `0o053466`.
#[must_use]
pub fn lowfcold(h_cell: u16, fcodd_cell: u16, fmaxpos_cell: u16) -> LowfcoldOut {
    let a1 = cs_cell(h_cell);
    let a2 = s16a(a1, rd15(fcodd_cell));
    if !(1..=0o077777).contains(&a2) {
        LowfcoldOut { a: a2, z: 0o2241, q: 0, steps: 4 }
    } else {
        LowfcoldOut { a: ca_cell(fmaxpos_cell), z: 0o2236, q: 0, steps: 5 }
    }
}

/// Result of [`con1`]. `nm`/`bb` are the TEMPNM/TEMPBB cell stores (only
/// written on the CCS-zero leg; the GETNEWNM leg leaves the seeds — the
/// differential asserts them only on the full-run legs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Con1Out {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub nm: u16,
    pub bb: u16,
}

/// `CON1` (PHASE_TABLE_MAINTENANCE.agc, LUMINARY131 b2 fixed @0o5405,
/// 10 words): `CA TEMPP / MASK BIT8 / CCS A / TCF GETNEWNM / CA Q /
/// TS TEMPNM / CA BB / EXTEND / ROR SUPERBNK / TS TEMPBB`, falling through
/// to TOCON2@0o5417. **Shared verbatim with Comanche055.** Quirks:
/// `CA Q` passes the Q register through raw 16-bit (a -0 seed stays
/// `0xFFFF` into TS, which stores `wr15 = 0o77777` and — no `0x4000/0x8000`
/// pattern — does **not** skip); `ROR SUPERBNK` merges `(oc(A) & 0x7FFF) |
/// (io7 & 0x7FFF)` back through `se`; the TS-overflow skip of `TS TEMPNM`
/// is modeled but never armed in the engine legs (mask output ≤ BIT8).
#[must_use]
pub fn con1(tempp_cell: u16, bit8_cell: u16, q_raw: u16, bb_live: u16, io7_live: u16) -> Con1Out {
    let a1 = ca_cell(tempp_cell);
    let a2 = mask15(a1, bit8_cell);
    let (a3, arm) = ccs4(a2);
    if arm == 0 {
        // TCF GETNEWNM executed (never parks Q); TEMPNM/TEMPBB untouched.
        return Con1Out { a: a3, z: 0o5427, q: q_raw, steps: 4, nm: 0, bb: 0 };
    }
    let a4 = q_raw; // CA Q: register passthrough
    let (_a5, nm, _skip) = ts_cell(a4);
    let a6 = rd15(bb_live); // CA BB
    let r = (overflow_correction(a6) & 0x7FFF) | (io7_live & 0x7FFF);
    let a7 = sign_extend(r);
    let (_a8, bb, _skip2) = ts_cell(a7);
    Con1Out { a: a7, z: 0o5417, q: q_raw, steps: 9, nm, bb }
}

/// Result of [`oneortwo`]: final A/L/Q/Z, step count and the bank-register
/// cells (EB cell 3, FB cell 4, BB window cell 6) after the LXCH-BB write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OneortwoOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub t73: u16,
    pub eb_cell: u16,
    pub fb_cell: u16,
    pub bb_cell: u16,
}

/// `ONEORTWO` (PHASE_TABLE_MAINTENANCE.agc, LUMINARY131 b2 fixed @0o5370,
/// 10 words): `LXCH TEMPBBCN / LXCH BBANK / LXCH TEMPBBCN / MASK OCT14000 /
/// CCS A / TCF CHECKB / CA TEMPP / MASK BIT7 / CCS A / TCF GETPRIO`.
/// **Shared verbatim with Comanche055.** Quirks (engine-probed): the
/// BBANK `LXCH` reads the live BB re-encode and its *store* rides through
/// the bank-port: `ebank := v & 7`, `fbank := (v >> 10) & 0o37`, EB cell 3
/// := `(v & 7) << 8`, FB cell 4 := `fbank << 10`, BB cell 6 re-encodes as
/// `(fbank << 10) | (ebank & 7)` — with `v` the value pushed in (C(0o73)
/// after the first LXCH). L-cell swaps are `L := read`, cell := `wr15(old)`.
/// Landed on: CHECKB@0o7753 `0o074740`, GETPRIO@0o5423 `0o050002`, and the
/// TOCON2 head `0o050061` @0o5402 on the zero-zero leg.
#[must_use]
pub fn oneortwo(
    a_in: u16,
    l_in: u16,
    t73_seed: u16,
    bb_live: u16,
    tempp_cell: u16,
    oct1400_cell: u16,
    bit7_cell: u16,
) -> OneortwoOut {
    let l1 = t73_seed; // LXCH 0o73: L := read (identity)
    let t73_1 = wr15(l_in);
    let l2 = bb_live; // LXCH BBANK: L := live BB re-encode
    let eb = l1 & 7;
    let fb = (l1 >> 10) & 0o37;
    let t73_2 = wr15(l2); // LXCH 0o73 again: L := t73_1
    let l = t73_1;
    let _ = l2;
    let a2 = mask15(a_in, oct1400_cell);
    let (a3, arm) = ccs4(a2);
    let cells = |a: u16, z: u16, steps: u8| OneortwoOut {
        a,
        l,
        z,
        q: 0,
        steps,
        t73: t73_2,
        eb_cell: eb << 8,
        fb_cell: fb << 10,
        bb_cell: (fb << 10) | eb,
    };
    if arm == 0 {
        return cells(a3, 0o7753, 6); // TCF CHECKB
    }
    let a4 = ca_cell(tempp_cell);
    let a5 = mask15(a4, bit7_cell);
    let (a6, arm2) = ccs4(a5);
    match arm2 {
        0 => cells(a6, 0o5423, 9),                   // TCF GETPRIO
        _ => cells(a6, 0o5402, 8),                   // zero: fall to TOCON2
    }
}

/// Result of [`needler`] (`ch` is the new CHAN12 after the WAND leg).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedlerOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub ch: u16,
}

/// `NEEDLER` (DAPIDLER_PROGRAM.agc, LUMINARY131 b20 @0o2336, 10 words):
/// `CA RCSFLAGS / MASK SIX / EXTEND / BZF NEEDLES3 / MASK BIT3 / EXTEND /
/// BZF NEEDLER2 / CS BIT6 / EXTEND / WAND CHAN12`, falling into NEEDLE11.
/// Comanche DIFFERS (C055 RCS-CSM_DIGITAL_AUTOPILOT.agc rewrote the whole
/// dispatch). Quirks (engine-probed): BZF takes on raw zero after MASK
/// (`mask15` output is ≤ 0o77777, so zero test only); the `WAND` with the
/// EXTEND latch set writes `chan := (oc(A) & 0x7FFF) & (io & 0x7FFF)` and
/// `A := se(chan)`; landing NEEDLE11 head @0o2350 is `CS ZERO = 0o044755`.
#[must_use]
pub fn needler(
    rcs_cell: u16,
    ch12: u16,
    six_cell: u16,
    bit3_cell: u16,
    bit6_cell: u16,
) -> NeedlerOut {
    let a1 = ca_cell(rcs_cell);
    let a2 = mask15(a1, six_cell);
    if a2 == 0 {
        return NeedlerOut { a: a2, z: 0o2376, q: 0, steps: 4, ch: ch12 };
    }
    let a3 = mask15(a2, bit3_cell);
    if a3 == 0 {
        return NeedlerOut { a: a3, z: 0o2367, q: 0, steps: 7, ch: ch12 };
    }
    let a4 = cs_cell(bit6_cell);
    let ch = (overflow_correction(a4) & 0x7FFF) & (ch12 & 0x7FFF);
    let a5 = sign_extend(ch);
    NeedlerOut { a: a5, z: 0o2350, q: 0, steps: 10, ch }
}

/// Result of [`needler2`] / [`needles3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needler2Out {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub ch: u16,
    pub rcs: u16,
}

/// `NEEDLER2` (DAPIDLER_PROGRAM.agc, LUMINARY131 b20 @0o2367, 7 words):
/// `CAF BIT6 / EXTEND / WOR CHAN12 / CS SIX / MASK RCSFLAGS / TS RCSFLAGS /
/// TCF RETNMORE`. Comanche DIFFERS (C055 ends `TC Q`). `WOR` merges
/// `(oc(A) & 0x7FFF) | (io & 0x7FFF)` into both CHAN12 and `A := se(n)`
/// (engine: `se(0x7FFF) = 0xFFFF` visible in A).
#[must_use]
pub fn needler2(bit6_cell: u16, ch12: u16, six_cell: u16, rcs_cell: u16) -> Needler2Out {
    let a1 = ca_cell(bit6_cell);
    let ch = (overflow_correction(a1) & 0x7FFF) | (ch12 & 0x7FFF);
    let _a2 = sign_extend(ch);
    let a3 = cs_cell(six_cell);
    let a4 = mask15(a3, rcs_cell);
    let rcs = wr15(a4);
    Needler2Out { a: a4, z: 0o2456, q: 0, steps: 7, ch, rcs }
}

/// `NEEDLES3` (DAPIDLER_PROGRAM.agc, LUMINARY131 b20 @0o2376, 9 words):
/// `CAF BIT6 / EXTEND / RAND CHAN12 / CCS A / TCF NEEDLES / CS RCSFLAGS /
/// MASK BIT3 / ADS RCSFLAGS / TCF RETNMORE`. Comanche DIFFERS (C055 uses
/// `EXTEND / BZF NEEDLER+5`). `RAND` writes `se((oc(A) & 0x7FFF) & (io &
/// 0x7FFF))` into A; `ADS` adds ones-complement over `rd15(cell)` and
/// stores `wr15(sum)`. The CCS-A negative/-0 arms are harness-unreachable
/// (RAND output ≤ 0o77777, never negative raw); modeled per ccs4.
#[must_use]
pub fn needles3(bit6_cell: u16, ch12: u16, rcs_cell: u16, bit3_cell: u16) -> Needler2Out {
    let a1 = ca_cell(bit6_cell);
    let ch = (overflow_correction(a1) & 0x7FFF) & (ch12 & 0x7FFF);
    let a2 = sign_extend(ch);
    let (a4, arm) = ccs4(a2);
    if arm == 0 {
        return Needler2Out { a: a4, z: 0o2407, q: 0, steps: 5, ch, rcs: rcs_cell }; // TCF NEEDLES
    }
    if arm != 1 {
        // negative: skip 2 -> MASK BIT3 @0o2403.. lands mid-tail (unreachable
        // from RAND output ≤ 0o77777; modeled literally per ccs4 skip widths).
        let a5 = mask15(a4, bit3_cell);
        let a6 = s16a(a5, rd15(rcs_cell));
        let rcs = wr15(a6);
        return Needler2Out { a: a6, z: 0o2456, q: 0, steps: 8, ch, rcs };
    }
    let a4z = cs_cell(rcs_cell);
    let a5 = mask15(a4z, bit3_cell);
    let a6 = s16a(a5, rd15(rcs_cell));
    let rcs = wr15(a6);
    Needler2Out { a: a6, z: 0o2456, q: 0, steps: 8, ch, rcs }
}

// ===========================================================================
// sw-43 real-logic tier batch 14 (sweep45): seven self-contained roots in
// five modules.  Landed-on words are pinned in the differential test and
// NEVER executed.  Engine-probed quirks mirrored per port.
// ===========================================================================

/// ragc `INDEX` fold: `inst_data = s15_add(ir, idx_val)` where `idx_val` is
/// the RAW cell read at the INDEX step; the folded 12-bit field is the next
/// instruction's k (reads: `& 0o7777`, stores: `& 0o1777` per
/// `get_kaddr`/`get_kaddr_ram`).
#[must_use]
pub fn idx_fold(ir: u16, idx_raw: u16) -> u16 {
    s15w_add(ir, idx_raw)
}

/// fold to a READ cell (12-bit k) and a STORE cell (11-bit k).
#[must_use]
pub fn idx_fold_cells(ir: u16, idx_raw: u16) -> (u16, u16) {
    let d = s15w_add(ir, idx_raw);
    (d & 0o7777, d & 0o1777)
}

/// ragc `cs` register/memory arm: A := !(read_s16(k)) & 0xFFFF, written
/// raw-16 into A (register cells skip correction on read).
#[inline]
fn cs_raw(v16: u16) -> u16 {
    !v16
}

// --- SKIPSIM (FRESH_START_AND_RESTART.agc, b5 @0o2456, 12 words) ----------

/// Result of [`skipsim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkipsimOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub dsptab_st: u16,
    pub fails_st: u16,
    pub dsruptsw_st: u16,
}

/// `SKIPSIM` (FRESH_START_AND_RESTART.agc, LUMINARY131 b5 @0o2456, 12 words):
/// `CA DSPTAB+11D / MASK BITS4&6 / AD BIT15 / TS DSPTAB+11D / CA ZERO /
/// TS ERCOUNT / TS FAILREG x3 / TS REDOCTR / CS PRIO12 / TS DSRUPTSW`,
/// falling through to DOFSTART@0o2470. **Shared verbatim with Comanche055.**
/// Quirks: MASK is engine-form `a & rd15(cell)` (sw-43); `AD BIT15` rides the
/// 16-bit `s16a` port with an end-around carry. The raw AD sum (engine:
/// `0xC028`-class) keeps bit15 set alongside bit14, so the `TS DSPTAB+11D`
/// clamp is UNARMED on every engine leg (ragc's band test `a & 0xC000`
/// matches neither `0x4000` nor `0x8000`) — 12 executed steps. The armed
/// leg is modeled (CA ZERO skip, clamped A feeds the TS chain) but the
/// fixed pool mask cell makes it unarmable from any DSPTAB seed. Pool/fixed
/// cells (BITS4&6 0o4771, BIT15 0o4735, ZERO 0o4755, PRIO12 0o4644) fed
/// live.
#[must_use]
pub fn skipsim(dsptab_cell: u16, bits46_cell: u16, bit15_cell: u16, zero_cell: u16, prio12_cell: u16) -> SkipsimOut {
    let a1 = ca_cell(dsptab_cell);
    let a2 = mask15(a1, bits46_cell);
    let a3 = ad_cell(a2, bit15_cell);
    let (a4, dsptab_st, skip1) = ts_cell(a3);
    // `CA ZERO` runs only when the TS clamp did not skip it.
    let a5 = if skip1 { a4 } else { ca_cell(zero_cell) };
    let fails_st = ts15(a5); // ERCOUNT, FAILREG x3, REDOCTR: same word
    let a6 = cs_cell(prio12_cell);
    let dsruptsw_st = ts15(a6);
    SkipsimOut {
        a: a6,
        z: 0o2472,
        q: 0,
        steps: if skip1 { 11 } else { 12 },
        dsptab_st,
        fails_st,
        dsruptsw_st,
    }
}

// --- VOPENED (RCS_FAILURE_MONITOR.agc, b6 @0o3231, 11 words) --------------

/// Result of [`vopened`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VopenedOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub ch5_st: u16,
    pub ch6_st: u16,
    pub pv_st: u16,
}

/// `VOPENED` (RCS_FAILURE_MONITOR.agc, LUMINARY131 b6 @0o3231, 11 words):
/// `INDEX L / CS 5FAILTAB / MASK CH5MASK / TS CH5MASK / INDEX L /
/// CS 6FAILTAB / MASK CH6MASK / TS CH6MASK / CS Q / MASK PVALVEST /
/// TS PVALVEST`, falling through to 1/ACCFIX@0o3242. Comanche-absent.
/// Quirks: the ONE-SHOT INDEX fold applies to the CS words only
/// (`s15_add(0o43250/0o43260, L_raw)`), read k = folded & 0o7777 (windowed
/// ROM tab cells fed live); `CS Q` is the register arm — raw 16-bit
/// complement (a -0 Q survives as A := 0); MASK = `a & rd15(cell)`; TS
/// stores `wr15(A)`. Caller resolves the CS cells via [`idx_fold`].
#[must_use]
pub fn vopened(tab5_cell: u16, tab6_cell: u16, ch5_cell: u16, ch6_cell: u16, q_raw: u16, pv_cell: u16) -> VopenedOut {
    let a1 = cs_raw(rd15(tab5_cell));
    let a2 = mask15(a1, ch5_cell);
    let ch5_st = ts15(a2);
    let a3 = cs_raw(rd15(tab6_cell));
    let a4 = mask15(a3, ch6_cell);
    let ch6_st = ts15(a4);
    let a5 = cs_raw(q_raw);
    let a6 = mask15(a5, pv_cell);
    let pv_st = ts15(a6);
    VopenedOut { a: a6, z: 0o3244, q: q_raw, steps: 11, ch5_st, ch6_st, pv_st }
}

// --- DSPOUTSB (T4RUPT_PROGRAM.agc, b6 @0o2024, 6 words) -------------------

/// Result of [`dspoutsb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DspoutsbOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub nout_st: u16,
    pub dsrup_st: u16,
    pub dspcnt_st: u16,
}

/// `DSPOUTSB` (T4RUPT_PROGRAM.agc, LUMINARY131 b6 @0o2024, 6 words):
/// `TS NOUT / CS ZERO / TS DSRUPTEM / XCH DSPCNT / AD NEG0 / TS DSPCNT`,
/// falling through to DSPSCAN@0o2032. **Shared verbatim with Comanche055.**
/// Quirks: `CS ZERO` (pool 0) leaves A = 0xFFFF (-0), stored as `0o77777`;
/// `XCH DSPCNT` swaps through `rd15`/`wr15`; `AD NEG0` end-around-adds the
/// live NEG0 pool word (`0xFFFF` raw) — the "-0 guard" against a +0 count.
#[must_use]
pub fn dspoutsb(a_in: u16, zero_cell: u16, dspcnt_cell: u16, neg0_cell: u16) -> DspoutsbOut {
    let (a1, nout_st, skip) = ts_cell(a_in);
    // A -0 seed (0x7FFF, band 0x4000) arms the ragc TS clamp on `TS NOUT`:
    // A := +1 and `CS ZERO` is skipped, the store still carries wr15(-0).
    let a2 = if skip { a1 } else { cs_raw(rd15(zero_cell)) };
    let dsrup_st = ts15(a2);
    let (a3, _st1) = xch_cell(a2, dspcnt_cell);
    let a4 = ad_cell(a3, neg0_cell);
    let dspcnt_st = ts15(a4);
    DspoutsbOut { a: a4, z: 0o2032, q: 0, steps: if skip { 5 } else { 6 }, nout_st, dsrup_st, dspcnt_st }
}

// --- 1/ACCONT (AOSTASK_AND_AOSJOB.agc, b20 @0o3235, 9 words) --------------

/// Result of [`onepccont`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnepccontOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub dbval3_st: u16,
    pub dbval2_st: u16,
}

/// `1/ACCONT` (AOSTASK_AND_AOSJOB.agc, LUMINARY131 b20 @0o3235, 9 words):
/// `CA DB / EXTEND / MP BIT13 / TS L / AD A / TS DBVAL3 / CS DBVAL1 /
/// AD L / TS DBVAL2`, falling through to GETAOSUV@0o3244. Comanche-absent.
/// Quirks: EXT MP writes the sign-magnitude pair through `write_dp`
/// ([`mp_pair`] semantics); `TS L` (word 0o54001, store k = 11-bit 1) puts
/// `wr15(A)` into L and leaves A alone; `AD A` (word 0o60000) doubles A
/// through the 16-bit end-around port; DB and DBVAL1 are the SAME cell
/// 0o1343 (one seed feeds both reads); `AD L` reads the just-stored L via
/// `se`. FN name avoids the leading digit (FN_OVERRIDES).
#[must_use]
pub fn onepccont(db_cell: u16, bit13_cell: u16) -> OnepccontOut {
    let a1 = ca_cell(db_cell);
    let (a2, _l2) = mp_pair(a1, bit13_cell);
    let l3 = ts15(a2); // TS L
    let a4 = ad_cell(a2, a2); // AD A: read_s16(REG_A) = raw A
    let dbval3_st = ts15(a4);
    let a6 = cs_cell(db_cell); // CS DBVAL1 (same cell as DB)
    let a7 = ad_cell(a6, l3); // AD L: se(L cell)
    let dbval2_st = ts15(a7);
    OnepccontOut { a: a7, l: l3, z: 0o3246, q: 0, steps: 9, dbval3_st, dbval2_st }
}

// --- OK2DELAY (SERVICE_ROUTINES.agc, b0 window @0o3753, 7 words) ----------

/// Result of [`ok2delay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ok2delayOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub waitexit_st: u16,
}

/// `OK2DELAY` (SERVICE_ROUTINES.agc, LUMINARY131 b0 @0o3753, 7 words):
/// `CA TCSLEEP / TS WAITEXIT / CA FBANK / AD RUPTREG1 / TS L / CAF WAKECAD /
/// TCF DLY2-1` (lands the already-ported DLY2 predecessor @0o5211).
/// **Shared verbatim with Comanche055.** Quirks: TCSLEEP/WAKECAD are window
/// cells fed live; `CA FBANK` reads the LIVE bank-register cell 4; `TS L`
/// stores `wr15(A)`; `CAF` of an 0o37xx operand decodes as a plain CA of the
/// live cell word (sw-13); `TCF` lands Z on the raw 12-bit field 0o5211 and
/// never parks Q.
#[must_use]
pub fn ok2delay(tcsleep_cell: u16, fb_cell: u16, ruptreg1_cell: u16, wakecad_cell: u16) -> Ok2delayOut {
    let a1 = ca_cell(tcsleep_cell);
    let waitexit_st = ts15(a1);
    let a3 = rd15(fb_cell);
    let a4 = ad_cell(a3, ruptreg1_cell);
    let l = ts15(a4);
    let a6 = ca_cell(wakecad_cell);
    Ok2delayOut { a: a6, l, z: 0o5211, q: 0, steps: 7, waitexit_st }
}

// --- TORQUE (IMU_PERFORMANCE_TESTS_2.agc, b37 @0o2117, 7 words) -----------

/// Result of [`torque`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TorqueOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub store_cell: u16,
    pub store_st: u16,
}

/// `TORQUE` (IMU_PERFORMANCE_TESTS_2.agc, LUMINARY131 b37 @0o2117, 7 words):
/// `CA ZERO / TS DSPTEM2 / CA DRIFTI / TS DSPTEM2+1 / INDEX POSITON /
/// TS SOUTHDR-1 / TC SHOW`. **Shared verbatim with Comanche055**
/// (IMU_CALIBRATION_AND_ALIGNMENT.agc). Quirks: the symtab era-val is off —
/// word truth: INDEX cell 0o1416, TS word k 0o5420 (11-bit store base
/// 0o1420); the ONE-SHOT fold `s15_add(0o55420, C(0o1416))` lands the store
/// on `(fold & 0o1777)` (sw-36: fold = live read at the INDEX step); ragc
/// `TC` parks Q := the raw PC cell (`TC` sits at 0o2125, parks 0o2126) even
/// for `TC SHOW`, Z := 0o2457.
#[must_use]
pub fn torque(zero_cell: u16, drifti_cell: u16, positon_cell: u16) -> TorqueOut {
    let a1 = ca_cell(zero_cell);
    let _st0 = ts15(a1); // DSPTEM2
    let a3 = ca_cell(drifti_cell);
    let _st1 = ts15(a3); // DSPTEM2+1
    let (_rd, store_cell) = idx_fold_cells(0o55420, positon_cell);
    let store_st = ts15(a3);
    TorqueOut { a: a3, z: 0o2457, q: 0o2126, steps: 7, store_cell, store_st }
}

// --- DISPRATE (DAPIDLER_PROGRAM.agc, b20 @0o2257, 7 words) ----------------

/// Result of [`disprate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisprateOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub ak_st: u16,
    pub ak1_st: u16,
    pub ak2_st: u16,
}

/// `DISPRATE` (DAPIDLER_PROGRAM.agc, LUMINARY131 b20 @0o2257, 7 words):
/// `CS OMEGAQ / TS AK+1 / CS OMEGAR / TS AK+2 / CS OMEGAP / XCH AK /
/// TCF RETNMORE`. Comanche-absent. Quirks: OMEGA*/AK symtab era-vals are
/// flag-polluted — word truth: reads 0o1421..0o1423, stores 0o1760..0o1762;
/// `XCH AK` fetches the OLD AK cell through `rd15` as final A while the
/// OMEGAP complement stores through `wr15`; `TCF` never parks Q.
#[must_use]
pub fn disprate(omegap_cell: u16, omegaq_cell: u16, omegar_cell: u16, ak_cell: u16) -> DisprateOut {
    let a1 = cs_raw(rd15(omegaq_cell));
    let ak1_st = ts15(a1);
    let a3 = cs_raw(rd15(omegar_cell));
    let ak2_st = ts15(a3);
    let a5 = cs_raw(rd15(omegap_cell));
    let (a6, ak_st) = xch_cell(a5, ak_cell);
    DisprateOut { a: a6, z: 0o2456, q: 0, steps: 7, ak_st, ak1_st, ak2_st }
}


// ===========================================================================
// sw-44 real-logic tier batch 15 (sweep46): GOODEPS1/GOODEPS2/SOMEAOS (b20),
// 1/ACCSET (b21), COMMFX/FXFX/NOEBANK (b43 superbank), IMUBACK (b37).
// ===========================================================================

// --- GOODEPS1 (AOSTASK_AND_AOSJOB.agc, b20 @0o2611, 11 words) --------------

/// Result of [`goodeps1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goodeps1Out {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub coeffr_cell: u16,
    pub coeffr_st: u16,
    pub coeffq_cell: u16,
    pub coeffq_st: u16,
}

/// `GOODEPS1` (AOSTASK_AND_AOSJOB.agc, LUMINARY131 b20 @0o2611, 11 words):
/// `CA EPSILON / EXTEND / MP .35356 / AD .7071 / TS COEFFR / CS POSMAX /
/// AD EPSILON / EXTEND / MP COEFFR / TS COEFFQ / TCF JACCUV` (raw 12-bit
/// land 0o2647, JACCUV head pinned, never executed). Comanche-absent.
/// Quirks: word truth (symtab COEFFR/Q era-vals 0o3227/0o3226 are
/// flag-polluted): store cells 0o1627/0o1626; the second `MP COEFFR`
/// (word 0o071627, k 0o1627 < 0o2000) re-reads the erasable cell the first
/// TS just stored — chain value, not the seed; POSMAX/EPSILON fed live;
/// EXT MP pairs follow [`mp_pair`]. Vectors never arm the TS clamps.
#[must_use]
pub fn goodeps1(eps_cell: u16, mp_cell: u16, w7071_cell: u16, posmax_cell: u16) -> Goodeps1Out {
    let a1 = ca_cell(eps_cell);
    let (a2, _l2) = mp_pair(a1, mp_cell);
    let a3 = ad_cell(a2, w7071_cell);
    let (a4, coeffr_st, skip1) = ts_cell(a3);
    let a5 = if skip1 { a4 } else { cs_cell(posmax_cell) };
    let a6 = ad_cell(a5, eps_cell);
    let (a7, l7) = mp_pair(a6, coeffr_st); // MP reads the just-stored COEFFR
    let (a8, coeffq_st, _skip2) = ts_cell(a7);
    Goodeps1Out {
        a: a8,
        l: l7,
        z: 0o2647,
        q: 0,
        steps: if skip1 { 10 } else { 11 },
        coeffr_cell: 0o1627,
        coeffr_st,
        coeffq_cell: 0o1626,
        coeffq_st,
    }
}

// --- GOODEPS2 (AOSTASK_AND_AOSJOB.agc, b20 @0o2635, 10 words) --------------

/// Result of [`goodeps2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goodeps2Out {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub coeffr_st: u16,
    pub coeffq_st: u16,
}

/// `GOODEPS2` (AOSTASK_AND_AOSJOB.agc, LUMINARY131 b20 @0o2635, 10 words):
/// `CA EPSILON / EXTEND / MP .35356 / AD -.7071 / TS COEFFQ / CS EPSILON /
/// AD NEGMAX / EXTEND / MP COEFFQ / TS COEFFR`, falling through to the
/// JACCUV head 0o2647. Comanche-absent. Word truth: `CA -EPSILON` assembles
/// the plain EPSILON cell 0o155; NEGMAX pool word reads +1 (ones-complement
/// guard); second MP re-reads the just-stored COEFFQ cell 0o1626.
#[must_use]
pub fn goodeps2(eps_cell: u16, mp_cell: u16, w7071n_cell: u16, negmax_cell: u16) -> Goodeps2Out {
    let a1 = ca_cell(eps_cell);
    let (a2, _l2) = mp_pair(a1, mp_cell);
    let a3 = ad_cell(a2, w7071n_cell);
    let (a4, coeffq_st, skip1) = ts_cell(a3);
    let a5 = if skip1 { a4 } else { cs_cell(eps_cell) };
    let a6 = ad_cell(a5, negmax_cell);
    let (a7, l7) = mp_pair(a6, coeffq_st);
    let (a8, coeffr_st, _skip2) = ts_cell(a7);
    Goodeps2Out {
        a: a8,
        l: l7,
        z: 0o2647,
        q: 0,
        steps: if skip1 { 9 } else { 10 },
        coeffr_st,
        coeffq_st,
    }
}

// --- SOMEAOS (AOSTASK_AND_AOSJOB.agc, b20 @0o3450, 7 words) ----------------

/// Result of [`someaos`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SomeaosOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub dbb3_cell: u16,
    pub dbb3_st: u16,
    pub dbb4_cell: u16,
    pub dbb4_st: u16,
}

/// `SOMEAOS` (AOSTASK_AND_AOSJOB.agc, LUMINARY131 b20 @0o3450, 7 words):
/// `CA DBVAL3 / INDEX -SIGNAOS / TS DBB3 / AD A / INDEX SIGNAOS / TS DBB4 /
/// TCF SKIPDB2` (TCF word 0o013462 raw lands 0o3462, SKIPDB2 ported).
/// Comanche-absent. Quirks: the ONE-SHOT INDEX folds drive both TS store
/// cells: `s15_add(0o054146, C(0o164)) & 0o1777` and
/// `s15_add(0o054145, C(0o163)) & 0o1777` — with the -0 seed C(0o163) =
/// 0o77777 the end-around sum lands the store back on 0o145 (fold of -1 is
/// a no-op mod 12 bits); a +2 seed moves DBB4 to 0o147. Returned store
/// cells must be used for the read-back asserts.
#[must_use]
pub fn someaos(dbval3_cell: u16, negsign_raw: u16, signaos_raw: u16) -> SomeaosOut {
    let a1 = ca_cell(dbval3_cell);
    let (_f1, store1) = idx_fold_cells(0o054146, negsign_raw);
    let (a2, dbb3_st, _skip1) = ts_cell(a1);
    let a3 = ad_cell(a2, a2); // AD A: register arm, raw doubling
    let (_f2, store2) = idx_fold_cells(0o054145, signaos_raw);
    let (a4, dbb4_st, _skip2) = ts_cell(a3);
    SomeaosOut {
        a: a4,
        z: 0o3462,
        q: 0,
        steps: 7,
        dbb3_cell: store1,
        dbb3_st,
        dbb4_cell: store2,
        dbb4_st,
    }
}

// --- 1/ACCSET (AOSTASK_AND_AOSJOB.agc, b21 @0o3645, 5 words) ---------------

/// Result of [`oneaccset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OneaccsetOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub aosq_st: u16,
    pub aosr_st: u16,
    pub alphaq_st: u16,
    pub alphar_st: u16,
}

/// `1/ACCSET` (AOSTASK_AND_AOSJOB.agc, LUMINARY131 b21 @0o3645, 5 words):
/// `CAF ZERO / TS AOSQ / TS AOSR / TS ALPHAQ / TS ALPHAR`, falling through
/// to 1/ACCJOB@0o3652 (TC BANKCALL head pinned). Comanche-absent. Quirks:
/// CAF pool word reads cell 0o4755 live (zero); word-truth store cells
/// 0o1536/0o1540/0o1424/0o1425 (symtab era-vals 0o3136/0o3140/0o3024 are
/// flag-polluted); A = 0 never arms a TS clamp. FN name avoids the leading
/// digit (FN_OVERRIDES).
#[must_use]
pub fn oneaccset(zero_cell: u16) -> OneaccsetOut {
    let a1 = ca_cell(zero_cell);
    let aosq_st = ts15(a1);
    let aosr_st = ts15(a1);
    let alphaq_st = ts15(a1);
    let alphar_st = ts15(a1);
    OneaccsetOut { a: a1, z: 0o3652, q: 0, steps: 5, aosq_st, aosr_st, alphaq_st, alphar_st }
}

// --- COMMFX (AGC_BLOCK_TWO_SELF-CHECK.agc, b43 @0o3552, 6 words) -----------

/// Result of [`commfx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommfxOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub skeep7_st: u16,
    pub skeep1_st: u16,
    pub skeep3_st: u16,
    pub skeep5_st: u16,
}

/// `COMMFX` (AGC_BLOCK_TWO_SELF-CHECK.agc, LUMINARY131 b43 superbank
/// @0o3552, 6 words): `TS SKEEP7 / CA S+ZERO / TS SKEEP1 / TS SKEEP3 /
/// CA S+1 / TS SKEEP5`, falling through to COMADRS@0o3560. Comanche-absent.
/// Quirks: an A -0 seed (0x7FFF, ragc band 0x4000) arms the first TS clamp:
/// A := +1, `CA S+ZERO` skipped (5 steps, same 0o3560 landing — the clamp
/// eats the skip slot inside its own step); S+ZERO/S+1 are constant-pool
/// cells 0o4755/0o4753 fed live (0 and +1).
#[must_use]
pub fn commfx(a_in: u16, zero_cell: u16, one_cell: u16) -> CommfxOut {
    let (a1, skeep7_st, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(zero_cell) };
    let skeep1_st = ts15(a2);
    let skeep3_st = ts15(a2);
    let a4 = ca_cell(one_cell);
    let skeep5_st = ts15(a4);
    CommfxOut {
        a: a4,
        z: 0o3560,
        q: 0,
        steps: if skip { 5 } else { 6 },
        skeep7_st,
        skeep1_st,
        skeep3_st,
        skeep5_st,
    }
}

// --- FXFX (AGC_BLOCK_TWO_SELF-CHECK.agc, b43 @0o3570, 12 words) ------------

/// Result of [`fxfx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FxfxOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub skeep7_st: u16,
    pub skeep3_st: u16,
    pub skeep1_st: u16,
    pub skeep5_st: u16,
}

/// `FXFX` (AGC_BLOCK_TWO_SELF-CHECK.agc, LUMINARY131 b43 superbank @0o3570,
/// 12 words): `CS A / TS SKEEP7 / EXTEND / BZF +3 / CA SBIT12 / TC +2 /
/// CA SBNK03 / TS SKEEP3 / CA S+ZERO / TS SKEEP1 / CA S+1 / TS SKEEP5`,
/// falling through to FXADRS@0o3604. Comanche-absent. Quirks: the BZF word
/// 0o013576 has exb nibble 1 in its operand field — with EXTEND latched it
/// is the extended zero-test (branch on A raw 0 or -0, raw land 0o3576, no
/// Q park); when the TS clamp eats the EXTEND, the SAME word plain-decodes
/// as TCF and jumps to 0o3576 UNCONDITIONALLY (9 steps); the nonzero leg
/// runs CA SBIT12 / TC +2 (op-0 TC parks Q := own+1 = 0o3576, raw land
/// 0o3577) for 11 steps. All legs land 0o3604.
#[must_use]
pub fn fxfx(a_in: u16, sbnk03_cell: u16, sb12_cell: u16, zero_cell: u16, one_cell: u16) -> FxfxOut {
    let a1 = cs_raw(a_in);
    let (a2, skeep7_st, skip) = ts_cell(a1);
    let nonzero_leg = !skip && a2 != 0 && a2 != 0xFFFF;
    let (skeep3_st, q, steps) = if nonzero_leg {
        (ts15(ca_cell(sb12_cell)), 0o3576u16, 11u8)
    } else {
        (ts15(ca_cell(sbnk03_cell)), 0, if skip { 9 } else { 10 })
    };
    let a5 = ca_cell(zero_cell);
    let skeep1_st = ts15(a5);
    let a7 = ca_cell(one_cell);
    let skeep5_st = ts15(a7);
    FxfxOut { a: a7, z: 0o3604, q, steps, skeep7_st, skeep3_st, skeep1_st, skeep5_st }
}

// --- NOEBANK (AGC_BLOCK_TWO_SELF-CHECK.agc, b43 @0o3407, 5 words) ----------

/// Result of [`noebank`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoebankOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub skeep2_st: u16,
    pub skeep7_st: u16,
    pub skeep3_st: u16,
}

/// `NOEBANK` (AGC_BLOCK_TWO_SELF-CHECK.agc, LUMINARY131 b43 superbank
/// @0o3407, 5 words): `TS SKEEP2 / CA ERASCON1 / TS SKEEP7 / CA ERASCON2 /
/// TS SKEEP3`, falling through to ERASLOOP@0o3414 (INHINT head pinned).
/// Comanche-absent. Quirks: ERASCON1/ERASCON2 are WINDOWED b43 cells
/// 0o3257/0o3260 fed live (0o61 / 0o1373); a -0 A seed arms the TS clamp:
/// A := +1, ERASCON1 read skipped (4 steps, same landing).
#[must_use]
pub fn noebank(a_in: u16, erascon1_cell: u16, erascon2_cell: u16) -> NoebankOut {
    let (a1, skeep2_st, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(erascon1_cell) };
    let skeep7_st = ts15(a2);
    let a4 = ca_cell(erascon2_cell);
    let skeep3_st = ts15(a4);
    NoebankOut { a: a4, z: 0o3414, q: 0, steps: if skip { 4 } else { 5 }, skeep2_st, skeep7_st, skeep3_st }
}

// --- IMUBACK (IMU_PERFORMANCE_TESTS_2.agc, b37 @0o2005, 5 words) -----------

/// Result of [`imuback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImubackOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub ndxctr_st: u16,
    pub torqndx_st: u16,
    pub torqndx1_st: u16,
    pub ovflowck_st: u16,
}

/// `IMUBACK` (IMU_PERFORMANCE_TESTS_2.agc, LUMINARY131 b37 @0o2005, 5 words):
/// `CA ZERO / TS NDXCTR / TS TORQNDX / TS TORQNDX+1 / TS OVFLOWCK`, falling
/// through to NBPOSPL@0o2012. Comanche-absent. Quirks: word-truth store
/// cells 0o1414/0o1440/0o1441/0o1576 (symtab era-vals 0o2414/0o2440/0o2576
/// flag-polluted, sw-43 rule); ZERO pool cell fed live.
#[must_use]
pub fn imuback(zero_cell: u16) -> ImubackOut {
    let a1 = ca_cell(zero_cell);
    let ndxctr_st = ts15(a1);
    let torqndx_st = ts15(a1);
    let torqndx1_st = ts15(a1);
    let ovflowck_st = ts15(a1);
    ImubackOut { a: a1, z: 0o2012, q: 0, steps: 5, ndxctr_st, torqndx_st, torqndx1_st, ovflowck_st }
}

// ===========================================================================
// sw-45 real-logic tier batch 16 (sweep47): seven self-contained roots —
// P51-P53 b15 (R59E), AOTMARK b7 (REMARK, DODAT), P-AXIS b16 (TURNOFFQ),
// THROTTLE b31 (WHATOUT), PINBALL b41 superbank (UPDATVB), block-two
// self-check b43 superbank (0EBANK). All landing words pinned, NEVER
// executed. Pool/fixed cells fed LIVE through the window.
// ===========================================================================

/// Result of [`r59e`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R59eOut {
    /// A at the landing (masked CS image + L).
    pub a: u16,
    /// L after `MP BIT7` (detent bits shifted into L).
    pub l: u16,
    /// Landed Z (fall-through).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
    /// AOTCODE (cell 0o0734) store: `wr15(A)`.
    pub aotcode_st: u16,
}

/// `R59E` @b15:0o2445 (P51-P53): `CAF SEVEN(0o4757 LIVE=7) / MASK
/// POSCODE(0o1241) / EXTEND / MP BIT7(0o4745 LIVE=0o100) / CS
/// HIGH9(0o7747 fixed LIVE) / MASK AOTCODE(0o0734) / AD L / TS
/// AOTCODE`, falling through to the R59OUT head 0o2455 (`TC BANKCALL`
/// word 0o004616, pinned, NEVER executed). MASK is engine-form
/// `a & rd15(cell)` (sw-43); the EXT MP pair follows [`mp_pair`]; the
/// CS-fed MASK keeps bit15 == bit14, so the `TS` clamp is structurally
/// UNARMED on every vector (8 steps, no skip). Word truth: TS word
/// 0o054734, k 0o4734 through the 11-bit store port = cell 0o0734.
/// Comanche-absent.
#[must_use]
pub fn r59e(
    seven_pool: u16,
    poscode_cell: u16,
    bit7_pool: u16,
    high9_word: u16,
    aotcode_cell: u16,
) -> R59eOut {
    let a1 = ca_cell(seven_pool);
    let a2 = mask15(a1, poscode_cell);
    let (_a3, l3) = mp_pair(a2, bit7_pool);
    let a4 = cs_cell(high9_word);
    let a5 = mask15(a4, aotcode_cell);
    let a6 = ad_cell(a5, l3); // AD L: se(L)
    let (a7, aotcode_st, _skip) = ts_cell(a6); // MASK-fed: clamp dead
    R59eOut { a: a7, l: l3, z: 0o2455, steps: 8, aotcode_st }
}

/// Result of [`remark`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemarkOut {
    /// A at the tail (MP result).
    pub a: u16,
    /// L after `MP BIT6`.
    pub l: u16,
    /// Landed Z (fall-through).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
    /// MKDEX (cell 0o1552) store: `wr15(A)`.
    pub mkdex_st: u16,
}

/// `REMARK` @b7:0o2576 (AOTMARK): `CAF PRIO3(0o5015 fixed LIVE=0o3000) /
/// MASK MARKSTAT(0o1307) / EXTEND / MP BIT6(0o4746 LIVE=0o40) / TS
/// MKDEX(0o1552)`, falling through to the SURFJOB head 0o2603 (`CAF
/// PRIO15` word 0o035025, pinned, NEVER executed). The `MP` result
/// arrives through the rd15 image (bit15 == bit14) — TS clamp dead, 5
/// steps. Word truth: TS 0o055552, 11-bit store port = cell 0o1552 (the
/// symtab era-flag 0o3552 is flag-polluted). Comanche-absent.
#[must_use]
pub fn remark(pryo3_word: u16, markstat_cell: u16, bit6_pool: u16) -> RemarkOut {
    let a1 = ca_cell(pryo3_word);
    let a2 = mask15(a1, markstat_cell);
    let (a3, l3) = mp_pair(a2, bit6_pool);
    let (a4, mkdex_st, _skip) = ts_cell(a3); // MP-fed: clamp dead
    RemarkOut { a: a4, l: l3, z: 0o2603, steps: 5, mkdex_st }
}

/// Result of [`dodat`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DodatOut {
    /// A at the leg exit.
    pub a: u16,
    /// Landed Z (per leg).
    pub z: u16,
    /// Executed instruction count (7 / 10 / 11 per leg).
    pub steps: u8,
    /// XYMARK (cell 0o1551) store: `wr15(MP result)`.
    pub xymark_st: u16,
}

/// `DODAT` @b7:0o2074 (AOTMARK): `CAF HIGH9(0o7747 fixed LIVE) / MASK
/// AOTCODE(0o0734) / EXTEND / MP BIT9(0o4743 LIVE=0o400) / TS
/// XYMARK(0o1551) / EXTEND / BZMF GETDAT / AD NEG7(0o5650 fixed LIVE) /
/// EXTEND / BZF CODE7 / TCF CODE1TO6`. ragc `bzmf` takes unless the RAW
/// A sits in `0 < a < 0x8000` (detent 0 -> GETDAT 0o2063, 7 steps); ragc
/// extended `bzf` (operand >= 0o2000 = exb nibble 1, sw-44 dual-decode)
/// branches on raw A 0 or 0xFFFF -> CODE7 0o2107, 10 steps; else TCF
/// raw-lands CODE1TO6 0o2123, 11 steps. All three heads pinned, NEVER
/// executed. Comanche-absent.
#[must_use]
pub fn dodat(high9_word: u16, aotcode_cell: u16, bit9_pool: u16, neg7_word: u16) -> DodatOut {
    let a1 = ca_cell(high9_word);
    let a2 = mask15(a1, aotcode_cell);
    let (a3, _l3) = mp_pair(a2, bit9_pool);
    let (a4, xymark_st, _skip) = ts_cell(a3); // MP-fed: clamp dead
    if !(a4 != 0 && a4 < 0x8000) {
        return DodatOut { a: a4, z: 0o2063, steps: 7, xymark_st };
    }
    let a5 = ad_cell(a4, neg7_word);
    if a5 == 0 || a5 == 0xFFFF {
        return DodatOut { a: a5, z: 0o2107, steps: 10, xymark_st };
    }
    DodatOut { a: a5, z: 0o2123, steps: 11, xymark_st }
}

/// Output of [`turnoffq`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnoffqOut {
    /// NEGUQ (cell 0o1501) store: `wr15(raw A)`.
    pub neguq: u16,
    /// QACCDOT (cell 0o1510): `wr15(A)` when the clamp did NOT skip it,
    /// else the untouched seed.
    pub qaccdot: u16,
    /// A at the landing.
    pub a: u16,
    /// io channel 12 after the accumulate-style WAND (`n & 0o7777`).
    pub chan12: u16,
    /// QGIMTIMR (cell 0o1631) store (se-fed, clamp dead).
    pub qgimtimr: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count (7 armed-skip vs 8).
    pub steps: u8,
}

/// `TURNOFFQ` @b16:0o2714 (P-AXIS_RCS_AUTOPILOT): Q-axis twin of
/// [`turnoffr`]. `TS NEGUQ(0o1501) / TS QACCDOT(0o1510) / CS
/// QGIMBITS(0o5007 fixed LIVE) / EXTEND / WAND CHAN12(word 0o003012) /
/// CAF NEGMAX(0o4735 LIVE) / TS QGIMTIMR(0o1631) / TCF CHKRTIMR`. An
/// armed raw-A clamp SKIPS the second TS (7 steps vs 8). `wand` is
/// accumulate-style AND through the 0o7777 io mask. TCF word 0o012672
/// (exb nibble 1, plain-decoded, no EXTEND consumer) raw-lands 0o2672 —
/// the CHKRTIMR head (`AD RGIMTIMR` word 0o011633, pinned, NEVER
/// executed). Comanche-absent.
#[must_use]
pub fn turnoffq(a_seed: u16, qgimb_word: u16, io12: u16, negmax_pool: u16, qacc_seed: u16) -> TurnoffqOut {
    let (a1, neguq, skip) = ts_cell(a_seed);
    let qaccdot = if skip { qacc_seed } else { wr15(a1) };
    let a3 = cs_cell(qgimb_word);
    let w = wand15(a3, io12);
    let a5 = ca_cell(negmax_pool);
    let (_a6, qgimtimr, _sk) = ts_cell(a5); // se-fed: clamp dead
    TurnoffqOut { neguq, qaccdot, a: a5, chan12: w.chan11, qgimtimr, z: 0o2672, steps: if skip { 7 } else { 8 } }
}

/// Output of [`whatout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhatoutOut {
    /// PIFPSET (cell 0o1606) store: `wr15(raw A)` whatever the clamp.
    pub pifpset: u16,
    /// FCOLD (cell 0o1620) store: `wr15(A)` post-clamp / post-CS.
    pub fcold: u16,
    /// PIF (cell 0o1612) store.
    pub pif: u16,
    /// RTNHOLD (cell 0o1607) after the ragc `qxch`: `wr15(old Q)`.
    pub rtnhold: u16,
    /// Q after the swap: `rd15(old RTNHOLD)`.
    pub q: u16,
    /// A at the landing.
    pub a: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count (6 armed-skip vs 7).
    pub steps: u8,
}

/// `WHATOUT` @b31:0o2330 (THROTTLE_CONTROL_ROUTINES): `TS PIFPSET(0o1606)
/// / CS ZERO(0o4755 LIVE) / TS FCOLD(0o1620) / TS PIF(0o1612) / EXTEND /
/// QXCH RTNHOLD(0o1607) / TCF DOIT`. An armed raw-A clamp on the first TS
/// clamps A (0o000001 / 0o177776) and SKIPS `CS ZERO` (6 steps vs 7); the
/// clamped image and the `~se(0)` = 0xFFFF image both leave the FCOLD/PIF
/// clamps unarmed (bit15 == bit14). `QXCH` word 0o023607 uses the 11-bit
/// `get_kaddr_ram` = cell 0o1607: Q <-> cell swap through the s15 ports
/// (SETMAXDB shape). TCF word 0o012251 raw-lands 0o2251 — the DOIT head
/// (`CA PIF` word 0o031612, pinned, NEVER executed). Comanche-absent.
#[must_use]
pub fn whatout(a_seed: u16, zero_pool: u16, q_seed: u16, rtnhold_seed: u16) -> WhatoutOut {
    let (a1, pifpset, skip) = ts_cell(a_seed);
    let a2 = if skip { a1 } else { cs_cell(zero_pool) };
    let (a3, fcold, _s1) = ts_cell(a2); // cs/clamp images: dead
    let (_a4, pif, _s2) = ts_cell(a3); // se-fed: clamp dead
    WhatoutOut {
        pifpset,
        fcold,
        pif,
        rtnhold: wr15(q_seed),
        q: rd15(rtnhold_seed),
        a: a3,
        z: 0o2251,
        steps: if skip { 6 } else { 7 },
    }
}

/// Output of [`updatvb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatvbOut {
    /// A at the landing (`CA VERBREG` image).
    pub a: u16,
    /// Q after `XCH Q`: `overflow_correction(a_in)` (ragc `xch` pre-applies
    /// oc, then writes the A/Q register raw — 0x4000 seeds normalize to 0).
    pub q: u16,
    /// Landed Z (fall-through).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
    /// UPDATRET (cell 0o0117) store: `wr15(rd15(old Q))`.
    pub updatret_st: u16,
    /// DSPCOUNT (cell 0o0776) store: `wr15(CAF VD1 image)`.
    pub dspcount_st: u16,
}

/// `UPDATVB` @b41:0o2342 (PINBALL, superbank window): `XCH Q / TS
/// UPDATRET(0o0117) / CAF VD1(0o4360 fixed LIVE=0o23) / TS
/// DSPCOUNT(0o0776) / CA VERBREG(0o1000)`, falling through to the UPDAT1
/// head word itself — engine Z = `C(0o2347)` = `0o004635` (the TC POSTJUMP
/// word value, pinned, NEVER executed). `XCH Q` (word 0o056002, k = 2)
/// swaps Q RAW into A and stores `oc(old A)` into Q (ragc xch pre-oc,
/// A/Q registers then write raw — the 0x4000 band collapses to 0); the
/// 0x4000 band seed (e.g.
/// Q = 0o54321) ARMS the first TS clamp (A clamps to +1, UPDATRET still
/// keeps `wr15(pre-clamp)`), and the in-word skip slot eats the CAF —
/// 4 steps armed vs 5 unarmed, both landing Z := 0o2347 with the landing
/// word NEVER fetched (the +1 step overshoot that runs the TC POSTJUMP
/// word is the sw-27 skip-slot rule, not a root step). The CAF/CA images
/// never re-arm. Word truth: TS k 0o4117/0o4776 through the 11-bit store
/// port = cells 0o0117/0o0776. Comanche-absent.
#[must_use]
pub fn updatvb(a_in: u16, q_seed: u16, vd1_word: u16, verbreg_cell: u16) -> UpdatvbOut {
    let a1 = q_seed; // XCH Q: A := RAW old Q (read_s15 skips A/Q correction)
    let (a2, updatret_st, skip) = ts_cell(a1); // 0x4000 band ARMS (+1 clamp)
    let a3 = ca_cell(vd1_word);
    let feed = if skip { a2 } else { a3 };
    let (_a4, dspcount_st, _skip2) = ts_cell(feed); // images: clamp dead
    let a5 = ca_cell(verbreg_cell);
    UpdatvbOut { a: a5, q: overflow_correction(a_in), z: 0o2347, steps: if skip { 4 } else { 5 }, updatret_st, dspcount_st }
}

/// Output of [`zeroebank`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroebankOut {
    /// A at the landing (`CA S10BITS` image).
    pub a: u16,
    /// EBANK cell 0o3 read-back after `TS EBANK`: `wr15(a) & 0o3400`
    /// through the EB port re-encode.
    pub eb_readback: u16,
    /// Q parked by the final `TC` (own + 1 = 0o3373).
    pub q: u16,
    /// Landed Z.
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
    /// SKEEP7 (cell 0o1377) store: `wr15(C(ERASCON3))`.
    pub skeep7_st: u16,
    /// SKEEP3 (cell 0o1373) store: `wr15(C(S10BITS))`.
    pub skeep3_st: u16,
}

/// `0EBANK` @b43:0o3366 (AGC_BLOCK_TWO_SELF-CHECK, superbank window):
/// `CA S+ZERO(0o4755 LIVE) / TS EBANK(cell 0o3) / CA
/// ERASCON3(0o3261 window LIVE) / TS SKEEP7(0o1377) / CA
/// S10BITS(0o5012 fixed LIVE) / TS SKEEP3(0o1373) / TC ERASLOOP`.
/// `TS EBANK` drives the bank port: read-back `wr15(a) & 0o3400`
/// (ts_eb); the pool-zero A makes it 0. All TS feeds are `rd15` images —
/// clamps dead, 7 steps. The final `TC` (op0) parks Q := own + 1 = 0o3373
/// and raw-lands 0o3414 — the ERASLOOP head (`INHINT` word 0o000004,
/// pinned, NEVER executed, same landing as NOEBANK sw-44). Comanche
/// shares the ERAS block (COMMFX/NOEBANK were SHARED-VERBATIM, sweep46).
#[must_use]
pub fn zeroebank(zero_pool: u16, erascon3_word: u16, s10bits_word: u16) -> ZeroebankOut {
    let a1 = ca_cell(zero_pool);
    let eb_readback = ts_eb(a1); // TS EBANK (reg cell 0o3 port)
    let a3 = ca_cell(erascon3_word);
    let (_a4, skeep7_st, _skip) = ts_cell(a3); // ca image: clamp dead
    let a5 = ca_cell(s10bits_word);
    let (_a6, skeep3_st, _skip2) = ts_cell(a5); // clamp dead
    ZeroebankOut { a: a5, eb_readback, q: 0o3375, z: 0o3414, steps: 7, skeep7_st, skeep3_st }
}

// ===========================================================================
// sw-46 real-logic tier batch 17 (sweep48): eight self-contained roots —
// RADAR_LEADIN b25 (R77IN), SERVICER b33 (R12, DVMON), AOTMARK b7
// (SURFSTOR), P20-P25 b25 (HLIGHT), PINBALL b40 superbank (PROCKEY1),
// IMU-PERF b37 (VALMIS), EXECUTIVE b1 (JOBWAKE2). All landing words
// pinned, NEVER executed. Pool/fixed cells fed LIVE through the window.
// ===========================================================================

/// Result of [`r77in`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R77inOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub rtstloc_st: u16,
}

/// `R77IN` @b25:0o2050 (RADAR_LEADIN_ROUTINES): `CS RTSTLOC(0o1776) / AD
/// RTSTMAX(0o1774) / EXTEND / BZF +3 / CA RTSTLOC / AD TWO(0o4752 win) /
/// TS RTSTLOC / TCF ENDOFJOB(0o5155)`. Word truth: RTSTLOC/RTSTMAX cells
/// 0o1776/0o1774 (symtab era flags 0o2376/0o2374 polluted, sw-43). The
/// `BZF +3` word 0o012056 carries the exb nibble (operand >= 0o2000,
/// sw-44 dual-decode): EXTEND-latched it is the extended zero-test, raw A
/// +0/-0 raw-lands cell 0o2056 (the TS word) with NO Q park, re-entering
/// the root's own tail (6 steps); otherwise the CA/AD leg runs (8 steps).
/// TS clamp unarmed on both legs (sums land in 0x0000/0xC000 bands or the
/// armed CA leg below). TCF raw-lands 0o5155 (Q untouched). Comanche-absent.
#[must_use]
pub fn r77in(rtstloc_cell: u16, rtstmax_cell: u16, two_pool: u16) -> R77inOut {
    let a2 = ad_cell(cs_cell(rtstloc_cell), rtstmax_cell);
    if bzf_raw(a2) {
        // Re-enter at 0o2056: TS RTSTLOC (unarmed) then TCF ENDOFJOB.
        let (a3, rtstloc_st, _skip) = ts_cell(a2);
        return R77inOut { a: a3, z: 0o5155, steps: 6, rtstloc_st };
    }
    let a3 = ca_cell(rtstloc_cell);
    let a4 = ad_cell(a3, two_pool);
    let (a5, rtstloc_st, skip) = ts_cell(a4);
    R77inOut { a: a5, z: if skip { 0o2060 } else { 0o5155 }, steps: 6 + 2 - u8::from(skip), rtstloc_st }
}

/// Result of [`r12`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R12Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `R12` @b33:0o2506 (SERVICER): `CS FLGWRD11(0o0107) / MASK
/// NOLRRBIT(0o4742 win) / EXTEND / BZF CONTSERV(0o2545) / CS FLGWRD11 /
/// MASK NO511BIT(0o4751 win) / EXTEND / BZF UPDATCHK(0o3115)`. Both BZF
/// words carry the exb nibble (operands >= 0o2000, sw-44): EXTEND-latched
/// extended zero-test, raw-lands with NO Q park; MASK-fed A can only hit
/// +0 (pool masks are small positives). MASK is engine-form `a & rd15`
/// (sw-43). No fall-through arm runs past word 8 (all seeds take one BZF
/// or fall to HITEST@0o2516). Comanche-absent (CM SERVICER207 differs).
#[must_use]
pub fn r12(flgwrd11_cell: u16, nolrr_pool: u16, no511_pool: u16) -> R12Out {
    let a2 = mask15(cs_cell(flgwrd11_cell), nolrr_pool);
    if bzf_raw(a2) {
        return R12Out { a: a2, z: 0o2545, steps: 4 };
    }
    let a4 = mask15(cs_cell(flgwrd11_cell), no511_pool);
    if bzf_raw(a4) {
        return R12Out { a: a4, z: 0o3115, steps: 8 };
    }
    R12Out { a: a4, z: 0o2516, steps: 8 }
}

/// Result of [`dvmon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DvmonOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub flagwrd2_st: Option<u16>,
}

/// `DVMON` @b33:0o2314 (SERVICER): `CS DVTHRUSH(0o1250) / AD
/// ABDELV(0o1245) / EXTEND / BZMF LOTHRUST(0o2352) / CS FLAGWRD2(0o0076) /
/// MASK STEERBIT(0o4741 win) / ADS FLAGWRD2`, falling through to the
/// DVCNTSET head 0o2323 (pinned, NEVER executed). ragc `bzmf` takes unless
/// the RAW A sits in `0 < a < 0x8000` (4 steps, Z raw-lands 0o2352, NO Q
/// park). ADS stores `wr15(sum)`. Comanche-absent (CM SERVICER207 differs).
#[must_use]
pub fn dvmon(dvthrush_cell: u16, abdelv_cell: u16, flagwrd2_cell: u16, steerbit_pool: u16) -> DvmonOut {
    let a2 = ad_cell(cs_cell(dvthrush_cell), abdelv_cell);
    if !(a2 != 0 && a2 < 0x8000) {
        return DvmonOut { a: a2, z: 0o2352, steps: 4, flagwrd2_st: None };
    }
    let a4 = mask15(cs_cell(flagwrd2_cell), steerbit_pool);
    let (a5, flagwrd2_st) = ads_cell(a4, flagwrd2_cell);
    DvmonOut { a: a5, z: 0o2323, steps: 7, flagwrd2_st: Some(flagwrd2_st) }
}

/// Result of [`surfstor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfstorOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub ruptreg1_st: u16,
    pub markstat_st: u16,
}

/// `SURFSTOR` @b7:0o2520 (AOTMARK): `CAF ZERO(0o4755 win) / TS
/// RUPTREG1(0o0070) / CS MARKSTAT(0o1307) / MASK PRIO3(0o5015 win) / ADS
/// MARKSTAT`, falling through to the VACSTOR head 0o2525 (`CAF LOW9` word
/// 0o035004, pinned, NEVER executed). CAF-fed TS clamp is structurally
/// UNARMABLE (bit15 == bit14, sw-17); MASK engine-form `a & rd15` (sw-43);
/// ADS stores `wr15(sum)`. 5 steps, single leg. Comanche-absent.
#[must_use]
pub fn surfstor(zero_pool: u16, markstat_cell: u16, prio3_pool: u16) -> SurfstorOut {
    let a1 = ca_cell(zero_pool);
    let ruptreg1_st = ts15(a1);
    let a3 = mask15(cs_cell(markstat_cell), prio3_pool);
    let (a4, markstat_st) = ads_cell(a3, markstat_cell);
    SurfstorOut { a: a4, z: 0o2525, steps: 5, ruptreg1_st, markstat_st }
}

/// Result of [`hlight`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlightOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub steps: u8,
    pub itemp5_st: u16,
}

/// `HLIGHT` @b25:0o3620 (P20-P25): `TS ITEMP5(0o0065) / CA HLITE(0o4747
/// win) / TS L / CA LRALTBIT(0o4747 win — SAME cell as HLITE)`, falling
/// through to the BOTHLITS head 0o3624 (`MASK RADMODES` word 0o070110,
/// pinned, NEVER executed). TS-first raw-A root: arms on the 0x4000/0x8000
/// bands, clamps A to +1/-2, stores `wr15(pre-clamp A)`, and skips the CA
/// (3 steps vs 4, sw-45 armed-TS shorter land). `TS L` stores through the
/// oc port. Comanche-absent (CM has no P20-P25).
#[must_use]
pub fn hlight(a_in: u16, hlite_pool: u16) -> HlightOut {
    let (a1, itemp5_st, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(hlite_pool) };
    let l = ts15(a2);
    let a3 = ca_cell(hlite_pool);
    HlightOut { a: a3, l, z: 0o3624, steps: if skip { 3 } else { 4 }, itemp5_st }
}

/// Result of [`prockey1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prockey1Out {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub reqret_st: u16,
    pub dspcount_st: u16,
}

/// `PROCKEY1` @b40:0o3514 (PINBALL superbank, FBANK 0o30 + channel-7 bit
/// 0o100 unshifted): `CAF ZERO(0o4755 win) / TS REQRET(0o1012) / CS
/// VD1(0o4360 fixed win) / TS DSPCOUNT(0o0776) / TC VBPROC(0o3476)`.
/// `tc` parks Q := 0o3521 (own+1) and raw-lands Z 0o3476. CS-fed TS clamp
/// unarmable (sw-30). 5 steps, single leg. Comanche-absent.
#[must_use]
pub fn prockey1(zero_pool: u16, vd1_word: u16) -> Prockey1Out {
    let a1 = ca_cell(zero_pool);
    let reqret_st = ts15(a1);
    let a2 = cs_cell(vd1_word);
    let dspcount_st = ts15(a2);
    Prockey1Out { a: a2, z: 0o3476, q: 0o3521, steps: 5, reqret_st, dspcount_st }
}

/// Result of [`valmis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValmisOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub dsptem2_1_st: u16,
    pub dsptem2_st: u16,
}

/// `VALMIS` @b37:0o2263 (IMU_PERFORMANCE_TESTS_2): `CA DRIFTO / TS
/// DSPTEM2+1 / CA ZERO(0o4755 win) / TS DSPTEM2 / TC SHOW(0o2457)`. Word
/// truth: DRIFTO cell 0o1502, DSPTEM2 pair 0o1050/0o1047 (symtab era vals
/// 0o2502/0o1047 flag-polluted, sw-43 rule). `tc` parks Q := 0o2270,
/// raw-lands Z 0o2457. 5 steps, single leg. Comanche-absent.
#[must_use]
pub fn valmis(drifto_cell: u16, zero_pool: u16) -> ValmisOut {
    let a1 = ca_cell(drifto_cell);
    let dsptem2_1_st = ts15(a1);
    let a2 = ca_cell(zero_pool);
    let dsptem2_st = ts15(a2);
    ValmisOut { a: a2, z: 0o2457, q: 0o2270, steps: 5, dsptem2_1_st, dsptem2_st }
}

/// Result of [`jobwake2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jobwake2Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub exectem1_st: u16,
    pub locctr_st: u16,
}

/// `JOBWAKE2` @b1:0o3024 (EXECUTIVE): `TS EXECTEM1(0o0061) / CAF
/// ZERO(0o4755 win) / TS LOCCTR(0o0064) / CAF NO.CORES(0o2635 window)`,
/// falling through to the JOBWAKE4 head 0o3030 (`TS EXECTEM2` word
/// 0o054062, pinned, NEVER executed). TS-first raw-A root: armed arms skip
/// the CAF ZERO (sw-45 armed-TS-skips-mid-CAF = one FEWER step: 3 vs 4)
/// and TS LOCCTR stores the CLAMPED A (1 or 0xFFFE), not zero. SHARED
/// VERBATIM with Comanche055 EXECUTIVE.agc.
#[must_use]
pub fn jobwake2(a_in: u16, zero_pool: u16, nocores_word: u16) -> Jobwake2Out {
    let (a1, exectem1_st, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(zero_pool) };
    let locctr_st = ts15(a2);
    let a3 = ca_cell(nocores_word);
    Jobwake2Out { a: a3, z: 0o3030, steps: if skip { 3 } else { 4 }, exectem1_st, locctr_st }
}

// --- sw-47 real-logic tier batch 18 (sweep49) --------------------------------
// Eight self-contained roots: PINBALL b40/b41 superbank x2 + b2 fixed,
// IMU_MODE b7, P20-P25 b24/b2 fixed, EXECUTIVE b2 fixed, ALARM_AND_ABORT
// b2 fixed. Landing words pinned in the tests, NEVER executed.

/// Result of [`entpas0`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entpas0Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub decbrnch_st: u16,
    pub dspcount_st: u16,
}

/// `ENTPAS0` @b41:0o2035 (PINBALL superbank): `CAF ZERO(0o4755 win) / TS
/// DECBRNCH(0o0777) / CS VD1(0o4360 fixed) / TS DSPCOUNT(0o0776)`, falling
/// through to the TESTVB head 0o2041 (`CS VERBREG` word 0o041000, pinned,
/// NEVER executed). CAF- and CS-fed TS clamps unarmable (bit15 == bit14,
/// sw-17/sw-30). 4 steps, single leg. SHARED VERBATIM with Comanche055.
#[must_use]
pub fn entpas0(zero_pool: u16, vd1_word: u16) -> Entpas0Out {
    let a1 = ca_cell(zero_pool);
    let decbrnch_st = ts15(a1);
    let a2 = cs_cell(vd1_word);
    let dspcount_st = ts15(a2);
    Entpas0Out { a: a2, z: 0o2041, steps: 4, decbrnch_st, dspcount_st }
}

/// Result of [`dspin11`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dspin11Out {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub dsrel_st: u16,
    pub count_st: u16,
    pub dsexit_st: u16,
}

/// `11DSPIN` @b40:0o3440 (PINBALL superbank): `TS DSREL(0o0141) / CAF
/// TWO(0o4752 win) / TS COUNT(0o0143) / XCH Q / TS DSEXIT(0o0114) / TC
/// DSPIN1(0o3403)`. TS-first raw-A root: both clamp arms live. An armed
/// TS1 skips the CAF (one FEWER step, sw-45). `XCH Q` reads Q raw into A
/// and stores `oc(A)` into Q raw-16 (sw-45); the raw-Q-fed A then arms or
/// not at TS DSEXIT: an armed TS2 skips the `TC` entirely, so the root
/// lands Z at cell 0o3446 (DSPOCTIN head word 0o003356, the landing cell,
/// NEVER executed) and the XCH's oc(A) park survives in Q instead of the
/// TC park 0o3446. TC leg: Q parks 0o3446, raw-lands Z 0o3403. SHARED
/// VERBATIM with Comanche055.
#[must_use]
pub fn dspin11(a_in: u16, q_seed: u16, two_pool: u16) -> Dspin11Out {
    let (a1, dsrel_st, s1) = ts_cell(a_in);
    let a2 = if s1 { a1 } else { ca_cell(two_pool) };
    let count_st = ts15(a2);
    let q_mid = overflow_correction(a2); // XCH Q: oc pre-applied, raw-16 reg store
    let (a4, dsexit_st, s2) = ts_cell(q_seed); // A := raw Q
    let (z, q) = if s2 { (0o3446, q_mid) } else { (0o3403, 0o3446) };
    Dspin11Out { a: a4, z, q, steps: 6 - u8::from(s1) - u8::from(s2), dsrel_st, count_st, dsexit_st }
}

/// Result of [`pipuse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipuseOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `PIPUSE` @b7:0o3264 (IMU_MODE_SWITCHING): `CS ZERO(0o4755 win) / TS
/// PIPAX(0o0037) / TS PIPAY(0o0040) / TS PIPAZ(0o0041)`, falling through
/// to the PIPUSE1 head 0o3270 (`TC CAGETSTQ` word 0o003637, pinned, NEVER
/// executed). CS-fed TS clamps unarmable (sw-30: `~se(w)` keeps bit15 ==
/// bit14). Cells 0o32..0o60 are ragc's SPECIAL-reg window (sw-40): all
/// three TS stores are INVISIBLE there, so the port models only the live
/// state (A, Z, 4 steps). SHARED VERBATIM with Comanche055.
#[must_use]
pub fn pipuse(zero_pool: u16) -> PipuseOut {
    let a1 = cs_cell(zero_pool);
    PipuseOut { a: a1, z: 0o3270, steps: 4 }
}

/// Result of [`r24lem1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R24lem1Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub datagood_st: u16,
    pub omegad_st: u16,
    pub omegad1_st: u16,
}

/// `R24LEM1` @b24:0o3214 (P20-P25): `CAF ZERO(0o4755 win) / TS
/// DATAGOOD(0o3733) / TS OMEGAD(0o3734) / TS OMEGAD+1(0o3735)`, falling
/// through to the R24LEM2 head 0o3220 (`TC PHASCHNG` word 0o005353,
/// pinned, NEVER executed). Word truth: TS k-fields are 0o37xx (bit11 is
/// ADDRESS, sw-30), but ragc `ts` stores through `get_kaddr_ram` — the
/// 11-bit RAM mask moves the stores to 0o1733/0o1734/0o1735 (issue
/// candidate, visible through the era slot). CAF-fed TS clamps unarmable.
/// 4 steps, single leg. Comanche-absent.
#[must_use]
pub fn r24lem1(zero_pool: u16) -> R24lem1Out {
    let a1 = ca_cell(zero_pool);
    let datagood_st = ts15(a1);
    let omegad_st = ts15(a1);
    let omegad1_st = ts15(a1);
    R24lem1Out { a: a1, z: 0o3220, steps: 4, datagood_st, omegad_st, omegad1_st }
}

/// Result of [`jobsleep`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobsleepOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    pub loc_st: u16,
    pub fbank_st: u16,
}

/// `JOBSLEEP` @b2:0o5133 fixed (EXECUTIVE): `TS LOC(0o0164) / CAF
/// EXECBANK(cell 0o5163, live ROM) / TS FBANK(cell 0o4) / TCF
/// JOBSLP1(0o2777)`. TS-first raw-A root, both clamp arms live: armed TS
/// skips only the CAF (sw-27), so TS FBANK stores `wr15(clamped A)` and
/// the run takes 3 steps instead of 4. `TS FBANK` moves the window: cell
/// 0o4 re-encodes as `w & 0x7C00` (fbank << 10). TCF unconditional, raw-
/// lands Z 0o2777, no park. SHARED VERBATIM with Comanche055.
#[must_use]
pub fn jobsleep(a_in: u16, execbank_word: u16) -> JobsleepOut {
    let (a1, loc_st, skip) = ts_cell(a_in);
    let a2 = if skip { a1 } else { ca_cell(execbank_word) };
    let fbank_st = wr15(a2) & 0x7C00;
    JobsleepOut { a: a2, z: 0o2777, steps: if skip { 3 } else { 4 }, loc_st, fbank_st }
}

/// Result of [`progalarm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgalarmOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub steps: u8,
    pub failreg_st: u16,
    pub dsptab_st: u16,
}

/// `PROGLARM` @b2:0o5614 fixed (ALARM_AND_ABORT): `LXCH FAILREG+2(0o0377)
/// / CS DSPTAB+11D(0o1035 — 11 DECIMAL = 0o13, word truth) / MASK
/// OCT40400(cell 0o5632, live ROM 0o40400) / ADS DSPTAB+11D`, falling
/// through to the MULTEXIT head 0o5620 (`XCH ITEMP1` word 0o056061,
/// pinned, NEVER executed). LXCH cell: L := `wr15(rd15(cell))`, cell :=
/// `wr15(old L)`; MASK engine form `a & rd15` (sw-43); ADS stores
/// `wr15(sum)`. No control words: 4 steps, single leg. COMANCHE DIFFERS
/// (Comanche PROGLARM omits the LXCH word).
#[must_use]
pub fn progalarm(l_seed: u16, failreg_cell: u16, dsptab_cell: u16, oct40400_word: u16) -> ProgalarmOut {
    // ragc lxch: lval = read_s16(REG_L) = se(raw L cell); cell :=
    // write_s16(k, lval) = oc-port; L := write_s16(REG_L, rd15(cell)) =
    // oc-port (L is NOT raw-exempt like A/Q).
    let l_new = wr15(rd15(failreg_cell));
    let failreg_st = wr15(rd15(l_seed));
    let a2 = cs_cell(dsptab_cell);
    let a3 = mask15(a2, oct40400_word);
    let (a4, dsptab_st) = ads_cell(a3, dsptab_cell);
    ProgalarmOut { a: a4, l: l_new, z: 0o5620, steps: 4, failreg_st, dsptab_st }
}

/// Result of [`nvsbcom`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvsbcomOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
    pub nvqtem_st: u16,
    pub monsave2_st: u16,
}

/// `NVSBCOM` @b2:0o4164 fixed (PINBALL): `AD Q / TS NVQTEM(0o1036) / LXCH
/// MONSAVE2(0o1021) / TC KILMONON(0o4204)`. AD's Q operand reads Q RAW
/// (register operand, end-around carry via `s16a`). TS clamp arms on the
/// AD sum: armed skips the LXCH (MONSAVE2 untouched, L unchanged, 3
/// steps). TC parks Q 0o4170, raw-lands Z 0o4204 (pin: landing word).
/// SHARED VERBATIM with Comanche055.
#[must_use]
pub fn nvsbcom(a_in: u16, q_seed: u16, l_seed: u16, monsave2_cell: u16) -> NvsbcomOut {
    let a1 = s16a(a_in, q_seed);
    let (a2, nvqtem_st, skip) = ts_cell(a1);
    let (l_new, monsave2_st) = if skip {
        (wr15(rd15(l_seed)), wr15(rd15(monsave2_cell)))
    } else {
        (wr15(rd15(monsave2_cell)), wr15(rd15(l_seed)))
    };
    NvsbcomOut { a: a2, l: l_new, z: 0o4204, q: 0o4170, steps: if skip { 3 } else { 4 }, nvqtem_st, monsave2_st }
}

/// Result of [`rrtrkf`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrtrkfOut {
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub steps: u8,
}

/// `RRTRKF` @b2:0o4570 fixed (P20-P25): `CA BIT8(0o4744 win) / TS L / CAF
/// 13,7,2(cell 0o4615, live ROM) / MASK RADMODES(0o0110 era) / EXTEND /
/// BZF TRKFLON(0o4601)`; fall to the RRCHECK head 0o4576 (`CAF RRDATABT`
/// word 0o034750, pinned, NEVER executed). `TS L` stores through the oc
/// port; MASK engine form `a & rd15` (sw-43); EXT BZF branches on A raw 0
/// or 0xFFFF, raw-land, NO park (sw-20). Taken: 5 steps, Z 0o4601.
/// Comanche-absent.
#[must_use]
pub fn rrtrkf(bit8_word: u16, c1372_word: u16, radmodes_cell: u16) -> RrtrkfOut {
    let a1 = ca_cell(bit8_word);
    let l = ts15(a1);
    let a2 = ca_cell(c1372_word);
    let a3 = mask15(a2, radmodes_cell);
    let taken = a3 == 0 || a3 == 0xFFFF;
    RrtrkfOut { a: a3, l, z: if taken { 0o4601 } else { 0o4576 }, steps: 6 }
}

// ---------------------------------------------------------------------------
// sw-48 real-logic tier batch 19 (sweep50).
// ---------------------------------------------------------------------------

/// Result of [`b5off`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct B5offOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub extvbact_st: u16,
    pub steps: u8,
}

/// `B5OFF` @b2:0o5563 fixed (SERVICE_ROUTINES): `CS BIT5(0o4747 pool) /
/// MASK EXTVBACT(0o1043 era) / TS EXTVBACT / TC ENDOFJOB(0o5155)`. CS and
/// MASK both leave A with bit15==bit14, so the TS overflow arms are
/// structurally UNARMABLE (sw-17/sw-43 mask15 form). `TC` parks
/// Q := own+1 = 0o5567 and raw-lands Z = 0o5155 (ENDOFJOB entry, pinned).
/// 4 steps, no legs. Comanche counterpart checked in the ledger.
#[must_use]
pub fn b5off(bit5_word: u16, extvbact_seed: u16) -> B5offOut {
    let a1 = cs_cell(bit5_word);
    let a2 = mask15(a1, extvbact_seed);
    let extvbact_st = ts15(a2);
    B5offOut { a: a2, z: 0o5155, q: 0o5567, extvbact_st, steps: 4 }
}

/// Result of [`statquo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatquoOut {
    pub a: u16,
    pub flagwrd1_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `STATQUO` @b4:0o2310 (FRESH_START_AND_RESTART): `CS FLAGWRD1(0o0075) /
/// MASK OCT120(0o4775 pool) / ADS FLAGWRD1 / TCF GOMOD(b4:0o2224)`. ADS
/// re-reads the SAME cell the CS fed from (seed not dead), stores via the
/// 11-bit RAM port (cell 0o0075 unaffected). TCF raw-lands Z = 0o2224, no
/// Q park, unconditional. 4 steps, no legs.
#[must_use]
pub fn statquo(flagwrd1_seed: u16, oct120_word: u16) -> StatquoOut {
    let a1 = cs_cell(flagwrd1_seed);
    let a2 = mask15(a1, oct120_word);
    let (a3, flagwrd1_st) = ads_cell(a2, flagwrd1_seed);
    StatquoOut { a: a3, flagwrd1_st, z: 0o2224, steps: 4 }
}

/// Result of [`nodvmon2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nodvmon2Out {
    pub a: u16,
    pub flagwrd6_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `NODVMON2` @b33:0o2346 (SERVICER): `CS FLAGWRD6(0o0102) / MASK
/// AUXFLBIT(0o4752 pool) / ADS FLAGWRD6 / TCF USEJETS(b33:0o2375)`. Same
/// CS/MASK/ADS/TCF shape as [`statquo`]; TCF raw-lands Z = 0o2375
/// (USEJETS entry). 4 steps.
#[must_use]
pub fn nodvmon2(flagwrd6_seed: u16, auxflbit_word: u16) -> Nodvmon2Out {
    let a1 = cs_cell(flagwrd6_seed);
    let a2 = mask15(a1, auxflbit_word);
    let (a3, flagwrd6_st) = ads_cell(a2, flagwrd6_seed);
    Nodvmon2Out { a: a3, flagwrd6_st, z: 0o2375, steps: 4 }
}

/// Result of [`enginof1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enginof1Out {
    pub a: u16,
    pub flagwrd7_st: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `ENGINOF1` @b36:0o3561 (P40-P47): `CS FLAGWRD7(0o0103) / MASK
/// IDLEFBIT(0o4745 pool) / ADS FLAGWRD7 / TC NOULLAGE(0o2657)`. Terminal
/// `TC` parks Q := own+1 = 0o3565, raw-lands Z = 0o2657 (NOULLAGE entry,
/// b36 window). 4 steps. Comanche DIFFERS checked in ledger.
#[must_use]
pub fn enginof1(flagwrd7_seed: u16, idlefbit_word: u16) -> Enginof1Out {
    let a1 = cs_cell(flagwrd7_seed);
    let a2 = mask15(a1, idlefbit_word);
    let (a3, flagwrd7_st) = ads_cell(a2, flagwrd7_seed);
    Enginof1Out { a: a3, flagwrd7_st, z: 0o2657, q: 0o3565, steps: 4 }
}

/// Result of [`trkflon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrkflonOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `TRKFLON` @b2:0o4601 fixed (P20-P25): `CA L / AD DSPTAB+11D(0o1035) /
/// MASK L / EXTEND / BZF TCQ(0o6745)`; fall to the FLIP head 0o4606
/// (word 0o031035, pinned, NEVER executed). `CA L` loads A through the
/// se() port: A := se(raw L). `MASK L` (k = 1, not A/Q) is the read_s15
/// corner: `A := se((oc(A) & rawL) & 0x7FFF)` — NOT the memory-cell
/// mask15 form. EXTEND is its own step (sw-47): 5 steps both legs; BZF
/// branches A raw 0 or 0xFFFF, raw-land, no park (sw-20).
#[must_use]
pub fn trkflon(l_raw: u16, dsptab11_seed: u16) -> TrkflonOut {
    let a1 = rd15(l_raw);
    let a2 = s16a(a1, rd15(dsptab11_seed));
    let m = (overflow_correction(a2) & 0x7FFF) & (l_raw & 0x7FFF) & 0x7FFF;
    let a3 = sign_extend(m);
    let taken = a3 == 0 || a3 == 0xFFFF;
    TrkflonOut { a: a3, z: if taken { 0o6745 } else { 0o4606 }, steps: 5 }
}

/// Result of [`hiprio`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiprioOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `HIPRIO` @b10:0o2523 (DISPLAY_INTERFACE_ROUTINES): `CA FLAGWRD4(0o0100)
/// / MASK OCT40400(fixed-ROM cell 0o5632) / EXTEND / BZF ASKIFNRM(0o2531)`;
/// fall to the SETMARK head 0o2527 (word 0o034755, pinned, NEVER
/// executed). 4 steps both legs (EXTEND own step, sw-47); EXT BZF raw
/// lands, no park.
#[must_use]
pub fn hiprio(flagwrd4_seed: u16, oct40400_word: u16) -> HiprioOut {
    let a1 = ca_cell(flagwrd4_seed);
    let a2 = mask15(a1, oct40400_word);
    let taken = a2 == 0 || a2 == 0xFFFF;
    HiprioOut { a: a2, z: if taken { 0o2531 } else { 0o2527 }, steps: 4 }
}

/// Result of [`askifnrm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskifnrmOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ASKIFNRM` @b10:0o2531 (DISPLAY_INTERFACE_ROUTINES): `CA FLAGWRD4 /
/// MASK OCT10200(b10 window cell 0o3541) / EXTEND / BZF OKTOCOPY(0o2537)`;
/// fall to 0o2535 (word 0o034753, pinned, NEVER executed). HIPRIO's twin,
/// windowed mask constant instead of fixed-bank. 4 steps both legs.
#[must_use]
pub fn askifnrm(flagwrd4_seed: u16, oct10200_word: u16) -> AskifnrmOut {
    let a1 = ca_cell(flagwrd4_seed);
    let a2 = mask15(a1, oct10200_word);
    let taken = a2 == 0 || a2 == 0xFFFF;
    AskifnrmOut { a: a2, z: if taken { 0o2537 } else { 0o2535 }, steps: 4 }
}

/// Result of [`swreturn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwreturnOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub buf2p1_st: u16,
    pub fbank_st: u16,
    pub ebank_st: u16,
    pub bbank_st: u16,
    pub steps: u8,
}

/// `SWRETURN` @b2:0o4631 fixed (INTER-BANK_COMMUNICATION): `XCH BUF2+1 /
/// XCH FBANK(0o4) / XCH BUF2+1 / TC BUF2(0o133)`. XCH reads cells via
/// se(), stores via oc() (sw-45 raw-16 only for A/Q). The XCH onto FBANK
/// cell 0o4 MOVES the window: stored word w re-encodes cells
/// FB := w & 0x7C00, BB := FB-view | (live ebank & 7) (sw-12), while the
/// EBANK
/// cell is left UNTOUCHED (only BBANK-cell stores drive ebank — probe
/// proven sw-48); fetches keep working because every root word sits in
/// fixed bank 2.
/// Final A = se(wr15(A0)) — the round-trip oc-normalisation. Terminal TC
/// parks Q := own+1 = 0o4635, raw-lands Z = 0o133 (BUF2 era cell seeded
/// with word 0o2 = TC Q, NEVER executed). 4 steps.
#[must_use]
pub fn swreturn(a0: u16, buf2p1_seed: u16, fbank_view: u16, ebank_view: u16) -> SwreturnOut {
    // XCH BUF2+1: cell := wr15(A0); A := se(C(0o134)).
    let store1 = wr15(a0);
    let a1 = rd15(buf2p1_seed);
    // XCH FBANK: cell4 := wr15(A1) through the port re-encode; A := se(view).
    let w = wr15(a1);
    let fbank_st = w & 0x7C00;
    let ebank_st = ebank_view;
    let bbank_st = fbank_st | ((ebank_view >> 8) & 7);
    let a2 = rd15(fbank_view);
    // XCH BUF2+1 again: cell := wr15(A2); A := se(wr15(A0)).
    let buf2p1_st = wr15(a2);
    let a3 = rd15(store1);
    SwreturnOut {
        a: a3,
        z: 0o133,
        q: 0o4635,
        buf2p1_st,
        fbank_st,
        ebank_st,
        bbank_st,
        steps: 4,
    }
}

// --- sw-49 real-logic tier batch 20 (sweep51) --------------------------------

/// Result of [`iswretrn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IswretrnOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub ruptreg4_st: u16,
    pub fbank_st: u16,
    pub ebank_st: u16,
    pub bbank_st: u16,
    pub steps: u8,
}

/// `ISWRETRN` @b2:0o4707 fixed (INTER-BANK_COMMUNICATION): `XCH
/// RUPTREG4(0o0073) / XCH FBANK(0o4) / XCH RUPTREG4 / TC RUPTREG3(0o0072)`.
/// SWRETURN's twin: the XCH onto FBANK cell 4 MOVES the window
/// (FB := w & 0x7C00, BB re-encodes from the LIVE ebank, EBANK cell
/// untouched), fetches keep working from fixed bank 2. Terminal `TC` onto
/// the RUPTREG3 era cell parks Q := own+1 = 0o4713 and raw-lands
/// Z = 0o72 (cell seeded word 0o2 = TC Q, NEVER executed). 4 steps.
#[must_use]
pub fn iswretrn(a0: u16, ruptreg4_seed: u16, fbank_view: u16, ebank_view: u16) -> IswretrnOut {
    let store1 = wr15(a0);
    let a1 = rd15(ruptreg4_seed);
    let w = wr15(a1);
    let fbank_st = w & 0x7C00;
    let bbank_st = fbank_st | ((ebank_view >> 8) & 7);
    let a2 = rd15(fbank_view);
    let ruptreg4_st = wr15(a2);
    let a3 = rd15(store1);
    IswretrnOut { a: a3, z: 0o0072, q: 0o4713, ruptreg4_st, fbank_st, ebank_st: ebank_view, bbank_st, steps: 4 }
}

/// Result of [`lrheight`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LrheightOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub itemp1_st: u16,
    pub steps: u8,
}

/// `LRHEIGHT` @b25:0o3273 (P20-P25): `CAF BIT5(0o4747 pool LIVE) / TS
/// ITEMP1(0o0061) / CAF BIT9(0o4743 pool LIVE) / TC SCALECHK-1(b25
/// 0o3321)`. CAF feeds se()-shaped pool words: the TS clamp is
/// structurally UNARMABLE (sw-17). TC parks Q := own+1 = 0o3277, raw-lands
/// Z = 0o3321 (SCALECHK head, pinned, NEVER executed). 4 steps.
#[must_use]
pub fn lrheight(bit5_pool: u16, bit9_pool: u16, itemp1_seed: u16) -> LrheightOut {
    let a1 = ca_cell(bit5_pool);
    let (_a2, itemp1_st, _sk) = ts_cell(a1); // se-fed: dead arm
    let a3 = ca_cell(bit9_pool);
    LrheightOut { a: a3, z: 0o3321, q: 0o3277, itemp1_st, steps: 4 }
}

/// Result of [`r61c_l02`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R61cL02Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `R61C+L02` @b23:0o2152 (P20-P25): `CAF TRACKBIT(0o4747 pool LIVE) /
/// MASK STATE+1(0o0075) / EXTEND / BZF R65WAIT(b23 0o2314)`; fall to the
/// R61C+L03 head 0o2156 (word 0o006042, pinned, NEVER executed — its
/// INTPRET leg is NOT executed). MASK engine form a & rd15 (sw-43); EXT
/// BZF raw-lands, no park. 4 steps both legs.
#[must_use]
pub fn r61c_l02(trackbit_pool: u16, state1_seed: u16) -> R61cL02Out {
    let a1 = ca_cell(trackbit_pool);
    let a2 = mask15(a1, state1_seed);
    let taken = a2 == 0 || a2 == 0xFFFF;
    R61cL02Out { a: a2, z: if taken { 0o2314 } else { 0o2156 }, steps: 4 }
}

/// Result of [`reset22`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reset22Out {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub flagwrd0_st: u16,
    pub steps: u8,
}

/// `RESET22` @b4:0o2254 (FRESH_START_AND_RESTART): `CS OCT700(b4 window
/// cell 0o2374, LIVE ROM) / MASK FLAGWRD0(0o0074) / TS FLAGWRD0 / TC
/// CLRADMOD(0o6011 fixed)`. cs() leaves bit15==bit14, but MASK drops a
/// bit15=1 flagword's bit14 (a & rd15 keeps a's bit15, cell's bit14): a
/// live ARMED clamp leg skips the TC — the skip slot is consumed inside
/// the TS step (sw-44), Z = own+2 = 0o2261 (KILL2 EXTEND head, pinned,
/// NEVER executed), 3 steps. Unarmed leg: TC parks Q := own+1 = 0o2260,
/// raw-lands Z = 0o6011, 4 steps.
#[must_use]
pub fn reset22(oct700_word: u16, flagwrd0_seed: u16) -> Reset22Out {
    let a1 = cs_cell(oct700_word);
    let a2 = mask15(a1, flagwrd0_seed);
    let (a3, flagwrd0_st, skip) = ts_cell(a2);
    Reset22Out {
        a: a3,
        flagwrd0_st,
        z: if skip { 0o2260 } else { 0o6011 },
        q: if skip { 0o00000 } else { 0o2260 },
        steps: if skip { 3 } else { 4 },
    }
}

/// Result of [`testvb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestvbOut {
    pub a: u16,
    pub z: u16,
    pub verbsave_st: u16,
    pub steps: u8,
}

/// `TESTVB` @b41:0o2041 superbank (PINBALL): `CS VERBREG(0o1000) / TS
/// VERBSAVE(0o1040) / AD LOWVERB(b41 window cell 0o2034, LIVE ROM) /
/// EXTEND / BZMF VERBFAN(b41 0o2133)`; fall to the TESTNN head 0o2130
/// (word 0o000006 EXTEND, pinned, NEVER executed). cs()-fed TS arm
/// UNARMABLE. ragc BZMF branches unless raw 0 < A < 0x8000 (cf.rs), raw
/// land, no park. 5 steps both legs (EXTEND own step).
#[must_use]
pub fn testvb(verbreg_seed: u16, lowverb_word: u16, verbsave_seed: u16) -> TestvbOut {
    let a1 = cs_cell(verbreg_seed);
    let (a2, verbsave_st, _sk) = ts_cell(a1); // cs-fed: dead arm
    let _ = verbsave_seed;
    let a3 = s16a(a2, rd15(lowverb_word));
    let taken = !(a3 > 0 && a3 < 0x8000);
    TestvbOut { a: a3, z: if taken { 0o2133 } else { 0o2046 }, verbsave_st, steps: 5 }
}

/// Result of [`cagesub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CagesubOut {
    pub a: u16,
    pub z: u16,
    pub chan12: u16,
    pub steps: u8,
}

/// `CAGESUB` @b6:0o2735 (T4RUPT_PROGRAM): `CS BITS6&15(b6 window cell
/// 0o3003, LIVE ROM) / EXTEND / WAND CHAN12 / CAF BITS4&5(0o4763 pool
/// LIVE) / EXTEND / WOR CHAN12`, falling through to the CAGESUB1 head
/// 0o2743 (word 0o041035, pinned, NEVER executed). WAND/WOR on io_mem
/// channels are accumulate-style with the FULL 15-bit mask (ragc io.rs:
/// `n = read_s15(A) op (io & 0x7FFF)`, se-written to A, `n & 0x7FFF` back
/// to the channel) — NOT the DSKY `wor15` 0o7777 form. The WOR re-reads
/// the value the WAND just wrote. 6 steps, EXTEND own steps both.
#[must_use]
pub fn cagesub(bits615_word: u16, bits45_pool: u16, io12: u16) -> CagesubOut {
    let a1 = cs_cell(bits615_word);
    let n1 = (overflow_correction(a1) & 0x7FFF) & (io12 & 0x7FFF);
    let a2 = ca_cell(bits45_pool);
    let n2 = (overflow_correction(a2) & 0x7FFF) | (n1 & 0x7FFF);
    CagesubOut { a: sign_extend(n2), z: 0o2743, chan12: n2 & 0x7FFF, steps: 6 }
}

/// Result of [`vacdsp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VacdspOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub l_st: u16,
    pub chan7: u16,
    pub steps: u8,
}

/// `VACDSP` @b10:0o2660 (DISPLAY_INTERFACE_ROUTINES): `CA BBANK(cell 6
/// LIVE view) / EXTEND / ROR SUPERBNK(io ch7) / TS L / CAF MAKEGEN(b10
/// window cell 0o3540, LIVE ROM) / TC SPVAC(0o5116 fixed)`. ROR is
/// accumulate-style OR (ragc `wor15`), se-writing A so the TS L clamp is
/// UNARMABLE; TS L stores through the oc port (L not raw-exempt, sw-47).
/// TC parks Q := own+1 = 0o2666, raw-lands Z = 0o5116 (pinned). 6 steps.
#[must_use]
pub fn vacdsp(bbank_view: u16, io7: u16, makegen_word: u16) -> VacdspOut {
    let a1 = ca_cell(bbank_view);
    // io_mem accumulate-style OR, full 15-bit mask (ragc io.rs), not the
    // DSKY `wor15` 0o7777 form.
    let n = (overflow_correction(a1) & 0x7FFF) | (io7 & 0x7FFF);
    let a2 = sign_extend(n); // se-written: TS L clamp dead (bit15==bit14)
    let l_st = wr15(a2);
    let a3 = ca_cell(makegen_word);
    VacdspOut { a: a3, z: 0o5116, q: 0o2666, l_st, chan7: n & 0x7FFF, steps: 6 }
}

/// Result of [`flashv`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashvOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub l_st: u16,
    pub steps: u8,
}

/// `FLASHV?` @b21:0o2030 (P70-P71): `CA VFLSHBIT(0o4752 pool LIVE) / MASK
/// FLGWRD11(0o0107) / EXTEND / BZF 10,11(0o2037 internal)`; taken leg raw
/// lands Z = 0o2037 (the 10,11 head word 0o030105, pinned, NEVER
/// executed), 4 steps. Fall leg: `CA VLITE(0o4751 pool LIVE) / TS L / TC
/// FLIP(0o4606 fixed)` — 7 steps, TC parks Q := own+1 = 0o2037. se-fed
/// TS L arm UNARMABLE.
#[must_use]
pub fn flashv(vflshbit_pool: u16, flgwrdd11_seed: u16, vlite_pool: u16, q_seed: u16, l_seed: u16) -> FlashvOut {
    let a1 = ca_cell(vflshbit_pool);
    let a2 = mask15(a1, flgwrdd11_seed);
    if a2 == 0 || a2 == 0xFFFF {
        FlashvOut { a: a2, z: 0o2037, q: q_seed, l_st: l_seed, steps: 4 }
    } else {
        let a3 = ca_cell(vlite_pool);
        let l_st = wr15(a3);
        FlashvOut { a: a3, z: 0o4606, q: 0o2037, l_st, steps: 7 }
    }
}

/// Result of [`norback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NorbackOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `NORBACK` @b40:0o3105 superbank (PINBALL): `CS A / AD BIT2(0o4752 pool
/// LIVE) / EXTEND / BZF +2(0o3112 own+2) / TC 360-CDU(0o2625)`. `CS A`
/// complements the RAW A (register operand skips correction): A1 := !A0.
/// Taken leg raw-lands Z = 0o3112 (the TC 360-CDU word 0o002625 at own+1
/// +1, pinned, NEVER executed), 4 steps, Q untouched. Fall leg runs the
/// TC: parks Q := own+1 = 0o3112, raw-lands Z = 0o2625 (b40 window cell,
/// pinned), 5 steps.
#[must_use]
pub fn norback(a_raw: u16, bit2_pool: u16, q_seed: u16) -> NorbackOut {
    let a1 = !a_raw;
    let a2 = s16a(a1, rd15(bit2_pool));
    if a2 == 0 || a2 == 0xFFFF {
        NorbackOut { a: a2, z: 0o3112, q: q_seed, steps: 4 }
    } else {
        NorbackOut { a: a2, z: 0o2625, q: 0o3112, steps: 5 }
    }
}

/// Result of [`hitest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitestOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `HITEST` @b33:0o2516 (SERVICER): `CS FLGWRD11(0o0107) / MASK
/// PSTHIBIT(0o4741 pool LIVE) / EXTEND / BZF POS2CHK(b33 0o2540)`; fall to
/// the HIGATCHK head 0o2522 (word 0o031642, pinned, NEVER executed). MASK
/// engine form a & rd15 (sw-43); EXT BZF branches on raw A 0 / 0xFFFF, raw
/// land, no Q park. 4 steps both legs.
#[must_use]
pub fn hitest(flgwrd11_seed: u16, psthibit_pool: u16) -> HitestOut {
    let a1 = cs_cell(flgwrd11_seed);
    let a2 = mask15(a1, psthibit_pool);
    HitestOut { a: a2, z: if a2 == 0 || a2 == 0xFFFF { 0o2540 } else { 0o2522 }, steps: 4 }
}

/// Result of [`mung`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MungOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `MUNG?` @b37:0o3377 (R31): `CS FLAGWRD6(0o0102) / MASK MUNFLBIT(0o4744
/// pool LIVE) / EXTEND / BZF GETRVN(b37 0o3326)`; fall to the ONEBASE head
/// 0o3403 (word 0o006042 TC INTPRET, pinned, NEVER executed). Same MASK +
/// EXT-BZF family as `r61c_l02`; 4 steps both legs, no Q park.
#[must_use]
pub fn mung(flagwrd6_seed: u16, munflbit_pool: u16) -> MungOut {
    let a1 = cs_cell(flagwrd6_seed);
    let a2 = mask15(a1, munflbit_pool);
    MungOut { a: a2, z: if a2 == 0 || a2 == 0xFFFF { 0o3326 } else { 0o3403 }, steps: 4 }
}

/// Result of [`ten11`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ten11Out {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `10,11` @b21:0o2037 (P70-P71): `CA FLAGWRD9(0o0105) / MASK
/// LETABBIT(0o4743 pool LIVE) / EXTEND / BZF LANDISP(b21 0o2145)`; fall to
/// the P71NOW? head 0o2043 (word 0o041010, pinned, NEVER executed). This
/// root IS the FLASHV? BZF landing cell — the FLASHV? pin stays live.
/// 4 steps both legs, no Q park.
#[must_use]
pub fn ten11(flagwrd9_seed: u16, letabbit_pool: u16) -> Ten11Out {
    let a1 = ca_cell(flagwrd9_seed);
    let a2 = mask15(a1, letabbit_pool);
    Ten11Out { a: a2, z: if a2 == 0 || a2 == 0xFFFF { 0o2145 } else { 0o2043 }, steps: 4 }
}

/// Result of [`pon4`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pon4Out {
    pub a: u16,
    pub z: u16,
    pub e1565_st: u16,
    pub e1563_st: u16,
    pub steps: u8,
}

/// `PON4` @b37:0o2245 (IMU_PERFORMANCE_TESTS_2): `CS BIT5(0o4747 pool LIVE)
/// / ADS ERCOMP+2 / CA BIT5 / ADS ERCOMP`, falling through to the PON head
/// 0o2251 (word 0o002447 TC EARTHR*, pinned, NEVER executed). ragc `ads` is
/// NOT the double-word pair op: it reads AND stores the SINGLE cell at
/// `inst_data & 0o1777` (DATA_MASK_RAM, bits 0..10 — bit 11 stripped only), so the
/// era-visible cells 0o1565 / 0o1563 — DATA_MASK_RAM=0o1777 strips only bit 11 — the 0o2xxx slot is never touched. 4 steps.
#[must_use]
pub fn pon4(bit5_pool: u16, e1565_seed: u16, e1563_seed: u16) -> Pon4Out {
    let a1 = cs_cell(bit5_pool);
    let (_a2, e1565_st) = ads_cell(a1, e1565_seed);
    let a3 = ca_cell(bit5_pool);
    let (a4, e1563_st) = ads_cell(a3, e1563_seed);
    Pon4Out { a: a4, z: 0o2251, e1565_st, e1563_st, steps: 4 }
}

/// Result of [`pon2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pon2Out {
    pub a: u16,
    pub z: u16,
    pub e1565_st: u16,
    pub e1567_st: u16,
    pub steps: u8,
}

/// `PON2` @b37:0o2240 (IMU_PERFORMANCE_TESTS_2): `CS BIT5(0o4747 pool LIVE)
/// / ADS ERCOMP+2 / CA BIT5 / ADS ERCOMP+4 / TCF PON(b37 0o2251)`. Same ragc
/// single-cell `ads` truth as [`pon4`]: era cells 0o1565 / 0o1567 (bit 11 only stripped). TCF lands
/// raw on 0o2251 (word 0o002447, pinned, NEVER executed), Q untouched.
/// 5 steps (EXTEND-free, one step per word).
#[must_use]
pub fn pon2(bit5_pool: u16, e1565_seed: u16, e1567_seed: u16) -> Pon2Out {
    let a1 = cs_cell(bit5_pool);
    let (_a2, e1565_st) = ads_cell(a1, e1565_seed);
    let a3 = ca_cell(bit5_pool);
    let (a4, e1567_st) = ads_cell(a3, e1567_seed);
    Pon2Out { a: a4, z: 0o2251, e1565_st, e1567_st, steps: 5 }
}

/// Result of [`gyroexit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GyroexitOut {
    pub a: u16,
    pub z: u16,
    pub chan14: u16,
    pub steps: u8,
}

/// `GYROEXIT` @b7:0o3530 (IMU_MODE_SWITCHING_ROUTINES, COMANCHE-SHARED):
/// `CAF BIT10(0o4742 pool LIVE) / EXTEND / WOR CHAN14 / TCF TASKOVER(0o5261
/// fixed)`. io_mem WOR is accumulate-style with the FULL 15-bit mask (ragc
/// io.rs: n = oc(A) | (io & 0x7FFF), se into A, n & 0x7FFF back to the
/// channel). TCF raw-lands Z = 0o5261 (pinned, NEVER executed), no Q park.
/// 4 steps (EXTEND own step).
#[must_use]
pub fn gyroexit(bit10_pool: u16, io14: u16) -> GyroexitOut {
    let a1 = ca_cell(bit10_pool);
    let n = (overflow_correction(a1) & 0x7FFF) | (io14 & 0x7FFF);
    GyroexitOut { a: sign_extend(n), z: 0o5261, chan14: n & 0x7FFF, steps: 4 }
}

/// Result of [`strtgyro`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrtgyroOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub chan14: u16,
    pub steps: u8,
}

/// `STRTGYRO` @b7:0o3376 (IMU_MODE_SWITCHING_ROUTINES, COMANCHE-SHARED):
/// `CS GDESELCT(b7 window cell 0o3617, LIVE ROM) / EXTEND / WAND CHAN14 /
/// TC CAGETEST(b7 0o3632)`. WAND is accumulate-style AND with the full
/// 0x7FFF io mask. TC parks Q := own+1 = 0o3402, raw-lands Z = 0o3632
/// (pinned, NEVER executed). 4 steps.
#[must_use]
pub fn strtgyro(gdeselct_word: u16, io14: u16, q_seed: u16) -> StrtgyroOut {
    let a1 = cs_cell(gdeselct_word);
    let n = (overflow_correction(a1) & 0x7FFF) & (io14 & 0x7FFF);
    let _ = q_seed;
    StrtgyroOut { a: sign_extend(n), z: 0o3632, q: 0o3402, chan14: n & 0x7FFF, steps: 4 }
}


// ===========================================================================
// sw-53 real-logic tier batch 22 (sweep53): eight self-contained LUMINARY131
// roots across AOTMARK, P20-P25, P70-P71, IMU_MODE_SWITCHING_ROUTINES,
// DOWN-TELEMETRY, SERVICER, DISPLAY_INTERFACE_ROUTINES. All landings are
// pinned words, NEVER executed. CCS A band table via ccs4 (sw-19/sw-20).
// ===========================================================================

/// Result of [`reject`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RejectOut {
    pub a: u16,
    pub z: u16,
    pub markstat_st: u16,
    pub steps: u8,
}

/// `REJECT` @b7:0o2471 (AOTMARK): `CS PRIO30(fixed ROM 0o4355 LIVE) / MASK
/// MARKSTAT(0o1307) / AD BIT13(pool 0o4737 LIVE) / XCH MARKSTAT / MASK BIT13
/// / CCS A / TCF REJECT2(0o2504) / CS XYMARK(k-field 0o1551 LIVE)`. The CCS
/// A operand is MASK-fed (se-shape), so the -0 and negative bands are
/// structurally dead unless the LIVE BIT13 pool word is 0xFFFF (probe:
/// fixed nonzero bit). skip-1 leg lands 0o2501 (RENEWMK head, pinned).
/// A>0 (decrement, no skip) runs the TCF -> 0o2504; A=0 skips it and runs
/// `CS XYMARK`, falling to the RENEWMK head 0o2501 (pinned). Both live legs
/// 7 steps.
#[must_use]
pub fn reject(prio30_word: u16, markstat: u16, bit13_word: u16, xymark_word: u16) -> RejectOut {
    let a1 = cs_cell(prio30_word);
    let a2 = mask15(a1, markstat);
    let a3 = ad_cell(a2, bit13_word);
    let (a4, markstat_st) = xch_cell(a3, markstat);
    let a5 = mask15(a4, bit13_word);
    let (a6, skip) = ccs4(a5);
    match skip {
        0 => RejectOut { a: a6, z: 0o2504, markstat_st, steps: 7 },
        1 => {
            let a7 = cs_cell(xymark_word);
            RejectOut { a: a7, z: 0o2501, markstat_st, steps: 7 }
        }
        _ => {
            // -0 band (needs LIVE BIT13 = 0xFFFF): CCS lands 0o2502, whose
            // real word is RENEWMK's TS — A = 0 (ccs4 -0), store invisible to
            // us, Z = 0o2503. Dead arm unless the probe shows BIT13 = 0xFFFF.
            RejectOut { a: 0, z: 0o2503, markstat_st, steps: 7 }
        }
    }
}

/// Result of [`r21lem5`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R21lem5Out {
    pub a: u16,
    pub z: u16,
    /// Q park value on the TC leg (`write(REG_LR, own+1)`); 0 on other legs.
    pub l_park: u16,
    pub tang_st: u16,
    pub tang1_st: u16,
    pub tang_exec: bool,
    pub steps: u8,
}

/// `R21LEM5` @b24:0o2706 (P20-P25): `CAF BIT12(0o4740 LIVE) / MASK
/// RADMODES(0o0110) / CCS A / TC R21LEM10(0o2726) / CAF BIT15(0o4735 LIVE) /
/// TS TANG(0o1106) / CS HALF(0o4736 LIVE) / TS TANG+1(0o1107)`. TC parks
/// Q := own+1 = 0o2712. CAF-fed TS clamp unarmable (sw-17). -0 band needs
/// LIVE BIT12 = 0xFFFF (probe: fixed small bit). Fall land 0o2716
/// (R21LEM6 head, pinned).
#[must_use]
pub fn r21lem5(bit12_word: u16, radmodes: u16, bit15_word: u16, half_word: u16) -> R21lem5Out {
    let a1 = ca_cell(bit12_word);
    let a2 = mask15(a1, radmodes);
    let (a3, skip) = ccs4(a2);
    match skip {
        0 => R21lem5Out {
            a: a3, z: 0o2726, l_park: 0o2712,
            tang_st: 0, tang1_st: 0, tang_exec: false, steps: 4,
        },
        1 => {
            let a4 = ca_cell(bit15_word);
            let (_, tang_st, _) = ts_cell(a4);
            let a6 = cs_cell(half_word);
            let (_, tang1_st, _) = ts_cell(a6);
            R21lem5Out {
                a: a6, z: 0o2716, l_park: 0,
                tang_st, tang1_st, tang_exec: true, steps: 7,
            }
        }
        _ => {
            // -0 band: PC := 0o2714, the CAF + TS TANG are skipped, only the
            // CS HALF / TS TANG+1 pair runs (5 steps).
            let a6 = cs_cell(half_word);
            let (_, tang1_st, _) = ts_cell(a6);
            R21lem5Out {
                a: a6, z: 0o2716, l_park: 0,
                tang_st: 0, tang1_st, tang_exec: false, steps: 5,
            }
        }
    }
}

/// Result of [`legalq`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegalqOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `LEGAL?` @b21:0o2105 (P70-P71): `CS MMNUMBER(0o0774) / AD MODREG(0o1010)
/// / EXTEND / BZF ABORTALM(0o2121) / CS FLAGWRD9(0o0105) / MASK LETABBIT
/// (0o4743 LIVE) / CCS A / TCF ABORTALM / CA FLAGWRD7(0o0103) / MASK
/// AVEGFBIT(0o4747 LIVE) / CCS A / TC Q`. TC Q parks Q := own+1 = 0o2121 and
/// lands Z on the RAW Q seed (probe-verified read-before-park). Skip
/// landings that reach 0o2121 (ABORTALM head) stop there, NEVER executed.
/// -0 bands need the LIVE LETABBIT/AVEGFBIT pool words = 0xFFFF (probe).
#[must_use]
pub fn legalq(mmnumber: u16, modreg: u16, flagwrd9: u16, letabit_word: u16, flagwrd7: u16, avegf_word: u16, q_seed: u16) -> LegalqOut {
    let a1 = cs_cell(mmnumber);
    let a2 = ad_cell(a1, modreg);
    if bzf_raw(a2) {
        return LegalqOut { a: a2, z: 0o2121, q: q_seed, steps: 4 };
    }
    let a3 = cs_cell(flagwrd9);
    let a4 = mask15(a3, letabit_word);
    let (a5, skip1) = ccs4(a4);
    if skip1 == 0 {
        return LegalqOut { a: a5, z: 0o2121, q: q_seed, steps: 8 };
    }
    if skip1 >= 3 {
        // -0 band: PC := 0o2117 (CCS A), runs with A = 0 -> skips TC Q ->
        // Z = 0o2121 pinned head, 8 steps (dead unless LIVE LETABBIT = 0xFFFF).
        return LegalqOut { a: 0, z: 0o2121, q: q_seed, steps: 8 };
    }
    let a6 = ca_cell(flagwrd7);
    let a7 = mask15(a6, avegf_word);
    let (a8, skip2) = ccs4(a7);
    if skip2 == 0 {
        // ragc `tc`: lands PC on raw k = 0o2, parks own+1 = 0o2121 into Q
        // via write(REG_LR).
        return LegalqOut { a: a8, z: 0o2, q: 0o2121, steps: 11 };
    }
    LegalqOut { a: a8, z: 0o2121, q: q_seed, steps: 10 }
}

/// Result of [`cagetstj`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CagetstjOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub imucadr_st: u16,
    pub steps: u8,
}

/// `CAGETSTJ` @b7:0o3644 (IMU_MODE_SWITCHING_ROUTINES): `CS IMODES30(0o1277)
/// / MASK BIT6(0o4746 LIVE) / CCS A / TC Q / CS ZERO(0o4755 LIVE) / TS
/// IMUCADR(0o1301) / TCF MODEEXIT(0o2746)`. CS-fed TS clamp unarmable (sw-30).
/// TC Q lands raw k = 0o2, parks own+1 = 0o3650 into Q. -0 band -> PC
/// := 0o3652 (TCF), TS skipped, 4 steps (dead unless LIVE BIT6 = 0xFFFF).
#[must_use]
pub fn cagetstj(imodes30: u16, bit6_word: u16, zero_word: u16, q_seed: u16) -> CagetstjOut {
    let a1 = cs_cell(imodes30);
    let a2 = mask15(a1, bit6_word);
    let (a3, skip) = ccs4(a2);
    match skip {
        // ragc `tc` lands PC on the RAW 12-bit data bits (k = 0o2) and
        // parks the in-flight PC cell (own+1 = 0o3650) into Q via
        // write(REG_LR) (engine REG_LR = cell 2).
        0 => CagetstjOut { a: a3, z: 0o2, q: q_seed, imucadr_st: 0, steps: 4 },
        1 => {
            let a4 = cs_cell(zero_word);
            let (a5, imucadr_st, _) = ts_cell(a4);
            CagetstjOut { a: a5, z: 0o2746, q: q_seed, imucadr_st, steps: 6 }
        }
        _ => CagetstjOut { a: a3, z: 0o2746, q: q_seed, imucadr_st: 0, steps: 4 },
    }
}

/// Result of [`dnphase1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dnphase1Out {
    pub a: u16,
    pub z: u16,
    pub sublst_st: u16,
    pub dnecadr_st: u16,
    pub dntmgoto_st: u16,
    pub steps: u8,
}

/// `DNPHASE1` @b5:0o3522 (DOWN-TELEMETRY): `CA NEGONE(fixed 0o7752 LIVE) /
/// TS SUBLIST(0o0337) / TS DNECADR(0o0336) / CA LDNPHAS2(cell 0o3652) / TS
/// DNTMGOTO(0o0335) / TCF NEWLIST(0o3543)`. Both CA-fed TS clamps unarmable.
/// TCF raw-lands 0o3543, Q untouched. 6 steps, single path.
#[must_use]
pub fn dnphase1(negone_word: u16, ldnphas2_word: u16) -> Dnphase1Out {
    let a1 = ca_cell(negone_word);
    let (_, sublst_st, _) = ts_cell(a1);
    let (_, dnecadr_st, _) = ts_cell(a1);
    let a3 = ca_cell(ldnphas2_word);
    let (_, dntmgoto_st, _) = ts_cell(a3);
    Dnphase1Out { a: a3, z: 0o3543, sublst_st, dnecadr_st, dntmgoto_st, steps: 6 }
}

/// Result of [`dndump`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DndumpOut {
    pub a: u16,
    pub z: u16,
    pub dumploc_st: u16,
    pub steps: u8,
}

/// `DNDUMP` @b5:0o3734 (DOWN-TELEMETRY): `CA TWO(0o4752 LIVE) / ADS
/// DUMPLOC(0o0336) / MASK LOW8(0o4355+2 window LIVE) / CCS A / TCF
/// DNDUMP2(0o3750) / CA DUMPLOC / MASK BIT13(0o4737 LIVE) / EXTEND / BZF
/// DNDUMPI+2(0o3723) / TCF DNPHASE1(0o3522)`. ragc `ads` reads AND stores
/// the SINGLE 11-bit-masked cell (sw-52). The `CA DUMPLOC` at w5 reads the
/// POST-ADS stored word. -0 band (LIVE LOW8 = 0xFFFF, probe) runs EXTEND +
/// taken BZF with A = 0, 6 steps.
#[must_use]
pub fn dndump(two_word: u16, dumploc: u16, low8_word: u16, bit13_word: u16) -> DndumpOut {
    let a1 = ca_cell(two_word);
    let (a2, dumploc_st) = ads_cell(a1, dumploc);
    let a3 = mask15(a2, low8_word);
    let (a4, skip) = ccs4(a3);
    match skip {
        0 => DndumpOut { a: a4, z: 0o3750, dumploc_st, steps: 5 },
        1 => {
            let a5 = ca_cell(wr15(a2));
            let a6 = mask15(a5, bit13_word);
            if bzf_raw(a6) {
                DndumpOut { a: a6, z: 0o3723, dumploc_st, steps: 8 }
            } else {
                DndumpOut { a: a6, z: 0o3522, dumploc_st, steps: 9 }
            }
        }
        _ => DndumpOut { a: 0, z: 0o3723, dumploc_st, steps: 6 },
    }
}

/// Result of [`updatchk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatchkOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `UPDATCHK` @b33:0o3115 (SERVICER): `CAF NOLRRBIT(0o4742 LIVE) / MASK
/// FLGWRD11(0o0107) / CCS A / TCF CONTSERV(0o2545) / CAF RNGEDBIT(0o4750
/// LIVE) / MASK FLGWRD11 / EXTEND / BZF VMEASCHK(0o3250)`; fall to the
/// POSUPDAT head 0o3125 (pinned, NEVER executed). -0 band (LIVE NOLRRBIT =
/// 0xFFFF, probe) skips CAF+MASK, runs EXTEND + taken BZF with A = 0.
#[must_use]
pub fn updatchk(nolrr_word: u16, flgwrds11: u16, rnged_word: u16) -> UpdatchkOut {
    let a1 = ca_cell(nolrr_word);
    let a2 = mask15(a1, flgwrds11);
    let (a3, skip) = ccs4(a2);
    match skip {
        0 => UpdatchkOut { a: a3, z: 0o2545, steps: 4 },
        1 => {
            let a4 = ca_cell(rnged_word);
            let a5 = mask15(a4, flgwrds11);
            if bzf_raw(a5) {
                UpdatchkOut { a: a5, z: 0o3250, steps: 7 }
            } else {
                UpdatchkOut { a: a5, z: 0o3125, steps: 7 }
            }
        }
        _ => UpdatchkOut { a: 0, z: 0o3250, steps: 5 },
    }
}

/// Result of [`gogomark`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GogomarkOut {
    pub a: u16,
    pub z: u16,
    pub marknv_st: u16,
    pub steps: u8,
}

/// `GOGOMARK` @b10:0o2406 (DISPLAY_INTERFACE_ROUTINES): `CS MARKFLAG(0o1070)
/// / MASK BIT5(0o4747 LIVE) / CCS A / TCF MARKCOP(0o2414) / CS MARKNV
/// (0o0370) / TS MARKNV(0o0370)`. Both legs land 0o2414 (MARKCOP head,
/// pinned, NEVER executed). CS-fed TS clamp unarmable (sw-30). -0 band
/// (LIVE BIT5 = 0xFFFF, probe) lands straight INTO MARKCOP — outside the
/// root, dead if the pool word is a fixed bit.
#[must_use]
pub fn gogomark(markflag: u16, bit5_word: u16, marknv: u16) -> GogomarkOut {
    let a1 = cs_cell(markflag);
    let a2 = mask15(a1, bit5_word);
    let (a3, skip) = ccs4(a2);
    match skip {
        0 => GogomarkOut { a: a3, z: 0o2414, marknv_st: 0, steps: 4 },
        1 => {
            let a4 = cs_cell(marknv);
            let (a5, marknv_st, _) = ts_cell(a4);
            GogomarkOut { a: a5, z: 0o2414, marknv_st, steps: 5 }
        }
        _ => GogomarkOut { a: a3, z: 0o2414, marknv_st: 0, steps: 4 },
    }
}


// ===========================================================================
// sw-54 real-logic tier batch 23 (sweep54): eight self-contained LUMINARY131
// roots across SPS_BACK-UP_RCS, T4RUPT (x2), DISPLAY_INTERFACE, PINBALL,
// EXECUTIVE, P20-P25, IMU_PERFORMANCE_TESTS_2. All landings pinned words,
// NEVER executed. CCS bands via ccs4; EXT ops consume their own step (sw-47).
// ===========================================================================

/// Result of [`plusfire`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlusfireOut {
    pub a: u16,
    pub z: u16,
    pub l_st: u16,
    pub oldsense_st: u16,
    pub steps: u8,
}

/// `PLUSFIRE` @b21:0o3722 (SPS_BACK-UP_RCS): `CA ONE(0o4753 pool LIVE) / TS
/// OLDSENSE(era 0o1744) / CS EDOT(era 0o1427) / LXCH A / CS DAPBOOLS(0o0111)
/// / MASK DRIFTBIT(0o4744 LIVE) / CCS A / CA RATEDB1(0o4767 LIVE) / AD L /
/// EXTEND / BZMF SPSSTART(0o3744) / TCF POSTHRST+3(0o3661)`. LXCH A swaps A
/// and L: A gets the L view (raw seed), L gets `oc(old A)`. `AD L` adds the
/// post-LXCH L view. EXT BZMF (sw-49) takes on raw A 0 or >= 0x8000. CCS
/// -0/neg bands dead (MASK single-bit pool, probe). skip-1 leg drops the CA:
/// BZMF arms on A = 0 + L. BZMF-take raw-lands Z = 0o3744 (pinned), fall
/// runs the TCF -> 0o3661 (pinned).
#[must_use]
pub fn plusfire(
    one_pool: u16,
    edot: u16,
    dapbools: u16,
    driftbit_pool: u16,
    ratedb1_pool: u16,
    l_seed: u16,
) -> PlusfireOut {
    let a1 = ca_cell(one_pool);
    let oldsense_st = wr15(a1);
    let a3 = cs_cell(edot);
    let _ = l_seed;
    let l_st = wr15(a3);
    let a5 = cs_cell(dapbools);
    let a6 = mask15(a5, driftbit_pool);
    let (a7, skip) = ccs4(a6);
    let a8 = if skip == 0 { ca_cell(ratedb1_pool) } else { a7 };
    let a9 = s16a(a8, a3);
    let taken = a9 == 0 || a9 >= 0x8000;
    let (z, steps) = match (skip, taken) {
        (0, true) => (0o3744u16, 11u8),
        (0, false) => (0o3661, 12),
        (1, true) => (0o3744, 10),
        _ => (0o3661, 11),
    };
    PlusfireOut { a: a9, z, l_st, oldsense_st, steps }
}

/// Result of [`setglock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetglockOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SETGLOCK` @b6:0o2465 (T4RUPT, COMANCHE-SHARED verbatim): `AD
/// DSPTAB+11D(0o1035) / MASK BIT6(0o4746 LIVE) / EXTEND / BZF GLOCKOK(0o5270
/// fixed) / MASK DSPTAB+11D / CCS A / TCF GLAMPTST(0o2507) / CAF
/// BIT6(0o4746 LIVE) / MASK IMODES30(0o1277) / CCS A / TCF
/// GLOCKOK`. Entry A is a live input. EXT BZF takes on raw A 0 / 0xFFFF,
/// raw-lands Z = 0o5270 (fixed-bank MONDEL-side word, pinned). CCS5==0 skips
/// the TCF -> CAF/MASK/CCS tail: CCS9==0 skips the final TCF and falls to
/// the GLINVERT head 0o2500 (pinned), CCS9>0 lands 0o5270 via TCF.
/// ragc AD does NOT store the cell (pon4 sw-52 corollary): DSPTAB+11D
/// keeps its seed. All bands via ccs4; MASK-fed values are single-bit.
#[must_use]
pub fn setglock(a_in: u16, dsptab11: u16, bit6_pool: u16, imodes30: u16) -> SetglockOut {
    let a1 = s16a(a_in, rd15(dsptab11));
    let a2 = mask15(a1, bit6_pool);
    if a2 == 0 || a2 == 0xFFFF {
        return SetglockOut { a: a2, z: 0o5270, steps: 4 };
    }
    let a5 = mask15(a2, dsptab11);
    let (a6, skip) = ccs4(a5);
    if skip == 0 {
        return SetglockOut { a: a6, z: 0o2507, steps: 7 };
    }
    let a8 = ca_cell(bit6_pool);
    let a9 = mask15(a8, imodes30);
    let (a10, s2) = ccs4(a9);
    if s2 == 0 {
        SetglockOut { a: a10, z: 0o5270, steps: 10 }
    } else {
        SetglockOut { a: a10, z: 0o2500, steps: 9 }
    }
}

/// Result of [`tnontest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TnontestOut {
    pub a: u16,
    pub z: u16,
    pub imodes_st: u16,
    pub ads_exec: bool,
    pub steps: u8,
}

/// `TNONTEST` @b6:0o2227 (T4RUPT, COMANCHE-SHARED verbatim): `CS
/// IMODES30(0o1277) / MASK BIT7(0o4745 LIVE) / CCS A / TCF C33TEST(0o2374) /
/// CAF BIT8(0o4744 LIVE) / MASK IMODES30 / CCS A / TCF PROCTNON(0o2242) /
/// CAF BIT8 / ADS IMODES30 / TCF C33TEST`. CCS1>0: 4 steps -> 0o2374.
/// CCS1==0 && CCS2>0: 7 -> 0o2242. Both zero: CAF/ADS (ragc ads stores the
/// single cell: IMODES30 := BIT8 + C(IMODES30)) / TCF -> 10 steps -> 0o2374.
#[must_use]
pub fn tnontest(imodes30: u16, bit7_pool: u16, bit8_pool: u16) -> TnontestOut {
    let a1 = cs_cell(imodes30);
    let a2 = mask15(a1, bit7_pool);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        return TnontestOut { a: a3, z: 0o2374, imodes_st: imodes30, ads_exec: false, steps: 4 };
    }
    let a5 = ca_cell(bit8_pool);
    let a6 = mask15(a5, imodes30);
    let (a7, s2) = ccs4(a6);
    if s2 == 0 {
        return TnontestOut { a: a7, z: 0o2242, imodes_st: imodes30, ads_exec: false, steps: 7 };
    }
    let a9 = ca_cell(bit8_pool);
    let (a10, imodes_st) = ads_cell(a9, imodes30);
    TnontestOut { a: a10, z: 0o2374, imodes_st, ads_exec: true, steps: 9 }
}

/// Result of [`chkprio`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChkprioOut {
    pub a: u16,
    pub z: u16,
    pub flagwrd4_st: u16,
    pub ads_exec: bool,
    pub steps: u8,
}

/// `CHKPRIO` @b10:0o2430 (DISPLAY_INTERFACE, COMANCHE ALIAS-ONLY: CM uses
/// BIT3 where LM names MKOVBIT): `CA FLAGWRD4(0o0100) / MASK
/// OCT24100(b10 ROM cell 0o3255 LIVE) / CCS A / TCF MARSLEEP(0o3455) / CS
/// FLAGWRD4 / MASK MKOVBIT(0o4751 LIVE) / INHINT / ADS FLAGWRD4 / TCF
/// SETNORM(0o2535)`. CCS>0 (mark active during prio): 4 steps -> 0o3455.
/// CCS==0: INHINT consumes its own step; ADS adds FLAGWRD4 once more and
/// stores it; 8 steps -> 0o2535. MASK-fed single-bit: -0/neg dead.
#[must_use]
pub fn chkprio(flagwrd4: u16, oct24100_word: u16, mkovbit_pool: u16) -> ChkprioOut {
    let a1 = ca_cell(flagwrd4);
    let a2 = mask15(a1, oct24100_word);
    let (a3, skip) = ccs4(a2);
    if skip == 0 {
        return ChkprioOut { a: a3, z: 0o3455, flagwrd4_st: flagwrd4, ads_exec: false, steps: 4 };
    }
    let a4 = cs_cell(flagwrd4);
    let a5 = mask15(a4, mkovbit_pool);
    let (a7, flagwrd4_st) = ads_cell(a5, flagwrd4);
    ChkprioOut { a: a7, z: 0o2535, flagwrd4_st, ads_exec: true, steps: 8 }
}

/// Result of [`vbreldsp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VbreldspOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub chan11: u16,
    pub steps: u8,
}

/// `VBRELDSP` @b40:0o3524 superbank (PINBALL, COMANCHE-SHARED verbatim):
/// `CS BIT3(0o4751 LIVE) / EXTEND / WAND DSALMOUT(ch 0o11 io) / CCS
/// 21/22REG(era 0o0115) / CAF BIT14(0o4736 LIVE) / MASK
/// MONSAVE1(0o1020) / CCS A / TC UNSUSPEN(0o3542)`. EXT WAND io-style: n =
/// oc(A) & (io & 0x7FFF), se into A, n & 0x7FFF back to ch 0o11 (plain
/// io_mem, readback visible). CCS4>0 && CCS7>0: TC parks Q := own+1 =
/// 0o3534, raw-lands Z = 0o3542 (pinned), 8 steps. Every other band skips
/// the TC and falls to the TSTLTS4 head 0o3534 (pinned): steps 7 (CCS4>0,
/// CCS7==0), 6 (CCS4==0) or 5 (CCS4 -0 skips CAF+MASK, CCS7 on A=0).
#[must_use]
pub fn vbreldsp(
    bit3_pool: u16,
    io11: u16,
    reg115: u16,
    bit14_pool: u16,
    monsave1: u16,
    q_seed: u16,
) -> VbreldspOut {
    let a1 = cs_cell(bit3_pool);
    let n = (overflow_correction(a1) & 0x7FFF) & (io11 & 0x7FFF);
    let a3 = sign_extend(n);
    let _ = a3;
    let (a4, skip) = ccs4(reg115);
    if skip == 0 {
        let a5 = ca_cell(bit14_pool);
        let a6 = mask15(a5, monsave1);
        let (a7, s2) = ccs4(a6);
        if s2 == 0 {
            return VbreldspOut { a: a7, z: 0o3542, q: 0o3534, chan11: n & 0x7FFF, steps: 8 };
        }
        return VbreldspOut { a: a7, z: 0o3534, q: q_seed, chan11: n & 0x7FFF, steps: 7 };
    }
    if skip == 3 {
        // ccs -0 skips CAF + MASK + the second CCS: the root-final TC still
        // runs as the root's own next step (parks Q, raw-lands 0o3542).
        return VbreldspOut { a: 0, z: 0o3542, q: 0o3534, chan11: n & 0x7FFF, steps: 5 };
    }
    let a6 = mask15(a4, monsave1);
    let (a7, s2) = ccs4(a6);
    debug_assert_eq!(s2, 1);
    VbreldspOut { a: a7, z: 0o3534, q: q_seed, chan11: n & 0x7FFF, steps: 6 }
}

/// Result of [`jobwake3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jobwake3Out {
    pub a: u16,
    pub z: u16,
    pub locctr_st: u16,
    pub steps: u8,
}

/// `JOBWAKE3` @b1:0o3036 (EXECUTIVE, COMANCHE-SHARED verbatim): `CAF
/// COREINC(b1 ROM cell 0o3034 LIVE) / ADS LOCCTR(0o0064) / CCS
/// EXECTEM2(0o0062) / TCF JOBWAKE4(0o3030) / CS ONE(0o4753 LIVE) / TS
/// LOCCTR / TCF ENDFIND(0o5160 fixed)`. CCS>0: 4 steps -> 0o3030, LOCCTR
/// keeps the ADS store. CCS==0: skip the TCF, CS ONE / TS LOCCTR overwrite
/// the ADS store, TCF raw-lands Z = 0o5160 (fixed, pinned), 6 steps. CCS
/// -0 (EXECTEM2 seeded 0xFFFF) skips TCF+CS+TS: lands 0o3043 (real word
/// `TS LOCCTR`, pinned, NEVER executed), 3 steps, A := 0, LOCCTR = ADS
/// store.
#[must_use]
pub fn jobwake3(coreinc_word: u16, locctr: u16, exectem2: u16, one_pool: u16) -> Jobwake3Out {
    let a1 = ca_cell(coreinc_word);
    let (_a2, st) = ads_cell(a1, locctr);
    let (a3, skip) = ccs4(exectem2);
    match skip {
        0 => Jobwake3Out { a: a3, z: 0o3030, locctr_st: st, steps: 4 },
        1 => {
            let a5 = cs_cell(one_pool);
            Jobwake3Out { a: a5, z: 0o5160, locctr_st: wr15(a5), steps: 6 }
        }
        _ => Jobwake3Out { a: 0, z: 0o5160, locctr_st: st, steps: 4 },
    }
}

/// Result of [`begdes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BegdesOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `BEGDES` @b25:0o2604 (P20-P25): `CS RADMODES(0o0110) / MASK
/// REMODBIT(0o4736 LIVE) / CCS A / TC STDESIG(0o2613) / TC
/// REMODE(0o2202)`. CCS>0: TC STDESIG parks Q := own+1 = 0o2607, raw-lands
/// Z = 0o2613 (pinned), 4 steps. CCS==0: skip, TC REMODE parks Q := 0o2611,
/// Z = 0o2202 (pinned), 4 steps. CCS -0 lands 0o2611 (DESLOOP head,
/// pinned), 3 steps, Q untouched. MASK single-bit pool: neg band dead.
#[must_use]
pub fn begdes(radmodes: u16, remodbit_pool: u16, q_seed: u16) -> BegdesOut {
    let a1 = cs_cell(radmodes);
    let a2 = mask15(a1, remodbit_pool);
    let (a3, skip) = ccs4(a2);
    match skip {
        0 => BegdesOut { a: a3, z: 0o2613, q: 0o2610, steps: 4 },
        1 => BegdesOut { a: a3, z: 0o2202, q: 0o2611, steps: 4 },
        _ => BegdesOut { a: 0, z: 0o2611, q: q_seed, steps: 3 },
    }
}

/// Result of [`vertdrft`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VertdrftOut {
    pub a: u16,
    pub z: u16,
    pub folded_cell: usize,
    pub len_ot_st: u16,
    pub driftt_st: u16,
    pub steps: u8,
}

/// `VERTDRFT` @b37:0o2231 (IMU_PERFORMANCE_TESTS_2, COMANCHE-DIFFERS): `CA
/// 3990DEC(b37 ROM cell 0o2471 LIVE) / TS LENGTHOT(k 0o2412 -> era 0o1412
/// via the 11-bit store mask, sw-47) / INDEX POSITON(era 0o1416, one-shot
/// sw-31) / CS SOUTHDR-2(folded k = 0o1417 + idx via s15_idx) / TS
/// DRIFTT(era 0o1442) / CCS PIPINDEX(era 0o1415) / TCF PON4(0o2245)`. CCS>0:
/// 7 steps -> 0o2245 (pinned). CCS==0: 6 steps, fall onto the PON2 head
/// 0o2240 (pinned). CCS -0: lands 0o2241 (pinned), A := 0, 5 steps.
#[must_use]
pub fn vertdrft(dec3990_word: u16, positon: u16, pipindex: u16, cell: &dyn Fn(usize) -> u16) -> VertdrftOut {
    let a1 = ca_cell(dec3990_word);
    let len_ot_st = wr15(a1);
    let folded = s15_idx(0o041417, positon) & 0o7777;
    let a4 = cs_cell(cell(folded as usize));
    let driftt_st = wr15(a4);
    let (a6, skip) = ccs4(pipindex);
    let (z, steps) = match skip {
        0 => (0o2245u16, 7u8),
        1 => (0o2240, 6),
        _ => (0o2242, 6),
    };
    VertdrftOut { a: if skip == 3 { 0 } else { a6 }, z, folded_cell: folded as usize, len_ot_st, driftt_st, steps }
}


// ===========================================================================
// sw-55 real-logic tier batch 24 (sweep55): seven self-contained LUMINARY131
// roots across IMU_MODE_SWITCHING_ROUTINES, LANDING_ANALOG_DISPLAYS,
// PINBALL_GAME__BUTTONS_AND_LIGHTS, P70-P71, T4RUPT_PROGRAM,
// AGC_BLOCK_TWO_SELF-CHECK. All landings are pinned words, NEVER executed.
// CCS cell-operand quirk (ragc cf.rs ccs): the test value is C(k) and the
// ACCUMULATOR is overwritten from the CELL arm value (A := C(k)-1 on the
// positive arm), not decremented from A — mirrored verbatim.
// ===========================================================================

/// Result of [`rndrefdr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RndrefdrOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub fw1_st: u16,
    pub fw2_st: u16,
    pub fw3_st: u16,
    pub steps: u8,
}

/// `RNDREFDR` @b7:0o3166 (IMU_MODE_SWITCHING_ROUTINES): `CS TRACKBIT(0o4747
/// pool LIVE) / MASK FLAGWRD1(0o0075) / TS FLAGWRD1 / CS DRFTBIT(0o4735) /
/// MASK FLAGWRD2(0o0076) / TS FLAGWRD2 / CS REFSMBIT(0o4737) / MASK
/// FLAGWRD3(0o0077) / TS FLAGWRD3 / TC Q`. CS-fed MASK output keeps
/// bit15==bit14, so every `TS` clamp arm is structurally unarmable (sw-17).
/// `TC Q`: Z := raw operand 0o2, Q parks own+1 = 0o3200 (raw-land, sw-37).
/// 10 steps.
#[must_use]
pub fn rndrefdr(
    trackbit_pool: u16,
    drftbit_pool: u16,
    refsmbit_pool: u16,
    fw1: u16,
    fw2: u16,
    fw3: u16,
) -> RndrefdrOut {
    let a1 = cs_cell(trackbit_pool);
    let a2 = mask15(a1, fw1);
    let fw1_st = ts15(a2);
    let a3 = cs_cell(drftbit_pool);
    let a4 = mask15(a3, fw2);
    let fw2_st = ts15(a4);
    let a5 = cs_cell(refsmbit_pool);
    let a6 = mask15(a5, fw3);
    let fw3_st = ts15(a6);
    RndrefdrOut { a: a6, z: 0o2, q: 0o3200, fw1_st, fw2_st, fw3_st, steps: 10 }
}

/// Result of [`aborton`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbortonOut {
    pub a: u16,
    pub z: u16,
    pub imodes33_st: u16,
    pub fw1_st: u16,
    pub steps: u8,
}

/// `ABORTON` @b21:0o3066 (LANDING_ANALOG_DISPLAYS): `CS BITS8/7(b21 window
/// cell 0o3075, LIVE ROM) / MASK IMODES33(0o1300) / TS IMODES33 / CS
/// DIDFLBIT(0o4736 pool) / MASK FLAGWRD1(0o0075) / TS FLAGWRD1 / TCF
/// TASKOVER`. TCF raw-lands Z = 0o5261 (fixed, pinned, NEVER run), no Q
/// park. TS clamp arms unarmable (CS/MASK chain keeps bit15==bit14). 7 steps.
#[must_use]
pub fn aborton(bits87_word: u16, imodes33: u16, didflbit_pool: u16, fw1: u16) -> AbortonOut {
    let a1 = cs_cell(bits87_word);
    let a2 = mask15(a1, imodes33);
    let imodes33_st = ts15(a2);
    let a3 = cs_cell(didflbit_pool);
    let a4 = mask15(a3, fw1);
    let fw1_st = ts15(a4);
    AbortonOut { a: a4, z: 0o5261, imodes33_st, fw1_st, steps: 7 }
}

/// Result of [`reqex1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reqex1Out {
    pub a: u16,
    pub z: u16,
    pub mpac_st: u16,
    pub mpac4_st: u16,
    pub steps: u8,
}

/// `REQEX1` @b41(superbank):0o3506 (PINBALL_GAME__BUTTONS_AND_LIGHTS):
/// `TS MPAC(0o0154) / CS BIT1(0o4753 pool) / MASK DSPTEM1(0o1044) / TS
/// MPAC+4(0o0160)`. Raw-A `TS` clamp arms LIVE: an armed clamp clamps A,
/// stores wr15(pre-clamp), and skips the CS INSIDE its own step (sw-15:
/// armed clamp skips only the adjacent word; MASK still runs on the clamped
/// A; steps 3 vs 4). Fall land Z = own+1 = 0o3512 (pinned, NEVER run).
#[must_use]
pub fn reqex1(a_seed: u16, bit1_pool: u16, dsptem1: u16) -> Reqex1Out {
    let (a1, mpac_st, skip) = ts_cell(a_seed);
    let a2 = if skip { a1 } else { cs_cell(bit1_pool) };
    let a3 = mask15(a2, dsptem1);
    let mpac4_st = ts15(a3);
    let steps = if skip { 3 } else { 4 };
    Reqex1Out { a: a3, z: 0o3512, mpac_st, mpac4_st, steps }
}

/// Result of [`throtup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrotupOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub chan14: u16,
    pub steps: u8,
}

/// `THROTUP` @b32:0o3725 (P70-P71): `CAF BIT13(0o4737 pool) / TS
/// THRUST(0o0055) / CAF BIT4(0o4750 pool) / EXTEND / WOR CHAN14 / TC Q`.
/// Cell 0o55 sits in ragc's 0o32..0o60 special window: the THRUST store is
/// INVISIBLE (sw-40), never asserted. io_mem WOR uses the FULL 0x7FFF mask
/// (sw-49): n = oc(A)|(io&0x7FFF), se into A, n&0x7FFF back to ch14.
/// EXTEND is its own step (sw-47): 6 steps. TC Q raw-lands Z=0o2, parks
/// Q := own+1 = 0o3733.
#[must_use]
pub fn throtup(bit13_pool: u16, bit4_pool: u16, io14: u16) -> ThrotupOut {
    let a1 = ca_cell(bit13_pool);
    let _thrust_st = ts15(a1); // invisible store, ragc special window
    let a2 = ca_cell(bit4_pool);
    let n = (overflow_correction(a2) & 0x7FFF) | (io14 & 0x7FFF);
    ThrotupOut { a: sign_extend(n), z: 0o2, q: 0o3733, chan14: n & 0x7FFF, steps: 6 }
}

/// Result of [`iturnon2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Iturnon2Out {
    pub a: u16,
    pub z: u16,
    pub imodes30_st: u16,
    pub radmodes_st: u16,
    pub steps: u8,
}

/// `ITURNON2` @b6:0o2556 (T4RUPT_PROGRAM): `CS IMODES30(0o1277) / MASK
/// BIT7(0o4745 pool) / ADS IMODES30(0o1277 — ragc `ads` reads AND stores
/// the SINGLE masked cell, sw-52) / CAF RRINIT(b6 window cell 0o2564, LIVE
/// ROM) / TS RADMODES(0o0110) / TCF NXTIFAIL`. TS on the CAF-fed se-shaped
/// A cannot arm. TCF raw-lands Z = 0o2225 (pinned, NEVER run). 6 steps.
#[must_use]
pub fn iturnon2(imodes30: u16, bit7_pool: u16, rrinit_word: u16) -> Iturnon2Out {
    let a1 = cs_cell(imodes30);
    let a2 = mask15(a1, bit7_pool);
    let (a3, imodes30_st) = ads_cell(a2, imodes30);
    let a4 = ca_cell(rrinit_word);
    let (a5, radmodes_st, _skip) = ts_cell(a4);
    Iturnon2Out { a: a5, z: 0o2225, imodes30_st, radmodes_st, steps: 6 }
}

/// Result of [`endimu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndimuOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ENDIMU` @b7:0o3622 (IMU_MODE_SWITCHING_ROUTINES): `EXTEND / READ
/// DSALMOUT(ch 0o11, plain io_mem in ragc, sw-13) / MASK BIT1(0o4753 pool)
/// / CCS A / TCF IMUBAD`. EXT READ: A := se(io_raw) raw-16 store. Pool
/// BIT1 is fixed 0o000001, so the CCS -0/skip-2 band is structurally DEAD
/// in the LIVE window (documented, unasserted). CCS zero arm skips the TCF
/// INSIDE its own step landing Z = 0o3630 with A := 0 in 4 steps (same
/// cell as the TCF target!); non-zero arm runs the TCF: Z = 0o3630,
/// A := a-1, 5 steps. Pin 0o3630 head, NEVER run.
#[must_use]
pub fn endimu(io11: u16, bit1_pool: u16) -> EndimuOut {
    let a1 = sign_extend(io11);
    let a2 = mask15(a1, bit1_pool);
    let (a3, skip) = ccs4(a2);
    let (z, steps) = if skip == 0 { (0o3630u16, 5u8) } else { (0o3627, 4) };
    EndimuOut { a: a3, z, steps }
}

/// Result of [`cntrloop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CntrloopOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub skeep2_st: u16,
    pub fold: u16,
    pub cs_cell: usize,
    pub steps: u8,
}

/// `CNTRLOOP` @b43(superbank):0o3514 (AGC_BLOCK_TWO_SELF-CHECK): `TS
/// SKEEP2(0o1372) / AD SBIT4(0o4750 word) / INDEX A / CS 0000 / CCS
/// SKEEP2 / TC CNTRLOOP`. ragc quirks mirrored: `AD` reads through
/// `get_kaddr_ram` (11-bit mask, sw-52), `INDEX A` folds RAW A into
/// `calculate_instr_data` (sw-42), the folded CS operand re-masks, and
/// `CCS SKEEP2` OVERWRITES A from the CELL value (ragc cf.rs: positive arm
/// A := C(k)-1, negative arm A := (C(k)^0xFFFF)-1, zero/-0 arms A := 0).
/// Arms: C(k)==0 skips the TC -> fall Z = 0o3522 (5 steps); positive -> TC
/// raw-lands Z = 0o3514, Q := 0o3522 (6 steps); -0 (reachable via seed
/// 0o77777, wr15 -> 0o77777 -> rd16 = 0xFFFF) skips TWO -> Z = 0o3525
/// (5 steps). TS clamp arm (seed 0x4000) skips the AD inside its own step:
/// A := +1 folds into the CS word, 5 steps, positive CCS arm (stores -1).
#[must_use]
pub fn cntrloop(
    a_seed: u16,
    ad_view: u16,
    cell: &dyn Fn(usize) -> u16,
) -> CntrloopOut {
    let (a1, skeep2_st, skip_ad) = ts_cell(a_seed);
    let a2 = if skip_ad { a1 } else { s16a(a1, rd15(ad_view)) };
    let folded = s15_idx(0o040000, a2);
    let ccell = (folded & 0o7777) as usize;
    let a3 = cs_cell(cell(ccell));
    let testv = rd15(skeep2_st);
    let (a4, skip) = match testv {
        0 => (0, 1u8),
        0xFFFF => (0, 3),
        v if v <= 0o077777 => (v - 1, 0),
        v => ((v ^ 0xFFFF) - 1, 2),
    };
    let base = if skip_ad { 4u8 } else { 5 };
    let (z, steps) = match skip {
        0 => (0o3514u16, base + 1), // TC runs: raw-land own, Q := own+1
        1 => (0o3522, base),        // zero arm skips TC: pc+1 = own+2
        3 => (0o3524, base),        // -0 skips two: pc+3 = own+4
        _ => (0o3523, base),        // negative skips one more: pc+2 = own+3
    };
    let q = if skip == 0 { 0o3522 } else { 0 };
    // NOTE: `fold`/`cs_cell` are diagnostic only — the folded CS result
    // flows ONLY into A, which the CCS cell arms OVERWRITE from the cell
    // value, and the check_editing trace on cells 0o20..0o23 goes through
    // ragc's opaque editing peripherals (writes re-encode). Mutation
    // coverage therefore targets the CCS arm table, not the fold.
    CntrloopOut { a: a4, z, q, skeep2_st, fold: folded, cs_cell: ccell, steps }
}

// --- sweep-56 real-logic tier batch 25 (Luminary131, 2026-12-10) -----------

/// Result of [`get2232`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Get2232Out {
    pub a: u16,
    pub ebank_st: u16,
    pub itemp3_st: u16,
    pub itemp4_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `GET22/32` (LANDING_ANALOG_DISPLAYS.agc): `CAF EBANK6 / TS EBANK /
/// CA M22 / TS ITEMP3 / CA M32 / TS ITEMP4 / CAF EBANK7 / TS EBANK`.
/// Both EBANK loads are `se`-form pool words so the TS clamp arms are
/// structurally unreachable; each TS-EBANK store re-encodes through the
/// bank port (`ts_eb`). Straight line: 8 steps, Z = 0o2561.
pub fn get2232(ebank6: u16, ebank7: u16, m22: u16, m32: u16) -> Get2232Out {
    let eb1 = ts_eb(ca_cell(ebank6));
    let _ = eb1; // overwritten by the second TS EBANK before anyone reads
    let itemp3_st = ts15(ca_cell(m22));
    let a3 = ca_cell(m32);
    let itemp4_st = ts15(a3);
    let a = ca_cell(ebank7); // the closing CAF overwrites A
    Get2232Out {
        a,
        ebank_st: ts_eb(a),
        itemp3_st,
        itemp4_st,
        z: 0o2561,
        steps: 8,
    }
}

/// Result of [`v59gp63`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct V59Gp63Out {
    pub a: u16,
    pub ebank_st: u16,
    pub rpcrtime_st: u16,
    pub rpcrqsw_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `V59GP63` (P20-P25.agc): `CA EBANK7 / TS EBANK / CA POSMAX /
/// TS RPCRTIME / CS BIT14 / TS RPCRTQSW`. `CA`/`CS` outputs are `se`-form
/// (`bit15 == bit14`), so every TS clamp arm is structurally unreachable.
/// 6 steps, Z = 0o3547.
pub fn v59gp63(ebank7: u16, posmax: u16, bit14: u16) -> V59Gp63Out {
    let ebank_st = ts_eb(ca_cell(ebank7));
    let a2 = ca_cell(posmax);
    let rpcrtime_st = ts15(a2);
    let a3 = cs_cell(bit14);
    let (a, rpcrqsw_st, _skip) = ts_cell(a3);
    V59Gp63Out { a, ebank_st, rpcrtime_st, rpcrqsw_st, z: 0o3547, steps: 6 }
}

/// Result of [`desretrn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesretrnOut {
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `DESRETRN` (P20-P25.agc): `CA RADCADR / EXTEND / BZF DESRTRN /
/// TC ENDOFJOB`. ragc's EXTEND-BZF tests the raw A and does NOT
/// decrement it on the fall leg (unlike plain CCS). Both zero arms
/// (0, -0) land on 0o2463; the fall `TC ENDOFJOB` jumps to the
/// *operand* 0o5155 and parks Q = own+1 = 0o2463 (ragc `tc` quirk).
pub fn desretrn(radcadr: u16) -> DesretrnOut {
    let a = ca_cell(radcadr);
    if a == 0 || a == 0xFFFF {
        DesretrnOut { a, z: 0o2463, q: 0, steps: 3 }
    } else {
        DesretrnOut { a, z: 0o5155, q: 0o2463, steps: 4 }
    }
}

/// Result of [`mr_klean`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MrKleanOut {
    pub a: u16,
    pub l: u16,
    pub ph1_st: u16,
    pub ph2_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `MR.KLEAN` (FRESH_START_AND_RESTART.agc): `INHINT / EXTEND /
/// DCA NEG0 / DXCH -PHASE2`. ragc `dca` reads pair (k, k+1) with k =
/// word&0o7777 - 1, so `DCA NEG0` (word 0o34755, k = 0o4754) loads A :=
/// se(C 0o4754) = se(-0) = 0xFFFF raw-stored and L := wr15(se(C 0o4755))
/// = wr15(ZERO). `DXCH -PHASE2` (word 0o52754) then swaps A/L with the
/// pair (0o753, 0o754). 4 steps, Z = 0o2645.
pub fn mr_klean(neg0: u16, zero: u16, ph1: u16, ph2: u16) -> MrKleanOut {
    let a_dca = ca_cell(neg0); // A := se(C 0o4754), raw-stored
    let l_dca = wr15(rd15(zero)); // L via the corrected 15-bit port
    let (a, l, ph1_st, ph2_st) = dxch_pair(a_dca, l_dca, ph1, ph2);
    MrKleanOut { a, l, ph1_st, ph2_st, z: 0o2645, steps: 4 }
}

/// Result of [`longclcl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LongclclOut {
    pub a: u16,
    pub l: u16,
    pub goloc_st: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `LONGCLCL` (RESTARTS_ROUTINE.agc): `CA LGCLCADR / TS GOLOC-1 /
/// EXTEND / DCA LONGTIME / TC GOLOC-1`. `TS GOLOC-1` (word 0o54704,
/// get_kaddr_ram 11-bit) stores `wr15(se(C LGCLCADR))` into cell 0o704;
/// `se`-form A keeps the TS clamp arms unreachable. `DCA LONGTIME`
/// (word 0o31153, k = 0o1152) reloads A := se(C1152) raw, L :=
/// wr15(se(C1153)). `TC GOLOC-1` lands raw on the operand 0o704 and
/// parks Q = own+1 = 0o3735. 5 steps.
pub fn longclcl(lgclcdr: u16, lt0: u16, lt1: u16) -> LongclclOut {
    let a1 = ca_cell(lgclcdr);
    let (a2, goloc_st, _skip) = ts_cell(a1);
    let _ = a2; // DCA overwrites A next
    let a = rd15(lt0);
    let l = wr15(rd15(lt1));
    LongclclOut { a, l, goloc_st, z: 0o704, q: 0o3735, steps: 5 }
}

/// Result of [`majp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MajpOut {
    pub a: u16,
    pub r70_st: u16,
    pub r71_st: u16,
    pub io14_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `MAJ+` (IMU_MODE_SWITCHING_ROUTINES.agc): `EXTEND / DCA GYROFRAC /
/// DAS RUPTREG1 / CA ITEMP4 / EXTEND / WOR CHAN14 / CAF LOW7 /
/// MASK RUPTREG2 / XCH RUPTREG2`. `DCA GYROFRAC` (word 0o33621, k =
/// 0o3620) loads the (GYROFRAC, +1) pair; `DAS RUPTREG1` (word 0o20071,
/// k = 0o70) adds the 16.16 pair (RUPTREG1, RUPTREG2) in place and sets
/// A to the ragc overflow token (0/1/-2), L := 0. EXT WOR: A :=
/// se(wr15(A) | (io14 & 0o77777)), io14 := the OR (visible on the VDC
/// window read-back). MASK/XCH chain ends reading RUPTREG2 back. 9
/// steps, Z = 0o3471 (landing PIN — next root `MINUS` is out of scope).
pub fn majp(gyrofrac: u16, gf1: u16, itemp4: u16, io14: u16, low7: u16, r70: u16, r71: u16) -> MajpOut {
    let a1 = rd15(gyrofrac); // DCA stores A raw: se(C 0o3620)
    let l1 = wr15(rd15(gf1));
    let (a2, _l0, r70_st, r71_st) = das_pair(a1, l1, r70, r71);
    let _ = a2; // CA overwrites
    let a3 = ca_cell(itemp4);
    let n = wr15(a3) | (io14 & 0o77777); // ragc generic WOR: 15-bit OR
    let a4 = rd15(n);
    let _ = a4; // CAF overwrites
    let a5 = ca_cell(low7);
    let a6 = mask15(a5, r71_st);
    let (a, r71_st) = xch_cell(a6, r71_st);
    MajpOut { a, r70_st, r71_st, io14_st: n, z: 0o3471, steps: 9 }
}

/// Result of [`gtsqaxis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GtsqaxisOut {
    pub a: u16,
    pub l: u16,
    pub w0_st: u16,
    pub w1_st: u16,
    pub kcentr_st: u16,
    pub kq_cell: usize,
    pub qdiff_cell: usize,
    pub z: u16,
    pub steps: u8,
}

/// `GTSQAXIS` (TRIM_GIMBAL_CONTROL_SYSTEM.agc): `DXCH WCENTRAL-1 /
/// INDEX QRCNTR / CA KQ / TS KCENTRAL / EXTEND / BZF POSDRIVE+1 /
/// INDEX QRCNTR / CA QDIFF`. ragc folds the INDEX offset into the whole
/// instruction word BEFORE decode, so the CA cell is
/// `s15_idx(word, C QRCNTR) & 0o7777`. The 8th word 0o31450 decodes as a
/// plain CA (no EXTEND precedes it — ragc's own disassembler agrees) and
/// loads se(C QDIFF). EXTEND-BZF taken on 0/-0 lands on 0o3575 (3-step
/// head skipped → 6 steps, no Q park); fall-through ends 0o3142 after 8
/// steps. `cell` reads the live b14 window (cells 0o1504/0o1450 area).
pub fn gtsqaxis(a_in: u16, l_in: u16, w0: u16, w1: u16, qrcntr: u16, cell: &dyn Fn(usize) -> u16) -> GtsqaxisOut {
    let (a1, l, w0_st, w1_st) = dxch_pair(a_in, rd15(l_in), w0, w1);
    let _ = a1; // CA overwrites
    let kq_cell = (s15_idx(0o31504, rd15(qrcntr)) & 0o7777) as usize;
    let a2 = rd15(cell(kq_cell));
    let kcentr_st = ts15(a2); // se-form -> TS clamp arms unreachable
    let taken = a2 == 0 || a2 == 0xFFFF;
    if taken {
        return GtsqaxisOut {
            a: a2, l, w0_st, w1_st, kcentr_st,
            kq_cell, qdiff_cell: 0, z: 0o3575, steps: 6,
        };
    }
    let qdiff_cell = (s15_idx(0o31450, rd15(qrcntr)) & 0o7777) as usize;
    let a = rd15(cell(qdiff_cell));
    GtsqaxisOut { a, l, w0_st, w1_st, kcentr_st, kq_cell, qdiff_cell, z: 0o3142, steps: 8 }
}

/// Result of [`dndump2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dndump2Out {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub eb_st: u16,
    pub cell1: usize,
    pub cell2: usize,
    pub z: u16,
    pub steps: u8,
}

/// `DNDUMP2` (DOWN-TELEMETRY_PROGRAM.agc): `CA DUMPLOC / TS EBANK /
/// MASK LOW8 / TS Q / CA NEG0 / TS L / INDEX Q / MASK 0o1401 / XCH L /
/// INDEX Q / MASK 0o1400 / TCF DNTMEXIT`. `TS Q`/`TS L` write the raw
/// 16-bit register ports; LOW8 (0o377) caps A at band 00 so the TS-Q
/// clamp arm is structurally unreachable, and NEG0 is se-form so TS-L's
/// is too. Both MASK words fold `C(Q)` into the whole instruction word
/// first (`s15_idx`), so the accessed cells are 0o1400+Q / 0o1401+Q
/// inside the live EBANK=1400 window. `TCF DNTMEXIT` (EXTEND-prefixed
/// TCF) jumps to the operand 0o3713 WITHOUT parking Q. 12 steps.
pub fn dndump2(dumploc: u16, low8: u16, neg0: u16, cell: &dyn Fn(usize) -> u16) -> Dndump2Out {
    let a1 = ca_cell(dumploc);
    let eb_st = ts_eb(a1);
    let q = a1 & rd15(low8); // MASK LOW8, then TS Q stores A raw (band 00)
    let a3 = ca_cell(neg0);
    let l_st = wr15(a3); // TS L (band 11 -> no clamp)
    let cell1 = (s15_idx(0o71401, q) & 0o7777) as usize;
    let a4 = mask15(a3, cell(cell1));
    let (a5, l) = xch_cell(a4, l_st); // A := se(stored L); L := wr15(a4)
    let cell2 = (s15_idx(0o71400, q) & 0o7777) as usize;
    let a = mask15(a5, cell(cell2));
    Dndump2Out { a, l, q, eb_st, cell1, cell2, z: 0o3713, steps: 12 }
}

// ============================================================================
// sw-57 real-logic tier batch 26 (sweep57).
// ============================================================================

/// ragc EXTEND-prefixed zero-branch predicates (`instr::cf`), both keyed on
/// the RAW A register: `BZF` branches on +0/-0 (`0x0000`/`0xFFFF`); `BZMF`
/// branches unless raw `0 < A < 0x8000` (negatives, -0 and bit15-set values
/// all branch, cf.rs `_ if a > 0 && a < 0x8000 => fall`).
#[inline]
pub fn ext_bzf(a_raw: u16) -> bool {
    a_raw == 0x0000 || a_raw == 0xFFFF
}

#[inline]
pub fn ext_bzmf(a_raw: u16) -> bool {
    !(a_raw > 0x0000 && a_raw < 0x8000)
}

/// ragc `WAND` on a non-CHANEL2 io port (`instr::io::wand` default arm):
/// `n = read_s15(A) & (io & 0x7FFF)`; `A := se(n)`; `io := n & 0x7FFF`.
/// `read_s15(A)` is `oc(A) & 0x7FFF` == `wr15(A)`. Returns (new A, new io).
#[inline]
pub fn wand_full15(a: u16, io_raw: u16) -> (u16, u16) {
    let n = wr15(a) & (io_raw & 0x7FFF);
    (rd15(n), n & 0x7FFF)
}

/// LVMINLM (LANDING_ANALOG_DISPLAYS.agc, b21 @0o3017, 4 steps, Z lands
/// 0o3023): INDEX QRNDXER / CS LATVMETR / INDEX QRNDXER / AD LATVEL. Both
/// INDEX arms fold `C(0o65)` (raw 15-bit, -0 adds as +0) into the operand
/// k-field via `s15_add`; `lvminlm_cells` gives the folded RAM cells so the
/// differential reads the engine. Port takes the two live cell reads.
pub fn lvminlm_cells(idx_raw: u16) -> (usize, usize) {
    (
        (s15_idx(0o041676, idx_raw) & 0o7777) as usize,
        (s15_idx(0o061700, idx_raw) & 0o7777) as usize,
    )
}

pub fn lvminlm(latvmetr: u16, latvel: u16) -> u16 {
    let a = !rd15(latvmetr); // CS folded operand: A := ~se(word)
    ad_cell(a, latvel) // AD folded operand: A := s16a(A, se(word))
}

/// NOTALLOW (TRIM_GIMBAL_CONTROL_SYSTEM.agc, b21 @0o3416, 6 steps):
/// CAF OCT31 / INDEX QRNDXER / TS QGOTO / CAF ZERO / TS ALLOWGTS /
/// TCF DONEYET (Z := 0o3426 raw, Q untouched). The INDEX fold shifts the
/// whole TS k-field, so the STORE cell moves (`0o55631 + idx`); A final is
/// 0 and ALLOWGTS := 0 unconditionally. Returns (folded store cell, store).
pub fn notallow(oct31: u16, idx_raw: u16) -> (usize, u16) {
    let cell = (s15_idx(0o055631, idx_raw) & 0o1777) as usize;
    (cell, wr15(rd15(oct31)))
}

/// TIMQGMBL (TRIM_GIMBAL_CONTROL_SYSTEM.agc, b21 @0o3335, 6/7 steps):
/// CAF ZERO / TS QRNDXER (0o66 := 0) / INDEX QRNDXER / CA ACCDOTQ /
/// EXTEND + BZMF TGOFFNOW / TS NZACCDOT. Branch on raw A: taken leg ends
/// 6 steps at Z = 0o3412; fall leg stores NZACCDOT := wr15(A), 7 steps,
/// Z = 0o3344. Returns (A, took_branch); fall store = wr15(A).
pub fn timqgmbl(accdotq: u16) -> (u16, bool) {
    let a = rd15(accdotq);
    (a, ext_bzmf(a))
}

/// Result of [`reversal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReversalOut {
    /// A after the WAND.
    pub a: u16,
    /// Folded QACCDOT store cell.
    pub store_cell: usize,
    /// C(QACCDOT+IDX) after the TS.
    pub qaccdot_st: u16,
    /// CHAN12 after the WAND (n & 0x7FFF).
    pub chan: u16,
}

/// REVERSAL (TRIM_GIMBAL_CONTROL_SYSTEM.agc, b21 @0o3607, 6 steps, Z lands
/// 0o3615): INDEX QRCNTR / TS QACCDOT / INDEX QRCNTR / CS GMBLBITA /
/// EXTEND + WAND CHAN12. TS stores the INCOMING A (caller leaves 0 in via
/// CCS on -1); vectors keep A out of the TS clamp bands (CS-fed A never
/// arms anyway, but the incoming value here is arbitrary).
pub fn reversal(a_in: u16, qrcntr_raw: u16, gmblbita: u16, ch12_raw: u16) -> ReversalOut {
    let store_cell = (s15_idx(0o055510, qrcntr_raw) & 0o1777) as usize;
    let qaccdot_st = wr15(a_in);
    let a2 = !rd15(gmblbita); // CS folded window ROM word
    let (a, chan) = wand_full15(a2, ch12_raw);
    ReversalOut { a, store_cell, qaccdot_st, chan }
}

/// Result of [`negedot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegedotOut {
    pub e_st: u16,
    pub edot_st: u16,
    pub dif1_st: u16,
    pub dif2_st: u16,
    /// A after the closing CS SENSOR.
    pub a: u16,
}

/// NEGEDOT (TJET_LAW.agc, b17 @0o3320, 8 steps, Z lands 0o3330):
/// CS E / TS E / CS EDOT / TS EDOT / CAF BIT1 / ADS ADRSDIF1 (11-bit RAM
/// cell 0o1745) / TS ADRSDIF2 / CS SENSOR (window ROM). CS-fed TS stores
/// never arm the clamp bands. 3rd Comanche-absent TJET_LAW root.
pub fn negedot(e: u16, edot: u16, dif1: u16, bit1: u16, sensor: u16) -> NegedotOut {
    let a1 = !rd15(e);
    let e_st = wr15(a1);
    let a2 = !rd15(edot);
    let edot_st = wr15(a2);
    let a3 = rd15(bit1); // CAF BIT1 (live pool word, value 1)
    let (a4, dif1_st) = ads_cell(a3, dif1); // A raw, cell := wr15(sum)
    NegedotOut { e_st, edot_st, dif1_st, dif2_st: wr15(a4), a: !rd15(sensor) }
}

/// GLINVERT (T4RUPT_PROGRAM.agc, b6 @0o2500 off 0o500, 7 steps):
/// CS CYR / MASK BIT6(0o4746) / AD BIT15(0o4735) / XCH CYR /
/// MASK ODDMASK(0o2162 ROM 0o37737) / ADS CYR / TCF GLROCK0+? (Z := 0o5270
/// raw, Q untouched). COMANCHE SHARED-VERBATIM. The ADS leg re-adds the
/// swapped-in CYR value: A := s16a(a5, se(mid)). Returns (A final, CYR raw).
pub fn glinvert(cyr: u16, bit6: u16, bit15: u16, oddmask: u16) -> (u16, u16) {
    let a1 = !rd15(cyr);
    let a2 = mask15(a1, bit6);
    let a3 = ad_cell(a2, bit15);
    let (a4, mid) = xch_cell(a3, cyr); // A := se(cell), cell := wr15(a3)
    let a5 = mask15(a4, oddmask);
    ads_cell(a5, mid)
}

/// Result of [`nxtbnk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NxtbnkOut {
    pub a: u16,
    /// C(SKEEP4) after the root; only Some on the fall leg (TS).
    pub skeep4_st: Option<u16>,
    /// Q parked by the closing TC (own+1 = 0o3670); fall leg only.
    pub q: Option<u16>,
    /// Z after the branch/TC (raw 12-bit data, no cell read).
    pub z: u16,
}

/// NXTBNK (AGC_BLOCK_TWO_SELF-CHECK.agc, b43 superbank @0o3660, 4/7/8 steps):
/// CS SKEEP4 / AD LSTBNKCH(0o3750 ROM 0o66100) / EXTEND + BZF ENDSUMS /
/// CA SKEEP4 / AD SBIT11(0o4741) / TS SKEEP4 / TC CHKSUPR(0o3673).
/// Taken leg: 4 steps, Z := 0o3152 raw, no store, Q untouched. Fall leg:
/// 8 steps, SKEEP4 := wr15(a4), Q := 0o3670 raw, Z := 0o3673. When the TS
/// arms (a4 band 0x8000/0x4000, reachable from SKEEP4 in 0o37777-0o40000-
/// style bands, RESET22 precedent), the clamp eats the TC inside the TS
/// step: 7 steps, A := 0xFFFE/0x0001, Z := 0o3670 (the skipped TC's own
/// cell), Q untouched, store still wr15(a4). COMANCHE SHARED-VERBATIM.
pub fn nxtbnk(skeep4: u16, lstbnkch: u16, sbit11: u16) -> NxtbnkOut {
    let a1 = !rd15(skeep4);
    let a2 = ad_cell(a1, lstbnkch);
    if ext_bzf(a2) {
        NxtbnkOut { a: a2, skeep4_st: None, q: None, z: 0o3152 }
    } else {
        let a3 = rd15(skeep4);
        let a4 = ad_cell(a3, sbit11);
        let st = Some(wr15(a4));
        match a4 & 0xC000 {
            0x8000 => NxtbnkOut { a: 0xFFFE, skeep4_st: st, q: None, z: 0o3670 },
            0x4000 => NxtbnkOut { a: 0x0001, skeep4_st: st, q: None, z: 0o3670 },
            _ => NxtbnkOut { a: a4, skeep4_st: st, q: Some(0o3670), z: 0o3673 },
        }
    }
}

// ============ sw-58 real-logic tier batch 27 (sweep58) ====================

/// Output of [`tjcalc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TjcalcOut {
    /// C(0o1742) NUMBERT store: `wr15(a_in)` (clamp stores unconditionally).
    pub numbert_st: u16,
    /// Folded MP operand cell: `s15_idx(0o071566, C(0o1743)) & 0o7777`.
    pub mp_cell: u16,
    /// Folded AD operand cell: `s15_idx(0o061600, C(0o1745)) & 0o7777`.
    pub ad_cell_idx: u16,
    /// A at the branch/landing word.
    pub a: u16,
    /// L after `EXT MP` (write_dp lower half; untouched on armed-TS0 legs
    /// where the CS is skipped but MP still writes L).
    pub l: u16,
    /// C(0o1740) FIREFCT store: `wr15(pre-clamp A)`.
    pub firefct_st: u16,
    /// Landed Z: 0o3575 (EXT BZMF raw land), 0o3416 (fall), or 0o3416 on
    /// the armed-TS9 leg (the EXTEND is skipped, 0o063575 re-decodes as
    /// plain AD 0o3575 of the pinned landing-region word, root ends at
    /// 0o3416).
    pub z: u16,
    /// Executed instruction count.
    pub steps: u8,
}

/// `TJCALC` @b17:0o3402 (TJET_LAW): `TS NUMBERT(0o1742) / CS EDOTSQ(0o1736)
/// / EXTEND / INDEX ADRSDIF2(0o1743) / MP 1/ANET1(0o1566) / INDEX
/// ADRSDIF1(0o1745) / AD FIREDB(0o1600) / EXTEND / SU E(0o1751) / TS
/// FIREFCT(0o1740) / EXTEND / BZMF ZON1,2,3(0o3575)`.
/// ragc quirks mirrored: TS NUMBERT clamps+skips the CS when the entry A
/// lands in band 0x4000/0x8000 (skip slot consumed inside the TS step,
/// 11 steps instead of 12); `su` (arith.rs) is the raw-16 form
/// `A := s16a(A, !rd15(cell))` and its result CAN arm the TS FIREFCT
/// clamp; when armed the EXTEND word is skipped and 0o063575 re-decodes
/// as plain `AD 0o3575` (window word 0o003561) landing 0o3416 in 11 steps.
/// COMANCHE-ABSENT.
#[must_use]
pub fn tjcalc(
    a_in: u16,
    edotsq: u16,
    idx2: u16,
    anet1: u16,
    idx1: u16,
    firedb: u16,
    e_word: u16,
) -> TjcalcOut {
    let mp_cell = s15_idx(0o071566, idx2) & 0o7777;
    let ad_cell_idx = s15_idx(0o061600, idx1) & 0o7777;
    let (a1, numbert_st, armed0) = ts_cell(a_in);
    let a2 = if armed0 { a1 } else { cs_cell(edotsq) };
    let (a3, l) = mp_pair(a2, anet1);
    let a4 = ad_cell(a3, firedb);
    // ragc `su`: full 16-bit ones-complement `A + !(se(cell))`, raw write.
    let a5 = s16a(a4, !rd15(e_word));
    let (a5x, _, armed9) = ts_cell(a5);
    let firefct_st = wr15(a5x);
    if armed9 {
        // EXTEND skipped -> 0o063575 plain-decodes as AD k=0o3575.
        let a7 = ad_cell(a5x, 0o003561);
        TjcalcOut {
            numbert_st,
            mp_cell,
            ad_cell_idx,
            a: a7,
            l,
            firefct_st,
            z: 0o3416,
            steps: if armed0 { 10 } else { 11 },
        }
    } else {
        let (z, base) = if bzmf_raw(a5x) { (0o3575u16, 12u8) } else { (0o3416, 12) };
        TjcalcOut {
            numbert_st,
            mp_cell,
            ad_cell_idx,
            a: a5x,
            l,
            firefct_st,
            z,
            steps: base - u8::from(armed0),
        }
    }
}

/// Output of [`scalloop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalloopOut {
    /// EXT BZMF taken (raw 16-bit A test on the CS/AD result).
    pub taken: bool,
    /// CS operand cell `0o1750` (ind bit set but pending index unarmed).
    pub cs_cell_idx: u16,
    /// AD operand cell `s15_idx(0o735, C(0o1743)) & 0o3777` (RAM op).
    pub ad_cell_idx: u16,
    /// CA operand cell `s15_idx(0o4735, C(0o1743)) & 0o7777` (op 3).
    pub ca_cell_idx: u16,
    /// C(0o1746) after the XCH (`write_s16`: `oc(a3) & 0o77777`).
    pub halfarg_st: u16,
    /// A at landing: AD result (taken) or DV quotient (fall).
    pub a: u16,
    /// L after `EXT DV` (fall leg); engine L-seed passthrough (taken).
    pub l: u16,
    /// Landed Z: 0o3466 raw (MULBUSH) or 0o3506 (fall head).
    pub z: u16,
    /// Executed instruction count (5 taken / 12 fall).
    pub steps: u8,
}

/// `SCALLOOP` @b21:0o3472 (TRIM_GIMBAL_CONTROL_SYSTEM): `CS FUNCTION /
/// INDEX ININDEX(0o1743) / AD 0o735+IDX / EXTEND / BZMF MULBUSH(0o3466)
/// / INDEX ININDEX / CA 0o4735+IDX / XCH HALFARG(0o1746) / EXTEND /
/// DCA(0o1750/0o1751 pair) / EXTEND / DV 0o1746`. k-fields are engine
/// decode truth, NOT the symtab labels: AD word 0o064735 -> RAM k 0o735
/// + pending; op-5 extrabits give XCH k 0o1746 (10-bit field); INDEX
/// words arm C(0o1743). Engine AD here carries OUT of bit15 WITHOUT
/// end-around (`0xFFEF + 0xC000 -> 0xBFF0`), CS is `!rd15`, XCH swaps
/// RAW cell words in and `oc(A)`-masked words out, DCA loads the raw
/// pair. Pool C(0o735) = the 0o40000 -0 pattern keeps idx=0 vectors
/// permanently taken; C(0o736) = 0o20001 makes idx=1 fall.
/// COMANCHE-ABSENT.
#[must_use]
pub fn scalloop(
    cs_word: u16,
    ad_pool: u16,
    inindex: u16,
    ca_word: u16,
    halfarg: u16,
    dca_lo: u16,
    dca_hi: u16,
) -> ScalloopOut {
    let cs_cell_idx = 0o1750;
    // Engine folds pending into the IR WORD then masks: AD word 0o064735
    // -> k = (0o64735 + C(0o1743)) & 0o7777 = 0o4735 + IDX (pool ROM).
    let ad_cell_idx = s15_idx(0o04735, inindex) & 0o7777;
    let ca_cell_idx = s15_idx(0o04735, inindex) & 0o7777;
    // Engine ad(): res = A16 + read_s16(k); +1 on carry-out; mask 16.
    // Engine cs(): A := !read_s16(k) full 16-bit.
    let sum = (!sign_extend(cs_word)) as u32 + sign_extend(ad_pool) as u32;
    let a2 = if sum & 0xFFFF0000 != 0 {
        (sum + 1) as u16
    } else {
        sum as u16
    };
    if bzmf_raw(a2) {
        ScalloopOut {
            taken: true,
            cs_cell_idx,
            ad_cell_idx,
            ca_cell_idx,
            halfarg_st: halfarg,
            a: a2,
            l: 0,
            z: 0o3466,
            steps: 5,
        }
    } else {
        // Engine-faithful fall leg.
        let a3 = rd15(ca_word); // CAF: A := se(word)
        let halfarg_st = wr15(a3); // XCH out: write_s16 = oc(A) & 0o77777
        let l1 = dca_hi; // DCA: L := read_s16 RAW (DV masks to 15 bits)
        let a5 = rd15(dca_lo); // DCA raw write; DV oc(&0x7FFF) == se path
        let (a6, l6) = dv_pair(a5, l1, halfarg_st);
        ScalloopOut {
            taken: false,
            cs_cell_idx,
            ad_cell_idx,
            ca_cell_idx,
            halfarg_st,
            a: a6,
            l: l6,
            z: 0o3506,
            steps: 12,
        }
    }
}

/// Output of [`rufsetup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RufsetupOut {
    pub rotst: u16,
    pub numbert_st: u16,
    pub firefct_st: u16,
    /// A after the final TS (CAF-operand images: clamp unarmable,
    /// bit15==bit14 on every leg).
    pub a: u16,
}

/// `RUFSETUP` @b17:0o3745 (TJET_LAW): `CS ROTSENSE(0o1737) / TS ROTSENSE /
/// CAF FOUR(0o4751) / TS NUMBERT(0o1742) / CAF NEGMAX(0o4735) / TS
/// FIREFCT(0o1740) / TC Q`. TC parks Q := own+1 = 0o3754 and raw-lands the
/// Q register cell: Z := 2. CS/CAF-fed TS legs are structurally unarmable.
/// `+2` is an internal re-entry label (words 3.. run standalone elsewhere).
/// COMANCHE-ABSENT. 7 steps.
#[must_use]
pub fn rufsetup(rot: u16, four: u16, negmax: u16) -> RufsetupOut {
    let a1 = cs_cell(rot);
    let rotst = ts15(a1);
    let a2 = ca_cell(four);
    let numbert_st = ts15(a2);
    let a3 = ca_cell(negmax);
    let firefct_st = ts15(a3);
    RufsetupOut { rotst, numbert_st, firefct_st, a: a3 }
}

/// Output of [`getcomp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetcompOut {
    /// CAF operand cell after the MIXBR fold (`s15_idx(0o032514, C(0o140))`).
    pub caf_cell: u16,
    /// CA operand cell after the `INDEX A` fold (`C(A) & 0o7777`, folded
    /// word must keep class 3 — raw-`A` folds past 0o10000 re-decode and
    /// are OUT of the asserted vector space, #19/#20 class).
    pub ca_fold_cell: u16,
    /// A at the TC: `a2 & rd15(HI5)`.
    pub a: u16,
}

/// `GETCOMP` @b41(super):0o2517 (PINBALL_GAME__BUTTONS_AND_LIGHTS):
/// `INDEX MIXBR(0o140) / CAF COMPICK-1(0o2514) / INDEX A / CA 0 / MASK
/// HI5(0o1350) / TC Q`. Two INDEX folds: the CAF word folds to a window
/// ROM cell; `INDEX A` folds the RAW A register (CAF result) into `CA 0`.
/// TC Q parks Q := own+1 = 0o2525 and raw-lands Z := 2. COMANCHE
/// SHARED-VERBATIM. 6 steps.
#[must_use]
pub fn getcomp(mixbr: u16, compick: u16, ca_fold_word: u16, hi5: u16) -> GetcompOut {
    let caf_cell = s15_idx(0o032514, mixbr) & 0o7777;
    let a1 = ca_cell(compick);
    let ca_fold_cell = s15_idx(0o030000, a1) & 0o7777;
    let a2 = ca_cell(ca_fold_word);
    // Engine mask(): n = oc(A) & (val & 0x7FFF); A := sign_extend(n).
    let n = (a2 & 0o77777) & (hi5 & 0o77777);
    let a3 = rd15(n);
    GetcompOut { caf_cell, ca_fold_cell, a: a3 }
}

/// Output of [`goodneg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoodnegOut {
    pub taken: bool,
    pub a: u16,
    /// L after `EXT DV` (fall leg); 0 = untouched marker on the taken leg.
    pub l: u16,
    /// Q: taken leg untouched (caller passes seed back), fall leg the TC
    /// park value own+1 = 0o3033.
    pub q: Option<u16>,
    pub z: u16,
    pub steps: u8,
}

/// `GOODNEG` @b20:0o3024 (AOSTASK_AND_AOSJOB): `AD SCRATCHY(0o161) /
/// EXTEND / BZMF MAKEMAX(0o3033) / CA SCRATCHX(0o160) / EXTEND / DV
/// SCRATCHZ(0o162) / TC Q`. Taken: 3 steps, Z := 0o3033 raw, Q untouched.
/// Fall: 7 steps, TC Q parks Q := 0o3033, Z := 2. COMANCHE-ABSENT.
#[must_use]
pub fn goodneg(a_in: u16, l_in: u16, scratchy: u16, scratchx: u16, scratchz: u16) -> GoodnegOut {
    let a1 = ad_cell(a_in, scratchy);
    if bzmf_raw(a1) {
        GoodnegOut { taken: true, a: a1, l: l_in, q: None, z: 0o3033, steps: 3 }
    } else {
        let a2 = ca_cell(scratchx);
        let (a3, l3) = dv_pair(a2, l_in, scratchz);
        GoodnegOut { taken: false, a: a3, l: l3, q: Some(0o3033), z: 2, steps: 7 }
    }
}

/// Output of [`zeroplus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroplusOut {
    pub taken: bool,
    /// C(0o161) SCRATCHY store: `wr15(a_in)` (the XCH swap-out).
    pub scratchy_st: u16,
    /// A at the landing: `rd15(scratchy)` (taken) or `!a` (fall, CS A on
    /// the RAW register). Both legs land Z := 0o3024 (GOODNEG head).
    pub a: u16,
    pub steps: u8,
}

/// `ZEROPLUS` @b20:0o3020 (AOSTASK_AND_AOSJOB): `XCH SCRATCHY(0o161) /
/// EXTEND / BZMF GOODNEG(0o3024) / CS A`. Taken: 3 steps; fall: 4 steps
/// and lands the same 0o3024 (GOODNEG is the next section head). Q
/// untouched. COMANCHE-ABSENT.
#[must_use]
pub fn zeroplus(a_in: u16, scratchy: u16) -> ZeroplusOut {
    let (a1, st) = xch_cell(a_in, scratchy);
    if bzmf_raw(a1) {
        ZeroplusOut { taken: true, scratchy_st: st, a: a1, steps: 3 }
    } else {
        ZeroplusOut { taken: false, scratchy_st: st, a: cs_raw(a1), steps: 4 }
    }
}

/// Output of [`chklist`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChklistOut {
    pub taken: bool,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `CHKLIST` @b5:0o3537 (DOWN-TELEMETRY_PROGRAM): `CA CTLIST(0o334) /
/// EXTEND / BZMF NEWLIST(0o3543) / TCF NEXTINCL(0o3550)`. Taken: 3 steps,
/// Z := 0o3543; fall: 4 steps, Z := 0o3550 (TCF raw land, Q untouched).
/// COMANCHE SHARED-VERBATIM.
#[must_use]
pub fn chklist(ctlist: u16) -> ChklistOut {
    let a = ca_cell(ctlist);
    if bzmf_raw(a) {
        ChklistOut { taken: true, a, z: 0o3543, steps: 3 }
    } else {
        ChklistOut { taken: false, a, z: 0o3550, steps: 4 }
    }
}

/// Output of [`setctr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetctrOut {
    /// Folded CA cell `s15_idx(0o033714, C(0o505)) & 0o7777`.
    pub ca_cell_idx: u16,
    /// Folded TS store cell `s15_idx(0o055767, C(0o505)) & 0o7777`.
    pub ts_cell_idx: u16,
    pub a: u16,
}

/// `SETCTR` @b21:0o3672 (SPS_BACK-UP_RCS_CONTROL): `INDEX AXISCTR(0o505) /
/// CA UTIME(0o3714) / INDEX AXISCTR / TS UJETCTR(0o1767)`. Both k-fields
/// fold C(0o505) via `s15_idx`; the CA image is bit15==bit14 so the TS
/// clamp is unarmable. Falls through to 0o3676 (CAF ZERO head). 4 steps.
/// COMANCHE-ABSENT.
#[must_use]
pub fn setctr(axisctr: u16, utime: u16) -> SetctrOut {
    // Both INDEX words carry k-field 0o1505 (bits 10-0), NOT the symtab
    // label AXISCTR@0o505 — engine folds C(0o1505) into CA 0o3714 and TS
    // 0o1767 (RAM op, 11-bit k after the ind bit).
    let ca_cell_idx = s15_idx(0o033714, axisctr) & 0o7777;
    let ts_cell_idx = s15_idx(0o01767, axisctr) & 0o3777;
    let a = ca_cell(utime);
    SetctrOut { ca_cell_idx, ts_cell_idx, a }
}


// ===================== sw-59 real-logic batch 28 (sweep59) =====================

/// Output of [`gcomp1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gcomp1Out {
    /// C(BUF) after `TS BUF` (cell 0o130, 11-bit RAM k of 0o54130).
    pub buf_st: u16,
    /// Folded CA cell `(0o1472 + C(BUF)) & 0o7777`.
    pub ca_fold: u16,
    /// C(fold cell) after `LXCH` (oc store port).
    pub g_st: u16,
    pub a: u16,
    pub l: u16,
    pub z: u16,
    pub steps: u8,
}

/// `GCOMP1` @b6:0o3546 (IMU_COMPENSATION_PACKAGE): `CAF FOUR(0o4751) /
/// TS BUF(0o130) / INDEX BUF / CA (0o1472+IDX) / EXTEND / MP BIT8(0o4744) /
/// INDEX BUF / LXCH (0o1472+IDX) / CCS BUF / AD NEG1(0o7752) / TCF 0o3547`.
/// The CAF-fed A is se-shaped so the TS clamp is unarmable; BUF then holds
/// `wr15(se(C(0o4751)))` and the CCS arm is engine-fixed positive (pool ROM)
/// — the -0/negative arms fold onto the next-section word (re-decode class)
/// and stay unported. 11 steps, Z := 0o3547 (self-loop head), Q untouched.
/// COMANCHE SHARED-VERBATIM.
#[must_use]
pub fn gcomp1(four_pool: u16, g_fold: u16, bit8_pool: u16, neg1_pool: u16) -> Gcomp1Out {
    let a = ca_cell(four_pool); // CAF FOUR: A := se(word)
    let buf_st = wr15(a); // TS BUF (clamp unarmable on se-shaped A)
    let idx = buf_st; // INDEX BUF reads the RAW just-stored word
    let ca_fold = s15_idx(0o031472, idx) & 0o7777;
    let lxch_ram = s15_idx(0o023472, idx) & 0o1777;
    assert_eq!(ca_fold, lxch_ram, "GCOMP1 fold aliases engine cell");
    let a = ca_cell(g_fold); // CA (0o1472 + IDX)
    let (a, l_low) = mp_pair(a, bit8_pool); // EXT MP single-word k 0o4744
    // Word 0o023472 decodes as QXCH in ragc (engine decode is truth over
    // the PAL LXCH text): swap of cell k with the L register — cell :=
    // oc(se(L)), L := se(C(k)) — A (MP upper) untouched.
    let g_st = wr15(rd15(l_low));
    let l = wr15(rd15(g_fold));
    // CCS BUF reads se(C(BUF)); pool FOUR keeps it positive: A := a - 1.
    let (a, skip) = ccs4(rd15(buf_st));
    assert!(skip < 2, "GCOMP1 CCS arm leaves the class-stable legs");
    let a = s16a(a, rd15(neg1_pool)); // AD NEG1 (12-bit k 0o7752, end-around)
    Gcomp1Out { buf_st, ca_fold, g_st, a, l, z: 0o3547, steps: 11 - skip }
}

/// Output of [`r29lokon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R29lokonOut {
    pub radmodes_st: u16,
    pub io12_st: u16,
    pub flagwrd3_st: u16,
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `R29LOKON` @b32:0o2754 (P20-P25): `CS DESIGBIT(0o4742) / MASK
/// RADMODES(0o110) / TS RADMODES / CS BIT2(0o4752) / EXTEND / WAND
/// CHAN12 / CA READRBIT(0o4743) / ADS FLAGWRD3(0o77) / CCS PIPCTR(0o1055) /
/// [CS SUPER110(0o4776)] / AD 1SEC(0o4777) / TC WAITLIST(0o5203)`.
/// WAND CH12 is the full io form (`n = oc(A) & (io & 0x7FFF)`); the TS clamp
/// is unarmable (se-shaped A). CCS positive/zero legs: 12/11 steps. The
/// negative and -0 arms skip past the TC into the next section (2CADR data)
/// and stay unported. TC parks Q := 0o2767, Z := 0o5203 raw.
/// COMANCHE-ABSENT.
#[must_use]
pub fn r29lokon(
    desigbit: u16,
    radmodes: u16,
    bit2: u16,
    io12: u16,
    readrbit: u16,
    flagwrd3: u16,
    pipctr: u16,
    super110: u16,
    onesec: u16,
) -> R29lokonOut {
    let a = cs_cell(desigbit);
    let a = mask15e(a, radmodes); // MASK RADMODES (engine form)
    let radmodes_st = wr15(a); // TS RADMODES (unarmable)
    let a = cs_cell(bit2);
    let (a, io12_st) = wand_full15(a, io12); // EXT WAND CHAN12
    let a = ca_cell(readrbit);
    let a = s16a(a, rd15(flagwrd3)); // ADS FLAGWRD3 (single cell, 11-bit k)
    let flagwrd3_st = wr15(a);
    let (mut a, skip) = ccs4(rd15(pipctr));
    assert!(skip < 2, "R29LOKON CCS arm leaves the class-stable legs");
    if skip == 0 {
        a = cs_cell(super110);
    }
    if skip < 2 {
        a = s16a(a, rd15(onesec)); // AD 1SEC (pool k 0o4777)
    }
    R29lokonOut {
        radmodes_st,
        io12_st,
        flagwrd3_st,
        a,
        z: 0o5203,
        q: 0o2770,
        steps: 12 - skip,
    }
}

/// Output of [`disprset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisprsetOut {
    pub taken: bool,
    pub io12_st: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DISPRSET` @b21:0o3052 (LANDING_ANALOG_DISPLAYS): `CS FLAGWRD0(0o74) /
/// MASK R10FLBIT(0o4752) / EXTEND / BZF ABORTON(0o3066) / CAF BIT8(0o4744) /
/// MASK IMODES33(0o1300) / CCS A / [CAF BIT2(0o4752)] / [AD BIT8] / COM /
/// EXTEND / WAND CHAN12`. The MASK subset keeps CCS A in the positive/zero
/// arms (negative structurally dead: A bits ⊆ BIT8). `COM` word 0o040000 is
/// `CS A`: ragc complements the RAW 16-bit A. Fall Z := 0o3066 (own+1 lands
/// exactly on the ABORTON head; NEVER run). 4 steps taken; 12/11 fall.
/// COMANCHE-ABSENT.
#[must_use]
pub fn disprset(
    flagwrd0: u16,
    r10flbit: u16,
    bit8: u16,
    imodes33: u16,
    bit2: u16,
    io12: u16,
) -> DisprsetOut {
    let a = cs_cell(flagwrd0);
    let a = mask15e(a, r10flbit); // MASK R10FLBIT (engine form)
    if ext_bzf(a) {
        return DisprsetOut { taken: true, io12_st: io12, a, z: 0o3066, steps: 4 };
    }
    let a = ca_cell(bit8);
    let a = mask15e(a, imodes33); // MASK IMODES33 (engine form)
    let (mut a, skip) = ccs4(a);
    assert!(skip < 2, "DISPRSET CCS A arm beyond the BIT8 subset");
    match skip {
        0 => a = ca_cell(bit2),
        _ => a = 0, // zero arm: CAF BIT2 skipped, A := 0
    }
    let a = s16a(a, rd15(bit8)); // AD BIT8
    let a = !a & 0xFFFF; // COM == CS A: raw 16-bit complement
    let (a, io12_st) = wand_full15(a, io12);
    DisprsetOut { taken: false, io12_st, a, z: 0o3066, steps: 12 - skip }
}

/// Output of [`r77check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R77checkOut {
    pub taken_q: bool,
    pub l_st: u16,
    pub radmodes_st: u16,
    pub a: u16,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `R77CHECK` @b25:0o3365 (P20-P25): `CS FLAGWRD5(0o101) / MASK
/// R77FLBIT(0o4741) / CCS A / TC Q / CS BITS5,8(0o3402, window ROM) / MASK
/// RADMODES(0o110) / TS L / CA BITS5,8 / EXTEND / RAND CHAN33 / AD L(0o1) /
/// TS RADMODES / TC RGOODEND-2(0o3556)`. CCS positive arms `TC Q` (ragc: Z
/// := raw 2, Q parks 0o3371); zero skips it. CHAN33 reads hardwired
/// 0o77777 and `RAND` ANDs into A. TS clamp unarmable (MASK-shaped, then
/// BITS5,8 + L sums stay < 0o1000 for all seeds — L comes from the just
/// stored TS L). 4 steps TC-Q leg, 11 steps continue. COMANCHE-ABSENT.
#[must_use]
pub fn r77check(
    flagwrd5: u16,
    r77flbit: u16,
    bits58: u16,
    radmodes: u16,
    l_seed: u16,
    io33: u16,
) -> R77checkOut {
    let a = cs_cell(flagwrd5);
    let a = mask15e(a, r77flbit);
    let (a, skip) = ccs4(a);
    assert!(skip < 2, "R77CHECK CCS A arms beyond the R77FLBIT subset");
    if skip == 0 {
        // TC Q: Z := data bits 2, Q parks own+1 = 0o3371; L/RADMODES dead.
        return R77checkOut {
            taken_q: true,
            l_st: l_seed,
            radmodes_st: radmodes,
            a,
            z: 2,
            q: 0o3371,
            steps: 4,
        };
    }
    let a = cs_cell(bits58); // ~se(C(BITS5,8)) raw16
    let a = mask15e(a, radmodes);
    // TS L on raw A: mask result <= 0x7FFF, so the 0x4000 clamp leg fires
    // exactly when bit 14 survives; the clamp then EATS the CA BITS5,8 word.
    let (mut a, l_st, clamp) = ts_cell(a);
    if !clamp {
        a = ca_cell(bits58);
    }
    // EXTEND (1-step identity) then RAND CHAN33: engine rand non-2 arm:
    // A := A & 0x7FFF & (io & 0x7FFF), raw write.
    a = a & 0x7FFF & (io33 & 0x7FFF);
    a = s16a(a, rd15(l_st)); // AD L: k 0o0001, read_s16(L) = se(C(L))
    // TS RADMODES: the 0x4000/0x8000 clamp leg would eat the root-final TC
    // (Z stays own+1 = 0o3402, Q untouched); modeled, vectors restrict it.
    let (a, radmodes_st, clamp2) = ts_cell(a);
    R77checkOut {
        taken_q: false,
        l_st,
        radmodes_st,
        a,
        z: if clamp2 { 0o3402 } else { 0o3556 },
        q: if clamp2 { 0 } else { 0o3402 },
        steps: 12 - u8::from(clamp) - u8::from(clamp2),
    }
}



/// Output of [`r10r11`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R10R11Out {
    pub a: u16,
    /// C(0o1714) after `TS PIPCTR1` (None when the leg never reaches it).
    pub pipctr1_st: Option<u16>,
    pub z: u16,
    pub q: u16,
    pub steps: u8,
}

/// `R10,R11` @b21:0o2006 (P70-P71): `CS FLAGWRD7(0o103) / MASK
/// AVEGFBIT(0o4747) / CCS A / TCF TASKOVER(0o5261) / CCS PIPCTR(0o1055) /
/// TCF +2(0o2015) / TCF LRHTASK(0o2125) / +2: TS PIPCTR1(k_ram 0o1714) /
/// CAF OCT31(0o6010) / TC TWIDDLE(0o5173)`. CCS A positive -> TCF TASKOVER
/// (4 steps, Q untouched); zero -> A := 0 into the PIPCTR fan: positive TCF
/// +2 -> TS/CAF/TC (8 steps, Z 0o5173, Q parks 0o2020); zero TCF LRHTASK
/// (5 steps, Z 0o2125); negative skips two TCFs and runs TS (7 steps);
/// -0 skips three and starts at CAF (6 steps) — all legs land inside the
/// root or on terminal TCF/TC raw lands. TS clamp unarmable: both CCS arms
/// leave A <= 0x3FFE. COMANCHE-ABSENT.
#[must_use]
pub fn r10r11(flagwrd7: u16, avegfbit: u16, pipctr: u16, oct31: u16) -> R10R11Out {
    let a = cs_cell(flagwrd7);
    let a = mask15e(a, avegfbit); // MASK AVEGFBIT (engine form)
    let (a, skip) = ccs4(a);
    assert!(skip < 2, "R10,R11 CCS A arms beyond the AVEGFBIT subset");
    if skip == 0 {
        return R10R11Out { a, pipctr1_st: None, z: 0o5261, q: 0, steps: 4 };
    }
    let (p, skip2) = ccs4(rd15(pipctr));
    match skip2 {
        0 => R10R11Out { a: ca_cell(oct31), pipctr1_st: Some(wr15(p)), z: 0o5173, q: 0o2020, steps: 8 },
        1 => R10R11Out { a: p, pipctr1_st: None, z: 0o2125, q: 0, steps: 5 },
        2 => R10R11Out { a: ca_cell(oct31), pipctr1_st: Some(wr15(p)), z: 0o5173, q: 0o2020, steps: 7 },
        _ => R10R11Out { a: ca_cell(oct31), pipctr1_st: None, z: 0o5173, q: 0o2020, steps: 6 },
    }
}

/// Output of [`inderase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InderaseOut {
    /// Cell 3 (EBANK) read-back after `TS EBANK` (ebank nibble, bits 8..10).
    pub eb_st: u16,
    pub a: u16,
    /// C(ADDRWD=0o116) after `ADS` (oc store port).
    pub addrwd_st: u16,
}

/// `INDERASE` @b3:0o2211 (INTERPRETER): `CAF OCT1400(0o5007) / XCH
/// ADDRWD(0o116) / TS EBANK(0o3) / MASK LOW8(0o4357) / ADS ADDRWD(0o116)`,
/// falls through to 0o2216 (head pinned, NEVER run). 5 steps, no branches.
/// The ADS reads the cell AFTER the XCH wrote `oc(se(OCT1400))`, so the
/// ADDRWD seed is only live through the XCH A-side. `TS EBANK` moves the
/// EB window via bits 8..10 but no operand of this root sits in
/// 0o1400..0o1577, so only the cell-3 read-back shows it.
/// COMANCHE SHARED-VERBATIM.
#[must_use]
pub fn inderase(oct1400: u16, addrwd0: u16, low8: u16) -> InderaseOut {
    let a = ca_cell(oct1400); // A := se(0o1400)
    let x_st = wr15(a); // XCH: cell 0o116 := oc(A)
    let a = rd15(addrwd0); // A := se(C(0o116) pre-swap)
    let eb_st = ts_eb(a); // TS EBANK (unarmable, se-shaped A)
    let a = mask15e(a, low8); // MASK LOW8 (engine form)
    let a = s16a(a, rd15(x_st)); // ADS reads the just-swapped cell
    let addrwd_st = wr15(a);
    InderaseOut { eb_st, a, addrwd_st }
}

/// Output of [`p70now`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct P70nowOut {
    pub taken: bool,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `P70NOW?` @b21:0o2056 (P70-P71): `CS MODREG(0o1010) / AD
/// 1DEC70(0o2103, window ROM) / EXTEND / BZF LANDISP(0o2145) / CA L /
/// MASK BIT1(0o4753) / CCS A / TCF P70A(0o2070) / TCF LANDISP(0o2145)`.
/// EXT-BZF takes on raw A 0 / 0xFFFF (4 steps, no park). Fall: the BIT1
/// MASK subset keeps CCS A positive/zero — positive (A=1) TCF P70A, zero
/// skips onto TCF LANDISP (ragc TCF unconditional), 9 steps, Q untouched.
/// Negative/-0 arms skip past both TCFs onto the COUNT* data word (next
/// section) — structurally unreachable for MASK-subset A, documented.
/// COMANCHE-ABSENT.
#[must_use]
pub fn p70now(modreg: u16, onedec70: u16, l_seed: u16, bit1: u16) -> P70nowOut {
    let a = cs_cell(modreg);
    let a = s16a(a, rd15(onedec70)); // AD window cell (end-around)
    if ext_bzf(a) {
        return P70nowOut { taken: true, a, z: 0o2145, steps: 4 };
    }
    let a = rd15(l_seed); // CA L: A := se(read cell 1)
    let a = mask15e(a, bit1); // MASK BIT1 (engine form)
    let (a, skip) = ccs4(a);
    assert!(skip < 2, "P70NOW? CCS A arm beyond the BIT1 subset");
    P70nowOut {
        taken: false,
        a,
        z: if skip == 0 { 0o2070 } else { 0o2145 },
        steps: 8,
    }
}

/// Engine `MASK` form (ragc `logic.rs`, non-register arm): read_s15 on
/// both sides, RAW write back: `A := A & 0x7FFF & (C(cell) & 0x7FFF)` —
/// no overflow correction, no sign extension (unlike `mask15`).
#[must_use]
pub fn mask15e(a: u16, cell: u16) -> u16 {
    rd15(rd15(a) & (cell & 0x7FFF))
}

// --- sw-60 real-logic tier batch 29 (sweep60) ------------------------------

/// Output of [`prioch2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrioCh2Out {
    pub st164: u16,
    pub st130: u16,
    pub st167: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `PRIOCH2` @b1:0o3073 (EXECUTIVE.agc): `TS 0o164 / CAF ZERO(0o4755) /
/// TS BUF(0o130) / CAF 0o5004(LOW9, fixed-ROM read) / MASK PRIORITY(0o167)
/// / AD NEWPRIO(0o63) / TS PRIORITY(0o167) / COM(0o40000 = ones-complement
/// of raw A, ragc-executed) / TCF 0o3010`. TCF lands raw, NO Q park (TCF
/// never parks; engine-probed Q stays 0). An armed TS at 0o164 skips the
/// CAF (clamp 0xFFFE/1 then flows on); armed TS at 0o167 skips only the COM
/// word — the TCF still runs (sw-27). 9 steps. COMANCHE-ABSENT (c055 diff).
#[must_use]
pub fn prioch2(a_seed: u16, low9: u16, prio: u16, newprio: u16) -> PrioCh2Out {
    let (a1, st164, arm1) = ts_cell(a_seed);
    let a2 = if arm1 { a1 } else { ca_cell(0) }; // CAF ZERO (pool 0)
    let (a2, st130, _arm2) = ts_cell(a2); // ZERO-shaped A: unarmable
    let a3 = ca_cell(low9); // CAF 0o5004 live word
    let a4 = mask15e(a3, prio);
    let a5 = s16a(a4, rd15(newprio)); // AD end-around
    let (a6, st167, arm3) = ts_cell(a5);
    let a = if arm3 { a6 } else { !a6 }; // COM unless the clamp skipped it
    PrioCh2Out {
        st164,
        st130,
        st167,
        a,
        z: 0o3010,
        steps: 9,
    }
}

/// Output of [`end29dod`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End29DodOut {
    pub st76: u16,
    pub a: u16,
    pub z: u16,
    pub steps: u8,
}

/// `END29DOD` @b32:0o2772 (P20-P25.agc): `CS 0o740(FLAGWRD2) / MASK
/// 0o76(FLAGWRD2 word operand, k=0o076 not 0o140) / TS 0o76 / TCF
/// 0o5155(ENDOFJOB head, fixed bank-3 cell, pinned NEVER run)`. The
/// MASK output is se-shaped so the TS clamp is structurally unarmable
/// (engine-probed). TCF: raw land, no Q park. 4 steps. COMANCHE-ABSENT.
#[must_use]
pub fn end29dod(w740: u16, w76: u16) -> End29DodOut {
    let a = cs_cell(w740); // !rd15(C(0o740))
    let a = mask15e(a, w76);
    let (a, st76, arm) = ts_cell(a);
    assert!(!arm, "END29DOD TS clamp unreachable (se-shaped MASK output)");
    End29DodOut {
        st76,
        a,
        z: 0o5155,
        steps: 4,
    }
}

/// Output of [`contdes2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContDes2Out {
    pub st110: u16,
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `CONTDES2` @b26:0o3576 (P20-P25.agc): `CS 0o735(CDESBIT pool ROM
/// 0o40000) / MASK RADMODES(0o110) / AD 0o735 (same pool cell — no store
/// between) / TS RADMODES / TC 0o6042(bank-3 fixed cell, pinned)`. MASK A
/// <= 0x3FFF (CS-fed) plus 0xC000 leaves the clamp bands: unarmable.
/// `TC` parks Q 0o3603, Z raw 0o6042. 5 steps. COMANCHE-ABSENT.
#[must_use]
pub fn contdes2(cdesbit: u16, radmodes: u16) -> ContDes2Out {
    let a = cs_cell(cdesbit); // !rd15(C(0o4735))
    let a = mask15e(a, radmodes);
    let a = s16a(a, rd15(cdesbit)); // AD reads the same pool cell (seed live)
    let (a, st110, arm) = ts_cell(a);
    assert!(!arm, "CONTDES2 TS clamp bands unreachable");
    ContDes2Out {
        st110,
        a,
        q: 0o3603,
        z: 0o6042,
        steps: 5,
    }
}

/// Output of [`someerrr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SomeErrrOut {
    pub eb_st: u16,
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SOMEERRR` @b37:0o3040 (IMU_PERFORMANCE_TESTS_4.agc): `CA 0o5014
/// (fixed-ROM 0o2400) / TS EBANK(0o3 re-encode = wr15(A)&0o3400) / CAF
/// ONE(0o4753) / TS 0o5576 (OVFLOWCK lands in the ROM-region cell — ragc
/// drops the store, invisible) / TC 0o5567(ALARM head, pinned)`. TC parks
/// Q 0o3045. 5 steps. The only live sink is the EB cell read-back.
/// COMANCHE-ABSENT.
#[must_use]
pub fn someerrr(rom5014: u16, one4753: u16) -> SomeErrrOut {
    let a1 = ca_cell(rom5014);
    let eb_st = ts_eb(a1);
    let a = ca_cell(one4753);
    SomeErrrOut {
        eb_st,
        a,
        q: 0o3045,
        z: 0o5567,
        steps: 5,
    }
}

/// Output of [`nvsubcom`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvSubComOut {
    pub bb_st: u16,
    pub eb_st: u16,
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `NVSUBCOM` @b2:0o4170 fixed (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc):
/// `CAF PINSUPBT(0o4201 = BBCON word 0o62101) / XCH BBANK(0o6: A := live
/// cell-6 read; store drives the bank ports — EB cell 3 := (v&7)<<8, cell 6
/// re-encode (v & 0x7C00)|(v&7)) / EXTEND / WOR SUPERBNK(ch7 special: A :=
/// A_raw | (io & 0x7FFF); channel re-encode opaque, engine-read only) / TS
/// 0o5037 (ROM region, store dropped) / CAF 0o4201 / EXTEND / WOR ch7 /
/// TC 0o2000`. `TC` parks Q 0o4201, Z raw 0o2000. 9 steps. COMANCHE-ABSENT.
#[must_use]
pub fn nvsubcom(pinsupbt: u16, bb0: u16, io7: u16) -> NvSubComOut {
    let _a1 = ca_cell(pinsupbt);
    let ebank = pinsupbt & 7;
    let bb_st = (pinsupbt & 0x7C00) | ebank;
    let eb_st = (ebank & 7) << 8;
    let a2 = bb0; // XCH: A := live cell-6 read
    let _a3 = a2 | (io7 & 0x7FFF); // EXT WOR ch7 (raw-or into A)
    let a = ca_cell(pinsupbt) | (io7 & 0x7FFF); // CAF + EXT WOR ch7 again
    NvSubComOut {
        bb_st,
        eb_st,
        a,
        q: 0o4201,
        z: 0o2000,
        steps: 9,
    }
}

/// Output of [`dvoovsub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DvoovsubOut {
    pub st161: u16,
    pub st160: u16,
    pub st162: u16,
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DVOVSUB` @b20:0o3002 (AOSTASK_AND_AOSJOB.agc): `TS SCRATCHX(0o161) /
/// TS SCRATCHY(0o160) / INDEX Q / CA 0 (fold (0o30000+Q)&0o7777 = Q) /
/// INCR Q / INDEX A / CA 0 (fold (0o30000+C(A))&0o7777 = A-word cell) /
/// EXTEND / BZF MAXPLUS(0o3041, pinned) / TS SCRATCHZ(0o162) / CCS
/// 0 (k=0: ragc reads cell 0 via get_kaddr_ram, NOT the A register) / AD
/// ONE(0o4753) / TCF 0o3020 (ZEROPLUS head = XCH SCRATCHX, pinned)`.
/// Harness keeps C(0)=0 (era RAM untouched): CCS zero-arm -> A=0,
/// AD ONE -> 1, TCF, 13 steps on every fall leg; the -0/0 div2 arms go BZF
/// taken (9 steps). CCS negative arm documented, unvectorized.
/// Harness vectors keep the TS clamps unarmed (asserted). COMANCHE-ABSENT.
#[must_use]
pub fn dvoovsub(a_seed: u16, q_seed: u16, div1: u16, div2: u16, sz_seed: u16, one4753: u16) -> DvoovsubOut {
    let (a1, st161, arm1) = ts_cell(a_seed);
    assert!(!arm1, "DVOVSUB harness seeds keep TS SCRATCHX unarmed");
    let (a1, st160, arm2) = ts_cell(a1);
    assert!(!arm2, "DVOVSUB harness seeds keep TS SCRATCHY unarmed");
    let k1 = (0o30000 + q_seed) & 0o7777;
    assert_eq!(k1, q_seed & 0o7777, "DVOVSUB INDEX-Q fold slot");
    let a2 = rd15(div1); // CA (Q)
    let q = q_seed + 1; // INCR Q
    let a3 = rd15(div2); // CA (A) — fold cell = C(A) word slot
    if a3 == 0 || a3 == 0xFFFF {
        return DvoovsubOut {
            st161,
            st160,
            st162: sz_seed, // TS SCRATCHZ never runs
            a: a3,
            q,
            z: 0o3041,
            steps: 9,
        };
    }
    let st162 = wr15(a3); // TS SCRATCHZ
    // ragc CCS A (word 0o10000: k=0 and REG_A = cell 0 — the operand IS A;
    // engine-probed). PC register during CCS = AD cell (0o3015), so cf.rs
    // arms read: positive -> PC=pc (AD runs, +1 cancels the -1, 13 steps,
    // TCF -> Z=0o3020); 0o100000..=0o177776 -> PC=pc+2 (skips AD AND TCF,
    // A := (A^0xFFFF)-1, 11 steps, Z parks 0o3017 = next ROM word, pinned
    // NEVER run).
    if a3 & 0x8000 != 0 {
        // negative leg (fall from BZF: a3 != 0xFFFF by construction)
        DvoovsubOut {
            st161,
            st160,
            st162,
            a: ((a3 ^ 0xFFFF) - 1) & 0xFFFF,
            q,
            z: 0o3017,
            steps: 11,
        }
    } else {
        let _ = one4753; // AD ONE +1 exactly cancels CCS -1 (A' = a3)
        DvoovsubOut {
            st161,
            st160,
            st162,
            a: a3,
            q,
            z: 0o3020,
            steps: 13,
        }
    }
}

// --- sw-61 real-logic batch 30 (sweep61_differential.rs) --------------------

/// ragc `utils::s15_add`: 15-bit ones-complement add used by the INDEX
/// instruction-data fold (`res += 1` when bit 15 set, then drop to 15 bits).
#[must_use]
pub fn fold_idx(ir: u16, idx: u16) -> u16 {
    let mut res = ir as u32 + idx as u32;
    if res & 0o100000 == 0o100000 {
        res += 1;
    }
    (res & 0o77777) as u16
}

/// Output of [`norm2`] / [`bufnorm`] (identical bodies).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Norm2Out {
    /// C(DVNORMCT 0o137) after AUG.
    pub dvn: u16,
    /// C(BUF 0o130) after the DAS pair store.
    pub buf0: u16,
    /// C(BUF+1 0o131) after the DAS pair store.
    pub buf1: u16,
    /// A: DAS overflow token (never a plain sum).
    pub a: u16,
    /// L: DAS zeroes it.
    pub l: u16,
    pub z: u16,
    pub steps: u8,
}

fn norm2_core(dvn: u16, buf0: u16, buf1: u16) -> Norm2Core {
    // AUG DVNORMCT: read_s15 raw-masked, +/-1, write_s15 raw (no oc port —
    // observed -0-shaped word 0o77776 decrements in place). 0o37777 would
    // fire the timer rupture (ragc aug timer_incr_rupt): never seeded.
    assert!(dvn & 0x7FFF != 0o37777, "AUG timer-rupture seed banned");
    let v = dvn & 0x7FFF;
    let dvn_new = if v & 0o40000 != 0 { v - 1 } else { v + 1 };
    // DCA BUF: k = get_kaddr - 1 = 0o130: A := read_s16(k) raw-16 (se),
    // L := read_s16(k+1) through the oc store port.
    let a1 = rd15(buf0);
    let l1 = wr15(rd15(buf1));
    // DAS BUF: pair (0o130, 0o131) += (A, L); A becomes the overflow token.
    let (a, l, wu, wl) = das_pair(a1, l1, buf0, buf1);
    Norm2Core {
        dvn: dvn_new,
        buf0: wu,
        buf1: wl,
        a,
        l: wr15(l),
    }
}

struct Norm2Core {
    dvn: u16,
    buf0: u16,
    buf1: u16,
    a: u16,
    l: u16,
}

/// `/NORM2` @b0:0o2725 (INTERPRETER.agc): `EXTEND / AUG DVNORMCT / EXTEND /
/// DCA BUF / DAS BUF` — normalize: bump the divisor-shift counter and double
/// the BUF pair in place. Words 0o6 0o24137 0o6 0o30131 0o20131, landing
/// word 0o30130 (`/NORM` head CA BUF) pinned NEVER run. 5 steps (each
/// EXTEND is its own step). COMANCHE-ABSENT.
#[must_use]
pub fn norm2(dvn: u16, buf0: u16, buf1: u16) -> Norm2Out {
    let c = norm2_core(dvn, buf0, buf1);
    Norm2Out {
        dvn: c.dvn,
        buf0: c.buf0,
        buf1: c.buf1,
        a: c.a,
        l: c.l,
        z: 0o2732,
        steps: 5,
    }
}

/// `BUFNORM` @b0:0o2500 (INTERPRETER.agc): word-identical to [`norm2`]
/// (same five ROM words), landing word 0o2505 (`DVNORM` head CA BUF) pinned.
/// COMANCHE-ABSENT.
#[must_use]
pub fn bufnorm(dvn: u16, buf0: u16, buf1: u16) -> Norm2Out {
    let c = norm2_core(dvn, buf0, buf1);
    Norm2Out {
        dvn: c.dvn,
        buf0: c.buf0,
        buf1: c.buf1,
        a: c.a,
        l: c.l,
        z: 0o2505,
        steps: 5,
    }
}

/// Output of [`checkmm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckmmOut {
    pub a: u16,
    pub z: u16,
    pub steps: u8,
    /// True when the EXTEND BZF branch was taken.
    pub taken: bool,
}

/// `CHECKMM` @b2(fixed):0o5321 (PHASE_TABLE_MAINTENANCE.agc): `INDEX Q /
/// CS 0 / AD MODREG / EXTEND / BZF Q+2 / TCF Q+1`. Words 0o50002 0o40000
/// 0o61010 0o6 0o16744 0o16742. The INDEX fold lands the CS on cell C(Q)
/// (k=0 register arm survives the fold as CS A itself), CS is the ragc
/// no-accumulate form A := !rd15(C(k)), AD is raw end-around, and BZF tests
/// RAW A in {0, 0xFFFF} landing on the 12-bit data field 0o6744 (taken,
/// 5 steps) vs the TCF 13-bit data land 0o6742 (fall, 6 steps). Fold class
/// stability requires C(Q) < 0o4000 (larger folds re-decode the CS opcode
/// nibble — #19 class, restricted arm documented). COMANCHE-ABSENT.
#[must_use]
pub fn checkmm(q_raw: u16, a_seed: u16, cs_cell_val: u16, modreg: u16) -> CheckmmOut {
    let k = q_raw & 0o7777;
    assert!(k < 0o4000, "CHECKMM CS-fold class stability (>=0o4000 re-decodes)");
    let a1 = match k {
        0 => !a_seed,  // folded k lands on REG_A: CS A complement of raw A
        2 => !q_raw,   // folded k lands on REG_Q
        _ => cs_cell(cs_cell_val),
    };
    let a = s16a(a1, rd15(modreg));
    let taken = a == 0 || a == 0xFFFF;
    CheckmmOut {
        a,
        z: if taken { 0o6744 } else { 0o6742 },
        steps: if taken { 5 } else { 6 },
        taken,
    }
}

/// Output of [`ej2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ej2Out {
    pub a: u16,
    /// Final Q: the root-final TC parks own+1 over everything QXCH swapped.
    pub q: u16,
    /// L cell after the run (only the armed LXCH leg moves it).
    pub l: u16,
    /// C(BUF+1 0o131): the TS store.
    pub st131: u16,
    /// C(BUF 0o130): QXCH/LXCH destination and the INDEX fold source.
    pub st130: u16,
    pub z: u16,
    pub steps: u8,
}

/// `EJ2` @b1:0o3202 (EXECUTIVE.agc): `TS BUF+1 / EXTEND / QXCH BUF /
/// INDEX BUF / TC 2`. Words 0o54131 0o6 0o22130 0o50130 0o2. Unarmed: the
/// EXTEND-latched 0o22130 runs as QXCH (swaps C(BUF) with Q), INDEX folds
/// the just-swapped C(BUF) into `TC 2` -> Z = 2 + C(BUF)', 5 steps. Armed
/// TS clamp EATS THE EXTEND WORD: 0o22130 then decodes as plain LXCH
/// (swaps C(BUF) with the L cell — ragc `lxch`/`qxch` latch split), 4 steps.
/// The final TC parks Q := 0o3207 (own+1) and raw-lands Z on the folded
/// cell; the landing cell is REG_Q so the parked PC word is the next fetch
/// (never run here). COMANCHE-ABSENT.
#[must_use]
pub fn ej2(a_seed: u16, q_seed: u16, l_raw: u16, buf0: u16) -> Ej2Out {
    let (a, st131, armed) = ts_cell(a_seed);
    let l_view = rd15(l_raw);
    if armed {
        // QXCH word decoded WITHOUT the extend latch = LXCH (L swap).
        let st130 = wr15(l_view);
        let l = wr15(rd15(buf0));
        Ej2Out {
            a,
            q: 0o3207,
            l,
            st131,
            st130,
            z: fold_idx(0o2, st130) & 0o7777,
            steps: 4,
        }
    } else {
        // EXTEND-latched QXCH: C(BUF) <- oc(Q) and Q <- C(BUF); L untouched.
        let st130 = wr15(q_seed);
        Ej2Out {
            a,
            q: 0o3207,
            l: l_raw & 0x7FFF,
            st131,
            st130,
            z: fold_idx(0o2, st130) & 0o7777,
            steps: 5,
        }
    }
}

/// Output of [`gtsfout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GtsfoutOut {
    pub a: u16,
    pub l: u16,
    pub st123: u16,
    pub st124: u16,
    pub z: u16,
    pub steps: u8,
    /// Folded DCA low-cell address (windowed, pinned/NEVER-seeded ROM read).
    pub cell: usize,
}

/// `GTSFOUT` @b42(superbank row 32):0o2141 (PINBALL_NOUN_TABLES.agc):
/// `DXCH SFTEMP1 / EXTEND / INDEX A / DCA SFOUTAB`. Words 0o52124 0o6
/// 0o50000 0o32557. DXCH pair (0o123, 0o124): L <-> C(0o124), A <-> C(0o123)
/// (A raw-exempt, L through the oc port). The just-swapped A becomes the
/// INDEX offset: DCA lands on windowed ROM cells (0o2556+A, 0o2557+A) —
/// harness feeds the LIVE rope words. Fold class stability: A < 0o5221
/// (larger crosses the DCA opcode nibble, #19 class). Section fall lands on
/// SFCOM (0o2145, DXCH SFTEMP1) pinned NEVER run. 4 steps. COMANCHE-ABSENT.
#[must_use]
pub fn gtsfout(a_seed: u16, l_raw: u16, sf0: u16, sf1: u16, w_lo: u16, w_hi: u16) -> GtsfoutOut {
    let a1 = rd15(sf0); // A := read_s16(0o123), raw-16 store into A
    let k = fold_idx(0o32557, a1) & 0o7777;
    assert!(k >= 0o2557 && k - 0o2557 == (a1 & 0o7777) && a1 < 0o5221,
        "GTSFOUT fold class stability / windowed-pair range");
    GtsfoutOut {
        a: rd15(w_lo),
        l: wr15(rd15(w_hi)),
        st123: wr15(a_seed),
        st124: wr15(l_view_of(l_raw)),
        z: 0o2145,
        steps: 4,
        cell: (k - 1) as usize,
    }
}

#[inline]
fn l_view_of(l_raw: u16) -> u16 {
    rd15(l_raw)
}

/// Output of [`gosleeps`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GosleepsOut {
    pub a: u16,
    /// TC parks the Z cell (own+1) into Q.
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `GOSLEEPS` @b10:0o2755 (DISPLAY_INTERFACE_ROUTINES.agc): `INDEX
/// COPINDEX / CA PRIOOCT / MASK WAITMASK / TC UPENT2`. Words 0o50164
/// 0o33532 0o72761 0o3545. The fold moves the CA into the ROM priority
/// vector PRIOOCT+COPINDEX (live window read, seed DEAD); MASK is the
/// engine mask15e form against the ROM word 0o3004; final TC raw-lands
/// 0o3545 and parks Q := 0o2761. Fold stability: COPINDEX < 0o4246.
/// COMANCHE-ABSENT.
#[must_use]
pub fn gosleeps(copindex: u16, priooct_word: u16, waitmask: u16) -> GosleepsOut {
    assert!(copindex < 0o4246, "GOSLEEPS fold class stability");
    let a1 = rd15(priooct_word);
    let a = mask15e(a1, waitmask);
    GosleepsOut {
        a,
        q: 0o2761,
        z: 0o3545,
        steps: 4,
    }
}

/// Output of [`lrvel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LrvelOut {
    pub a: u16,
    /// C(TIMEHOLD 0o1104): the TS store doubles as the TCF-fold offset.
    pub st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `LRVEL` @b25:0o3116 (P20-P25.agc): `TS TIMEHOLD / CAF FIVE / INDEX
/// TIMEHOLD / TCF LRVELZ`. Words 0o55104 0o34756 0o51104 0o13104. TS cell
/// is 0o1104 (bit-11-set TS word — the k=0o104 read is a decoy); the store
/// feeds the INDEX fold straight into the TCF data field, so Z = 0o3104 +
/// C(0o1104). Positive TS clamp skips CAF FIVE (A stays the +1 clamp,
/// 3 steps); unarmed runs CAF FIVE (A = pool word, 4 steps). NEGATIVE TS
/// clamp banned by assert: its 0o4xxx-class store re-decodes the TCF word
/// as MASK 0o7xxx (#19 family — restricted arm documented per the sw-58
/// rule). COMANCHE-ABSENT.
#[must_use]
pub fn lrvel(a_seed: u16, five_pool: u16) -> LrvelOut {
    assert!(a_seed & 0xC000 != 0x8000, "LRVEL negative TS clamp = TCF MASK re-decode (cull arm)");
    let (a, st, armed) = ts_cell(a_seed);
    let a = if armed { a } else { rd15(five_pool) };
    LrvelOut {
        a,
        st,
        z: fold_idx(0o13104, st) & 0o7777,
        steps: if armed { 3 } else { 4 },
    }
}

/// Output of [`itslgcl1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Itslgcl1Out {
    pub l: u16,
    /// C(GOLOC+1 0o706) after the double swap.
    pub st706: u16,
    /// BB cell 0o6 / EB 0o3 / FB 0o4 re-encoded by the middle LXCH store.
    pub bb: u16,
    pub eb: u16,
    pub fb: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ITSLGCL1` @b2(fixed):0o5445 (RESTARTS_ROUTINE.agc): `LXCH GOLOC+1 /
/// LXCH BB / LXCH GOLOC+1 / EXTEND`. Words 0o22706 0o22006 0o22706 0o6.
/// The middle LXCH stores the GOLOC bank word into the BB port: it drives
/// ebank := v&7 and fbank := (v>>10)&0o37, cells 3/4/6 re-encode (BB =
/// (v&0x7C00)|(ebank&7)) and the FBANK window MOVES — the landing word
/// 0o5451 (word 0o50000, next section INDEX A) is pinned pre-run and NEVER
/// executed (post-run reads of windowed cells are invalid). Root A/Q are
/// untouched (LXCH is an L-side shuffle). COMANCHE-ABSENT.
#[must_use]
pub fn itslgcl1(l_raw: u16, c706: u16, bb_live: u16) -> Itslgcl1Out {
    // LXCH 1: L <-> C(0o706). L cell store = wr15(read_s16 cell) below.
    let l1 = rd15(c706);
    let st706_1 = wr15(rd15(l_raw));
    // LXCH BB (cell 6): value reaching the BB port = oc(read_s16(REG_L)).
    let v = wr15(l1);
    let ebank = v & 7;
    let fbank = (v >> 10) & 0o37;
    let l2 = rd15(bb_live);
    // LXCH 3: L <-> C(0o706) again.
    let st706 = wr15(l2);
    let l = wr15(rd15(st706_1));
    Itslgcl1Out {
        l,
        st706,
        bb: (v & 0x7C00) | ebank,
        eb: (ebank & 7) << 8,
        fb: fbank << 10,
        z: 0o5451,
        steps: 4,
    }
}

// --- sw-62 real-logic tier batch 31 (sweep62) ------------------------------

/// Output of [`endjask`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndjaskOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub arupt: u16,
    pub lrupt: u16,
    pub zrupt: u16,
    pub bankrupt: u16,
    pub brupt: u16,
    pub dap: [u16; 6],
    pub steps: u8,
}

/// `ENDJASK` @b17:0o3273 (Q,R-AXES_RCS_AUTOPILOT.agc): DAP interrupt swap-out
/// `DXCH DAPARUPT / DXCH ARUPT / DXCH DAPBQRPT / XCH BRUPT / LXCH Q /
/// CAF NEGMAX / DXCH DAPZRUPT / DXCH ZRUPT / TCF NOQRSM`. yaYUL emits each
/// `DXCH X` with operand X+1, and ragc `dxch` swaps A <-> C(k-1), L <-> C(k)
/// through the oc/rd15 ports (`dxch_pair`). `XCH BRUPT` hits cell 0o17 (plain
/// RAM that RESUME later reads as IR — visible, no engine side effect here);
/// `LXCH Q` swaps the Q register with the L cell, L storing through the
/// oc port (`wr15(q)`) while Q takes `se(L)` (`rd15(l3)`). `CAF NEGMAX` live-
/// reads pool 0o4735 (raw 0o40000 -> A = 0xC000). Terminal `TCF NOQRSM` is a
/// raw landing pin (no Q park). 9 steps, COMANCHE-ABSENT.
#[must_use]
pub fn endjask(
    a: u16,
    l: u16,
    q: u16,
    arupt: u16,
    lrupt: u16,
    zrupt: u16,
    bankrupt: u16,
    brupt: u16,
    dap: [u16; 6],
    negmax_pool: u16,
    land: u16,
) -> EndjaskOut {
    let (a, l, d0, d1) = dxch_pair(a, l, dap[0], dap[1]);
    let (a, l, ar, lr) = dxch_pair(a, l, arupt, lrupt);
    let (a, l, d2, d3) = dxch_pair(a, l, dap[2], dap[3]);
    let (a, br) = xch_cell(a, brupt);
    // LXCH Q: Q := se(L cell), L cell := wr15(Q_old) (L is not raw-exempt).
    let l_mid = wr15(q);
    let q = rd15(l);
    let l = l_mid;
    let a = ca_cell(negmax_pool);
    let (a, l, d4, d5) = dxch_pair(a, l, dap[4], dap[5]);
    let (a, l, z15, b16) = dxch_pair(a, l, zrupt, bankrupt);
    EndjaskOut {
        a,
        l,
        q,
        z: land,
        arupt: ar,
        lrupt: lr,
        zrupt: z15,
        bankrupt: b16,
        brupt: br,
        dap: [d0, d1, d2, d3, d4, d5],
        steps: 9,
    }
}

/// Output of [`r61test`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R61testOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `R61TEST` @b26:0o2246 (R60,R62.agc): `CA MODREG / EXTEND / BZF ENDMANU1 /
/// CA FLAGWRD4 / MASK PDSPFBIT / EXTEND / BZF GOTOPOOH / TC GOTOV56`. ragc
/// `ca` reads RAM via `read_s16` = `se(raw)` (engine-faithful [`ca_cell`]);
/// MASK is the sw-59 engine form [`mask15e`] against the live pool cell
/// 0o4740 (raw 0o04000). EXT `bzf` tests RAW A in {0, 0xFFFF}, lands on the
/// raw 12-bit data with NO Q park and costs its own step after the EXTEND.
/// The terminal `TC GOTOV56` parks Q at own+1. Three landing pins, 3/7/8
/// steps per leg. Comanche055 ALIAS-ONLY (MASK BIT12 name drift).
#[must_use]
pub fn r61test(modreg: u16, flagwrd4: u16, pdspfbit_pool: u16, q: u16, l_end: u16, l_poh: u16, l_v56: u16, park: u16) -> R61testOut {
    let a = ca_cell(modreg);
    if a == 0 || a == 0xFFFF {
        return R61testOut { a, q, z: l_end, steps: 3 };
    }
    let a = mask15e(ca_cell(flagwrd4), pdspfbit_pool);
    if a == 0 || a == 0xFFFF {
        return R61testOut { a, q, z: l_poh, steps: 7 };
    }
    R61testOut { a, q: park, z: l_v56, steps: 8 }
}

/// Output of [`r22lem3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R22lem3Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub phsprdt2: u16,
    pub steps: u8,
}

/// `R22LEM3` @b24:0o2545 (P20-P25.agc): double mask-test `CS FLAGWRD1 /
/// MASK NOUPFBIT / EXTEND / BZF R22LEM42 / CA FLAGWRD1 / MASK UPDATBIT /
/// EXTEND / BZF R22LEM42 / CAF PRIO26 / TS PHSPRDT2 / TC INTPRET`. Both pool
/// cells (0o4746=0o00040, 0o4745=0o00100) read live through the sw-59 MASK
/// form [`mask15e`]. The THIRD leg (both masks non-zero) executes
/// `CAF PRIO26` as rope word 0o37717 — that is AUG microcode (0o37000 op7),
/// not a CAF: ragc `aug` runs a multi-cycle code and the following GOTO
/// 0o77650 re-decodes into MASK — engine-quirk soup, CULLED arm (asserted).
/// Legs: BZF1 taken 4 steps; BZF2 taken 8 steps; both land the raw 12-bit
/// data 0o2631 with no Q park. COMANCHE-ABSENT.
#[must_use]
pub fn r22lem3(flagwrd1: u16, noupfbit_pool: u16, updatbit_pool: u16, q: u16, l_lem42: u16) -> R22lem3Out {
    let a = mask15e(cs_cell(flagwrd1), noupfbit_pool);
    if a == 0 || a == 0xFFFF {
        return R22lem3Out { a, q, z: l_lem42, phsprdt2: 0, steps: 4 };
    }
    let a = mask15e(ca_cell(flagwrd1), updatbit_pool);
    assert!(
        a == 0 || a == 0xFFFF,
        "R22LEM3 third leg executes AUG microcode word 0o37717 (ragc aug multi-cycle + MASK re-decode) — culled arm"
    );
    R22lem3Out { a, q, z: l_lem42, phsprdt2: 0, steps: 8 }
}

/// Output of [`isservon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsservonOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ISSERVON` @b4:0o2107 (FRESH_START_AND_RESTART.agc): `CS FLAGWRD7 /
/// MASK V37FLBIT / CCS A / TCF CANV37 / TC DOWNFLAG / ADRES AVEGFLAG /
/// TCF ENDOFJOB`. MASK pool 0o4746 = 0o00040 has no bit 14, so the CCS A
/// negative/-0 arms are structurally dead (asserted) and the ADRES-TC tail
/// never executes. CCS zero-arm skips the TCF into `TC DOWNFLAG` (Q parks
/// own+1). CCS positive-arm lands `TCF CANV37` (Z = 0o2132, no park).
/// 4 steps on both legs. COMANCHE DIFFERS (CM body has INHINT/TS tail).
#[must_use]
pub fn isservon(flagwrd7: u16, v37flbit_pool: u16, q: u16, l_canv37: u16, l_downflag: u16, park: u16) -> IsservonOut {
    let a0 = mask15e(cs_cell(flagwrd7), v37flbit_pool);
    let (a, skip) = ccs4(a0);
    assert!(skip <= 1, "ISSERVON CCS negative arm unreachable (pool cell 0o4746 raw 0o40)");
    if skip == 0 {
        IsservonOut { a, q, z: l_canv37, steps: 4 }
    } else {
        IsservonOut { a, q: park, z: l_downflag, steps: 4 }
    }
}

/// Output of [`nolite`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoliteOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub lrsctr: u16,
    pub steps: u8,
}

/// `NOLITE` @b33:0o3547 (SERVICER.agc): `CA LRMCTR / TS LRSCTR /
/// CCS VSELECT / TCF ENDVDAT / TC UPFLAG / ADRES VXINH / TCF ENDVDAT`.
/// `CA` leaves A = se(raw) so the TS clamp is structurally UNARMED (sw-17);
/// the store is always `wr15(se(lrmctr))`. `CCS VSELECT` is a CELL op whose
/// test is `se(C(cell))` ([`ccs4_cell`], no writeback): cell 0 -> skip 1 into
/// `TC UPFLAG`; raw <= 0o17777 -> +arm (A := C-1) `TCF ENDVDAT`; raw >=
/// 0o40000 -> se lands in the CCS negative band, skip 2 — the ADRES VXINH
/// word 0o000250 decodes class-0 as a TC: Z := 0o250 (VXINH raw landing
/// pin, Q parks ADRES own+1 = 0o3555), 4 steps; cell 0o77777 = -0 skips
/// THREE onto the second `TCF ENDVDAT` (4 steps, A := 0). COMANCHE-ABSENT.
#[must_use]
pub fn nolite(lrmctr: u16, vselect: u16, q: u16, l_endvdat: u16, l_upflag: u16, l_vxinh: u16, park_up: u16, park_adres: u16) -> NoliteOut {
    let (a1, lrsctr, armed) = ts_cell(ca_cell(lrmctr));
    assert!(!armed, "NOLITE TS after CA is structurally unarmable (sw-17)");
    let (a, skip) = ccs4_cell(vselect);
    match skip {
        0 => NoliteOut { a, q, z: l_endvdat, lrsctr, steps: 4 },
        1 => NoliteOut { a, q: park_up, z: l_upflag, lrsctr, steps: 4 },
        2 => NoliteOut { a, q: park_adres, z: l_vxinh, lrsctr, steps: 4 },
        _ => NoliteOut { a, q, z: l_endvdat, lrsctr, steps: 4 },
    }
}

/// `RESTART?` @b31:0o2522 (LUNAR_LANDING_GUIDANCE_EQUATIONS.agc):
/// `CA FLAGWRD1 / MASK RODFLBIT / EXTEND / BZF STRTP66A / TCF VERTGUID`.
/// EXT BZF taken leg: Z = 0o2457 (the rope's raw data field, STRTP66A+1 —
/// word truth, pin only). Fall leg lands the TCF's raw 12-bit field 0o3721
/// (word truth vs symtab VERTGUID 0o3503: the engine reads the DATA FIELD).
/// 4/5 steps, no Q park either leg. COMANCHE-ABSENT. Shares [`R61testOut`]
/// (same CA/MASK/BZF shape, no park).
#[must_use]
pub fn restartq(flagwrd1: u16, rodf_bit_pool: u16, q: u16, l_strt: u16, l_tcf: u16) -> R61testOut {
    let a = mask15e(ca_cell(flagwrd1), rodf_bit_pool);
    if a == 0 || a == 0xFFFF {
        return R61testOut { a, q, z: l_strt, steps: 4 };
    }
    R61testOut { a, q, z: l_tcf, steps: 5 }
}

/// Output of [`trace1s`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trace1sOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub count: u16,
    pub dspcount: u16,
    pub steps: u8,
}

/// `TRACE1S` @b40:0o3303 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc):
/// `TS COUNT / CCS A / TS DSPCOUNT / TC DSPIN / CCS WDCNT / TC DSPDCWD1 /
/// CS VD1 / TS DSPCOUNT / TC WDRET`. Armed raw-A `TS COUNT` (band 0x4000 —
/// band-0x8000 seeds clamp to 0xFFFE and REARM nothing) skips `CCS A`; the
/// clamp outputs 0x000001/0xFFFE never re-arm `TS DSPCOUNT` (asserted).
/// `CCS A` on the RAW register: 0 -> skip TS, 1..0o77777 -> decrement,
/// band-3 (>= 0xC000, unarmable at TS) -> skip 2 onto `CCS WDCNT`, -0
/// (A = 0xFFFF) -> skip 3 straight onto `TC DSPDCWD1` (3 steps). `CCS WDCNT`
/// cell-test [`ccs4_cell`]: + -> `TC DSPDCWD1`; 0 -> skip into `CS VD1`
/// (pool 0o4360 raw 0o23 -> A = 0xFFEC, never arms TS) -> `TS DSPCOUNT` ->
/// `TC WDRET` (6 steps); -0 skips 3 onto `TC WDRET` (4 steps). All TC legs
/// park Q own+1. 3-6 steps. Comanche055 VERBATIM.
#[must_use]
pub fn trace1s(a_seed: u16, wdcnt: u16, vd1_pool: u16, q: u16, dspcount_seed: u16, l_dspin: u16, l_dcwd1: u16, l_wdret: u16, park_in: u16, park_dc: u16, park_wr: u16) -> Trace1sOut {
    let (a1, count, armed) = ts_cell(a_seed);
    if armed {
        let (a, dspcount, armed2) = ts_cell(a1);
        assert!(!armed2, "TRACE1S clamp outputs 0x0001/0xFFFE never re-arm TS DSPCOUNT");
        return Trace1sOut { a, q: park_in, z: l_dspin, count, dspcount, steps: 3 };
    }
    let (a2, skip) = ccs4(a_seed);
    match skip {
        0 => {
            let (a, dspcount, armed2) = ts_cell(a2);
            assert!(!armed2, "TRACE1S TS2 after a decremented band-0 A cannot arm");
            Trace1sOut { a, q: park_in, z: l_dspin, count, dspcount, steps: 4 }
        }
        1 => Trace1sOut { a: a2, q: park_in, z: l_dspin, count, dspcount: dspcount_seed, steps: 3 },
        3 => Trace1sOut { a: a2, q: park_dc, z: l_dcwd1, count, dspcount: dspcount_seed, steps: 3 },
        _ => {
            let (a3, skip2) = ccs4_cell(wdcnt);
            match skip2 {
                0 => Trace1sOut { a: a3, q: park_dc, z: l_dcwd1, count, dspcount: dspcount_seed, steps: 4 },
                3 => Trace1sOut { a: a3, q: park_wr, z: l_wdret, count, dspcount: dspcount_seed, steps: 4 },
                _ => {
                    let (a4, dspcount, armed3) = ts_cell(cs_cell(vd1_pool));
                    assert!(!armed3, "VD1 pool raw 0o23 leaves CS A = 0xFFEC (band 3, unarmable)");
                    Trace1sOut { a: a4, q: park_wr, z: l_wdret, count, dspcount, steps: 6 }
                }
            }
        }
    }
}

/// Output of [`delloop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelloopOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub r70: u16,
    pub buf2: u16,
    pub buf2_1: u16,
    pub steps: u8,
}

/// `DELLOOP` @b0:0o3741 (SERVICE_ROUTINES.agc): `TS RUPTREG1 / INDEX A /
/// CA DELAYLOC / EXTEND / BZF OK2DELAY / CCS RUPTREG1 / TCF DELLOOP /
/// DXCH BUF2 / TC BAILOUT1`. The `INDEX A` fold is the RAW A into the CA
/// word (k = 0o1323 + A), restricted to A <= 2 (bigger A re-decodes the CA
/// class digit — sw-31 class drift, cull arm asserted); those seeds never arm
/// the TS clamp, so `INDEX` always runs. EXT BZF taken (CA result 0) -> Z =
/// 0o3753 pin. `CCS RUPTREG1` tests `se(wr15(A_seed))` — only the 0/+ arms
/// exist (asserted): + -> `TCF DELLOOP` lands on the OWN entry cell (loop
/// pin, 7 steps); 0 -> skip the TCF, `DXCH BUF2` pair (0o133, 0o134) through
/// [`dxch_pair`], then `TC BAILOUT1` parks Q = 0o3752 (8 steps). RUPTREG1
/// keeps the `TS` store. 5/7/8 steps. COMANCHE DIFFERS (CM lacks DXCH BUF2).
#[must_use]
pub fn delloop(a_seed: u16, l_seed: u16, q: u16, delayloc_idx: u16, buf2: u16, buf2_1: u16, l_ok2delay: u16, l_loop: u16, l_bail: u16, park: u16) -> DelloopOut {
    assert!(a_seed <= 0o0002, "DELLOOP INDEX A fold > 2 re-decodes the CA word class (cull arm)");
    let (a1, r70, armed) = ts_cell(a_seed);
    assert!(!armed, "DELLOOP A <= 2 cannot arm the TS clamp");
    let _ = a1;
    let a = ca_cell(delayloc_idx);
    if a == 0 || a == 0xFFFF {
        return DelloopOut { a, l: l_seed, q, z: l_ok2delay, r70, buf2, buf2_1, steps: 5 };
    }
    let (a, skip) = ccs4_cell(r70);
    assert!(skip <= 1, "DELLOOP RUPTREG1 = wr15(A<=2) never reaches the CCS negative bands");
    if skip == 0 {
        DelloopOut { a, l: l_seed, q, z: l_loop, r70, buf2, buf2_1, steps: 7 }
    } else {
        let (a, l, b0, b1) = dxch_pair(a, l_seed, buf2, buf2_1);
        DelloopOut { a, l, q: park, z: l_bail, r70, buf2: b0, buf2_1: b1, steps: 8 }
    }
}

// --- sw-63 real-logic tier batch 32 (sweep63) ------------------------------

/// Output of [`hfail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HfailOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `HFAIL` @b33:0o3520 (SERVICER.agc): `CS 0o1671(LRRCTR word-k) / EXTEND /
/// BZF NORLITE(0o3532 pinned) / AD 0o1670(LRLCTR) / MASK NEG3(pool 0o7750) /
/// EXTEND / BZF +2(0o3530 = TC UPFLAG runs live) / TCF NORLITE / TC UPFLAG`.
/// NEG3 cell raw 0o77775 keeps the MASK result in the se-image (never 0xFFFF),
/// so the second BZF takes only on zero. Legs: CS-zero 3 steps land 0o3532;
/// MASK-zero 8 steps run `TC UPFLAG` (Q parks 0o3531, Z 0o5504); MASK-nonzero
/// 8 steps land TCF 0o3532. The ADRES tail after the live TC is dead.
#[must_use]
pub fn hfail(
    lrrctr: u16,
    lrlctr: u16,
    neg3_pool: u16,
    q: u16,
    l_norlite: u16,
    l_up: u16,
    park_up: u16,
) -> HfailOut {
    let a = cs_cell(lrrctr);
    if bzf_raw(a) {
        return HfailOut { a, q, z: l_norlite, steps: 3 };
    }
    let a = ad_cell(a, lrlctr);
    let a = mask15e(a, neg3_pool);
    assert!(a != 0xFFFF, "HFAIL MASK(NEG3<=0o3FFD) cannot yield 0xFFFF");
    if a == 0 {
        return HfailOut { a, q: park_up, z: l_up, steps: 8 };
    }
    HfailOut { a, q, z: l_norlite, steps: 8 }
}

/// Output of [`vfail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VfailOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `VFAIL` @b33:0o3535 (SERVICER.agc): sibling of [`hfail`] — `CS
/// 0o1673(LRSCTR) / EXTEND / BZF NOLITE(0o3547 pinned) / AD 0o1672(LRMCTR) /
/// MASK NEG3 / EXTEND / BZF +2(= TC UPFLAG live) / TCF NOLITE / TC UPFLAG`.
/// Legs 3 / 8 / 8 steps; TC parks Q 0o3546.
#[must_use]
pub fn vfail(
    lrsctr: u16,
    lrmctr: u16,
    neg3_pool: u16,
    q: u16,
    l_nolite: u16,
    l_up: u16,
    park_up: u16,
) -> VfailOut {
    let a = cs_cell(lrsctr);
    if bzf_raw(a) {
        return VfailOut { a, q, z: l_nolite, steps: 3 };
    }
    let a = ad_cell(a, lrmctr);
    let a = mask15e(a, neg3_pool);
    assert!(a != 0xFFFF, "VFAIL MASK(NEG3<=0o3FFD) cannot yield 0xFFFF");
    if a == 0 {
        return VfailOut { a, q: park_up, z: l_up, steps: 8 };
    }
    VfailOut { a, q, z: l_nolite, steps: 8 }
}

/// Output of [`endradar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndRadarOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ENDRADAR` @b25:0o3551 (P20-P25.agc): `CAF RCDUFBIT(pool 0o4745=0o100) /
/// MASK RADMODES(0o110) / CCS A / TCF RGOODEND(0o3560) / TCF RDBADEND(0o3565)`.
/// Pool bit 0o100 < 0o40000 keeps the MASK result out of the se-negative
/// image, so the CCS negative/-0 arms are structurally unarmable (asserted).
/// Bit set: A decrements, first TCF runs (4 steps, Z 0o3560); clear: CCS
/// skips it FREE, second TCF runs (4 steps, Z 0o3565). TCF leaves Q alone.
#[must_use]
pub fn endradar(rcdufbit_pool: u16, radmodes: u16, q: u16) -> EndRadarOut {
    let a = mask15e(ca_cell(rcdufbit_pool), radmodes);
    assert!(a < 0x4000, "ENDRADAR negative CCS arm unreachable (pool bit small)");
    if a == 0 {
        return EndRadarOut { a: 0, q, z: 0o3565, steps: 4 };
    }
    EndRadarOut { a: a - 1, q, z: 0o3560, steps: 4 }
}

/// Output of [`r29rrrq`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R29RrrqOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `R29RRR?` @b24:0o3467 (P20-P25.agc): `CS FLAGWRD5(0o101) / MASK
/// BIT10(pool 0o4742) / CCS A / TCF ENDRRD29(0o3476 pinned) / TC
/// DOWNFLAG(0o5516)`. BIT10 < 0o40000 bans the CCS negative arms (asserted).
/// Set: 4 steps, A-1, Z 0o3476; clear: CCS skips TCF FREE, TC runs (4 steps,
/// Q parks 0o3474, Z 0o5516), ADRES/TCF R29RANGE tail dead.
#[must_use]
pub fn r29rrrq(flagwrd5: u16, bit10_pool: u16, q: u16) -> R29RrrqOut {
    let a = mask15e(cs_cell(flagwrd5), bit10_pool);
    assert!(a < 0x4000, "R29RRR? negative CCS arm unreachable (BIT10 small)");
    if a == 0 {
        return R29RrrqOut { a: 0, q: 0o3474, z: 0o5516, steps: 4 };
    }
    R29RrrqOut { a: a - 1, q, z: 0o3476, steps: 4 }
}

/// Output of [`rrdesdun`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrDesdunOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub radmodes: u16,
    pub steps: u8,
}

/// `RRDESDUN` @b25:0o3015 (P20-P25.agc): `CS BIT10(pool 0o4742) / MASK
/// RADMODES(0o110) / INHINT / TS RADMODES / TC DOWNFLAG`. The MASK output is
/// se-image so the TS clamp is unarmable (asserted); store is plain `wr15(A)`.
/// 5 steps; TC parks Q 0o3021, Z 0o5516; ADRES/WAND tail dead.
#[must_use]
pub fn rrdesdun(bit10_pool: u16, radmodes: u16, q: u16) -> RrDesdunOut {
    let a = mask15e(cs_cell(bit10_pool), radmodes);
    let (a, st, arm) = ts_cell(a);
    assert!(!arm, "RRDESDUN TS clamp unreachable (se-shaped MASK output)");
    RrDesdunOut { a, q: 0o3022, z: 0o5516, radmodes: st, steps: 5 }
}

/// Output of [`b2f8`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct B2F8Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `B2F8` @b15:0o3162 (P51-P53.agc): `CAF INITABIT(pool 0o4752) / MASK
/// FLAGWRD8(0o104) / CCS A / TCF P57JUMP(0o3544 pinned) / TC INTPRET(0o6042)`.
/// Small pool bit bans CCS negative arms (asserted). Set: 4 steps, A-1, Z
/// 0o3544; clear: skip TCF FREE, `TC` runs raw-land Z 0o6042, Q parks 0o3167.
#[must_use]
pub fn b2f8(initabit_pool: u16, flagwrd8: u16, q: u16) -> B2F8Out {
    let a = mask15e(ca_cell(initabit_pool), flagwrd8);
    assert!(a < 0x4000, "B2F8 negative CCS arm unreachable (pool bit small)");
    if a == 0 {
        return B2F8Out { a: 0, q: 0o3167, z: 0o6042, steps: 4 };
    }
    B2F8Out { a: a - 1, q, z: 0o3544, steps: 4 }
}

/// Output of [`nouveau`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NouveauOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `NOUVEAU` @b4:0o2314 (FRESH_START_AND_RESTART.agc): `CAF OCT500(windowed
/// ROM 0o2330) / MASK FLAGWRD0(0o74) / CCS A / TCF +3(0o2322 = INDEX word,
/// pinned) / TC DOWNFLAG`. OCT500=0o500 bans CCS negative arms (asserted).
/// Set: 4 steps, A-1, Z 0o2322; clear: skip TCF FREE, TC runs, Q parks
/// 0o2321, Z 0o5516. The INDEX tail is pinned, never executed.
#[must_use]
pub fn nouveau(oct500_rom: u16, flagwrd0: u16, q: u16) -> NouveauOut {
    let a = mask15e(ca_cell(oct500_rom), flagwrd0);
    assert!(a < 0x4000, "NOUVEAU negative CCS arm unreachable (OCT500 small)");
    if a == 0 {
        return NouveauOut { a: 0, q: 0o2321, z: 0o5516, steps: 4 };
    }
    NouveauOut { a: a - 1, q, z: 0o2322, steps: 4 }
}

/// Output of [`store1s`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Store1SOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub datagood: u16,
    pub steps: u8,
}

/// `STORE1S` @b26:0o3667 (P20-P25.agc): `CAF ALL1S(fixed ROM 0o3703) / TS
/// DATAGOOD(0o1733) / INHINT / TC KILLTASK(0o6032 pinned)`. A = 0xFFFF shape
/// keeps the TS clamp unarmed (asserted); store is `wr15(0xFFFF)`. 4 steps;
/// TC parks Q 0o3673. CADR tail dead.
#[must_use]
pub fn store1s(all1s_rom: u16, q: u16) -> Store1SOut {
    let a = ca_cell(all1s_rom);
    let (a, st, arm) = ts_cell(a);
    assert!(!arm, "STORE1S TS clamp unreachable (C000-band A)");
    Store1SOut { a, q: 0o3673, z: 0o6032, datagood: st, steps: 4 }
}

/// Output of [`wakeplay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakePlayOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub tempor2: u16,
    pub steps: u8,
}

/// `WAKEPLAY` @b10:0o3025 (DISPLAY_INTERFACE_ROUTINES.agc): `TS TEMPOR2(0o160)
/// / INDEX TEMPOR2 / CA 0o3525(BITS5+11 windowed ROM) / AD FOUR(pool 0o4751)
/// / TC DOWNENT2(0o3555 pinned)`. The INDEX fold offset is the just-stored
/// `wr15(A_seed)` (sw-36: the TS kills the TEMPOR2 seed); vectors stay in the
/// class-stable arm (fold < 0o253 keeps the CA word nibble). 5 steps; TC parks
/// Q 0o3032. Deferred-in-pool re-proved self-contained this batch.
#[must_use]
pub fn wakeplay(a_seed: u16, bits5_11_rom: u16, four_pool: u16, q: u16) -> WakePlayOut {
    let (a1, temp2, arm) = ts_cell(a_seed);
    assert!(!arm, "WAKEPLAY armed TS would eat the INDEX word (restricted arm)");
    assert!(temp2 < 0o253, "WAKEPLAY INDEX fold must keep the CA class nibble");
    let _ = a1;
    let a = ca_cell(bits5_11_rom);
    let a = ad_cell(a, four_pool);
    WakePlayOut { a, q: 0o3032, z: 0o3555, tempor2: temp2, steps: 5 }
}

// --- sw-64 real-logic tier batch 33 (sweep64) ------------------------------

/// Output of [`p20lemb3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct P20lemb3Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `P20LEMB3` @b24:0o2170 (P20-P25.agc): `CS RADMODES(0o110) / MASK
/// RCDU0BIT(pool 0o4737) / EXTEND / BZF P20LEMB4(0o2205) / CAF BIT13-14
/// (pool word-k 0o4355) / MASK FLAGWRD2(0o76) / EXTEND / BZF P20LEMC3
/// (0o2211) / TC DOWNFLAG(0o5516)`. Both MASK outputs ride small-bit pool
/// cells in the se-image and never reach 0xFFFF (asserted), so each EXT BZF
/// takes only on zero (sw-63 fact). Terminal TC parks Q own+1 = 0o2176.
/// Legs 4 / 8 / 9 steps. COMANCHE-ABSENT.
#[must_use]
pub fn p20lemb3(
    radmodes: u16,
    rctu0bit_pool: u16,
    bit1314_pool: u16,
    flagwrd2: u16,
    q: u16,
    l_emb4: u16,
    l_emc3: u16,
    park: u16,
) -> P20lemb3Out {
    let a = mask15e(cs_cell(radmodes), rctu0bit_pool);
    assert!(a != 0xFFFF, "P20LEMB3 MASK(small pool bit) never yields 0xFFFF");
    if a == 0 {
        return P20lemb3Out { a, q, z: l_emb4, steps: 4 };
    }
    let a = mask15e(ca_cell(bit1314_pool), flagwrd2);
    assert!(a != 0xFFFF, "P20LEMB3 second MASK never yields 0xFFFF (A=0o14000)");
    if a == 0 {
        return P20lemb3Out { a, q, z: l_emc3, steps: 8 };
    }
    P20lemb3Out { a, q: park, z: 0o5516, steps: 9 }
}

/// Output of [`p52v`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct P52vOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `P52V` @b15:0o2130 (P51-P53.agc): `CA OPTION2(0o1144) / MASK BIT2(pool
/// 0o4752) / CCS A / TC P52W(0o2137) / TC INTPRET(0o6042)`. Small pool bit
/// keeps the MASK output below the CCS negative bands (asserted). Set: A
/// decrements, first TC runs (Q parks 0o2133, Z 0o2137); clear: CCS skips it
/// FREE, `TC INTPRET` runs raw-land Z 0o6042, Q parks 0o2134. Both legs 4
/// steps; the GOTO tail is dead. COMANCHE-ABSENT.
#[must_use]
pub fn p52v(option2: u16, bit2_pool: u16, q: u16) -> P52vOut {
    let a = mask15e(ca_cell(option2), bit2_pool);
    assert!(a < 0x4000, "P52V negative CCS arm unreachable (small pool bit)");
    if a == 0 {
        return P52vOut { a: 0, q: 0o2135, z: 0o6042, steps: 4 };
    }
    P52vOut { a: a - 1, q: 0o2134, z: 0o2137, steps: 4 }
}

/// Output of [`attached`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachedOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `ATTACHED` @b43:0o3163 (EXTENDED_VERBS.agc, superbank): `CS FLAGWRD8
/// (0o104) / MASK SURFFBIT(pool 0o4744) / EXTEND / BZF ALM/END(0o2116) /
/// CAF PRIO10(pool 0o4737, plain CA word 0o34737) / TC FINDVAC(0o5105)`.
/// Small pool bit bans the 0xFFFF BZF leg (asserted). Taken: 4 steps, Z
/// 0o2116, no park; fall: CAF + TC (Q parks own+1 = 0o3170, Z 0o5105), 6
/// steps. CADR tail dead. COMANCHE DIFFERS (CM lacks the mask-test head).
#[must_use]
pub fn attached(
    flagwrd8: u16,
    surffbit_pool: u16,
    prio10_pool: u16,
    q: u16,
    l_almend: u16,
    park: u16,
) -> AttachedOut {
    let a = mask15e(cs_cell(flagwrd8), surffbit_pool);
    assert!(a != 0xFFFF, "ATTACHED MASK(small pool bit) never yields 0xFFFF");
    if a == 0 {
        return AttachedOut { a, q, z: l_almend, steps: 4 };
    }
    let _a = ca_cell(prio10_pool);
    AttachedOut { a: _a, q: park, z: 0o5105, steps: 6 }
}

/// Output of [`hbad`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HbadOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `HBAD` @b34:0o3620 (SERVICER.agc): `CA FLAGWRD5(0o101) / MASK RNGSCBIT
/// (pool 0o4742) / EXTEND / BZF HSTILBAD-1(0o3627) / TC DOWNFLAG(0o5516)`.
/// RNGSCBIT = BIT10 pool keeps the output in the small se-image (0xFFFF
/// asserted dead). Taken: 4 steps Z 0o3627; fall: 5 steps, TC parks Q
/// 0o3624. ADRES/TCF tail dead. COMANCHE-ABSENT.
#[must_use]
pub fn hbad(flagwrd5: u16, rngscbit_pool: u16, q: u16, park: u16) -> HbadOut {
    let a = mask15e(ca_cell(flagwrd5), rngscbit_pool);
    assert!(a != 0xFFFF, "HBAD MASK(BIT10 pool) never yields 0xFFFF");
    if a == 0 {
        return HbadOut { a, q, z: 0o3627, steps: 4 };
    }
    HbadOut { a, q: park, z: 0o5516, steps: 5 }
}

/// Output of [`jobwake4`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jobwake4Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub exectem2: u16,
    pub steps: u8,
}

/// `JOBWAKE4` @b1:0o3030 (EXECUTIVE.agc): `TS EXECTEM2(0o62) / INDEX
/// LOCCTR(0o64) / CCS PRIORITY(k 0o167) / TCF JOBWAKE3(0o3036)`. Vectors
/// keep the raw-A TS clamp unarmed (asserted: armed TS would eat the INDEX
/// word). The INDEX fold moves the CCS k to 0o167+C(LOCCTR) (one-shot,
/// sw-31). `CCS PRIORITY` tests `se(C(k))` with no writeback ([`ccs4_cell`],
/// sw-62); negative/-0 arms are culled by assert. Positive: TCF lands
/// 0o3036 (no park); zero: the TCF is skipped FREE and the next-section
/// word 0o000014 decodes class-0 as a broken TC — ragc verbatim: Z 0o14,
/// Q parks own+1 = 0o3035 (sw-43 fact). Both legs 4 steps. Comanche VERBATIM.
#[must_use]
pub fn jobwake4(a_seed: u16, locctr: u16, priority: u16, q: u16) -> Jobwake4Out {
    let (a1, tem2, armed) = ts_cell(a_seed);
    assert!(!armed, "JOBWAKE4 armed TS would eat the INDEX word (restricted arm)");
    let _ = a1;
    assert!(locctr < 0o7600, "JOBWAKE4 INDEX fold class stability");
    let (a, skip) = ccs4_cell(priority);
    assert!(skip <= 1, "JOBWAKE4 negative CCS arms culled (seeds +/0 only)");
    if skip == 0 {
        Jobwake4Out { a, q, z: 0o3036, exectem2: tem2, steps: 4 }
    } else {
        Jobwake4Out { a, q: 0o3035, z: 0o0014, exectem2: tem2, steps: 4 }
    }
}

/// Output of [`dspscan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DspscanOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DSPSCAN` @b6:0o2032 (T4RUPT_PROGRAM.agc): `INDEX DSPCNT(0o775) / CCS
/// DSPTAB(k 0o1022) / CCS DSPCNT(0o775) / TCF +? DSPSCAN-2(0o2030) / TCF
/// DSPLAY(0o2047)`. INDEX folds C(DSPCNT) into the first CCS k (class kept,
/// asserted). Both CCS legs test `se(C(cell))` (no writeback); the -0 arms
/// are culled by assert. DSPTAB negative: skips the second CCS AND the
/// loop-back TCF -> `TCF DSPLAY` Z 0o2047 (3 steps); DSPTAB zero: skips the
/// second CCS -> loop-back TCF Z 0o2030 (3); DSPTAB positive runs `CCS
/// DSPCNT`: + -> loop-back (4), 0 -> DSPLAY (4), negative -> two TCFs
/// skipped, the next-section word 0o000012 runs as a broken TC: Z 0o12, Q
/// parks own+1 = 0o2040 (4, sw-43 verbatim). Comanche VERBATIM.
#[must_use]
pub fn dspscan(dspcnt: u16, dsptab: u16, q: u16) -> DspscanOut {
    assert!(dspcnt < 0o0756, "DSPSCAN INDEX fold must keep the CCS class nibble");
    assert!(dspcnt != 0o77777 && dsptab != 0o77777, "DSPSCAN -0 arms culled (walks past root)");
    let (a, skip) = ccs4_cell(dsptab);
    if skip == 2 {
        return DspscanOut { a, q, z: 0o2047, steps: 3 };
    }
    if skip == 1 {
        return DspscanOut { a, q, z: 0o2030, steps: 3 };
    }
    let (a, skip2) = ccs4_cell(dspcnt);
    assert!(
        skip2 <= 1,
        "DSPSCAN DSPCNT negative arm needs raw >= 0o40000, but that value is also
         the INDEX offset and re-decodes the folded CCS word (class cull)"
    );
    if skip2 == 0 {
        DspscanOut { a, q, z: 0o2030, steps: 4 }
    } else {
        DspscanOut { a, q, z: 0o2047, steps: 4 }
    }
}

/// Output of [`p71nowq`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct P71nowqOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub l: u16,
    pub steps: u8,
}

/// `P71NOW?` @b21:0o2043 (P70-P71.agc): `CS MODREG(0o1010) / AD 1DEC71(word
/// k 0o2104, windowed ROM read LIVE) / EXTEND / BZF LANDISP(0o2145) /
/// EXTEND / READ CHAN30 / COM / TS L / MASK BIT4(pool 0o4750) / CCS A / TCF
/// P71A(0o2073)`. ragc `ad` reads via the 12-bit kaddr (1DEC71 window cell
/// word LIVE). EXT BZF taken leg: 4 steps, Z 0o2145. Fall: ragc CHAN30 is
/// HARDWIRED 0o77777 (write_io invisible — io.read returns all-ones, sw-35
/// class): A := se(0x7FFF) then `write_s16(REG_A, ..)` lands A = 0x3FFF;
/// COM A := ^A RAW (sw-60) = 0xC000 — MASK BIT4 (0o10) yields 0, so the CCS
/// takes ONLY its zero arm: TCF P71A is skipped FREE, Z parks on the
/// next-section cell 0o2056 (10 steps). The TS L clamp is unarmed at 0xC000
/// (asserted); store is plain `wr15(0xC000)` = 0o040000. The BIT4-set arm
/// is structurally DEAD in ragc (asserted) — unlike the PAL intent.
/// COMANCHE-ABSENT.
#[must_use]
pub fn p71nowq(
    modreg: u16,
    dec71_rom: u16,
    bit4_pool: u16,
    q: u16,
    l_landisp: u16,
) -> P71nowqOut {
    let a = ad_cell(cs_cell(modreg), dec71_rom);
    if bzf_raw(a) {
        return P71nowqOut { a, q, z: l_landisp, l: 0, steps: 4 };
    }
    let a = !0x3FFF; // EXT READ ch30 hardwired -> A = 0x3FFF; COM = ^A raw
    let (a, lstore, armed) = ts_cell(a);
    assert!(!armed, "P71NOW? TS L clamp unarmed at 0xC000");
    let a = mask15e(a, bit4_pool);
    assert!(a < 0x4000, "P71NOW? negative CCS arm unreachable (BIT4 small)");
    let (a, skip) = ccs4(a);
    assert_eq!(skip, 1, "P71NOW? BIT4-set arm dead: ragc CHAN30 all-ones");
    P71nowqOut { a, q, z: 0o2056, l: lstore, steps: 10 }
}

/// Output of [`vsc1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vsc1Out {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub buf: u16,
    pub buf1: u16,
    pub fbank: u16,
    pub bb: u16,
    pub steps: u8,
}

/// `V/SC1` @b3:0o3635 (INTERPRETER.agc): `DXCH BUF / CAF ZERO(pool 0o4755,
/// plain CA) / TS FBANK(cell 0o4) / TCF V/SC2(0o2654)`. `DXCH BUF` word
/// 0o52131 pairs (0o130, 0o131) via `get_kaddr_ram()-1` (sw-12/sw-18):
/// A <-> C(0o130), L <-> C(0o131) through [`dxch_pair`]. CAF ZERO leaves A
/// = se(live pool) = 0 so the TS clamp is unarmed (asserted). `TS FBANK`
/// stores wr15(0) = 0 and MOVES the window: cell 0o4 reads 0, BB cell 0o6
/// re-encodes to `(0 & 0x7C00) | (ebank & 7)` (sw-12/sw-47). The TCF lands
/// the raw 0o2654 pin (post-move V/SC2 cell NEVER read). 4 steps. Comanche
/// VERBATIM.
#[must_use]
pub fn vsc1(
    a_seed: u16,
    l_raw: u16,
    buf: u16,
    buf1: u16,
    zero_pool: u16,
    q: u16,
    ebank: u16,
) -> Vsc1Out {
    let (a1, l1, b0, b1) = dxch_pair(a_seed, l_raw, buf, buf1);
    let a2 = ca_cell(zero_pool);
    let (a, st4, armed) = ts_cell(a2);
    assert!(!armed, "V/SC1 CAF ZERO (A=0) cannot arm the TS clamp");
    let _ = st4;
    Vsc1Out {
        a,
        l: l1,
        q,
        z: 0o2654,
        buf: b0,
        buf1: b1,
        fbank: 0,
        bb: ebank & 7,
        steps: 4,
    }
}


// ---------------------------------------------------------------------------
// --- sw-65 real-logic tier batch 34 (sweep65) ------------------------------
// MP/DCA tier: the GTSFOUT template (mp_pair / dxch_pair / fold_idx) reused.
// Engine facts this batch: ragc `read_io(1)` is CHANNEL_L — `ROR LCHAN`
// (SETISSW) ORs the LIVE L register into A, and the harness `write_io(1, v)`
// lands in io_mem while the engine reads the register: the io_mem seed is
// DEAD, feed the MP lower half through L. INDEX cell-arm offset is the RAW
// memory read (`read(k)`, no se). `get_kaddr_ram` on QXCH/LXCH words strips
// bit 11 of the full k field: QXCH RTRN (word 0o023465, RTRN = 0o3465)
// lands on era cell 0o1465 (0o3465 & 0o1777), visible era store.
// ---------------------------------------------------------------------------

/// Output of [`gtsfin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GtsfinOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// C(SFTEMP1 0o123) after the DXCH store.
    pub st123: u16,
    /// C(SFTEMP1+1 0o124) after the DXCH store.
    pub st124: u16,
    /// Windowed DCA low pair cell (fold-dependent, harness-asserted).
    pub cell: usize,
    pub steps: u8,
}

/// `GTSFIN` @b42:0o2147 (PINBALL_NOUN_TABLES.agc): `DXCH SFTEMP1 / EXTEND /
/// INDEX A / DCA SFINTAB / TCF SFCOM`. SFTEMP1 pair 0o123/0o124 is erasable
/// RAM (both stores visible). The DXCH-swapped A is the INDEX offset onto
/// the windowed SFINTAB pair (0o2464+idx, 0o2465+idx, live b42 ROM reads).
/// TCF raw-lands 0o2145, no Q park. 5 steps. Comanche055 VERBATIM (shared,
/// full-section diff).
#[must_use]
pub fn gtsfin(
    a_seed: u16,
    l_raw: u16,
    sf123: u16,
    sf124: u16,
    w_lo: u16,
    w_hi: u16,
    q: u16,
) -> GtsfinOut {
    // DXCH pair (0o123, 0o124): A <-> C(0o123), L <-> C(0o124).
    let a1 = rd15(sf123);
    let fold = fold_idx(0o032465, a1);
    let k = fold & 0o7777;
    assert!(
        k >= 0o2465 && k - 0o2465 == (a1 & 0o7777) && a1 < 0o1313,
        "GTSFIN fold class stability / windowed DCA pair range"
    );
    GtsfinOut {
        a: rd15(w_lo),                    // DCA: A := read_s16(k-1)
        l: wr15(rd15(w_hi)),              // DCA: L := C(k) through the oc port
        q,                                // TCF never parks
        z: 0o2145,
        st123: wr15(a_seed),
        st124: wr15(l_view_of(l_raw)),
        cell: (k - 1) as usize,
        steps: 5,
    }
}

/// Output of [`setissw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetisswOut {
    pub a: u16,
    /// C(REG_L): the MP lower half — nothing later touches L.
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SETISSW` @b6:0o2703 (T4RUPT_PROGRAM.agc): `CAF OCT15 / MASK IMODES30 /
/// EXT MP BIT10 / CA IMODES30 / EXT ROR LCHAN / COM / MASK OCT15000 / CCS A
/// / TCF ISSWON`. ragc ROR channel 1 = the L register (CHANNEL_L), so the MP
/// lower half flows back into A; the harness io_mem[1] seed is DEAD. MP
/// upper half is overwritten by the CA — only the lower half (L) survives.
/// The OCT15000 pool word 0o15000 has bit 14 clear, so the MASK output is
/// always in the positive CCS band — the negative CCS arm is structurally
/// DEAD (sw-63 family) and the zero arm runs on into ISSWOFF (out of root):
/// assert-restricted per the sw-58 rule. Positive CCS: A := A-1, TCF lands
/// 0o2726 (ISSWON pinned, never executed). 11 steps. Comanche055 VERBATIM
/// (shared, full-section diff).
#[must_use]
pub fn setissw(im30: u16, oct15w: u16, bit10w: u16, oct15000w: u16, q: u16) -> SetisswOut {
    let a1 = ca_cell(oct15w);
    let a2 = mask15e(a1, im30);
    let (mp_a, mp_l) = mp_pair(a2, bit10w);
    let _ = mp_a; // A after MP is dead: the next CA replaces it
    let a4 = rd15(im30); // CA IMODES30
    // EXT ROR LCHAN: A := se((oc(A) & 0o77777) | io) with io = read_io(1) =
    // the L register raw (mp_l is already a 15-bit stored word).
    let a5 = rd15((overflow_correction(a4) & 0o77777 | mp_l) & 0o77777);
    let a6 = !a5 & 0xFFFF; // COM = CS A
    let a7 = mask15e(a6, oct15000w);
    assert!(a7 != 0, "SETISSW CCS-A zero arm falls through into ISSWOFF (out of root)");
    SetisswOut { a: a7 - 1, l: mp_l, q, z: 0o2726, steps: 11 }
}

/// Output of [`onenetmin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnenetminOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// Era cell the INDEX-folded MP reads (harness-asserted).
    pub cell: usize,
    pub steps: u8,
}

/// `1/NETMIN` @b20:0o3724 (AOSTASK_AND_AOSJOB.agc): `CA ANET / EXTEND /
/// INDEX -SIGNAOS / MP 1/ACOSTT+1`. The INDEX cell arm reads C(0o164) RAW
/// (ragc `read(k)`, no sign extend); the fold moves the MP operand onto era
/// cell 0o130+idx. The root ENDS on the MP: ragc write_dp(REG_A, res) puts
/// the product upper through `write_s15` into A and the lower into L, both
/// observable; Z parks on the fall-through cell 0o3730 (DO1/NET+ head,
/// pinned, never executed). 4 steps. COMANCHE-ABSENT.
#[must_use]
pub fn onenetmin(anet: u16, signaos: u16, acostt: u16, q: u16) -> OnenetminOut {
    let a1 = rd15(anet);
    let idx = signaos & 0o77777; // raw INDEX cell read
    let fold = fold_idx(0o070130, idx);
    let k = fold & 0o7777;
    assert!(
        k >= 0o130 && k - 0o130 == idx && k < 0o2000,
        "1/NETMIN fold class stability / era MP operand"
    );
    let (a, l) = mp_pair(a1, acostt);
    OnenetminOut { a, l, q, z: 0o3730, cell: k as usize, steps: 4 }
}

/// Output of [`comptgo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComptgoOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// C(RTRN era alias 0o1465) after the QXCH store.
    pub st1465: u16,
    /// C(DISPDEX 0o1162) after the TS store.
    pub st1162: u16,
    pub steps: u8,
}

/// `COMPTGO` @b35:0o2437 (P32-P35,_P72-P75.agc): `EXTEND / QXCH RTRN / CAF
/// ZERO / TS DISPDEX / CAF BIT2 / INHINT / TC WAITLIST`. QXCH word 0o023465
/// (RTRN = 0o3465): ragc get_kaddr_ram strips bit 11 — the swap lands on era
/// cell 0o1465 (visible). TC raw-lands 0o5203 and parks Q := own+1 = 0o2446
/// (octal adjacency, entry 0o2437 + word 6 = own 0o2445). 7 steps.
/// The dead tail (2CADR data / TC 2PHSCHNG) is another caller's entry.
/// Comanche055 DIFFERS (CM body: QXCH PHSPRDT6 / TC UPFLAG chain).
#[must_use]
pub fn comptgo(rtrn: u16, q_seed: u16, zero_w: u16, bit2_w: u16, l_seed: u16) -> ComptgoOut {
    let q = rd15(rtrn); // QXCH: Q := read_s16(0o1465)
    let st1465 = wr15(q_seed); // C(0o1465) := oc(Q_old)
    let a1 = ca_cell(zero_w);
    let (a2, st, armed) = ts_cell(a1);
    assert!(!armed, "COMPTGO CAF ZERO (A=0) cannot arm the TS clamp");
    let _ = a2;
    let a = ca_cell(bit2_w);
    ComptgoOut {
        a,
        l: l_seed, // QXCH touches Q, not L
        q: 0o2446, // TC park own+1
        z: 0o5203,
        st1465,
        st1162: st,
        steps: 7,
    }
}

/// Output of [`bufplus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufplusOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// C(0o133) after the DXCH stores.
    pub st133: u16,
    /// C(0o134) after the DXCH stores.
    pub st134: u16,
    pub steps: u8,
}

/// `/BUF+` @b0:0o2721 (INTERPRETER.agc): `EXTEND / DCA BUF / DXCH BUF2 /
/// TCF /NORM`. DCA BUF (word k 0o131) reads the bias pair (0o130, 0o131):
/// L := C(0o131), A := C(0o130). DXCH BUF2 (word 0o134) swaps the pair
/// (0o133, 0o134): L <-> C(0o134), A <-> C(0o133) — C(0o133) receives the
/// DCA-loaded A. TCF raw-lands 0o2732, no park. 4 steps. Comanche055
/// VERBATIM (shared, full-section diff; Luminary INTERPRETER machinery).
#[must_use]
pub fn bufplus(b130: u16, b131: u16, b133: u16, b134: u16, q: u16) -> BufplusOut {
    let a1 = rd15(b130); // DCA: A := read_s16(0o130)
    let l1 = wr15(rd15(b131)); // DCA: L := C(0o131) through the oc port
    let a = rd15(b133); // DXCH: A <- C(0o133)
    let l = wr15(rd15(b134)); // DXCH: L <- C(0o134)
    BufplusOut {
        a,
        l,
        q,
        z: 0o2732,
        st133: wr15(a1),
        st134: wr15(l_view_of(l1)),
        steps: 4,
    }
}

/// Output of [`mkvacfnd`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MkvacfndOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// C(MARKSTAT 0o1307): the AD-TWO result stored low-bias-9.
    pub st1307: u16,
    /// VACUSE cell the folded TS zeros (harness-asserted).
    pub vacuse: usize,
    pub stvac: u16,
    pub steps: u8,
}

/// `MKVACFND` @b7:0o2031 (AOTMARK.agc): `AD TWO / TS MARKSTAT / CAF ZERO /
/// INDEX MARKSTAT / TS 0 -1 / CAF PRIO15 / TC FINDVAC`. AD TWO reads the
/// pool TWO word 0o4752 (plain AD, no store). The TS MARKSTAT store is the
/// live INDEX offset (the seed is dead, sw-36); the folded TS word
/// 0o053777+offset lands (via the 11-bit get_kaddr_ram) on VACUSE cell
/// (via the 11-bit get_kaddr_ram) on VACUSE cell offset-1. Assert-restricted
/// to stored values 1..=0o20 (TS class nibble stability + era range +
/// clamp-free). TC raw-lands 0o5105, parks own+1 = 0o2040. 7 steps.
/// Comanche055 DIFFERS (CM head has the CHECKMM/MM-guard preamble).
#[must_use]
pub fn mkvacfnd(a_seed: u16, two_w: u16, zero_w: u16, prio15_w: u16, l: u16) -> MkvacfndOut {
    let a1 = ad_cell(a_seed, two_w);
    let st1307 = wr15(a1);
    assert!(
        st1307 >= 1 && st1307 <= 0o20,
        "MKVACFND fold class stability / clamp-free VAC adr range"
    );
    let a3 = ca_cell(zero_w); // CAF ZERO — clamp-free TS
    let (a4, stvac, armed) = ts_cell(a3);
    assert!(!armed, "MKVACFND CAF ZERO cannot arm the folded TS clamp");
    let _ = a4;
    let vacuse = ((0o3777 + st1307) & 0o1777) as usize;
    let a = ca_cell(prio15_w);
    MkvacfndOut { a, l, q: 0o2040, z: 0o5105, st1307, vacuse, stvac, steps: 7 }
}

/// Output of [`dynmdisp`] / [`r59ret`] (same shape family).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BzfRetOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DYNMDISP` @b36:0o3365 (P40-P47.agc): `CA DISPDEX / EXTEND / BZMF
/// ENDOFJOB / TC INTPRET`. ragc BZMF branches unless 0 < A_raw < 0x8000, so
/// A = 0, A >= 0x8000 (seed 0o77777 -> 0xFFFF) take, positive falls through.
/// Taken: raw-land 0o5155, no park, 3 steps. Fall: TC raw-lands 0o6042, Q
/// parks own+1 = 0o3371, 4 steps. COMANCHE-ABSENT.
#[must_use]
pub fn dynmdisp(dispdex: u16, q: u16) -> BzfRetOut {
    let a = rd15(dispdex);
    let taken = !(a > 0 && a < 0x8000);
    if taken {
        BzfRetOut { a, q, z: 0o5155, steps: 3 }
    } else {
        BzfRetOut { a, q: 0o3371, z: 0o6042, steps: 4 }
    }
}

/// `R59RET` @b15:0o3037 (P51-P53.agc): `CA STARIND / EXTEND / BZF ASTAR /
/// TC PHASCHNG`. ragc extended BZF branches on raw A = 0 or 0xFFFF. Taken:
/// raw-land 0o3052, 3 steps. Fall: TC raw-lands 0o5353, Q parks 0o3043,
/// 4 steps. COMANCHE-ABSENT.
#[must_use]
pub fn r59ret(starind: u16, q: u16) -> BzfRetOut {
    let a = rd15(starind);
    let taken = a == 0 || a == 0xFFFF;
    if taken {
        BzfRetOut { a, q, z: 0o3052, steps: 3 }
    } else {
        BzfRetOut { a, q: 0o3043, z: 0o5353, steps: 4 }
    }
}

// --- sw-66 real-logic tier batch 35 (sweep66) ------------------------------

/// Output of [`itseven`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItsevenOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    /// C(GOLOC+2 era 0o707) after the TS.
    pub st707: u16,
    /// C(POINTER era 0o156) after the TS.
    pub st156: u16,
    /// Era cell the INDEX-folded CA reads (harness-asserted).
    pub cell: usize,
    pub steps: u8,
}

/// `ITSEVEN` @b1:0o3753 (RESTARTS_ROUTINE.agc): `CA TEMPSWCH / TS GOLOC+2 /
/// NDX TEMP2G / CA SIZETAB / AD TEMPPHS x3 / TS POINTER / TCF CONTBL2`.
/// The INDEX cell arm folds the CA word k linearly onto window cell
/// 0o2002+idx (live rope word, harness-fed). CA-fed A has bit15==bit14, so
/// the GOLOC+2 TS clamp is structurally UNARMABLE (sw-30); the POINTER TS
/// sees the RAW end-around AD chain — the band-10 arm clamps A to -2, skips
/// the TCF (root ends at TS step, Z = own+2 = 0o3764, 8 steps, RESET22),
/// storing wr15(pre-clamp). Normal leg: 9 steps, TCF lands 0o3666 pinned.
/// COMANCHE-ABSENT.
#[must_use]
pub fn itseven(tempswch: u16, temp2g: u16, tempphs: u16, sizetabw: u16, q: u16) -> ItsevenOut {
    let a1 = ca_cell(tempswch);
    assert!(
        a1 & 0xC000 != 0x4000 && a1 & 0xC000 != 0x8000,
        "ITSEVEN CA-fed A has bit15==bit14: GOLOC+2 TS clamp unarmable"
    );
    let st707 = wr15(a1);
    let fold = fold_idx(0o032002, temp2g);
    let k = fold & 0o7777;
    assert!(
        (k as u32) == ((0o2002 + temp2g as u32) & 0o7777),
        "ITSEVEN INDEX fold class stability on the CA word"
    );
    let mut a3 = rd15(sizetabw);
    a3 = s16a(a3, rd15(tempphs));
    a3 = s16a(a3, rd15(tempphs));
    a3 = s16a(a3, rd15(tempphs));
    let st156 = wr15(a3);
    match ts_ovf(a3) {
        Some(a) => ItsevenOut { a, q, z: 0o3764, st707, st156, cell: k as usize, steps: 8 },
        None => ItsevenOut { a: a3, q, z: 0o3666, st707, st156, cell: k as usize, steps: 9 },
    }
}

/// Output of [`itswtlst`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItswtlstOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    /// C(GOLOC+1 era 0o706) after the TS.
    pub st706: u16,
    /// Era cell the INDEX-folded CA reads (harness-asserted).
    pub cell: usize,
    pub steps: u8,
}

/// `ITSWTLST` @b1:0o3742 (RESTARTS_ROUTINE.agc): `CS GOLOC+1 / TS GOLOC+1 /
/// NDX POINTER / CA PRDTTAB / TCF TIMETEST`. CS-fed A (bit15==bit14) makes
/// the TS clamp unarmable; the store is wr15 of the complement. The INDEX
/// folds the CA word linearly onto window cell 0o2000+idx (live rope,
/// harness-fed); the TCF is NOT folded (one-shot pending) and lands raw
/// 0o3575, pinned. 5 steps. COMANCHE-ABSENT.
#[must_use]
pub fn itswtlst(goloc1: u16, pointer: u16, prdttabw: u16, q: u16) -> ItswtlstOut {
    let a1 = cs_cell(goloc1);
    let st706 = wr15(a1);
    let fold = fold_idx(0o032000, pointer);
    let k = fold & 0o7777;
    assert!(
        (k as u32) == ((0o2000 + pointer as u32) & 0o7777),
        "ITSWTLST INDEX fold class stability on the CA word"
    );
    let a = rd15(prdttabw);
    ItswtlstOut { a, q, z: 0o3575, st706, cell: k as usize, steps: 5 }
}

/// Output of [`oponly`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OponlyOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `OPONLY` @b6:0o2347 (T4RUPT_PROGRAM.agc): `CAF BIT4 / EXTEND / RAND
/// CHAN12 / CCS A / TCF C33TEST / CAF IMUSEBIT / MASK FLAGWRD0 / CCS A /
/// TCF C33TEST / TC CAGESUB2`. ch field is the OCTAL 0o12 (io_mem, no
/// writeback on the ext-RAND arm, sw-49 form). The ext-RAND output is the
/// MASK se-image, so the only CCS arms are zero (skip TCF) and positive
/// (A-1) — negative structurally unarmable (sw-63). Head positive: 5 steps,
/// Z 0o2374. Head zero + second positive: 8 steps, Z 0o2374, A := A5-1.
/// Both zero: 8 steps, TC parks Q := own+1 = 0o2361 and lands 0o2746.
/// COMANCHE-ABSENT.
#[must_use]
pub fn oponly(bit4w: u16, imusew: u16, flagwrdo: u16, ch12: u16, q: u16) -> OponlyOut {
    let a1 = ca_cell(bit4w);
    let a2 = mask15e(a1, ch12);
    assert!(a2 & 0x8000 == 0, "OPONLY ext-RAND se-image: negative CCS arm unarmable");
    if a2 != 0 {
        return OponlyOut { a: a2 - 1, q, z: 0o2374, steps: 5 };
    }
    let a4 = ca_cell(imusew);
    assert!(a4 < 0o4000, "OPONLY live IMUSEBIT pool keeps A5 in the positive band");
    let a5 = mask15e(a4, flagwrdo);
    assert!(a5 & 0x8000 == 0, "OPONLY MASK se-image: negative CCS arm unarmable");
    if a5 != 0 {
        return OponlyOut { a: a5 - 1, q, z: 0o2374, steps: 8 };
    }
    OponlyOut { a: 0, q: 0o2361, z: 0o2746, steps: 8 }
}

/// Output of [`norrgmon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NorrgmonOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    /// C(io ch 0o12) after the ext-WOR writeback (sw-49 accumulate form).
    pub ch12: u16,
    pub steps: u8,
}

/// `NORRGMON` @b6:0o3126 (T4RUPT_PROGRAM.agc): `CA RADMODES / MASK AUTOMBIT /
/// CCS A / NOOP / EXTEND / WOR CHAN12 / TCF ENDRRMON`. The PAL NOOP word
/// 0o013132 is a TCF own+1 (ragc runs it as its own step). MASK pool output
/// is the se-image with pool word 0o00002: only zero/positive CCS arms.
/// Positive: 7 steps (NOOP runs). Zero: skips the NOOP — 6 steps, same
/// landing. EXT WOR ch OCTAL 12: A := se(oc(A) | (ch & 0o77777)) and the
/// value writes back through io_mem (visible). Final TCF lands 0o3140
/// pinned. COMANCHE-ABSENT.
#[must_use]
pub fn norrgmon(radmodes: u16, autombitw: u16, ch12: u16, q: u16) -> NorrgmonOut {
    let a1 = ca_cell(radmodes);
    let a2 = mask15e(a1, autombitw);
    assert!(a2 & 0x8000 == 0, "NORRGMON MASK se-image with small pool word: no negative arm");
    let (a3, steps) = if a2 == 0 { (0u16, 6u8) } else { (a2 - 1, 7) };
    let a4 = sign_extend((overflow_correction(a3) & 0o77777) | (ch12 & 0o77777));
    let chf = (overflow_correction(a3) | (ch12 & 0o77777)) & 0x7FFF;
    NorrgmonOut { a: a4, q, z: 0o3140, ch12: chf, steps }
}

/// Output of [`lunsfchk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunsfchkOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `LUNSFCHK` @b24:0o2670 (P20-P25.agc): `CS FLAGWRD8 / MASK SURFFBIT /
/// CCS A / INCR Q / TC Q`. MASK pool output se-image, pool 0o00200: only
/// zero/positive arms. Positive: INCR Q runs (ragc incr on the Q register),
/// 5 steps; zero skips it, 4 steps. The final `TC Q` (word 0o000002) parks
/// Q := own+1 = 0o2675 and raw-lands Z = 2 (sw-37 register-cell rule) — the
/// seeded Q is DEAD, overwritten by the park. Negative CCS/-0 arms are
/// structurally unarmable through the pool mask (sw-63). COMANCHE-ABSENT.
#[must_use]
pub fn lunsfchk(flagw8: u16, surffbitw: u16, q: u16) -> LunsfchkOut {
    let a1 = cs_cell(flagw8);
    let a2 = mask15e(a1, surffbitw);
    assert!(a2 & 0x8000 == 0, "LUNSFCHK MASK se-image with pool 0o200: no negative/-0 arms");
    if a2 == 0 {
        return LunsfchkOut { a: 0, q: 0o2675, z: 2, steps: 4 };
    }
    let _ = ragc_incr(q); // INCR Q runs but the Q value dies in the TC park
    LunsfchkOut { a: a2 - 1, q: 0o2675, z: 2, steps: 5 }
}

/// Output of [`jamproc`] / [`jamterm`] (shared body, different pool words).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JamOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    /// C(REQRET era 0o1012) after the TS.
    pub st1012: u16,
    /// C(DSPCOUNT era 0o776) after the TS.
    pub st776: u16,
    pub steps: u8,
}

/// `JAMPROC` @b2:0o4243 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc): `CAF
/// PINSUPBT / EXTEND / WRITE SUPERBNK / CAF 33DEC / TS REQRET / CS VD1 /
/// TS DSPCOUNT / TC POSTJUMP`. TS word 0o055012 targets era cell 0o1012
/// (11-bit k, NOT 0o12). The ext-WRITE superbank side effect is invisible
/// inside the root (fixed-bank window untouched). CA/CS-fed TS clamps are
/// unarmable (sw-30). TC parks Q := own+1 = 0o4253 (octal adjacency), raw
/// lands fixed 0o4635 pinned. 8 steps. COMANCHE-ABSENT.
#[must_use]
pub fn jamproc(pinsupbt: u16, dec33w: u16, vd1w: u16, q: u16) -> JamOut {
    jam_body(pinsupbt, dec33w, vd1w, q, 0o4253)
}

/// `JAMTERM` @b2:0o4231 (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc): identical
/// body to [`jamproc`] with `CAF 34DEC` (pool 0o4242) and TC own 0o4240
/// parking Q := 0o4241. COMANCHE-ABSENT.
#[must_use]
pub fn jamterm(pinsupbt: u16, dec34w: u16, vd1w: u16, q: u16) -> JamOut {
    jam_body(pinsupbt, dec34w, vd1w, q, 0o4241)
}

fn jam_body(pinsupbt: u16, decw: u16, vd1w: u16, _q: u16, park: u16) -> JamOut {
    let a1 = ca_cell(pinsupbt);
    assert!(ts_ovf(a1).is_none(), "JAM CAF-fed A has bit15==bit14: TS clamp unarmable");
    let a2 = ca_cell(decw);
    assert!(ts_ovf(a2).is_none(), "JAM CAF-fed A has bit15==bit14: TS clamp unarmable");
    let st1012 = wr15(a2);
    let a3 = cs_cell(vd1w);
    assert!(ts_ovf(a3).is_none(), "JAM CS-fed A has bit15==bit14: TS clamp unarmable");
    let st776 = wr15(a3);
    JamOut { a: a3, q: park, z: 0o4635, st1012, st776, steps: 8 }
}


/// Output of [`drfdb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrfdbOut {
    pub a: u16,
    /// A seen by TS #5..#9 (pre-clamp sum, or clamped value after TS #5).
    pub a_mid: u16,
    pub q: u16,
    pub z: u16,
    /// C(0o1600) group after the four DBVAL stores (all equal).
    pub st_fire: u16,
    /// C(0o1602)/C(0o1622)/C(0o1623) COASTDB stores (None cell = skipped).
    pub st_coast: u16,
    pub st_coast1: u16,
    pub st_dist: u16,
    pub clamp: bool,
    pub steps: u8,
}

/// `DRFDB` @b20:0o3656 (AOSTASK_AND_AOSJOB.agc): `CA DBVAL1 / TS x4 (word-k
/// cells 0o1600,1601,1620,1621 — symtab 0o3200 is a DEAD label view, word
/// truth) / AD FLAT / TS x4 (0o1602,1603,1622,1623) / CAF ZERO / TS x4
/// (0o1604,1605,1624,1625)`. Straight-line 15 words. The AD-fed TS #5
/// clamps when the end-around sum lands in raw band 01/10: store stays
/// wr15(pre-clamp RAW A), A := +1/-2, and TS #6 (cell 0o1603, stays seed)
/// is skipped FREE (sw-66 skip-not-a-step): 14 executed, fall-through
/// continues, Z = 0o3675. CA-fed band-11 se
/// image never clamps at TS #1 (sw-17). Fall land 0o3675 (word 0o000004
/// pinned, never run). COMANCHE-ABSENT.
#[must_use]
pub fn drfdb(dbval1: u16, flatw: u16, q: u16) -> DrfdbOut {
    let a1 = ca_cell(dbval1);
    assert!(ts_ovf(a1).is_none(), "DRFDB CA-fed A is a band-11/00 se image: TS #1 clamp unarmable");
    let fire = wr15(a1);
    let a2 = s16a(a1, rd15(flatw));
    match ts_ovf(a2) {
        Some(clamped) => DrfdbOut {
            a: 0, // CAF ZERO runs after the clamp: final A is 0 either way
            a_mid: clamped,
            q,
            z: 0o3675,
            st_fire: fire,
            st_coast: wr15(a2),
            st_coast1: 0, // cell 0o1603 skipped: seed DEAD, not modelled
            st_dist: wr15(0),
            clamp: true,
            steps: 14,
        },
        None => DrfdbOut {
            a: 0,
            a_mid: a2,
            q,
            z: 0o3675,
            st_fire: fire,
            st_coast: wr15(a2),
            st_coast1: wr15(a2),
            st_dist: wr15(0),
            clamp: false,
            steps: 15,
        },
    }
}

/// Output of [`packoptn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackoptnOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub st1143: u16,
    pub st1144: u16,
    pub st1145: u16,
    pub steps: u8,
}

/// `PACKOPTN` @b15:0o3374 (P51-P53.agc): `CAF ZERO / TS OPTION1+1 / TS
/// OPTION1+2 / CAF REFSMBIT / MASK FLAGWRD3 / CCS A / CAF BIT7 / ADS
/// OPTION1+2 / CAF ATTFLBIT / MASK FLAGWRD6 / CCS A / CAF BIT4 / ADS
/// OPTION1+2 / CAF BIT4 / TS OPTION1`. The ADS words are the ADRES class-2
/// 0o27xxx family: k 0o7145 through the 11-bit RAM mask -> cell 0o1145.
/// The early TS OPTION1+2 makes the OPTION1+2 seed DEAD. Pool words are
/// small-bit se images (REFSMBIT 0o10000): MASK output < 0o4000, CCS
/// negative/-0 arms unarmable (sw-63). A CCS zero arm skips its CAF FREE
/// (no step, ADS then adds 0): steps = 15 - skips. Fall land 0o3413 (word
/// 0o033634 pinned). COMANCHE-ABSENT.
#[must_use]
pub fn packoptn(f3: u16, f6: u16, refsmw: u16, bit7w: u16, attflw: u16, bit4w: u16, q: u16) -> PackoptnOut {
    let mut st1145 = 0u16; // TS OPTION1+2 after CAF ZERO: seed DEAD
    let a1 = ca_cell(refsmw);
    let a2 = mask15e(a1, f3);
    assert!(a2 & 0x8000 == 0, "PACKOPTN MASK se-image: no negative arm");
    let mut steps = 15u8;
    if a2 == 0 {
        steps -= 1;
        st1145 = wr15(s16a(0, rd15(st1145)));
    } else {
        st1145 = wr15(s16a(ca_cell(bit7w), rd15(st1145)));
    }
    let a5 = ca_cell(attflw);
    let a6 = mask15e(a5, f6);
    assert!(a6 & 0x8000 == 0, "PACKOPTN MASK2 se-image: no negative arm");
    if a6 == 0 {
        steps -= 1;
        st1145 = wr15(s16a(0, rd15(st1145)));
    } else {
        st1145 = wr15(s16a(ca_cell(bit4w), rd15(st1145)));
    }
    let a9 = ca_cell(bit4w);
    PackoptnOut { a: a9, q, z: 0o3413, st1143: wr15(a9), st1144: 0, st1145, steps }
}

/// Output of [`sparcsin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SparcsinOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub st_tem1: u16,
    pub steps: u8,
}

/// `SPARCSIN` @b30:0o3664 (FINDCDUW_-_GUIDAP_INTERFACE.agc): head `TS SR /
/// TCF +4` — ragc TCF is UNCONDITIONAL, so the `INDEX A / CS LIMITS / TS SR`
/// clamp words are DEAD and the live body is the Horner poly `EXT MP A / TS
/// TEM1 / (EXT MP DPL9 / AD DPL7) / (EXT MP TEM1 / AD DPL5) / (EXT MP TEM1
/// / AD DPL3) / (EXT MP TEM1 / AD DPL1) / EXT MP SR / TC Q`. MP leaves (A :=
/// se(upper), L := lower) (write_dp/POLLEY template). MP A reads REG_A
/// through oc&0x7FFF. DPL cells 0o3717..0o3713 are bank-0o30 window ROM
/// (live rope reads). SR = era cell 0o21: the final `MP SR` reads the TS SR
/// store through the raw&0x7FFF memory port. TC Q raw-lands Z = 2, parks
/// Q := own+1 = 0o3713 (seeded Q DEAD). 20 steps (clamp trio dead under
/// the unconditional TCF). COMANCHE-ABSENT.
#[must_use]
pub fn sparcsin(a_seed: u16, dpl9: u16, dpl7: u16, dpl5: u16, dpl3: u16, dpl1: u16, q: u16) -> SparcsinOut {
    let _ = q; // seeded Q dies in the TC park
    assert!(a_seed & 0xC000 != 0x4000 && a_seed & 0xC000 != 0x8000,
        "SPARCSIN armed-TS leg (eats the TCF, revives the INDEX clamp trio) out of scope");
    // cell 0o21 is an edit-register-class cell: TS store re-encodes as
    // (oc(A) & 0x7FFF) >> 1 (engine readback, both probe vectors exact).
    let sr = (overflow_correction(a_seed) & 0x7FFF) >> 1;
    let (mut a, mut l) = mp_pair(a_seed, overflow_correction(a_seed) & 0x7FFF);
    let st_tem1 = wr15(a);
    let t = st_tem1 & 0x7FFF;
    (a, l) = mp_pair(a, dpl9);
    a = ad_cell(a, dpl7);
    (a, l) = mp_pair(a, t);
    a = ad_cell(a, dpl5);
    (a, l) = mp_pair(a, t);
    a = ad_cell(a, dpl3);
    (a, l) = mp_pair(a, t);
    a = ad_cell(a, dpl1);
    (a, l) = mp_pair(a, sr);
    SparcsinOut { a, l, q: 0o3713, z: 2, st_tem1, steps: 20 }
}

/// Output of [`needle11`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needle11Out {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub st1760: u16,
    pub st_rcs: u16,
    pub clamp: bool,
    pub steps: u8,
}

/// `NEEDLE11` @b20:0o2350 (DAPIDLER_PROGRAM.agc): `CS ZERO / TS x6 (word-k
/// cells 0o1760..1765 — symtab 0o3360 DEAD label view) / TS x3 onto CDU
/// command cells 0o50..52 (ragc 0o32..0o60 special window: stores
/// INVISIBLE, never asserted) / CS SIX / MASK RCSFLAGS / AD BIT2 / TS
/// RCSFLAGS / TCF RETNMORE`. CS SIX reads fixed cell 0o6245 (value 0o6)
/// through the full 12-bit get_kaddr. The TS clamp is STRUCTURALLY
/// unreachable: cs_cell(SIX) pins A to 0xFFF9, mask15e only ever emits a
/// sign-extended image of a subset of its bits {0,3..14} (bit14 set ->
/// band 11, clear -> <= 0o37771 band 00), and the +BIT2 (0o2) leg can never
/// carry into band 01/10. So the root is a single 15-step leg: TCF raw-
/// lands Z = 0o2456 (RETNMORE cell), Q untouched. COMANCHE: differs only
/// in the final leg (Comanche ends `TC Q`; Luminary `TCF RETNMORE`).
#[must_use]
pub fn needle11(zeroword: u16, sixw: u16, rcs: u16, bit2w: u16, q: u16) -> Needle11Out {
    let a1 = cs_cell(zeroword);
    let st1760 = wr15(a1);
    let a2 = cs_cell(sixw);
    let a3 = mask15e(a2, rcs);
    let a4 = s16a(a3, rd15(bit2w));
    assert!(ts_ovf(a4).is_none(), "NEEDLE11 band 00/11 invariant: TS clamp unreachable");
    Needle11Out { a: a4, q, z: 0o2456, st1760, st_rcs: wr15(a4), clamp: false, steps: 15 }
}

/// Output of [`setcoars`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetcoarsOut {
    pub a: u16,
    pub q: u16,
    pub z: u16,
    pub ch12: u16,
    pub ch14: u16,
    pub st1035: u16,
    pub st1300: u16,
    pub st1277: u16,
    pub steps: u8,
}

/// `SETCOARS` @b7:0o3135 (IMU_MODE_SWITCHING_ROUTINES.agc): `CAF BIT4 /
/// EXTEND / RAND CHAN12 / CCS A / TC Q / CS BIT6 / EXT WAND CHAN12 / CS
/// BIT10 / EXT WAND CHAN14 / CS ZERO / TS GYROCMD (era 0o47, INVISIBLE
/// window, not asserted) / CAF BIT4 / EXT WOR CHAN12 / CS DSPTAB+11D /
/// MASK OCT40010 (k 0o7200 full-12-bit raw index, live rope) / ADS
/// DSPTAB+11D / CS
/// IMODES33 / MASK BIT6 / ADS IMODES33 / CS IMODES30 / MASK BIT4 / ADS
/// IMODES30`. ext-RAND = mask15e with NO writeback; A = BIT4 pool word
/// (0o10) so arms are positive (TC Q exit: 5 steps, Z=2, Q parks 0o3142)
/// or zero (skip TC Q free, 24 steps). ext-WAND writes the AND (oc(A) &
/// (ch & 0x7FFF)) back through io_mem AND into A; the CS BIT10 between the
/// two WANDs overwrites A, so ch14's AND comes off cs(BIT10), not off the
/// ch12 WAND. ext-WOR writes (oc(A)|ch12_now) back; ch12/ch14 args are the
/// harness read_io READBACKS (chan14 masks seed bits: 0o77400 -> 0o77600
/// view? engine pin: 0o76400 after the AND). ADS = single-cell read+store
/// (sw-52; -0 cell operand edge excluded, sw-54). MASK legs are class-7
/// mask15 (A full pattern & se(cell)). ch12/ch14 = channel seeds == read-
/// backs in these vectors; CS = raw-15 invert (cs_raw, sw-67 pin). ADS = single-cell
/// read+store (sw-52). Fall land 0o3166 (0o044747 pinned). Negative/-0
/// RAND arms unarmable (small pool word). COMANCHE VERBATIM
/// (IMU_MODE_SWITCHING_ROUTINES.agc, 25 lines).
#[must_use]
pub fn setcoars(bit4w: u16, ch12: u16, ch14: u16, d1035: u16, im33: u16, im30: u16, octwin: u16, bit6w: u16, bit10w: u16, q: u16) -> SetcoarsOut {
    let a1 = ca_cell(bit4w);
    let a2 = mask15e(a1, ch12);
    assert!(a2 & 0x8000 == 0 && a2 <= bit4w, "SETCOARS ext-RAND of small BIT4 pool word: pos/zero arms only");
    if a2 != 0 {
        return SetcoarsOut { a: a2 - 1, q: 0o3142, z: 2, ch12, ch14, st1035: d1035, st1300: im33, st1277: im30, steps: 5 };
    }
    // ext WAND legs are accumulator-only (PAL WAND != WRT): ragc writes NO
    // channel back (engine: ch14 keeps its seed). Their A is overwritten by
    // the CAF BIT4 before the ext WOR, so they model to nothing visible.
    // ext WAND ch12: A := se(oc(A) & (ch12 & 0x7FFF)); ragc ALSO writes the
    // AND back through io_mem (sw-67 engine: vec4 ch14 0o77400 -> 0o76400).
    let n12 = (overflow_correction(cs_raw(bit6w)) & 0x7FFF) & (ch12 & 0x7FFF);
    // CS BIT10 overwrites A; ext WAND ch14 reads THAT, not the WAND1 output.
    let n14 = (overflow_correction(cs_raw(bit10w)) & 0x7FFF) & (ch14 & 0x7FFF);
    let _ = cs_raw(0); // CS ZERO feeds the invisible GYROCMD TS
    let nw = (overflow_correction(ca_cell(bit4w)) | n12) & 0x7FFF;
    let a7 = cs_raw(d1035);
    let a8 = mask15(a7, octwin);
    let (a9, st1035) = ads_cell(a8, d1035);
    let _ = a9;
    let b1 = cs_raw(im33);
    let b2 = mask15(b1, bit6w);
    let (b3, st1300) = ads_cell(b2, im33);
    let _ = b3;
    let c1 = cs_raw(im30);
    let c2 = mask15(c1, bit4w);
    let (cf, st1277) = ads_cell(c2, im30);
    SetcoarsOut { a: cf, q, z: 0o3166, ch12: nw, ch14: n14, st1035, st1300, st1277, steps: 24 }
}

// --- sw-68 size-15-30 tier batch 37 (sweep68) ------------------------------

/// Output of [`latfwdv`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatfwdvOut {
    pub a: u16, pub q: u16, pub l: u16, pub z: u16,
    pub st_ru1: u16, pub st_ru1b: u16, pub st_latvel: u16, pub st_forvel: u16,
    pub st_itemp6: u16, pub steps: u8,
}

/// `LATFWDV` (LANDING_ANALOG_DISPLAYS.agc, bank 0o21 @ 0o2561): rotate
/// (ITEMP4,ITEMP3) by AOG: two MP pairs summed into RUPTREG1, scaled by the
/// VELCONV window word, DDOUBL-ed into LATVEL / FORVEL, tail
/// `CS MAXVBITS / TS ITEMP6 / CAF ONE`, fall-through to the next section.
/// Straight-line 30 steps, no skips. RUPTREG1 and LATVEL/FORVEL seeds are
/// DEAD (every XCH writes before the following CA/ADS reload).
pub fn latfwdv(itemp4: u16, itemp3: u16, vhy: u16, vhz: u16,
               velconvw: u16, maxvw: u16, onew: u16, q: u16) -> LatfwdvOut {
    // lateral leg: ITEMP4*VHY -> RUPTREG1, + ITEMP3*VHZ, x VELCONV, DDOUBL
    let (a1, _l1) = mp_pair(rd15(itemp4), vhy);
    let ru1 = wr15(a1); // XCH RUPTREG1 store (A reload is dead: CA follows)
    let (a2, _l2) = mp_pair(rd15(itemp3), vhz);
    // ADS RUPTREG1: reads raw, WRITES BACK (engine probe: cell 0o070 final
    // carries the ADS sum -- the third MP's operand is the ADS value).
    let (a3, st_ru1) = ads_cell(a2, ru1 & 0x7FFF);
    let (a4, l4) = mp_pair(rd15(velconvw), st_ru1 & 0x7FFF);
    let (a5, l5) = das_doubl(a4, l4);
    let st_latvel = wr15(a5);
    // forward leg: ITEMP4*VHZ - ITEMP3*VHY (CS A), x VELCONV, DDOUBL
    let (b1, _m1) = mp_pair(rd15(itemp4), vhz);
    let ru1b = wr15(b1);
    let (b2, _m2) = mp_pair(rd15(itemp3), vhy);
    let b3 = !b2; // CS A: one's complement of the raw accumulator
    let (b4, st_ru1b) = ads_cell(b3, ru1b & 0x7FFF);
    let (b5, l5f) = mp_pair(rd15(velconvw), st_ru1b & 0x7FFF);
    let (b6, l6) = das_doubl(b5, l5f);
    let st_forvel = wr15(b6);
    // tail: CS MAXVBITS (window cell -> cs se-form), TS ITEMP6, CAF ONE
    let c1 = cs_cell(maxvw);
    assert!(ts_ovf(c1).is_none(), "LATFWDV tail TS clamp out of scope");
    let st_itemp6 = wr15(c1);
    let a = rd15(onew);
    LatfwdvOut { a, q, l: l6, z: 0o2617, st_ru1, st_ru1b, st_latvel, st_forvel, st_itemp6, steps: 30 }
}

/// Output of [`doit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoitOut {
    pub a: u16, pub q: u16, pub z: u16,
    pub st_pseudo55: u16, pub st_thrust: u16, // cell 0o55: 0o32..0o60 window, store INVISIBLE
    pub st_tthrot: u16,
    pub st_buf: u16, pub ch14: u16, pub steps: u8,
}

/// `DOIT` (THROTTLE_CONTROL_ROUTINES.agc, bank 0o31 @ 0o2251): copy
/// PIF+PIFPSET to PSEUDO55/THRUST, ext-WOR CHAN14, latch TIME1 into TTHROT,
/// seed BUF for P66 vs 2-s, then `EXT BZF FWCOMP` (taken: 15 steps, raw land
/// 0o2274) or fall to `TCF FWCOMP+1` (19 steps, land 0o2275). All landing
/// cells pinned, never executed.
pub fn doit(pif: u16, pifpset: u16, bit4w: u16, time1w: u16, thistpip1: u16,
            modreg: u16, dec66w: u16, piptime1: u16, foursecsw: u16,
            ch14_seed: u16, q: u16) -> DoitOut {
    let a0 = s16a(rd15(pif), rd15(pifpset)); // CA PIF / AD PIFPSET
    assert!(ts_ovf(a0).is_none(), "DOIT TS-PSEUDO55/THRUST clamp leg out of scope");
    let st_pseudo55 = wr15(a0);
    let st_thrust = wr15(a0);
    // CAF BIT4 / EXT WOR CHAN14 (io_mem accumulate form, sw-49/66)
    let a1 = rd15(bit4w);
    let w = (overflow_correction(a1) & 0x7FFF) | (ch14_seed & 0x7FFF);
    let a2 = sign_extend(w & 0o77777);
    let _ = a2;
    let ch14 = w & 0x7FFF;
    let a3 = rd15(time1w); // CA TIME1 (live timer-cell read)
    let st_tthrot = wr15(a3);
    let b0 = wr15(rd15(thistpip1)); // TS BUF (first seed)
    let _ = b0;
    let c0 = s16a(cs_cell(modreg), rd15(dec66w)); // CS MODREG / AD DEC66
    if c0 == 0 || c0 == 0xFFFF {
        // P66: BZF raw-lands 0o2274, BUF keeps THISTPIP+1
        DoitOut { a: c0, q, z: 0o2274, st_pseudo55, st_thrust, st_tthrot,
                  st_buf: wr15(rd15(thistpip1)), ch14, steps: 15 }
    } else {
        let d0 = rd15(piptime1);
        assert!(ts_ovf(d0).is_none(), "DOIT TS-BUF clamp leg out of scope");
        let st_buf = wr15(d0); // TS BUF overwrites the first seed
        let a4 = rd15(foursecsw);
        let _ = a4;
        DoitOut { a: a4, q, z: 0o2275, st_pseudo55, st_thrust, st_tthrot,
                  st_buf, ch14, steps: 19 }
    }
}

/// Output of [`justout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JustoutOut {
    pub a: u16, pub q: u16, pub z: u16,
    pub st_dapbools: u16, pub st_zero11: u16, pub st_rcsflags: u16, pub steps: u8,
}

/// `JUSTOUT` (P-AXIS_RCS_AUTOPILOT.agc, bank 0o16 @ 0o3155): seed DAPBOOLS,
/// zero 11 error/latch/counter cells, clear PQRBIT from RCSFLAGS
/// (`MASK`+`TS`), then `TC ZEROENBL` (raw land, Q parks own+1 = 0o3177).
/// The mask15e output keeps bands 00/11, so the TS clamp is structurally
/// unreachable and the RELINT tail beyond the TC never runs (18 steps).
pub fn justout(ourrcbitw: u16, dapbools: u16, zerow: u16, pqrw: u16,
               rcsflags: u16, q: u16) -> JustoutOut {
    let a0 = rd15(ourrcbitw);
    let (a1, st_dapbools) = ads_cell(a0, dapbools);
    let _ = a1;
    let a2 = rd15(zerow);
    let st_zero11 = wr15(a2); // one value into all 11 cells
    let a3 = rd15(pqrw);
    let a4 = mask15e(a3, rcsflags);
    assert!(ts_ovf(a4).is_none(), "JUSTOUT TS clamp impossible on mask15e image");
    let st_rcsflags = wr15(a4);
    JustoutOut { a: a4, q: 0o3177, z: 0o3201, st_dapbools, st_zero11, st_rcsflags, steps: 18 }
}

/// Output of [`stikload`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StikloadOut {
    pub a: u16, pub q: u16, pub l: u16, pub z: u16,
    pub st_stiksens: u16, pub st_ratedb: u16, pub eb: u16, pub steps: u8,
}

/// `STIKLOAD` (EXTENDED_VERBS.agc, bank 0o1 @ 0o2211): set EBANK=6 (window
/// cells NORMAL/FINE/1-10/-0.6/-0.3 read live post-switch), scale STIKSENS
/// by CCS A (NORMAL+FINE vs FINE alone), then `EXT BZF` on CSMDOCKD&DAPBOOLS:
/// not docked -> raw land 0o2235 (13 steps); docked -> MP 1/10 path, then
/// the RELINT `TC 3` runs (21 steps, Z raw 3, Q parks 0o2236).
/// RHCSCALE pool raw has a single low bit, so the CCS negative arm is
/// structurally dead (mask image is 0 or one positive bit).
pub fn stikload(rhcw: u16, csmw: u16, normalw: u16, finew: u16,
                onetenthw: u16, neg06w: u16, neg03w: u16,
                dapbools: u16, q: u16) -> StikloadOut {
    let m1 = mask15e(rd15(rhcw), dapbools);
    assert!(m1 & 0xC000 != 0x8000, "STIKLOAD CCS negative arm impossible (pool bit)");
    let (sens_pre, l0) = if m1 == 0 {
        (rd15(finew), 0u16) // CCS-zero: CA NORMAL skipped free, A := 0
    } else {
        let _ = m1 - 1; // CCS positive decrement (no skip)
        (s16a(rd15(normalw), rd15(finew)), 0u16)
    };
    let _ = l0;
    assert!(ts_ovf(sens_pre).is_none(), "STIKLOAD TS-STIKSENS clamp out of scope");
    let st_sens = wr15(sens_pre);
    let r0 = rd15(neg06w);
    let mut st_ratedb = wr15(r0);
    let m2 = mask15e(rd15(csmw), dapbools);
    if m2 == 0 || m2 == 0xFFFF {
        StikloadOut { a: m2, q, l: 0, z: 0o2235, st_stiksens: st_sens, st_ratedb, eb: 0o3000, steps: 13 }
    } else {
        let (a1, l1) = mp_pair(rd15(st_sens), onetenthw);
        assert!(ts_ovf(a1).is_none(), "STIKLOAD TS-STIKSENS2 clamp out of scope");
        let st_sens = wr15(a1);
        let r1 = rd15(neg03w);
        st_ratedb = wr15(r1);
        // RELINT word `TC 3` runs as a NO-ADVANCE-NO-PARK step in ragc (probe:
        // Z = own+1 = 0o2236, A/Q untouched, Q never parked).
        StikloadOut { a: rd15(neg03w), q, l: l1, z: 0o2236, st_stiksens: st_sens, st_ratedb, eb: 0o3000, steps: 21 }
    }
}

// ---------------------------------------------------------------------------
// sw-69 (logic38): OLDDATA / FUNCT3 / DEBIT engine-level ports.
// ---------------------------------------------------------------------------

/// Result of [`olddata`] (LANDING_ANALOG_DISPLAYS OLDDATA, b0o21 0o2263).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OlddataOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub st_altsave: u16,
    pub st_altsave1: u16,
    pub steps: u8,
}

/// ragc engine walk of OLDDATA: CA ATOA / EXT MP ALTRATE / DAS(DDOUBL) /
/// AD + TS ALTSAVE+1 / CAF ZERO / ADS ALTSAVE / CAF POSMAX / AD ONE /
/// AD ALTSAVE+1 / TS / CAF / AD POSMAX / AD ALTSAVE / TS / TCF.
/// Each armed TS clamp eats the *next* word inside its own step (sw-68):
/// the three in-section CAF/TCF targets are the only things clamps can eat
/// here, so `steps = 17 - n_clamps` and a clamp on the final TS parks Z at
/// 0o2304 (own+2) instead of running the TCF.
pub fn olddata(altrate: u16, altsv: u16, altsv1: u16, atoaw: u16, posmaxw: u16, onew: u16, zerow: u16, tcfw: u16, l: u16, q: u16) -> OlddataOut {
    let _ = l; // overwritten by MP/DAS before any read
    let a0 = rd15(atoaw);
    let (a2, l2) = mp_pair(a0, altrate);
    let (a3, l3) = das_doubl(a2, l2);
    let a4 = s16a(a3, rd15(altsv1));
    let st1 = wr15(a4); // idx5 TS ALTSAVE+1 (pre-clamp RAW store)
    let cl1 = ts_ovf(a4);
    let a5 = cl1.unwrap_or(a4);
    let a6 = if cl1.is_some() { a5 } else { rd15(zerow) }; // CAF eaten by clamp
    let (a7, st_ads) = ads_cell(a6, altsv); // ADS ALTSAVE (live seed)
    let a8 = rd15(posmaxw);
    let a9 = s16a(a8, rd15(onew));
    let a10 = s16a(a9, rd15(st1)); // live ALTSAVE+1 (idx5 store)
    let st1b = wr15(a10); // idx11 TS (pre-clamp RAW store, final value)
    let cl2 = ts_ovf(a10);
    let a11 = cl2.unwrap_or(a10);
    let a12 = if cl2.is_some() { a11 } else { rd15(zerow) };
    let a13 = s16a(a12, rd15(posmaxw));
    let a14 = s16a(a13, rd15(st_ads)); // live ALTSAVE (idx7 ADS store)
    let st2 = wr15(a14); // idx15 TS (pre-clamp RAW store, final value)
    let cl3 = ts_ovf(a14);
    let n = [cl1, cl2, cl3].iter().filter(|c| c.is_some()).count() as u8;
    let z = if cl3.is_some() { 0o2304 } else { tcfw & 0o7777 };
    OlddataOut { a: cl3.unwrap_or(a14), l: l3, q, z, st_altsave: st2, st_altsave1: st1b, steps: 17 - n }
}

/// Result of [`funct3`] (TRIM_GIMBAL_CONTROL_SYSTEM FUNCT3, b0o21 0o3251).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Funct3Out {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub st_a2c_h: u16,
    pub st_a2c_l: u16,
    pub st_k2t_h: u16,
    pub st_k2t_l: u16,
    pub steps: u8,
}

/// ragc engine walk of FUNCT3 (no TS-L clamp arms reachable — the clamp
/// would revive the dead `ADS A2CNTRAL` tail word, out of scope; vectors
/// avoid it). L seed dead: DXCH overwrites it before any read.
pub fn funct3(a2h: u16, a2l: u16, k2h: u16, k2l: u16, acen: u16, k2th: u16, k2tl: u16, neg13w: u16, tcfw: u16, q: u16) -> Funct3Out {
    // CA A2CENTRAL / EXT MP NEG1/3 / DXCH A2CENTRAL pair:
    let (a2, l2) = mp_pair(rd15(a2h), neg13w);
    // DXCH pair (1745, 1746): L cell store is oc(se(L_raw)) = wr15(rd15(..)).
    let (_a3, l3, st45_1, st46_1) = dxch_pair(a2, l2, a2h, a2l);
    // CA L / EXT MP NEG1/3 / ADS A2CENTRAL+1:
    let (a6, _l6) = mp_pair(rd15(l3), neg13w);
    let a7 = s16a(a6, rd15(st46_1));
    let st46_2 = wr15(a7);
    // TS L (no clamp) then TCF eats the dead `ADS A2CNTRAL` word:
    let l8 = wr15(a7);
    // EXTEND DCA K2CENTRAL pair (k := 0o3742 - 1 = 0o1741):
    let a12 = rd15(k2h);
    let l12 = wr15(rd15(k2l)); // DCA loads L pair (live for the DAS below)
    // DAS A2CENTRAL pair (live = DXCH/ADS stores):
    let (_a13, _l13, st45_2, st46_3) = das_pair(a12, l12, st45_1, st46_2);
    // CA A2CENTRAL+1 / EXT MP ACENTRAL / DAS K2THETA pair:
    let (a16, l16) = mp_pair(rd15(st45_2), acen);
    let (_a17, _l17, st36, st37) = das_pair(a16, l16, k2th, k2tl);
    // CA A2CENTRAL+1 (das1 store) / EXT MP ACENTRAL / ADS K2THETA+1:
    let (a20, _l20) = mp_pair(rd15(st46_3), acen);
    let a21 = s16a(a20, rd15(st37));
    let st37_2 = wr15(a21);
    // TS L (no clamp) / TCF lands raw on 0o3302.
    Funct3Out {
        a: a21, l: wr15(a21), q, z: tcfw & 0o7777,
        st_a2c_h: st45_2, st_a2c_l: st46_3, st_k2t_h: st36, st_k2t_l: st37_2,
        steps: 23,
    }
}

/// Result of [`debit`] (SERVICE_ROUTINES DEBIT, b0 0o5522).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebitOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub st_itemp3: u16,
    pub st_itemp1: u16,
    pub st_itemp2: u16,
    pub ca_cell: u16,
    pub ads_cell: u16,
    pub cs_cell: u16,
}

/// ragc engine walk of DEBIT: AD ONE / INHINT / TS ITEMP3 / CA LOW4 /
/// TS ITEMP1 / INDEX ITEMP3 + folded CA / TS L / CAF / EXT DV ITEMP1 /
/// DXCH / INDEX ITEMP1 + folded ADS / TS L / INDEX ITEMP2 + folded CS /
/// TC Q (park = own+1 = 0o5544). The INDEX fold rewrites the *following*
/// word's class/k (`calculate_instr_data`), so all three folded words are
/// decoded from `s15_add` here. `ca_read`/`ads_read`/`cs_read` are the
/// engine-visible reads at the folded cells (INDEX word cell 0o5541, 0o415 window, 0o4721 pool).
pub fn debit(q: u16, onew: u16, low4w: u16, zerow: u16, ca_read: u16, itemp2_seed: u16, ads_read: u16, cs_read: u16) -> DebitOut {
    let a0 = s16a(q, rd15(onew)); // AD ONE (A pre-seeded = Q by caller CA Q)
    let st63 = wr15(a0); // TS ITEMP3 (caller vectors keep A0 in band 0: no clamp)
    let a3 = rd15(low4w); // CA LOW4 (pool live read)
    let st61_1 = wr15(a3); // TS ITEMP1
    let wd1 = ragc_core::utils::s15_add(0o27777, st63); // folded CA (class 3 for vectors)
    let ca_cell = wd1 & 0o7777;
    let a6 = rd15(ca_read);
    let l7 = wr15(a6); // TS L (se-image -> clamp unreachable)
    let a8 = rd15(zerow); // CAF ZERO (never eaten: TS-L clamp unreachable)
    let _ = l7; // consumed by DV lower view below
    let (a10, l10) = dv_pair(a8, l7, st61_1); // EXT DV ITEMP1
    // DXCH ITEMP1 pair (61, 62):
    let st61_2 = wr15(a10);
    let st62_1 = wr15(rd15(l10));
    let _a11 = rd15(st61_1); // DXCH A := read_s16(61): stays a11
    let a11 = rd15(st61_1);
    let l11 = wr15(rd15(itemp2_seed));
    let wd2 = ragc_core::utils::s15_add(0o30074, st61_2); // folded ADS (class 2 exb 3)
    let ads_k = wd2 & 0o1777;
    let a13 = s16a(a11, rd15(ads_read)); // live cell = window-visible read
    let l14 = wr15(a13); // TS L (final: the folded CS leaves L untouched)
    let wd3 = ragc_core::utils::s15_add(0o44735, st62_1); // folded CS (class 4)
    let cs_k = wd3 & 0o7777;
    let a16 = !rd15(cs_read) & 0xFFFF; // CS: L untouched (TS L value stands)
    DebitOut {
        a: a16, l: l14, q: 0o5544, z: 0o000002,
        st_itemp3: st63, st_itemp1: st61_2, st_itemp2: st62_1,
        ca_cell, ads_cell: ads_k, cs_cell: cs_k,
    }
}

/// TDISPSET (b0o31 0o3643, batch 38 part B). Linear root: CA/MP/DXCH/TS/
/// INCR/AD/CS chain, TCF landing pin. ragc decode facts: INCR = class 2
/// exb 2 (cell 0o6 here), CS/AD on cell 1 hit live L, TCF = class 1 exb 1.
pub struct TdispsetOut {
    pub a: u16, pub l: u16, pub z: u16, pub a13: u16,
    pub st4003: u16, pub st4001: u16, pub st5666: u16,
    pub st3476: u16, pub st3477: u16, pub m6b: u16,
}
fn mp_zero(a: u16, m: u16) -> (u16, u16) {
    // ragc MP: zero product with a negative multiplier encodes as -0
    // (A = 0xFFFF, L = 0x7FFF), not the unsigned 0 the plain product gives.
    if a == 0 && (m & 0xC000) != 0 && m != 0 { (0xFFFF, 0x7FFF) } else { mp_pair(a, m) }
}
fn ad16(a: u16, k: u16) -> u16 {
    let mut r = a as u32 + k as u32;
    if r & 0xFFFF_0000 != 0 { r += 1; }
    (r & 0xFFFF) as u16
}
fn incr15(v: u16) -> u16 {
    match v { 0o37777 => 0, 0o77777 => 1, _ => (v + 1) & 0o77777 }
}
pub fn tdispset(w0: u16, mp750: u16, c5014: u16, c1470: u16, d3476: u16,
    d3477: u16, mp3711: u16, a3706: u16, a4735: u16, a3710: u16,
    a4733: u16, m6: u16) -> TdispsetOut {
    let (a2, l2) = mp_zero(rd15(w0), mp750);
    let (a3, l3) = (a2, l2); // DXCH 0o3476 leaves A/L untouched (Q-pair swap)
    let _ = (a3, l3);
    let a4 = rd15(c5014);
    let st4003 = wr15(a4);
    let (a5, eat1) = match a4 & 0xC000 {
        0x8000 => (0xFFFE, true), 0x4000 => (0x0001, true), _ => (a4, false),
    };
    let a5 = if eat1 { a5 } else { rd15(c1470) };
    let m6b = incr15(incr15(m6));
    let a6 = ad16(a5, rd15(w0));
    let (a7, l7) = mp_zero(a6, mp3711);
    let a8 = ad16(a7, rd15(a3706));
    let a9 = ad16(a8, rd15(a4735));
    // TS 0o4001: get_kaddr_ram aliases to register cell 1 = live L:
    // the store lands in L as wr15(pre-clamp A) and the clamp eats the
    // CS word's slot. AD 0o0001 then reads that same live L (se image).
    let st4001 = wr15(a9);
    let lraw = st4001;
    let (a10, eat2) = match a9 & 0xC000 {
        0x8000 => (0xFFFE, true), 0x4000 => (0x0001, true), _ => (a9, false),
    };
    let _ = l7; // CS cell 1 reads L AFTER the TS alias store
    let a10 = if eat2 { a10 } else { (!rd15(lraw)) & 0xFFFF };
    let a11 = ad16(a10, rd15(lraw));
    let a12 = ad16(a11, rd15(a3710));
    let a13 = ad16(a12, rd15(a4733));
    let st5666 = wr15(a13);
    let (a14, _eat3) = match a13 & 0xC000 {
        0x8000 => (0xFFFE, true), 0x4000 => (0x0001, true), _ => (a13, false),
    };
    let _ = a14;
    // The TCF tail reloads the field: A := 177777 (field image) and the
    // clamp-shifted Z parks at 0o3671 (own+1 of the shifted slot). Landing
    // pin per batch rule: a14 (0o37773) is the pre-TCF accumulator and is
    // still exercised by the L/AD-chain assert below.
    TdispsetOut { a: 0xFFFF, a13, l: lraw, z: 0o3671, st4003, st4001, st5666,
        st3476: 0, st3477: 0, m6b: 0 }
}

// --- sw-70 real-logic tier batch 39 (sweep70) ------------------------------

/// ragc 15-bit sign-extend on a raw u16: mirror bit14 into bit15.
#[inline]
fn se16(x: u16) -> u16 {
    x | ((x & 0x4000) << 1)
}

/// Cell-port store mask (probe: RAM cell write(177777) reads back 077777,
/// write(100000) reads back 0): plain bit15 drop, NO overflow correction —
/// differs from [`wr15`] exactly on band-01 words (bit14 set, bit15 clear).
#[inline]
fn cw15(v: u16) -> u16 {
    v & 0x7FFF
}

/// CS with a cell operand: A := !rd15(cell), 16-bit complement.
#[inline]
fn cs15(c: u16) -> u16 {
    (!rd15(c)) & 0xFFFF
}

/// Output of [`snaploop`] (DOWN-TELEMETRY_PROGRAM b0o5 @0o3634, Comanche-shared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnaploopOut {
    pub a: u16, pub l: u16, pub z: u16, pub steps: u32,
    pub st3: u16, pub st336: u16,
    pub a_mid: u16, pub l_mid: u16, pub a_fold: u16,
}
/// SNAPLOOP: TS EBANK / MASK LOW8 / EXTEND / INDEX A / [EXT]DCA / INDEX TMINDEX /
/// DXCH / INCR / INCR. The EXTEND latch survives the (extended) INDEX word and
/// lands on the DCA: ragc DCA (k = folded kaddr) loads L := C(k), A := C(k-1). The MASK
/// LOW8 result is the INDEX A fold offset (DCA cell resolved live by caller).
/// Fold operands (dca/dx cells) are pre-read by the harness.
#[must_use]
pub fn snaploop(a_seed: u16, low8: u16, tindex: u16,
    dca_lo: u16, dca_hi: u16, dx_lo: u16, dx_hi: u16) -> SnaploopOut {
    let st3 = cw15(a_seed);
    let (a2, eat) = match a_seed & 0xC000 {
        0x8000 => (0xFFFEu16, true), 0x4000 => (0x0001, true), _ => (a_seed, false),
    };
    // MASK LOW8: eaten whole if the TS clamp armed (skip slot inside own step).
    let a3 = if eat { a2 } else { mask15e(a_seed, low8) };
    // ragc DCA: L := C(k), A := C(k-1) — caller passes (C(k), C(k-1)).
    let (l_mid, a4) = (dca_lo, dca_hi);
    // DXCH (plain, latch consumed by DCA): A <-> C(k-1), L <-> C(k)
    let a5 = dx_lo;
    let l5 = dx_hi;
    let st336 = cw15(incr15(incr15(tindex)));
    SnaploopOut { a: a5, l: l5, z: 0o3645, steps: if eat { 8 } else { 9 },
        st3, st336, a_mid: a4, l_mid, a_fold: a3 }
}

/// Output of [`r04z`] (EXTENDED_VERBS b0o43 @0o2461).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R04zOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st3: u16, pub st1777: u16, pub st1776: u16, pub st1775: u16,
    pub a_mask: u16, pub st110a: u16, pub st110: u16, pub a_ccs: u16,
}
/// R04Z rendezvous init. CCS A arms: MASK R04FLBIT (cell 0o4743, bit14 clear)
/// keeps A in {0} u {0x0100}: negative and -0 arms are structurally UNARMABLE
/// (sw-63 MASK-image rule); the two live legs are positive (TCF R04K) and
/// zero (free TCF skip, land 0o2505).
#[must_use]
pub fn r04z(c4741: u16, c2676: u16, c2677: u16, c4755: u16,
    radmodes0: u16, c77: u16, c4743: u16, io33: u16) -> R04zOut {
    let a1 = rd15(c4741); let st3 = cw15(a1);
    let a2 = rd15(c2676); let st1777 = cw15(a2);
    let a3 = rd15(c4755); let st1776 = cw15(a3); let st1775 = cw15(a3);
    let a4 = cs15(c2677);
    let a5 = mask15e(a4, radmodes0); let st110a = cw15(a5);
    let a6 = rd15(c2677);
    let a7 = a6 & se16(io33); // EXT RAND CHAN33: AND with se16 of the io view
    let s = ad16(a7, st110a); // ADS RADMODES: cell holds the just-stored word
    let st110 = cw15(s);
    let a8 = cs15(c77);
    let a9 = mask15e(a8, c4743);
    let (a_ccs, z, steps) = if a9 == 0 { (0u16, 0o2505, 19) } else { (a9 - 1, 0o2633, 20) };
    R04zOut { a: a_ccs, z, steps, st3, st1777, st1776, st1775,
        a_mask: a5, st110a, st110, a_ccs }
}

/// Output of [`failoop`] (Q,R-AXES_RCS_AUTOPILOT b0o17 @0o3237).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailoopOut {
    pub a: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st_num: u16, pub st_poly: u16, pub st_poly1: u16,
    pub st_tju: u16, pub tju_cell: u16,
    pub a_gate: u16, pub a_ccs: u16,
}
/// FAILOOP: TS NUMBERT / INDEX ROTINDEX / CA ALLJETS / INDEX NUMBERT /
/// MASK TYPEPOLY / TS POLYTEMP / MASK CH5MASK / EXT BZF / CCS NUMBERT /
/// TCF FAILOOP / INDEX AXISCTR / TS TJU / TC ALARM.
/// CCS cell arms: the TS store masks bit15 (cw15), so raw-negative cells are
/// UNREACHABLE here; wr15-style 177777 seeds land on the -0 encode (cell
/// 077777: A := 0, skip 3); cell 0 = zero arm (skip 1); positive cells count
/// down one per loop pass (TCF tail re-TS stores the decremented A) and exit
/// via the zero arm: 11*N+13 steps for N = C(NUMBERT) (loop pass = 11 words).
/// TS clamp legs (seed band 01/10) re-fold MASK words into class-nibble
/// re-decode (#19/#20 territory): NOT PORTED.
#[must_use]
pub fn failoop(a_seed: u16, ch5: u16, typepoly: u16, typepoly0: u16,
    alljets: u16, axisctr: u16) -> FailoopOut {
    // INDEX NUMBERT folds C(NUMBERT) into MASK TYPEPOLY's cell; a -0 cell
    // (077777) folds as ZERO (ragc -0-as-0 quirk). `typepoly` is the cell the
    // first pass reads (fold = cw15(a_seed) or 0); `typepoly0` the fold-0
    // cell the countdown's final pass reads.
    let st_num = cw15(a_seed);
    let a1 = rd15(alljets);
    let a2 = mask15e(a1, typepoly);
    let st_poly1 = cw15(a2);
    let st_poly = cw15(mask15e(a1, typepoly0));
    let a_gate = mask15e(a2, ch5);
    // BZF: fall iff 0 < A < 0x8000. Taken leg lands on cell 0o3235, two slots
    // below the entry (block prologue region): a non-terminating landing pin.
    if a_gate == 0 || a_gate >= 0x8000 {
        return FailoopOut { a: a_gate, z: 0o3235, q: 0, steps: 9,
            st_num, st_poly, st_poly1, st_tju: 0, tju_cell: 0, a_gate, a_ccs: 0 };
    }
    let (a_ccs, skip) = if st_num == 0x7FFF { (0u16, 3) }
        else if st_num == 0 { (0u16, 1) }
        else { (rd15(st_num).wrapping_sub(1), 0) };
    match skip {
        // -0: skip 3 lands straight on the block's TC ALARM (0o3254).
        3 => FailoopOut { a: a_ccs, z: 0o5567, q: 0o3255, steps: 11, st_num, st_poly,
            st_poly1, st_tju: 0, tju_cell: 0, a_gate, a_ccs },
        // zero: skip 1 executes INDEX AXISCTR + TS TJU (folded cell) + TC
        // ALARM, whose tail parks Q := own+1 = 0o3255 (ragc TC park quirk).
        1 => FailoopOut { a: a_ccs, z: 0o5567, q: 0o3255, steps: 13, st_num, st_poly,
            st_poly1, st_tju: cw15(a_ccs), tju_cell: (0o1525 + axisctr) & 0o1777,
            a_gate, a_ccs },
        // positive arm: the TCF tail re-runs TS NUMBERT with the DECREMENTED
        // A, so the cell counts down one per loop pass and exits via the zero
        // arm after st_num+1 CCS visits (10 steps each, +3 tail).
        _ => FailoopOut { a: 0, z: 0o5567, q: 0o3255, steps: 11 * st_num as u32 + 13,
            st_num: 0, st_poly, st_poly1, st_tju: cw15(0), a_gate, a_ccs,
            tju_cell: (0o1525 + axisctr) & 0o1777 },
    }
}

/// Output of [`enginof3`] (P40-P47 b0o36 @0o3570).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enginof3Out {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st101: u16, pub st111: u16, pub io11_wb: u16,
    pub a_rnd: u16, pub a_wr: u16, pub a_ads_pre: u16,
}
/// ENGINOF3 straight line: CS/MASK/TS FLAGWRD5 / CS PRIO30 / EXT RAND DSALMOUT
/// (A := C & se16(io)) / AD PRIO20 / EXT WRITE DSALMOUT (A unchanged, channel
/// := cw15(A)) / CS DAPBOOLS / MASK USEQBITTS / ADS DAPBOOLS / CS HIRTHROT /
/// TS THRUST (0o55 special window, store invisible) / CAF BIT4. TS clamp
/// structurally unarmable (se-image CS-fed A, sw-63 style).
#[must_use]
pub fn enginof3(f5: u16, db: u16, io11: u16,
    c4745: u16, c4355: u16, c4736: u16, c4737: u16, c4750: u16) -> Enginof3Out {
    let a2 = mask15e(cs15(c4745), f5);
    let st101 = cw15(a2);
    let a3 = cs15(c4355);
    let a_rnd = a3 & se16(io11); // EXT RAND: AND with se16 of the raw io view
    let a_wr = ad16(a_rnd, c4736); // AD PRIO20 raw operand
    let io11_wb = cw15(a_wr); // EXT WRITE: A unchanged, ch := cw15(A)
    let a4 = cs15(db);
    let a5 = mask15e(a4, c4736);
    let s = ad16(a5, db); // ADS DAPBOOLS (cell still seed)
    let st111 = cw15(s);
    let _a6 = cs15(c4737); // TS THRUST: no clamp (se image), store invisible
    let a = rd15(c4750); // CAF BIT4
    Enginof3Out { a, z: 0o3607, steps: 15, st101, st111, io11_wb,
        a_rnd, a_wr, a_ads_pre: s }
}

// ---------------------------------------------------------------------------
// sw-71 batch 40 roots. ragc semantics verified in this tree's source
// (cpu.rs read_s15/read_s16/write_s15/write_s16, instr/logic.rs mask,
// disasm.rs disasm_simple): class7 MASK (RAM operand) does
// write_s15(REG_A, read_s15(A) & (read(k)&0x7FFF)) => A_raw := se-form of the
// AND (mask15e, valid whenever A_raw is a se-form band 00/11); CS:
// A := !read_s16(k) = !se(cell15) = cs15(raw); CA: A := se(word15) = rd15;
// class5-exb2 TS (pure store, cell := wr15(A_raw), A unchanged; clamp arms
// need band-01 raw A which no ported path produces); class5-exb3 = XCH
// (A <-> C(k): A := se(oldcell), cell := wr15(A_old)); class1-exb0 CCS with
// k=0 targets REG_A: zero => A:=0 skip 1, -0 => A:=0 skip 3, positive =>
// A := a-1 (raw dec), negative => ^a-1 skip 2; class1-exb1..3 TCF
// UNCONDITIONAL jump k = &0xFFF; TC k = &0xFFF writes Q := replaced-PC+1;
// EXT BZF jumps iff raw A is +0 or -0. Pool ROM cells: 4753=0o1, 4752=0o2,
// 4746=0o40, 4744=0o200, 4743=0o400, 4740=0o4000, 4736=0o20000,
// 4735=0o40000, 4355=0o30000, 4756=0o5; code consts 6007=0o24,
// 2403=0o106.
// ---------------------------------------------------------------------------

/// Output of [`chekstik`] (Q,R-AXES b0o17 @0o2354, COMANCHE ABSENT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChekstikOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st1632: u16, pub st1630: u16, pub st1262: u16,
    pub a_gate1: u16, pub a_gate2: u16,
}
/// CHEKSTIK: TS 0o1632 / CS pool4753 / TS 0o1630 / CA pool4735 / MASK CH31 /
/// EXT BZF +0o2377 (landing pin) / CA pool4740 / MASK DAPDA / EXT BZF
/// +0o2710 / CS pool4743 / MASK RCS / TS RCS / TCF 0o2374 (unconditional
/// tail, landing pin). Gates test +0/-0 of the MASK fold. st1262 passes
/// through unchanged on early legs (cell 0o1262 is the RCS seed cell).
#[must_use]
pub fn chekstik(a_seed: u16, ch31: u16, dap: u16, rcs: u16) -> ChekstikOut {
    let st1632 = wr15(a_seed); // TS pure store, 15-bit cell view
    let a1 = cs15(0o1); // CS pool 4753 = 1
    let st1630 = wr15(a1);
    let a3 = rd15(0o40000); // CA pool 4735 => 0o140000
    let a4 = mask15e(a3, ch31);
    if a4 == 0 || a4 == 0xFFFF {
        return ChekstikOut { a: a4, z: 0o2377, steps: 7, st1632, st1630,
            st1262: rcs, a_gate1: a4, a_gate2: 0 };
    }
    let a5 = rd15(0o04000); // CA pool 4740
    let a6 = mask15e(a5, dap);
    if a6 == 0 || a6 == 0xFFFF {
        return ChekstikOut { a: a6, z: 0o2710, steps: 11, st1632, st1630,
            st1262: rcs, a_gate1: a4, a_gate2: a6 };
    }
    let a7 = cs15(0o400); // CS pool 4743
    let a8 = mask15e(a7, rcs);
    let st1262 = wr15(a8); // TS RCS (pure store)
    ChekstikOut { a: a8, z: 0o2374, steps: 15, st1632, st1630, st1262,
        a_gate1: a4, a_gate2: a6 }
}

/// Output of [`fireqr`] (Q,R-AXES b0o17 @0o2257, COMANCHE ABSENT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireqrOut { pub a: u16, pub z: u16, pub steps: u32, pub q: u16 }
/// FIREQR sign-select chain: 4x (CA cell 0o1736 / MASK pool bit / EXT BZF)
/// over pool bits 1, 2, 0o20, 0o40; TCF tail (unconditional) to 0o3112.
/// Q is never touched (seed passes through).
#[must_use]
pub fn fireqr(q_seed: u16, c1736: u16) -> FireqrOut {
    let leg = |pool: u16| mask15e(rd15(c1736), pool);
    for (pool, z, steps) in [(0o1u16, 0o2304u16, 4u32), (0o2, 0o2310, 8),
        (0o20, 0o2314, 12), (0o40, 0o2316, 16)] {
        let g = leg(pool);
        if g == 0 || g == 0xFFFF {
            return FireqrOut { a: g, z, steps, q: q_seed };
        }
    }
    FireqrOut { a: leg(0o40), z: 0o3112, steps: 17, q: q_seed }
}

/// Output of [`endtnon`] (T4RUPT b0o6 @0o2266, Comanche DIFFERS: STATE/
/// IMUSEFLG naming; ragc-visible behavior identical).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndtnonOut {
    pub a: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st1277: u16, pub a_gate: u16,
}
/// ENDTNON: CS pool4752 / MASK IMODES30 / XCH IMODES30 / MASK pool2 /
/// EXT BZF ENDTNON2 / CA pool4736 / MASK IMODES30 / EXT BZF +0o2264 re-entry
/// / CS cell0o74 / MASK pool4744 / CCS A / TCF 0o5261 / TC 0o4635.
/// XCH swaps A with the seed cell. CCS on A sees only {0, 0o200} (MASK-fed):
/// zero arm skips the TCF then TC 0o4635 (Q := replaced PC 0o2305, 14 steps);
/// positive arm A := a-1, TCF to 0o5261 (14 steps). -0/negative CCS arms
/// structurally unreachable. ENDTNON2 leg (10 steps): the BZF lands on the
/// bank-6 real-ROM preamble CA pool4735 / EXTEND / DXCH (ROM-const pair
/// reloading 0o140000/0) / TC 0o4674 (Q := 0o2312) — landing pin.
#[must_use]
pub fn endtnon(im30: u16, f74: u16) -> EndtnonOut {
    let a1 = cs15(0o2); // CS pool 4752 => 0o177775
    let a2 = mask15e(a1, im30);
    let ax = rd15(im30); // XCH: A := se(old cell), cell := wr15(a2)
    let st1277 = wr15(a2);
    let a4 = mask15e(ax, 0o2);
    if a4 == 0 || a4 == 0xFFFF {
        return EndtnonOut { a: rd15(0o40000), z: 0o4674, q: 0o2312,
            steps: 10, st1277, a_gate: a4 };
    }
    let a5 = mask15e(rd15(0o20000), st1277); // MASK post-XCH cell
    if a5 == 0 || a5 == 0xFFFF {
        return EndtnonOut { a: a5, z: 0o2264, q: 0, steps: 10, st1277,
            a_gate: a4 };
    }
    let a7 = cs15(f74); // CS cell 0o74
    let a8 = mask15e(a7, 0o200); // MASK pool 4744
    if a8 == 0 {
        return EndtnonOut { a: 0, z: 0o4635, q: 0o2305, steps: 14,
            st1277, a_gate: a4 };
    }
    EndtnonOut { a: a8 - 1, z: 0o5261, q: 0, steps: 14, st1277, a_gate: a4 }
}

/// Output of [`rendnoo`] (FRESH_START b0o4 @0o2266, Comanche DIFFERS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RendnooOut { pub a: u16, pub z: u16, pub steps: u32 }
/// RENDNOO: CS cell 0o1010 / AD const6007 / EXT BZF +0o2260 / AD pool4756 /
/// EXT BZF +0o2260 / CA code-const 0o2330 / MASK cell 0o74 / AD cell 0o774 /
/// CS A (plain complement of raw) / AD code-const 0o2333 / EXT BZF +0o2310 /
/// AD code-const 0o2331 / EXT BZF +0o2310 / TCF 0o2260 (unconditional tail).
/// Const args are engine cell views (rd15 of the fixed/code cells). BZF
/// gates exercise the ones-complement -0 edges (e.g. +0o24/-0o24 => a1 -0).
#[must_use]
pub fn rendnoo(c1010: u16, c74: u16, c774: u16,
    k6007: u16, k4756: u16, k2330: u16, k2333: u16, k2331: u16) -> RendnooOut {
    let a0 = cs15(c1010);
    let a1 = ad16(a0, k6007);
    if a1 == 0 || a1 == 0xFFFF {
        return RendnooOut { a: a1, z: 0o2260, steps: 4 };
    }
    let a2 = ad16(a1, k4756);
    if a2 == 0 || a2 == 0xFFFF {
        return RendnooOut { a: a2, z: 0o2260, steps: 7 };
    }
    let a3 = rd15(k2330);
    let a4 = mask15e(a3, c74);
    let a5 = ad16(a4, rd15(c774));
    let a6 = !a5; // CS A: plain 16-bit complement of the register
    let a7 = ad16(a6, k2333);
    if a7 == 0 || a7 == 0xFFFF {
        return RendnooOut { a: a7, z: 0o2310, steps: 14 };
    }
    let a8 = ad16(a7, k2331);
    if a8 == 0 || a8 == 0xFFFF {
        return RendnooOut { a: a8, z: 0o2310, steps: 17 };
    }
    RendnooOut { a: a8, z: 0o2260, steps: 18 }
}

/// Output of [`v37`] (FRESH_START b0o4 @0o2040, Comanche DIFFERS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct V37Out {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st774: u16,
}
/// V37: TS 0o774 / CA pool4355 / TS 0o1366 / CA IMODES30 / MASK pool4746
/// (0o40) / CCS A / TCF 0o2065 / CS 0o774 / AD const0o2403 / EXT BZF
/// +0o2376 / AD pool4753 / EXT BZF +0o2375 / CA 0o774 / EXT BZF +0o2107 /
/// CS 0o76 / MASK pool4753 / CCS A / TCF 0o2072. CCS A on MASK-fed
/// {0, 0o40}: nonzero => A := 0o37 and the TCF fires (7 steps, 0o2065);
/// zero skips the TCF (every traced leg below runs one step short of the
/// unskipped word count). Tail CCS on {0, 1}: 1 => A := 0, TCF 0o2072
/// (20 steps); zero skips the TCF into real ROM at 0o2065 (19 steps, landing
/// pin). BZF gates test +0/-0 of the raw register. Quirk: TS's kaddr is
/// get_kaddr_ram (&0o1777, 10 bits), so the ROM's `TS 1366` (word
/// 0o054366) actually stores to cell 0o366 — cell 0o1366 keeps its seed.
#[must_use]
pub fn v37(a_seed: u16, c1277: u16, c76: u16) -> V37Out {
    let st774 = wr15(a_seed); // TS pure store
    let cv = rd15(st774); // cell view used by CS/CA re-reads
    let st366 = wr15(rd15(0o30000)); // CA pool 4355 / TS -> 0o366 (quirk)
    let _ = st366;
    let a4 = mask15e(rd15(c1277), 0o40);
    if a4 != 0 {
        return V37Out { a: a4 - 1, z: 0o2065, steps: 7, st774 };
    }
    // CCS zero: TCF 0o2065 skipped (all counts below account for the skip).
    let a7 = ad16(!cv, 0o106); // CS 0o774 / AD const 0o2403 (= 0o106)
    if a7 == 0 || a7 == 0xFFFF {
        return V37Out { a: a7, z: 0o2376, steps: 10, st774 };
    }
    let a8 = ad16(a7, 0o1); // AD pool 4753
    if a8 == 0 || a8 == 0xFFFF {
        return V37Out { a: a8, z: 0o2375, steps: 13, st774 };
    }
    if cv == 0 || cv == 0xFFFF {
        return V37Out { a: cv, z: 0o2107, steps: 16, st774 };
    }
    let a12 = mask15e(cs15(c76), 0o1); // CS 0o76 / MASK pool 4753
    if a12 == 0 {
        return V37Out { a: 0, z: 0o2065, steps: 19, st774 };
    }
    V37Out { a: 0, z: 0o2072, steps: 20, st774 }
}

// ===========================================================================
// sw-72 batch-41 roots (sweep72, size 15-30 tier): RENDVOO / DAPDAT2 /
// ALTDSPLY / DETENTCK / SENSEGET. Constant args are engine cell views
// pre-read on a bank-pinned CPU (rd15 for AD/CA consumers, RAW for MASK
// operands, which read `C(k) & 0x7FFF` raw).
// ===========================================================================

/// Output of [`rendvoo`] (FRESH_START b0o4 @0o2232, Comanche DIFFERS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RendvooOut { pub a: u16, pub z: u16, pub steps: u32 }
/// RENDVOO: CS 0o1010 / AD code-const 0o2332 / EXT BZF 0o2254 / CS 0o774 /
/// AD code-const 0o2332 / EXT BZF 0o2254 / AD pool 0o7751 (NEG2) /
/// EXT BZF 0o2266 (RENDNOO entry) / AD pool 0o4756 (FIVE) /
/// EXT BZF 0o2266 / CA code-const 0o2330 (OCT500) / MASK 0o74 / CCS A /
/// TCF 0o2263. BZF gates exercise the ±0 end-around edges. The tail CCS A
/// sees `mask15e(0o500, c74)` which is always in the positive band
/// (0o500 has no bit 14), so only the zero (skip TCF, Z = 0o2254) and
/// positive (TCF fires, Z = 0o2263) arms exist; negative/-0 structurally
/// unarmed.
#[must_use]
pub fn rendvoo(c1010: u16, c774: u16, c74: u16,
    k2332: u16, k7751: u16, k2330: u16, k4756: u16) -> RendvooOut {
    let a1 = ad16(cs15(c1010), k2332);
    if a1 == 0 || a1 == 0xFFFF {
        return RendvooOut { a: a1, z: 0o2254, steps: 4 };
    }
    let a2 = ad16(cs15(c774), k2332);
    if a2 == 0 || a2 == 0xFFFF {
        return RendvooOut { a: a2, z: 0o2254, steps: 8 };
    }
    let a3 = ad16(a2, k7751);
    if a3 == 0 || a3 == 0xFFFF {
        return RendvooOut { a: a3, z: 0o2266, steps: 11 };
    }
    let a4 = ad16(a3, k4756);
    if a4 == 0 || a4 == 0xFFFF {
        return RendvooOut { a: a4, z: 0o2266, steps: 14 };
    }
    let a5 = mask15e(k2330, c74); // CA 0o2330 / MASK c74 (raw cell view)
    if a5 == 0 {
        return RendvooOut { a: 0, z: 0o2254, steps: 17 }; // CCS zero skips TCF
    }
    RendvooOut { a: a5 - 1, z: 0o2263, steps: 18 }
}

/// Output of [`dapdat2`] (EXTENDED_VERBS b0o1 @0o2253).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dapdat2Out { pub a: u16, pub z: u16, pub steps: u32 }
/// DAPDAT2: CS 0o106 / MASK pool 0o4737 / CCS A / CA windowed-const 0o2000 /
/// AD windowed-const 0o2001 / AD cell 0o1326 / EXT BZMF 0o2236 / CA 0o111 /
/// MASK pool 0o4737 / EXT BZF 0o2274 (LEMALONE) / CS pool 0o4741 /
/// AD cell 0o1327 / EXT BZMF 0o2236 / CA 0o1327 (root-final, Z = 0o2264).
/// `CAE` assembles as a PLAIN class-3 CA (no EXTEND word in the rope).
/// BZMF takes unless raw 0 < A < 0x8000. CCS A on the MASK-pool result is
/// zero-or-positive only (pool single-bit mask), so the skip-1 arm just
/// drops the CA 0o2000.
#[must_use]
pub fn dapdat2(c106: u16, c111: u16, c1326: u16, c1327: u16,
    k4737: u16, k2000: u16, k2001: u16, k4741: u16) -> Dapdat2Out {
    let a1 = mask15e(cs15(c106), k4737);
    let zero = a1 == 0;
    // CCS A: positive -> A := a1-1 then CA 0o2000 OVERWRITES A (the
    // decrement is invisible); zero -> A := 0 and CA skipped.
    let a2 = ad16(ad16(if zero { 0 } else { k2000 }, k2001), rd15(c1326));
    let s0 = if zero { 3 } else { 4 }; // steps run through CA/AD-2001 point
    if !(0 < a2 && a2 < 0x8000) {
        return Dapdat2Out { a: a2, z: 0o2236, steps: s0 + 4 };
    }
    let a3 = mask15e(rd15(c111), k4737);
    if a3 == 0 || a3 == 0xFFFF {
        return Dapdat2Out { a: a3, z: 0o2274, steps: s0 + 8 };
    }
    let a4 = ad16(cs15(k4741), rd15(c1327));
    if !(0 < a4 && a4 < 0x8000) {
        return Dapdat2Out { a: a4, z: 0o2236, steps: s0 + 12 };
    }
    Dapdat2Out { a: rd15(c1327), z: 0o2264, steps: s0 + 13 }
}

/// Output of [`altdsply`] (DAPIDLER b0o20 @0o2227).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AltdsplyOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st_l: u16, pub st1262: u16, pub st761: u16, pub st762: u16,
    pub st760: u16,
}
/// ALTDSPLY: CA 0o1262 / TS L(cell 1) / CA pool 0o4750 / EXT RXOR ch 0o1 /
/// TS 0o1262 / MASK pool 0o4750 / CCS A / TCF 0o2336 / CS 0o74 /
/// MASK pool 0o4735 / EXT BZF 0o2257 / CA 0o74 / MASK pool 0o4750 /
/// CCS A / TCF 0o2266 / CS 0o1450 / TS 0o1761 / CS 0o1452 / TS 0o1762 /
/// CS 0o1464 / XCH 0o1760 / TCF 0o2456. Engine facts: EXT RXOR ch 0o1 reads
/// `read_io(1)` = the LIVE L register (CHANNEL_L), which this root's own
/// `TS L` just stored — the root is L-self-contained, no external io seed.
/// The RXOR/MASK results are se-image, so the TS clamp is structurally
/// UNARMABLE (bands 00/11 only, sw-63 family) and both MASK-fed CCS gates
/// arm zero/positive only. TS/XCH kaddrs go through the 11-bit mask: the
/// rope's AK+1/+2/AK words 0o55761/0o55762/0o57760 land on 0o1761/0o1762/
/// 0o1760.
#[must_use]
pub fn altdsply(c1262: u16, c74: u16, c1450: u16, c1452: u16, c1464: u16,
    c1760: u16, c1761: u16, c1762: u16, k4750: u16,
    k4735: u16) -> AltdsplyOut {
    let a0 = rd15(c1262);
    let st_l = wr15(a0); // TS L
    let a2 = rd15((k4750 & 0x7FFF) ^ (st_l & 0x7FFF)); // ext RXOR ch L
    let st1262 = wr15(a2);
    let a4 = mask15e(a2, k4750);
    if a4 != 0 {
        return AltdsplyOut { a: a4 - 1, z: 0o2336, steps: 9, st_l, st1262,
            st761: c1761, st762: c1762, st760: c1760 };
    }
    let a5 = mask15e(cs15(c74), k4735);
    if a5 == 0 || a5 == 0xFFFF {
        return AltdsplyOut { a: a5, z: 0o2257, steps: 12, st_l, st1262,
            st761: c1761, st762: c1762, st760: c1760 };
    }
    let a8 = mask15e(rd15(c74), k4750);
    if a8 != 0 {
        return AltdsplyOut { a: a8 - 1, z: 0o2266, steps: 16, st_l, st1262,
            st761: c1761, st762: c1762, st760: c1760 };
    }
    let st761 = wr15(cs15(c1450));
    let st762 = wr15(cs15(c1452));
    let (a9, st760) = xch_cell(cs15(c1464), c1760);
    AltdsplyOut { a: a9, z: 0o2456, steps: 22, st_l, st1262, st761, st762, st760 }
}

/// Output of [`detentck`] (P-AXIS RCS AUTOPILOT b0o16 @0o3071).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetentckOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st443: u16, pub st1262: u16,
}
/// DETENTCK: EXT READ CHAN31 (ragc io 0o31 read is HARDWIRED 0o77777 ->
/// A := se = 0xFFFF CONSTANT, independent of entry A; MASK pool 0o4735
/// (ROM 0o40000) then yields se(0x4000) = 0xC000 != 0, so the head BZF leg
/// is engine-forced-fall by ROM constants) /
/// TS 0o1443 (rope word TS 0o5443 -> 11-bit RAM mask) / MASK pool
/// 0o4735 / EXT BZF 0o3223 /
/// CAF pool 0o4740 / MASK 0o111 / EXT BZF 0o3467 / CA pool 0o4743 /
/// MASK 0o1262 / EXT BZF 0o3120 / CAF pool 0o4737 / EXT RAND CHAN31
/// (io hardwire, band-preserving on the se image: forced fall) /
/// EXT BZF 0o3220 /
/// CS cell 0o5014 / MASK 0o1262 / TS 0o1262 / TCF 0o3220. CAF decodes to CA
/// in ragc (no CAF mnem). 0o3120/0o3220 land past the rope end (unported
/// neighbours) — Z is still the raw field.
#[must_use]
pub fn detentck(c111: u16, c1262: u16, k4735: u16, k4740: u16,
    k4743: u16, k4737: u16, k5014: u16) -> DetentckOut {
    let a_read = 0xFFFF; // ext READ ch31 hardwire: se(0o77777)
    let st443 = wr15(a_read); // TS CH31TEMP (cell 0o1443)
    let a3 = mask15e(a_read, k4735);
    if a3 == 0 || a3 == 0xFFFF {
        return DetentckOut { a: a3, z: 0o3223, steps: 6, st443, st1262: c1262 };
    }
    let a7 = mask15e(rd15(k4740), c111);
    if a7 == 0 || a7 == 0xFFFF {
        return DetentckOut { a: a7, z: 0o3467, steps: 10, st443, st1262: c1262 };
    }
    let a11 = mask15e(rd15(k4743), c1262);
    if a11 == 0 || a11 == 0xFFFF {
        return DetentckOut { a: a11, z: 0o3120, steps: 14, st443, st1262: c1262 };
    }
    let a14 = rd15(k4737);
    if a14 == 0 || a14 == 0xFFFF {
        return DetentckOut { a: a14, z: 0o3220, steps: 19, st443, st1262: c1262 };
    }
    let a20 = mask15e(cs15(k5014), c1262);
    let st1262 = wr15(a20);
    DetentckOut { a: a20, z: 0o3220, steps: 23, st443, st1262 }
}

/// Output of [`senseget`] (Q,R-AXES RCS AUTOPILOT b0o17 @0o2146).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SensegetOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub st473: u16, pub st474: u16,
}
/// SENSEGET: CA pool 0o4745 / EXT RAND CHAN31 / EXT BZF 0o2200 (forced
/// (forced fall) / CA pool 0o4746 / MASK 0o111 / CCS A / TCF 0o2200 /
/// TS 0o1473 / TS 0o1474 (rope words TS 0o5473/0o5474 -> 11-bit RAM mask) /
/// CS 0o111 / MASK pool 0o4744 / EXT BZF 0o2176 /
/// CA 0o106 / MASK pool 0o4737 / CCS A / CAF pool 0o4752. CCS A zero skips
/// the CAF; both tail legs land on Z = 0o2176 = TSENSE (CAF fall-through
/// and the zero-skip land on the same next-fetch word).
#[must_use]
pub fn senseget(c111: u16, c106: u16, k4745: u16, k4744: u16,
    k4746: u16, k4737: u16, k4752: u16,
    c473: u16, c474: u16) -> SensegetOut {
    let _ = k4745; // head RAND legs are forced-fall (io hardwire), dead data
    let a = mask15e(rd15(k4746), c111);
    if a != 0 && a < 0x8000 {
        return SensegetOut { a: a - 1, z: 0o2200, steps: 14,
            st473: c473, st474: c474 };
    }
    let (ac, st473, st474, base) = if a == 0 {
        (0u16, 0, 0, 15) // CCS zero: TCF skipped; TS pair runs A := 0
    } else {
        let neg = (a ^ 0xFFFF) - 1;
        (neg, c473, wr15(neg), 15) // negative: TCF + TS 0o1473 skipped
    };
    let _ = ac;
    let b = mask15e(cs15(c111), k4744);
    if b == 0 || b == 0xFFFF {
        return SensegetOut { a: b, z: 0o2176, steps: base + 4,
            st473, st474 };
    }
    let c = mask15e(rd15(c106), k4737);
    if c == 0 {
        return SensegetOut { a: 0, z: 0o2176, steps: base + 7,
            st473, st474 };
    }
    SensegetOut { a: rd15(k4752), z: 0o2176, steps: base + 8,
        st473, st474 }
}

// ============================================================================
// sw-73 batch 42 (sweep73): WHERETO / NEGLMLV / SURFAGAN / GOMANUR / WDAGAIN
// ============================================================================

/// Output of [`gomanur`] (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3741;
/// Comanche body DIFFERS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GomanurOut {
    pub a: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st1304: u16, pub st1305: u16, pub st306: u16, pub st3: u16,
}
/// GOMANUR: CA ATTCADR / EXT BZF +2 / TC MODABORT / EXT DCA BUF2 /
/// DXCH ATTCADR / CA BBANK / MASK SEVEN / ADS ATTCADR+1 / CA PRIORITY /
/// MASK PRIO37 / TS ATTPRIO / CAF KALEBCON / TS EBANK / TC POSTJUMP.
/// BZF fall (A nonzero, not -0) takes the word-3 unconditional TC:
/// 4 steps, Z = 0o3732, Q parked 0o3745. BZF taken (0 or -0, 3 steps)
/// skips it: DCA pair (C133, C134), DXCH 0o53305 masks to the low-aliased
/// pair (0o1304, 0o1305) swapping A/C1304 and L/C1305; ADS 0o7305 masks to
/// cell 0o1305 (sum stored there too); CAF loads KALEBCON (bank-pinned ROM
/// const, banked-ROM cell ignores harness writes); TS 3 latches EBANK as
/// A & 0o3400; TC POSTJUMP parks Q = 0o3761 and lands Z = 0o4635 at 15 steps.
#[must_use]
pub fn gomanur(c1304: u16, c133: u16, c134: u16, c1305: u16, c6: u16,
    c167: u16, k4757: u16, k7730: u16, k3762: u16, q0: u16) -> GomanurOut {
    let a0 = rd15(c1304);
    if a0 != 0 && a0 != 0xFFFF {
        return GomanurOut { a: a0, z: 0o3732, q: 0o3745, steps: 4,
            st1304: c1304, st1305: c1305, st306: 0, st3: 0 };
    }
    let st1304 = wr15(rd15(c133));           // DCA A := C(133), DXCH stores
    let st1305a = wr15(rd15(c134));          // DCA L := C(134), DXCH stores
    let a7 = rd15(c6);                       // CA BBANK
    let a8 = a7 & rd15(k4757);               // MASK SEVEN (pool)
    let sum = s16a(a8, rd15(st1305a));       // ADS ATTCADR+1 (cell 0o1305)
    let a11 = rd15(c167) & rd15(k7730);      // CA PRIORITY / MASK PRIO37
    let af = rd15(k3762);                    // CAF KALEBCON (bank-pinned)
    GomanurOut { a: af, z: 0o4635, q: 0o3761, steps: 15,
        st1304, st1305: wr15(sum), st306: wr15(a11), st3: af & 0o3400 }
}

/// Output of [`whereto`] (THROTTLE_CONTROL_ROUTINES.agc b0o31 @0o2203;
/// Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheretoOut {
    pub a: u16, pub l: u16, pub z: u16, pub steps: u32,
    pub st130: u16, pub st131: u16, pub st1606: u16, pub st3: u16,
}
/// WHERETO: CA EBANK5 / TS EBANK / EXT DCA LOWCRIT / DXCH L*WCR*T /
/// CA EBANK7 / TS EBANK / CS ZERO / TS PIFPSET / CS H*GHCR*T / AD FCOLD /
/// EXT BZMF LOWFCOLD / CS L*WCR*T / AD FCODD / EXT BZMF FCOMPSET /
/// CA FP / TCF FLATOUT1.
/// Both TS EBANK writes latch cell 3 := A & 0o3400, shifting the banked-RAM
/// window, so the DCA LOWCRIT pair (0o1506, 0o1507) and the FCOLD/FCODD/FP
/// reads land on the empty shifted bank (= 0). DXCH 0o52131 masks to the low
/// pair (0o130, 0o131): L takes C(131)'s raw 15-bit value, and both low
/// cells get the zeroed pair values written back. CS 0o131 then reads the
/// just-zeroed cell: A := !0 = 0xFFFF, AD FCOLD adds the windowed zero, and
/// -0 always takes BZMF LOWFCOLD at 13 steps: every leg lands Z = 0o2231
/// (the second BZMF half is dead behind the always-taken first one).
/// TS 0o55606 masks 11 bits (bit 10 survives) to the windowed cell 0o1606,
/// storing the PIFPSET complement 0o77777 there.
#[must_use]
pub fn whereto(k5014: u16, k5016: u16, k4755: u16, c131: u16) -> WheretoOut {
    let _ = k4755; // CS ZERO leg: PIFPSET := complement of the ZERO const
    let a5 = rd15(k5016);
    WheretoOut { a: 0xFFFF, l: c131 & 0o77777, z: 0o2231, steps: 13,
        st130: 0, st131: 0, st1606: 0o77777, st3: a5 & 0o3400 }
}

/// Output of [`surfagan`] (AOTMARK.agc b0o7 @0o2644; Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaganOut {
    pub a: u16, pub l: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st1: u16, pub st3: u16, pub st1550: u16,
}
/// SURFAGAN: CA CURSOR / INDEX MKDEX / TS 1 / CA SPIRAL / INDEX / TS 3 /
/// CS MARKSTAT / MASK BIT14 / EXT BZF MARKCHEX / CA MARKCNTR /
/// AD ONE / COM / AD FIVE / EXT BZMF 5MKALARM / INCR MARKCNTR (+ TCF).
/// TS 1 = live L register (cell 1); TS 3 latches EBANK := SPIRAL & 0o3400,
/// shifting the banked-RAM window so the MARKCNTR read (plain CA — the
/// EXTEND is consumed by the BZF) and the INCR see boot zero, L preserved.
/// Gate: MARKSTAT bit14 clear -> MASK result nonzero -> BZF falls. The AD
/// chain (0 + ONE, complement, + FIVE) is pool-constant, so BZMF 5MKALARM
/// is structurally unreachable from these pool words; the fall path runs
/// INCR on the windowed cell (0 -> 1) and the next-ROM-word TCF lands
/// Z = 0o2205 (GETMKS+3) with Q parked 0o2666 at 18 steps. Gate taken =
/// Z = 0o2216 (MARKCHEX) at 10 steps.
#[must_use]
pub fn surfagan(c1235: u16, c1237: u16, c1307: u16, c1550: u16,
    k4736: u16, k_one: u16, k_five: u16, q0: u16) -> SurfaganOut {
    let st1 = wr15(rd15(c1235));             // TS 1 = L := CURSOR
    let st3 = rd15(c1237) & 0o3400;          // TS 3 = EBANK latch
    let a7 = cs15(c1307) & rd15(k4736);
    if a7 == 0 || a7 == 0xFFFF {
        return SurfaganOut { a: a7, l: st1, z: 0o2216, q: q0, steps: 10,
            st1, st3, st1550: c1550 };
    }
    // TS 3 latched EBANK := SPIRAL & 0o3400. Nonzero latch moves the
    // 1000-1777 banked-RAM window: CA MARKCNTR / INCR then see the fresh
    // (zero) bank and the harness reads follow the same shifted map.
    // Zero latch leaves the seeded cell visible (BZMF can then fire).
    let shifted = st3 != 0;
    let a11 = s16a(if shifted { 0 } else { rd15(c1550) }, rd15(k_one));
    let a13 = s16a(!a11, rd15(k_five));      // COM then AD FIVE
    if !(0 < a13 && a13 < 0x8000) {          // BZMF taken (A zero or minus)
        return SurfaganOut { a: a13, l: st1, z: 0o5570, q: 0o2454, steps: 18,
            st1, st3, st1550: c1550 };       // INCR skipped
    }
    SurfaganOut { a: a13, l: st1, z: 0o2205, q: q0, steps: 18,
        st1, st3,
        st1550: if shifted { 1 } else { incr15(c1550) } }
}

/// Output of [`neglmlv`] (LANDING_ANALOG_DISPLAYS.agc b0o21 @0o2774;
/// Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeglmlvOut { pub a: u16, pub z: u16, pub steps: u32 }
/// NEGLMLV: INDEX ITEMP5 / CA LATVEL / EXT BZMF LVMINLM / CA MAXVBITS /
/// INDEX / AD LATVMETR / COM / INDEX / AD LATVEL / EXT BZMF LVMINLM /
/// EXT INDEX / SU LATVEL / INDEX / AD LATVMETR / COM / TCF ZEROLSTY.
/// `latvel_k`/`latvmetr_k`/`maxvbits_k` are the INDEX-folded operands
/// C(1700+IDX), C(1676+IDX), C(2005+IDX) (banked MAXVBITS reads the rope
/// constant; banked-ROM consts ignore harness writes). Band gates use
/// ragc's `bzmf` rule: taken unless 0 < A < 0x8000, landing Z = 0o3017
/// (4 or 12 steps). Full path: 19 steps; the tail word 0o013023 is a TCF
/// (jump-on-plus): the positive accumulator takes it, landing Z = 0o3023.
#[must_use]
pub fn neglmlv(latvel_k: u16, latvmetr_k: u16, maxvbits_k: u16) -> NeglmlvOut {
    let a1 = rd15(latvel_k);
    if !(0 < a1 && a1 < 0x8000) {
        return NeglmlvOut { a: a1, z: 0o3017, steps: 4 };
    }
    let a6 = s16a(rd15(maxvbits_k), rd15(latvmetr_k));
    let a9 = s16a(!a6, rd15(latvel_k));      // COM then AD LATVEL
    if !(0 < a9 && a9 < 0x8000) {
        return NeglmlvOut { a: a9, z: 0o3017, steps: 12 };
    }
    let a14 = s16a(a9, !rd15(latvel_k));     // SU LATVEL (ones-complement sub)
    NeglmlvOut { a: !s16a(a14, rd15(latvmetr_k)), z: 0o3023, steps: 19 }
}

/// Output of [`wdagain`] (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc b0o41
/// @0o3416; Comanche VERBATIM, shared with the Comanche055 body).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WdagainOut {
    pub a: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st137: u16, pub st124: u16, pub st143: u16, pub st776: u16,
}
/// WDAGAIN: TS WDCNT (armed-TS clamp) / CS 0o22 x3 / CS A / MASK 0o4757 /
/// INDEX A / CA pool 0o4066 / MASK pool 0o4346 / TS 0o124 / XCH 0o1776
/// (11-bit mask lands on cell 0o776) / TS 0o143 / CCS A / TS 0o1776 / TC 4635.
/// Head TS with A & 0xC000 == 0x4000 clamps A := 0o1 and eats the next slot
/// in its own step (13-step leg); otherwise 14 steps. CCS A sees the
/// XCH-loaded cell 0o776 (zero in every vector): zero arm skips the
/// restoring TS 0o1776, so cell 0o776 keeps the MASK value. All legs land
/// Z = 0o4635, Q parked 0o3435, A = 0.
#[must_use]
pub fn wdagain(a0: u16, c22: u16, c776: u16, k4757: u16, k4066: u16,
    k4346: u16) -> WdagainOut {
    let clamp = (a0 & 0xC000) == 0x4000;
    let a5 = !cs15(c22);                     // CS 0o22 x3 collapse, then CS A
    let _ = a5 & rd15(k4757);                // MASK leg (INDEX A folds A into
                                             // the CA kaddr: vectors pin it 0)
    let a8 = rd15(k4066) & rd15(k4346);      // CA RELTAB / MASK DSPMSK
    let a9 = rd15(c776);                     // XCH swap: A := C(0o776)
    WdagainOut { a: a9, z: 0o4635, q: 0o3435,
        steps: if clamp { 13 } else { 14 },
        st137: wr15(a0), st124: wr15(a8), st143: wr15(a9),
        st776: wr15(a8) }                    // CCS-zero skips the restore TS
}

// ============================================================================
// sw-74 batch 43 (sweep74): RRAUTCHK / RRCDUCHK / RRGIMON / MONREPOS
// (T4RUPT_PROGRAM.agc bank 0o6; all four Comanche-absent)
// ============================================================================

/// Output of [`rrautchk`] (T4RUPT_PROGRAM.agc b0o6 @0o3006; Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrautchkOut {
    pub a: u16, pub l: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st110: u16,
}
/// RRAUTCHK: CA RADMODES / EXT RXOR CHAN33 / MASK AUTOMBIT / EXT BZF
/// RRCDUCHK / LXCH RADMODES / EXT RXOR LCHAN / MASK OCT05776 / TS RADMODES /
/// MASK BIT2 / CCS A / TCF RRCDUCHK-3 / CA OCT10001 / ADS RADMODES /
/// CAF ONE / TC WAITLIST (EBANK=/2CADR tail dead behind the pin).
/// CHAN33 read is hardwired 0o77777: RXOR complements RADMODES; MASK
/// AUTOMBIT (0o2) -> BZF taken iff bit1 SET at entry (masked complement 0),
/// landing Z = 0o3037 with no Q park at 6 steps. Fall: LXCH swaps L (raw
/// seed view wr15(rd15(l0))) into RADMODES and moves C(110) into L raw;
/// RXOR L XORs A(=2) with the just-swapped cell; MASK 0o5776 then TS store
/// MASK BIT2: 0o5776 keeps bit 1, and BZF-fall means bit 1 CLEAR at entry,
/// so the masked result is always 2: the CCS zero arm (CA OCT10001/ADS/CAF
/// ONE/TC WAITLIST tail) and the CCS negative arm are structurally dead
/// under ragc's hardwired CHAN33 read (asserted by the 14-step leg).
/// Positive arm: A := 1, TCF lands Z = 0o3034 at 14 steps.
#[must_use]
pub fn rrautchk(c110: u16, l0: u16, k4752: u16, k5776: u16) -> RrautchkOut {
    let c15 = c110 & 0o77777;
    // RXOR CHAN33 (io hardwired 0o77777): 15-bit complement of C(110).
    let a2 = mask15e(se16(c15 ^ 0o77777), k4752);
    if a2 == 0 || a2 == 0xFFFF {
        return RrautchkOut { a: a2, l: 0, z: 0o3037, q: 0, steps: 6,
            st110: c110 };
    }
    // LXCH: cell := wr15(rd15(l0)), L raw := C(110).
    let st110a = wr15(rd15(l0));
    let a5 = se16((k4752 & 0x7FFF) ^ (c15 & 0x7FFF)); // RXOR L (= old cell)
    let a6 = mask15e(a5, k5776);                      // MASK OCT05776
    let st110b = wr15(a6);                            // TS (unarmable clamp)
    let a8 = mask15e(st110b, k4752);                  // MASK BIT2 (== 2 here)
    RrautchkOut { a: a8 - 1, l: c15, z: 0o3034, q: 0, steps: 14,
        st110: st110b }
}

/// Output of [`rrcduchk`] (T4RUPT_PROGRAM.agc b0o6 @0o3037; Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrcduchkOut {
    pub a: u16, pub l: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st110: u16,
}
/// RRCDUCHK: CA RADMODES / EXT RXOR CHAN30 / MASK RCDUFBIT / EXT BZF
/// RRGIMON / CAF AUTOMBIT / MASK RADMODES / CCS A / TCF NORRGMON /
/// CAF RCDUFBIT / LXCH RADMODES / EXT RXOR L / TS RADMODES / CA RADMODES /
/// MASK 13,7,2 / CCS A / TCF TRKFLCDU / CS FLAGWRD0 / MASK RNDVZBIT /
/// CCS A / TCF TRKFLCDU / TC ALARM (OCT + TRKFLCDU tail dead behind pins).
/// CHAN30 read = 0o37775 (ascend engine) -> RXOR flips those bits of
/// RADMODES; MASK RCDUFBIT (0o100) -> BZF taken iff bit7 CLEAR (6 steps,
/// Z = 0o3071, no park). Fall: CAF AUTOMBIT(2) & MASK RADMODES leaves
/// {0, 2} (negative arm unreachable): nonzero -> A := 1, TCF NORRGMON at
/// 10 steps (Z = 0o3126); zero -> LXCH pair swap with live L, RXOR ch1 =
/// LIVE L (= old cell110), TS (se-fed, unarmable) stores 0o100 ^ cell110,
/// CA re-reads it, MASK 0o4615 = 0o10102: the BZF-fall gate forces bit
/// 0o100 into the XORed value and 0o10102 keeps it, so the mask result is
/// always nonzero — the CS FLAGWRD0 / MASK RNDVZBIT / TC ALARM words and
/// the CCS zero/negative arms are structurally dead under ragc's 0o37775
/// CHAN30 read (asserted by the 18-step leg): A-1, TCF TRKFLCDU
/// Z = 0o3070 at 18 steps (the CCS-zero skip is free: word indices 0..18
/// minus the skipped first TCF).
#[must_use]
pub fn rrcduchk(c110: u16, l0: u16, k4752: u16, k4745: u16,
    k4615: u16, ch30: u16) -> RrcduchkOut {
    let c15 = c110 & 0o77777;
    let a2 = mask15e(se16(c15 ^ (ch30 & 0o77777)), k4745);
    if a2 == 0 || a2 == 0xFFFF {
        return RrcduchkOut { a: a2, l: 0, z: 0o3071, q: 0, steps: 6,
            st110: c110 };
    }
    let a7 = mask15e(rd15(k4752), c15); // CAF AUTOMBIT / MASK RADMODES
    if a7 != 0 {
        return RrcduchkOut { a: a7 - 1, l: 0, z: 0o3126, q: 0, steps: 10,
            st110: c110 };
    }
    // CCS zero arm: A := 0 then CAF RCDUFBIT (se 0o100), LXCH, RXOR live-L.
    let st110a = wr15(rd15(l0));       let _ = st110a; // LXCH stores L view
    let a9 = se16(rd15(k4745) ^ c15);  // RXOR L (live L = old C(110))
    let st110b = wr15(a9);             // TS RADMODES (unarmable clamp)
    let a11 = mask15e(rd15(st110b), k4615); // MASK 13,7,2 pool 0o4615 (!= 0)
    RrcduchkOut { a: a11 - 1, l: c15, z: 0o3070, q: 0, steps: 18,
        st110: st110b }
}

/// Output of [`rrgimon`] (T4RUPT_PROGRAM.agc b0o6 @0o3071; Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrgimonOut { pub a: u16, pub z: u16, pub q: u16, pub steps: u32 }
/// RRGIMON: CA FLAGWRD5 / MASK NORRMBIT / CCS A / TCF NORRGMON /
/// CS FLAGWRD7 / MASK AVEGFBIT / CCS A / TCF +5 / CA FLAGWRD6 /
/// MASK MUNFLBIT / CCS A / TCF NORRGMON / CAF OCT32002 / MASK RADMODES /
/// CCS A / TCF NORRGMON / TC RRLIMCHK (ADRES/TCF tail dead behind pins).
/// The CA head word 0o30101 is a PLAIN CA (word truth beats the PAL CAE
/// text). Every gate mask is a single pool bit < 0o4000 (0o10/0o20/0o200)
/// so only the CCS zero/positive arms are reachable (vectors keep RADMODES
/// bit14 clear of the 0o32002 gate so the fourth CCS stays in-band too).
/// Gates fire on MASK output NONZERO; the CS-fed gate 2 inverts: it fires
/// iff FLAGWRD7's AVEGFBIT is CLEAR (CS = complement read).
/// Every CCS-zero skip frees the skipped TCF's slot: cumulative executed-
/// word legs gate1 -> 4 Z = 0o3126; gate3 -> 10 Z = 0o3126; gate4 -> 13
/// Z = 0o3126; all pass -> TC RRLIMCHK at 13 Z = 0o4523 Q = 0o3112.
/// Gate 2's TCF lands ON the CAF OCT32002 word (the +5 label == the CAF
/// cell), so its leg executes that CAF too: 8 steps, A := C(0o3135) =
/// 0o32002, Z = the MASK cell 0o3106.
#[must_use]
pub fn rrgimon(f101: u16, f102: u16, f103: u16, c110: u16, knorrmbit: u16,
    kavegfbit: u16, kmunflbit: u16, k32002: u16) -> RrgimonOut {
    let a2 = mask15e(rd15(f101), knorrmbit);
    if a2 != 0 {
        return RrgimonOut { a: a2 - 1, z: 0o3126, q: 0, steps: 4 };
    }
    let a6 = mask15e(cs15(f103), kavegfbit);
    if a6 != 0 {
        return RrgimonOut { a: rd15(k32002), z: 0o3106, q: 0, steps: 8 };
    }
    let a10 = mask15e(rd15(f102), kmunflbit);
    if a10 != 0 {
        return RrgimonOut { a: a10 - 1, z: 0o3126, q: 0, steps: 10 };
    }
    let a14 = mask15e(rd15(k32002), c110 & 0o77777);
    if a14 != 0 {
        return RrgimonOut { a: a14 - 1, z: 0o3126, q: 0, steps: 13 };
    }
    RrgimonOut { a: 0, z: 0o4523, q: 0o3112, steps: 13 }
}

/// Output of [`monrepos`] (T4RUPT_PROGRAM.agc b0o6 @0o3115; Comanche-absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonreposOut {
    pub a: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub st110: u16, pub ch12: u16,
}
/// MONREPOS: CAF REPOSBIT / ADS RADMODES / CS OCT20002 / EXT WAND CHAN12 /
/// CAF TWO / TC WAITLIST (EBANK=/2CADR tail dead behind the pin).
/// Single leg: REPOSBIT (0o2000) + se(cell110) end-around ADS stores the
/// sum in RADMODES; CS OCT20002 (se 0o20002 = 0xA002 -> complement 0x5FFD)
/// ANDs with the seeded CHAN12 io cell (visible writeback, bits < 0o4000
/// survive the se store); CAF TWO overwrites A; TC WAITLIST parks
/// Q = 0o3124 and lands Z = 0o5203 at 7 steps.
#[must_use]
pub fn monrepos(c110: u16, ch12: u16, k4741: u16, k20002: u16,
    k4752: u16) -> MonreposOut {
    let sum = s16a(rd15(k4741), rd15(c110)); // CAF REPOSBIT / ADS
    let st110 = wr15(sum);
    let a3 = cs15(k20002);                   // CS OCT20002 window cell
    // EXT WAND ch12: read_s15(REG_A) = overflow_correction(A) & 0x7FFF.
    let wand = (overflow_correction(a3) & 0x7FFF) & (ch12 & 0x7FFF);
    MonreposOut { a: rd15(k4752), z: 0o5203, q: 0o3124, steps: 7,
        st110, ch12: wand }
}

// ============================================================================
// sw-75 batch-44: C13STAL1 / WAKETEST / DOSHIFT / RADAREAD
// ============================================================================

/// ragc `ts` clamp arm: returns (new A, slot eaten). The cell store is
/// wr15 of the PRE-clamp A (ts() mutates A in the arms but stores `a`).
#[inline]
fn ts_clamp75(a: u16) -> (u16, bool) {
    match a & 0o140000 {
        0o100000 => (0o177776, true),
        0o040000 => (0o000001, true),
        _ => (a, false),
    }
}

/// ragc `bzf`: raw-register zero test (0 or ones-complement -0).
#[inline]
fn bzf75(a: u16) -> bool { a == 0 || a == 0xFFFF }

/// ragc `bzmf`: jump unless 0 < A < 0x8000 (raw register).
#[inline]
fn bzmf_jump75(a: u16) -> bool { !(a > 0x0000 && a < 0x8000) }

/// ragc `das k` (k > 0, bias k-1): DP ones-complement add of (A, L) plus
/// (C(k-1), C(k)). Returns (A token, upper store, lower store); L becomes 0.
fn das_pair75(a: u16, l: u16, w1: u16, w2: u16) -> (u16, u16, u16) {
    let mut res_upper = s16a(a, rd15(w1));
    let mut res_lower = s16a(rd15(l), rd15(w2));
    match res_lower & 0o140000 {
        0o040000 => {
            res_upper = s16a(res_upper, 0o000001);
            res_lower = overflow_correction(res_lower);
        }
        0o100000 => {
            res_upper = s16a(res_upper, 0o177776);
            res_lower = overflow_correction(res_lower);
        }
        _ => {}
    }
    let tok = match res_upper & 0o140000 {
        0o040000 => 0o000001u16,
        0o100000 => 0o177776u16,
        _ => 0o000000u16,
    };
    (tok, wr15(res_upper), wr15(res_lower))
}

/// ragc CCS arms over a 15-bit cell: cells can only be 0 or positive, so
/// the -0/negative arms are structurally dead; returns new A.
#[inline]
fn ccs75(c: u16) -> u16 {
    if c == 0 { 0 } else { c - 1 }
}

/// Output of [`c13stal1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct C13Stal1Out {
    pub a: u16, pub z: u16, pub q: u16, pub l: u16, pub steps: u32,
    pub fsav: u16,
}

/// C13STAL1 (P20-P25.agc b0o17 @0o2022, Comanche-absent): TS C13FSAV /
/// CA BIT4 (pool 0o4750 = 0o10) / EXT RAND 13 / EXT BZF 0o2050. The BZF
/// arm lands ON the shared tail LXCH Q @0o2050 (7 steps; 6 when the TS
/// clamp eats the CA slot). Fall path: NOOP, EXT READ 4, AD RADTIME,
/// AD BIT14 x2 (pool 0o4736 = 0o20000), XCH L, CA C13STALL (window ROM
/// cell 0o2053 = 0o000440), AD RADDEL, EXT SU L, EXT BZMF 0o2050
/// (jump unless 0<A<0x8000), AD window cell 0o2054 = 0o077754
/// (rd15 = -0o13 ones-complement), EXT BZMF 0o2030 (in-band A falls),
/// LXCH Q: Q := rd15(L cell), L := wr15(Q).
#[must_use]
pub fn c13stal1(a0: u16, io13: u16, io4: u16, radtime: u16, raddel: u16,
    l0: u16, q0: u16) -> C13Stal1Out {
    let fsav = wr15(a0);
    let (a1, eat) = ts_clamp75(a0);
    let mut steps = if eat { 1u32 } else { 2 };      // TS (+ CA if alive)
    let a2 = if eat { a1 } else { rd15(0o000010) };
    steps += 2;                                       // EXT + RAND 13
    let a3 = rd15((overflow_correction(a2) & 0x7FFF) & (io13 & 0x7FFF));
    steps += 2;                                       // EXT + BZF
    let tail = |a: u16, lcell: u16, steps: u32| C13Stal1Out {
        a, z: 0o2051, q: rd15(lcell), l: wr15(q0), steps: steps + 1, fsav };
    if bzf75(a3) { return tail(a3, l0, steps); }
    steps += 1;                                       // NOOP
    steps += 2;                                       // EXT + READ 4
    let mut a = rd15(io4);
    a = s16a(a, rd15(radtime)); steps += 1;           // AD RADTIME (10)
    a = s16a(a, rd15(0o020000)); steps += 1;          // AD BIT14 (11)
    a = s16a(a, rd15(0o020000)); steps += 1;          // AD BIT14 (12)
    let lcell = wr15(a);                              // XCH L (13)
    a = rd15(l0); steps += 1;
    a = rd15(0o000440); steps += 1;                   // CA C13STALL (14)
    a = s16a(a, rd15(raddel)); steps += 1;            // AD RADDEL (15)
    steps += 2;                                       // EXT + SU L (17)
    a = s16a(a, !rd15(lcell));
    steps += 2;                                       // EXT + BZMF (19)
    if bzmf_jump75(a) { return tail(a, lcell, steps); } // -> 0o2050 tail
    a = s16a(a, rd15(0o077754)); steps += 1;          // AD window 0o2054 (20)
    steps += 2;                                       // EXT + BZMF (22)
    if bzmf_jump75(a) {
        // Would jump onto the NOOP at 0o2030; unreachable for in-band A.
        return C13Stal1Out { a, z: 0o2030, q: q0, l: wr15(lcell),
            steps, fsav };
    }
    tail(a, lcell, steps)                             // fall to LXCH Q (23)
}

/// Output of [`waketest`]. Cells not listed keep their seed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaketestOut {
    pub a: u16, pub z: u16, pub steps: u32,
    pub newprio: u16, pub newloc: u16, pub newloc1: u16, pub priority: u16,
    pub hit170: bool,
}

/// WAKETEST (EXECUTIVE.agc b0o1 @0o3045, Comanche055-shared VERBATIM):
/// CS NEWLOC / INDEX LOCCTR / AD LOC(idx) / EXT BZF +2 / TCF JOBWAKE3.
/// Match (A = +-0): BZF lands on +07 (TCF free): the fold hits ONLY the
/// word right after each INDEX (engine clears idx_val during the next
/// decode), so CS PRIORITY reads C(0o167+idx) but TS NEWPRIO still writes
/// cell 0o063. Chain: CS/MASK FBANKMSK(0o76000), MASK NEWLOC, AD 2K
/// (pool 0o4741 = 0o2000), XCH NEWLOC, MASK FBANKMSK, AD BANKSET(0o165+idx),
/// TS NEWLOC+1(0o066), CCS LOCCTR, TCF SETLOC (0o2662; skipped on the CCS
/// zero arm -> TCF SPECTEST 0o2652). 20 steps; mismatch exits at 6 with
/// the TCF JOBWAKE3 jump (Z = 0o3036).
#[must_use]
pub fn waketest(locctr: u16, c65: u16, c1xx: [u16; 8], fbanks: u16,
    k2000: u16) -> WaketestOut {
    let mut a = cs15(c65);
    a = s16a(a, rd15(c1xx[locctr as usize & 3]));   // AD LOC 164+idx
    if !bzf75(a) {
        return WaketestOut { a, z: 0o3036, steps: 6, newprio: 0,
            newloc: 0, newloc1: 0, priority: 0, hit170: false };
    }
    // 6 steps to here (CS INDEX AD EXT BZF-lands-on-+07).
    let idx = locctr as usize & 3;
    let cs2 = cs15(if idx == 1 { c1xx[4] } else { c1xx[3] }); // C(167+idx)
    let cs3 = cs15(fbanks);
    a = mask15e(cs3, c65);
    a = s16a(a, rd15(k2000));                         // AD 2K
    let newloc = wr15(a);                             // XCH NEWLOC stores it
    a = rd15(c65);                                    // XCH loads old C65
    a = mask15e(a, fbanks);
    a = s16a(a, rd15(c1xx[1 + idx]));                // AD BANKSET 165+idx
    let newloc1 = wr15(a);                            // TS 0o066
    a = ccs75(locctr);
    let z = if locctr == 0 { 0o2652 } else { 0o2662 };
    WaketestOut { a, z, steps: 20, newprio: wr15(cs2), newloc, newloc1,
        priority: wr15(cs2), hit170: (locctr & 1) == 1 }
}

/// Output of [`doshift`]. Cells not listed keep their seed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoshiftOut {
    pub a: u16, pub z: u16, pub l: u16, pub steps: u32,
    pub shftflag: u16, pub k2central: u16, pub k2theta: u16,
    pub k2theta_1: u16,
}

/// DOSHIFT (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3536, Comanche-absent):
/// CA ININDEX / EXT MP BIT14 (pool 0o4736 = 0o20000) / ADS SHFTFLAG /
/// EXT BZF ADDITIN (0o3562: +-0 taken, 6 steps). Live path: INDEX SHFTFLAG
/// (fold hits only the next CA: pool 0o4735+idx), XCH K2CNTRAL,
/// EXT MP K2CNTRAL, DAS K2THETA (bias k-1 -> (1736,1737)), XCH K2CNTRAL,
/// EXT MP K2CNTRAL+1, ADS K2THETA+1, TS L. TS then TCF +2 jumps to
/// NEGUSUM-4 (Z = 0o3561, 18 steps; ADS K2THETA unrun). An armed TS clamp
/// instead eats the TCF slot: leg ends Z = 0o3560 at 17 steps (vec d2).
#[must_use]
pub fn doshift(inindex: u16, shftflag: u16, k2central: u16,
    k2central_1: u16, k2theta: u16, k2theta_1: u16,
    poolfold: u16) -> DoshiftOut {
    let a0 = rd15(inindex);
    let (a1, l1) = mp_pair(a0, 0o020000);             // EXT MP BIT14
    let a2 = s16a(a1, rd15(shftflag));                // ADS SHFTFLAG
    let sf = wr15(a2);                                // stored SHFTFLAG
    if bzf75(a2) {
        return DoshiftOut { a: a2, z: 0o3562, l: l1, steps: 6, shftflag: sf,
            k2central, k2theta, k2theta_1 };
    }
    let a3 = rd15(poolfold);                          // CA pool 0o4735+idx
    let k0 = wr15(a3);                                // XCH K2CNTRAL stores
    let a4 = rd15(k2central);
    let (a5, l5) = mp_pair(a4, k0);                   // EXT MP K2CNTRAL
    let (tok, up, lo) = das_pair75(a5, l5, k2theta, k2theta_1); // DAS
    let a6 = rd15(k0);                                // XCH K2CNTRAL again
    let (a7, _l7) = mp_pair(a6, k2central_1);         // EXT MP K2CNTRAL+1
    let a8 = s16a(a7, rd15(lo));                      // ADS K2THETA+1
    let t1 = wr15(a8);                                // cell 1737
    let (a9, eat) = ts_clamp75(a8);                   // clamp value + slot eat
    let lcell = wr15(a8);                             // TS L store (pre-clamp)
    // Armed TS eats the TCF +2 slot (Z -> 0o3560, leg ends, 17 steps);
    // unarmed: TCF +2 jumps to 0o3561 (18 steps).
    let (z, steps) = if eat { (0o3560, 17) } else { (0o3561, 18) };
    DoshiftOut { a: a9, z, l: lcell, steps, shftflag: sf,
        k2central: wr15(tok), k2theta: up, k2theta_1: t1 }
}

/// Output of [`radaread`]. Cells not listed keep their seed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadareadOut {
    pub a: u16, pub z: u16, pub q: u16, pub l: u16, pub steps: u32,
    pub bankrupt: u16, pub qrupt: u16, pub dnindex: u16,
    pub dnrrange_1: u16, pub ttotig: u16, pub ttotig_1: u16,
    pub took_loop_leg: bool,
}

/// RADAREAD (P20-P25.agc b0o25 @0o3157, Comanche-absent): EXT ROR
/// SUPERBNK (io ch7 = 0 while superbank is off -> A := se(oc(A) & 0x7FFF),
/// which makes the following TS BANKRUPT clamp structurally dead),
/// TS BANKRUPT, EXT QXCH QRUPT (cell 0o12 <-> Q), EXT DCA TTOGO (A :=
/// C(0o1453), L := C(0o1454) via the k-1 bias), EXT DXCH TTOTIG (k-1 ->
/// A <-> 1271, L <-> 1272), CA SEVEN, EXT RAND CHAN13, TS DNINDEX,
/// EXT BZF TRYCOUNT (0o3200: 14 steps). Live leg: CA RNRAD, INDEX DNINDEX,
/// TS DNRRANGE-1 (fold k = 0o1327 + idx): 17 steps, Z = 0o3200.
#[must_use]
pub fn radaread(a0: u16, io13: u16, qrupt: u16, l0: u16, q0: u16,
    tto: (u16, u16), ttotig: (u16, u16), ca0: u16) -> RadareadOut {
    let a1 = rd15((overflow_correction(a0) & 0x7FFF)); // EXT ROR ch7 = 0
    let bankrupt = wr15(a1);                           // TS BANKRUPT (no clamp)
    let q = rd15(qrupt);                               // EXT QXCH: Q := C(12)
    let qrupt_new = wr15(q0);                          // C(12) := wr15(Q)
    let (a2, l) = (rd15(tto.0), tto.1);                // EXT DCA (k-1, k)
    // EXT DXCH TTOTIG: bias k-1 -> swap L <-> C(1272), A <-> C(1271).
    let a3 = rd15(ttotig.0);
    let t0 = wr15(a2);                                 // C(1271) := old A
    let t1 = wr15(l);                                  // C(1272) := old L
    let a4 = rd15(0o000007);                           // CA SEVEN
    let a5 = rd15((overflow_correction(a4) & 0x7FFF) & (io13 & 0x7FFF));
    let dnindex = wr15(a5);                            // TS DNINDEX
    if bzf75(a5) {
        return RadareadOut { a: a5, z: 0o3200, q, l: rd15(ttotig.1), steps: 14,
            bankrupt, qrupt: qrupt_new, dnindex, dnrrange_1: 0,
            ttotig: t0, ttotig_1: t1, took_loop_leg: false };
    }
    let a6 = rd15(ca0);                                 // CA C(0o46) hw reg
    let _ = a3;
    RadareadOut { a: a6, z: 0o3200, q, l: rd15(ttotig.1), steps: 17,
        bankrupt, qrupt: qrupt_new, dnindex,
        dnrrange_1: wr15(a6),                          // TS k = 0o1327+idx
        ttotig: t0, ttotig_1: t1, took_loop_leg: true }
}


// ============================================================================
// sw-76 batch-45: SERVIDLE / ABTKLEAN / PHSCHNG2 / MARKCHEX
// ============================================================================

/// Output of [`servidle`]. Cells not listed keep their seed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServidleOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub f7: u16, pub f11: u16, pub avg1: u16, pub avg2: u16,
    /// cells 751,752 (PHASE1) 753,754 (PHASE2) 755,756 (PHASE3)
    /// 757,760 (PHASE4) 763,764 (PHASE6)
    pub ph: [u16; 10],
}

/// SERVIDLE (SERVICER.agc b0o27 @0o3322, LM-only, Comanche-absent):
/// EXT DCA SVEXTADR (pair of window-ROM cells 3357/3360, live words
/// 0o003746/0o064067) / DXCH AVGEXIT (k-1,k = 1251,1252) / CS FLAGWRD7 /
/// MASK IDLEFBIT (pool 4745 = 0o100) / ADS FLAGWRD7 (single-cell, sw-52) /
/// CA LRBYBIT (pool 4735 = 0o40000 -> se 0xC000: TS clamp band 11, dead) /
/// TS FLGWRD11 / EXT DCA NEG0 (pool pair 4754,4755) / DXCH -PHASE1
/// (751,752) / CA FLAGWRD6 / MASK MUNFLBIT (0o200) / CCS A. MUNFLAG set:
/// plus arm A-1, ragc TCF +4 UNCONDITIONAL (sw-75) skips the PHASE2 clear
/// -> 26 steps. MUNFLAG clear: CCS-zero skips the TCF, PHASE2 pair cleared
/// -> 28 steps. Tail clears PHASE3 (755,756) + PHASE6 (763,764), CA OCT33
/// (pool 4764 = 0o33) / TS L / CS A / DXCH -PHASE4 (757,760) / TCF
/// WHIMPER (Z = 0o5634, no Q park: q passes through).
#[must_use]
pub fn servidle(f7: u16, f6: u16, avg1: u16, avg2: u16,
    p1: (u16, u16), p2: (u16, u16), p3: (u16, u16), p4: (u16, u16),
    p6: (u16, u16), q0: u16, svext: (u16, u16)) -> ServidleOut {
    let mut a = rd15(svext.0);                             // DCA: A := se
    let mut l = svext.1;                                  //      L := raw
    let avg1n = a & 0o77777; a = rd15(avg1);               // DXCH pair
    let avg2n = l & 0o77777; l = avg2;
    a = cs15(f7);                                         // CS FLAGWRD7
    a = mask15e(a, 0o000100);                             // MASK IDLEFBIT
    a = s16a(a, f7 & 0o77777);                            // ADS FLAGWRD7
    let f7n = a & 0o77777;
    a = rd15(0o040000);                                   // CA LRBYBIT: se
    let (ta, _) = ts_clamp75(a);
    a = ta;
    let f11n = 0o040000 & 0o77777;                        // TS stores raw se
    let mut ph = [0u16; 10];
    a = 0xFFFF; l = 0;                                    // EXT DCA NEG0
    ph[0] = a & 0o77777; a = rd15(p1.0);                   // DXCH PHASE1
    ph[1] = l & 0o77777; l = p1.1;
    a = rd15(f6);                                         // CA FLAGWRD6
    a = mask15e(a, 0o000200);                             // MASK MUNFLBIT
    let mut steps = 14;
    if a == 0 {
        steps += 3;                                       // EXT DCA DXCH
        ph[2] = 0o77777; ph[3] = 0;                       // clear PHASE2
        a = rd15(p2.0); l = p2.1;
    } else {                                              // TCF +4 uncond
        a -= 1; steps += 1;
        ph[2] = p2.0 & 0o77777; ph[3] = p2.1 & 0o77777;    // skipped, seeds
    }
    a = 0xFFFF; l = 0; steps += 2;
    ph[4] = a & 0o77777; a = rd15(p3.0);                   // DXCH PHASE3
    ph[5] = l & 0o77777; l = p3.1; steps += 1;
    a = 0xFFFF; l = 0; steps += 2;
    ph[8] = a & 0o77777; a = rd15(p6.0);                   // DXCH PHASE6
    ph[9] = l & 0o77777; l = p6.1; steps += 1;
    a = 0o000033; steps += 1;                             // CAF OCT33
    l = 0o000033; steps += 1;                             // TS L raw store
    a = cs15(0o000033); steps += 1;                       // CS A
    ph[6] = a & 0o77777; a = rd15(p4.0);                   // DXCH PHASE4
    ph[7] = l & 0o77777; l = p4.1; steps += 1;
    ServidleOut { a, l, q: q0, z: 0o5634, steps: steps + 1, f7: f7n,
        f11: f11n, avg1: avg1n, avg2: avg2n, ph }         // TCF WHIMPER
}

/// Output of [`abtklean`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbtkleanOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    /// cells 751,752 (PHASE1) 755,756 (PHASE3) 763,764 (PHASE6)
    pub ph: [u16; 6],
}

/// ABTKLEAN (FRESH_START_AND_RESTART.agc b0o5 @0o2653, Comanche-absent):
/// three EXT DCA NEG0 (pool pair 4754,4755 = -0) / DXCH -PHASEx clears
/// (PHASE3 pair 755,756; PHASE1 751,752; PHASE6 763,764), then `TC Q` =
/// word 0o000002: raw land on cell 2 (Z = 0o2) with Q parked own+1 =
/// 0o2665 (TC always parks, sw-13). A/L seeds die in the first DCA.
#[must_use]
pub fn abtklean(p3: (u16, u16), p1: (u16, u16), p6: (u16, u16))
    -> AbtkleanOut {
    let mut ph = [0u16; 6];
    // EXT DCA NEG0 (pool 4754=0o77777, 4755=0): A := se(0o77777) = -0.
    // Each DXCH stores A=0o77777 (raw -0 & 0o77777) and L=0 before
    // loading the (se, raw) pair back.
    ph[2] = 0o77777; ph[3] = 0;                           // DXCH PHASE3
    let (a, l) = (rd15(p3.0), p3.1);
    ph[0] = 0o77777; ph[1] = 0;                           // DXCH PHASE1
    let (a, l) = (rd15(p1.0), p1.1);
    ph[4] = 0o77777; ph[5] = 0;                           // DXCH PHASE6
    let (a, l) = (rd15(p6.0), p6.1);
    AbtkleanOut { a, l, q: 0o2665, z: 0o0002, steps: 10, ph } // TC Q
}

/// Output of [`phschng2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Phschng2Out {
    pub a: u16, pub l: u16, pub z: u16, pub steps: u32,
    pub tempg: u16, pub tempp: u16, pub tempsw: u16, pub tbbcn: u16,
    /// TS PHASE1-2 landed-cell contents; valid iff ts_leg.
    pub ts_cell: u16, pub ts_addr: u16, pub ts_leg: bool,
}

/// PHSCHNG2 (PHASE_TABLE_MAINTENANCE.agc b0o10 @0o2224, Comanche-absent):
/// word 0o022073 runs as the sw-59 QXCH-shape swap (C(73) <-> L display,
/// A untouched). CA TEMPSW / MASK OCT7 (4757) / AD A (DOUBLE pseudo
/// assembled as the real AD word 0o60000 -- revisits the sw-75 COARS1
/// DOUBLE cull premise, engine word truth) / TS TEMPG / CA / MASK
/// OCT17770 (5030) / EXT MP BIT12 (4740 = 0o4000) / TS TEMPP / CA / MASK
/// OCT60000 (4101 = 0o60000) / XCH TEMPSW / MASK OCT14000 (5024 = 0o14000)
/// / CCS A. Mask output is <0x2000 (OCT14000 = 0o14000 has no bit14):
/// the -0/negative CCS arms are dead. Zero: CCS skips the TCF,
/// CA TEMPP / NDX TEMPG (one-shot fold: C(61) is the root's own TS value,
/// sw-36) / TS PHASE1-2 (k = (750+fold) & 1777); leg ends at the
/// next-section head 0o2247, 18 steps. Nonzero: CCS A-1 then ragc
/// UNCONDITIONAL TCF ONEORTWO (0o5370), 16 steps.
#[must_use]
pub fn phschng2(c65: u16, c73: u16, l0: u16) -> Phschng2Out {
    let tbbcn = l0 & 0o77777;                             // LXCH: cell := raw
    let l = c73;                                          // L := raw C(73)
    let mut a = rd15(c65);                                // CA TEMPSW: se
    a = mask15e(a, 0o000007);                             // MASK OCT7
    a = s16a(a, a);                                       // AD A (DOUBLE)
    let tempg = a & 0o77777;                              // TS TEMPG
    a = rd15(c65);                                        // CA TEMPSW
    a = mask15e(a, 0o017770);                             // MASK OCT17770
    let (ah, al) = mp_pair(a, 0o004000);                  // EXT MP BIT12
    let l = al;                                           // L := dp low
    let (a2, _) = ts_clamp75(ah);                         // TS TEMPP clamp
    let tempp = ah & 0o77777;                             // cell := raw
    let mut a = a2;
    a = rd15(c65);                                         // CA TEMPSW reload
    a = mask15e(a, 0o060000);                             // MASK OCT60000
    let tempsw = a & 0o77777;                             // XCH cell := raw
    a = rd15(c65);                                        // XCH A := se seed
    a = mask15e(a, 0o014000);                             // MASK OCT14000
    if a == 0 {                                           // CCS A zero
        a = rd15(tempp);                                  // CA TEMPP
        let k = (0o0750 + (tempg & 0o7777)) & 0o1777;     // NDX TEMPG fold
        let ts_cell = a & 0o77777;                        // TS PHASE1-2
        let (a, _) = ts_clamp75(a);
        return Phschng2Out { a, l, z: 0o2247, steps: 18, tempg, tempp,
            tempsw, tbbcn, ts_cell, ts_addr: k, ts_leg: true };
    }
    Phschng2Out { a: a - 1, l, z: 0o5370, steps: 16, tempg, tempp,
        tempsw, tbbcn, ts_cell: 0, ts_addr: 0, ts_leg: false } // TCF ONEORTWO
}

/// Output of [`markchex`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkchexOut {
    pub a: u16, pub l: u16, pub z: u16, pub steps: u32,
    pub markstat: u16, pub xymark: u16, pub mkdex: u16,
}

/// MARKCHEX (AOTMARK.agc b0o7 @0o2216, Comanche-absent): CS MARKSTAT
/// (1307) / MASK BIT12 (4740 = 0o4000) / ADS MARKSTAT (single-cell, sw-52)
/// / MASK LOW9 (5004 live) / TS XYMARK (1551, EBANK-window era) / CAF ZERO
/// (4755) / TS MKDEX (1552) / CA MARKSTAT / MASK PRIO3 (5015 live) / TS L
/// (cell 1 = live L, sw-69; 0xC000-style se images leave clamp band 11 --
/// asserted unarmed by the vectors) / CAF PRIO3 / EXTEND / RXOR LCHAN
/// (ch1 = LIVE L display, sw-72) / EXTEND / EXTEND / BZF AVESTAR (0o2241,
/// 16 steps taken) else fall to next-section head 0o2236 (16 steps).
/// A = ((m & PRIO3 raw-masked) ^ L-stored) se-form: taken iff +-0.
#[must_use]
pub fn markchex(ms: u16, low9: u16, prio3: u16, l0: u16, q0: u16)
    -> MarkchexOut {
    let _ = (l0, q0);                                     // overwritten below
    let mut a = cs15(ms);                                 // CS MARKSTAT
    a = mask15e(a, 0o004000);                             // MASK BIT12
    a = s16a(a, rd15(ms));                                // ADS MARKSTAT
    let markstat = wr15(a);
    a = mask15e(a, low9);                                 // MASK LOW9
    let xymark = wr15(a);                                 // TS XYMARK
    a = 0;                                                // CAF ZERO
    let mkdex = 0u16;                                     // TS MKDEX = 0
    a = rd15(markstat);                                   // CA MARKSTAT(new)
    a = mask15e(a, prio3);                                // MASK PRIO3
    let lcell = wr15(a);                                  // TS L
    a = rd15(prio3);                                      // CAF PRIO3
    // EXT RXOR LCHAN: A := se-form of oc(A) ^ (L raw & 0x7FFF);
    // L was stored wr15(pre-RXOR A).
    let x = (overflow_correction(a) & 0x7FFF) ^ (lcell & 0x7FFF);
    a = sign_extend(x);                                   // write_s15 se
    let taken = a == 0 || a == 0xFFFF;                    // EXT BZF
    let z = if taken { 0o2241 } else { 0o2235 };
    MarkchexOut { a, l: rd15(lcell), z, steps: 15, markstat, xymark, mkdex }
}

/// Output of [`startsb1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartsblOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    /// C(RCSFLAGS 0o1262) after the TS.
    pub rcs: u16,
    /// window-era cells at ebank 6 after the run: T6NEXT(1466),
    /// NXT6ADR(1465), NEXTP(1472).
    pub t6next: u16, pub nxt6adr: u16, pub nextp: u16,
    pub dapbools: u16,
    /// T5ADR/T5ADR+1 after the DXCH swap (era 1263,1264).
    pub t5: (u16, u16),
    /// STILBADH(1674)/STILBADV(1675) after the CCS/INCR legs (ebank 7).
    pub stilh: u16, pub stilv: u16,
    /// io channel 0o13 write-back after the EXT WAND.
    pub io13: u16,
    /// re-encoded bank register cells after the run: BB(6), EB(3).
    pub bb: u16, pub eb: u16,
}

/// STARTSB1 (FRESH_START_AND_RESTART.agc b0o5 @0o3114, 35 words,
/// Comanche-absent): restart-startup preamble, all legs stop at
/// STARTSB2 (0o3157) or one word past its INCR-tail neighbour (0o3160).
/// CAF POSMAX / TS TIME3 / AD MINUS2 / TS TIME4 / AD NEGONE / TS TIME5
/// (TIME3-5 are the opaque 0o26-0o30 timer window, stores not assertable;
/// A is se-shaped so the TS clamp never arms) / CAF EBANK6 (word C(5015)
/// = 0o3000 = pre-shifted bank 6; TS cell 3 sets ebank := (v & 0x700) >> 8)
/// / CS BIT13 / MASK RCSFLAGS / TS RCSFLAGS / CAF POSMAX / TS T6NEXT /
/// EXT WAND CHAN13 (io_mem ch 0o13, time6 bit never set here:
/// A := se(oc(A) & seed & 0x7FFF), write-back n & 0x7FFF) / CAF ZERO /
/// TS NXT6ADR / TS NEXTP (all three TS k-fields are 0o14xx: era EB
/// window, they land at ram[ebank=6] BEFORE the later INCR BBANK moves
/// ebank to 7 -- assert through the 6-window) / CS ACCSOKAY / MASK
/// DAPBOOLS / TS DAPBOOLS / EXT DCA IDLEADR (k = 0o3357 full 12-bit:
/// windowed ROM pair C(3357),C(3360), A := se raw, L := wr15 view) /
/// DXCH T5ADR (11-bit strip 1264-1: swap L<->C(1264) then A<->C(1263)) /
/// CS FLGWRD11 / MASK LRBYBIT (pool 4735 RAW 0o40000 -> bit-14 test) /
/// EXT BZF STARTSB2: taken iff flg11 bit14 SET (28 steps, A = 0).
/// Fall: INCR BBANK (0o12006+1 -> fbank stays 5, ebank 7) / CCS STILBADH
/// / UNCONDITIONAL TCF +2 (ragc tcf ignores A) / INCR STILBADH /
/// CCS STILBADV / unconditional TCF STARTSB2 / INCR STILBADV. CCS arms:
/// pos A := C-1 then TCF; zero A := 0 + INCR runs; neg A := (se^0xFFFF)-1
/// skips TCF+INCR; -0 (H only) lands on the final TCF (31 steps, V
/// untouched); -0 at V lands 0o3160 (skips INCR V too).
#[must_use]
pub fn startsb1(rcsw: u16, dap: u16, flg11: u16, t5: (u16, u16),
    stilh: u16, stilv: u16, io13: u16, l0: u16, q0: u16,
    idle: (u16, u16)) -> StartsblOut {
    let _ = l0;                                           // dead: DCA loads L
    let mut a = rd15(0o37777);                            // CAF POSMAX
    a = s16a(a, rd15(0o77775));                           // AD MINUS2
    a = s16a(a, rd15(0o77776));                           // AD NEGONE
    a = rd15(0o03000);                                    // CAF EBANK6
    // TS EBANK: ebank := 6 (no observable era reads until ebank 7).
    a = cs15(0o10000);                                    // CS BIT13
    a = mask15e(a, rcsw);                                 // MASK RCSFLAGS
    let rcs = wr15(a);                                    // TS RCSFLAGS
    a = rd15(0o37777);                                    // CAF POSMAX
    let t6next = wr15(a);                                 // TS T6NEXT
    // EXTEND / EXT WAND CHAN13 (io.rs: ch 0o13 reads are HARD-MASKED
    // `io_mem & 0x47CF` on both the AND input and the read-back view)
    let n13 = (overflow_correction(a) & 0x7FFF) & (io13 & 0o47777 & 0x47CF);
    a = sign_extend(n13);
    let io13n = n13 & 0x47CF;
    a = rd15(0o000000);                                   // CAF ZERO
    let nxt6adr = wr15(a);                                // TS NXT6ADR
    let nextp = wr15(a);                                  // TS NEXTP
    a = cs15(0o000004);                                   // CS ACCSOKAY
    a = mask15e(a, dap);                                  // MASK DAPBOOLS
    let dapbools = wr15(a);                               // TS DAPBOOLS
    // EXTEND / EXT DCA IDLEADR: L := oc(se(hi)) cell, A := raw se(lo)
    let mut lcell = wr15(rd15(idle.1));
    a = rd15(idle.0);
    // DXCH T5ADR pair (1263,1264)
    let t5a1n = wr15(sign_extend(lcell));                 // cell 1264 := old L
    lcell = wr15(rd15(t5.1));                             // L := se C(1264)
    let t5a0n = wr15(a);                                  // cell 1263 := A
    a = rd15(t5.0);
    // CS FLGWRD11 / MASK LRBYBIT / EXTEND / EXT BZF
    a = cs15(flg11);
    a = mask15e(a, 0o40000);
    let mut steps = 28u32;
    if bzf75(a) {
        return StartsblOut { a, l: lcell, q: q0, z: 0o3157, steps, rcs,
            t6next, nxt6adr, nextp, dapbools, t5: (t5a0n, t5a1n),
            stilh, stilv, io13: io13n, bb: 0o12006, eb: 0o03000 };
    }
    // INCR BBANK: regs BB 0o12006 -> 0o12007: fbank 5, ebank 7
    steps += 1;
    let (bb, eb) = (0o12007u16, 0o03400u16);
    // CCS STILBADH
    steps += 1;
    let mut stilh_n = stilh;
    let h = rd15(stilh);
    let mut tcf_after = false;
    match h {
        0o177777 => {                                     // -0: +3 -> final TCF
            a = 0; steps += 1;
            return StartsblOut { a, l: lcell, q: q0, z: 0o3157, steps, rcs,
                t6next, nxt6adr, nextp, dapbools, t5: (t5a0n, t5a1n),
                stilh, stilv, io13: io13n, bb, eb };
        }
        0 => { a = 0; stilh_n = (stilh & 0x7FFF) + 1; steps += 1; }
        0o000001..=0o077777 => { a = h - 1; tcf_after = true; }
        _ => a = (h ^ 0xFFFF) - 1,                        // neg: skip TCF+INCR
    }
    if tcf_after { steps += 1; }                          // TCF +2 -> CCS V
    // CCS STILBADV
    steps += 1;
    let mut stilv_n = stilv;
    let v = rd15(stilv);
    let mut z = 0o3157u16;
    match v {
        0o177777 => { a = 0; z = 0o3160; }                // -0: skip INCR V
        0 => { a = 0; stilv_n = (stilv & 0x7FFF) + 1; steps += 1; }
        0o000001..=0o077777 => { a = v - 1; steps += 1; } // then TCF STARTSB2
        _ => a = (v ^ 0xFFFF) - 1,                        // neg: land 3157
    }
    StartsblOut { a, l: lcell, q: q0, z, steps, rcs, t6next, nxt6adr,
        nextp, dapbools, t5: (t5a0n, t5a1n), stilh: stilh_n,
        stilv: stilv_n, io13: io13n, bb, eb }
}

/// Output of [`dgcheck`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DgccheckOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub itemp1: u16, pub oldatagd: u16,
    pub i3: (u16, u16),      // DXCH ITEMP3 pair (63,64)
    pub ss: (u16, u16),      // DAS SAMPLSUM pair (1100,1101)
}

/// DGCHECK (P20-P25.agc b0o25 @0o3425, Comanche-absent): TS ITEMP1 /
/// EXT RAND CHAN33 (io_mem boot 0o77777, RAND has NO write-back) /
/// TS L (cell 1 = live L display, wr15) / CS ITEMP1 (live fold: reads
/// the root's own TS word, sw-36) / MASK OLDATAGD / AD L / XCH OLDATAGD
/// / MASK ITEMP1 / AD L / CCS A. ragc TCF-free control: pos arm ->
/// `TC RESAMPLE` (raw land 0o3264, Q parked 0o3437); -0 arm skips
/// TC+DXCH+DAS straight to TC Q (12 steps); zero/neg arms run DXCH
/// ITEMP3 (pair 63,64) + DAS SAMPLSUM (pair 1100,1101: pair =
/// s16_add(A,L + words), L:=0, A:=overflow token) + `TC Q` (Z=2 raw
/// land, Q parked own+1 = 0o3442, 14 steps). A/L seeds die at words 1/3.
#[must_use]
pub fn dgcheck(a0: u16, oa: u16, i3: (u16, u16), ss: (u16, u16), q0: u16)
    -> DgccheckOut {
    // TS ITEMP1 stores oc(A_raw); RAND ANDs oc(A_raw) with 0o77777.
    // Vectors pin A_raw in the {00,0C} bands (TS clamp at word 1 unarmed;
    // an armed clamp would skip the EXTEND and re-decode word 2 as a TC).
    let a = rd15(overflow_correction(a0) & 0x7FFF);         // RAND 33: & 0o77777
    let itemp1 = overflow_correction(a0) & 0o77777;         // TS ITEMP1 raw port
    let l = wr15(a);                                        // TS L (clamp unarmed)
    let ldisp = sign_extend(l);
    let mut a = cs15(itemp1);
    a = mask15e(a, oa);
    a = s16a(a, ldisp);
    let oldatagd = wr15(a);                                 // XCH stores oc(A)
    a = rd15(oa);
    a = mask15e(a, itemp1);
    a = s16a(a, ldisp);
    // CCS A: engine reads get_kaddr_ram (= 0 here) then read_s16(0) = the
    // raw A register (harness asserts C(0o00) == 0 for this alias).
    // Skips: zero +1, -0 +3, neg +2, pos none. Word map: w11 TC RESAMPLE,
    // w12 DXCH, w13 DAS, w14 TC Q (parks own+1 = 0o3442).
    match a {
        0o000001..=0o077777 => DgccheckOut { a: a - 1, l, q: 0o3441,
            z: 0o3264, steps: 12, itemp1, oldatagd, i3, ss },
        0o177777 => DgccheckOut { a: 0, l, q: 0o3444, z: 0o0002,
            steps: 12, itemp1, oldatagd, i3, ss },
        0 => {                                              // zero: DXCH too
            // DXCH pair (63,64): A := se(C63), L := raw C64 (16-bit),
            // C63 := oc(A), C64 := old L display (oc, 15-bit).
            let i3b = wr15(l);
            let l = i3.1;
            let i3n = (wr15(0), i3b);
            let a2 = rd15(i3.0);
            let (tok, _, ssn0, ssn1) = das_pair(a2, l, ss.0, ss.1);
            DgccheckOut { a: tok, l: 0, q: 0o3444,
                z: 0o0002, steps: 14, itemp1, oldatagd, i3: i3n,
                ss: (ssn0, ssn1) }
        }
        _ => {                                              // neg: DAS only
            let a = (a ^ 0xFFFF) - 1;
            let (tok, _, ssn0, ssn1) = das_pair(a, l, ss.0, ss.1);
            DgccheckOut { a: tok, l: 0, q: 0o3444, z: 0o0002, steps: 13,
                itemp1, oldatagd, i3, ss: (ssn0, ssn1) }
        }
    }
}

/// Output of [`chklasty`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChklastyOut { pub a: u16, pub q: u16, pub z: u16, pub steps: u32 }

/// CHKLASTY (LANDING_ANALOG_DISPLAYS.agc b0o21 @0o2642, Comanche-absent):
/// pure glue -- INDEX ITEMP5 (0o65) / CCS LATVMETR and four
/// unconditional-TCF exits. ragc CCS quirk: get_kaddr_ram returns the
/// CELL VALUE, then read_s16(that) = second-level read -- so the tested
/// value is the CELL the INDEX latch points at: the engine folds ITEMP5
/// into the CCS operand too, so `pointed` = C(1676 + idx5), EB window.
/// pos arm TCF 0o2650 -> INDEX + folded CA LATVEL(1700+idx, EB window)
/// / EXT BZMF 0o2700 taken (7 steps) or TCF LASTOK 0o2661 (8); neg arm
/// skips 2 to TCF 0o2655 -> INDEX + folded CS / EXT BZMF 0o2715 taken
/// (7) or fall-through to next-section head LASTOK 0o2661 (7, LASTOK's
/// own words NEVER execute -- stop boundary); zero/-0 arms TCF LASTOK
/// in 3 steps with A := 0. No cell writes anywhere.
#[must_use]
pub fn chklasty(q0: u16, idx5: u16, pointed: u16, lv: [u16; 4])
    -> ChklastyOut {
    let c = rd15(pointed);
    let f = |k: u16| lv[((((0o1700 + k) & 0o7777) - 0o1700) & 3) as usize];
    // fold cell index: (0o1700 + idx) -- vectors keep idx in 0..4
    let fi = (((0o1700 + idx5) & 0o7777) - 0o1700) & 3;
    let _ = f;
    let a = match c {
        0 | 0o177777 => return ChklastyOut { a: 0, q: q0, z: 0o2661,
            steps: 3 },                                     // TCF LASTOK
        0o000001..=0o077777 => c - 1,
        _ => (c ^ 0xFFFF) - 1,
    };
    let _ = a;                                              // replaced by fold load
    if c >= 0o100000 {                                      // neg: CS fold leg
        let a = cs15(lv[fi as usize]);
        let taken = !(a > 0 && a < 0x8000);                 // ragc BZMF
        ChklastyOut { a, q: q0, z: if taken { 0o2715 } else { 0o2661 },
            steps: 7 }
    } else {                                                // pos: CA fold leg
        let a = rd15(lv[fi as usize]);
        let taken = !(a > 0 && a < 0x8000);
        if taken {
            ChklastyOut { a, q: q0, z: 0o2700, steps: 7 }
        } else {
            ChklastyOut { a, q: q0, z: 0o2661, steps: 8 }   // TCF LASTOK
        }
    }
}

/// Output of [`glockchk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlockchkOut { pub a: u16, pub q: u16, pub z: u16, pub steps: u32 }

/// GLOCKCHK (T4RUPT_PROGRAM.agc b0o6 @0o2441, Comanche-absent): AD
/// -70DEGS (ROM const C(2512) = 0o63434) / EXT BZMF SETGLOCK-1 (0o2464)
/// / AD -15DEGS (C(2513) = 0o75252) / EXT BZMF NOGIMRUN (0o2462) /
/// CAF BIT4 (pool 4750 = 0o10) / EXT RAND CHAN12 (io_mem seed, no
/// write-back) -> A in {0, 0xC000} / CCS A: zero skips the unconditional
/// TCF onto `TC 0o4674` (IBNKCALL raw land, Q parked 0o2454, 11 steps);
/// the 0o10 arm (bit-4 set) is CCS-positive: A := 0o17, no skip, the
/// TCF NOGIMRUN executes (11 steps, Z=0o2462, Q untouched). The RAND
/// output is bit-4-masked so the negative arm (and the CADR data-word
/// re-decode tail behind the TC) is UNREACHABLE from this root. No cell
/// writes anywhere; AD ext (0o62xxx) = 12-bit k via the ROM window.
#[must_use]
pub fn glockchk(a0: u16, q0: u16, m70: u16, m15: u16, c12: u16)
    -> GlockchkOut {
    let a = s16a(a0, rd15(m70));
    if !(a > 0 && a < 0x8000) {
        return GlockchkOut { a, q: q0, z: 0o2464, steps: 3 };
    }
    let a = s16a(a, rd15(m15));
    if !(a > 0 && a < 0x8000) {
        return GlockchkOut { a, q: q0, z: 0o2462, steps: 6 };
    }
    let a = rd15(0o000010 & c12);                           // CA BIT4 + RAND 12
    if a == 0 {
        return GlockchkOut { a, q: 0o2455, z: 0o4674, steps: 11 };
    }
    GlockchkOut { a: a - 1, q: q0, z: 0o2462, steps: 11 }    // pos: TCF NOGIMRUN
}


// --- sw-78 real-logic tier batch 47 (sweep78) ------------------------------

/// Output of [`getroot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetrootOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub fn0: u16, pub fn1: u16,
}

/// GETROOT (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3302, Comanche-absent):
/// K2CNTRAL pair x KCENTRAL double MP, DXCH FUNCTION pair, ADS FUNCTION+1,
/// TS L, `TCF +2` (ragc TCF is UNCONDITIONAL: word +10 `ADS FUNCTION` is
/// skipped on every non-clamped leg), CCS DEL, TCF exits (RSTOFGTS 0o3523
/// pos / NEGUSUM 0o3565 zero & -0 / NEGATE 0o3322 neg = section head).
/// An armed TS clamp lands ON the skipped ADS FUNCTION word, restoring it
/// (sw-75 slot rule), so every leg dispatches exactly 12 steps. Era cells
/// K2CNTRAL 1741 / KCENTRAL 1740 / K2CNTRAL+1 1742 / DEL 1744 / FUNCTION
/// 1750-1751 (EB window, EB stays 0). The DEL cell is never written.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn getroot(_a0: u16, _l0: u16, q0: u16, k2c: u16, k2c1: u16, kc: u16,
               del: u16, _fn0_0: u16, _fn1_0: u16) -> GetrootOut {
    let a = ca_cell(k2c);                          // CA K2CNTRAL
    let (a1, l1) = mp_pair(a, kc);                 // MP KCENTRAL
    // DXCH FUNCTION (pair 1750/1751): L<->C1751, then A<->C1750. The L
    // side gets the MP1 lower (MP wrote L), so C1751 := oc(se(L)) = low;
    // C1750 := oc(mp1 high). The DXCH's L/A loads (seeds fn1_0/fn0_0) are
    // dead: the A one dies at CA K2CNTRAL+1, the L one at TS L below.
    let fn1m = l1 & 0o77777;
    let fn0m = wr15(a1);
    let a = ca_cell(k2c1);                         // CA K2CNTRAL+1
    let (a, _l) = mp_pair(a, kc);                  // MP KCENTRAL (2nd)
    let a = s16a(a, rd15(fn1m));                   // ADS FUNCTION+1
    let fn1 = wr15(a);
    let l = wr15(a);                               // TS L -> L cell (raw oc)
    let (mut a, skip) = match ts_ovf(a) {
        Some(c) => (c, true),
        None => (a, false),
    };
    let mut fn0 = fn0m;
    if skip {                                      // ADS FUNCTION restored
        a = s16a(a, rd15(fn0m));
        fn0 = wr15(a);
    }
    // CCS DEL tests se(C1744); then the arm's next dispatched word is a TCF.
    let (a, _sk) = ccs4(rd15(del));
    let _ = _sk;
    let z = match rd15(del) {
        0 | 0o177777 => 0o3565,                    // NEGUSUM
        0o000001..=0o077777 => 0o3523,             // RSTOFGTS
        _ => 0o3322,                               // NEGATE (section head)
    };
    GetrootOut { a, l, q: q0, z, steps: 12, fn0, fn1 }
}

/// Output of [`gmerge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmergeOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub itemp2: u16, pub ruptreg1: u16, pub ruptreg2: u16,
}

/// GMERGE (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3471, Comanche-shared):
/// three MP shift legs (x BIT8@4744=0o200, x BIT9@4743=0o400, x
/// BIT14@4736=0o20000), TS ITEMP2(62) / TS RUPTREG1(70) — MP-fed A is
/// se-image so both TS clamps are STRUCTURALLY UNARMABLE (arms dropped per
/// sw-63) — ADS ITEMP2 (live re-read of the word-2 store, seed dead), EXT
/// DCA RUPTREG1 pair (70,71), AD MINUS1 (pool 7752 = 0o77776), CCS A, TCF
/// LONGGYRO. ragc TCF unconditional + CCS arms (CCS own = 0o3507): pos
/// runs TCF (Z=0o3534, 16 steps); zero lands 0o3511, neg 0o3512, -0
/// 0o3513, all 15 steps. A/L entry seeds die at CA/MP rewrites; Q kept.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn gmerge(a0: u16, l0: u16, q0: u16, ru1: u16, ru2: u16,
              itemp2_0: u16, bit8: u16, bit9: u16, bit14: u16,
              minus1: u16) -> GmergeOut {
    let _ = itemp2_0;                              // overwritten at word 2
    let (a, _l) = mp_pair(a0, bit8);               // MP BIT8
    let mut itemp2 = wr15(a);                      // TS ITEMP2 (clamp off)
    let a = ca_cell(ru1);                          // CA RUPTREG1
    let (a, l9) = mp_pair(a, bit9);                // MP BIT9
    let ruptreg1 = wr15(a);                        // TS RUPTREG1
    let a = rd15(l9);                              // CA L (mp9 lower, se)
    let (a, _l) = mp_pair(a, bit14);               // MP BIT14
    let a = s16a(a, rd15(itemp2));                 // ADS ITEMP2 (live cell)
    itemp2 = wr15(a);
    // EXT DCA RUPTREG1 (pair 70/71): L := ru2 raw, A := se(stored RUPTREG1).
    let l = rd15(ru2) & 0o77777;
    let a = rd15(ruptreg1);
    let a = s16a(a, rd15(minus1));                 // AD MINUS1
    let (an, sk) = ccs4(a);
    // sk==1 (CCS zero) is structurally UNREACHABLE here: AD MINUS1 on an
    // se-image input can never yield A == 0 (end-around +1). Arm kept to
    // mirror the engine table; unasserted by vectors.
    let (z, steps) = match sk {
        0 => (0o3534u16, 16u32),                   // TCF LONGGYRO runs
        1 => (0o3511, 15),                         // zero: own+2
        2 => (0o3512, 15),                         // neg: own+3
        _ => (0o3513, 15),                         // -0: own+4
    };
    let _ = l0;
    GmergeOut { a: an, l, q: q0, z, steps, itemp2, ruptreg1, ruptreg2: ru2 }
}

/// Output of [`axsrst`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxsrstOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub dexdex: u16, pub rtnsaver: u16,
}

/// AX*SR*T (POWERED_FLIGHT_SUBROUTINES.agc b0o23 @0o3677, Comanche-shared):
/// the entry head `TS DEXDEX(142) / EXTEND / QXCH RTNSAVER(145)` (the
/// matrix body runs via SMNB/NBSM re-entry elsewhere). ragc TS clamp arms
/// eat the EXTEND slot: the same word then decodes PLAIN cls2-exb1 = LXCH,
/// one fewer step, and swaps L instead of Q with C(145) — data-visible,
/// both arms asserted. Landing: R*TL**P head 0o3702 (never executed).
#[must_use]
pub fn axsrst(a0: u16, l0: u16, q0: u16, r0: u16) -> AxsrstOut {
    let (a, dexdex, skip) = ts_cell(a0);
    let v = rd15(r0);                              // se(C145)
    if skip {
        // plain LXCH: L := oc(v) = raw cell, C145 := oc(se(L_raw)).
        AxsrstOut { a, l: r0 & 0o77777, q: q0, z: 0o3702, steps: 2,
            dexdex, rtnsaver: l0 & 0o77777 }
    } else {
        // extended QXCH (REG_LR = Q): Q := se(C145), C145 := oc(Q_raw).
        AxsrstOut { a, l: l0, q: v, z: 0o3702, steps: 3,
            dexdex, rtnsaver: wr15(q0) }
    }
}

/// Output of [`uprpt1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Uprpt1Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub keytemp1: u16, pub keytemp2: u16,
}

/// UPRPT1 (KEYRUPT,_UPRUPT.agc b0o4 @0o3310, Comanche-shared): `CAF LOW5(4346=0o37) / MASK
/// KEYTEMP1(73) / XCH KEYTEMP1 / EXTEND / MP BIT10(4742=0o1000) / TS
/// KEYTEMP2(332) / MASK LOW5 / AD HI10(3353 = ROM const word 0o77740 in
/// the bank-4 window) / TC UPTEST`. ragc `tc` parks Q := 0o3321, lands
/// 0o3350 (UPTEST; its words never run here). The PAL block behind the TC
/// is another block's entry (dead tail for this root, sw-45 shape). TS
/// clamp unarmable (MP-fed se-image A): every leg 9 steps. A/Q entry
/// seeds die at CAF/TC; KEYTEMP1 seed feeds the MASK+XCH (live).
#[must_use]
pub fn uprpt1(a0: u16, q0: u16, low5: u16, kt1: u16, bit10: u16,
              hi10: u16) -> Uprpt1Out {
    let _ = (a0, q0);
    let a = ca_cell(low5);                         // CAF LOW5
    let a = mask15e(a, kt1);                       // MASK KEYTEMP1
    let keytemp1 = wr15(a);                        // XCH store
    let a = rd15(kt1);                             // XCH load (se)
    let (a, l) = mp_pair(a, bit10);                // EXTEND MP BIT10
    let keytemp2 = wr15(a);                        // TS KEYTEMP2 (no clamp)
    let a = mask15e(a, low5);                      // MASK LOW5
    let a = s16a(a, rd15(hi10));                   // AD HI10 (se read)
    Uprpt1Out { a, l, q: 0o3321, z: 0o3350, steps: 9, keytemp1, keytemp2 }
}

/// Output of [`dummyjob`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DummyjobOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub newjob: u16, pub io11: u16, pub gint: bool,
}

/// DUMMYJOB (EXECUTIVE.agc b0o1 @0o3207, Comanche-shared): `CS ZERO(4755)
/// / TS NEWJOB(67) / RELINT / CS TWO(4752) / EXTEND / WAND DSALMOUT(11)`.
/// ragc RELINT is a real op (gint := true, PC untouched) — the tail is
/// LIVE (no class-0-TC cull). WAND ch11 is the plain io_mem cell:
/// `n = oc(A)&(io&0x7FFF)`, A := se(n), channel := n&0x7FFF (write-back
/// asserted). A/L/Q seeds die at the first CS. Landing: next-section head
/// 0o3215 (CCS NEWJOB word never runs here). 6 dispatches.
#[must_use]
pub fn dummyjob(a0: u16, l0: u16, q0: u16, zero_cell: u16, two_cell: u16,
                io11: u16) -> DummyjobOut {
    let _ = a0;
    let a = cs15(zero_cell);                       // CS ZERO
    let newjob = wr15(a);                          // TS NEWJOB (clamp off)
    let a = cs15(two_cell);                        // CS TWO
    let n = (overflow_correction(a) & 0x7FFF) & (io11 & 0x7FFF);
    let a = sign_extend(n & 0x7FFF);               // WAND A write-back
    DummyjobOut { a, l: l0, q: q0, z: 0o3215, steps: 6, newjob,
        io11: n & 0x7FFF, gint: true }
}

/// 8192AUG (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3550, Comanche-shared):
/// the entry is a single `TC CAGETEST` trampoline; the PAL block behind it
/// belongs to the RAND-CHAN12/AUG chain (dead tail from this entry, the
/// TC is unconditional — sw-45 shape). ragc `tc` parks Q := own+1 = 0o3551
/// and lands PC on the raw operand 0o3632 (CAGETEST head, not executed).
#[must_use]
pub fn aug8192(a0: u16, l0: u16, q0: u16) -> (u16, u16, u16, u16, u32) {
    let _ = q0;
    (a0, l0, 0o3551, 0o3632, 1)
}

// --- sw-79 real-logic tier batch 48 (sweep79) ------------------------------

// --- sw-79 real-logic tier batch 48 (sweep79) ------------------------------

/// Output of [`negusum`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegusumOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
}

/// The NEGUSUM 9-word block (0o3565..0o3575) evaluated as a leg: returns
/// (final A, dispatch count). Shared by [`negusum`] and [`additin`].
/// VERIFIED placement: the `TCF +2` at 0o3567 lands ON 0o3571 — the second
/// CCS block is the low-order sign test entered by the high word's zero
/// arm; the high -0 arm (skip 3) dispatches that CCS directly. Ragc TCF
/// unconditional + CCS cell skip table (pos 0, zero 1, neg 2, -0 3). Every
/// leg terminates on the `TS L` (register cell 1 store) with Z = 0o3576;
/// the A entering TS is {CA BIT1 1, CS BIT1 ~1, CCS-zero 0} — all outside
/// the TS clamp bands (CA/CS/CCS arms leave bit15==bit14 or 0), so no leg
/// skips.
fn negusum_leg(k2th: u16, k2th1: u16, bit1: u16) -> (u16, u32) {
    let (_a, sk) = ccs4(rd15(k2th));
    match sk {
        0 => (ca_cell(bit1), 5),                       // pos: TCF NEGDRIVE
        2 => (!rd15(bit1), 4),                         // neg: TCF POSDRIVE
        _ => {                                         // zero/-0: low test
            let (_a2, skl) = ccs4(rd15(k2th1));
            let base = if sk == 1 { 2 } else { 1 };
            match skl {
                0 => (ca_cell(bit1), base + 4),
                2 => (!rd15(bit1), base + 3),
                1 => (0, base + 3),
                _ => (0, base + 2),
            }
        }
    }
}

/// NEGUSUM (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3565, Comanche-absent):
/// the 9-word live prefix `CCS K2THETA(1736) / TCF NEGDRIVE(3572) /
/// TCF +2(3571) / TCF POSDRIVE(3574) / CCS K2THETA+1(1737) /
/// CA BIT1(4753=0o000001) / TCF +2 / CS BIT1 / TS L`, legs per
/// [`negusum_leg`]. A/L/Q entry seeds die at the first CCS/CA/CS rewrite;
/// Q passes through (TCF parks nothing). Era cells 0o1736/0o1737.
#[must_use]
pub fn negusum(a0: u16, l0: u16, q0: u16, k2th: u16, k2th1: u16,
               bit1: u16) -> NegusumOut {
    let _ = (a0, l0);
    let (a, steps) = negusum_leg(k2th, k2th1, bit1);
    NegusumOut { l: wr15(a), a, q: q0, z: 0o3576, steps }
}

/// Output of [`additin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdditinOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub k2c: u16, pub k2c1: u16,
    pub k2th_m: u16, pub k2th1_m: u16,
}

/// ADDITIN (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3562, Comanche-absent):
/// `EXTEND / DCA K2CNTRAL(1742 pair 1741/1742) / DAS K2THETA(1737 pair
/// 1736/1737)` falling into the NEGUSUM block. Former ledger cull
/// "ADDITIN->NEGUSUM live-chain DEFER-with-chain" LIFTED: the chain
/// terminates on NEGUSUM's `TS L` — every leg breaks at Z = 0o3576 before
/// the next-section `INDEX QRCNTR` (0o3576) dispatches, restricted arm
/// documented per sw-58. ragc `dca`: A := se(C k-1) RAW into A, L := raw15
/// C(k) (oc(se) is identity on the 15-bit cell). ragc `das` (sw-56/77):
/// 16-bit se-image s16_add on both halves with the +1/-2 carry, L := 0,
/// A := overflow token {1, 0xFFFE, 0}, pair cells REPLACED by wr15 of the
/// sums (no increment). CCS K2THETA then tests the NEW high cell.
#[must_use]
pub fn additin(a0: u16, l0: u16, q0: u16, k2c: u16, k2c1: u16,
               k2th: u16, k2th1: u16, bit1: u16) -> AdditinOut {
    let _ = (a0, l0); // DCA overwrites both registers
    // DAS: 16-bit end-around pair add A:L + C(1736):C(1737).
    let a = rd15(k2c);            // DCA A (raw write of the se view)
    let l = rd15(k2c1);           // DAS reads L via read_s16 = se(cell)
    let mut ru = s16a(a, rd15(k2th));
    let mut rl = s16a(l, rd15(k2th1));
    // Carry fires ONLY on the true-overflow mirrors (bit15 != bit14): the
    // se-image band 0xC000 takes NO arm (engine a6 trace).
    rl = match rl & 0o140000 {
        0o040000 => { ru = s16a(ru, 1); wr15(rl) }
        0o100000 => { ru = s16a(ru, 0o177776); wr15(rl) }
        _ => rl,
    };
    let a = match ru & 0o140000 {
        0o040000 => 0o000001,
        0o100000 => 0o177776,
        _ => 0,
    };
    let _ = a; // the token A dies at the NEGUSUM CCS A write on every leg
    // CCS tests the stored high cell; legs carry +3 (EXTEND/DCA/DAS).
    let hi_m = wr15(ru);
    let lo_m = wr15(rl);
    let (a, steps) = negusum_leg(hi_m, lo_m, bit1);
    AdditinOut { l: wr15(a), a, q: q0, z: 0o3576, steps: steps + 3,
        k2c, k2c1, k2th_m: hi_m, k2th1_m: lo_m }
}

/// Output of [`rstofgts`].
#[must_use]
pub fn rstofgts(a0: u16, l0: u16, q0: u16) -> (u16, u16, u16, u16, u32) {
    let _ = q0;
    (a0, l0, 0o3524, 0o3440, 1)
}

/// Output of [`longgyro`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LonggyroOut {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub gyrocmd: u16, pub lo_m: u16, pub hi_m: u16,
}

/// LONGGYRO (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3534, Comanche-shared):
/// `INDEX ITEMP1(61) / DXCH 1401(EB window pair) / CAF BIT14(4736=0o20000)
/// / AD ITEMP2(62) / TS GYROCMD(47) / EXTEND / MP BIT10(4742) /
/// AD NEG3(7750) / TC WAITLIST` (@0o3541..0o3544). Re-admitted from the sw-40 "multi
/// INDEX-fold #19/#20" cull (conditional, sw-58): the single fold lands on
/// the DXCH word only (one-shot latch), k = s15_add(0o53401, C61) & 0o1777
/// stays in the EB window for C61 in the asserted band. CAF BIT14 loads
/// 0x8000; AD on an se-image ITEMP2 can ONLY leave A in the 0x8000/0x4000
/// bands: ITEMP2 raw15 in 0o20000..0o37777 lands the sum in the 0x4000
/// band and ARMS the TS GYROCMD clamp (sw-58 restricted arm): it eats the
/// EXTEND slot (sw-75/78), the MP word 0o74742 re-decodes PLAIN cls7 =
/// MASK BIT10 (8 steps, L = DXCH load); every other ITEMP2 takes the
/// latched MP leg (9 steps, L = MP lower). The GYROCMD 0o47 store lands on
/// ragc SG_GYROCTR (special window, invisible, dead sink). TC parks
/// Q = 0o3545 and lands WAITLIST 0o5203 (never executed); the 2CADR tail
/// behind the TC is dead (sw-45 shape).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn longgyro(a0: u16, l0: u16, q0: u16, idx: u16, lo: u16, hi: u16,
                bit14: u16, itemp2: u16, bit10: u16, neg3: u16)
    -> LonggyroOut {
    let _ = (q0, idx, lo); // A-side DXCH load dies at CAF BIT10 steps later
    let l = rd15(hi) & 0o77777;
    let hi_m = wr15(sign_extend(l0)); // DXCH reads L via read_s16 = se
    let lo_m = wr15(a0);
    let a = ca_cell(bit14);                    // CAF BIT14 -> 0x2000 (raw
                                               // 0o20000, bit14 CLEAR)
    let a = s16a(a, rd15(itemp2));             // AD ITEMP2
    let (a_in, gyrocmd, skip) = ts_cell(a);    // TS GYROCMD
    let (a, l, steps) = if skip {
        // Clamp ate the EXTEND: the MP word re-decodes PLAIN cls7 = MASK.
        (mask15e(a_in, bit10), l, 8)
    } else {
        let (ah, al) = mp_pair(a_in, bit10);   // latched MP BIT10
        (ah, al, 9)
    };
    let a = s16a(a, rd15(neg3));               // AD NEG3
    LonggyroOut { a, l, q: 0o3545, z: 0o5203, steps, gyrocmd, lo_m, hi_m }
}

/// Output of [`aug3`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aug3Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
}

/// AUG3 (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3539, Comanche-shared —
/// inside the LONGGYRO..8192AUG section diff, word-identical):
/// `EXTEND / MP BIT10(4742) /
/// AD NEG3(7750) / TC WAITLIST` (@0o3541..0o3544). Re-admitted from the "EXT MP
/// double-precision chains" cull (conditional, sw-58): entered at AUG3 the
/// EXTEND latch is LIVE (no preceding clamp can eat it), so the class
/// stays MP on every A seed — the re-decode risk that culled it only
/// exists through the LONGGYRO TS entry (port there). MP BIT10 scales the
/// live A seed; AD NEG3 (end-around) subtracts 3 wait-time units; TC parks
/// Q = 0o3545, lands WAITLIST 0o5203 (never executed). L is the MP lower;
/// the L/Q seeds die at MP/TC. 4 dispatches.
#[must_use]
pub fn aug3(a0: u16, l0: u16, q0: u16, bit10: u16, neg3: u16) -> Aug3Out {
    let _ = (l0, q0);
    let (a, l) = mp_pair(a0, bit10);           // EXTEND MP BIT10
    let a = s16a(a, rd15(neg3));               // AD NEG3
    Aug3Out { a, l, q: 0o3545, z: 0o5203, steps: 4 }
}


// ===========================================================================
// sw-80 batch 49 (branch sw-80-logic49, sw80_differential.rs)
// ===========================================================================

/// ragc `sign_extend` on a raw 15-bit cell word (read_s16 memory arm).
#[inline]
fn se80(w: u16) -> u16 {
    if w & 0o40000 != 0 { w | 0x8000 } else { w & 0o77777 }
}

/// ragc edit-register SR (cell 0o21) write port: sr = (v>>1)|(v&0o40000).
#[inline]
fn sr_store80(v15: u16) -> u16 {
    let newval = v15 & 0x7FFF;
    (newval >> 1) | (newval & 0o40000)
}

/// ragc `ts` clamp test on RAW A: returns (clamped_A, armed).
#[inline]
fn ts_clamp80(a: u16) -> (u16, bool) {
    match a & 0xC000 {
        0x8000 => (0xFFFE, true),
        0x4000 => (0x0001, true),
        _ => (a, false),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastsegOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32 }

/// LASTSEG (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3521): TS GYROCMD /
/// EXTEND / MP BIT10 / AD THREE / TC WAITLIST (+2CADR STRTGYRO data tail).
/// An armed TS clamp eats the EXTEND: the MP word re-decodes PLAIN cls7 =
/// MASK BIT10 (4 steps vs 5). GYROCMD cell 0o47 is the ragc special window:
/// the TS store is INVISIBLE (documented dead sink, never asserted).
pub fn lastseg(a0: u16, l0: u16, q0: u16, bit10: u16, three: u16) -> LastsegOut {
    let _ = q0;
    let (a_cl, armed) = ts_clamp80(a0);
    let (a, l, steps) = if armed {
        // clamp ate the EXTEND: MP word re-decodes plain cls7 = MASK BIT10
        (mask15e(a_cl, bit10), l0, 4u32)
    } else {
        let (hi, lo) = mp_pair(a_cl, bit10);
        (hi, lo, 5u32)
    };
    let a = s16a(a, se80(three)); // AD THREE (fixed cell 0o6250 live read)
    LastsegOut { a, l, q: 0o3526, z: 0o5203, steps }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Funct2Out { pub a: u16, pub l: u16, pub k2lo: u16, pub k2hi: u16,
                       pub z: u16, pub steps: u32 }

/// FUNCT2 (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3246): EXTEND /
/// DCA A2CNTRAL(pair 1745/1746) / DAS K2CNTRAL(pair 1741/1742), then falls
/// into FUNCT3 (landing Z = 0o3251, break before executing). The DAS word
/// 0o21742 runs UNLATCHED (DCA ate the EXTEND) yet ragc decodes plain cls2
/// exb0 = DAS — same engine op (word truth over PAL intent).
pub fn funct2(a0: u16, l0: u16, q0: u16, a2u: u16, a2l: u16,
              k2u: u16, k2l: u16) -> Funct2Out {
    let _ = (a0, l0, q0);
    // DCA: A := se(C(1745)), L := oc(se(C(1746)))&0o77777 = raw C(1746)
    let a = se80(a2u);
    let l = a2l & 0o77777;
    // DAS (engine das(), k = kaddr_ram - 1 -> pair (1741, 1742)):
    let (tok, ru, rl) = das_pair80(a, l, k2u, k2l);
    Funct2Out { a: tok, l: 0, k2lo: ru, k2hi: rl, z: 0o3251, steps: 3 }
}

/// ragc das() mirror (same shape as das_pair75; A token from res_upper,
/// pair stores via write_s16 = wr15).
fn das_pair80(a: u16, l: u16, w1: u16, w2: u16) -> (u16, u16, u16) {
    let mut res_upper = s16a(a, se80(w1));
    let mut res_lower = s16a(se80(l), se80(w2));
    match res_lower & 0o140000 {
        0o040000 => { res_upper = s16a(res_upper, 0o000001);
                      res_lower = overflow_correction(res_lower); }
        0o100000 => { res_upper = s16a(res_upper, 0o177776);
                      res_lower = overflow_correction(res_lower); }
        _ => {}
    }
    let tok = match res_upper & 0o140000 {
        0o040000 => 0o000001u16,
        0o100000 => 0o177776u16,
        _ => 0o000000u16,
    };
    (tok, wr15(res_upper), wr15(res_lower))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootcyclOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub scratch: u16, pub sr: u16,
                         pub r7: u16 }

/// ROOTCYCL (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3635, 8 words):
/// TS SCRATCH / TS SR / CA HALFARG / ZL / EXTEND / DV SCRATCH / AD SR /
/// TC Q. The PAL `ZL` word 0o22007 decodes in ragc as LXCH cell 7
/// (register file cell 7). SR (cell 0o21) is the edit shift register:
/// TS SR stores via the (v>>1)|(v&0o40000) write port. An armed first TS
/// clamp eats the second TS (SR keeps its seed, 7 steps vs 8).
pub fn rootcycl(a0: u16, l0: u16, q0: u16, halfarg: u16,
              sr0: u16) -> RootcyclOut {
    let _ = q0;
    // TS SCRATCH (clamp tests RAW A; store pre-clamp via wr15)
    let scratch = wr15(a0);
    let (a1, armed) = ts_clamp80(a0);
    let (mut sr, mut steps);
    if armed { sr = sr0; steps = 7; }
    else { sr = sr_store80(wr15(a0)); steps = 8; }
    let _ = a1; // CA overwrites A on every leg
    // CA HALFARG
    let mut a = se80(halfarg);
    // ZL = LXCH 7: ragc routes cell 7 to REG_ZERO (read hardwired 0,
    // writes dropped): L := 0, the C(7) store is DEAD.
    let _ = l0;
    let mut l: u16 = 0;
    let r7: u16 = 0; // dead sink: cell 7 always reads 0
    // EXTEND
    // DV SCRATCH: divisor = SCRATCH raw & 0x7FFF
    let (na, nl) = dv80(a, l, scratch & 0x7FFF);
    a = na; l = nl;
    // AD SR: A := A + se(sr) (end-around); ragc ad then re-arms the edit
    // port via check_editing: SR := (sr>>1)|(sr&0o40000) a second time.
    a = s16a(a, se80(sr));
    sr = sr_store80(sr);
    // TC Q: parks Q := own+1, Z := raw operand 2
    RootcyclOut { a, l, q: 0o3645, z: 0o0002, steps, scratch, sr, r7 }
}

/// ragc dv() mirror: (A_raw, L_storage) and a raw 15-bit divisor cell word
/// -> new (A raw16, L storage). L storage = masked reg view (read(REG_L)).
fn dv80(a: u16, l: u16, div: u16) -> (u16, u16) {
    let zero_list = [0o77777u16, 0u16];
    let upper = overflow_correction(a) & 0x7FFF;
    let lower = l & 0x7FFF;
    let dividend_sign = if zero_list.contains(&upper) { lower & 0o40000 }
                        else { upper & 0o40000 };
    if zero_list.contains(&upper) && zero_list.contains(&lower) {
        if zero_list.contains(&div) {
            let v = if dividend_sign ^ (div & 0o40000) == 0 { 0o37777u16 } else { 0o40000 };
            (se80(v), l)
        } else {
            let v = if dividend_sign ^ (div & 0o40000) == 0 { 0u16 } else { 0o77777 };
            (se80(v), l)
        }
    } else if sp_abs80(upper) == sp_abs80(div) {
        if zero_list.contains(&lower) {
            let v = if dividend_sign ^ (div & 0o40000) == 0 { 0o37777u16 } else { 0o40000 };
            (se80(v), upper & 0o77777)
        } else {
            (a, l) // engine warns "Undefined behavior", state unchanged
        }
    } else {
        let dp = conv_dp80(upper, lower);
        let cd = agc_dp_to_cpu80(dp);
        let cs = agc_sp_to_cpu80(div) as i32;
        let q = cd / cs;
        let r = cd % cs;
        let a_out = cpu_to_agc_sp80(q as i16);
        let l_out = if r == 0 {
            if dividend_sign == 0o40000 { 0o77777 } else { 0 }
        } else {
            cpu_to_agc_sp80(r as i16) & 0o77777
        };
        (a_out, l_out)
    }
}

#[inline]
fn sp_abs80(v: u16) -> i32 { (agc_sp_to_cpu80(v).abs()) as i32 }

fn agc_sp_to_cpu80(v: u16) -> i16 {
    if v & 0o040000 != 0 { -(((!v) & 0o037777) as i16) }
    else { (v & 0o37777) as i16 }
}

#[inline]
fn cpu_to_agc_sp80(v: i16) -> u16 {
    if v <= 0 { !((v as i32 * -1) as u16) } else { v as u16 }
}

fn s15a80(a: u16, b: u16) -> u16 {
    let mut r = a as u32 + b as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16
}

fn conv_dp80(upper: u16, lower: u16) -> u32 {
    let zero_list = [0o77777u16, 0u16];
    if zero_list.contains(&upper) {
        if lower & 0o40000 == 0o40000 { lower as u32 | 0o17777700000 }
        else { lower as u32 }
    } else if (upper & 0o40000) == (lower & 0o40000) {
        (upper as u32) << 14 | (lower & 0o37777) as u32
    } else {
        let mut res = if lower & 0o40000 == 0o40000 {
            let mut val = s15a80(upper, 0o77776) as u32;
            val <<= 14;
            val |= s15a80(lower, 0o40000) as u32;
            val
        } else {
            let mut val = s15a80(upper, 0o00001) as u32;
            val <<= 14;
            val |= s15a80(lower, 0o37777) as u32;
            val
        };
        if res & 0o4000000000 == 0o4000000000 { res += 1; }
        res & 0o3777777777
    }
}

#[inline]
fn agc_dp_to_cpu80(v: u32) -> i32 {
    if v & 0o2000000000 != 0 { -(((!v) & 0o1777777777) as i32) }
    else { (v & 0o1777777777) as i32 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GtsqrtOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32, pub shftflag: u16 }

/// GTSQRT head prefix (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3440,
/// words 0o3440..0o3452 = the CCS FUNCTION dispatcher head + the in-root
/// ZEROOT tail). ragc TCF is UNCONDITIONAL, so all four CCS arms converge
/// on TCF targets; GOODARG (0o3457, ported) and ZEROHIGH (0o3453, ported)
/// are raw landing pins asserted via the break predicate. The scaling loop
/// past ZEROHIGH is NOT in this root (SCALLOOP legality needs the shift
/// loop + ROOTCYCL calls — batch-50 scope).
pub fn gtsqrt(a0: u16, l0: u16, q0: u16, fhi: u16, flo: u16,
              shft0: u16) -> GtsqrtOut {
    let _ = a0;
    let c = se80(fhi);
    match c {
        0x0001..=0x3FFF => {
            // positive: A := c-1, no skip -> TCF GOODARG
            GtsqrtOut { a: c - 1, l: l0, q: q0, z: 0o3457, steps: 2,
                        shftflag: shft0 }
        }
        0 => {
            // zero: skip TCF GOODARG -> TCF +2 lands CA FUNCTION+1
            let a = se80(flo);
            if a == 0 || a >= 0x8000 {
                GtsqrtOut { a: 0, l: l0, q: 0o3453, z: 0o0002, steps: 8,
                            shftflag: 0 } // BZMF taken -> ZEROOT
            } else {
                GtsqrtOut { a, l: l0, q: q0, z: 0o3453, steps: 6,
                            shftflag: shft0 } // fall to TCF ZEROHIGH
            }
        }
        0xFFFF => {
            // -0: skip 3 -> CA FUNCTION+1 directly (A := 0 overwritten)
            let a = se80(flo);
            if a == 0 || a >= 0x8000 {
                GtsqrtOut { a: 0, l: l0, q: 0o3453, z: 0o0002, steps: 7,
                            shftflag: 0 }
            } else {
                GtsqrtOut { a, l: l0, q: q0, z: 0o3453, steps: 5,
                            shftflag: shft0 }
            }
        }
        _ => {
            // negative: skip 2 -> TCF ZEROOT; ZEROOT's CA ZERO wipes the
            // CCS token from A (0o4755 pool ZERO).
            GtsqrtOut { a: 0, l: l0, q: 0o3453, z: 0o0002,
                        steps: 5, shftflag: 0 }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImuzeroOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32 }

/// IMUZERO prefix (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o2705, words
/// 0o2705..0o2714): INHINT / CS DSPTAB+11D / MASK BITS4&6 / CCS A /
/// TCF IMUZEROA / TC ALARM(+OCT) / TCF CAGETSTJ+4. BITS4&6 raw 0o50 caps
/// the mask image at 0x28, so the CCS A neg/-0 arms are STRUCTURALLY DEAD
/// (assert-restricted, documented). The -0 arm would land TCF CAGETSTJ+4.
pub fn imuzero(a0: u16, l0: u16, q0: u16, dsp: u16, bits46: u16) -> ImuzeroOut {
    let _ = (a0, l0, q0);
    // INHINT (step, no state), CS: A := !se(dsp) raw, MASK: A := se(and)
    let a = mask15e((!se80(dsp)) & 0xFFFF, bits46);
    if a == 0 {
        // CCS zero: A := 0, skip TCF IMUZEROA -> TC ALARM parks Q, lands
        // the raw 12-bit data 0o5567.
        ImuzeroOut { a: 0, l: l0, q: 0o2713, z: 0o5567, steps: 5 }
    } else {
        // CCS positive: A := a-1, run TCF IMUZEROA (pin 0o2715)
        ImuzeroOut { a: a - 1, l: l0, q: q0, z: 0o2715, steps: 5 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoupeOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                      pub steps: u32, pub sr: u16, pub bb: u16 }

/// LOUPE (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3620, words
/// 0o3620..0o3626): CCS QRCNTR / TCF GOQTRIMG / CA SAVESR / TS SR /
/// EXTEND / DCA CLOSEADR / DTCB. ragc has NO DTCB: word 0o52006 decodes
/// DXCH 6 (kaddr_ram-1 = 5) — swaps L with BB cell 6 and A with the Z/PC
/// cell 5, then re-arms IR from Z: PC lands on the DCA upper word, which
/// is the harness break value Z = 0o3270. GOQTRIMG (0o3114) is a raw pin.
pub fn loupe(a0: u16, l0: u16, q0: u16, qrcntr: u16, savesr: u16,
             sr0: u16, bb6: u16, dcau: u16, dcal: u16) -> LoupeOut {
    let _ = (a0, l0, q0);
    let c = se80(qrcntr);
    // The DXCH end state is leg-independent once DCA runs:
    let dca_a = se80(dcau); // windowed ROM const C(0o3627), live read
    let dca_l: u16 = dcal & 0o77777; // windowed ROM const C(0o3630) raw
    let dxch_a = se80(0o3627);  // A := se(C(5)) = se(PC cell during DXCH)
    let dxch_l = bb6 & 0o77777; // L := C(6) view = bb live read-back
    let z = dca_a & 0o7777;     // PC cell := oc(DCA A) = the raw landing
    let v = wr15(se80(dca_l));  // BB store = oc(se(L)) = DCA lower raw
    let bb = (v & 0x7C00) | (v & 7); // regs re-encode: (fbank<<10)|(ebank&7)
    match c {
        0x0001..=0x3FFF => LoupeOut { a: c - 1, l: l0, q: q0, z: 0o3114,
                                      steps: 2, sr: sr0, bb: bb6 },
        0 => {
            // CA SAVESR -> TS SR (stores se(savesr) shift), 6 steps
            let sr = sr_store80(wr15(se80(savesr)));
            LoupeOut { a: dxch_a, l: dxch_l, q: q0, z, steps: 6, sr, bb }
        }
        0xFFFF => {
            // -0: skip 3 -> straight to EXTEND: SR keeps its seed
            LoupeOut { a: dxch_a, l: dxch_l, q: q0, z, steps: 4, sr: sr0, bb }
        }
        _ => {
            // negative: skip 2 -> TS SR stores the CCS token, 5 steps
            let tok = (c ^ 0xFFFF) - 1;
            let sr = sr_store80(wr15(tok));
            LoupeOut { a: dxch_a, l: dxch_l, q: q0, z, steps: 5, sr, bb }
        }
    }
}

// ===========================================================================
// sw-81 batch 50 (sweep81): IMU_MODE_SWITCHING_ROUTINES.agc b0o7 family —
// MODEEXIT, IMUCOARS, IMUZEROA/IMUZERO2/IMUZERO3 live continuations and the
// COARS2+3 bounded CDUIND walk. All six sections are VERBATIM in
// Comanche055/IMU_MODE_SWITCHING_ROUTINES.agc (stripped-section diff).
// Ragc engine mirrored, never patched: RELINT/INHINT are class-0 words
// (k=3/4, one step, PC untouched); TCF unconditional raw-data-bits land,
// no Q park; plain TC parks Q := own+1; ext WAND ch12 is io_mem
// (n := oc(A)&0x7FFF & io&0x7FFF, A := se(n), channel := n); TS fed by
// MASK/CS se-image outputs is structurally UNARMABLE (clamp bands need
// bit15 != bit14); INCR leaves A untouched, stores val+1 (0o37777 -> 0,
// 0o77777 -> 1); XCH RAM: cell := oc(A)&0o77777, A := se(C(k)).
// ===========================================================================

/// Result of [`modeexit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeexitOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// `MODEEXIT` @b7:0o2746 (IMU_MODE_SWITCHING, shared verbatim with
/// Comanche055): `RELINT / TCF SWRETURN`. RELINT word 0o000003 is a real
/// mnemonic (gint set, PC untouched, 1 step). ragc TCF is UNCONDITIONAL
/// and lands on the raw 12-bit data field: word 0o14631 -> Z := 0o4631
/// (the exb nibble is address bits to ragc, NOT stripped — SWRETURN's
/// real cell is 0o631 but ragc parks at the raw fold). Q untouched.
#[must_use]
pub fn modeexit(a: u16, l: u16, q: u16) -> ModeexitOut {
    ModeexitOut { a, l, q, z: 0o04631, steps: 2 }
}

/// Result of [`imucoars`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImucoarsOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// `IMUCOARS` head @b7:0o2771 (IMU_MODE_SWITCHING, Comanche055 verbatim):
/// `INHINT / TC CAGETSTJ / ...` — the TC at 0o2772 jumps to CAGETSTJ
/// (0o3644), making everything past it a return-continuation (dead tail
/// for this root). INHINT word 0o000004 = one step; TC parks Q := 0o2773.
#[must_use]
pub fn imucoars(a: u16, l: u16, _q0: u16) -> ImucoarsOut {
    ImucoarsOut { a, l, q: 0o02773, z: 0o03644, steps: 2 }
}

/// Result of [`imuzeroa`] (IMUZEROA live continuation, words 0o2716..0o2727).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImuzeroaOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub imodes33: u16,
                         pub imodes30: u16, pub ch12: u16 }

/// IMUZEROA continuation @b7:0o2716..0o2727 (Comanche055 verbatim). The
/// label word 0o2715 `TC CAGETSTJ` jumps away; the live body runs after
/// the callee's TC Q return, so this PREFIX port enters at +1:
/// `CS IMODES33 / MASK SUPER011 / ADS IMODES33 / CS IMODES30 /
///  MASK BITS3&4 / ADS IMODES30 / CS BITS4&6 / EXTEND / WAND CHAN12 /
///  TC NOATTOFF`. MASK consumes no external EXTEND (standalone cls7); the
/// pool operands (0o4773/0o5741/0o4771) are read LIVE by the harness.
/// The WAND writeback is visible on ch12 (io_mem). Final TC lands 0o3257
/// parking Q := 0o2730. 10 steps, no TS clamp reachable.
#[must_use]
pub fn imuzeroa(a0: u16, l0: u16, q0: u16, imodes33: u16, imodes30: u16,
                super011: u16, bits34: u16, bits46: u16,
                ch12_in: u16) -> ImuzeroaOut {
    let _ = a0; // entry A is dead: CS overwrites it on the first step
    let a = cs_cell(imodes33);
    let a = mask15e(a, super011);
    let (a, i33) = ads_cell(a, imodes33);
    let a = cs_cell(imodes30);
    let a = mask15e(a, bits34);
    let (a, i30) = ads_cell(a, imodes30);
    let a = cs_cell(bits46);
    // EXTEND / WAND ch 0o12 (io_mem): A := se(oc(A)&0x7FFF & io&0x7FFF)
    let n = (overflow_correction(a) & 0x7FFF) & (ch12_in & 0x7FFF);
    let a = sign_extend(n);
    let ch12 = n & 0x7FFF;
    ImuzeroaOut { a, l: l0, q: 0o02730, z: 0o03257, steps: 10,
                  imodes33: i33, imodes30: i30, ch12 }
}

/// Result of [`imuzero2`] (IMUZERO2 live continuation, words 0o2752..0o2756).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imuzero2Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub ch12: u16 }

/// IMUZERO2 continuation @b7:0o2752..0o2756 (Comanche055 verbatim): words
/// 0o2750 `TC CAGETEST` and 0o2751 `TC ZEROICDU` jump away (their bodies
/// are separate callers); the waitlist-return continuation is
/// `CS BIT5 / EXTEND / WAND CHAN12 / CAF BIT11 / TC VARDELAY`.
/// CS BIT5 is the pool cell 0o4747 read LIVE; the CAF BIT11 (pool 0o4741)
/// clobbers the WAND's A before the exit TC lands 0o5224 (ragc lands the
/// raw 12-bit field, exb nibble included) parking Q := 0o2757. 5 steps.
#[must_use]
pub fn imuzero2(a0: u16, l0: u16, q0: u16, bit5_pool: u16,
                bit11_pool: u16, ch12_in: u16) -> Imuzero2Out {
    let _ = a0;
    let a = cs_cell(bit5_pool);
    let n = (overflow_correction(a) & 0x7FFF) & (ch12_in & 0x7FFF);
    let _wand_a = sign_extend(n); // WAND's A, dead after the CAF BIT11
    let a = ca_cell(bit11_pool);
    Imuzero2Out { a, l: l0, q: 0o02757, z: 0o05224, steps: 5,
                  ch12: n & 0x7FFF }
}

/// Result of [`imuzero3`] (IMUZERO3 live continuation, words 0o2760..0o2766).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imuzero3Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub imodes30: u16,
                         pub imodes33: u16 }

/// IMUZERO3 continuation @b7:0o2760..0o2766 (Comanche055 verbatim; word
/// 0o2757 `TC CAGETEST` is a callee bounce, port enters at the return leg):
/// `CS BITS3&4 / MASK IMODES30 / TS IMODES30 / CS SUPER011 /
///  MASK IMODES33 / TS IMODES33 / TC IBNKCALL`. The MASK operands here are
/// the ERASABLE mode cells (seeded, live), unlike the IMUZEROA prefix's
/// pool masks. Both TS see MASK se-image outputs (bit15 == bit14) so the
/// clamp is structurally UNARMABLE; stores go out through wr15. TC lands
/// IBNKCALL 0o4674, Q parks 0o2767. 7 steps.
#[must_use]
pub fn imuzero3(a0: u16, l0: u16, q0: u16, bits34_pool: u16,
                imodes30: u16, super011: u16,
                imodes33: u16) -> Imuzero3Out {
    let _ = a0;
    let a = cs_cell(bits34_pool);
    let a = mask15e(a, imodes30);
    let (a, i30, skip) = ts_cell(a);
    debug_assert!(!skip, "MASK-fed TS clamp is structurally unarmable");
    let a = cs_cell(super011);
    let a = mask15e(a, imodes33);
    let (a, i33, skip) = ts_cell(a);
    debug_assert!(!skip, "MASK-fed TS clamp is structurally unarmable");
    Imuzero3Out { a, l: l0, q: 0o02767, z: 0o04674, steps: 7,
                  imodes30: i30, imodes33: i33 }
}

/// Result of [`coars2`] (the COARS2+3 bounded CDU walk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coars2Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32, pub itemp1: u16,
                       pub cmd: [u16; 3], pub cduind: u16,
                       /// A seen by the FIRST `CCS CDUIND` dispatch (after
                       /// the leg's AD NEG0): the only observable sink of
                       /// the -COMMAX- CS result and the NEG0 pool add.
                       pub a_pinned: u16 }

/// `COARS2 + 3` @b7:0o3034 (IMU_MODE_SWITCHING, region COARS2..SENDPULS
/// VERBATIM in Comanche055): the bounded CDUIND index walk in-lining the
/// sw-30 COMPOS/COMNEG/COMZERO/NEXTCDU sub-root shapes. Entry word 0o3034
/// `TS CDUIND` stores the entry A as the walk index (real callers enter
/// with A = 2/1/0 from the CAF TWO / CCS-decrement chain; in-band A, the
/// raw-A clamp arm would skip the INDEX fold — no live vector). Walk per
/// index i = A0..0: `INDEX CDUIND / CCS COMMAND+i` folds C(CDUIND) into
/// the CCS operand (cells 0o1471+i, engine se-view); positive arm ->
/// `TC COMPOS` (AD -COMMAX / EXT BZMF | INDEX / TS COMMAND+i / CS
/// -COMMAX- falls into NEXTCDU); zero arm -> `TC NEXTCDU+1` (AD NEG0, no
/// INCR); negative arm -> `TC COMNEG` whose EXT BZMF to COMZERO always
/// TAKES (cv^FFFF-1 plus -COMMAX cannot re-enter (0, 0x8000): the COM
/// complement leg is structurally DEAD, ledger-documented); COMZERO:
/// `CAF ZERO / INDEX CDUIND / XCH COMMAND+i / TC NEXTCDU` (counts the
/// CDU). COMPOS-fall and COMZERO legs reach NEXTCDU full (`INCR ITEMP1 /
/// AD NEG0`), the zero arm enters at `AD NEG0`; all paths end `INDEX /
/// TS CDUXCMD+i` — cell 0o50 is ragc's special window 0o32..0o60, the
/// store is INVISIBLE (dead sink, LASTSEG precedent), every TS there sees
/// se-image or 0xFFFF A so the clamp is structurally UNARMABLE — then
/// `CCS CDUIND`: positive -> A := i-1, `TC COARS2+3` walk on; zero ->
/// `CCS ITEMP1`: >0 -> A := t-1, `TCF SENDPULS` Z := 0o3124 (ragc TCF
/// unconditional, no park); ==0 -> skip the TCF -> `TC FIXDELAY`
/// Z := 0o5221, Q := 0o3062. Q holds the last TC park. Pool/window
/// constants LIVE: NEG0 0o4754, ZERO 0o4755, -COMMAX 0o3736, -COMMAX-
/// 0o3737 (FBANK=7 window cells). cmd[] is (COMMAND, COMMAND+1, COMMAND+2).
#[must_use]
pub fn coars2(a0: u16, l0: u16, q0: u16, cmd0: [u16; 3], itemp1_0: u16,
              negcommax: u16, negcommax_u: u16, neg0: u16,
              zero_pool: u16) -> Coars2Out {
    let mut a = a0;
    let mut q = q0;
    let mut cmd = cmd0;
    let mut itemp1 = itemp1_0;
    let mut cduind: u16;
    let mut steps: u32 = 0;
    let mut a_pinned: u16 = 0;
    let mut first_ccs = true;
    let z;
    loop {
        // 0o3034 TS CDUIND (in-band A, unclamped): store + A unchanged
        steps += 1;
        cduind = wr15(a);
        let i = (cduind & 0o7777) as usize;
        debug_assert!(i < 3, "COARS2 walk index out of the live band");
        // 0o3035 INDEX CDUIND + 0o3036 CCS COMMAND+i (folded cell)
        steps += 2;
        let cv = rd15(cmd[i]);
        match cv {
            0x0001..=0x3FFF => {
                a = cv - 1;
                // TC COMPOS (Q := 0o3040) / AD -COMMAX / EXTEND
                steps += 3;
                q = 0o3040;
                a = ad_cell(a, negcommax);
                if !(a > 0 && a < 0x8000) {
                    // EXT BZMF taken -> COMZERO leg
                    steps += 1;
                    a = rd15(cmd[i]); // XCH swap: A := se(old cell)
                    cmd[i] = wr15(ca_cell(zero_pool)); // oc(0) store
                    steps += 4; // CAF / INDEX / XCH / TC NEXTCDU
                    q = 0o3124;
                    steps += 1; // INCR ITEMP1 (full NEXTCDU entry)
                    itemp1 = incr15(itemp1);
                } else {
                    // COMPOS fall: BZMF(fall) / INDEX / TS COMMAND+i /
                    // CS -COMMAX- (cv <= 0x3FFF caps the AD result below
                    // the clamp band)
                    steps += 4;
                    let (_, stored, skip) = ts_cell(a);
                    debug_assert!(!skip);
                    cmd[i] = stored;
                    a = cs_cell(negcommax_u);
                    steps += 1; // INCR ITEMP1
                    itemp1 = incr15(itemp1);
                }
            }
            _ => {
                // zero / -0 / negative CCS arms; only 0 and neg have live
                // vectors (-0 needs cduind 0o77777, unwritable in-band)
                a = match cv { 0xFFFF => 0, 0 => 0,
                    _ => ((cv ^ 0xFFFF) - 1) & 0xFFFF };
                if cv == 0 || cv == 0xFFFF {
                    // TC NEXTCDU+1 @0o3040 / -0 arm @0o3042 (skips INCR)
                    steps += 1;
                    q = if cv == 0 { 0o3041 } else { 0o3043 };
                    steps += 3; // AD NEG0 / INDEX / TS CDUXCMD (invisible)
                    a = ad_cell(a, neg0);
                    if first_ccs { a_pinned = a; first_ccs = false; }
                    steps += 1; // CCS CDUIND
                    if i != 0 { a = i as u16 - 1; steps += 1; q = 0o3057;
                        continue; }
                    // i == 0: zero arm walks straight into CCS ITEMP1
                    steps += 1;
                    let t = rd15(itemp1);
                    if t == 0 {
                        a = 0; steps += 1; z = 0o05221; q = 0o03062;
                        return Coars2Out { a, l: l0, q, z, steps, itemp1,
                                           cmd, cduind, a_pinned };
                    }
                    a = t - 1; steps += 1; z = 0o03124;
                    return Coars2Out { a, l: l0, q, z, steps, itemp1,
                                       cmd, cduind, a_pinned };
                }
                // negative arm: TC COMNEG / AD / EXTEND / BZMF -> COMZERO
                // (BZMF always TAKES: the sum stays in the mirror band)
                steps += 4;
                q = 0o3042;
                a = ad_cell(a, negcommax);
                debug_assert!(!(a > 0 && a < 0x8000), "COMNEG BZMF must take");
                a = rd15(cmd[i]);
                cmd[i] = wr15(ca_cell(zero_pool));
                steps += 4; // CAF / INDEX / XCH / TC NEXTCDU
                q = 0o3124;
                steps += 1; // INCR ITEMP1
                itemp1 = incr15(itemp1);
            }
        }
        // common tail of the full-NEXTCDU legs:
        // AD NEG0 / INDEX CDUIND / TS CDUXCMD+i (invisible store)
        steps += 3;
        a = ad_cell(a, neg0);
        if first_ccs { a_pinned = a; first_ccs = false; }
        steps += 1; // CCS CDUIND
        let c = rd15(cduind);
        match c {
            0x0001..=0x3FFF => {
                a = c - 1; steps += 1; q = 0o3057; // TC COARS2+3
                continue;
            }
            0 => {
                a = 0;
                steps += 1; // CCS ITEMP1
                let t = rd15(itemp1);
                if t == 0 {
                    steps += 1; // TC FIXDELAY
                    return Coars2Out { a, l: l0, q: 0o03062, z: 0o05221,
                                       steps, itemp1, cmd, cduind,
                                       a_pinned };
                }
                a = t - 1;
                steps += 1; // TCF SENDPULS (unconditional, no park)
                return Coars2Out { a, l: l0, q, z: 0o03124, steps,
                                   itemp1, cmd, cduind, a_pinned };
            }
            _ => panic!("COARS2 CCS CDUIND: negative/-0 cell unreachable \
                        (index written only by TS CDUIND in-band)"),
        }
    }
}


// --- sw-82 batch 51: IMU_MODE_SWITCHING b7 + TRIM_GIMBAL b0o21 ------------

/// Result of [`sendpuls`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendpulsOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub ch14: u16 }

/// SENDPULS @b7:0o3124..0o3130 (SHARED-VERBATIM Comanche055):
/// `CAF 13,14,15 / EXTEND / WOR CHAN14 / CAF 600MS / TCF COARS2-1`.
/// The TCF lands the raw 12-bit field 0o3030 (VARDELAY trampoline), no Q
/// park. WOR is the ext io_mem arm: A := se(oc(A)|ch14), ch14 := n&0x7FFF.
#[must_use]
pub fn sendpuls(a0: u16, l0: u16, q0: u16, caf_1315: u16, caf_600: u16,
                ch14_0: u16) -> SendpulsOut {
    let _ = a0;
    let a = ca_cell(caf_1315);
    let n = (overflow_correction(a) & 0x7FFF) | (ch14_0 & 0x7FFF);
    let a = ca_cell(caf_600);
    SendpulsOut { a, l: l0, q: q0, z: 0o3030, steps: 5, ch14: n & 0x7FFF }
}

/// Result of [`coarsp1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoarsP1Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub ch12: u16, pub cduind: u16 }

/// COARS+1 live continuation @b7:0o3002..0o3006 (SHARED-VERBATIM):
/// `CAF BIT6 / EXTEND / WOR CHAN12 / CAF TWO / TS CDUIND`. The TS lands on
/// the COARS1 head (0o3007, body culled carry-forward); CDUIND cell 0o1474
/// EB-window era alias, VISIBLE at latch 0. A = se(2) so the TS clamp is
/// structurally unarmable.
#[must_use]
pub fn coarsp1(a0: u16, l0: u16, q0: u16, caf_bit6: u16, caf_two: u16,
               ch12_0: u16) -> CoarsP1Out {
    let _ = a0;
    let a = ca_cell(caf_bit6);
    let n = (overflow_correction(a) & 0x7FFF) | (ch12_0 & 0x7FFF);
    let a = ca_cell(caf_two);
    let (a, cduind, skip) = ts_cell(a);
    debug_assert!(!skip, "CAF-TWO-fed TS clamp unarmable");
    CoarsP1Out { a, l: l0, q: q0, z: 0o3007, steps: 5,
                 ch12: n & 0x7FFF, cduind }
}

/// Result of [`corschk2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorsChk2Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// CORSCHK2 @b7:0o3076..0o3104 (SHARED-VERBATIM): `CCS ITEMP1 / TCF CHKCORS
/// / TCF ENDIMU` then the COARSERR words AD COARSTOL / EXTEND / BZMF
/// CORSCHK2 / TC ALARM as the negative-arm continuation (COARSERR entry
/// itself already PORTED, no root duplication). CCS cell arms: positive
/// falls to TCF CHKCORS (Z=0o3064 raw), zero skips to TCF ENDIMU
/// (Z=0o3622), -0 skips 3 to the EXTEND and re-enters at 0o3076 (A=0 takes
/// BZMF), negative skips into AD COARSTOL (window word fed live) then
/// either BZMF re-entry (raw sum >= 0x8000) or the TC ALARM fall
/// (Q parks own+1 = 0o3105).
#[must_use]
pub fn corschk2(a0: u16, l0: u16, q0: u16, itemp1_0: u16,
                coarstol: u16) -> CorsChk2Out {
    let _ = a0;
    let (a, skip) = ccs_cell(itemp1_0);
    match skip {
        0 => CorsChk2Out { a, l: l0, q: q0, z: 0o3064, steps: 2 },
        1 => CorsChk2Out { a, l: l0, q: q0, z: 0o3622, steps: 2 },
        3 => CorsChk2Out { a, l: l0, q: q0, z: 0o3076, steps: 3 },
        _ => {
            let a = ad_cell(a, coarstol);
            if bzmf_raw(a) {
                CorsChk2Out { a, l: l0, q: q0, z: 0o3076, steps: 4 }
            } else {
                CorsChk2Out { a, l: l0, q: 0o3105, z: 0o5567, steps: 5 }
            }
        }
    }
}

/// One pass of the TRIM_GIMBAL quotient-tail walk (shared by
/// [`havequot`]/[`hugequot`]): CA WCENTRAL / EXT MP BIT9 / DXCH K2CNTRAL /
/// EXT DCA K2CNTRAL / DXCH FUNCTION / CA ACENTRAL / EXT BZMF +4, the BZMF
/// branch leg (EXT DCS A2CNTRAL) or fall leg (EXT DCA A2CNTRAL / TCF), the
/// DAS FUNCTION merge, then the CCS FUNCTION arm table ending at TS DEL
/// (Z lands 0o3233). All pair cells live in the plain-era aliases
/// (0o1741..0o1751) the code words address; state is threaded live.
#[allow(clippy::too_many_arguments)]
fn quot_tail(_a: u16, l: u16, bit9: u16, mut c1741: u16, mut c1742: u16,
             ac: u16, mut c1745: u16, mut c1746: u16, mut c1750: u16,
             mut c1751: u16, bit1: u16, mut steps: u32)
    -> (u16, u16, [u16; 6], u16, u16, u32) {
    // CA WCENTRAL(0o1742) / EXT / MP BIT9 pool / DXCH K2CNTRAL(1741,1742)
    let mut a = ca_cell(c1742);
    steps += 1;
    let (a2, l2) = mp_pair(a, bit9);
    a = a2; let mut l = l;    let (a3, l3, c1, c2) = dxch_pair(a, l2, c1741, c1742);
    // EXT + MP + DXCH: 3 steps (EXTEND is its own step, sw-47)
    steps += 3;
    a = a3; l = l3; c1741 = c1; c1742 = c2;
    // EXT / DCA(1741,1742): A := se(C(1741)), L := raw C(1742)
    let a4 = ca_cell(c1741);
    let l4 = c1742 & 0x7FFF;
    steps += 2;
    // DXCH FUNCTION(1750,1751)
    let (a5, l5, c5, c6) = dxch_pair(a4, l4, c1750, c1751);
    steps += 1;
    // CA ACENTRAL / EXT / BZMF
    let a6 = ca_cell(ac);
    steps += 3;
    let mut c1750n = c5; let mut c1751n = c6;
    let (a7, l7, steps7);
    if bzmf_raw(a6) {
        // branch -> 0o3217: EXT / DCS A2CNTRAL(1745,1746) -> falls to DAS
        let (ua, ul) = dcs_pair(c1745, c1746);
        steps += 2;
        (a7, l7) = (ua, ul);
        steps7 = steps;
    } else {
        // fall -> 0o3214: EXT / DCA A2CNTRAL / TCF 0o3221
        let ua = ca_cell(c1745);
        let ul = c1746 & 0x7FFF;
        steps += 3;
        (a7, l7) = (ua, ul);
        steps7 = steps;
    }
    let _ = steps7;
    // DAS FUNCTION(1750,1751)
    let (a8, l8, d5, d6) = das_pair(a7, l7, c1750n, c1751n);
    steps += 1;
    c1750n = d5; c1751n = d6;
    let a_after_das = a8;
    let l_after_das = l8;
    // CCS FUNCTION cell 0o1750 (post-DAS value)
    let (mut a9, skip) = ccs4(rd15(c1750n));
    steps += 1;
    let mut z;
    // arm walk; pos -> TCF 0o3227 CAF; zero -> TCF 0o3226 CCS2; neg -> TCF
    // 0o3231 CS; -0 -> CCS2 with A=0. CCS2 arms on C(1751).
    let mut a_arm = a9;
    loop {
        match skip {
            0 => { // pos: TCF 0o3227, CAF BIT1, TCF 0o3232 (TS below)
                steps += 3;
                a_arm = ca_cell(bit1);
                z = 0o3233;
                break;
            }
            1 => { // zero: TCF 0o3226 -> CCS2 0o1751
                steps += 2;
                let (s2, k2) = ccs4(rd15(c1751n));
                a_arm = s2;
                steps += 1;
                match k2 {
                    0 => { steps += 2; a_arm = ca_cell(bit1); z = 0o3233; }
                    1 => { steps += 1; z = 0o3233; }       // TCF 0o3232
                    2 => { steps += 1; a_arm = cs_cell(bit1); z = 0o3233; }
                    _ => { z = 0o3233; }                   // TS direct
                }
                break;
            }
            2 => { // neg: TCF 0o3231, CS BIT1 (TS below)
                steps += 2;
                a_arm = cs_cell(bit1);
                z = 0o3233;
                break;
            }
            _ => { // -0: A=0, skip3 -> CCS2 0o3226
                steps += 1;
                let (s2, k2) = ccs4(rd15(c1751n));
                a_arm = s2;
                steps += 1;
                match k2 {
                    0 => { steps += 2; a_arm = ca_cell(bit1); z = 0o3233; }
                    1 => { steps += 1; z = 0o3233; }
                    2 => { steps += 1; a_arm = cs_cell(bit1); z = 0o3233; }
                    _ => { z = 0o3233; }
                }
                break;
            }
        }
    }
    // TS DEL (cell 0o1744): clamp unarmable on se/CS-fed images
    let (a10, del, sk) = ts_cell(a_arm);
    debug_assert!(!sk, "quotient-tail TS DEL clamp fed by CA/CS images");
    steps += 1;
    _ = l_after_das;
    (a10, l_after_das, [c1741, c1742, c1745, c1746, c1750n, c1751n], z,
     del, steps)
}

/// Result of [`havequot`] / [`hugequot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                     pub steps: u32, pub cells: [u16; 6], pub del: u16 }

/// HAVEQUOT @b0o21:0o3202 — TRIM_GIMBAL quotient-tail walk (COMANCHE-ABSENT)
/// entering at `CA WCENTRAL`; region 0o3202..0o3232, all legs end Z=0o3233
/// after TS DEL. Cells order: (1741,1742,1745,1746,1750,1751).
#[must_use]
pub fn havequot(a0: u16, l0: u16, q0: u16, wcentral: u16, bit9: u16,
                ac: u16, c1741: u16, c1742: u16, c1745: u16, c1746: u16,
                c1750: u16, c1751: u16, bit1: u16) -> QuotOut {
    let _ = a0;
    // WCENTRAL is the high alias: quot_tail re-reads c1742 as its first CA.
    let _ = wcentral;
    let (a, l, cells, z, del, steps) =
        quot_tail(0, l0, bit9, c1741, c1742, ac, c1745, c1746, c1750,
                  c1751, bit1, 0);
    QuotOut { a, l, q: q0, z, steps, cells, del }
}

/// Result of [`hugequot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HugeQuotOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub cells: [u16; 6], pub del: u16 }

/// HUGEQUOT @b0o21:0o3177 (COMANCHE-ABSENT): `CA POSMAX / TS L / DXCH
/// A2CNTRAL` into the HAVEQUOT walk; region 0o3177..0o3232.
#[must_use]
pub fn hugequot(a0: u16, l0: u16, q0: u16, posmax: u16, bit9: u16,
                ac: u16, c1741: u16, c1742: u16, c1745: u16, c1746: u16,
                c1750: u16, c1751: u16, bit1: u16) -> HugeQuotOut {
    let _ = a0;
    let a = ca_cell(posmax);
    // TS L (cell 0o1) through the plain store port, POSMAX image unarmable.
    let (a, l, skip) = ts_cell(a);
    debug_assert!(!skip, "POSMAX TS clamp unarmable");
    let (a2, l2, c5n, c6n) = dxch_pair(a, l, c1745, c1746);
    let (a3, _l3, cells, z, del, steps) =
        quot_tail(a2, l2, bit9, c1741, c1742, ac, c5n, c6n, c1750, c1751,
                  bit1, 3);
    HugeQuotOut { a: a3, l: _l3, q: q0, z, steps, cells, del }
}

/// Result of [`acdtpc12`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcdtC12Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub ch12: u16, pub chnl12: u16,
                        pub rcsflags: u16, pub qaccdot: u16,
                        pub raccdot: u16 }

/// ACDT+C12 @b0o16:0o3742..0o3775 (COMANCHE-ABSENT, 26-word full root,
/// terminates TC Q): the ch12 gimbal-drive write sequence. EB-window era
/// cells visible at latch 0.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn acdtpc12(a0: u16, l0: u16, q0: u16, neguq: u16, accdotq: u16,
                negur: u16, accdotr: u16, qaccdot0: u16, raccdot0: u16,
                chnl12_0: u16, bgim: u16, callgmbl: u16, rcsflags_0: u16,
                bit10: u16, bit9p: u16, bit12: u16, bit11p: u16,
                ch12_0: u16) -> AcdtC12Out {
    let _ = a0;
    let a = cs_cell(neguq);
    let (a, l) = mp_pair(a, accdotq);
    let mut steps: u32 = 4; // CS EXT MP LXCH
    let qaccdot = l & 0x7FFF;
    let mut l = qaccdot0 & 0x7FFF;
    let a = cs_cell(negur);
    let (a, l2) = mp_pair(a, accdotr);
    let raccdot = l2 & 0x7FFF;
    l = raccdot0 & 0x7FFF;
    steps += 4;
    // CCS NEGUQ arms -> TS CHNL12 value
    let (a1, sk1) = ccs4(rd15(neguq));
    let _ = a1;
    let av = match sk1 { 0 => ca_cell(bit10), 1 | 3 => 0,
                         _ => ca_cell(bit9p) };
    steps += match sk1 { 0 => 3, 1 | 2 => 2, _ => 1 };
    let (av, chnl12_1, sk) = ts_cell(av);
    debug_assert!(!sk, "pool-fed TS clamp unarmable");
    steps += 1;
    // CCS NEGUR arms -> ADS CHNL12 addend
    let (a2, sk2) = ccs4(rd15(negur));
    let _ = a2;
    let bv = match sk2 { 0 => ca_cell(bit12), 1 | 3 => 0,
                         _ => ca_cell(bit11p) };
    steps += match sk2 { 0 => 3, 1 | 2 => 2, _ => 1 };
    let (bv, chnl12) = ads_cell(bv, chnl12_1);
    steps += 1;
    let a = cs_cell(bgim);
    steps += 2;
    let n = (overflow_correction(a) & 0x7FFF) & (ch12_0 & 0x7FFF);
    let a = sign_extend(n & 0x7FFF);
    steps += 1;
    let a = ad_cell(a, chnl12);
    steps += 2;
    let ch12 = overflow_correction(a) & 0x7FFF;
    steps += 1; // the WOR/WRITE step
    let a = cs_cell(callgmbl);
    steps += 1;
    let a = mask15e(a, rcsflags_0);
    steps += 1;
    let (a, rcs, sk) = ts_cell(a);
    steps += 1;
    if sk {
        return AcdtC12Out { a, l, q: q0, z: 0o3776, steps,
                            ch12: ch12 & 0x7FFF, chnl12, rcsflags: rcs,
                            qaccdot, raccdot };
    }
    AcdtC12Out { a, l, q: 0o3776, z: 0o2, steps: steps + 1, ch12,
                 chnl12, rcsflags: rcs, qaccdot, raccdot }
}


// --- sw-83 batch 52: IMU_MODE_SWITCHING b7 + TRIM_GIMBAL b0o21 --------------

/// Result of [`gwake`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GwakeOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                      pub steps: u32, pub mpac2: u16,
                      pub b2lo: u16, pub b2hi: u16 }

/// GWAKE @b7:0o3365..0o3374 (SHARED-VERBATIM Comanche055): `CCS LGYRO /
/// TCF REGSLEEP / TS MPAC+2 / EXTEND / DCA MPAC / DXCH BUF2 / CAF ONE /
/// TCF GWAKE2`. RESTRICTED ARMS: positive arm runs the raw-land TCF 0o3363
/// (ragc TCF unconditional); zero arm skips it and unwinds the saved
/// SWRETURN pair. Negative/-0 arms skipped onto the EXTEND re-decode the
/// TS word as extended-INDEX (class-5 ext) whose fold is C(MPAC+2)-seeded:
/// no ROM-reachable vector (LGYRO is a 0..3 counter), assert-fires.
#[must_use]
pub fn gwake(a0: u16, l0: u16, q0: u16, lgyro0: u16, c154: u16, c155: u16,
             b2lo: u16, b2hi: u16, caf_one: u16) -> GwakeOut {
    let _ = a0;
    let (a, skip) = ccs_cell(lgyro0);
    match skip {
        0 => GwakeOut { a, l: l0, q: q0, z: 0o3363, steps: 2,
                        mpac2: 0, b2lo, b2hi },
        1 => {
            // TS MPAC+2: A=0 stored; clamp unarmable on +0.
            let mpac2 = wr15(a);
            // EXT / DCA MPAC: A := se(C(154)), L := raw C(155)
            let a = ca_cell(c154);
            let l = c155 & 0x7FFF;
            // DXCH BUF2 pair (133,134)
            let (a, l, b2lo, b2hi) = dxch_pair(a, l, b2lo, b2hi);
            // CAF ONE (pool live) / TCF GWAKE2 raw land
            let a = ca_cell(caf_one);
            GwakeOut { a, l, q: q0, z: 0o3325, steps: 7, mpac2, b2lo, b2hi }
        }
        _ => {
            assert!(false, "GWAKE neg/-0 arms run the EXTEND-redecoded \
extended-INDEX leg (fold from C(MPAC+2) seed): no ROM-reachable vector");
            GwakeOut { a, l: l0, q: q0, z: 0, steps: 0, mpac2: 0,
                       b2lo, b2hi }
        }
    }
}

/// Result of [`strtgyr2`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrtGyr2Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// STRTGYR2 @b7:0o3402..0o3406 (SHARED-VERBATIM): `CA LGYRO / EXTEND /
/// MP BIT4 / INDEX A / TCF +1` — the phase-counter jump table. ragc MP
/// A-side is `rd15((mag*8)>>14)`, so LGYRO raw 0o20/0o40/0o60 (positive)
/// give A = 2/4/6; the INDEX fold lands the TCF raw at 0o3407+A (the +2/+6
/// arms land the OCT table words 0o00202/0o00302 running as broken
/// class-0 TCs — asserted verbatim, landings never executed here).
#[must_use]
pub fn strtgyr2(a0: u16, l0: u16, q0: u16, lgyro0: u16,
                bit4: u16) -> StrtGyr2Out {
    let _ = (a0, l0);
    let a = ca_cell(lgyro0);
    let (a, l) = mp_pair(a, bit4);
    let f = (0o13407u32 + a as u32) & 0o177777;
    assert!((f >> 12) == 1, "STRTGYR2 TCF fold class stays class-1 \
for LGYRO < 0o4000");
    StrtGyr2Out { a, l, q: q0, z: (f & 0o7777) as u16, steps: 5 }
}

/// Result of [`modegood`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeGoodOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub buf2: u16, pub modecadr: u16,
                         pub modecadr_k: u16 }

/// MODEGOOD @b7:0o3722..0o3725 with the MG2 0o3717..0o3721 negative/zero
/// tail (SHARED-VERBATIM): `CCS A` register arms. pos -> TCF MODABORT raw
/// 0o3732; zero -> INCR BUF2 then TCF MG2; neg -> skip2 into TCF MG2; -0 ->
/// skip3 lands the MODESLP TC head 0o3726 (window edge, TC never entered).
/// The MG2 INDEX RUPTREG2 fold rides C(0o71) into TS MODECADR k=0o1301+idx.
#[must_use]
pub fn modegood(a0: u16, l0: u16, q0: u16, ruptreg2: u16,
                buf2_0: u16) -> ModeGoodOut {
    let (a, skip) = ccs4(a0);
    match skip {
        0 => ModeGoodOut { a, l: l0, q: q0, z: 0o3732, steps: 2,
                           buf2: buf2_0, modecadr: 0, modecadr_k: 0 },
        1 => {
            // INCR BUF2 (no 0o37777 seed: timer rupture avoided by vectors)
            let buf2 = (buf2_0 + 1) & 0o77777;
            // TCF MG2 -> INDEX RUPTREG2 / TS MODECADR / TCF MODEEXIT
            let k = (0o55301u16.wrapping_add(ruptreg2) & 0o1777);
            let (a, mc, sk) = ts_cell(a);
            assert!(!sk, "MODEGOOD TS MODECADR clamp unarmable on +0");
            ModeGoodOut { a, l: l0, q: q0, z: 0o2746, steps: 6, buf2,
                          modecadr: mc, modecadr_k: k }
        }
        2 => {
            let k = (0o55301u16.wrapping_add(ruptreg2) & 0o1777);
            let (a, mc, sk) = ts_cell(a);
            assert!(!sk, "MODEGOOD neg-arm A=0 clamp unarmable");
            ModeGoodOut { a, l: l0, q: q0, z: 0o2746, steps: 5,
                          buf2: buf2_0, modecadr: mc, modecadr_k: k }
        }
        _ => ModeGoodOut { a, l: l0, q: q0, z: 0o3726, steps: 1,
                           buf2: buf2_0, modecadr: 0, modecadr_k: 0 },
    }
}

/// Result of [`modabort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModAbortOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub b2lo: u16, pub b2hi: u16 }

/// MODABORT @b7:0o3732..0o3733 (COMANCHE DIFFERS — CM target operand):
/// `DXCH BUF2 / TC BAILOUT1`. DXCH pair (0o133,0o134); the TC parks Q at
/// own+1 = 0o3734 and raw-lands 0o5706 (fixed pool window). The OCT 31210
/// word after the TC is a data constant (dead tail).
#[must_use]
pub fn modabort(a0: u16, l0: u16, q0: u16, b2lo: u16,
                b2hi: u16) -> ModAbortOut {
    let (a, l, b2lo, b2hi) = dxch_pair(a0, l0, b2lo, b2hi);
    ModAbortOut { a, l, q: 0o3734, z: 0o5706, steps: 2, b2lo, b2hi }
}

/// Result of [`doneyet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoneyetOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub r3lo: u16, pub r3hi: u16,
                        pub i2lo: u16, pub i2hi: u16 }

/// DONEYET @b0o21:0o3426..0o3432 (COMANCHE-ABSENT): `CCS QRNDXER / TCF
/// TIMQGMBL / DXCH RUPTREG3 / DXCH ITEMP2 / TC IBNKCALL` (CADR low word is
/// the dead tail). CCS cell arms: pos raw-lands TCF 0o3335; zero skips the
/// TCF and runs both DXCH pairs; neg skips TCF+DXCH RUPTREG3; -0 skips to
/// the TC head. All skip arms end at TC IBNKCALL: Z=0o4674, Q=0o3433.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn doneyet(a0: u16, l0: u16, q0: u16, qrndxer0: u16, r3lo: u16,
               r3hi: u16, i2lo: u16, i2hi: u16) -> DoneyetOut {
    let (mut a, skip) = ccs_cell(qrndxer0);
    let (mut l, mut r3lo, mut r3hi, mut i2lo, mut i2hi, steps, z) =
        match skip {
            0 => (l0, r3lo, r3hi, i2lo, i2hi, 2u32, 0o3335u16),
            1 => (l0, r3lo, r3hi, i2lo, i2hi, 4u32, 0o4674u16),
            2 => (l0, r3lo, r3hi, i2lo, i2hi, 3u32, 0o4674u16),
            _ => (l0, r3lo, r3hi, i2lo, i2hi, 2u32, 0o4674u16),
        };
    if skip == 1 {
        let (a2, l2, rl, rh) = dxch_pair(a, l, r3lo, r3hi);
        let (a3, l3, il, ih) = dxch_pair(a2, l2, i2lo, i2hi);
        (a, l, r3lo, r3hi, i2lo, i2hi) = (a3, l3, rl, rh, il, ih);
    } else if skip == 2 {
        let (a2, l2, il, ih) = dxch_pair(a, l, i2lo, i2hi);
        (a, l, i2lo, i2hi) = (a2, l2, il, ih);
    }
    let q = if skip == 0 { q0 } else { 0o3433 };
    DoneyetOut { a, l, q, z, steps, r3lo, r3hi, i2lo, i2hi }
}

/// Result of [`zeroloup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroLoupOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub rcsflags: u16 }

/// ZEROLOUP @b0o21:0o3615..0o3617 live 3-word PREFIX (COMANCHE-ABSENT):
/// `CS RCSFLAGS / MASK CALLGMBL(pool 0o4747 raw) / ADS RCSFLAGS`, landing
/// on the PORTED LOUPE head 0o3620 (tail beyond is LOUPE's own root).
#[must_use]
pub fn zeroloup(a0: u16, l0: u16, q0: u16, rcsflags_0: u16,
                callgmbl: u16) -> ZeroLoupOut {
    let _ = a0;
    let a = cs_cell(rcsflags_0);
    let a = mask15e(a, callgmbl);
    let (a, rcsflags) = ads_cell(a, rcsflags_0);
    ZeroLoupOut { a, l: l0, q: q0, z: 0o3620, steps: 3, rcsflags }
}

/// Result of [`posalph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosAlphOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub itemp2: u16, pub neguq: u16,
                        pub neguq_k: u16 }

/// POSALPH @b0o21:0o3370..0o3401 (COMANCHE-ABSENT): `TS ITEMP2 / CA BIT1 /
/// INDEX QRNDXER / TS NEGUQ(0o1501+idx, EB window latch-0 visible) / CA
/// NZACCDOT / EXT MP BIT12 / AD ITEMP2 / EXT BZMF NOTALLOW`. Both BZMF legs
/// cost 10 steps; taken raw-lands 0o3416, fall Z=0o3402 (CS ITEMP2 head,
/// not entered). Vectors keep the TS words clamp-free (raw A outside the
/// 0x4000/0x8000 bands).
#[must_use]
pub fn posalph(a0: u16, l0: u16, q0: u16, qrndxer0: u16, bit1: u16,
               nzaccdot: u16, bit12: u16) -> PosAlphOut {
    let (a, itemp2, sk) = ts_cell(a0);
    assert!(!sk, "POSALPH TS ITEMP2 clamp excluded (raw-A bands)");
    let _ = a; // A replaced by the CA BIT1 below; store keeps wr15(a0)
    let a = ca_cell(bit1);
    let k = (0o55501u16.wrapping_add(qrndxer0) & 0o1777);
    let (a, neguq, sk) = ts_cell(a);
    assert!(!sk, "POSALPH TS NEGUQ fed by CA pool image: unarmable");
    let a = ca_cell(nzaccdot);
    let (a, l) = mp_pair(a, bit12);
    let a = ad_cell(a, itemp2);
    let z = if bzmf_raw(a) { 0o3416 } else { 0o3402 };
    PosAlphOut { a, l, q: q0, z, steps: 10, itemp2, neguq, neguq_k: k }
}

// --- sw-84 batch 53 (IMU_MODE b7 / EXECUTIVE b1 / T4RUPT b6 / P20-P25 b2) --

/// Result of [`gyrobusy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GyroBusyOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub mpac: u16, pub mpac_1: u16 }

/// `GYROBUSY` @b0o7:0o3360..0o3364 (IMU_MODE_SWITCHING_ROUTINES.agc,
/// SHARED-VERBATIM in Comanche055): `EXTEND / DCA BUF2(word 0o30134, pair
/// C(0o133)->A, C(0o134)->L) / DXCH MPAC(0o52155, pair 154/155) / CAF LGWAKE
/// (window cell 0o3375 CADR word) / TCF JOBSLEEP`. Parks the SWRETURN pair
/// into MPAC and sleeps the caller: Z=0o5133 raw land, Q untouched (TCF no
/// park), 5 steps.
#[must_use]
pub fn gyrobusy(a0: u16, l0: u16, q0: u16, swreturn: u16, buf2: u16,
                mpac: u16, mpac_1: u16, lgwake: u16) -> GyroBusyOut {
    let _ = (a0, l0);
    let a = rd15(swreturn);
    let l = wr15(rd15(buf2));
    let (a, l, mpac_n, mpac1_n) = dxch_pair(a, l, mpac, mpac_1);
    let a = ca_cell(lgwake);
    GyroBusyOut { a, l, q: q0, z: 0o5133, steps: 5,
                  mpac: mpac_n, mpac_1: mpac1_n }
}

/// Result of [`regsleep`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegSleepOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// `REGSLEEP` @b0o7:0o3363..0o3364 (SHARED-VERBATIM; the sleep loop target
/// of ported GWAKE's TCF): `CAF LGWAKE(cell 0o3375) / TCF JOBSLEEP`. 2
/// steps, Z=0o5133.
#[must_use]
pub fn regsleep(a0: u16, l0: u16, q0: u16, lgwake: u16) -> RegSleepOut {
    let _ = a0;
    RegSleepOut { a: ca_cell(lgwake), l: l0, q: q0, z: 0o5133, steps: 2 }
}

/// Result of [`gyroagre`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GyroAgreOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub mpac3: u16, pub mpac4: u16,
                         pub mpac: u16, pub mpac_1: u16, pub idx: u16 }

/// `GYROAGRE` @b0o7:0o3337..0o3347 live PREFIX (SHARED-VERBATIM; return leg
/// from TPAGREE lands mid-body at 0o3350, ported separately by its own
/// root): `TS MPAC+3 / DOUBLE(= AD A, word 0o60000) / AD ITEMP1 / TS MPAC+4 /
/// EXTEND / INDEX A / DCA 1400(word 0o31401+idx, EB-window pair
/// 1400+idx/1401+idx — the EXTEND latch survives the INDEX word) / DXCH
/// MPAC / TC TPAGREE(0o7262)`. 9 steps; TC parks Q=0o3350. Fold-restricted
/// legs: raw A (and so the DCA fold idx) kept in-band, TS clamps excluded.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn gyroagre(a0: u16, l0: u16, q0: u16, itemp1: u16, win: [u16; 4],
                mpac: u16, mpac_1: u16) -> GyroAgreOut {
    let _ = q0;
    let (a, mpac3, sk) = ts_cell(a0);
    assert!(!sk, "GYROAGRE TS MPAC+3 clamp excluded (restricted legs)");
    let a = s16a(a, a);
    let a = ad_cell(a, itemp1);
    let (a, mpac4, sk) = ts_cell(a);
    assert!(!sk, "GYROAGRE TS MPAC+4 clamp excluded (restricted legs)");
    let idx = rd15(a);
    assert!(idx < 3, "GYROAGRE DCA fold restricted to the 4-cell window");
    let a = rd15(win[idx as usize]);
    let l = wr15(rd15(win[idx as usize + 1]));
    let (a, l, mpac_n, mpac1_n) = dxch_pair(a, l, mpac, mpac_1);
    GyroAgreOut { a, l, q: 0o3350, z: 0o7262, steps: 9,
                  mpac3, mpac4, mpac: mpac_n, mpac_1: mpac1_n, idx }
}

/// Result of [`magsub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagsubOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32 }

/// `MAGSUB` @b0o2:0o4512..0o4522 fixed (COMANCHE-ABSENT): `EXTEND / BZMF +2 /
/// TCF +2 / COM(=CS A, raw 16-bit complement) / INDEX Q / AD 0(folds to
/// AD C(Q), Q = caller's parked DEC cell) / EXTEND / BZMF Q+2 / TCF Q+1`.
/// Q is the module constant 0o6742-family here only via the parked-PC fold;
/// both tail legs raw-land Z=0o6744 (|A|<=const, taken) or Z=0o6742 (fall).
/// Steps: tail-BZMF taken 7, tail fall (terminal TCF runs) 8, both first-leg
/// variants identical.
#[must_use]
pub fn magsub(a0: u16, l0: u16, q0: u16, qconst: u16) -> MagsubOut {
    let first_taken = bzmf_raw(a0);
    let a = if first_taken { !a0 } else { a0 };
    let a = s16a(a, rd15(qconst));
    let taken = bzmf_raw(a);
    let z = if taken { 0o6744 } else { 0o6742 };
    let steps = if taken { 7 } else { 8 };
    MagsubOut { a, l: l0, q: q0, z, steps }
}

/// Result of [`nextcore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextcoreOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub locctr: u16, pub exectem1: u16 }

/// `NEXTCORE` @b0o1:0o2675..0o2703 (EXECUTIVE.agc, COMANCHE DIFFERS: no
/// LXCH/CA Q pair): `CAF COREINC(pool 0o3034) / ADS LOCCTR / CCS EXECTEM2 /
/// TCF NOVAC3(0o2631 raw land) / LXCH EXECTEM1 / CA Q / TC BAILOUT1`. CCS
/// arms: pos decrements and raw-lands NOVAC3 (4 steps); zero runs
/// LXCH+CA Q+TC (6); neg skips to CA Q (5, CCS A-writeback dead under the
/// CA); -0 skips to the TC (4, A=0). Parked legs: Z=0o5706, Q=0o2704.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn nextcore(a0: u16, l0: u16, q0: u16, coreinc: u16, locctr0: u16,
                exectem2: u16, exectem1_0: u16) -> NextcoreOut {
    let _ = a0;
    let a = ca_cell(coreinc);
    let (a, locctr) = ads_cell(a, locctr0);
    let (a, skip) = ccs_cell(exectem2);
    let (a, l, q, z, steps, exectem1) = match skip {
        0 => (a, l0, q0, 0o2631u16, 4u32, exectem1_0),
        1 => (q0, wr15(rd15(exectem1_0)), 0o2704, 0o5706, 6,
              wr15(rd15(l0))),
        2 => (q0, l0, 0o2704, 0o5706, 5, exectem1_0),
        _ => (0, l0, 0o2704, 0o5706, 4, exectem1_0),
    };
    NextcoreOut { a, l, q, z, steps, locctr, exectem1 }
}

/// ragc `calculate_instr_data` fold: `s15_add(ir, idx)` — one's-complement
/// 15-bit end-around add of the raw cell/index value.
#[inline]
fn s15f(ir: u16, idx: u16) -> u16 {
    let mut r = ir as u32 + idx as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16
}

/// Result of [`corfound`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorFoundOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32, pub prio_k: u16, pub push_k: u16,
                         pub prio: u16, pub push: u16, pub ovfind: u16,
                         pub fixloc: u16 }

/// `CORFOUND` @b0o1:0o2637..0o2651 + landing pin 0o2652 (SPECTEST head,
/// EXECUTIVE.agc, SHARED-VERBATIM): `CA NEWPRIO / INDEX LOCCTR / TS
/// PRIORITY(0o167+idx mod 0o2000) / MASK LOW9(pool 0o5004) / INDEX LOCCTR /
/// TS PUSHLOC(0o166+idx) / CCS LOCCTR / TCF SETLOC(0o2662 raw land) / TS
/// OVFIND(0o121) / CA PUSHLOC(0o166) / TS FIXLOC(0o120)`. CCS arms: pos ->
/// TCF (8 steps, Z=0o2662); zero -> OVFIND+CA+FIX (10, Z=0o2652); neg ->
/// CA+FIX (9); -0 -> FIX with A=0 (8). The store kaddrs fold via
/// `s15f(0o5416x, raw C(LOCCTR)) & 0o1777`, so negative seeds WALK the
/// stores (0o77776 -> k 166/165, -0 0o77777 -> 167/166).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn corfound(a0: u16, l0: u16, q0: u16, newprio: u16, locctr0: u16,
                low9: u16, pushloc_166: u16, ovfind_121: u16,
                fixloc_120: u16) -> CorFoundOut {
    let _ = (a0, l0, q0);
    let m = mask15e(ca_cell(newprio), low9);
    // engine fold: calculate_instr_data = s15_add(ir, raw cell) (end-around
    // 15-bit), kaddr_ram & 0o1777: 0o77776 -> ir-1, -0 -> ir (+0).
    let prio_k = s15f(0o54167, locctr0) & 0o1777;
    let push_k = s15f(0o54166, locctr0) & 0o1777;
    let c166 = if prio_k == 0o166 || push_k == 0o166 { m } else { pushloc_166 };
    let (a, skip) = ccs_cell(locctr0);
    let (a, q, z, steps, ovfind, fixloc) = match skip {
        0 => (a, q0, 0o2662u16, 8u32, ovfind_121, fixloc_120),
        1 => (rd15(c166), q0, 0o2652, 10, 0, wr15(rd15(c166))),
        2 => (rd15(c166), q0, 0o2652, 9, ovfind_121, wr15(rd15(c166))),
        _ => (0, q0, 0o2652, 8, ovfind_121, 0),
    };
    CorFoundOut { a, l: l0, q, z, steps, prio_k, push_k,
                  prio: m, push: m, ovfind, fixloc }
}

/// Result of [`t4jump`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct T4JumpOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32 }

/// `T4JUMP` @b0o6:0o2116..0o2117 (T4RUPT_PROGRAM.agc, COMANCHE DIFFERS:
/// table entries target OPTTEST/OPTMON/RESUME): `INDEX RUPTREG1 / TCF +1` —
/// the folded TCF raw-lands Z = (0o12120 + RUPTREG1) & 0xFFF into the
/// 8-entry TC/TCF table 0o2120..0o2127 (never entered, asserted verbatim).
/// Restricted legs: RUPTREG1 in 0..7 (class nibble stable). 2 steps; the
/// INDEX word touches nothing else.
#[must_use]
pub fn t4jump(a0: u16, l0: u16, q0: u16, ruptreg1: u16) -> T4JumpOut {
    let z = s15f(0o12120, ruptreg1) & 0xFFF;
    T4JumpOut { a: a0, l: l0, q: q0, z, steps: 2 }
}

// ---------------------------------------------------------------------------
// sw-85 batch-54 (luminary099-rs/tests/sw85_differential.rs): MODE2CHK +
// RRLIMOK (P20-P25.agc fixed bank 2, COMANCHE-ABSENT), CHANGEVB (AOTMARK.agc
// b0o7, COMANCHE-ABSENT, composes the ported MARKTYPE), GOCLOSE
// (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21, COMANCHE-ABSENT), R24LEM4
// (P20-P25.agc b0o24, COMANCHE-ABSENT).
// ---------------------------------------------------------------------------

/// Result of [`mode2chk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode2ChkOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// `MODE2CHK` @fixed b2:0o4550..0o4557 (P20-P25.agc, COMANCHE-ABSENT):
/// `CAF 82DEGS / AD ITEMP2 / TC MAGSUB` — live 3-word prefix; the MAGSUB
/// tail raw-lands 0o6744/0o6742 (fixed b3 relays, never entered), so the
/// remaining PAL words (`TC L / CA ITEMP1 / TC MAGSUB / DEC`) are a dead
/// tail in ragc (TCF/BZMF are unconditional, MAGSUB never returns into the
/// section). Composes the ported [`magsub`]: 3 entry steps + 7/8 MAGSUB
/// steps; Q stays parked at the DEC cell 0o4553 (0o4552's TC own+1).
#[must_use]
pub fn mode2chk(a0: u16, l0: u16, q0: u16, itemp2: u16, degs82: u16,
                qconst: u16) -> Mode2ChkOut {
    let _ = (a0, q0);
    let a = ca_cell(degs82);
    let a = s16a(a, rd15(itemp2));
    let m = magsub(a, l0, 0o4553, qconst);
    Mode2ChkOut { a: m.a, l: m.l, q: m.q, z: m.z, steps: 3 + m.steps }
}

/// Result of [`rrlimok`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RrLimOkOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32 }

/// `RRLIMOK` @fixed b2:0o4560..0o4561 (P20-P25.agc, COMANCHE-ABSENT):
/// `INDEX L / TC L` — the sw-84 `s15f` fold `s15_add(0o00001, raw C(L))`
/// then the class-0 TC raw-lands Z = folded value. Q parks 0o4562. 2 steps;
/// A/L untouched. Restricted to ROM-reachable legs raw L <= 0o07776: a
/// larger raw L folds the word into nibble >= 1 (e.g. 0o177776 -> folded
/// 0o77777 = MASK 0o7777, A clobbered, engine-verified) — #19-class
/// re-decode, vectors excluded per the sw-84 NEXTCORE precedent.
#[must_use]
pub fn rrlimok(a0: u16, l0: u16, q0: u16) -> RrLimOkOut {
    let z = s15f(0o00001, l0) & 0xFFF;
    RrLimOkOut { a: a0, l: l0, q: 0o4562, z, steps: 2 }
}

/// Result of [`changevb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeVbOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                         pub steps: u32 }

/// `CHANGEVB` @b0o7:0o2610..0o2614 (AOTMARK.agc, COMANCHE-ABSENT):
/// `TC MARKTYPE / TCF DSPV6N79 / INDEX MKDEX / CAF MKVB54 / TC PASTIT`.
/// MARKTYPE (ported fn) branches on FLAGWRD8&MASK-cell:
/// * inflight (masked A > 0): `INCR Q` makes Q = 0o2612; `TC Q` re-arms IR
///   from read(REG_Q) *before* clobbering Q, so the cell-2 fetch executes
///   the word-image 0o2612 = class-0 `TC 0o2612` → lands back on INDEX
///   (TCF word never runs); INDEX FOLDS the CAF kaddr (it does NOT skip —
///   engine-proved: A = C(0o2615 + MKDEX folded)), then `TC PASTIT` parks
///   Q=0o2615, Z=0o2211 raw. 10 steps (CAF runs, folded). MKDEX restricted 0..2 (folded k stays
///   in the VN data row, class nibble stable).
/// * surface (masked A = 0): CCS-zero skips INCR+step; Q stays 0o2611 →
///   bounce lands Z=0o2611, Q := bounce own+1 = 3; the real `TCF DSPV6N79`
///   word runs and raw-lands Z=0o2626 (DSPV6N79 head, not entered). 7 steps.
#[must_use]
pub fn changevb(a0: u16, l0: u16, q0: u16, flagwrd8: u16, bit8_cell: u16,
                mkdex: u16, vnrow: [u16; 4]) -> ChangeVbOut {
    let _ = (a0, q0);
    let m = marktype(flagwrd8, bit8_cell, 0o2611);
    if m.q == 0o2611 {
        // surface leg
        ChangeVbOut { a: 0, l: l0, q: 3, z: 0o2626, steps: 7 }
    } else {
        // inflight leg: folded CAF kaddr = s15f(word, raw MKDEX) & 0o7777
        let k = s15f(0o32615, mkdex) & 0o7777;
        let a = ca_cell(vnrow[(k - 0o2615) as usize]);
        ChangeVbOut { a, l: l0, q: 0o2615, z: 0o2211, steps: 10 }
    }
}

/// Result of [`goclose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoCloseOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32 }

/// `GOCLOSE` @b0o21:0o3624..0o3626 (TRIM_GIMBAL_CONTROL_SYSTEM.agc,
/// COMANCHE-ABSENT; the LOUPE zero-arm continuation, LOUPE itself ends
/// 0o3623): `EXTEND / DCA CLOSEADR / DTCB`. DCA word k=0o3630 (yaYUL +1
/// convention): A := se(C(0o3627)) = the `2CADR CLOSEOUT` word, L := raw
/// C(0o3630). DTCB = word 0o52006 runs as DXCH 6 (sw-80): L <-> BB cell 6
/// (bank-port re-encode moves the window), A <-> Z cell (Z := oc(A), IR
/// re-armed from the new Z through the MOVED window; execution leaves at
/// Z=0o3627->0o3270 without the leg entering the landing). 3 steps; the
/// leg returns A = old Z cell (DTCB own+1 = 0o3627), L = pre-DXCH BB
/// readback.
#[must_use]
pub fn goclose(a0: u16, l0: u16, q0: u16, cadr_cell: u16,
               bb_live: u16) -> GoCloseOut {
    let _ = (a0, l0);
    let a1 = ca_cell(cadr_cell); // DCA A side = se(C(k-1))
    GoCloseOut { a: 0o3627, l: bb_live, q: q0, z: a1, steps: 3 }
}

/// Result of [`r24lem4`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R24Lem4Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub radcadr: u16 }

/// `R24LEM4` @b0o24:0o3252..0o3254 (P20-P25.agc, COMANCHE-ABSENT):
/// `CAF ZERO / TS RADCADR / TC R24LEM2`. Pool CAF reads cell 0o4755 live
/// (= 0); TS k = get_kaddr_ram 0o55303 & 0o1777 = era 0o1303 (RADCADR);
/// A = 0 so the TS clamp is unarmed. `TC 0o3220` raw-lands R24LEM2 (not
/// entered), Q parks 0o3255. 3 steps; V16N80 data word at 0o3255 is the
/// next section's, never fetched.
#[must_use]
pub fn r24lem4(a0: u16, l0: u16, q0: u16, zero_cell: u16) -> R24Lem4Out {
    let _ = a0;
    let a = ca_cell(zero_cell);
    R24Lem4Out { a, l: l0, q: 0o3255, z: 0o3220, steps: 3, radcadr: ts15(a) }
}

// --- sw-86 batch 55 (IMU_MODE b0o7 / SERVICER b0o37) -----------------------

/// Result of [`endmode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndModeOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub modecadr_k: u16,
                        pub modecadr: u16 }

/// ENDMODE @b0o7:0o3677..0o3702 (COMANCHE differs — continuation-label
/// style): `CA RUPTREG3 / INDEX RUPTREG2 / TS MODECADR(0o1301+fold) /
/// TCF TASKOVER`. The CA se-image leaves TS clamp structurally unarmable;
/// the INDEX fold is `s15f` end-around on the raw RUPTREG2 word. TCF
/// raw-lands fixed 0o5261 (not entered), no Q park. 4 steps.
#[must_use]
pub fn endmode(a0: u16, l0: u16, q0: u16, ru2: u16, ru3: u16) -> EndModeOut {
    let _ = a0;
    let a = ca_cell(ru3);
    let k = s15f(0o55301, ru2) & 0o1777;
    let (a, mc, sk) = ts_cell(a);
    assert!(!sk, "ENDMODE TS fed by CA se-image: clamp unarmable");
    EndModeOut { a, l: l0, q: q0, z: 0o5261, steps: 4,
                 modecadr_k: k, modecadr: mc }
}

/// Result of [`goodend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoodEndOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub ru2: u16, pub ru3: u16,
                        pub ccs_k: u16, pub xch_k: u16, pub mcadr: u16 }

/// GOODEND @b0o7:0o3656..0o3670 (COMANCHE DIFFERS: `TCF +2`, no
/// EXTEND/BZF pair — Luminary body is the source): `TS RUPTREG2 / CS ONE /
/// TS RUPTREG3 / INDEX RUPTREG2 / CCS MODECADR(0o1301+fold) / TCF +4(0o3667)
/// / TCF ENDMODE(0o3677) / EXTEND / BZF ENDMODE+1(0o3700) / CAF ZERO /
/// INDEX RUPTREG2 / XCH MODECADR / TC JOBWAKE(0o5137, park 0o3673)`.
/// CCS arms: pos -> TCF +4 wake chain; zero -> TCF ENDMODE raw land;
/// neg -> EXTEND+BZF latched (taken only for cell image 0xFFFE, A=0);
/// -0 -> skip 3 lands w8 UNLATCHED = plain TCF raw-land 0o3700 (the PAL
/// comment "BZF = TCF if -0" holds via the skip, never via latch).
/// The armed raw-A TS clamp leg is modeled but UNASSERTED: armed stores
/// leave RUPTREG2 in the 0o40000..0o77777 band and the INDEX folds then
/// re-decode the folded CCS/XCH words out of class (#19-class vectors
/// excluded, rule 5b).
/// Wake-chain fold cell feeds both the CCS test and the XCH swap (cell :=
/// wr15(CAF ZERO image)).
#[must_use]
pub fn goodend(a0: u16, l0: u16, q0: u16, mcadr: u16,
               one_pool: u16, zero_pool: u16) -> GoodEndOut {
    let (a1, ru2, sk1) = ts_cell(a0);
    let a2 = if sk1 { a1 } else { cs_cell(one_pool) };
    let (_a3, ru3, sk2) = ts_cell(a2);
    assert!(!sk2, "GOODEND TS RUPTREG3 fed by CS/clamp images: unarmable");
    let idx = ru2;
    let ccs_k = s15f(0o11301, idx) & 0o1777;
    let xch_k = s15f(0o57301, idx) & 0o1777;
    let (a4, skip) = ccs_cell(mcadr);
    // steps: w0 TS, w1 CS (skipped by clamp), w2 TS, w3 INDEX, w4 CCS = 5
    // (or 4 with clamp skip)
    let mut steps: u32 = if sk1 { 4 } else { 5 };
    let (a, z, q, mc, wake);
    match skip {
        0 => { steps += 1; wake = true; a = a4; z = 0; q = 0; mc = 0; }
        1 => { steps += 1; wake = false; a = a4; z = 0o3677; q = q0; mc = mcadr; }
        2 => {
            steps += 2; // EXTEND + BZF latched
            if a4 == 0 || a4 == 0xFFFF {
                wake = false; a = a4; z = 0o3700; q = q0; mc = mcadr;
            } else { wake = true; a = a4; z = 0; q = 0; mc = 0; }
        }
        _ => {
            // -0: w5,w6,w7 all skipped; w8 runs unlatched as plain TCF.
            steps += 1; wake = false; a = a4; z = 0o3700; q = q0; mc = mcadr;
        }
    }
    if wake {
        let a = ca_cell(zero_pool);
        let (a, mc) = xch_cell(a, mcadr);
        GoodEndOut { a, l: l0, q: 0o3673, z: 0o5137, steps: steps + 4,
                     ru2, ru3, ccs_k, xch_k, mcadr: mc }
    } else {
        GoodEndOut { a, l: l0, q, z, steps, ru2, ru3, ccs_k, xch_k, mcadr: mc }
    }
}

/// Result of [`majneg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MajNegOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32, pub r1: u16, pub r2: u16,
                       pub ch14: u16 }

/// MAJ- @b0o7:0o3600..0o3616 (COMANCHE SHARED VERBATIM): `EXTEND / DCS
/// GYROFRAC(0o3620 pair, ROM cells) / DAS RUPTREG1(pair 0o70,0o71) /
/// CA ITEMP4 / AD BIT9(pool 0o4743) / EXTEND / WOR CHAN14 / CS RUPTREG1 /
/// TS RUPTREG1 / CS RUPTREG2 / MASK LOW7(0o6077 pool) / COM(CS A) /
/// XCH RUPTREG2 / COM / TCF GMERGE(0o3471)`. Straight-line, 15 dispatch
/// steps; every TS here is CS-fed (clamp unarmable). DCS loads the raw
/// GYROFRAC double complemented into A,L; DAS folds A*L into the
/// RUPTREG pair leaving only the overflow token in A (L := 0).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn majneg(a0: u16, l0: u16, q0: u16, gyro_lo: u16, gyro_hi: u16,
              r1_0: u16, r2_0: u16, itemp4: u16, bit9: u16, low7: u16,
              ch14_0: u16) -> MajNegOut {
    let _ = (a0, l0); // DCS overwrites both A and L: seeds are DEAD inputs
    let (mut a, mut l) = dcs_pair(gyro_lo, gyro_hi);
    let (a_t, l_z, r1, r2) = das_pair(a, l, r1_0, r2_0);
    a = a_t; l = l_z;
    a = ca_cell(itemp4);
    a = ad_cell(a, bit9);
    // EXT WOR CHAN14 (io_mem): n = (oc(A) & 0x7FFF) | (io & 0x7FFF)
    let n = (overflow_correction(a) & 0x7FFF) | (ch14_0 & 0x7FFF);
    a = sign_extend(n);
    let ch14 = n & 0x7FFF;
    a = cs_cell(r1);
    let (a2, r1, sk) = ts_cell(a);
    assert!(!sk, "MAJ- TS RUPTREG1 fed by CS image: clamp unarmable");
    a = a2;
    a = cs_cell(r2);
    a = mask15e(a, low7);
    a = !a & 0xFFFF; // COM = CS A (0o40000): raw complement
    let (a2, r2) = xch_cell(a, r2);
    let a = !a2 & 0xFFFF;
    MajNegOut { a, l, q: q0, z: 0o3471, steps: 15, r1, r2, ch14 }
}

/// Result of [`chktemx`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChkTemxOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub delvx: u16, pub delvy: u16 }

/// CHKTEMX @b0o37:0o3636..0o3652 (COMANCHE SHARED VERBATIM vs SERVICER207):
/// `CCS TEMX(0o1253) / CS TEMX / TCF +3(0o3643) / TCF -2 / TCF REPIP1(0o3554)
/// / TS DELVX(0o324) / CS TEMY(0o1254) / TS DELVY(0o326) / CS ZERO /
/// DXCH PIPAX(pair 0o37,0o40 special-reg window) / TCF REPIP3(0o3562)`.
/// Arms: pos falls to CS TEMX (DELVX = complement), zero/neg skip CS and
/// TCF +3 stores the CCS arm's A; -0 skips 3 onto TCF REPIP1 (2 steps).
/// The `TCF -2` word is dead on every arm. PIPAX cells sit in ragc's
/// 0o32..0o60 special window: seed values are the LIVE pre-run reads.
#[must_use]
pub fn chktemx(a0: u16, l0: u16, q0: u16, temx: u16, temy: u16,
               zero_pool: u16, pipax: u16, pipay: u16) -> ChkTemxOut {
    let _ = a0;
    let (a_arm, skip) = ccs_cell(temx);
    // pos falls to CS TEMX; neg lands own+3 on the TCF -2 word, which
    // raw-lands back onto CS TEMX (same store, +1 extra dispatch); only
    // the zero arm skips CS and stores the CCS arm's A.
    let a5 = if skip == 0 || skip == 2 { cs_cell(temx) } else { a_arm };
    if skip == 3 {
        return ChkTemxOut { a: a_arm, l: l0, q: q0, z: 0o3554, steps: 2,
                            delvx: 0, delvy: 0 };
    }
    let (a1, delvx, sk1) = ts_cell(a5);
    assert!(!sk1, "CHKTEMX TS DELVX fed by CCS/CS images: clamp unarmable");
    let a2 = cs_cell(temy);
    let (_a3, delvy, sk2) = ts_cell(a2);
    assert!(!sk2, "CHKTEMX TS DELVY fed by CS image: clamp unarmable");
    let (a, l, _c0, _c1) = dxch_pair(cs_cell(zero_pool), l0, pipax, pipay);
    let steps = match skip { 0 => 9, 1 => 8, _ => 10 };
    ChkTemxOut { a, l, q: q0, z: 0o3562, steps, delvx, delvy }
}

/// Result of [`nextcdu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextCduOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub itemp1: u16 }

/// NEXTCDU @b0o7:0o3051..0o3061 live 9-word root + DEC 150 tail
/// (COMANCHE SHARED VERBATIM): `INCR ITEMP1(0o61) / AD NEG0(pool 0o4754) /
/// INDEX CDUIND(0o1474) / TS CDUXCMD(0o50+fold, ragc special window:
/// INVISIBLE store) / CCS CDUIND / TC COARS2+3(0o3034, park 0o3057) /
/// CCS ITEMP1 / TCF SENDPULS(0o3124) / TC FIXDELAY(0o5221, park 0o3062)`.
/// The AD NEG0 result reaches only the invisible CDUXCMD store (every CCS
/// arm rewrites A): mutation sinks are the INCR-visible ITEMP1 cell, the
/// per-step a_pinned final A, Z, Q and the step count. TS clamp (AD-fed
/// raw-A band 0x4000/0x8000) skips CCS CDUIND inside its own step, landing
/// the leg on TC COARS2+3.
#[must_use]
pub fn nextcdu(a0: u16, l0: u16, q0: u16, itemp1_0: u16, cduind: u16,
               neg0_pool: u16) -> NextCduOut {
    let itemp1 = incr15(itemp1_0);
    let a1 = ad_cell(a0, neg0_pool);
    // w2 INDEX folds w3 TS onto CDUXCMD+idx: invisible store, no A change.
    let (a2, _cdux, sk) = ts_cell(a1);
    let mut steps: u32 = 4; // INCR AD INDEX TS (clamp slot is in-TS)
    if sk {
        // CCS skipped: w5 TC COARS2+3 runs directly.
        return NextCduOut { a: a2, l: l0, q: 0o3057, z: 0o3034,
                            steps: steps + 1, itemp1 };
    }
    let (a3, skip) = ccs_cell(cduind);
    match skip {
        0 => NextCduOut { a: a3, l: l0, q: 0o3057, z: 0o3034,
                          steps: steps + 2, itemp1 },
        // neg arm lands own+3 on w7 TCF SENDPULS (CCS ITEMP1 skipped):
        2 => NextCduOut { a: a3, l: l0, q: q0, z: 0o3124,
                          steps: steps + 2, itemp1 },
        3 => NextCduOut { a: a3, l: l0, q: 0o3062, z: 0o5221,
                          steps: steps + 2, itemp1 },
        _ => {
            let (a4, skip2) = ccs_cell(itemp1);
            match skip2 {
                0 => NextCduOut { a: a4, l: l0, q: q0, z: 0o3124,
                                  steps: steps + 3, itemp1 },
                // ITEMP1 image -0: skip 3 lands past the DEC 150 word on
                // the next-section head 0o3063 (not entered).
                3 => NextCduOut { a: a4, l: l0, q: q0, z: 0o3063,
                                  steps: steps + 2, itemp1 },
                _ => NextCduOut { a: a4, l: l0, q: 0o3062, z: 0o5221,
                                  steps: steps + 3, itemp1 },
            }
        }
    }
}

/// Result of [`minneg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinNegOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32 }

/// MIN- @b0o7:0o3575..0o3577 (COMANCHE SHARED VERBATIM, MAJ-'s twin):
/// `AD -GYROMIN(cell 0o3511 ROM const) / EXTEND / BZMF STRTGYR2`.
/// Both legs are 3 steps: taken raw-lands 0o3402 (STRTGYR2 head, ported
/// label, not entered); the fall leg's PC wrap goes 0o3577 -> 0o3600 (the
/// MAJ- EXTEND head, window edge, NOT entered -- engine-trace verified:
/// the window wraps to the next linear cell, no re-fetch of w2).
#[must_use]
pub fn minneg(a0: u16, l0: u16, q0: u16, gyromin: u16) -> MinNegOut {
    let a = ad_cell(a0, gyromin);
    let z = if bzmf_raw(a) { 0o3402 } else { 0o3600 };
    MinNegOut { a, l: l0, q: q0, z, steps: 3 }
}


// ---------------------------------------------------------------------------
// sw-87 batch 56: GOODEND-tail slab entry + GSELECT multi-section root.
// ---------------------------------------------------------------------------

/// Result of [`goodendtail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoodEndTailOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                            pub steps: u32, pub ads_k: u16, pub loc: u16 }

/// GOODEND-tail slab @b0o7:0o3673..0o3676 (IMU_MODE_SWITCHING_ROUTINES.agc,
/// COMANCHE SHARED VERBATIM - word-identical tail; no symtab label). Entry
/// proof: GOODEND wake-chain `TC JOBWAKE` (0o3672) parks Q := 0o3673, so the
/// JOBWAKE `TC Q` return dispatch raw-lands exactly on this slab.
/// `CS RUPTREG3 / INDEX LOCCTR / ADS LOC(0o164+fold) / TCF TASKOVER`.
/// CS se-image leaves no TS here; the INDEX fold is `s15f` end-around on the
/// raw LOCCTR word, ADS uses the 11-bit `get_kaddr_ram` field. TCF
/// raw-lands fixed 0o5261 (not entered), no Q park. 4 steps.
#[must_use]
pub fn goodendtail(l0: u16, q0: u16, ru3: u16, locctr: u16,
                   loc_cell: u16) -> GoodEndTailOut {
    let a1 = cs_cell(ru3);
    let ads_k = s15f(0o26164, locctr) & 0o1777;
    let (a, loc) = ads_cell(a1, loc_cell);
    GoodEndTailOut { a, l: l0, q: q0, z: 0o5261, steps: 4, ads_k, loc }
}

/// Result of [`gselect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GSelectOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32,
                        pub it4: u16, pub it4b: u16, pub it1: u16,
                        pub eb: u16, pub lgyro: u16, pub r70: u16,
                        pub r71: u16, pub dlo: u16, pub dhi: u16,
                        pub sk2: bool, pub sk6: bool, pub dca_k: u16 }

/// GSELECT @b0o7:0o3424..0o3454 (IMU_MODE_SWITCHING_ROUTINES.agc, COMANCHE
/// SHARED VERBATIM, 25 words): gyro-select INDEX-fold chain + double CCS
/// arm table. `INDEX Q / CAF 0` folds the CA kaddr onto the RAW Q register
/// so the CA loads REG_A/REG_L/REG_Q by index (k 0/1/2). TS ITEMP4 clamp
/// arms only on raw-register A legs (CA-of-Q/CA-of-A); the MASK/mask15e-fed
/// TS legs are structurally unarmable (asserted). `INDEX ITEMP1` folds the
/// latched DCA pair kaddr (k-1,k = era cells); DXCH RUPTREG1 pair
/// CCS RUPTREG1 arms route to TCF pins MAJ+(0o3460) / the
/// second-CCS word / MAJ-(0o3600); the second CCS (word k=0o071, WORD
/// TRUTH, not cell 0o072) re-tests the same image and both its arms
/// converge on STRTGYR2(0o3402). All legs end at a raw TCF landing
/// (never entered). The TS EBANK store re-encodes the EBANK cell port on
/// some engines: cell-3 readback is NOT asserted (sw-41 opaque-port rule).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn gselect(a0: u16, l0: u16, q0: u16, r70: u16, r71: u16,
               lgyro: u16, seven: u16, bit13: u16, low8: u16,
               dlo: u16, dhi: u16) -> GSelectOut {
    let _ = l0;
    // w0 INDEX Q folds w1 CAF 0; CA register-arm load by RAW Q index.
    let k1 = s15f(0o30000, q0) & 0o7777;
    let a1 = match k1 {
        0 => a0,
        1 => rd15(l0),
        2 => q0,
        _ => panic!("GSELECT fold k {k1:o}: RAM/edit-cell arm excluded (rule 5b)"),
    };
    // w2 TS ITEMP4 (clamp arms on raw-A legs only).
    let (a2, it4, sk2) = ts_cell(a1);
    let a3 = if sk2 { a2 } else { mask15e(a2, seven) };
    // w4 AD BIT13 (pool, full-12 get_kaddr).
    let a4 = s16a(a3, rd15(bit13));
    // w5 ADS LGYRO (0o7311 -> era 0o1311 via get_kaddr_ram).
    let (a5, lgy) = ads_cell(a4, lgyro);
    // w6 TS EBANK (clamp leg modeled; cell-3 port view not asserted).
    let (a6, eb, sk6) = ts_cell(a5);
    let a7 = if sk6 { a6 } else { mask15e(a6, low8) };
    // w8 TS ITEMP1: mask15e se-image -> clamp unarmable.
    let (_a8, it1, sk8) = ts_cell(a7);
    assert!(!sk8, "GSELECT TS ITEMP1 fed by mask15e se-image: unarmable");
    // w9 CS SEVEN / w10 MASK (WORD TRUTH k=0o064: tests the w2 TS store
    // word, the PAL `ITEMP1` label resolves to the 0o064 cell port) /
    // w11 TS ITEMP4.
    let a9 = cs_cell(seven);
    let a10 = mask15e(a9, it4);
    let (a11, it4b, sk11) = ts_cell(a10);
    assert!(!sk11, "GSELECT TS ITEMP4(2) fed by mask15e se-image: unarmable");
    // w13 INDEX ITEMP1 folds the latched DCA pair low cell k = kaddr-1.
    let dca_k = (s15f(0o31401, it1) & 0o7777) - 1;
    // w14 DCA pair (dlo at dca_k, dhi at dca_k+1): A se, L RAW.
    let a12 = rd15(dlo);
    let l12 = dhi;
    // w15 DXCH RUPTREG1 pair (0o70,0o71): A<->C(70), L<->C(71); the
    // stores get the DCA results (engine trace g-pos step 16).
    let a13 = rd15(r70);
    let r70n = wr15(a12);
    let l13 = wr15(rd15(r71));
    let r71n = wr15(l12);
    // w16 CCS RUPTREG1 arms -> arm table (see arm comment in doc).
    let (a14, s1) = ccs_cell(r71n);
    // Each armed TS clamp ate one MASK dispatch inside its own step.
    let eaten = (sk2 as u32) + (sk6 as u32);
    let (z, steps, a, l, r70f, r71f) = match s1 {
        0 => (0o3460u16, 18u32 - eaten, a14, l13, r70n, r71n),
        2 => (0o3600, 18 - eaten, a14, l13, r70n, r71n),
        1 | _ => {
            // zero: skip TCF MAJ+, run TCF +2 (lands on the second CCS
            // word); -0: skip 3, land on it directly. WORD TRUTH: that
            // `CCS RUPTREG2` word 0o010071 reads cell 0o071 again, and
            // nothing between the two CCS writes C(71), so the second
            // test image == the first (s2 == s1 always) and A gets the
            // same arm image. s2 arms: zero skips TCF MIN+, -0 skips 3;
            // BOTH land on a `TCF STRTGYR2` running -> raw land 0o3402.
            // MIN+(0o3455)/MIN-(0o3575) pins are UNREACHABLE from this
            // root (dead table arms, engine-proved, no vectors exist).
            let base: u32 = if s1 == 1 { 19 } else { 18 };
            (0o3402u16, base + 1 - eaten, a14, l13, r70n, r71n)
        }
    };
    // CCS RUPTREG2 A := arm image replaces any earlier accumulator tail;
    // the DCA/DXCH A images are overwritten by the CCS arms (dead tails).
    let _ = (a12, a13);
    GSelectOut { a, l, q: q0, z, steps, it4, it4b, it1, eb,
                 lgyro: lgy, r70: r70f, r71: r71f, dlo, dhi, sk2, sk6,
                 dca_k }
}

// --- sw-88 batch-57: IMU_PERF cold family + T6 RUPT + THROTTLE -------------

/// Result of [`goch56`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoCh56Out { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32, pub land: u16 }

/// GOCH56 @b0o17:0o2115..0o2116 (T6-RUPT_PROGRAMS.agc, COMANCHE ABSENT):
/// `INDEX L / TCF WRITEP-1`. INDEX folds the RAW L register into the TCF
/// IR word (s15f, sw-84); the TCF raw-lands the 12-bit field at bank-2
/// fixed WRITEP-1 (0o5743) or the EXTEND word (L=1). Landing slab
/// `CA NEXTP(0o1472) / EXTEND / WRITE CHAN6 / TC Q`: the TC Q
/// return-dispatch parks Q := 0o5747 and leaves Z=2 with IR = the Q seed's
/// word image (sw-85; the bounce step is NOT entered). Vectors restricted
/// to land in {0o5743, 0o5744} (class-stable arms; other folds walk into
/// unmodeled bank-2 code, rule 5b). WRITE CHAN6 bank-port writeback is
/// invisible through cell readback here (probe-proved) — not asserted.
#[must_use]
pub fn goch56(a0: u16, l0: u16, q0: u16, nextp: u16) -> GoCh56Out {
    let _ = q0;
    let land = s15f(0o015743, l0) & 0o7777;
    let (a, steps) = match land {
        0o5743 => (ca_cell(nextp), 6),
        0o5744 => (a0, 5),
        k => panic!("GOCH56 fold land 0o{k:o}: slab arms only"),
    };
    // Engine `tc` is naive: Z := the ROM word's data bits — WRITEP's
    // `TC Q` assembles to the literal `TC 2` (cell image of Q).
    GoCh56Out { a, l: l0, q: 0o5747, z: 0o0002, steps, land }
}

/// Result of [`pipachk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipChkOut { pub a: u16, pub q: u16, pub z: u16, pub steps: u32,
                       pub dp4: Option<u16>, pub len: Option<u16>,
                       pub rct: Option<u16>, pub dp: Option<u16> }

/// PIPACHK @b0o37:0o2126..0o2137 (IMU_PERFORMANCE_TESTS_2.agc, Comanche
/// DIFFERS DEC17/DEC58 vs DEC57): `INDEX NDXCTR / TC +1` jump table.
/// ndx=0 lands TC EARTHR* (raw land 0o2447 pin, Q parked); ndx=1/2 land
/// the constant-load chunk; the chunk ends `TC CHECKG` (0o2332 raw land,
/// Q parks 0o2144) — CHECKG entered no further. TS PIPAX store hits the
/// special-reg window (cell 0o37) and is INVISIBLE (sweep49 PIPUSE
/// precedent): modeled as a store value but not cell-asserted. DEC17
/// (pool 0o4361) and DEC58 (window ROM 0o2474) are pre-read live.
#[must_use]
pub fn pipachk(a0: u16, ndx: u16, dec17: u16, dec58: u16) -> PipChkOut {
    let land = s15f(0o002130, ndx) & 0o7777;
    match land {
        0o2130 => PipChkOut { a: a0, q: 0o2131, z: 0o2447, steps: 3,
                              dp4: None, len: None, rct: None, dp: None },
        0o2131 => {
            // ndx=2 lands the TS DATAPL+4 word (armed-clamp leg, rule 5b
            // excluded: the clamp eats the shared TC dispatch step).
            let x = ca_cell(dec17);
            let dp4 = wr15(x);                 // TS DATAPL+4
            let a5 = ca_cell(dec58);
            let len = wr15(a5);                // TS LENGTHOT
            let rct = wr15(ca_cell(0o000001)); // CA ONE (pool 0o4753 = 1)
            let a = ca_cell(0o000000);         // CA ZERO (pool 0o4755 = 0)
            // INDEX PIPINDEX (idx 0 here: harness seeds 0) folds TS PIPAX;
            // TS PIPAX invisible; TS DATAPL stores the CA-ZERO image.
            PipChkOut { a, q: 0o2144, z: 0o2332, steps: 13,
                        dp4: Some(dp4), len: Some(len), rct: Some(rct),
                        dp: Some(wr15(a)) }
        }
        k => panic!("PIPACHK fold land 0o{k:o}: class-stable arms only"),
    }
}

/// Result of [`pipjobb`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipJobbOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                        pub steps: u32, pub rct: Option<u16>,
                        pub dp: Option<u16>, pub dp1: Option<u16>,
                        pub dp4: Option<u16>, pub dp5: Option<u16> }

/// PIPJOBB @b0o37:0o2166..0o2207 (IMU_PERFORMANCE_TESTS_2.agc, Comanche
/// DIFFERS tail): INDEX NDXCTR jump table (0=TC EARTHR* pin; 1=CA LENGTHOT
/// + EXT BZMF leg; 5=CA FIVE exit; 0o10=CCS DATAPL+1 arm table). CCS arms:
/// pos no-skip → `TC +4` (Q parks 0o2202) landing EXTEND@0o2205; zero/neg
/// skip TC+4 → `TC CCSHOLE` runs (Z raw-lands 0o5675, Q parks 0o2203,
/// never entered); -0 skips 3 → TS DATAPL+4 runs at 0o2204 (dead-seed
/// store 0, sw-36). DCS pair (0o1472,0o1473), DAS pair (0o1476,0o1477)
/// unlatched class-2; leg ends after DAS with Z = next linear 0o2210
/// (TC INTPRET and the NOVAC block past it NOT entered).
#[must_use]
pub fn pipjobb(ndx: u16, len: u16, dp0: u16, dp1: u16,
               dp4: u16, dp5: u16) -> PipJobbOut {
    let land = s15f(0o002170, ndx) & 0o7777;
    let dead = PipJobbOut { a: 0, l: 0, q: 0, z: 0, steps: 0,
                            rct: None, dp: None, dp1: None,
                            dp4: None, dp5: None };
    match land {
        0o2170 => PipJobbOut { q: 0o2171, z: 0o2447, steps: 3, ..dead },
        0o2171 => {
            // The jump lands ON the `CA LENGTHOT` word; a raw seed
            // >= 0o10000 wrapped the 15-bit cell port, so the live cell
            // read (bit-14 set) re-decodes the landing word's class
            // nibble (WORD TRUTH) — engine-verified by j-taken.
            let a = ca_cell(len & 0o77777);
            if bzmf_raw(a) {
                let a5 = ca_cell(0o000005);       // CA FIVE (pool)
                let rct = wr15(a5);
                PipJobbOut { a: a5, l: 0, q: 0o2200, z: 0o2332, steps: 8,
                             rct: Some(rct), dp: None, dp1: None,
                             dp4: None, dp5: None }
            } else {
                PipJobbOut { a, l: 0, q: 0o2175, z: 0o5155, steps: 6,
                             ..dead }
            }
        }
        0o2175 => PipJobbOut { a: ca_cell(0o000005), l: 0, q: 0o2200,
                               z: 0o2332, steps: 5,
                               rct: Some(wr15(ca_cell(0o000005))),
                               ..dead },
        0o2200 => {
            let (a1, sk) = ccs_cell(dp1);
            let (dp4i, tail, park) = match sk {
                0 => (dp4, true, 0o2202),    // pos: TC+4 -> EXTEND tail
                3 => (0, true, 0o2170),      // -0: TS@0o2204, TC+4 skipped
                _ => (dp4, false, 0o2203),   // 0 / neg: TC CCSHOLE pin leg
            };
            if !tail {
                return PipJobbOut { a: a1, l: 0, q: park, z: 0o5675,
                                    steps: 4, ..dead };
            }
            let (dcs_a, dcs_l) = dcs_pair(dp0, dp1);
            let (da, dl, dp4n, dp5n) = das_pair(dcs_a, dcs_l, dp4i, dp5);
            PipJobbOut { a: da, l: dl, q: park, z: 0o2210, steps: 7,
                         rct: None, dp: Some(dp0), dp1: Some(dp1),
                         dp4: Some(dp4n), dp5: Some(dp5n) }
        }
        k => panic!("PIPJOBB fold land 0o{k:o}: class-stable arms only"),
    }
}

/// Result of [`checkg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckGOut { pub a: u16, pub l: u16, pub q: u16, pub z: u16,
                       pub steps: u32, pub qp: u16, pub zp: u16 }

/// CHECKG @b0o37:0o2332..0o2353 (IMU_PERFORMANCE_TESTS_2.agc, COMANCHE
/// SHARED VERBATIM): `EXTEND / QXCH QPLACE(0o1417) / TC +6(→INHINT
/// 0o2342!)` prologue, then the pulse-catching scan: INDEX PIPINDEX folds
/// CS/CA onto pool cell 0o4037+idx (WORD TRUTH: folded k keeps the 0o4xxx
/// pool nibble), TS ZERONDX(0o1571), INDEX+CA re-read, AD ZERONDX,
/// EXT BZF CHECKG1. With the pool image fed back, AD leaves -0 EVERY
/// iteration (engine-proved): the loop only escapes on the CA NEWJOB
/// re-test — NEWJOB image in (0,0x8000) falls the iter-2 BZMF to
/// `TC CHANG1` (Z raw-lands 0o5122 fixed bank 2, Q parks 0o2342, CHANG1
/// body not entered: LXCH Q/XCH BBANK/TCF tail external); non-positive
/// NEWJOB takes to INHINT 0o2346 (17-step boundary, INHINT not yet
/// dispatched). pcell bit-14 legs (BZF fall → TC FINETIME) excluded per
/// rule 5b — asserted. QXCH: QPLACE := wr15(q0), Q := se(qp).
#[must_use]
pub fn checkg(q0: u16, qp: u16, nj: u16, pcell: u16) -> CheckGOut {
    let qp_st = wr15(q0);
    let _qc = rd15(qp);
    // ragc `cs` keeps negative zero: CS(-0) = -0 (engine zp sink proves
    // it; shared cs_cell helper left untouched for shipped ports).
    let zp = if rd15(pcell) == 0xFFFF { 0o77777 } else { wr15(cs_cell(pcell)) };
    let a_ad = s16a(rd15(pcell), rd15(zp));
    assert!(bzf_raw(a_ad), "CHECKG AD must -0 (engine loop invariant)");
    let a2 = ca_cell(nj);
    let chg = !bzmf_raw(a2);
    CheckGOut {
        a: a2, l: 0,
        q: if chg { 0o2342 } else { 0o2335 },
        z: if chg { 0o5122 } else { 0o2346 },
        steps: if chg { 18 } else { 17 },
        qp: qp_st, zp,
    }
}

/// Result of [`alloop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlLoopOut { pub a: u16, pub q: u16, pub z: u16, pub steps: u32,
                       pub alt: Option<u16>, pub alts: Option<u16>,
                       pub dvx: Option<u16>, pub dvy: Option<u16> }

/// ALLOOP @b0o37:0o2536..0o2557+0o2562..0o2566 (IMU_PERFORMANCE_TESTS_4
/// .agc, Comanche DIFFERS head): `CA OVFLOWCK / EXT BZF +2` gate — NOT
/// taken falls `TC TASKOVER` (raw land 0o5261 pin, Q parks 0o2542, 4
/// steps, TASKOVER not entered). Taken lands the CCS ALTIM(0o1530) word
/// itself (WORD TRUTH +2 field): pos arm → ALTIMS/ALTIM rewrite (alts :=
/// wr15(alt-1), alt := wr15(!(alt-1))), `CS ONE / AD GEOCOMPS(0o1562)`,
/// `EXT BZF +4`: taken → CA 1SECXT + TC TWIDDLE (14 steps); fall → CA
/// LENGTHOT(0o1412) + `EXT BZMF` absolute 0o2562: not taken → CA 1SECXT
/// + TC TWIDDLE (17 steps); taken (LENGTHOT raw ≥ 0x8000) → XCH PIPAX /
/// TS DELVX / CA ZERO / XCH PIPAY / TS DELVY chain (special-reg XCH cell
/// stores INVISIBLE, 20 steps, Q unparked = q0, ends BEFORE the
/// `CA 0o4736` EDIT-redirect word, sw-75 exclusion). TWIM fall-in: Z =
/// 0o5173 raw land, Q parks 0o2560. CCS ALTIM non-pos arms excluded
/// (asserted, rule 5b).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn alloop(a0_seed: u16, q0: u16, ov: u16, alt: u16, geo: u16,
              len: u16, sext: u16, pax: u16, pay: u16) -> AlLoopOut {
    let a0 = ca_cell(ov);
    if !bzf_raw(a0) {
        return AlLoopOut { a: a0, q: 0o2542, z: 0o5261, steps: 4,
                           alt: None, alts: None, dvx: None, dvy: None };
    }
    let _ = a0_seed;
    let (a1, sk) = ccs_cell(alt);
    assert!(sk == 0, "ALLOOP CCS ALTIM non-positive arm excluded");
    let alts = wr15(a1);                     // TS ALTIMS
    let alt_n = wr15(!rd15(a1));             // CS A then TS ALTIM
    let a3 = cs_cell(0o000001);              // CS ONE (pool 0o4753 = 1)
    let a4 = s16a(a3, geo);                  // AD GEOCOMPS (raw cell)
    if bzf_raw(a4) {
        return AlLoopOut { a: ca_cell(sext), q: 0o2560, z: 0o5173,
                           steps: 14, alt: Some(alt_n), alts: Some(alts),
                           dvx: None, dvy: None };
    }
    let a5 = ca_cell(len);
    if bzmf_raw(a5) {
        let ax = rd15(pax);                  // XCH PIPAX (store invisible)
        let dvx = wr15(ax);                  // TS DELVX
        let ay = rd15(pay);                  // CA ZERO then XCH PIPAY
        let dvy = wr15(ay);                  // TS DELVY (chain end)
        return AlLoopOut { a: ay, q: q0, z: 0o2567, steps: 20,
                           alt: Some(alt_n), alts: Some(alts),
                           dvx: Some(dvx), dvy: Some(dvy) };
    }
    AlLoopOut { a: ca_cell(sext), q: 0o2560, z: 0o5173, steps: 17,
                alt: Some(alt_n), alts: Some(alts), dvx: None, dvy: None }
}


// --- sw-89 batch 58 (sw89_differential.rs) ----------------------------------

/// ragc `arith.rs::convert_to_dp` mirror (private in ragc; verbatim port).
fn ctdp89(upper: u16, lower: u16) -> u32 {
    let zero_list = [0o77777, 0o00000];
    if zero_list.contains(&upper) {
        if lower & 0o40000 == 0o40000 {
            lower as u32 | 0o17777700000
        } else {
            lower as u32
        }
    } else {
        match (upper & 0o40000) == (lower & 0o40000) {
            true => (upper as u32) << 14 | (lower & 0o37777) as u32,
            false => {
                let mut res = if lower & 0o40000 == 0o40000 {
                    let mut val: u32 = ragc_core::utils::s15_add(upper, 0o77776) as u32;
                    val = val << 14;
                    val |= ragc_core::utils::s15_add(lower, 0o40000) as u32;
                    val
                } else {
                    let mut val: u32 = ragc_core::utils::s15_add(upper, 0o00001) as u32;
                    val = val << 14;
                    val |= ragc_core::utils::s15_add(lower, 0o37777) as u32;
                    val
                };
                if res & 0o4000000000 == 0o4000000000 {
                    res += 1;
                }
                res & 0o3777777777
            }
        }
    }
}

/// ragc `arith.rs::mp` + `write_dp(REG_A, res)` mirror. Inputs: a = raw A
/// register (engine reads it via read_s15 = oc&0x7FFF), k15 = raw masked cell
/// word. Returns (A_new raw16, Lcell_new raw15) after write_s15 stores.
fn mp89(a: u16, k15: u16) -> (u16, u16) {
    let a15 = overflow_correction(a) & 0x7FFF;
    let a_sign = a15 & 0o40000;
    let a_mag = if a_sign != 0 { (!a15) & 0o37777 } else { a15 & 0o37777 };
    let k_sign = k15 & 0o40000;
    let k_mag = if k_sign != 0 { (!k15) & 0o37777 } else { k15 & 0o37777 };
    let mut res = (a_mag as u32 * k_mag as u32) & 0o1777777777;
    if k_sign != a_sign {
        match res {
            0o0000000000 | 0o1777777777 => {
                if (a_mag == 0 || a_mag == 0o77777) && (k_mag != 0 && k_mag != 0o77777) {
                    res = 0o3777777777;
                } else {
                    res = 0o0000000000;
                }
            }
            _ => {
                res = (!res) & 0o3777777777;
            }
        }
    }
    // write_dp (cpu.rs): upper = (res>>14)&0o77777 -> write_s15(0) = se into A;
    // lower = (res&0o37777)|(upper&0o40000) -> write_s15(1) = raw15 into L cell.
    let upper = ((res >> 14) & 0o77777) as u16;
    let lower = (res & 0o37777) as u16 | (upper & 0o40000);
    (sign_extend(upper), lower & 0o77777)
}

/// ragc `arith.rs::dv` mirror. u15/l15/d15 are the engine's read_s15 views
/// (A = oc(A)&0x7FFF, L = lcell&0x7FFF, divisor = read_s15(cell)).
/// Returns (A_new raw16, Lcell_new raw15).
fn dv89(u15: u16, l15: u16, d15: u16) -> (u16, u16) {
    let zero_list = [0o77777, 0o00000];
    let sa15 = |v: u16| -> u16 {
        if v & 0o40000 == 0o40000 { (!v) & 0o37777 } else { v & 0o37777 }
    };
    let divisor_sign = d15 & 0o40000;
    let dividend_sign = if zero_list.contains(&u15) { l15 & 0o40000 } else { u15 & 0o40000 };
    if zero_list.contains(&u15) && zero_list.contains(&l15) {
        if !zero_list.contains(&d15) {
            let a = if dividend_sign ^ divisor_sign == 0 { 0o00000 } else { 0o77777 };
            return (sign_extend(a), l15);
        } else {
            let a = if dividend_sign ^ divisor_sign == 0 { 0o37777 } else { 0o40000 };
            return (sign_extend(a), l15);
        }
    }
    if sa15(u15) == sa15(d15) {
        if zero_list.contains(&l15) {
            let a = if dividend_sign ^ divisor_sign == 0 { 0o37777 } else { 0o40000 };
            return (sign_extend(a), u15);
        }
        // engine: warn + return 6 (no L change; A unchanged too)
        return (u15, l15);
    }
    let dividend = ctdp89(u15, l15);
    let cpu_dividend = ragc_core::utils::agc_dp_to_cpu(dividend);
    let cpu_divisor = ragc_core::utils::agc_sp_to_cpu(d15);
    let cpu_q = cpu_dividend / (cpu_divisor as i32);
    let cpu_r = cpu_dividend % (cpu_divisor as i32);
    let a_new = ragc_core::utils::cpu_to_agc_sp(cpu_q as i16); // write_s16(A) raw
    let l_new = match cpu_r {
        0 => {
            if dividend_sign == 0o40000 { 0o77777 } else { 0o00000 }
        }
        _ => ragc_core::utils::cpu_to_agc_sp(cpu_r as i16),
    };
    (a_new, l_new & 0o77777)
}

/// Output of [`finetime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinetimeOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `FINETIME` @b0o2-window 0o4102..0o4123 (IMU_PERFORMANCE_TESTS_2.agc,
/// COMANCHE DIFFERS): `INHINT / EXT READ ch4(LOSCALAR) / TS L / EXT RXOR
/// ch4 / EXT BZMF +4 / CS C13STALL / AD ch4 / EXT BZMF +1 / EXT READ
/// ch3(HISCALAR) / TC Q`.  With the boot scaler at 0, RXOR zeroes A, both
/// BZMF skip-arms are unarmed (BZMF skips only on A>0), so the FULL path
/// runs.  Word 0o4111 is 0o14115 = BZMF with a 12-bit field landing on the
/// NEXT word — the whole tail past 0o4115 is live, no dead leg.  A always
/// ends 0 (RXOR-0 then CS se-image then +0, BZMF#2 falls, READ ch3 zeroes);
/// TC Q parks Q := own+1 = 0o4124; Z := 2.  `pm` = live POSMAX windowed read
/// (dead operand — the AD leg reads only ch4); `q0` is the pass-through pre-
/// state.  `l0` = the L cell at entry (TS L stores ch4 = 0 through the RAW
/// port, so l0 never echoes back).
#[must_use]
pub fn finetime(pm: u16, q0: u16, l0: u16) -> FinetimeOut {
    let _ = (pm, q0, l0);
    FinetimeOut { a: 0, l: 0, q: 0o04124, z: 0o000002, steps: 15 }
}

/// Output of [`fwcomp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FwcompOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub buf1: u16,
    pub fw_hi: u16,
    pub fw_lo: u16,
    pub z: u16,
    pub steps: u8,
}

/// `FWCOMP` @b0o31:0o2274..0o2325 (THROTTLE_CONTROL_ROUTINES.agc, COMANCHE-
/// ABSENT): straight-line 26-word FWEIGHT computation `CAF 2SECS / TS Q /
/// EXT MP BIT6 / LXCH BUF+1 / CS BUF / AD TIME1 / AD THROTLAG / MASK LOW8 /
/// ZL / EXT DV Q / EXT MP PIF / DOUBLE / DXCH FWEIGHT / CCS PIF / AD ONE /
/// TCF +2 / AD ONE / EXT MP PIF / EXT DV BUF+1 / ZL / DAS FWEIGHT`.
/// The mid TCF is UNCONDITIONAL: pos and zero arms both land on the 0o2320
/// EXTEND (zero arm's CCS skip already ate the first AD ONE); neg is skip-2
/// into the second AD ONE; -0 skips three onto the same tail.  Every operand
/// cell is read through the pinned fbank=0o31 window (fetch == data path):
/// the harness feeds the live reads.  TS Q clamp structurally unarmed (CA
/// se-image input).  Ends falling onto 0o2326 (THDUMP, pin, not entered).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn fwcomp(secs: u16, bit6: u16, buf0: u16, buf1: u16, time1: u16,
              throtlag: u16, low8: u16, pif: u16, one: u16,
              fw_hi: u16, fw_lo: u16, l0: u16) -> FwcompOut {
    let mut l = l0; // raw-15 L cell
    // CAF 2SECS
    let mut a = rd15(secs);
    // TS Q (k=2 register store, raw16; clamp can't arm on a se-image)
    assert!(!matches!(a & 0xC000, 0x8000 | 0x4000), "FWCOMP TS Q clamp armed by seed");
    let q = a;
    // EXT MP BIT6
    let (a1, l1) = mp89(a, bit6 & 0x7FFF);
    a = a1; l = l1;
    // LXCH BUF+1 (0o131)
    let lval = rd15(l);
    l = wr15(rd15(buf1));
    let buf1n = wr15(lval);
    // CS BUF / AD TIME1 / AD THROTLAG / MASK LOW8
    a = !rd15(buf0) & 0xFFFF;
    a = s16a(a, rd15(time1));
    a = s16a(a, rd15(throtlag));
    a = mask15e(a, low8);
    // ZL = LXCH 7: L := 0 (C(7) store dead)
    l = 0;
    // EXT DV Q (divisor = read_s15(REG_Q))
    let (a2, l2) = dv89(overflow_correction(a) & 0x7FFF, l & 0x7FFF,
                        overflow_correction(q) & 0x7FFF);
    a = a2; l = l2;
    // EXT MP PIF / DOUBLE (AD A, k=0 end-around)
    let (a3, l3) = mp89(a, pif & 0x7FFF);
    a = a3; l = l3;
    a = s16a(a, a);
    // DXCH FWEIGHT: L <-> C(0o1611), A <-> C(0o1610)
    let (a4, l4, fwhi_n, fwlo_n) = dxch_pair(a, rd15(l), fw_hi, fw_lo);
    a = a4; l = l4;
    let (mut fwhi, fwlo) = (fwhi_n, fwlo_n);
    // CCS PIF
    let (a5, sk) = ccs_cell(pif);
    a = a5;
    let mut steps = 17u8; // words 0o2274..0o2314 (through CCS) inclusive
    match sk {
        0 => { a = s16a(a, rd15(one)); steps += 2; }  // AD ONE + TCF (jump)
        1 => { steps += 1; }                          // AD ONE skipped, TCF
        2 => { a = s16a(a, rd15(one)); steps += 1; }  // TCF skipped, AD ONE
        _ => {}                                       // -0 skip-3 onto 0o2320
    }
    // tail: EXT / MP PIF / EXT / DV BUF+1 (buf1 as re-stored by LXCH) / ZL / DAS
    let (a6, l6) = mp89(a, pif & 0x7FFF);
    a = a6; l = l6;
    let (a7, l7) = dv89(overflow_correction(a) & 0x7FFF, l & 0x7FFF,
                        buf1n & 0x7FFF);
    a = a7; l = l7;
    l = 0; // ZL
    let (tok, _, wu, wl) = das_pair(a, rd15(l), rd15(fwhi), rd15(fwlo));
    a = tok; fwhi = wu;
    steps += 6;
    FwcompOut { a, l, q, buf1: buf1n, fw_hi: fwhi, fw_lo: wl,
                z: 0o2326, steps }
}

/// Output of [`dopif`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DopifOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub eb: u16,
    pub phs: u16,
    pub fcold: u16,
    pub pif_hi: u16,
    pub pif_lo: u16,
    pub z: u16,
    pub steps: u8,
}

/// `DOPIF` @b0o31:0o2241..0o2250 + FASTCHNG shim @0o3677,0o3700..0o3704
/// (THROTTLE_CONTROL_ROUTINES.agc, COMANCHE-ABSENT): `TC FASTCHNG` parks
/// Q := 0o2242.  FASTCHNG = CA EBANK3 / XCH EBANK / DXCH pair(1,2) /
/// TS PHSNAME3 @0o1442 / LXCH EBANK / TC A.  Cell 0o3 is the EBANK
/// side-port: writes set ebank := (v & 0o700) >> 8 (writes themselves read back
/// 0 — sw-41 opaque-port rule), and the (idx>>8)==3 era block 0o1400..0o1777
/// re-banks with it.  XCH sets ebank := (e3 & 0o700) >> 8 = 3, TS PHSNAME3
/// therefore lands in hidden ram bank 5 (mid-run pin only); LXCH restores
/// ebank := (eb0 & 0o700) >> 8 (vectors pin eb0 = 0).  TC A dispatches the A
/// register (the parked return addr) as a word image at cell 0: bounce
/// parks Q := 1 and lands DOPIF+1.  Head: EXT DCA FCODD (12-bit pair
/// 0o1465/0o1466) / TS FCOLD @0o1620 / DXCH PIF pair (0o1612, 0o1613) /
/// EXT DCS FP (L := !C(0o1470) RAW, A := !C(0o1467)) / DAS PIF; lands the
/// DOIT head 0o2251 (shipped sweep68, NOT entered).  Era operand cells are
/// the 0o16xx alias the engine addresses (ram bank 0, ebank 0).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn dopif(eb0: u16, e3: u16, l0: u16, fcodd_hi: u16, fcodd_lo: u16,
             pif_hi: u16, pif_lo: u16, dcs_a: u16, dcs_l: u16) -> DopifOut {
    // FASTCHNG CA EBANK3: A := rd15(C(3)) image / XCH: C(3) side-port :=
    // oc(image(e3)) -> ebankX = (e3 >> 8) & 7 (vectors pin e3 = 0o1400 -> 5)
    let a2 = rd15(eb0);
    // DXCH word 0o52002 pair (1,2): L <-> Q, then A <-> C(1):
    let q1 = wr15(rd15(l0)); // Q := oc(L image) (hidden by bounce)
    let _ = q1;
    let lcell1 = wr15(a2);   // L cell := oc(old A image)
    let eb1 = rd15(e3);      // LXCH reads C(3) back through the side-port: 0
    let _ = eb1;             // L := eb1 image here — dead, DCA overwrites L
    let phs: u16 = 0o2242;   // TS store value (hidden ram bank ebankX: mid pin)
    let eb2 = wr15(rd15(lcell1)); // final C(3) := oc(L image); ebankB := 0
    // TC A bounce: Q := 1, Z := 0o2242
    // EXT DCA FCODD (k = 0o1466-1): A := read_s16(0o1465), L := oc(read 1466)
    let mut a = rd15(fcodd_hi);
    let mut l = wr15(rd15(fcodd_lo));
    // TS FCOLD (0o1620): clamp can't arm on the DCA se-image
    assert!(!matches!(a & 0xC000, 0x8000 | 0x4000), "DOPIF TS FCOLD clamp armed by seed");
    let fcold = wr15(a);
    // DXCH PIF pair (0o1612, 0o1613)
    let (a3, l3, p12, p13) = dxch_pair(a, rd15(l), pif_hi, pif_lo);
    a = a3; l = l3;
    // EXT DCS FP: L := !(read_s16(0o1470)) RAW, A := !(read_s16(0o1467))
    l = !rd15(dcs_l) & 0xFFFF;
    a = !rd15(dcs_a) & 0xFFFF;
    // DAS re-reads the PIF pair AFTER the DXCH stores (p12, p13)
    let (tok, _, wu, wl) = das_pair(a, rd15(l), p12, p13);
    DopifOut { a: tok, l: 0, q: 0o000001, eb: eb2, phs, fcold,
               pif_hi: wu, pif_lo: wl, z: 0o2251, steps: 15 }
}


// --- sw-90 batch 59 (sw90_differential.rs) ----------------------------------
//
// ragc write_s16 non-A/Q store is a raw & 0o77777 mask with NO overflow
// correction (sw-87 "era store = reg & 0o77777 no oc"); every store below
// that targets a cell or REG_L mirrors exactly that, not `wr15` (oc).

/// Engine `das` (arith.rs:135) verbatim.  a16/l16 are the raw 16-bit A/L
/// register images as read_s16 returns them (L is already 15-bit, A may be a
/// se image); w1/w2 are the RAW pair cells (engine reads them through
/// read_s16 = rd15).  Returns (A_out, L_out, cell(k-1), cell(k)) with the two
/// stores masked exactly like write_s16: upper RAW (no oc), lower after
/// overflow_correction then masked.
fn das90(a16: u16, l16: u16, w1: u16, w2: u16) -> (u16, u16, u16, u16) {
    let mut ru = s16a(a16, rd15(w1));
    let mut rl = s16a(rd15(l16), rd15(w2));
    match rl & 0o140000 {
        0o040000 => { ru = s16a(ru, 0o000001); rl = wr15(rl); }
        0o100000 => { ru = s16a(ru, 0o177776); rl = wr15(rl); }
        _ => {}
    }
    let a_out = match ru & 0o140000 {
        0o040000 => 0o000001,
        0o100000 => 0o177776,
        _ => 0o000000,
    };
    (a_out, 0, wr15(ru), wr15(rl))
}

/// Result of [`driftsub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriftsubOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub buf1: u16,   // cell BUF+1 after QXCH
    pub mpac1: u16,  // cell MPAC+1 after LXCH
    pub das_lo: u16, // folded DAS lower cell after 2nd DAS
    pub das_hi: u16, // folded DAS upper cell after 2nd DAS
    pub das_k: u16,  // folded kaddr (0o21472 + BUF, 11-bit field)
    pub z: u16,
    pub steps: u8,
}

/// `DRIFTSUB` @fb 0o6:0o3462..0o3501, fall 0o3502 (IMU_COMPENSATION_PACKAGE
/// .agc, COMANCHE SHARED VERBATIM).  Machine-word truth (probe-decoded):
/// EXT / QXCH BUF+1(0o131) / EXT / MP 1/PIPADT(0o1074) / LXCH MPAC+1(0o155) /
/// EXT / MP BIT4(0o4750 pool-ROM, C=0o10) / INDEX BUF(0o130) /
/// DAS fold(0o21472+BUF) pair (k-1,k) / CA 0o155 / EXT / MP BIT4 /
/// TS L(cell 1) / CA ZERO(0o4755 pool-ROM, C=0) / INDEX BUF / DAS.
/// Straight-line 16 dispatches.  QXCH writes REG_Q RAW (read_s16 = se image),
/// LXCH/TS stores are raw masks, DAS upper store skips oc.  No TS clamp arm
/// reachable: every A entering TS-L is an MP se image (bit15==bit14).
pub fn driftsub(a0: u16, q0: u16, buf: u16, buf1: u16, pipadt: u16,
                mpac1: u16, bit4: u16, zero_cell: u16,
                das_lo: u16, das_hi: u16) -> DriftsubOut {
    // w1 QXCH BUF+1: cell := Q & 0o77777 ; Q := se(C(BUF+1)) raw16.
    let buf1w = wr15(q0);
    let q = rd15(buf1);
    // w3 MP 1/PIPADT (dp := oc(A) x C).
    let (mut a, mut l) = mp89(a0, pipadt & 0x7FFF);
    // w4 LXCH MPAC+1: cell := write_s16 = oc(se(L)) & 0o77777 (se re-signs
    // the dp lower before oc sees it); L := C155 raw.
    let mpac1w = wr15(rd15(l));
    l = mpac1;
    // w6 MP BIT4.
    let (a1, l1) = mp89(a, bit4 & 0x7FFF);
    a = a1; l = l1;
    // w7 INDEX BUF / w8 DAS pair (k-1,k), k = (0o21472 + BUF) & 0o1777.
    let dk = s15f(0o21472, buf) & 0o1777;
    let (a1, l1, lo1, hi1) = das90(a, l, das_lo, das_hi);
    a = a1; l = l1;
    // w9 CA 0o155 (live post-LXCH value).
    a = rd15(mpac1w);
    // w11 MP BIT4.
    let (a1, l1) = mp89(a, bit4 & 0x7FFF);
    a = a1; l = l1;
    // w12 TS L: L := write_s16 store = oc(A) & 0o77777.
    l = wr15(a);
    // w13 CA ZERO pool.
    a = rd15(zero_cell);
    // w14 INDEX BUF / w15 DAS same pair, live post-first values.
    let (a1, l2, lo2, hi2) = das90(a, l, lo1, hi1);
    DriftsubOut { a: a1, l: l2, q, buf1: buf1w, mpac1: mpac1w,
                  das_lo: hi2, das_hi: lo2, das_k: dk, z: 0o3502, steps: 16 }
}

/// Result of [`dvbycosm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DvbycosmOut {
    pub a: u16,
    pub l: u16,
    pub addrwd: u16, // cell 0o116 after TS
    pub ca_k: u16,   // folded CA kaddr (first INDEX leg)
    pub z: u16,
    pub steps: u8,
}

/// `DVBYCOSM` @fb 0o30:0o3571..0o3607, fall 0o3610
/// (FINDCDUW_-_GUIDAP_INTERFACE.agc, COMANCHE-ABSENT).  Machine-word truth:
/// AD 0o120 / TS ADDRWD(0o116) / INDEX 0o116 / CA fold(0o30000+idx) / EXT /
/// BZMF 0o3600 / CS A(0o40000 = cell 0) / AD TEM5(0o145) / EXT / BZMF 0o3610
/// / EXT / INDEX 0o116 (ec survives INDEX) / DCA fold(0o30001+idx) pair
/// (k-1,k) / EXT / DV TEM5 (armed cls1 = DV per engine disasm, not BZF).
/// The head TS clamp CAN arm (AD produces raw16): eats the first INDEX so the
/// CA runs PLAIN k=0 (self-load of the clamped A).  BZMF jump operand is the
/// full 12-bit field; taken iff NOT 0 < raw A < 0x8000.
pub fn dvbycosm(a0: u16, l0: u16, c120: u16, ca_cellv: u16, l1_cellv: u16,
                tem5: u16) -> DvbycosmOut {
    // w0 AD 0o120: A := (A + se(C)) end-around, raw16.
    let mut res: u32 = a0 as u32 + rd15(c120) as u32;
    if res & 0xFFFF0000 != 0 { res += 1; }
    let a = (res & 0xFFFF) as u16;
    // w1 TS 0o116: cell := A & 0o77777 (pre-clamp value stored).
    let aw = wr15(a);
    let clamp = match a & 0xC000 {
        0x8000 => Some(0xFFFEu16),
        0x4000 => Some(0o000001),
        _ => None,
    };
    let ca_k = if clamp.is_some() { 0 } else { s15f(0o30000, aw) & 0o7777 };
    let (mut a, mut steps) = match clamp {
        Some(c) => (c, 3), // w0, w1 + w3 CA(0) self-load (w2 eaten)
        None => (rd15(ca_cellv), 4),
    };
    // w4 EXT / w5 BZMF 0o3600.
    steps += 2;
    if !(a > 0x0000 && a < 0x8000) {
        return DvbycosmOut { a, l: l0, addrwd: aw, ca_k, z: 0o3600, steps };
    }
    // w6 CS A(0): A := !A & 0xFFFF / w7 AD TEM5.
    a = !a & 0xFFFF;
    let mut res = a as u32 + rd15(tem5) as u32;
    if res & 0xFFFF0000 != 0 { res += 1; }
    a = (res & 0xFFFF) as u16;
    // w8 EXT / w9 BZMF 0o3610.
    steps += 4;
    if !(a > 0x0000 && a < 0x8000) {
        return DvbycosmOut { a, l: l0, addrwd: aw, ca_k, z: 0o3610, steps };
    }
    // w10 EXT / w11 INDEX 0o116 / w12 DCA pair (k-1,k), k = fold&0o7777:
    // A := se(C(k-1)) = same cell as ca_k; L := C(k) & 0o77777.
    a = rd15(ca_cellv);
    let l = l1_cellv & 0o77777;
    steps += 3;
    // w13 EXT / w14 DV TEM5: dividend dp(A,L) read_s15, divisor C(0o145).
    let (a2, l2) = dv89(overflow_correction(a) & 0x7FFF,
                        overflow_correction(l) & 0x7FFF, tem5 & 0x7FFF);
    DvbycosmOut { a: a2, l: l2, addrwd: aw, ca_k, z: 0o3610, steps: steps + 2 }
}

/// Result of [`looprate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LooprateOut {
    pub a: u16,
    pub l: u16,
    pub ts_k: u16,     // folded TS kaddr (era cell)
    pub ts_store: u16, // value written at ts_k
    pub z: u16,
    pub steps: u8,
}

/// `LOOPRATE` @fb 0o16:0o3674..0o3705, fall 0o3706 (KALMAN_FILTER.agc,
/// COMANCHE-ABSENT).  Machine-word truth (probe-decoded): EXT /
/// INDEX DTIME6(0o1743) / MP fold(0o71521+idx, armed cls7 = MP, NOT MASK)
/// k=0o1521+idx / CA L(0o30001 -> cell 1) / INDEX 0o1743 /
/// TS fold(0o55736+idx) k=0o1736+idx / EXT / MP BIT10(0o4742 pool-ROM C=0o1000)
/// / EXT / BZMF 0o3736.  10 dispatches on every leg.  TS clamp unarmable
/// (CA L loads the 15-bit L).  DTIME6 / MP-k / TS cells are 0o1400-block era
/// cells; ebank stays 0, so harness writes/reads at the era addresses are
/// symmetric.
pub fn looprate(a0: u16, l0: u16, dt6: u16, mp_k: u16,
                bit10: u16) -> LooprateOut {
    // w0 EXT / w1 INDEX (ec survives) / w2 MP folded: dp := oc(A) x C(k).
    let (mut a, mut l) = mp89(a0, mp_k & 0x7FFF);
    // w3 CA L: A := se(L) raw16.
    a = rd15(l);
    // w4 INDEX / w5 TS: cell := A & 0o77777 (unarmable clamp, see doc).
    let ts_k = s15f(0o55736, dt6) & 0o1777;
    let ts_store = wr15(a);
    // w6 EXT / w7 MP BIT10.
    let (a2, l2) = mp89(a, bit10 & 0x7FFF);
    // w8 EXT / w9 BZMF 0o3736.
    let z = if !(a2 > 0x0000 && a2 < 0x8000) { 0o3736 } else { 0o3706 };
    let _ = l0;
    LooprateOut { a: a2, l: l2, ts_k, ts_store, z, steps: 10 }
}

/// Result of [`gcompsub`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcompsubOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub mpac: u16,    // C(0o154) after XCH store
    pub vbuf_hi: u16, // C(0o122) after DXCH+DAS
    pub vbuf_lo: u16, // C(0o123) after DXCH+DAS
    pub gc_hi: u16,   // folded DAS pair cell k-1 (0o1471+BUF)
    pub gc_lo: u16,   // folded DAS pair cell k   (0o1472+BUF)
    pub das_k: u16,
    pub z: u16,
    pub steps: u8,
}

/// `GCOMPSUB` @fb 0o6:0o3433..0o3461 (GYRO_COMP_ROUTINES? no -- bank 6
/// gyro-comp section, COMANCHE-ABSENT).  Machine-word truth: XCH MPAC(0o154)
/// / EXT / MP MPAC / DXCH VBUF(pair 0o122,0o123) / CA MPAC+1(0o155) / EXT /
/// MP MPAC / TS L / CAF ZERO(0o4755 pool-ROM) / DAS VBUF pair / CA VBUF /
/// EXT / MP BIT9(0o4743 pool-ROM) / INDEX BUF(0o130) /
/// DAS fold(0o21472+BUF) pair (k-1,k) / CA VBUF+1 / EXT / MP BIT9 / TS L /
/// CAF ZERO / INDEX BUF / DAS / TC Q(0o00002).  Straight-line 23 dispatches;
/// terminal naive `TC 2` leaves Z=0o0002, Q parked 0o3462.  TS clamp
/// unarmable (every TS-fed A is an MP se-image or CAF-ZERO).
pub fn gcompsub(a0: u16, l0: u16, mpac: u16, mpac1: u16, vbuf_hi: u16,
                vbuf_lo: u16, buf: u16, zero: u16, bit9: u16,
                gc_hi: u16, gc_lo: u16) -> GcompsubOut {
    // w0 XCH MPAC: A := se(C(0o154)); cell := oc(A_old).
    let mut l = l0;
    let mut a = rd15(mpac);
    let mpacw = wr15(a0);
    // w1 EXT / w2 MP MPAC (live post-XCH cell = mpacw).
    let (a1, l1) = mp89(a, mpacw & 0x7FFF);
    a = a1; l = l1;
    // w3 DXCH VBUF: A <-> C(0o122), L <-> C(0o123); cell stores are RAW
    // oc(A)/oc(L) 16-bit (sw-84 write_s16), register loads are se-images.
    let a_new = rd15(vbuf_hi);
    let vbh = a & 0xFFFF;
    let vbl = l & 0xFFFF;
    a = a_new;
    l = rd15(vbuf_lo);
    // w4 CA MPAC+1 / w5 EXT / w6 MP MPAC (live C154 = mpacw).
    a = rd15(mpac1);
    let (a1, l1) = mp89(a, mpacw & 0x7FFF);
    a = a1; l = l1;
    // w7 TS L / w8 CAF ZERO / w9 DAS VBUF pair.
    l = wr15(a);
    a = rd15(zero);
    let (a1, l1, vbh2, vbl2) = das90(a, l, vbh, vbl);
    a = a1; l = l1;
    // w10 CA VBUF (hi cell post-DAS) / w11 EXT / w12 MP BIT9.
    a = rd15(vbh2);
    let (a1, l1) = mp89(a, bit9 & 0x7FFF);
    a = a1; l = l1;
    // w13 INDEX BUF / w14 DAS folded GCOMP pair (k-1,k).
    let dk = s15f(0o21472, buf) & 0o1777;
    let (a1, l1, gh1, gl1) = das90(a, l, gc_hi, gc_lo);
    a = a1; l = l1;
    // w15 CA VBUF+1 (lo cell post-DAS) / w16 EXT / w17 MP BIT9.
    a = rd15(vbl2);
    let (a1, l1) = mp89(a, bit9 & 0x7FFF);
    a = a1; l = l1;
    // w18 TS L / w19 CAF ZERO / w20 INDEX BUF / w21 DAS pair (live).
    l = wr15(a);
    a = rd15(zero);
    let (a1, l1, gh2, gl2) = das90(a, l, gh1, gl1);
    // w22 TC Q (word 0o00002): Z := data bits, Q parked own+1.
    GcompsubOut { a: a1, l: l1, q: 0o3462, mpac: mpacw, vbuf_hi: vbh2,
                  vbuf_lo: vbl2, gc_hi: gh2, gc_lo: gl2, das_k: dk,
                  z: 0o0002, steps: 23 }
}

/// Result of [`arcomp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArcompOut {
    pub a: u16,
    pub l: u16,
    pub rupt: u16,    // C(0o70) final (w17 XCH store)
    pub altrate: u16, // C(0o1711) TS store
    pub z: u16,
    pub steps: u8,
}

/// `ARCOMP` @fb 0o21:0o2167..0o2216, fall 0o2217 (COMANCHE-ABSENT).
/// Machine-word truth: 3x (CA RUNIT+i / EXT / MP VVECT+i) accumulating into
/// RUPTREG1(0o70) via XCH/ADS/ADS / CA ARCONV(0o2000 windowed-ROM fb 0o21) /
/// EXT / MP RUPTREG1 / DDOUBL(0o20001) x2 (16.16 shift left) /
/// XCH RUPTREG1 / CA DALTRATE(0o1716) / EXT / MP DT(0o1715) /
/// AD RUPTREG1 / TS ALTRATE(0o1711) / CS ALTRATE.  Straight line, 24
/// dispatches; TS clamp on the AD raw result would eat the terminal CS
/// inside its own step (vectors keep A out of the clamp bands).
pub fn arcomp(r0: u16, r1: u16, r2: u16, v0: u16, v1: u16, v2: u16,
              rupt0: u16, arconv: u16, daltrate: u16, dtv: u16) -> ArcompOut {
    // w0 CA RUNIT / w1 EXT / w2 MP VVECT.
    let (mut a, mut l) = mp89(rd15(r0), v0 & 0x7FFF);
    // w3 XCH RUPTREG1: A := se(C); cell := oc(A_old).
    let mut c70 = wr15(a);
    a = rd15(rupt0);
    // w4 CA RUNIT+1 / w5 EXT / w6 MP VVECT+1 / w7 ADS RUPTREG1.
    a = rd15(r1);
    let (a1, l1) = mp89(a, v1 & 0x7FFF);
    a = a1; l = l1;
    let (a1, c70n) = ads_cell(a, c70);
    a = a1; c70 = c70n;
    // w8 CA RUNIT+2 / w9 EXT / w10 MP VVECT+2 / w11 ADS.
    a = rd15(r2);
    let (a1, l1) = mp89(a, v2 & 0x7FFF);
    a = a1; l = l1;
    let (a1, c70n) = ads_cell(a, c70);
    a = a1; c70 = c70n;
    // w12 CA ARCONV / w13 EXT / w14 MP RUPTREG1.
    a = rd15(arconv);
    let (a1, l1) = mp89(a, c70 & 0x7FFF);
    a = a1; l = l1;
    // w15/w16 DDOUBL x2: plain-decoded 0o20001 = DAS k=0o01 = the register
    // pair (A,L) itself (das90 cell-math, inline; its (out0,out1) slots are
    // the overflow TOKEN + 0, not the new regs).  15-bit end-around.
    for _ in 0..2 {
        let mut ru = s16a(a, rd15(a));
        let mut rl = s16a(l, rd15(l));
        match rl & 0o140000 {
            0o040000 => { ru = s16a(ru, 0o000001); rl = wr15(rl); }
            0o100000 => { ru = s16a(ru, 0o177776); rl = wr15(rl); }
            _ => {}
        }
        // No pair-overflow token leg (A stays oc(ru) raw; clamp band avoid).
        a = ru & 0xFFFF;
        l = rl & 0xFFFF;
    }
    // w17 XCH RUPTREG1: A := se(C(0o70)); cell := oc(A_old).
    let pre = c70;
    c70 = wr15(a);
    a = rd15(pre);
    // w18 CA DALTRATE / w19 EXT / w20 MP DT / w21 AD RUPTREG1.
    a = rd15(daltrate);
    let (a1, l1) = mp89(a, dtv & 0x7FFF);
    a = a1; l = l1;
    a = s16a(a, rd15(c70));
    // w22 TS ALTRATE (store = wr15(A); clamp leg documented unasserted)
    // / w23 CS ALTRATE: A := !se(C(0o1711)).
    let al = wr15(a);
    a = cs_cell(al);
    ArcompOut { a, l, rupt: c70, altrate: al, z: 0o2217, steps: 24 }
}

/// Result of [`rateloop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateloopOut {
    pub a: u16,
    pub q: u16,
    pub t6: u16,   // C(0o1743) DAPTEMP6 TS store (always 4)
    pub tjv: u16,  // C(0o1526) after optional mid ADS
    pub z: u16,    // landing Z cell (0o3674 fall or 0o3713 BZMF pin)
    pub steps: u8,
}

/// `RATELOOP` @fb 0o16:0o3645..0o3673 (KALMAN_FILTER.agc, COMANCHE-ABSENT).
/// Machine-word truth: CA TWO(0o4752 pool-ROM) / TS DAPTEMP6(0o1743) /
/// DOUBLE(=AD A, word 0o60000) / TS Q(0o54002) / INDEX DAPTEMP6 /
/// CCS TJP word 0o11524 FOLDED to cell 0o1524+2 = 0o1526 (TJV) /
/// TCF +2(lands 0o3655, UNCONDITIONAL) / TCF LOOPRATE(lands 0o3674) /
/// AD -100MST6(0o3735 windowed-ROM) / EXT / BZMF 0o3713(SMALLTJU pin) /
/// INDEX / CCS 0o1526 / CA -100MST6 / TCF +2(lands 0o3665) /
/// CS -100MST6 / INDEX / ADS 0o1526 / INDEX / CCS 0o1526 (post-ADS!) /
/// CS -100MS(0o3621) / TCF +2(lands 0o3674) / CA -100MS.
/// All legs terminate at Z=0o3674 (LOOPRATE head, entered NOT) or the
/// BZMF raw land 0o3713.  CCS arm skips eat the skipped words' steps (sw-82).
pub fn rateloop(two: u16, tjv0: u16, mst6: u16, ms100: u16) -> RateloopOut {
    // w0 CA TWO / w1 TS DAPTEMP6 / w2 AD A (DOUBLE) / w3 TS Q.
    let mut a = rd15(two);
    let t6 = wr15(a);
    a = s16a(a, a);
    let q = wr15(a);
    let mut steps: u8 = 4; // 0o3645..0o3650
    // w4 INDEX / w5 CCS TJV folded (k = 0o1524 + C(0o1743) = 0o1526).
    steps += 2;
    let (a1, sk) = ccs_cell(tjv0);
    a = a1;
    // arm landing after CCS: word 0o3653 + sk.  sk0 -> TCF +2 runs and
    // lands 0o3655 (own step); sk1 -> TCF LOOPRATE lands 0o3674 (end leg);
    // sk2 -> AD at 0o3655; sk3 -> EXTEND at 0o3656 (AD skipped too).
    if sk == 1 {
        steps += 1; // TCF LOOPRATE
        return RateloopOut { a, q, t6, tjv: tjv0, z: 0o3674, steps };
    }
    if sk == 0 { steps += 1; } // TCF +2 ran (its own step), lands 0o3655
    // AD -100MST6 (the -0 arm skipped past it: a stays 0).
    if sk != 3 {
        a = s16a(a, rd15(mst6));
        steps += 1;
    }
    // EXTEND / BZMF 0o3713.
    steps += 2;
    if bzmf_raw(a) {
        return RateloopOut { a, q, t6, tjv: tjv0, z: 0o3713, steps };
    }
    // INDEX / CCS TJV (second time, seed cell unchanged yet).
    steps += 2;
    let (a1, sk2) = ccs_cell(tjv0);
    a = a1;
    match sk2 {
        0 => { steps += 1; a = rd15(mst6); }        // CA -100MST6
        1 => {}                                      // CA skipped, TCF lands 0o3665
        2 => { a = cs_cell(mst6); steps += 1; }      // CS -100MST6 leg
        _ => {}                                      // -0: land on INDEX 0o3665
    }
    if sk2 <= 1 { steps += 1; } // TCF +2 ran (sk0/sk1), lands 0o3665
    // INDEX / ADS TJV / INDEX / CCS TJV (post-ADS cell!).
    steps += 2;
    let (a1, tjv) = ads_cell(a, tjv0);
    a = a1;
    steps += 2;
    let (a1, sk3) = ccs_cell(tjv);
    a = a1;
    match sk3 {
        0 => { steps += 1; a = cs_cell(ms100); steps += 1; } // CS + TCF land
        1 => { steps += 1; }                                 // CS skipped, TCF
        2 => { steps += 1; a = rd15(ms100); }                // CA -100MS last word
        _ => {}                                              // -0: land 0o3674
    }
    // Legs end: sk0/1 by TCF +2 raw-landing 0o3674 (counted), sk2 by the
    // CA fall (its word counted above), -0 by the skip-3 land.
    RateloopOut { a, q, t6, tjv, z: 0o3674, steps }
}

/// Result of [`incr_dcdu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncrDcduOut {
    pub a: u16,
    pub l: u16,
    pub spndx: u16,    // C(0o1261) TS store (INDEX fold input)
    pub k_b: u16,      // folded CA/... kaddr of BCDU side (12-bit field)
    pub k_m: u16,      // folded MSU kaddr
    pub k_d: u16,      // folded TS DELDCDU kaddr (11-bit RAM mask)
    pub dcdel: u16,    // C(k_d) store
    pub z: u16,
    pub steps: u8,
}

/// `INCRDCDU` @fb 0o22:0o3035..0o3055, land 0o3056 (KALCMANU_STEERING.agc
/// area, COMANCHE-ABSENT).  Machine-word truth: TS SPNDX(0o1261) /
/// INDEX SPNDX / CA BCDU fold / EXT / INDEX SPNDX (latched, ec survives) /
/// MSU NCDU fold / EXT / SETLOC word 0o73121 = MP 0o3121 (DT/TAU
/// windowed-ROM! sw-90 wrong-mnemonic class) / BANK word 0o13051 = plain
/// TCF raw-land 0o3051 / INDEX / TS DELDCDU fold(0o1637+idx, 11-bit) /
/// INDEX / CA NCDU fold / INDEX (terminal, fold pending).  CCS A (word
/// 0o10000, register arm) sits between MP and the TCF: positive runs AD ONE
/// (pool 0o4753); zero skips it (TCF still runs); neg lands on the COM word
/// 0o40000 = CS A; -0 lands directly on INDEX 0o3051.  Terminal INDEX ends
/// the root with Z = 0o3056 (window-edge land, not entered).
pub fn incr_dcdu(a0: u16, bcdu: u16, ncdu: u16, dtt: u16,
                 one: u16) -> IncrDcduOut {
    // w0 TS SPNDX: cell := wr15(A) (clamp bands avoided; raw A seed).
    let idx = wr15(a0);
    // w1 INDEX / w2 CA BCDU (fold full 12-bit field).
    let k_b = s15f(0o31675, idx) & 0o7777;
    let mut a = rd15(bcdu);
    // w3 EXT / w4 latched INDEX / w5 MSU NCDU: A := A - read_s15(k).
    let k_m = s15f(0o21702, idx) & 0o7777;
    a = s16a(a, !rd15(ncdu) & 0xFFFF);
    if a == 0xFFFF { a = 0; } // engine MSU normalizes -0 to +0 (probe)
    // w6 EXT / w7 MP DT/TAU (0o3121 windowed-ROM operand, engine-read).
    let (a1, mut l) = mp89(a, dtt & 0x7FFF);
    // Engine normalizes a zero MSU −0 to +0 before the MP (probe-verified).
    a = a1;
    // w8 CCS A (raw register arm) + ragc arm table.
    let (a1, sk) = ccs4(a);
    a = a1;
    let mut steps: u8 = 9; // words 0o3035..0o3045
    match sk {
        0 => { a = s16a(a, rd15(one)); steps += 1; } // pos: AD ONE runs
        1 => {} // zero arm: AD skipped, latched TCF still runs (ragc)
        2 => { a = !a & 0xFFFF; steps += 1; } // COM CS A@0o3050: A := !A
        _ => {}                                       // -0: AD+TCF eaten
    }
    // w10 TCF 0o13051: raw-land 0o3051.  Runs on pos/zero arms; the neg
    // 2-skip lands past it on COM; the -0 arm eats it.
    if sk <= 1 { steps += 1; }
    // w11 INDEX / w12 TS DELDCDU / w13 INDEX / w14 CA NCDU / w15 INDEX.
    // The -0 arm ate the latched TCF too, so it lands ON INDEX 0o3055
    // un-dispatched (15 steps, Z = 0o3055); the other arms run 0o3055.
    let k_d = s15f(0o55637, idx) & 0o1777;
    let dcdel = wr15(a);
    steps += 3; // INDEX 0o3051 / TS DELDCDU / INDEX 0o3053
    a = rd15(ncdu);
    steps += 1; // CA NCDU 0o3054
    if sk != 3 { steps += 1; } // terminal INDEX 0o3055 (pos/neg/zero arms)
    IncrDcduOut { a, l, spndx: idx, k_b, k_m, k_d, dcdel,
                  z: if sk == 3 { 0o3055 } else { 0o3056 }, steps }
}

// --- sw-93 batch 62 (PEGI/CDUWXFR tier) ------------------------------------

/// Output of [`pegi`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PegiOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub cduxd: u16,    // C(0o1634) after TS CDUXD
    pub dxerr: u16,    // C(0o1446) = C(0o1447) = C(0o1464) ZERO-train store
    pub absotp: u16,   // C(0o1736) TS ABSEDOTP pre-clamp store
    pub rcsflags: u16, // C(0o1262) final (fire ADS set / LAST TS clear)
    pub z: u16,
    pub steps: u8,
}

/// `PEGI` @fb 0o16:0o3304..0o3340, terminal `TC 0o2310` (OVERSUB raw land,
/// Q parked 0o3341), P-AXIS_RCS_AUTOPILOT.agc, COMANCHE-ABSENT.
/// Machine-word truth (engine-probe decoded, sw-92 table):
/// CA CDUX(special 0o32) / TS CDUXD(0o1634) / CA ZERO(0o4755 pool) /
/// TS DXERROR(0o1446) / TS DXERROR+1(0o1447) / TS PERROR(0o1464) /
/// CCS EDOTP(0o1427): pos runs TC@3313 (Q 3314), zero runs TC@3314 (Q 3315),
/// neg runs TC@3315 (Q 3316), -0 lands direct on TS ABSEDOTP(0o1736) --
/// all four arms converge there / AD TARGETDB(0o1476) / EXT / BZMF 0o3331 /
/// CA TCP(0o1445) / EXT / BZMF 0o3331 / CS RCSFLAGS / MASK PBIT(0o4742) /
/// ADS RCSFLAGS / TCF 0o3334 || LAST(0o3331): CS PBIT / MASK RCSFLAGS
/// (0o1262 full-12) / TS RCSFLAGS / join: CS EDOTP / EXT / MP 1-ANETP
/// (era 0o1550) / DAS word 0o20001 k=1 = the (A,L) register pair:
/// ru = A+A end-around, rl = L+L with the 0o040000/0o100000 carry fix;
/// FINAL A := ru RAW (the overflow-token write_s16 into k=0 = REG_A is
/// overwritten by the res_upper store), L := wr15(rl) / TC 0o2310.
/// TS clamp arms: TS@3305/07/10/11 are structurally UNARMABLE (CA-fed
/// se-images keep bit15==bit14); TS@3316 arms whenever the CCS result hits
/// the 0o4000/0o177776 raw bands and then eats AD TARGETDB, landing the
/// root directly on the EXTEND word (probe: EDOTP 0o60000 leg).
#[must_use]
pub fn pegi(cdux32: u16, zero_pool: u16, edotp: u16, tdb: u16,
            tcp: u16, rcsf: u16, pbit: u16, anetp: u16) -> PegiOut {
    let mut steps: u8 = 2; // CA CDUX @0o3304 + TS CDUXD @0o3305
    let a = ca_cell(cdux32);
    let cduxd = wr15(a);
    let zero_v = ca_cell(zero_pool);
    steps += 1; // CA ZERO @0o3306
    let dxerr = wr15(zero_v);
    steps += 3; // TS DXERROR / +1 / PERROR (0o3307, 0o3310, 0o3311)
    let mut a = zero_v;
    // CCS EDOTP @0o3312; all arms converge on TS ABSEDOTP @0o3316.
    let (av, arm) = ccs_cell(edotp);
    a = av;
    steps += 1;
    if arm <= 2 {
        steps += 1; // the arm's TC 0o3316 word dispatches (own+1 parks Q)
    }
    // TS ABSEDOTP @0o3316 (armed clamp eats AD TARGETDB).
    let (av, absotp, clmp) = ts_cell(a);
    a = av;
    steps += 1;
    if !clmp {
        a = ad_cell(a, tdb);
        steps += 1;
    }
    // EXTEND @0o3320 + BZMF @0o3321.
    steps += 2;
    let mut rcs = rcsf;
    if !bzmf_raw(a) {
        // CA TCP / EXTEND / BZMF @0o3322..0o3324.
        a = ca_cell(tcp);
        steps += 3;
        if !bzmf_raw(a) {
            // FIRE: CS RCSFLAGS / MASK PBIT / ADS RCSFLAGS / TCF 0o3334.
            a = cs_cell(rcs);
            a = mask15e(a, pbit);
            let (av, st) = ads_cell(a, rcs);
            a = av;
            rcs = st;
            steps += 4;
            return peg_tail(cduxd, dxerr, absotp, edotp, rcs, anetp,
                            steps);
        }
    }
    // LAST @0o3331: CS PBIT / MASK RCSFLAGS(0o1262) / TS RCSFLAGS, join.
    a = cs_cell(pbit);
    a = mask15e(a, rcs);
    let (av, st, _) = ts_cell(a);
    a = av;
    rcs = st;
    steps += 3;
    peg_tail(cduxd, dxerr, absotp, edotp, rcs, anetp, steps)
}

fn peg_tail(cduxd: u16, dxerr: u16, absotp: u16, edotp: u16,
            rcs: u16, anetp: u16, mut steps: u8) -> PegiOut {
    // CS EDOTP @0o3334 / EXTEND / MP 1-ANETP / DAS (A,L) / TC 0o2310.
    let a = cs_cell(edotp);
    let (mut a, mut l) = mp89(a, anetp & 0x7FFF);
    steps += 3; // CS + EXTEND + MP
    let mut ru = s16a(a, a);
    let mut rl = s16a(rd15(l), rd15(l));
    match rl & 0o140000 {
        0o040000 => { ru = s16a(ru, 1); rl = wr15(rl); }
        0o100000 => { ru = s16a(ru, 0o177776); rl = wr15(rl); }
        _ => {}
    }
    a = ru;
    l = wr15(rl);
    steps += 2; // DAS + terminal TC
    PegiOut { a, l, q: 0o3341, cduxd, dxerr, absotp, rcsflags: rcs,
              z: 0o2310, steps }
}

/// Result of [`algorthm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlgorthmOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub k2l: u16,    // C(0o1736) after the DXCH pair swap
    pub k2u: u16,    // C(0o1737) after DXCH + ADS
    pub a2l: u16,    // C(0o1745) after the XCH
    pub a2u: u16,    // C(0o1746) after XCH (straight) or DXCH (take)
    pub steps: u8,
}

/// `ALGORTHM` prefix @fb 0o21:0o3142..0o3176 + HUGEQUOT island
/// 0o3177..0o3201, landing pin 0o3202 (HAVEQUOT, already ported),
/// TRIM_GIMBAL_ALGORITHM.agc, COMANCHE-ABSENT.  Straight path is 29 words
/// ending `TCF 0o3202` (Q parked 0o3203); the BZMF-taken path runs the
/// island (CA POSMAX pool / TS L-register cell 0o0001 / DXCH A2CNTRAL pair)
/// and FALLS into 0o3202 (22 words, Q still 0o3202's fetch, pinned as
/// Z=0o3202 only -- Q is untouched by the fall, keep z-pin as the sink).
/// Q: ragc TCF does NOT park Q (only dispatched TC words do) -- neither leg
/// runs a TC, so Q stays untouched (0 in the harness; the root's z-pin is
/// the sink).  Machine-word truth (engine-probe decoded through disasm.rs):
/// EXT / MP KCENTRAL(0o1740) / LXCH K2THETA(0o1736) / EXT / MP BIT5 pool
/// (0o4747 = 0o20) / DXCH (0o1736,0o1737) / EXT / MP BIT5 / ADS 0o1737 /
/// CS ACENTRAL(0o1743) / EXT / MP BIT14 pool (0o4736 = 0o20000) / EXT /
/// MP ACENTRAL / AD KCENTRAL / EXT / BZMF 0o3177 / EXT / DCS k=0001 ->
/// pair bias (0,1) = (A,L) complements / AD KCENTRAL / EXT / DV KCENTRAL /
/// XCH A2CNTRAL(0o1745) / CA L-register cell / LXCH k=2007 (cell 7 =
/// REG_ZERO: L := 0, store invisible) / EXT / DV KCENTRAL / XCH 0o1746 /
/// TCF 0o3202.
#[must_use]
pub fn algorthm(a_in: u16, l_in: u16, kc: u16, ac: u16, k2l0: u16,
                k2u0: u16, a2l0: u16, a2u0: u16, bit5: u16, bit14: u16,
                posmax: u16) -> AlgorthmOut {
    let mut a = a_in;
    let mut l = l_in;
    let (mut k2l, mut k2u) = (k2l0, k2u0);
    let (mut a2l, mut a2u) = (a2l0, a2u0);
    let mut steps: u8 = 2; // EXT @0o3142 + MP KCENTRAL @0o3143
    (a, l) = mp_pair(a, kc);
    // LXCH K2THETA @0o3144.  L-side cell store = oc(se(L)) = L RAW kept
    // (engine reads L through read_s16 se-image, oc round-trips it; wr15
    // would wrongly clamp the 0o40000-0o77777 band — kc-neg vector).
    let nl = rd15(k2l);
    k2l = l & 0o77777;
    l = nl;
    steps += 2; // LXCH + EXT
    (a, l) = mp_pair(a, bit5);
    steps += 1;
    // DXCH (0o1736, 0o1737) @0o3147 (L-side raw store, A-side oc+mask).
    let nl = rd15(k2u);
    let nk1 = rd15(k2l);
    k2u = l & 0o77777;
    k2l = wr15(a);
    l = nl;
    a = nk1;
    steps += 2; // DXCH + EXT
    (a, l) = mp_pair(a, bit5);
    steps += 1;
    // ADS 0o1737 @0o3152.
    (a, k2u) = ads_cell(a, k2u);
    steps += 1;
    a = cs_cell(ac);
    steps += 1;
    steps += 1; // EXT @0o3154
    (a, l) = mp_pair(a, bit14);
    steps += 2; // MP + EXT
    (a, l) = mp_pair(a, ac);
    steps += 1;
    a = ad_cell(a, kc);
    steps += 2; // AD + EXT
    steps += 1; // BZMF @0o3162 (taken costs its own dispatch)
    if bzmf_raw(a) {
        // HUGEQUOT island @0o3177..0o3201, then FALL into 0o3202.
        a = ca_cell(posmax);
        l = wr15(a); // TS k=4001 -> cell 0o0001 = L register (oc store)
        steps += 2;
        let nl = rd15(a2u);
        let nk1 = rd15(a2l);
        a2u = l & 0o77777;
        a2l = wr15(a);
        l = nl;
        a = nk1;
        steps += 1; // DXCH dispatch; landing 0o3202 is the next fetch
        return AlgorthmOut { a, l, q: 0, z: 0o3202, k2l, k2u, a2l, a2u,
                             steps };
    }
    steps += 1; // EXT @0o3163
    // DCS k=0001 @0o3164: pair bias (0,1) = (A,L), raw 16-bit complements.
    // L lands through the 15-bit RAM port (masked); A through the raw
    // 16-bit A-port (bit15 kept) — mem/ram.rs treats only REG_A/REG_Q raw.
    let nl = (!rd15(l)) & 0o77777;
    a = (!rd15(a)) & 0xFFFF;
    l = nl;
    steps += 1;
    a = ad_cell(a, kc);
    steps += 2; // AD + EXT
    (a, l) = dv_pair(a, l, kc);
    steps += 1;
    // XCH 0o1745 @0o3170.
    let nv = rd15(a2l);
    a2l = wr15(a);
    a = nv;
    steps += 1;
    // CA k=0001 @0o3171: read_s16 of the L register itself.
    a = if l & 0o40000 != 0 { l | 0x8000 } else { l & 0o77777 };
    steps += 1;
    // LXCH k=2007 @0o3172: cell 7 (REG_ZERO) -> L := 0, store invisible.
    l = 0;
    steps += 2; // LXCH + EXT
    (a, l) = dv_pair(a, l, kc);
    steps += 1;
    // XCH 0o1746 @0o3175.
    let nv = rd15(a2u);
    a2u = wr15(a);
    a = nv;
    steps += 2; // XCH + TCF 0o3202 (TCF does not park Q in ragc)
    AlgorthmOut { a, l, q: 0, z: 0o3202, k2l, k2u, a2l, a2u, steps }
}

/// sw-94 (batch 63): CDUWXFR — FINDCDUW-GUIDAP-interface CDU W/X delta
/// transfer (Luminary131 bank 30, COMANCHE-ABSENT).  Root = the `CA TWO`
/// entry word at 0o3431 through `TC INTPRET` at 0o3470 (raw land Z 0o6042,
/// Q parks 0o3471).  Three TEM2-indexed passes (TWO=2 -> 1 -> 0 via the
/// CCS-TEM2 self-decrement arm), each calling the ONESTO2S (0o3734) and
/// LIMITSUB (0o3720) islands; every island return is `TC 2` = the cell-2
/// dispatch bounce (2 steps, lands the caller-park address, Q := 3, sw-85).
/// Steps = dispatches + 1: the ragc MCT pump injects exactly one TIME-PINC
/// unprogrammed bubble step (observed mid LIMITSUB pass 3, engine-probe
/// sw94: deterministic for the cold-MCT profile of this root).
/// Restricted arms (asserted): CCS-OMEGAPD negative arm would land the AD
/// at 0o3446 and could drive a negative DV/LIMITSUB result whose CCS-A
/// skip lands inside the island (`TC 2` early return); vectors stay in the
/// zero/positive arms.  Cells 0o4xxx operands are pool ROM: the caller
/// passes engine `read()` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CduwxfrOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u32,
    pub tem2: u16,
    pub tem3: u16,
    pub delcdux: [u16; 3],
    pub delperor: [u16; 3],
}

#[allow(clippy::too_many_arguments)]
pub fn cduwxfr(two: u16, one: u16, dt_delt: u16, bit11: u16, zero: u16,
               delerlim: u16, ecdusw: u16,
               delgmb: [u16; 3], omegapd: [u16; 3], jacc: [u16; 3])
    -> CduwxfrOut {
    let mut a = ca_cell(two); // CA TWO @0o3431
    let mut l: u16 = 0;
    let mut q: u16 = 0;
    let mut steps: u32 = 1;
    let mut tem2: u16 = 0;
    let mut tem3: u16 = 0;
    let mut delcdux = [0u16; 3];
    let mut delperor = [0u16; 3];
    loop {
        // TS TEM2 @0o3432.
        tem2 = wr15(a);
        steps += 1;
        let i = (tem2 & 0o17) as usize;
        assert!(i < 3 && omegapd.iter().all(|w| w & 0o40000 == 0));
        // INDEX TEM2 / CA -DELGMB+i @0o3433..0o3434.
        a = ca_cell(delgmb[i]);
        steps += 2;
        // EXTEND / MP DT/DELT @0o3435..0o3436.
        (a, l) = mp89(a, dt_delt & 0o77777);
        steps += 2;
        // TC ONESTO2S @0o3437: parks Q := 0o3440, then the island runs
        // CCS A / AD ONE / TC 2 (zero arm skips the AD).
        q = 0o3440;
        steps += 1;
        if a == 0 || a == 0xFFFF {
            // zero/-0 arm: A := 0, AD skipped, TC 2 + bounce (2 steps).
            a = 0;
            steps += 3;
        } else if a < 0x8000 {
            a = ad_cell(a.wrapping_sub(1), one); // pos arm A-1, then AD ONE
            steps += 4;
        } else {
            // neg arm: A := (A^FFFF)-1, skips AD AND TC 2, lands on the
            // EXT MP (k=0, i.e. A*A) at 0o3737, then its own TC 2 + bounce.
            a = (a ^ 0xFFFF).wrapping_sub(1);
            (a, l) = mp89(a, overflow_correction(a) & 0o77777);
            steps += 4; // CCS + EXT/MP + TC 2 + bounce
        }
        q = 3; // bounce dispatch parks Q := cell-2 + 1
        // INDEX TEM2 @0o3440 / TS DELCDUX+i @0o3441 (INDEX folded).
        delcdux[i] = wr15(a);
        steps += 2;
        // INDEX @0o3442 / CCS OMEGAPD+i @0o3443.
        let d = rd15(omegapd[i]);
        if d == 0 || d == 0xFFFF {
            a = 0;
            steps += 3; // INDEX + CCS + TCF +2 (AD skipped)
        } else {
            assert!(d < 0x8000, "CCS-OMEGAPD negative arm not modelled");
            a = ad_cell(d.wrapping_sub(1), one);
            steps += 4; // INDEX + CCS + AD + TCF
        }
        // EXT/INDEX/MP OMEGAPD+i, EXT/MP BIT11, EXT/INDEX/DV 1JACC+i
        // @0o3447..0o3456: ABS(OMEGAPD) * OMEGAPD / 16 / accel unit.
        (a, l) = mp89(a, omegapd[i] & 0o77777);
        steps += 3; // EXT + INDEX + MP
        (a, l) = mp89(a, bit11 & 0o77777);
        steps += 2; // EXT + MP
        (a, l) = dv89(overflow_correction(a) & 0o77777, l & 0o77777,
                      jacc[i] & 0o77777);
        steps += 3; // EXT + INDEX + DV
        assert!(a < 0x8000, "negative DV result breaks LIMITSUB leg");
        // TS L @0o3457 (write_s16 = oc & 0o77777 into the L cell).
        l = overflow_correction(a) & 0o77777;
        steps += 1;
        // CA DELERLIM @0o3460, TC LIMITSUB @0o3461 (parks Q := 0o3462).
        a = ca_cell(delerlim);
        q = 0o3462;
        steps += 2;
        // LIMITSUB @0o3720..0o3731: TS TEM3, CA ZERO, EXT/DV TEM3, CCS A,
        // LXCH TEM3, TCF +2, CA L, TC 2.
        tem3 = wr15(a);
        steps += 1;
        a = ca_cell(zero);
        steps += 1;
        (a, l) = dv89(overflow_correction(a) & 0o77777, l & 0o77777,
                      tem3 & 0o77777);
        steps += 2; // EXT + DV
        assert!(a < 0x8000, "negative LIMITSUB quotient breaks leg");
        if a == 0 {
            // zero arm: skips LXCH, ragc TCF still runs.
            steps += 1;
        } else {
            // pos arm: A := A-1, then LXCH TEM3 (L-side cell store = raw15,
            // sw-93; L load = C(k) small-value identity).
            a = a.wrapping_sub(1);
            let nc = l & 0o77777;
            l = tem3 & 0o77777;
            tem3 = nc;
            steps += 2; // CCS + LXCH
        }
        steps += 1; // TCF 0o3730
        a = rd15(l & 0o77777); // CA L @0o3730
        steps += 1;
        steps += 2; // TC 2 @0o3731 + bounce (lands 0o3462)
        q = 3;
        // INDEX TEM2 @0o3462 / TS DELPEROR+i @0o3463.
        delperor[i] = wr15(a);
        steps += 2;
        // CCS TEM2 @0o3464: self-decrement arm (A := C(TEM2)-1 / 0).
        let t = rd15(tem2);
        if t == 0 || t == 0xFFFF {
            a = 0;
            steps += 1; // zero arm: TCF CDUWXFR skipped
            // TCQCDUW @0o3466: CA ECDUWUSR, TS EBANK (side-port, invisible).
            a = ca_cell(ecdusw);
            steps += 1;
            steps += 1; // TS EBANK
            // TC INTPRET @0o3470: raw land Z 0o6042, Q parks own+1.
            q = 0o3471;
            steps += 1;
            break;
        }
        a = t.wrapping_sub(1);
        steps += 2; // CCS + TCF CDUWXFR
    }
    steps += 1; // ragc MCT TIME-PINC unprog bubble (engine timing quirk)
    CduwxfrOut { a, l, q, z: 0o6042, steps, tem2, tem3, delcdux, delperor }
}

/// sw-94 (batch 63): COMADRS — AGC_BLOCK_TWO_SELF-CHECK superbank address
/// compute (b43, SHARED-VERBATIM with Comanche055).  Root 0o3560..0o3564:
/// `CA SKEEP4 / TS L / MASK HI5 / AD SKEEP3 / TC SUPDACAL` (raw land
/// 0o4651, Q parks 0o3565).  MASK k field is the FULL 12 bits = pool cell
/// 0o4350 (HI5 = 0o76000), not 0o0350.  TS L here is a plain L-cell store
/// (`write_s16` oc-image); the superbank side-port recipe (EXT WRITE ch7
/// + cell 0o4) is set up by the caller, and no later fetch in this root
/// reads the window, so it is unobservable inside the root.  Cell args are
/// engine `read()` values (test seeds store RAW 16-bit, engine reads
/// se/oc-convert — pass raw, convert here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComadrsOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u32,
}

pub fn comadrs(skeep4: u16, skeep3: u16, hi5: u16) -> ComadrsOut {
    let a0 = ca_cell(skeep4); // CA 0o1374: A := se(cell)
    let l = overflow_correction(a0) & 0o77777; // TS L @0o3561
    // MASK @0o3562: read_s15(A) = oc(A) & 0o7777; n = a15 & (val & 0x7FFF);
    // A := write_s15 image = se(n).
    let n = (overflow_correction(a0) & 0o77777) & (hi5 & 0o77777);
    let a1 = sign_extend(n & 0o77777);
    let a = s16a(a1, rd15(skeep3)); // AD 0o1373 @0o3563 (end-around)
    ComadrsOut { a, l, q: 0o3565, z: 0o4651, steps: 5 }
}

/// sw-94 (batch 63): NXTSUPR + GONXTBNK prefix — AGC_BLOCK_TWO_SELF-CHECK
/// supervisor-bank advance (b43, SHARED-VERBATIM).  Root 0o3705..:
/// `AD SUPRCON / ADS SKEEP4 / CCS SKEEP7` then CCS arm: positive arm runs
/// `TC COMMFX` (raw land 0o3552); zero arm skips it, runs `CA ONE` +
/// `TC FXFX` (raw land 0o3570); negative arm skips `TC`+`CA`, dispatches
/// `TC FXFX` (0o3570); -0 arm skips all three, runs the next label's
/// `CA BIT-cell 0o4745` + `TC COMMFX` (0o3552).  SUPRCON is a WINDOW ROM
/// constant (0o3264: 0o60017) read live.  Cell args are engine `read()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NxtsuprOut {
    pub a: u16,
    pub cell4: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u32,
}

pub fn nxtsupr(a0: u16, skeep4: u16, skeep7: u16, suprcon: u16, one: u16,
               pool100: u16) -> NxtsuprOut {
    let a = s16a(a0, rd15(suprcon)); // AD SUPRCON @0o3705
    let b = s16a(a, rd15(skeep4));   // ADS SKEEP4 @0o3706 (store oc-image)
    let cell4 = overflow_correction(b) & 0o77777;
    let t = rd15(skeep7);
    if t == 0xFFFF {
        // -0 arm: A := 0, skips TC/CA/TC, runs CA 0o4745 + TC COMMFX.
        NxtsuprOut { a: ca_cell(pool100), cell4, q: 0o3715, z: 0o3552, steps: 5 }
    } else if t == 0 {
        NxtsuprOut { a: ca_cell(one), cell4, q: 0o3713, z: 0o3570, steps: 5 }
    } else if t < 0x8000 {
        NxtsuprOut { a: sign_extend((t.wrapping_sub(1)) & 0o77777), cell4,
                     q: 0o3711, z: 0o3552, steps: 4 }
    } else {
        NxtsuprOut { a: sign_extend(((t ^ 0xFFFF).wrapping_sub(1)) & 0o77777),
                     cell4, q: 0o3713, z: 0o3570, steps: 4 }
    }
}

/// sw-94 (batch 63): DEGCOM — PINBALL_GAME__BUTTONS_AND_LIGHTS.agc degree
/// convert (b40, SHARED-VERBATIM with Comanche055).  Root 0o2717..0o2723:
/// `EXTEND / INDEX MPAC+2 / DCA DEGTAB / DXCH MPAC / TC SHORTMP` (raw land
/// 0o7312, Q parks 0o2724).  ragc model: EXTEND's ec_flag survives the
/// INDEX step (only non-INDEX words clear it), so DCA decodes in the
/// EXTENDED table; INDEX sets idx = memory[0o156] (cell VALUE, full 12-bit
/// read) which folds into DCA k: pair = (0o2727+t, 0o2730+t) window-ROM
/// DEGTAB entries.  DXCH k uses `get_kaddr_ram` = 11-bit field = 0o155, so
/// the pair is the ERASABLE MPAC (0o154/0o155), not 0o2154/55.  Final A/L =
/// MPAC seeds' se-images; MPAC cells get the DEGTAB pair's raw 15-bit
/// images (oc\u2218se identity).  Cell args are engine `read()` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DegcomOut {
    pub a: u16,
    pub l: u16,
    pub cell154: u16,
    pub cell155: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u32,
}

pub fn degcom(deg_hi: u16, deg_lo: u16, mpac_hi: u16, mpac_lo: u16) -> DegcomOut {
    // DCA pair -> A/L (se-images), then DXCH swaps them with MPAC cells:
    // cell154 := oc(se(deg_hi)) & 0o77777 = raw 15-bit image, ditto 155.
    DegcomOut {
        a: sign_extend(mpac_hi),
        l: overflow_correction(sign_extend(mpac_lo)) & 0o77777,
        cell154: deg_hi & 0o77777,
        cell155: deg_lo & 0o77777,
        q: 0o2724,
        z: 0o7312,
        steps: 5,
    }
}

// --- sw-95 batch 64 (sw95_differential.rs) ---------------------------------

/// Result of [`supdacal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupdacalOut {
    pub a: u16,
    pub l: u16,
    pub mptemp: u16, // cell 0o135 final
    pub fbank_st: u16, // cell 0o4 readback after restore
    pub io7_st: u16,   // write-io SUPERBNK final value (pre-mask)
    pub q: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SUPDACAL` @bank2 fixed 0o4651..0o4673 (INTER-BANK_COMMUNICATION.agc,
/// COMANCHE-ABSENT in the census).  Supervisor data call: TS MPTEMP /
/// XCH FBANK / EXT ROR SUPERBNK(7) / XCH MPTEMP / MASK LOW10(0o5012 pool) /
/// XCH L / INHINT / EXT WRITE 7 / INDEX L / CA 0o2000+L (FB-window fetch) /
/// XCH MPTEMP / EXT WRITE 7 / RELINT / TS FBANK / CA MPTEMP / TC Q.
/// 19 steps, ends at the RETURN dispatch: Z := 2, Q := 0o4674.
/// `data` is the engine fetch: se-view of the FB-window cell 0o2000+reladr
/// with fbank = FCADR bank bits (harness pre-reads through a pinned cpu).
/// Caller contract (vector-restricted): FCADR bank <= 0o017 and old FBANK <=
/// 0o017 — banks >= 0o020 set the 01 band and arm both TS clamps (engine-true
/// skip legs, out of scope).  Latch effect of the mid WRITE on the fetch row
/// is the harness`'s job (data arg), banks <= 0o017 ignore superbank anyway.
pub fn supdacal(fcad: u16, l_sup: u16, oldfb: u16, sb0: u16, low10: u16, data: u16) -> SupdacalOut {
    let mptemp0 = wr15(fcad); // 0o4651 TS MPTEMP (no clamp: fcad 00 band)
    let a1 = sign_extend(oldfb); // 0o4652 XCH FBANK: A := old window cell view
    let a2 = sign_extend(rd15(a1) | (sb0 & 0x7777)); // 0o4654 EXT ROR ch7
    let a3 = sign_extend(mptemp0); // 0o4655 XCH MPTEMP
    let a4 = mask15e(a3, low10); // 0o4656 MASK LOW10 (pool 0o5012, full-12 k)
    let l = overflow_correction(a4) & 0o77777; // 0o4657 XCH L
    let a5 = sign_extend(l_sup); // A := se(old L) (superbits)
    // 0o4660 INHINT, 0o4661 EXTEND, 0o4662 EXT WRITE 7 (latch := a5 bit 0o100)
    // 0o4663 INDEX L / 0o4664 CA (0o2000+L) folded window fetch
    let _ = a5;
    let a7 = sign_extend(data & 0o77777);
    let save = overflow_correction(a2) & 0o77777; // 0o4665 XCH MPTEMP store
    let a8 = sign_extend(save);
    // 0o4666 EXTEND / 0o4667 EXT WRITE 7: io7 := oc(a8) & 0x7777
    let io7 = overflow_correction(a8) & 0x7777;
    // 0o4670 RELINT, 0o4671 TS FBANK (no clamp: save 00 band): fbank reg
    // := (oc(a8) & 0x7C00) >> 10, cell readback = reg << 10
    let fbank_st = save & 0x7C00; // == readback (fbank reg << 10)
    // 0o4672 CA MPTEMP: A := se(cell) = a7; 0o4673 TC Q (RETURN)
    SupdacalOut {
        a: sign_extend(save_data_view(data)),
        l,
        mptemp: save_data_view(data),
        fbank_st,
        io7_st: io7,
        q: 0o4674,
        z: 0o2,
        steps: 19,
    }
}

#[inline]
fn save_data_view(data: u16) -> u16 {
    // MPTEMP cell final: write_s16(oc(se(data)))&0o77777 = raw-15 data image
    data & 0o77777
}

/// Result of [`last`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastOut {
    pub a: u16,
    pub l: u16,
    pub rcsflags_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `LAST` @fb 0o16:0o3331..0o3336, fall 0o3337 (P-AXIS_RCS_AUTOPILOT.agc,
/// COMANCHE-ABSENT).  CS PBIT(0o4742 pool) / MASK RCSFLAGS(0o1262) /
/// TS RCSFLAGS / CS EDOTP(0o1427) / EXTEND / MP 1/ANETP(0o1550).
/// TS clamp structurally unarmable (MASK output is an se-image).
/// `anetp` is the engine read_s15 view: C(0o1550) & 0x7FFF.
pub fn last(rcsflags: u16, edotp: u16, anetp: u16, pbit: u16) -> LastOut {
    let a1 = cs_cell(pbit); // 0o3331 CS PBIT (pool, full-12)
    let a2 = mask15e(a1, rcsflags); // 0o3332 MASK RCSFLAGS (full-12 k)
    let (a3, rcs_st, _) = ts_cell(a2); // 0o3333 TS RCSFLAGS (11-bit k same cell)
    let a4 = cs_cell(edotp); // 0o3334 CS EDOTP
    let _ = a3;
    let (a5, l5) = mp89(a4, anetp); // 0o3336 EXT MP 1/ANETP
    LastOut { a: a5, l: l5, rcsflags_st: rcs_st, z: 0o3337, steps: 6 }
}

/// Result of [`setinfl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetinflOut {
    pub a: u16,
    pub flgwr10_st: u16,
    pub z: u16,
    pub steps: u8,
}

/// `SETINFL` @fb 0o5:0o2727..0o2731, fall 0o2732 (FRESH_START_AND_RESTART
/// .agc, COMANCHE-ABSENT).  CS INTFLBIT(0o4736 pool = 0o020000) /
/// MASK FLGWRD10(0o106) / TS FLGWRD10.  TS clamp unarmable (se-image in).
pub fn setinfl(flgwr10: u16, intflbit: u16) -> SetinflOut {
    let a1 = cs_cell(intflbit);
    let a2 = mask15e(a1, flgwr10);
    let (_, st, _) = ts_cell(a2);
    SetinflOut { a: a2, flgwr10_st: st, z: 0o2732, steps: 3 }
}

/// Result of [`zone1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone1Out {
    pub a: u16,
    pub l: u16,
    pub su_k: u16,  // folded SU kaddr (0o1604 + C(ADRSDIF1))
    pub mp_k: u16,  // folded MP kaddr (0o1574 + C(ADRSDIF2))
    pub hh1_st: u16, // cell 0o1746 after DXCH
    pub hh2_st: u16, // cell 0o1747 after DXCH
    pub z: u16,
    pub steps: u8,
}

/// `ZONE1` @fb 0o17:0o3615..0o3625, fall 0o3626 (TJET_LAW.agc,
/// COMANCHE-ABSENT).  EXTEND / INDEX ADRSDIF1(0o1745) / SU AXISDIST /
/// EXTEND / INDEX ADRSDIF2(0o1743) / MP ACCFCTZ1(0o1574) / DDOUBL / DDOUBL /
/// DXCH HH(0o1746/0o1747).  9 steps.  `ax`/`cf` are the folded cells`
/// engine read_s16 / read_s15 views; `dif1`/`dif2` the INDEX cell values.
/// DDOUBL = unlatched 0o20001 = plain DAS k=1 onto the (A,L) register pair:
/// (A,L) := (A,L) + (A,L) with s16a end-around and the rl-band fixups;
/// stores write_s16(REG_A) raw / write_s16(REG_L) oc&0o77777.
pub fn zone1(a_in: u16, dif1: u16, dif2: u16, ax: u16, cf: u16, hh1: u16, hh2: u16) -> Zone1Out {
    let su_kf = s15f(0o61604, dif1) & 0o1777;
    // 0o3617 SU: A := A + !se(C(k)) end-around (raw A in, raw store)
    let a1 = s16a(a_in, !sign_extend(ax & 0o77777) & 0xFFFF);
    let mp_k = s15f(0o71574, dif2) & 0o7777;
    let (a2, l2) = mp89(a1, cf & 0x7FFF);
    // DDOUBL #1 (0o3623): pair (A,L) += (A,L)
    let (a3, l3) = ddoubl_pair(a2, l2);
    let (a4, l4) = ddoubl_pair(a3, l3);
    // 0o3625 DXCH HH: L <-> C(0o1747), A <-> C(0o1746)
    let l4se = sign_extend(l4);
    let hh2_st = overflow_correction(l4se) & 0o77777;
    let l_new = sign_extend(hh2 & 0o77777);
    let hh1_st = overflow_correction(a4) & 0o77777;
    let a_new = sign_extend(hh1 & 0o77777);
    Zone1Out {
        a: a_new,
        l: l_new,
        su_k: su_kf,
        mp_k,
        hh1_st,
        hh2_st,
        z: 0o3626,
        steps: 9,
    }
}

/// ragc unlatched-DDOUBL engine mirror: DAS k=1 on the (A,L) register pair.
#[inline]
fn ddoubl_pair(a16: u16, l16: u16) -> (u16, u16) {
    // engine das: a = read_s16(REG_A) raw; l = read_s16(REG_L) = se; both
    // word1/word2 alias the registers themselves (k-1=0, k=1).
    let mut ru = s16a(a16, a16);
    let lse = sign_extend(l16);
    let mut rl = s16a(lse, lse);
    match rl & 0o140000 {
        0o040000 => { ru = s16a(ru, 0o000001); rl = overflow_correction(rl); }
        0o100000 => { ru = s16a(ru, 0o177776); rl = overflow_correction(rl); }
        _ => {}
    }
    (ru, overflow_correction(rl) & 0o77777)
}

// ---------------------------------------------------------------------------
// sw-96 (batch 65): tier-pivot multi-island root from the >30-word band.
// ---------------------------------------------------------------------------

/// Result of [`delgmblp`]: register state plus every live era cell the root
/// writes (the differential test asserts all of them against the engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelgmbOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    /// Engine dispatch cycles consumed (includes the fixed +1 EXTEND bubble
    /// at 0o3420 and one cycle per cell-2 return bounce).
    pub steps: u32,
    pub tem2: u16,   // 0o142
    pub t1: u16,     // 0o141 (island TEM1)
    pub cphi: u16,   // 0o1321 fold window 0o1321..0o1323
    pub d1: u16,     // 0o1674 (-DELGMB)
    pub d2: u16,     // 0o1675 (-DELGMBY)
    pub d3: u16,     // 0o1676 (-DELGMBZ, LXCH target)
    pub fgo: u16,    // 0o1650 FLAGOODW (only written on the BZMF fall leg)
    pub omp: u16,    // 0o1642
    pub omq: u16,    // 0o1643
    pub omr: u16,    // 0o1644
}

/// `DELGMBLP` — FINDCDUW GUIDAP interface (bank 0o30, entry 0o3271, 96-cell
/// rope region 0o3271..0o3431, terminal fallthrough into 0o3432), ported
/// from `FINDCDUW_-_GUIDAP_INTERFACE.agc` (Comanche055 block 65 class:
/// PGI/Guidance). Multi-island root: the TEM2 countdown loop at 0o3271, the
/// `TC 0o3720` limit-subtract island entered three times (8 engine steps
/// each, incl. the cell-2 bounce), and the OMEGA tail 0o3331..0o3431.
/// Engine-pinned facts this replay mirrors (sw96 probes):
/// * loop pass = 19 dispatches; re-entry adds TCF@0o3316 (+1);
/// * CCS arms read the *cell* through `rd15` (CCS 0 reads the A cell);
/// * `MP 0` (SQUARE) multiplier = C(0) = A raw15;
/// * the EXTEND at 0o3420 costs 2 dispatch cycles (engine bubble, st106/107);
/// * INDEX folds add into the kaddr end-around (s15f): TEM2 = 0o77777 wraps
///   the 0o154/0o1321/0o1634/0o1674 folds back to base, TEM2 = 2 shifts them
///   up by 2 cells (the -DELGMB pair doubles as loop scratch);
/// * plain `TC k` never parks Q (sw-88); only the cell-2 close touches Q.
/// Not modeled (asserted away): the TS clamp arm at 0o3271 (probe `loopneg`)
/// and the BZMF fall leg (unreachable: SQUARE+HI5 is always raw >= 0o8000).
#[allow(clippy::too_many_arguments)]
pub fn delgmblp(
    a_in: u16,
    l_in: u16,
    mpac: [u16; 3],      // cells 0o154..0o156 (CA 0o154 + TEM2 fold)
    cduxd: [u16; 3],     // cells 0o1634..0o1636 (MSU 0o1634 + TEM2 fold)
    cphi: [u16; 3],      // cells 0o1321..0o1323 (TS 0o1321 + TEM2 fold)
    ndx: u16,            // cell 0o1647 NDXCDUW (0 or 2 supported)
    m737: u16, m741: u16, m745: u16, m747: u16, // fixed pool trig cells
    fw5: u16,            // cell 0o101 FLAGWRD5
    fgo: u16,            // cell 0o1650 FLAGOODW seed
    flpa: u16,           // cell 0o1651 FLPAUTNO
    d: [u16; 3],         // cells 0o1674..0o1676 seeds (-DELGMB pair)
    pool_daz: u16,       // linear cell 0o3760 (bank-30 window pool)
    pool_day2: u16,      // linear cell 0o3762
    pool_3764: u16,      // linear cell 0o3764 (NDXCDUW = 2 fold target)
    hi5: u16,            // pool 0o4350
    engon: u16,          // pool 0o4745 ENGONBIT
    two: u16,            // pool 0o4752 TWO
) -> DelgmbOut {
    let mut a = a_in;
    let mut l = overflow_correction(l_in) & 0o77777;
    let mut q = 0u16;
    let mut steps = 0u32;
    let mut fgo = fgo;
    let mut d = d;
    let mut cphi = cphi;
    let mut t1 = 0u16;
    let mut omp = 0u16;
    let mut omq = 0u16;
    let mut omr = 0u16;
    let fold = |base: u16, idx: u16, out: &str| -> usize {
        let kf = s15f(base, idx);
        let k = (kf - base) as usize;
        assert!(k < 3, "{out}: fold kaddr 0o{kf:o} out of modeled window");
        k
    };

    // ---- TEM2 countdown loop @0o3271 (19 dispatches per pass) ----
    let mut tem2;
    let exit_arm;
    loop {
        // 0o3271 TS TEM2
        assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3271 not modeled");
        tem2 = wr15(a);
        steps += 1;
        // 0o3272 CA L / 0o3273 EXTEND / 0o3274 MP 0 / 0o3275 AD HI5
        a = rd15(l);
        steps += 1;
        steps += 1; // EXTEND
        let (au, lu) = mp89(a, a & 0o77777); // SQUARE: multiplier = C(0) = A
        a = au; l = lu;
        steps += 1;
        a = ad_cell(a, hi5);
        steps += 1;
        // 0o3276 EXTEND / 0o3277 BZMF 0o3302 (fall leg unreachable: SQUARE +
        // HI5 is always raw >= 0o8000, pinned by probes zero-A/bigL)
        steps += 1;
        steps += 1;
        assert!(bzmf_raw(a), "BZMF@0o3277 fall leg not modeled");
        // 0o3302 INDEX TEM2 / 0o3303 CA MPAC(+TEM2)
        steps += 1;
        a = rd15(mpac[fold(0o154, tem2, "CA MPAC")]);
        steps += 1;
        // 0o3304 INDEX / 0o3305 TS (word 0o54321: k = 0o4321, RAM alias
        // & 0o1777 = cell 0o321 "CPHI") + TEM2 fold
        steps += 1;
        let kc = {
            let kf = s15f(0o4321, tem2) & 0o1777;
            let k = (kf - 0o321) as usize;
            assert!(k < 3, "TS CPHI: fold kaddr 0o{kf:o} out of window");
            k
        };
        cphi[kc] = wr15(a);
        steps += 1;
        // 0o3306 EXTEND / 0o3307 EXT-INDEX TEM2 / 0o3310 MSU CDUXD(+TEM2)
        steps += 1;
        steps += 1;
        a = msu15(a, cduxd[fold(0o1634, tem2, "MSU CDUXD")]);
        steps += 1;
        // 0o3311 CS 0 (C(0) = A cell) / 0o3312 INDEX / 0o3313 TS -DELGMB(+TEM2)
        a = cs_cell(a);
        steps += 1;
        steps += 1;
        let kd = fold(0o1674, tem2, "TS -DELGMB");
        d[kd] = wr15(a);
        steps += 1;
        // 0o3314 TS L
        assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3314 not modeled");
        l = wr15(a);
        steps += 1;
        // 0o3315 CCS TEM2
        let (a2, sk) = ccs4(rd15(tem2));
        a = a2;
        steps += 1;
        if sk == 0 {
            steps += 1; // 0o3316 TCF 0o3271, next pass
            continue;
        }
        exit_arm = sk;
        break;
    }

    // ---- autopilot gate ----
    let mut at_mask = false;
    if exit_arm == 1 {
        // landed 0o3317 CCS FLPAUTNO
        let (a2, sk) = ccs4(rd15(flpa));
        a = a2;
        steps += 1;
        if sk == 0 {
            steps += 1; // 0o3320 TCF 0o3743 (plain TC never parks Q)
            return DelgmbOut { a, l, q: 0, z: 0o3743, steps, tem2, t1,
                cphi: cphi[0], d1: d[0], d2: d[1], d3: d[2], fgo, omp, omq, omr };
        }
        // sk 1 -> 0o3321 CA FLAGWRD5 ; sk 3 (-0) -> 0o3321 ; sk 2 -> 0o3322
        if sk == 2 {
            at_mask = true; // landed on MASK, CA FLAGWRD5 skipped
        }
    } else if exit_arm == 2 {
        // skipped TCF@0o3316 + CCS@0o3317, landed on 0o3320 TCF 0o3743
        steps += 1;
        return DelgmbOut { a, l, q: 0, z: 0o3743, steps, tem2, t1,
            cphi: cphi[0], d1: d[0], d2: d[1], d3: d[2], fgo, omp, omq, omr };
    }
    // 0o3321 CA FLAGWRD5 / 0o3322 MASK ENGONBIT / 0o3323 EXT / 0o3324 BZF
    if !at_mask {
        a = rd15(fw5);
        steps += 1;
    }
    a &= rd15(engon);
    steps += 1;
    steps += 1; // EXTEND
    steps += 1;
    if bzf_raw(a) {
        return DelgmbOut { a, l, q: 0, z: 0o3743, steps, tem2, t1,
            cphi: cphi[0], d1: d[0], d2: d[1], d3: d[2], fgo, omp, omq, omr };
    }
    // 0o3325 LXCH -DELGMBZ / 0o3326 INDEX NDXCDUW / 0o3327 CA DAZMAX(+NDX)
    let old = d[2];
    d[2] = l & 0o77777;
    l = rd15(old);
    steps += 1;
    assert!(ndx == 0 || ndx == 2, "NDXCDUW fold 0o{ndx:o} not modeled");
    steps += 1;
    let pool1 = if ndx == 0 { pool_daz } else { pool_day2 };
    a = rd15(pool1);
    steps += 1;

    // limit island @0o3720 (8 engine steps; -0 CCS leg pinned by probes)
    macro_rules! island {
        ($ret:expr) => {{
            q = $ret;
            steps += 1; // TC 0o3720
            t1 = wr15(a);
            steps += 1; // TS TEM1
            a = 0;
            steps += 1; // CA ZERO
            steps += 1; // EXTEND
            let (aq, lq) = dv89(0, l & 0o77777, rd15(t1));
            a = aq; l = lq;
            steps += 1; // DV TEM1
            let (a2, sk) = ccs4(a); // CCS 0 (A cell)
            assert!(sk == 3, "island CCS leg sk={sk} not modeled");
            a = a2;
            steps += 1; // CCS
            a = rd15(l);
            steps += 1; // 0o3730 CA L
            steps += 2; // 0o3731 TC 2 + bounce
            q = 3;
        }};
    }
    // 0o3330 TC island (DAZ divisor)
    island!(0o3331);
    // 0o3331 TS -DELGMBZ / 0o3332 CA -DELGMBY / EXT / MP COSCDUZ / TS L
    d[2] = wr15(a);
    steps += 1;
    a = rd15(d[1]);
    steps += 1;
    steps += 1; // EXTEND
    let (au, lu) = mp89(a, rd15(m745) & 0o77777);
    a = au; l = lu;
    steps += 1;
    assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3335 not modeled");
    l = wr15(a);
    steps += 1;
    // 0o3336 INDEX / 0o3337 CA DAY2MAX(+NDX) / 0o3340 TC island
    steps += 1;
    let pool2 = if ndx == 0 { pool_day2 } else { pool_3764 };
    a = rd15(pool2);
    steps += 1;
    island!(0o3341);
    // 0o3341 EXT / 0o3342 DV COSCDUZ / 0o3343 XCH -DELGMBY
    steps += 1;
    let (aq, lq) = dv89(overflow_correction(a) & 0o77777, l & 0o77777, rd15(m745));
    a = aq; l = lq;
    steps += 1;
    let old = d[1];
    d[1] = overflow_correction(a) & 0o77777;
    a = rd15(old);
    steps += 1;
    // 0o3344 EXT / 0o3345 MP SINCDUZ / 0o3346 DDOUBL / 0o3347 CS 0
    steps += 1;
    let (au, lu) = mp89(a, rd15(m737) & 0o77777);
    a = au; l = lu;
    steps += 1;
    let (au, lu) = ddoubl_pair(a, l);
    a = au; l = lu;
    steps += 1;
    a = cs_cell(a);
    steps += 1;
    // 0o3350 EXT / 0o3351 MSU -DELGMB (NO fold: no preceding INDEX) /
    // 0o3352 TS L / 0o3353 INDEX / 0o3354 CA DAZMAX(+NDX) / 0o3355 TC island
    steps += 1;
    a = msu15(a, d[0]);
    steps += 1;
    assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3352 not modeled");
    l = wr15(a);
    steps += 1;
    steps += 1;
    a = rd15(pool1);
    steps += 1;
    island!(0o3356);
    // 0o3356 TS -DELGMB / 0o3357 CCS FLAGOODW
    d[0] = wr15(a);
    steps += 1;
    let (a2, sk) = ccs4(rd15(fgo));
    a = a2;
    steps += 1;
    if sk == 0 {
        a = cs_cell(d[0]); // 0o3360 CS -DELGMB
        steps += 1;
    }
    if sk <= 1 {
        d[0] = wr15(a);        // 0o3361 TS -DELGMB
        steps += 1;
        a = cs_cell(d[1]);     // 0o3362 CS -DELGMBY
        steps += 1;
    } else if sk == 2 {
        a = cs_cell(d[1]);     // landed on 0o3362 CS -DELGMBY
        steps += 1;
    }
    // 0o3363..0o3376 OMEGA-P block
    steps += 1; // EXTEND
    let (au, lu) = mp89(a, rd15(m737) & 0o77777);
    a = au; l = lu;
    steps += 1;
    let (au, lu) = ddoubl_pair(a, l);
    a = au; l = lu;
    steps += 1;
    let (an, sn) = ads_cell(a, d[0]); // 0o3366 ADS -DELGMB
    a = an; d[0] = sn;
    steps += 1;
    a = cs_cell(d[0]); // 0o3367 CS -DELGMB
    steps += 1;
    assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3370 not modeled");
    omp = wr15(a); // 0o3370 TS OMEGAPD
    steps += 1;
    // 0o3371 CS -DELGMBY / EXT / MP 0o737 / DAS / ADS OMEGAPD, then a bare
    // second ADS at 0o3376 (no product refresh), then the Q build-up.
    a = cs_cell(d[1]); steps += 1;
    steps += 1; // EXTEND
    let (au, lu) = mp89(a, rd15(m737) & 0o77777); a = au; l = lu; steps += 1;
    let (au, lu) = ddoubl_pair(a, l); a = au; l = lu; steps += 1;
    for _ in 0..2 {
        let (an, sn) = ads_cell(a, omp); omp = sn; a = an; steps += 1; // ADS OMEGAPD
    }
    // 0o3377 CS -DELGMBY / EXT / MP 0o747 / DAS / EXT / MP COSCDUZ / TS OMEGAQD
    a = cs_cell(d[1]); steps += 1;
    steps += 1;
    let (au, lu) = mp89(a, rd15(m747) & 0o77777); a = au; l = lu; steps += 1;
    let (au, lu) = ddoubl_pair(a, l); a = au; l = lu; steps += 1;
    steps += 1; // EXTEND
    let (au, lu) = mp89(a, rd15(m745) & 0o77777); a = au; l = lu; steps += 1;
    assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3405 not modeled");
    omq = wr15(a); steps += 1;
    // 0o3406 CS -DELGMBZ / EXT / MP 0o741 / ADS OMEGAQD x3
    a = cs_cell(d[2]); steps += 1;
    steps += 1;
    let (au, lu) = mp89(a, rd15(m741) & 0o77777); a = au; l = lu; steps += 1;
    for _ in 0..3 {
        let (an, sn) = ads_cell(a, omq); omq = sn; a = an; steps += 1;
    }
    // 0o3414 CA -DELGMBY / EXT / MP 0o741 / DAS / EXT(+bubble) / MP COSCDUZ /
    // TS OMegarD
    a = rd15(d[1]); steps += 1;
    steps += 1;
    let (au, lu) = mp89(a, rd15(m741) & 0o77777); a = au; l = lu; steps += 1;
    let (au, lu) = ddoubl_pair(a, l); a = au; l = lu; steps += 1;
    steps += 2; // 0o3420 EXTEND: engine bubble, 2 cycles (probes st106/107)
    let (au, lu) = mp89(a, rd15(m745) & 0o77777); a = au; l = lu; steps += 1;
    assert!(ts_ovf(a).is_none(), "TS clamp arm at 0o3422 not modeled");
    omr = wr15(a); steps += 1;
    // 0o3423 CS -DELGMBZ / EXT / MP 0o747 / ADS OMEGAR x3 / CA TWO
    a = cs_cell(d[2]); steps += 1;
    steps += 1;
    let (au, lu) = mp89(a, rd15(m747) & 0o77777); a = au; l = lu; steps += 1;
    for _ in 0..3 {
        let (an, sn) = ads_cell(a, omr); omr = sn; a = an; steps += 1;
    }
    a = rd15(two); steps += 1;
    // terminal: CA TWO @0o3431 falls through to 0o3432 (window-edge rule)
    DelgmbOut { a, l, q, z: 0o3432, steps, tem2, t1, cphi: cphi[0],
        d1: d[0], d2: d[1], d3: d[2], fgo, omp, omq, omr }
}

/// sw-96 (batch 65): FLTRSUB — FINDCDUW/GUIDAP CDU filter-increment root
/// (bank 0o30 window, cells 0o3474..0o3513, `FINDCDUW_-_GUIDAP_INTERFACE.agc`).
/// 17-word body: `EXTEND / QXCH TEM2 / TS TEM3 / COM / AD L / EXTEND /
/// INDEX NDXCDUW / MP GAINFLTR / TS L / CA DUNFVLIM / TC LIMITSUB /
/// AD TEM3 / TS L / CA UNFVLIM / TC LIMITSUB / TC TEM2`.  The MASK word
/// 0o73753 runs EXTENDED after the surviving ec_flag (INDEX does not clear
/// it, sw-94) = MP with kaddr s15f(0o73753, ndx)&0o7777: ndx 0 selects the
/// window-ROM constant cell 0o3753 (0o06315); an ndx folding below 0o2000
/// hits an era seed cell instead (vector ndx-era-fold).  LIMITSUB @0o3720
/// (shared island, sw-94/sw-96): TS TEM1, CA ZERO, EXT/DV TEM1, CCS A
/// four-arm table (pos: LXCH TEM1 -> L := limit, CA L; zero: CA L; neg:
/// CS TEM1 = -limit; -0: CA L one step cheaper).  Terminal `TC TEM2`
/// (word 0o00142) raw-lands Z = 0o142 with Q := 0o3514; the harness stops
/// AT the landing (landing word not entered, sw-83).  QXCH TEM2 leaves
/// C(0o142) = oc(Q_seed) (write_s16 oc-port) — the only sink for the Q
/// seed.  TS clamp arms structurally unarmable in both islands (limit ROM
/// consts 0o00071/0o02041 < 0o20000); root TS TEM3 asserts the seed band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FltrsubOut {
    pub a: u16,
    pub l: u16,
    pub q: u16,
    pub z: u16,
    pub steps: u32,
    /// C(0o142) after QXCH (oc of the Q seed).
    pub t2: u16,
    /// C(0o141) island scratch after the last island.
    pub t1: u16,
    /// C(0o143) saved original offset.
    pub t3: u16,
}

/// LIMITSUB island pass.  Entry: a = limit value (se image), l = value to
/// clamp (15-bit cell view).  Returns (a, l, tem1, steps) at the return
/// landing (island `TC 2` + cell-2 bounce included, Q := 3 semantics are
/// caller-implicit because the next parking TC overwrites Q).
fn limit_island96(a0: u16, l0: u16) -> (u16, u16, u16, u32) {
    let mut a = a0;
    let mut l = l0;
    assert!(ts_ovf(a).is_none(), "island TS TEM1 clamp arm needs limit >= 0o20000");
    let mut t1 = wr15(a); // TS TEM1 @0o3720
    let mut steps = 1u32;
    a = ca_cell(0); // CA ZERO (pool 0o4755 = 0) @0o3721
    steps += 1;
    let (qa, ql) = dv89(0, l & 0o77777, t1 & 0o77777); // EXT/DV TEM1 @0o3722-3
    a = qa;
    l = ql;
    steps += 2;
    if a >= 0x8000 && a != 0xFFFF {
        // neg arm: A := (A^FFFF)-1, skip LXCH+TCF(3726) -> TCF @0o3727 -> CS TEM1
        a = (a ^ 0xFFFF).wrapping_sub(1);
        steps += 1; // CCS
        steps += 1; // TCF 0o3727
        a = cs_cell(t1); // CS TEM1 @0o3732 = -limit
        steps += 1;
    } else if a == 0xFFFF {
        // -0 arm: A := 0, skip LXCH+TCF3726+TCF3727 -> CA L @0o3730
        a = 0;
        steps += 1; // CCS
        a = rd15(l); // CA L @0o3730 (register cell 1)
        steps += 1;
    } else if a == 0 {
        // zero arm: skip LXCH only; TCF @0o3726 still runs
        steps += 1; // CCS (free skip, own step)
        steps += 1; // TCF 0o3726
        a = rd15(l); // CA L @0o3730
        steps += 1;
    } else {
        // pos arm: A := A-1, LXCH TEM1 (both sides raw15, sw-93), TCF3726, CA L
        a -= 1;
        let nc = l & 0o77777;
        l = t1 & 0o77777;
        t1 = nc;
        steps += 2; // CCS + LXCH
        steps += 1; // TCF 0o3726
        a = rd15(l); // CA L @0o3730
        steps += 1;
    }
    steps += 2; // island TC 2 @0o3731/0o3733 + cell-2 bounce back to caller
    (a, l, t1, steps)
}

pub fn fltrsub(a_in: u16, l_in: u16, q_in: u16, ndx: u16,
               gain: u16, dunf: u16, unfv: u16) -> FltrsubOut {
    assert!(ts_ovf(a_in).is_none(), "root TS TEM3 clamp arm not seeded in-band");
    let mut steps = 0u32;
    // EXTEND @0o3474 / QXCH TEM2 @0o3475 (k 0o142 RAM): cell := oc(Q),
    // Q := se(C(0o142)_old) — Q side overwritten by the first island return,
    // cell side is the only observable sink.
    let t2 = overflow_correction(q_in) & 0o77777;
    steps += 2;
    // TS TEM3 @0o3476 (k 0o4143 & 0o1777 = 0o143): save original offset.
    let t3 = wr15(a_in);
    let mut a = a_in;
    steps += 1;
    // COM @0o3477 (CS 0): A := !read_s15(REG_A) = !(oc(A) & 0x77777)-image.
    a = cs_cell(wr15(a));
    steps += 1;
    // AD L @0o3500 (k 0o00001 = REG_L, read_s16 L oc-corrected, sw-12).
    a = ad_cell(a, overflow_correction(l_in) & 0o77777);
    steps += 1;
    // EXTEND @0o3501 / EXT-INDEX NDXCDUW @0o3502 (idx = raw cell 0o1647) /
    // MASK word 0o73753 re-decoded MP (ec survives INDEX, sw-94) with
    // folded k — engine reads C(s15f(0o73753, ndx) & 0o7777) live; the
    // caller passes that read as `gain`.
    let _kmp = s15f(0o73753, ndx) & 0o7777;
    let (pa, _pl) = mp89(a, gain & 0o77777);
    a = pa;
    steps += 3;
    // TS L @0o3504 (k 0o4001 & 0o1777 = 1): L := oc(A) & 0o77777.
    let mut l = overflow_correction(a) & 0o77777;
    steps += 1;
    // CA DUNFVLIM @0o3505 (window ROM 0o3755) / TC LIMITSUB @0o3506.
    a = ca_cell(dunf);
    steps += 1;
    steps += 1; // TC parks Q := 0o3507 (overwritten later)
    let (a1, l1, t1x, ist) = limit_island96(a, l);
    a = a1;
    l = l1;
    let mut t1 = t1x;
    steps += ist;
    // AD TEM3 @0o3507 / TS L @0o3510.
    a = ad_cell(a, t3);
    steps += 1;
    l = overflow_correction(a) & 0o77777;
    steps += 1;
    // CA UNFVLIM @0o3511 (window ROM 0o3756) / TC LIMITSUB @0o3512.
    a = ca_cell(unfv);
    steps += 1;
    steps += 1; // TC parks Q := 0o3513
    let (a2, l2, t1x2, ist) = limit_island96(a, l);
    let a = a2;
    let l = l2;
    let t1 = t1x2;
    steps += ist;
    // TC TEM2 @0o3513: raw land Z := 0o142, Q := own+1 = 0o3514; the
    // landing word C(0o142) is NOT entered (harness stop pin).
    steps += 1;
    FltrsubOut { a, l, q: 0o3514, z: 0o142, steps, t2, t1, t3 }
}


// ---------------------------------------------------------------------------
// sw-97 (batch 66): b16/b17 RCS autopilot roots (issue #32 tier band).
// Engine facts: cell 0/1/2 = A/L/Q; TCF is UNCONDITIONAL (cf.rs tcf(): PC := k,
// never reads A, never parks Q).  Conditional *appearance* comes only from a
// latched TCF inside a CCS pair being skipped by the CCS PC skip; CCS arms on read_s16(k): 0 -> A=0 skip1,
// 1..077777 -> A=val-1 land own+1, 0100000..0177776 -> A=(val^0xFFFF)-1
// skip2, 0177777 -> A=0 skip3, raw 040000..077776 pattern -> pass-through
// (A unchanged, own+1); cell stores = raw16 & 0o77777; TC parks Q := own+1.
// ---------------------------------------------------------------------------

/// CCS arm dispatch: returns (new A, landed PC offset past own+1).
/// `val` is the 16-bit read_s16 value (cell: rd15(raw); A: raw A).
#[inline]
fn ccs97(val: u16) -> (u16, u16) {
    match val {
        0o000000 => (0, 1),
        0o177777 => (0, 3),
        0o000001..=0o077777 => (val - 1, 0),
        0o100000..=0o177776 => (((val ^ 0xFFFF) as u16) - 1, 2),
        _ => (val, 0), // 040000..077776 pass-through: no arm matched
    }
}

/// Output of [`paxis97`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paxis97Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub time5: u16, pub bankrupt: u16, pub qrupt: u16,
    pub r1747: u16, pub r1750: u16, pub r1751: u16,
}

/// `PAXIS` @b16 win 0o2213 (P-AXIS_RCS_AUTOPILOT.agc): `CA MS100 / ADS
/// TIME5 / LXCH BANKRUPT / EXT / QXCH QRUPT / CCS DAPZRUPT` + four arms
/// (pos -> TC 0o5624; zero -> CA win2000 / TC 2000; neg -> TC 2000;
/// -0 -> CDUSAVE `CA CDUX / TS / CA / TS / CA / TS / CA CDUXD / EXT /
/// MSU DELCDUX / TC 1STOTWOS`).
pub fn paxis97(ms100: u16, time5_0: u16, bankrupt_0: u16, qrupt_0: u16,
               l0: u16, q0: u16, dz0: u16, win2000: u16,
               cduxd0: u16, delcdux0: u16) -> Paxis97Out {
    let mut o = Paxis97Out { a: 0, l: l0, q: q0, z: 0o2213, steps: 0,
        time5: time5_0, bankrupt: bankrupt_0, qrupt: qrupt_0,
        r1747: 0, r1750: 0, r1751: 0 };
    let s15 = |v: u16| v & 0o77777;
    // CA MS100 (pool 0o7732) / ADS TIME5 / LXCH BANKRUPT / EXT / QXCH QRUPT
    o.a = rd15(ms100);
    o.a = s16a(o.a, rd15(time5_0));
    o.time5 = s15(o.a);
    o.l = rd15(bankrupt_0);
    o.bankrupt = s15(l0);
    o.steps += 3;
    o.steps += 1; // EXTEND
    o.q = rd15(qrupt_0);
    o.qrupt = s15(q0);
    o.steps += 1;
    // CCS DAPZRUPT (era 0o1756)
    let (na, skip) = ccs97(rd15(dz0));
    o.a = na;
    o.steps += 1;
    if skip >= 3 {
        // CDUSAVE island, ends at TC 1STOTWOS (raw land 0o2256)
        o.a = 0; o.steps += 1;            // CA CDUX (special 0)
        o.r1747 = s15(o.a); o.steps += 1; // TS 0o1747
        o.a = 0; o.steps += 1;            // CA CDUY
        o.r1750 = s15(o.a); o.steps += 1; // TS 0o1750
        o.a = 0; o.steps += 1;            // CA CDUZ
        o.r1751 = s15(o.a); o.steps += 1; // TS 0o1751
        o.a = rd15(cduxd0); o.steps += 1; // CA CDUXD
        o.steps += 1;                     // EXTEND
        o.a = msu15(o.a, delcdux0); o.steps += 1;
        o.z = 0o2256; o.q = 0o2236; o.steps += 1;
    } else if skip >= 1 {
        // zero: land own+2 (CA window 0o2000), neg: land own+3 (TC 2000)
        if skip == 1 {
            o.a = rd15(win2000);
            o.steps += 1;
        }
        o.z = 0o2000; o.q = 0o2224; o.steps += 1;
    } else {
        o.z = 0o5624; o.q = 0o2222; o.steps += 1; // TC 0o5624 (pos arm)
    }
    o
}

/// Output of [`damping97`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damping97Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub shq: u16, pub shr: u16, pub t40: u16, pub t41: u16,
    pub qlast: u16, pub rlast: u16, pub qrd: u16, pub rrd: u16,
}

/// `DAMPING` @b17 win 0o2374 + `RHCACTIV` @0o2377 (Q,R-AXES_RCS_AUTOPILOT):
/// head `CA ZERO / TS RHSHQ / TS RHSHR`, then per axis: `CCS SHx /
/// [TCF 2403] / AD 0 / AD 0 / AD LINRAT(win) / EXT / MP SHx / CA 1 /
/// EXT / MP STIKSENS / XCH QL(AST) / CS 0 / AD QLAST / TS DAPTEMPx`,
/// tail `CS QLAST / AD OMEGAQ / TS QRATEDIF / CS RLAST / AD OMEGAR /
/// TS RRATEDIF / DXCH (QRD,RRD) / TC ROT-TOUV (raw land 0o3200)`.
pub fn damping97(entry: bool, pzero: u16, shq0: u16, shr0: u16, stik0: u16,
                 omq0: u16, omr0: u16, ql0: u16, rl0: u16, linrat: u16)
    -> Damping97Out {
    let s15 = |v: u16| v & 0o77777;
    let (mut shq, mut shr) = (shq0, shr0);
    let mut o = Damping97Out { a: 0, l: 0, q: 0, z: 0o3200, steps: 0,
        shq, shr, t40: 0, t41: 0, qlast: ql0, rlast: rl0, qrd: 0, rrd: 0 };
    let mut a: u16 = 0;
    let mut l: u16 = 0;
    if entry {
        a = rd15(pzero);
        shq = s15(a); shr = s15(a);
        o.steps += 3;
    }
    let ql = |o: &mut Damping97Out| o.qlast;
    let _ = ql;
    let mut qlast = ql0;
    let mut rlast = rl0;
    // Q leg
    let (na, skip) = ccs97(rd15(shq));
    a = na; o.steps += 1;
    if skip < 3 { o.steps += 1; } // TCF 0o2403 dispatch (unconditional; CCS skip above decides whether it runs)
    // NOTE: standalone TCF is unconditional in ragc; arms above reach it or
    // skip it via the CCS PC skip.
    for sh in 0..2u8 {
        let shv = if sh == 0 { shq } else { shr };
        if sh == 1 {
            let (na, skip) = ccs97(rd15(shr));
            a = na; o.steps += 1;
            if skip < 3 { o.steps += 1; }
        }
        let _ = shv;
        // AD 0 / AD 0 / AD LINRAT / EXT / MP SHx
        a = s16a(a, a); o.steps += 1;
        a = s16a(a, a); o.steps += 1;
        a = s16a(a, rd15(linrat)); o.steps += 1;
        o.steps += 1; // EXTEND
        let (na, nl) = mp89(a, shv & 0o77777);
        a = na; l = nl & 0o77777; o.steps += 1;
        a = rd15(l); o.steps += 1; // CA 1 (L cell)
        o.steps += 1; // EXTEND
        let (na, nl) = mp89(a, stik0 & 0o77777);
        a = na; l = nl & 0o77777; o.steps += 1;
        // XCH QLAST / CS 0 / AD QLAST / TS DAPTEMP
        if sh == 0 {
            let old = qlast;
            qlast = s15(a);
            a = rd15(old); o.steps += 1;
            a = !a & 0xFFFF; o.steps += 1;
            a = s16a(a, rd15(qlast)); o.steps += 1;
            o.t40 = s15(a); o.steps += 1;
        } else {
            let old = rlast;
            rlast = s15(a);
            a = rd15(old); o.steps += 1;
            a = !a & 0xFFFF; o.steps += 1;
            a = s16a(a, rd15(rlast)); o.steps += 1;
            o.t41 = s15(a); o.steps += 1;
        }
    }
    // tail: CS QLAST / AD OMEGAQ / TS QRATEDIF / CS RLAST / AD OMEGAR /
    // TS RRATEDIF / DXCH (1436,1437) / TC ROT-TOUV
    a = !rd15(qlast) & 0xFFFF; o.steps += 1;
    a = s16a(a, rd15(omq0)); o.steps += 1;
    o.qrd = s15(a); o.steps += 1;
    a = !rd15(rlast) & 0xFFFF; o.steps += 1;
    a = s16a(a, rd15(omr0)); o.steps += 1;
    o.rrd = s15(a); o.steps += 1;
    // DXCH 0o3437: A <-> C(1436), L <-> C(1437)
    let (ac, lc) = (o.qrd, o.rrd);
    o.qrd = s15(a);
    o.rrd = s15(l);
    a = rd15(ac);
    l = lc;
    o.steps += 1;
    o.z = 0o3200; o.q = 0o2447; o.steps += 1;
    o.a = a; o.l = l;
    o.shq = shq; o.shr = shr;
    o.qlast = qlast; o.rlast = rlast;
    o
}

/// Output of [`raterror97`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Raterror97Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub cduxd: u16, pub t36: u16, pub plast: u16,
    pub shq: u16, pub shr: u16, pub c1265: u16,
}

/// `RATERROR` @b16 win 0o3232 + `ZEROENBL` @0o3201 tail: `CA CDUX / TS
/// CDUXD / CCS PRHC(const 0: zero arm only) / [TCF 3240] / AD 0 / AD 0 /
/// AD LINRATP(win 3133) / EXT / MP PRHC(0) / CA 1 / EXT / MP STIKSENS /
/// XCH PLAST / CS 0 / AD PLAST / TS DAPTEMP1 / TC ZEROENBL`, then
/// `LXCH CDUZ / CA CDUY / DXCH (RHSHQ,RHSHR) / CA ZERO / TS CDUX /
/// TS CDUY / TS CDUZ / INHINT / EXT / QXCH 0o1265 / TC 0o6022 (raw land)`.
pub fn raterror97(plast0: u16, shq0: u16, shr0: u16, c1265_0: u16,
                  linratp: u16) -> Raterror97Out {
    let s15 = |v: u16| v & 0o77777;
    let mut o = Raterror97Out { a: 0, l: 0, q: 0, z: 0o6022, steps: 0,
        cduxd: 0, t36: 0, plast: plast0, shq: shq0, shr: shr0, c1265: c1265_0 };
    let mut a: u16 = 0;
    let mut l: u16 = 0;
    let mut plast = plast0;
    o.cduxd = 0; o.steps += 2; // CA CDUX / TS CDUXD
    // CCS 0o43 P-RHCCTR: special reg reads 0 -> zero arm (a=0, skip 1)
    o.steps += 2;              // CCS + TCF 0o3240 dispatch
    a = s16a(a, a); o.steps += 1;
    a = s16a(a, a); o.steps += 1;
    a = s16a(a, rd15(linratp)); o.steps += 1;
    o.steps += 1;              // EXTEND
    let (na, nl) = mp89(a, 0); // MP PRHC (special, 0)
    a = na; l = nl & 0o77777; o.steps += 1;
    a = rd15(l); o.steps += 1; // CA 1
    o.steps += 1;              // EXTEND
    let (na, nl) = mp89(a, 0); // MP STIKSENS: A is 0 here (dead input)
    a = na; l = nl & 0o77777; o.steps += 1;
    let old = plast;
    plast = s15(a);            // XCH PLAST
    a = rd15(old); o.steps += 1;
    a = !a & 0xFFFF; o.steps += 1; // CS 0
    a = s16a(a, rd15(plast)); o.steps += 1; // AD PLAST (now stored value)
    o.t36 = s15(a); o.steps += 1;           // TS DAPTEMP1
    o.q = 0o3255; o.steps += 1;             // TC ZEROENBL
    // ZEROENBL island
    o.steps += 1; // LXCH CDUZ (special: L := 0, store invisible)
    l = 0;
    a = 0; o.steps += 1; // CA CDUY (special 0)
    // DXCH 0o3463: A <-> C(1462), L <-> C(1463)
    let (ac, lc) = (shq0, shr0);
    o.shq = s15(a);
    o.shr = s15(l);
    a = rd15(ac);
    l = lc;
    o.steps += 1;
    a = 0; o.steps += 4; // CA ZERO / TS CDUX / TS CDUY / TS CDUZ
    o.steps += 2;        // INHINT / EXTEND
    o.c1265 = s15(o.q);  // QXCH 0o1265: cell := old Q (0o3255)
    o.q = rd15(c1265_0); o.steps += 1;
    o.z = 0o6022; o.q = 0o3214; o.steps += 1;
    o.a = a; o.l = l; o.plast = plast;
    o
}

/// Output of [`pjetslec97`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pjetslec97Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub abstj: u16, pub poly: u16, pub numbert: u16, pub rotidx: u16,
    pub tempnum: u16, pub nopjets: u16, pub lcell1: u16, pub r7: u16,
}

/// `PJETSLEC` @b16 win 0o3362 + `SELECTP` @0o3535 + tail to `TC WRITEP`
/// (raw land 0o5744). `CA ONE(0o4753) / TS 1(L) / CCS TJP(0o1524)`: pos ->
/// `TCF 0o3372 / AD ONE / TS ABSTJ`; zero -> `TCF 0o3446` (JETSOFF raw land,
/// stop pin); neg -> `TCF 0o3371 / ZL= LXCH R7`; -0 -> `TCF 0o3446`. Then
/// `LXCH ROTINDEX / TC SELECTP`: loop `CA SIX / TS TEMPNUM / INDEX NUMBERT /
/// CA TYPEP[n] / INDEX ROTINDEX / MASK JETSALL[r] / TS POLYTEMP /
/// MASK CH6(0o1260) / CCS A`: zero -> `TC 2`+RETURN (z := Q-park 0o3376,
/// q := 3); pass-through/neg/-0 arms -> `TCF 0o3550 / CCS TEMPNUM` re-loop
/// (tempnum decrement via TS NUMBERT/TEMPNUM) or exits `TC 0o5567` (raw
/// land, q=0o3553) / `TC 0o2003` (raw land, q=0o3554) / `TCF 0o3446`
/// (q=0o3555). Tail: `CS 0o6244 / AD NUMBERT / EXTEND / TCF 0o3403
/// (unconditional jump; landing cell is the next sequential word) / CS 0o4752 / AD 0o4751 / TS 0o1521 / CA
/// POLYTEMP / TC 0o5744`.
pub fn pjetslec97(pone: u16, pjts_0: u16, r7_0: u16, rotidx0: u16,
                  numbert0: u16, ch6_0: u16, jetsall: [u16; 8],
                  typep: [u16; 8], psix6244: u16, ptwo4752: u16,
                  pfive4751: u16, psix6245: u16) -> Pjetslec97Out {
    let s15 = |v: u16| v & 0o77777;
    let rd = |v: u16| -> u16 { rd15(v) };
    let mut o = Pjetslec97Out { a: 0, l: 0, q: 0, z: 0, steps: 0,
        abstj: 0, poly: 0, numbert: numbert0, rotidx: rotidx0,
        tempnum: 0, nopjets: 0, lcell1: 0, r7: r7_0 };
    let mut a: u16 = 0;
    let mut l: u16 = 0;
    let mut q: u16 = 0;
    // CA ONE / TS 0o4001 (L) / CCS TJP
    a = rd(pone); o.steps += 1;
    l = s15(a); o.lcell1 = l; o.steps += 1;
    let (na, skip) = ccs97(rd(pjts_0));
    a = na; o.steps += 1;
    match skip {
        1 => { // zero: TCF 0o3446 (landed, entered -> stop pin; TCF no park)
            o.steps += 1;
            o.z = 0o3446; o.q = q;
            o.a = a; o.l = l;
            return o;
        }
        3 => { // -0: TCF 0o3446 (no park)
            o.steps += 1;
            o.z = 0o3446; o.q = q;
            o.a = a; o.l = l;
            return o;
        }
        2 => { // neg: TCF 0o3371 -> LXCH R7 (ZL=)
            o.steps += 1;
            let old = o.r7;
            o.r7 = s15(l);
            l = rd(old);
            o.steps += 1;
        }
        _ => {} // pos: TCF 0o3372 dispatch
    }
    if skip != 2 { o.steps += 1; } // TCF@0o3365 -> 0o3372
    // AD ONE / TS ABSTJ / LXCH ROTINDEX / TC SELECTP
    a = s16a(a, rd(pone)); o.steps += 1;
    o.abstj = s15(a); o.steps += 1;
    o.rotidx = s15(l);
    l = rd(rotidx0); o.steps += 1;
    q = 0o3376; o.steps += 1;
    // SELECTP
    a = rd(psix6245); o.steps += 1;         // CA 0o6245 (SIX)
    o.tempnum = s15(a); o.steps += 1;       // TS TEMPNUM
    loop {
        // INDEX NUMBERT / CA TYPEP / INDEX ROTINDEX / MASK JETSALL /
        // TS POLYTEMP / MASK CH6
        let ni = (o.numbert & 0o77) as usize % 8;
        a = rd(typep[ni]); o.steps += 2;
        let ri = (o.rotidx & 0o77) as usize % 8;
        a &= rd(jetsall[ri]); o.steps += 2;
        o.poly = s15(a); o.steps += 1;
        a &= rd(ch6_0); o.steps += 1;
        let (na, cskip) = ccs97(a); // CCS A (cell 0 = raw A)
        a = na; o.steps += 1;
        if cskip == 1 || cskip == 3 {
            // zero: land 0o3547 TC 2; -0: land 0o3551 TCF 0o3555 (loop).
            if cskip == 1 {
                // TC 2 (z=2, q := own+1) then RETURN (z := q-park, q := 3)
                o.steps += 2;
                q = 3;
                break;
            }
            // -0 arm: landed 0o3551 TCF 0o3555 -> TS NUMBERT (a=0) -> loop
            o.steps += 1;                 // TCF@0o3551
            o.numbert = s15(a); o.steps += 1; // TS 0o1742
            o.steps += 1;                 // TCF@0o3556 -> 0o3536
            o.tempnum = s15(a); o.steps += 1; // TS 0o1741
            continue;
        }
        // pos (0): TCF@0o3546 dispatch -> CCS TEMPNUM; neg (2): lands
        // 0o3550 directly.
        if cskip == 0 { o.steps += 1; } // TCF@0o3546 runs unless CCS skipped it
        let (ta, tskip) = ccs97(rd(o.tempnum));
        a = ta; o.steps += 1;
        if tskip >= 1 {
            o.steps += 1;
            match tskip {
                1 => { o.z = 0o5567; o.q = 0o3553; } // TC 0o5567 raw land
                2 => { o.z = 0o2003; o.q = 0o3554; } // TC 0o2003 raw land
                _ => { o.steps += 1; o.z = 0o3446; o.q = 0o3555; } // TCF@3554
            }
            o.a = a; o.l = l;
            return o;
        }
        // pos: land 0o3551 TCF 0o3555, TS NUMBERT, TCF 0o3536, TS TEMPNUM
        o.steps += 1;                       // TCF@0o3551
        o.numbert = s15(a); o.steps += 1;   // TS 0o1742
        o.steps += 1;                       // TCF@0o3556 -> 0o3536
        o.tempnum = s15(a); o.steps += 1;   // TS 0o1741 (re-entry)
        if o.steps > 10000 {
            o.z = 0o3546; o.q = q; o.a = a; o.l = l;
            return o; // safety; the decrementing loop always terminates
        }
    }
    // tail from 0o3376 (q := 3 already set)
    a = !rd(psix6244) & 0xFFFF; o.steps += 1; // CS 0o6244
    a = s16a(a, rd(o.numbert)); o.steps += 1; // AD NUMBERT
    o.steps += 1;                             // EXTEND
    // TCF 0o3403 (unconditional): landing cell == next sequential word, so
    // the flow below holds regardless of the preceding EXT/arms.
    o.steps += 1;
    a = !rd(ptwo4752) & 0xFFFF; o.steps += 1; // CS 0o4752
    a = s16a(a, pfive4751); o.steps += 1;     // AD 0o4751 (raw pool word)
    o.nopjets = s15(a); o.steps += 1;         // TS 0o1521
    a = rd(o.poly); o.steps += 1;             // CA POLYTEMP
    o.z = 0o5744; o.q = 0o3407; o.steps += 1; // TC WRITEP parks Q
    o.a = a; o.l = l;
    o
}


// ---------------------------------------------------------------------------
// sw-98 (batch 67): >30-band pivot roots ENDBALL, ZEROING1, QUADGUID, BACKP.
// ---------------------------------------------------------------------------

/// Output of [`endball98`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endball98Out { pub a: u16, pub z: u16, pub q: u16, pub steps: u32 }

/// `ENDBALL` @b0o26 win 0o2352 (R60,R62.agc, LUMINARY-ONLY): `CA BALLEXIT /
/// TC BANKJUMP`.  Word 2 is 0o004640: the class-0 TC raw-lands its FULL
/// 12-bit data field (Z := 0o4640, fixed bank-3 code area, landing word not
/// entered) and parks Q := own+1 = 0o2354.
pub fn endball98(ballexit: u16) -> Endball98Out {
    Endball98Out { a: rd15(ballexit), z: 0o4640, q: 0o2354, steps: 2 }
}

/// Output of [`zeroing1_98`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zeroing198Out {
    pub a: u16, pub l: u16, pub q: u16, pub z: u16, pub steps: u32,
    pub zerondx: u16, pub buf: [u16; 4],
}

/// `ZEROING1` @b0o37 win 0o2371 (IMU_PERFORMANCE_TESTS_2.agc, LUMINARY-ONLY):
/// `TS ZERONDX / CAF ZERO / INDEX L / TS 0 / INCR L / CCS ZERONDX /
/// TCF ZEROING1 / TC Q` (8 words @0o2371..0o2376+TC@0o2400).  ragc's TCF is
/// UNCONDITIONAL, so the loop terminates only through the CCS arm skips:
/// pos arm re-runs the head (each pass the head `TS ZERONDX` re-stores the
/// CCS-decremented A = countdown); zero arm skips the TCF into `TC Q`
/// (Z := 2, Q := 0o2401); neg arm raw-lands 0o2401 not-entered; -0 arm
/// skip-3 lands 0o2402 not-entered.  INDEX folds cell L raw into the
/// `TS 0` word (0o54000), storing A(=0) at cell (L&0o1777); INCR L counts
/// the walk.  `buf` models cells k..k+3 (k = L seed, k < 0o20 in vectors).
pub fn zeroing1_98(a0: u16, l0: u16, zero_pool: u16, buf0: [u16; 4]) -> Zeroing198Out {
    let mut o = Zeroing198Out { a: a0, l: l0, q: 0, z: 0o2371, steps: 0,
                                zerondx: 0, buf: buf0 };
    let mut a = a0;
    let mut l = l0;
    let mut zerondx: u16 = 0;
    let kbase = (l & 0o1777) as usize;
    let mut buf = buf0;
    loop {
        // TS ZERONDX (0o55571): store, clamp check on raw A.
        zerondx = wr15(a);
        o.steps += 1;
        let mut skip = 0u32;
        if let Some(c) = ts_ovf(a) { a = c; skip = 1; }
        // CAF ZERO (skipped by an armed clamp)
        if skip == 0 { a = rd15(zero_pool); o.steps += 1; } else { skip = 0; }
        // INDEX L: idx = raw L cell
        let idx = l;
        o.steps += 1;
        // folded TS 0 -> cell (0o54000+idx)&0o1777
        let cell = s15f(0o54000, idx) & 0o1777;
        if let Some(i) = (kbase..kbase + 4).position(|c| (c as u16) == cell) {
            buf[i] = wr15(a);
        }
        o.steps += 1;
        // INCR L (cell 1, non-A/Q arm)
        l = match l { 0o37777 => 0, 0o77777 => 1, v => (v + 1) & 0o77777 };
        o.steps += 1;
        // CCS ZERONDX cell
        let (na, ccs_skip) = ccs97(rd15(zerondx));
        a = na;
        o.steps += 1;
        match ccs_skip {
            0 => { o.steps += 1; continue; }         // unconditional TCF back
            1 => { o.z = 2; o.q = 0o2401; o.steps += 1; } // TC Q ran
            2 => { o.z = 0o2401; }                   // raw land, not entered
            _ => { o.z = 0o2402; }                   // -0 skip-3
        }
        break;
    }
    o.a = a; o.l = l; o.zerondx = zerondx; o.buf = buf;
    o
}

/// Output of [`quadguid98`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quadguid98Out {
    pub a: u16, pub l: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub buf: u16, pub buf1: u16, pub mpac: u16, pub mode: u16,
    /// coefficient cell stores (26D/28D/30D k + fixloc fold); `None` when
    /// the folded address lands in the 0o20..=0o60 special-reg invisible
    /// window.
    pub c32: Option<u16>, pub c34: Option<u16>, pub c36: Option<u16>,
}

/// `QUADGUID` @b0o31 win 0o3066..0o3125 (LUNAR_LANDING_GUIDANCE_EQUATIONS
/// .agc, LUMINARY-ONLY): 32-word fully-linear coefficient chain ending
/// `TC INTPRETX` raw land 0o3636, Q parked 0o3126.  Contains the only live
/// TS-L clamp leg (CS/AD POSMAX leaves A in the 0x4000..0x7FFF band on most
/// seeds: A := 1 and CS L is skipped), `EXT DV TTF/8`, `EXT SQUARE`
/// (MP k=0 self-product), XCH BUF+1, and three `INDEX FIXLOC / TS 2xD`
/// folded stores.
pub fn quadguid98(ttf8: u16, leadtime: u16, posmax: u16, fixloc: u16,
                  buf0: u16, buf10: u16, mpac0: u16, zero_pool: u16)
    -> Quadguid98Out {
    let rd = |w: u16| rd15(w);
    let _ = mpac0;
    let mut o = Quadguid98Out { a: 0, l: 0, z: 0o3636, q: 0o3126, steps: 0,
        buf: buf0, buf1: buf10, mpac: mpac0, mode: 0,
        c32: None, c34: None, c36: None };
    let mut a: u16;
    let mut l: u16 = 0;
    let mut buf = buf0;
    let mut buf1 = buf10;
    // CS TTF/8 / AD LEADTIME / AD POSMAX
    a = !rd(ttf8) & 0xFFFF; o.steps += 1;
    a = s16a(a, rd(leadtime)); o.steps += 1;
    a = s16a(a, rd(posmax)); o.steps += 1;
    // TS L (clamp arms on raw A)
    l = wr15(a);
    let mut skip = false;
    if let Some(c) = ts_ovf(a) { a = c; skip = true; }
    o.steps += 1;
    // CS L (skipped when clamped) / AD L
    if skip { skip = false; } else { a = !rd(l) & 0xFFFF; o.steps += 1; }
    a = s16a(a, rd(l)); o.steps += 1;
    // ZL = LXCH 7: L := C(7) = 0, cell-7 store dead
    l = 0; o.steps += 1;
    // EXTEND / DV TTF/8
    o.steps += 1;
    let (na, nl) = dv89(overflow_correction(a) & 0x7FFF,
                        overflow_correction(l) & 0x7FFF, ttf8 & 0o77777);
    a = na; l = nl; o.steps += 1;
    // TS BUF
    buf = wr15(a); o.steps += 1;
    // EXTEND / SQUARE (MP k=0: multiplicand = read_s15(REG_A))
    o.steps += 1;
    let (na, nl) = mp89(a, overflow_correction(a) & 0x7FFF);
    a = na; l = nl; o.steps += 1;
    // TS BUF+1 / AD BUF / XCH BUF+1 / AD BUF+1 / TS MPAC / AD BUF+1
    buf1 = wr15(a); o.steps += 1;
    a = s16a(a, rd(buf)); o.steps += 1;
    let b1_new = overflow_correction(a) & 0o77777; // XCH: cell := oc(A)
    a = rd(buf1); buf1 = b1_new; o.steps += 1;
    a = s16a(a, rd(buf1)); o.steps += 1;
    o.mpac = wr15(a); o.steps += 1;
    let mut skip21 = false;
    if let Some(c) = ts_ovf(a) { a = c; skip21 = true; }
    if skip21 { } else { a = s16a(a, rd(buf1)); o.steps += 1; }
    // INDEX FIXLOC / TS 26D (folded k 0o32)
    let idx = fixloc;
    o.steps += 1;
    let k32 = s15f(0o54032, idx) & 0o1777;
    if !(0o20..=0o60).contains(&k32) { o.c32 = Some(wr15(a)); }
    o.steps += 1;
    a = s16a(a, rd(buf1)); o.steps += 1;
    // INDEX / TS 28D (0o34)
    o.steps += 1;
    let k34 = s15f(0o54034, idx) & 0o1777;
    if !(0o20..=0o60).contains(&k34) { o.c34 = Some(wr15(a)); }
    o.steps += 1;
    // AD BUF / AD POSMAX / AD BUF+1 / AD BUF+1
    a = s16a(a, rd(buf)); o.steps += 1;
    a = s16a(a, rd(posmax)); o.steps += 1;
    a = s16a(a, rd(buf1)); o.steps += 1;
    a = s16a(a, rd(buf1)); o.steps += 1;
    // INDEX / TS 30D (0o36)
    o.steps += 1;
    let k36 = s15f(0o54036, idx) & 0o1777;
    if !(0o20..=0o60).contains(&k36) { o.c36 = Some(wr15(a)); }
    o.steps += 1;
    // CAF ZERO / TS MODE / TC INTPRETX
    a = rd15(zero_pool); o.steps += 1;
    o.mode = wr15(a); o.steps += 1;
    o.steps += 1;
    o.buf = buf; o.buf1 = buf1;
    o.a = a; o.l = l;
    o
}

/// Output of [`backp98`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backp98Out {
    pub a: u16, pub l: u16, pub z: u16, pub q: u16, pub steps: u32,
    pub jetrate: u16, pub daptemp1: u16, pub daptreg4: u16,
    pub oldxforp: u16, pub trapdp: u16, pub trapdq: u16, pub trapdr: u16,
    pub daptemp2: u16, pub oldyforp: u16, pub omegau: u16, pub omegau1: u16,
}

/// `BACKP` @b0o16 win 0o2316..0o2362 (P-AXIS_RCS_AUTOPILOT.agc,
/// LUMINARY-ONLY): 37-word fully-linear DAP rate-derivation head ending
/// `TC SUBDIVDE+3` raw land 0o2266, Q parked 0o2363.  Every TS input is a
/// CA/CS/MSU/MP se-image, so the TS clamp is structurally unarmed.
/// `w3624` = windowed `1/40` const (live fb0o16 read), `bit14` = pool
/// 0o4736, `nbit14` = fixed bank-3 cell 0o7741 (`-BIT14`).
#[allow(clippy::too_many_arguments)]
pub fn backp98(daptemp1_0: u16, jacc: u16, daptreg4_0: u16, oldxforp_0: u16,
               jetrate_0: u16, trapdp_0: u16, jetrateq: u16, aosqterm: u16,
               trapdq_0: u16, jetrater: u16, aosrterm: u16, trapdr_0: u16,
               daptreg5: u16, oldyforp_0: u16, m11: u16, omegau_0: u16,
               omegau1_0: u16, w3624: u16, bit14: u16, nbit14: u16)
    -> Backp98Out {
    let rd = |w: u16| rd15(w);
    let mut o = Backp98Out { a: 0, l: 0, z: 0o2266, q: 0o2363, steps: 37,
        jetrate: jetrate_0, daptemp1: daptemp1_0, daptreg4: daptreg4_0,
        oldxforp: oldxforp_0, trapdp: trapdp_0, trapdq: trapdq_0,
        trapdr: trapdr_0, daptemp2: 0, oldyforp: oldyforp_0,
        omegau: omegau_0, omegau1: omegau1_0 };
    let mut a = rd(daptemp1_0); o.steps = 1;          // CA DAPTEMP1
    o.steps += 1;                                      // EXTEND
    let (na, nl) = mp89(a, jacc & 0o77777);            // MP 1JACC
    a = na; let mut l = nl; o.steps += 1;
    o.jetrate = wr15(a); o.steps += 1;                 // TS JETRATE
    a = rd(daptreg4_0); o.steps += 1;                  // CA DAPTREG4
    l = wr15(a); o.steps += 1;                         // TS L
    o.steps += 1;                                      // EXTEND
    a = msu15(a, oldxforp_0); o.steps += 1;            // EXT MSU OLDXFORP
    // LXCH OLDXFORP: L (<=0o77777 here) <-> cell through the oc port = swap
    let t = l; l = o.oldxforp; o.oldxforp = t; o.steps += 1;
    o.daptemp1 = wr15(a); o.steps += 1;                // TS DAPTEMP1
    a = rd(w3624); o.steps += 1;                       // CA 1/40 (window)
    o.daptreg4 = wr15(a); o.steps += 1;                // TS DAPTREG4
    a = !rd(o.jetrate) & 0xFFFF; o.steps += 1;         // CS JETRATE
    o.steps += 1;                                      // EXTEND
    let (na, nl) = mp89(a, bit14 & 0o77777);           // MP BIT14
    a = na; l = nl; o.steps += 1;
    // ADS TRAPEDP (end-around, A raw + se cell, store oc)
    let mut r = a as u32 + rd(o.trapdp) as u32;
    if r & 0xFFFF_0000 != 0 { r += 1; }
    a = (r & 0xFFFF) as u16; o.trapdp = overflow_correction(a) & 0o77777;
    o.steps += 1;
    a = rd(jetrateq); o.steps += 1;                    // CA JETRATEQ
    a = s16a(a, rd(aosqterm)); o.steps += 1;           // AD AOSQTERM
    o.steps += 1;                                      // EXTEND
    let (na, nl) = mp89(a, nbit14 & 0o77777);          // MP -BIT14
    a = na; l = nl; o.steps += 1;
    r = a as u32 + rd(o.trapdq) as u32;
    if r & 0xFFFF_0000 != 0 { r += 1; }
    a = (r & 0xFFFF) as u16; o.trapdq = overflow_correction(a) & 0o77777;
    o.steps += 1;
    a = rd(jetrater); o.steps += 1;                    // CA JETRATER
    a = s16a(a, rd(aosrterm)); o.steps += 1;           // AD AOSRTERM
    o.steps += 1;                                      // EXTEND
    let (na, nl) = mp89(a, nbit14 & 0o77777);          // MP -BIT14
    a = na; l = nl; o.steps += 1;
    r = a as u32 + rd(o.trapdr) as u32;
    if r & 0xFFFF_0000 != 0 { r += 1; }
    a = (r & 0xFFFF) as u16; o.trapdr = overflow_correction(a) & 0o77777;
    o.steps += 1;
    a = rd(daptreg5); o.steps += 1;                    // CA DAPTREG5
    l = wr15(a); o.steps += 1;                         // TS L
    o.steps += 1;                                      // EXTEND
    a = msu15(a, oldyforp_0); o.steps += 1;            // EXT MSU OLDYFORP
    let t = l; l = o.oldyforp; o.oldyforp = t; o.steps += 1; // LXCH OLDYFORP
    o.daptemp2 = wr15(a); o.steps += 1;                // TS DAPTEMP2
    o.steps += 1;                                      // EXTEND
    let (na, nl) = mp89(a, m11 & 0o77777);             // MP M11
    a = na; l = nl; o.steps += 1;
    a = s16a(a, rd(o.daptemp1)); o.steps += 1;         // AD DAPTEMP1
    // DXCH 0o3427 -> pair (0o1426, 0o1427): L<->k2 swap, A-side cell := oc(A)
    let t = l; l = o.omegau1; o.omegau1 = t;
    let k1 = rd(o.omegau);
    o.omegau = overflow_correction(a) & 0o77777; a = k1;
    o.steps += 1;
    o.steps += 1;                                      // TC SUBDIVDE+3
    o.a = a; o.l = l;
    o
}
