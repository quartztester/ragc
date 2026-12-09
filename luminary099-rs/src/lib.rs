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
    abrtjadr, arg90, ascterm3, badend, blanket, checkin, chkmintj, clearmrk, cluplock, comfail3,
    copytogo,
    copypacs, decqtimr, decrtimr, defunct, downgts, endout, fcompset, goanidle, godsp2, ignite1,
    immedret, isitn00,
    isitprio, keycom, keyrupt1, linuschr, loaditis, markover, markret, marsleep, minus_qmin,
    minus_xmin,
    endsums, maxjets, negshaft, nodvmon1, nv50dsp, nvdsp1, plus_qmin, plus_xmin, posthrst,
    oktoent, perfchek, plus_rmin, polley, pos2chk, prio12, proceed, purrs4, rest, s15_idx,
    skipadd, spcos,
    spt, spt_tail, brspot1, spsin, stor2nd, tcfindvc, termate, timechek, tmfail2, unsetr1, upok,
    radlites, uprupt, uptest, v50paste, verifymk, vlight,
    usegts, witchone, xchtoend, xchnyloc, zerodata,
    Arg90Out, BlanketOut, ClearmrkOut, CluplockOut, CopytogoOut, CopypacsOut, EndoutOut,
    GoanidleOut, Isitn00Out, KeycomOut, Keyrupt1Out, KilmononOut, LastchgOut, LinuschrOut,
    LodsamptOut, MakecadrOut, MarkoverOut, MarkretOut, MarktypeOut, NoullageOut, NormretOut,
    OnullageOut, PolleyOut, Purrs4Out, SetebankOut, SetncadrOut, SkipaddOut, SptOut, Stor2ndOut,
    TimechekOut, Tmfail2Out, TsTcfOut, Unsetr1Out, UpokOut, UpruptOut, UptestOut, WitchoneOut,
    PosthrstOut, RadlitesOut, VerifymkOut, VlightOut,
    XchtoendOut,
    ZaptjOut, ZeroicduOut,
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
    /// Z / PC register cell (ragc `REG_PC` = 0o5).
    pub const REG_Z: usize = 0o05;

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

    // --- KEYRUPT,UPRUPT.agc + DISPLAY_INTERFACE_ROUTINES.agc batch (branch
    // sw-3-keyrupt). Entries located by rope word-signature scan and pinned
    // again at run time by tests/keyrupt_differential.rs. All fixed-bank
    // entries are 0o4000+off in binsource bank 2; windowed entries need the
    // FBANK cell (0o4) written to bank<<10 first.

    /// `PURRS4` @0o2716 (window 0o10): [55143,33503,54155,33504,00002].
    pub const PURRS4: u16 = 0o2716;
    pub const DISPLAY_BANK: u16 = 0o10;
    pub const OPTION1: usize = 0o1143;
    pub const PLAYTEM1: usize = 0o155;
    /// `SKIPADD` @0o2751 (window 0o10): [30155,50164,54367,13232] + RELINTQ.
    pub const SKIPADD: u16 = 0o2751;
    pub const COPINDEX: usize = 0o164; // = LOC
    pub const NVWORD_BASE: usize = 0o367;
    /// `COPYTOGO` @0o2416 / `COPYPACS` @0o2420 (window 0o10):
    /// [30165,54156 | 50164,33532,54162,50164,31067,54160,54003,00002].
    pub const COPYTOGO: u16 = 0o2416;
    pub const COPYPACS: u16 = 0o2420;
    pub const MPAC2SAV: usize = 0o165;
    pub const MPAC_2: usize = 0o156;
    pub const GENMASK: usize = 0o162;
    pub const TEMPOR2: usize = 0o160;
    /// Indexed `CA EBANKSAV` word base (cell = word + C(COPINDEX)).
    pub const EBANKSAV_WORD: u16 = 0o31067;
    /// Indexed `CAF PRIOOCT` word base.
    pub const PRIOOCT_WORD: u16 = 0o33532;
    /// `XCHTOEND` @0o3223 / `XCHNYLOC` @0o3224 (window 0o10):
    /// [34217,56064,000006,63232,56064,50064,54164] + RELINTQ [00003,00002].
    pub const XCHTOEND: u16 = 0o3223;
    pub const XCHNYLOC: u16 = 0o3224;
    pub const LOCCTR: usize = 0o64;
    /// `WITCHONE` @0o3206 (window 0o10):
    /// [44747,000006,003011,30100,73517,10000,34753,54001,34755,50001,57041,000004,000002].
    pub const WITCHONE: u16 = 0o3206;
    pub const FLAGWRD4: usize = 0o100;
    pub const CADRSTOR: usize = 0o1041;
    /// `BLANKET` @0o5464 (fixed, bank 2 +0o1464):
    /// [54162,40160,70162,50161,26160,00002].
    pub const BLANKET: u16 = 0o5464;
    pub const PLAYTEM4: usize = 0o160;
    pub const OUTHERE: usize = 0o161; // = MPAC + 5
    /// `CLEARMRK` @0o5474 (fixed, bank 2 +0o1474):
    /// [34755,55043,000004,44753,70100,54100,000003,000002].
    pub const CLEARMRK: u16 = 0o5474;
    pub const EXTVBACT: usize = 0o43;

    /// KEYRUPT/UPRUPT window bank (`BANK 4` per the module adjacency).
    pub const KEYRUPT_BANK: u16 = 0o4;
    /// `KEYRUPT1` @0o3253 (window 4): [54016,56002,54012,004400,34346,000006,2015].
    pub const KEYRUPT1: u16 = 0o3253;
    pub const BANKRUPT: usize = 0o16;
    pub const QRUPT: usize = 0o12;
    /// `KEYCOM` @0o3262 (window 4): [54073,40101,74735,26101].
    pub const KEYCOM: u16 = 0o3262;
    pub const RUPTREG4: usize = 0o73;
    pub const FLAGWRD5: usize = 0o101;
    /// `ACCEPTUP` @0o3266 (CAF CHRPRIO leg only; NOVAC deferred).
    pub const ACCEPTUP: u16 = 0o3266;
    /// `UPOK` @0o3327 (window 4): [43356,60073,000006,13340,34750,70103,10000,005270,003266].
    pub const UPOK: u16 = 0o3327;
    /// `CLUPLOCK` @0o3340 (window 4): [44750,70103,54103,003266].
    pub const CLUPLOCK: u16 = 0o3340;
    /// `TMFAIL2` @0o3344 (window 4): [40103,74750,26103,005270].
    pub const TMFAIL2: u16 = 0o3344;
    /// `UPTEST` @0o3350 (window 4): [60073,10000,003344,077740,003344,000002].
    pub const UPTEST: u16 = 0o3350;
    /// `UPRUPT` @0o3276 (window 4):
    /// [54016,56002,54012,004400,34755,56045,54073,34751,000006,005011].
    pub const UPRUPT: u16 = 0o3276;
    pub const INLINK_CELL: usize = 0o45;
    pub const UPLOCBIT_CELL: usize = 0o4750;
    pub const BIT3_CELL: usize = 0o4751;

    // --- SINGLE_PRECISION_SUBROUTINES.agc (fixed bank 2, entries 0o4000+off;
    // located by word-signature scan of the rope: SPCOS-head chain
    // [64736,55075,15036,41075] unique in bank 2, POLLEY arithmetic chain
    // [000006,7xxxx,54xxx,...] unique). Regenerate: scripts/rom_locate.py.
    /// `SPCOS` @0o5032 (fixed, bank 2 +0o1032): AD HALF onward.
    pub const SPCOS: u16 = 0o5032;
    /// `SPSIN` @0o5033: `TS TEMK / TCF SPT / ...`.
    pub const SPSIN: u16 = 0o5033;
    /// `SPT` @0o5036 (`DOUBLE` = `AD 0`, `TS TEMK`, `TCF POLLEY`).
    pub const SPT: u16 = 0o5036;
    /// SPT tail leg @0o5041 (`XCH TEMK / INDEX TEMK / AD LIMITS / COM /
    /// AD TEMK / TS TEMK / TCF POLLEY`) — mid-routine differential entry.
    pub const SPT_TAIL: u16 = 0o5041;
    /// `POLLEY` @0o5051:
    /// [000006,71075,55076,000006,75005,67742,000006,71076,67722,000006,71075,20001,55075,000002].
    pub const POLLEY: u16 = 0o5051;
    /// `ARG90` @0o5067: [50000,44734,000002].
    pub const ARG90: u16 = 0o5067;
    /// Erasable cells (RAM-visible at the raw index; < 0o1400 = no EBANK).
    pub const TEMK: usize = 0o1075;
    pub const SQ_CELL: usize = 0o1076;
    /// Fixed-bank-2 pool cells: HALF, LIMITS (=NEG1/2), C5/2, C3/2, C1/2.
    pub const HALF_CELL: usize = 0o4736;
    pub const LIMITS_CELL: usize = 0o4734;
    pub const C52_CELL: usize = 0o5005;
    pub const C32_CELL: usize = 0o7742;
    pub const C12_CELL: usize = 0o7722;

    // --- DISPLAY_INTERFACE_ROUTINES.agc, second wave (branch sw-5-display).
    // Window 0o10 entries pinned from the decoded bank-10 rope
    // (scripts/dump_bank.py); fixed-visible pool/data cells read live off
    // the bank-2 fixed map. Tests: tests/display_differential.rs.

    // Label entries (window 0o10).
    /// `NVDSP1` @0o3120: [64753,44155].
    pub const NVDSP1: u16 = 0o3120;
    /// `NV50DSP` @0o3121: [44155].
    pub const NV50DSP: u16 = 0o3121;
    /// `PERFCHEK` @0o3136: [34747,70160,10000,13164].
    pub const PERFCHEK: u16 = 0o3136;
    /// `GOANIDLE` @0o3142: [34750,70160,10000,13261,40160,74746,10000,
    /// 13156,50164,30372,54157,13354].
    pub const GOANIDLE: u16 = 0o3142;
    /// `ISITN00` @0o3156: [50164,30367,76077,00006,13261,15155].
    pub const ISITN00: u16 = 0o3156;
    /// `1STOR2ND` @0o3164: [30160,74737,10000,13142,34737,50164,27067,
    /// 22007,00006,62441,74740,00006,13204,41066,63542,13121].
    pub const STOR2ND: u16 = 0o3164;
    /// `V50PASTE` @0o3204: [33501,13121].
    pub const V50PASTE: u16 = 0o3204;
    /// `ISITPRIO` @0o3241: [30100,73267,00006,12576,15155].
    pub const ISITPRIO: u16 = 0o3241;
    /// `REST` @0o3246: [11041,15155,13252,15155].
    pub const REST_ENTRY: u16 = 0o3246;
    /// `OKTOENT` @0o3312: [34752] + ENDOUT body.
    pub const OKTOENT: u16 = 0o3312;
    /// `ENDOUT` @0o3313: [54161,30100,74101,10000,13322,13430,13414].
    pub const ENDOUT: u16 = 0o3313;
    /// `TIMECHEK` @0o3322: [40025,61164,10000,40000,67734,64753,63571,
    /// 00006,62545,13430].
    pub const TIMECHEK: u16 = 0o3322;
    /// `MARKRET` @0o3414: [46245,70100,00004,54100,00003,13336].
    pub const MARKRET: u16 = 0o3414;
    /// `PROCEED` @0o3412: [34753,13313].
    pub const PROCEED: u16 = 0o3412;
    /// `MARKOVER` @0o3422: [37752,54161,30100,74355,10000,13062].
    pub const MARKOVER: u16 = 0o3422;
    /// `NORMRET` @0o3430: [30100,73525,10000,13024,30100,73526,10000,
    /// 13334,31071,74771,10000,13336,30371,00006,13336,35025,00004,5072].
    pub const NORMRET: u16 = 0o3430;
    /// `MARSLEEP` @0o3455: [30100,73525,10000,15155,12755].
    pub const MARSLEEP: u16 = 0o3455;
    /// `LOADITIS` @0o3462: [50157,30367,76077,40000,60155,00006,13312,13051].
    pub const LOADITIS: u16 = 0o3462;
    /// `UNSETR1` @0o3361: [50164,44751,71073,55073,34755,44727].
    pub const UNSETR1: u16 = 0o3361;
    /// `IMMEDRET` @0o3370: [50164,60372,14640].
    pub const IMMEDRET: u16 = 0o3370;
    /// `TERMATE` @0o3373: [34755,13313].
    pub const TERMATE: u16 = 0o3373;
    /// `LINUSCHR` @0o3375: [40160,74736,10000,16742,40157,50164,60372,
    /// 00006,13407,00002,11011,05155,00002] (through the DSPLOCK tail).
    pub const LINUSCHR: u16 = 0o3375;

    // Operands / state cells.
    pub const ONE_CELL: usize = 0o4753;
    pub const TWO_CELL: usize = 0o4752;
    pub const SIX_CELL: usize = 0o6245;
    pub const MINUS1_CELL: usize = 0o7752;
    pub const OCT60000_CELL: usize = 0o4101;
    pub const BITS5_11_CELL: usize = 0o3525;
    pub const BITS4_10_CELL: usize = 0o3526;
    pub const OCT50_CELL: usize = 0o4771;
    pub const ITISMASK_CELL: usize = 0o3267;
    pub const LOW7_CELL: usize = 0o6077;
    pub const BIT5_CELL: usize = 0o4747;
    pub const BIT6_CELL: usize = 0o4746;
    pub const BIT13_CELL: usize = 0o4737;
    pub const BIT12_CELL: usize = 0o4740;
    /// BIT14 (pool alias of HALF_CELL).
    pub const BIT14_CELL: usize = 0o4736;
    pub const PRIO30_CELL: usize = 0o4355;
    pub const PRIO15_CELL: usize = 0o5025;
    pub const OCT37776_CELL: usize = 0o7734;
    pub const M2SEC_CELL: usize = 0o3571;
    pub const V50N00_CELL: usize = 0o3501;
    pub const V97N00_CELL: usize = 0o3542;
    pub const PRIOTIME: usize = 0o1164;
    pub const CADRFLSH: usize = 0o372;
    /// `COPMPAC` = `PLAYTEM3` (MPAC+3).
    pub const COPMPAC: usize = 0o157;
    /// `NOUNREG` (MPAC+1; PURRS4's PLAYTEM1 cell).
    pub const NOUNREG: usize = 0o155;
    pub const EBANKTEM: usize = 0o1071;
    pub const NVSAVE: usize = 0o371;
    pub const NVWORD1: usize = 0o1066;
    pub const DSPFLG: usize = 0o1067;
    pub const R1SAVE: usize = 0o1073;
    pub const DSPLOCK: usize = 0o1011;

    // --- WAITLIST/PINBALL executive queue-plumbing batch (branch sw-7b).
    // Entries pinned by rope decode + live traces (tests/
    // executive_differential.rs). KILLMON/MONREQ live in FBANK window 0o41
    // (binsource row 33) reached ONLY with the superbank I/O write
    // (channel 0o07, bit 0o100 UNSHIFTED) + FBANK cell 0o4 = 0o31 << 10.
    /// `MONREQ` @b41 0o3322: [004400,011020,003330,003330,003341,003341,033345,005203].
    pub const MONREQ: u16 = 0o3322;
    /// `KILLMON` @b41 0o3341: [034755,055017,055020,005261].
    pub const KILLMON: u16 = 0o3341;
    /// Constant-pool `MONDEL` (OCT 144) visible through the b41 window.
    pub const MONDEL_CELL: usize = 0o3345;
    /// `WAITLIST` root @fixed 0o5203: [000004,056002,054061,000006,050061,030001,054063].
    pub const WAITLIST: u16 = 0o5203;
    /// `DLY2` @fixed 0o5212: [035220,056006,013232] (TCF WAIT2 -> 0o3232).
    pub const DLY2: u16 = 0o5212;
    /// `FIXDELAY` @fixed 0o5221: [050002,030000,024002] then VARDELAY.
    pub const FIXDELAY: u16 = 0o5221;
    /// `VARDELAY` @fixed 0o5224: [056002,054063,030006,000006,004007,054001,035235,054061,015212].
    pub const VARDELAY: u16 = 0o5224;
    /// `TASKOVER` @fixed 0o5261 (CCS RUPTAGN legs + RESUME tail).
    pub const TASKOVER: u16 = 0o5261;
    /// Erasable cells of the batch.
    // branch sw-8-executive2: WAITLIST/EXECUTIVE second wave (comments stripped)
    pub const TWIDDLE: u16 = 0o5173; // fixed bank 2
    pub const SUPDXCHZ: u16 = 0o5165; // fixed bank 2
    pub const ENDOFJOB: u16 = 0o5155; // fixed bank 2
    pub const ENDFIND: u16 = 0o5160; // fixed bank 2
    pub const SVCT3X: u16 = 0o5256; // fixed bank 2
    pub const GETCADR: u16 = 0o3510; // window bank 01
    pub const LONGPOOH: u16 = 0o3522; // window bank 01
    pub const WAITPOOH: u16 = 0o3524; // window bank 01
    pub const SETLOC: u16 = 0o2662; // window bank 01

    pub const WAITEXIT: usize = 0o61;
    pub const WAITADR: usize = 0o63;
    pub const BBANK: usize = 0o6;
    // BANKRUPT (0o16) and QRUPT (0o12) consts exist from the KEYRUPT batch.
    pub const ZRUPT: usize = 0o15;
    pub const ARUPT: usize = 0o10;
    pub const ARUPT_1: usize = 0o11;
    pub const WAITBB_CELL: usize = 0o5220;
    pub const DELAYEX_CELL: usize = 0o5235;
    pub const RUPTAGN: usize = 0o332;
    pub const MONSAVE: usize = 0o1017;
    // MONSAVE1 (0o1020) const exists from the earlier batch.
    pub const ZERO_POOL: usize = 0o0755;
    pub const WAIT2: u16 = 0o3232;
    // branch sw-10-executive3 third wave (WAITLIST.agc list machine).
    pub const WTLST4: u16 = 0o3261; // window bank 01
    pub const WTLST5: u16 = 0o3311; // window bank 01
    pub const WTABORT: u16 = 0o3364; // window bank 01
    pub const FILLED: u16 = 0o3372; // window bank 01
    pub const WTLST2: u16 = 0o3375; // window bank 01
    pub const T3RUPT: u16 = 0o3410; // window bank 01
    pub const T3RUPT2: u16 = 0o3415; // window bank 01
    pub const LNGCALL2: u16 = 0o3453; // window bank 01
    pub const LONGCYCL: u16 = 0o3467; // window bank 01 (entry = EXTEND word)
    pub const LASTTIME: u16 = 0o3502; // window bank 01
    pub const LONGRTRN: u16 = 0o3507; // window bank 01
    pub const MUCHTIME: u16 = 0o3512; // window bank 01
    pub const LVWTLIST: u16 = 0o5215; // fixed bank 2
    pub const WAITTEMP: usize = 0o64;
    pub const WAITBANK: usize = 0o62; // == WAITEXIT+1 (DXCH hi half)
    pub const TIME3: usize = 0o26;
    pub const LST1: usize = 0o1400;
    pub const LST2: usize = 0o1410;
    pub const LONGTIME: usize = 0o1152;
    pub const LONGEXIT: usize = 0o1434;
    pub const ENDTASK_CELL: usize = 0o5236;
    // branch sw-11-verbs (EXTENDED_VERBS.agc, superbunk bank 0o43 window).
    pub const TESTXACT: u16 = 0o2076; // window b43 (SETXTACT = +5, tail = +0o15)
    pub const ALMEND: u16 = 0o2116; // window b43 (TC FALTON)
    pub const GOPIN: u16 = 0o2117; // window b43 (TC POSTJUMP)
    pub const CHKPOOH: u16 = 0o2121; // window b43
    pub const OPINERT: u16 = 0o2203; // window b43
    pub const CKMODCAD: u16 = 0o2436; // window b43
    pub const RDRUSECK: u16 = 0o2700; // window b43
    pub const CHECKRR: u16 = 0o2720; // window b43
    pub const EXTVBACT_CELL: usize = 0o1043;
    pub const XVERB_NOUNREG: usize = 0o1001; // AD NOUNREG operand cell
    pub const MODREG_CELL: usize = 0o1010;
    pub const MODECADR: usize = 0o1301;
    pub const NEWJOB_CELL: usize = 0o67;
    pub const MPAC1_CELL: usize = 0o155; // TS MPAC+1 store cell
    pub const FLAGWRD1: usize = 0o75;
    pub const FLAGWRD3: usize = 0o77;

    // sw-12 batch (branch sw-12-sweep), located by word-pattern scan of the
    // rope (see executive/verbs/servicer_differential.rs sw-12 sections).
    /// `DELAYEX` @fixed 0o5235: `TCF TASKOVER-2` (word 0o15257).
    pub const DELAYEX: u16 = 0o5235;
    /// `NOQRSM` @fixed 0o5272: `CA BANKRUPT / XCH BBANK`.
    pub const NOQRSM: u16 = 0o5272;
    /// `NOQBRSM` @fixed 0o5274: `DXCH ARUPT / RELINT / RESUME`.
    pub const NOQBRSM: u16 = 0o5274;
    /// `SPVACIN` @fixed 0o5112.
    pub const SPVACIN: u16 = 0o5112;
    /// `SPVAC` @fixed 0o5116.
    pub const SPVAC: u16 = 0o5116;
    /// `CHANG1` @fixed 0o5122.
    pub const CHANG1: u16 = 0o5122;
    pub const NEWLOC: usize = 0o65;
    pub const EXECBANK_CELL: usize = 0o5163; // fixed CONSTANT word (0o2602)
    pub const NEG2_CELL: usize = 0o7751; // fixed CONSTANT word (-2)
    pub const FBANK_CELL: usize = 0o4;
    pub const EB_CELL: usize = 0o3;
    /// `FORCEONE` @bank 0o20 window 0o2034 (EXTENDED_VERBS.agc).
    pub const FORCEONE: u16 = 0o2034;
    pub const FORCEONE_BANK: u16 = 0o20;
    pub const MSKDATR1_CELL: usize = 0o2021; // window boundary word
    pub const DAPDATR1: usize = 0o1340;
    /// `PIPSDONE` @bank 0o37 window 0o3447 (SERVICER.agc).
    pub const PIPSDONE: u16 = 0o3447;
    /// `MAKEACCS` @bank 0o37 window 0o3513 (SERVICER.agc).
    pub const MAKEACCS: u16 = 0o3513;
    pub const POOL_FOUR: usize = 0o4751;
    pub const POOL_FIVE: usize = 0o4756;
    pub const FLAGWRD7: usize = 0o103;
    pub const FLGWRD11: usize = 0o107;
}
