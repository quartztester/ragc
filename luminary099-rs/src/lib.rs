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
pub use agc_sw_support::{
    kilmonon, lastchg, lodsampt, makecadr, marktype, noullage, onullage, setebank, setncadr,
    zaptj, zeroicdu, KilmononOut, LastchgOut, LodsamptOut, MakecadrOut, MarktypeOut, NoullageOut,
    OnullageOut, SetebankOut, SetncadrOut, ZaptjOut, ZeroicduOut,
};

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

    // --- Small-root entries in the ragc LUMINARY131 rope, located by
    // instruction-pattern scan of the rope binary itself (word =
    // be_u16 >> 1, 36 rows in binsource order 2,3,0,1,4..35; anchor:
    // LODSAMPT [00006,30025,52014,00002] at row0 +0o400 == 0o4400, as the
    // uptime harness uses). Addressing per mem::read: binsource bank 2
    // (row BANK_IDX_REF[2] = 0) is the fixed-visible bank, entry =
    // 0o4000+off; every other bank B is entered through the FBANK window:
    // entry = 0o2000+off with cell 0o4 written B<<10 before the first step
    // (both fetch and operand reads then hit the same row; the raw
    // 0o6000+ "banked" path disagrees with AgcRom's row permutation, so it
    // is never used). None of the windowed routines writes cell 0o4 before
    // its last fetch. Each entry's ROM words are re-asserted at run time by
    // the differential tests. Regenerate with scripts/rom_locate.py.

    /// `ZEROICDU` @0o5457 (fixed, bank 2 +0o1457): [34755,54032,54033,54034,00002] — unique.
    pub const ZEROICDU: u16 = 0o5457;
    pub const CDUX: usize = 0o32;
    /// `SETNCADR` @0o4303 (fixed, bank 2 +0o303): [55016,54003,74357,65007,54145,00002] — unique.
    pub const SETNCADR: u16 = 0o4303;
    pub const NOUNCADR: usize = 0o1016;
    /// Cell target of `TS NOUNADD`: word 54145, stores mask to `k & 0o1777`.
    pub const NOUNADD: usize = 0o145;
    pub const EBANK_CELL: usize = 0o3;
    pub const LOW8_CELL: usize = 0o4357;
    pub const OCT1400_CELL: usize = 0o5007;
    /// `SETEBANK` @0o4313 (fixed, bank 2 +0o313): [54003,74357,65007,00002] — unique.
    pub const SETEBANK: u16 = 0o4313;
    /// `MAKECADR` @0o4645 (fixed, bank 2 +0o645): [35012,70133,60134,00002] — unique.
    pub const MAKECADR: u16 = 0o4645;
    pub const LOW10_CELL: usize = 0o5012;
    pub const BUF2: usize = 0o133;
    pub const BUF2_1: usize = 0o134;
    /// `NOULLAGE` @0o2657 / `ONULLAGE` @0o2663 (FBANK window 0o36, binsource
    /// bank 0o36 copy pair, the BURN-module originals; NOULLAGE has 3 other
    /// same-shape copies for other DAPBOOLS instances, ONULLAGE 1 — this
    /// pair is the one whose operands agree with the .agc adjacency).
    pub const NOULLAGE: u16 = 0o2657;
    pub const NOULLAGE_BANK: u16 = 0o36;
    pub const ONULLAGE: u16 = 0o2663;
    pub const ULLAGER_CELL: usize = 0o4746;
    pub const DAPBOOLS: usize = 0o111;
    /// `LASTCHG` @0o3174 (FBANK window 0o17): [40000,64754,55470,00002] —
    /// CS A + AD pool-NEG0 makes it unique among the shape matches.
    pub const LASTCHG: u16 = 0o3174;
    pub const LASTCHG_BANK: u16 = 0o17;
    pub const NEG0_CELL: usize = 0o4754;
    pub const ZERO_CELL: usize = 0o4755;
    pub const T6FURTHA: usize = 0o1470;
    /// `ZAPTJ` @0o3676 (FBANK window 0o21): [34755,51505,55525,00002] (the
    /// other shape hit is a coincidental fixed-bank-3 sequence; only this
    /// one has CAF ZERO + INDEX + TS, matching the .agc).
    pub const ZAPTJ: u16 = 0o3676;
    pub const ZAPTJ_BANK: u16 = 0o21;
    pub const AXISCTR: usize = 0o1505;
    pub const TJU_BASE: usize = 0o1525;
    /// `KILMONON` @0o4204 (fixed, bank 2 +0o204): [34735,55020,00002] — CAF
    /// BIT15 (pool 0o4735, anchored: BIT6=0o4746 from ONULLAGE, NEG0=0o4754,
    /// ZERO=0o4755) + TS MONSAVE1 (0o1020 = NOUNCADR+2 per ERASABLE
    /// adjacency). The other CAF-BIT15/TS/TCQ shape hit (bank 0o17) stores
    /// 0o1740: different tag.
    pub const KILMONON: u16 = 0o4204;
    pub const BIT15_CELL: usize = 0o4735;
    pub const MONSAVE1: usize = 0o1020;
    /// `MARKTYPE` @0o2513 (FBANK window 0o7): [40104,74744,10000,24002,00002].
    /// A word-identical copy lives at window +0o670 with FBANK=0o24 (bank
    /// 0o24); other shape hits differ in operands. MASK operand 0o4744 =
    /// pool BIT8, CS operand 0o104 = FLAGWRD8, agreeing across both copies.
    pub const MARKTYPE: u16 = 0o2513;
    pub const MARKTYPE_BANK: u16 = 0o7;
    pub const FLAGWRD8: usize = 0o104;
    pub const BIT8_CELL: usize = 0o4744;
}
