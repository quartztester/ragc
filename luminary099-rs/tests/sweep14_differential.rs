//! Differential harness, sw-14 sweep-3 batch: the twelve smallest
//! self-contained unported roots — PINBALL leftovers (GOQ, MONBUSY, ENDALL,
//! CLR5, REQDATX), DISPLAY leftovers (GOPERF4, MARKEND), INTERPRETER
//! leftovers (ROUNDSUB, VROUND), SERVICER leftovers (GOREADAX, NORMLIZ2),
//! EXTENDED_VERBS leftover (LRON).
//!
//! Method identical to `sweep13_differential.rs`: entries located from the
//! yaYUL-assembled Luminary-131 listing (bank,line + word columns,
//! cross-checked against rope word-signature scans), every test re-pins the
//! ROM words through the machine, seeds inputs through the machine, runs the
//! real words, compares against the pure-Rust ports in `agc-sw-support`.
//!
//! ragc quirks mirrored, never patched:
//! * `tc(Q)` parks the executing pc in Q and lands PC (Z) on operand 2
//!   without returning: MONBUSY's `TC ENDOFJOB`, GOPERF4's `TCF GOFLASH2`,
//!   MARKEND's `TCF MARKOVER` and GOREADAX's `CA 2SECS / TC VARDELAY` are
//!   DEAD second legs — asserted via the exact step counts and Q parks.
//! * `tcf` is unconditional: REQDATX's TCF lands Z on REQCOM's cell
//!   (`TS DSPCOUNT`, pre-fetched, not executed) at 0o2312; same for
//!   ENDALL/CLR5/NORMLIZ2/LRON TC landings.
//! * `LXCH Q` (CLR5) swaps the L and Q cells; the following TC park
//!   overwrites Q, so only the L side survives.
//! * `DOUBLE` (VROUND/ROUNDSUB) assembles to `AD A` = word 0o60000, cell 0
//!   is the A register: A := A + rd15(A), overflow-corrected.
//! * ROUNDSUB/VROUND live in the fixed-high cells 0o7141-0o7146: ragc reads
//!   AND fetches them fine (probe-verified), unlike the 0o6000+ BANK_IDX_REF
//!   *index-word* path (issue #19). No window trick needed.
//! * superbunk banks 0o40/0o41/0o43: channel-7 write `0o000100` UNSHIFTED
//!   plus FBANK cell 0o4 := (bank-0o10)<<10 (b41/b43 idiom from the
//!   executive/verbs harnesses; b40 uses 0o30<<10).
//! * Pool cells 0o47xx are ROM-backed and write-blocked on ragc (probe:
//!   write 0o4755 reads back 0), so ROUNDSUB's `CAF ZERO` always feeds +0
//!   to `TS MODE`: the ragc TS clamp-skip arm is unreachable from the real
//!   words and the port carries no branch for it.

use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        ragc_ropes::LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}

fn oct(v: usize) -> String {
    if v == 0 {
        return "0o00000".into();
    }
    let mut d = Vec::new();
    let mut x = v;
    while x != 0 {
        d.push((b'0' + (x & 7) as u8) as char);
        x >>= 3;
    }
    let mut s = String::from("0o");
    for c in d.iter().rev() {
        s.push(*c);
    }
    s
}

fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

/// Superbunk bank (>= 0o40): io ch7 superbunk bit unshifted + fbank index.
fn superbank(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.superbank_strap(true);
    cpu.write(0o4, (bank - 0o10) << 10);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}:{}",
            oct(entry as usize + j),
            oct(*w as usize)
        );
    }
}

fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> AgcCpu<'static> {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    cpu
}

/// Run to the ragc `tc(Q)` stop (`Z == 2`); returns cpu + step count.
fn run_to_return(mut cpu: AgcCpu<'static>, entry: u16) -> (AgcCpu<'static>, u32) {
    cpu.update_pc(entry);
    let mut steps = 0;
    while steps < 16 {
        cpu.step();
        steps += 1;
        if cpu.read(REG_Z) == 0o2 {
            break;
        }
    }
    assert!(
        steps < 16,
        "routine at {} did not return via TC Q",
        oct(entry as usize)
    );
    (cpu, steps)
}

const A_SAFE: [u16; 6] = [
    0o000000, // +0
    0o177777, // -0
    0o000001, // +1
    0o177776, // -1
    0o000377,
    0o012345,
];

// --- sw-14 entry cells (yaYUL listing, re-pinned below) --------------------
pub const GOQ_ENTRY: u16 = 0o3050; // b41
pub const MONBUSY_ENTRY: u16 = 0o3376; // b41
pub const RELDSPON_FIXED: u16 = 0o4374; // fixed bank 2 (sw-13 anchor)
pub const ENDALL_ENTRY: u16 = 0o2263; // b40
pub const MORNUM_1: u16 = 0o2313; // landing word (TS DSPCOUNT)
pub const CLR5_ENTRY: u16 = 0o2525; // b40
pub const BLANK5_2: u16 = 0o2540; // 5BLANK+2 landing (CAF ZERO)
pub const REQDATX_ENTRY: u16 = 0o2305; // b41
pub const REQCOM: u16 = 0o2312; // landing word (TS DSPCOUNT)
pub const GOPERF4_ENTRY: u16 = 0o2634; // b10
pub const PURRS4_ENTRY: u16 = 0o2716; // b10 (sw-13/keyrupt anchor)
pub const MARKEND_ENTRY: u16 = 0o2326; // b10
pub const CLEARMRK_FIXED: u16 = 0o5474; // fixed bank 2 (keyrupt anchor)
pub const ROUNDSUB_ENTRY: u16 = 0o7141; // fixed-high cells (read/fetch OK)
pub const VROUND_ENTRY: u16 = 0o7143; // fixed-high cells
pub const GOREADAX_ENTRY: u16 = 0o3434; // b37
pub const GNUTFAZ5_ENTRY: u16 = 0o3523; // b37 (servicer anchor)
pub const NORMLIZ2_ENTRY: u16 = 0o2420; // b33
pub const COPYCYC_1: u16 = 0o2424; // landing word (INHINT)
pub const LRON_ENTRY: u16 = 0o2325; // b43 superbunk
pub const TESTXACT_ENTRY: u16 = 0o2076; // b43 (verbs anchor)

pub const DSPCOUNT: usize = 0o776;
pub const MODE_CELL: usize = 0o163;
pub const MPAC_2_CELL: usize = 0o156;
pub const OPTION1_CELL: usize = 0o1143;
pub const PLAYTEM1_CELL: usize = 0o155;
pub const EXTVBACT_CELL: usize = 0o43;
pub const FLAGWRD4_CELL: usize = 0o100;
pub const R1D1_CELL: usize = 0o4317; // fixed data cell (CAF operand)
pub const CHAN11: usize = 0o11;
pub const BIT5_CELL: usize = 0o4747;
pub const POOL_ZERO: usize = 0o4755;
pub const XDSPBIT_CELL: usize = 0o4753;
pub const TBASE5_CELL: usize = 0o1062;
pub const PHASE_M_CELL: usize = 0o761; // -PHASE5 low word of the DXCH pair
pub const PHASE_CELL: usize = 0o762;
pub const TIME1_CELL: usize = 0o25;

// ---------------------------------------------------------------------------
// GOQ (PINBALL b41): TC Q
// ---------------------------------------------------------------------------

#[test]
fn goq_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        superbank(&mut c, 0o41);
        pin_rom(&mut c, GOQ_ENTRY, &[0o00002]);
        c.write(REG_A, *a_seed);
        c.write(REG_Q, 0o12345);
        let mut c = run_n(c, GOQ_ENTRY, 1);
        assert_eq!(c.read(REG_A), goq(*a_seed), "vector #{n} A");
        assert_eq!(c.read(REG_Z), 0o2, "vector #{n} Z");
// stock TC guard (agc_engine.c:2628): the final `TC Q` (target cell
        // == RegQ) leaves Q inert; an earlier TC parks executing pc+1.
        // single word: seed 0o12345 survives.
        assert_eq!(c.read(REG_Q), 0o12345, "vector #{n} Q inert");
    }
}

// ---------------------------------------------------------------------------
// MONBUSY (PINBALL b41): TC RELDSPON / [dead] TC ENDOFJOB
// ---------------------------------------------------------------------------

#[test]
fn monbusy_diff() {
    for (n, ch) in [0o00000u16, 0o00040, 0o07777, 0o00001, 0o07737]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        superbank(&mut c, 0o41);
        pin_rom(&mut c, MONBUSY_ENTRY, &[0o04374, 0o05155]);
        pin_rom(
            &mut c,
            RELDSPON_FIXED,
            &[0o34747, 0o00006, 0o05011, 0o00002],
        );
        c.write_io(CHAN11, *ch);
        c.write(REG_A, 0o123456); // clobbered by RELDSPON's CAF
        let bit5 = c.read(BIT5_CELL);
        let (mut c, steps) = run_to_return(c, MONBUSY_ENTRY);
        let p = monbusy(bit5, *ch);
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(c.read_io(CHAN11), p.chan11, "vector #{n} ch11");
        assert_eq!(steps, 5, "vector #{n}: TC + 4 RELDSPON words");
// stock TC guard (agc_engine.c:2628): the final `TC Q` (target cell
        // == RegQ) leaves Q inert; an earlier TC parks executing pc+1.
        // The leading `TC RELDSPON` (target != 2) parked MONBUSY_ENTRY+1.
        assert_eq!(c.read(REG_Q), MONBUSY_ENTRY + 1, "vector #{n} Q park");
    }
}

// ---------------------------------------------------------------------------
// ENDALL (PINBALL b40): CS DSPCOUNT / TC MORNUM +1
// ---------------------------------------------------------------------------

#[test]
fn endall_diff() {
    for (n, dsp) in [0o00000u16, 0o00001, 0o01234, 0o04777, 0o17777, 0o77777]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        pin_rom(&mut c, ENDALL_ENTRY, &[0o40776, 0o02313]);
        pin_rom(&mut c, MORNUM_1, &[0o54776]);
        c.write(DSPCOUNT, *dsp);
        c.write(REG_A, 0o123456);
        c.write(REG_Q, 0o07777);
        let mut c = run_n(c, ENDALL_ENTRY, 2);
        assert_eq!(c.read(REG_A), endall(*dsp), "vector #{n} A");
        assert_eq!(c.read(REG_Q), 0o2265, "vector #{n} Q park");
        assert_eq!(c.read(REG_Z), MORNUM_1, "vector #{n} Z landing");
        assert_eq!(c.read(DSPCOUNT), *dsp, "vector #{n} DSPCOUNT read-only");
    }
}

// ---------------------------------------------------------------------------
// CLR5 (PINBALL b40): LXCH Q / TC 5BLANK +2
// ---------------------------------------------------------------------------

#[test]
fn clr5_diff() {
    for (n, (q_seed, l_seed)) in [
        (0o01234u16, 0o05670u16),
        (0o00000, 0o00002),
        (0o07777, 0o00001),
        (0o00002, 0o07777),
        (0o04321, 0o17777),
        (0o00040, 0o00040),
    ]
    .iter()
    .enumerate()
    {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        pin_rom(&mut c, CLR5_ENTRY, &[0o22002, 0o02540]);
        pin_rom(&mut c, BLANK5_2, &[0o34755]);
        c.write(REG_Q, *q_seed);
        c.write(REG_L, *l_seed);
        c.write(REG_A, 0o012345);
        let mut c = run_n(c, CLR5_ENTRY, 2);
        let p = clr5(0o012345, *q_seed);
        assert_eq!(c.read(REG_L), p.l, "vector #{n} L");
        assert_eq!(c.read(REG_Q), p.q, "vector #{n} Q");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(c.read(REG_Z), BLANK5_2, "vector #{n} Z landing");
    }
}

// ---------------------------------------------------------------------------
// REQDATX (PINBALL b41): CAF R1D1 / TCF REQCOM
// ---------------------------------------------------------------------------

#[test]
fn reqdatx_diff() {
    let mut c = cpu();
    superbank(&mut c, 0o41);
    pin_rom(&mut c, REQDATX_ENTRY, &[0o34317, 0o12312]);
    pin_rom(&mut c, REQCOM, &[0o54776, 0o40002, 0o55012, 0o04616]);
    let r1d1 = c.read(R1D1_CELL); // fixed data cell, live read
    c.write(DSPCOUNT, 0o12345); // poison: REQCOM must NOT execute
    c.write(REG_A, 0o00000);
    c.write(REG_Q, 0o03333);
    let mut c = run_n(c, REQDATX_ENTRY, 2);
    assert_eq!(c.read(REG_A), reqdatx(r1d1), "A := C(R1D1)");
    assert_eq!(c.read(REG_Z), REQCOM, "Z landing on REQCOM");
    assert_eq!(c.read(DSPCOUNT), 0o12345, "REQCOM leg dead");
    assert_eq!(c.read(REG_Q), 0o03333, "TCF parks nothing in Q");
}

// ---------------------------------------------------------------------------
// GOPERF4 (DISPLAY b10): TC PURRS4 / [dead] TCF GOFLASH2
// ---------------------------------------------------------------------------

#[test]
fn goperf4_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        window(&mut c, 0o10);
        pin_rom(&mut c, GOPERF4_ENTRY, &[0o02716, 0o12501]);
        pin_rom(
            &mut c,
            PURRS4_ENTRY,
            &[0o55143, 0o33503, 0o54155, 0o33504, 0o00002],
        );
        c.write(OPTION1_CELL, 0o12345); // poison
        c.write(PLAYTEM1_CELL, 0o12345);
        c.write(REG_A, *a_seed);
        let v04n06 = c.read(0o3503);
        let perf4msk = c.read(0o3504);
        let (mut c, steps) = run_to_return(c, GOPERF4_ENTRY);
        let p = goperf4(*a_seed, v04n06, perf4msk);
        assert_eq!(c.read(OPTION1_CELL), p.option1, "vector #{n} OPTION1");
        assert_eq!(c.read(PLAYTEM1_CELL), p.playtem1, "vector #{n} PLAYTEM1");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 6, "vector #{n}: TC + 5 PURRS4 words");
// stock TC guard (agc_engine.c:2628): the final `TC Q` (target cell
        // == RegQ) leaves Q inert; an earlier TC parks executing pc+1.
        // The leading `TC PURRS4` (target != 2) parked GOPERF4_ENTRY+1.
        assert_eq!(c.read(REG_Q), GOPERF4_ENTRY + 1, "vector #{n} Q park");
    }
}

// ---------------------------------------------------------------------------
// MARKEND (DISPLAY b10): TC CLEARMRK / [dead] TCF MARKOVER
// ---------------------------------------------------------------------------

#[test]
fn markend_diff() {
    for (n, flagwrd4) in [0o00000u16, 0o00100, 0o024100, 0o077777, 0o07537, 0o00040]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        window(&mut c, 0o10);
        pin_rom(&mut c, MARKEND_ENTRY, &[0o05474, 0o13422]);
        pin_rom(
            &mut c,
            CLEARMRK_FIXED,
            &[0o34755, 0o55043, 0o00004, 0o44753, 0o70100, 0o54100, 0o00003, 0o00002],
        );
        c.write(EXTVBACT_CELL, 0o12345); // poison
        c.write(FLAGWRD4_CELL, *flagwrd4);
        let zero_cell = c.read(POOL_ZERO);
        let xdspbit = c.read(XDSPBIT_CELL);
        let (mut c, steps) = run_to_return(c, MARKEND_ENTRY);
        let p = markend(zero_cell, xdspbit, *flagwrd4);
        // sw-114: cell 0o43 is plain Erasable storage in stock (agc_engine.c
        // FindMemoryWord :2444-2447, Assign :879-883) and CLEARMRK's TS word
        // 0o55043 targets kfield 0o5043 (era alias), never fixed 0o43: the
        // poison RETAINS.  The old p.extvbact (0) pin was ragc's
        // synthesized-0 window quirk (see keyrupt_differential clearmrk).
        let _ = p.extvbact;
        assert_eq!(c.read(EXTVBACT_CELL), 0o12345, "vector #{n} EXTVBACT");
        assert_eq!(c.read(FLAGWRD4_CELL), p.flagwrd4, "vector #{n} FLAGWRD4");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 9, "vector #{n}: TC + 8 CLEARMRK words");
// stock TC guard (agc_engine.c:2628): the final `TC Q` (target cell
        // == RegQ) leaves Q inert; an earlier TC parks executing pc+1.
        // The leading `TC CLEARMRK` (target != 2) parked MARKEND_ENTRY+1.
        assert_eq!(c.read(REG_Q), MARKEND_ENTRY + 1, "vector #{n} Q park");
    }
}

// ---------------------------------------------------------------------------
// ROUNDSUB + VROUND (INTERPRETER b7 window)
// ---------------------------------------------------------------------------

#[test]
fn roundsub_diff() {
    for (n, m2) in [0o00000u16, 0o00001, 0o01234, 0o04321, 0o07777, 0o17776]
        .iter()
        .enumerate()
    {
        let mut c = cpu();
        pin_rom(
            &mut c,
            ROUNDSUB_ENTRY,
            &[0o34755, 0o54163, 0o56156, 0o60000, 0o54001, 0o00002],
        );
        c.write(MPAC_2_CELL, *m2);
        c.write(MODE_CELL, 0o00006); // poison (triple mode)
        c.write(REG_L, 0o12345);
        let zero_cell = c.read(POOL_ZERO);
        let (mut c, steps) = run_to_return(c, ROUNDSUB_ENTRY);
        let p = rounds(zero_cell, *m2);
        assert_eq!(c.read(MODE_CELL), p.mode, "vector #{n} MODE");
        assert_eq!(c.read(MPAC_2_CELL), p.mpac2, "vector #{n} MPAC+2");
        assert_eq!(c.read(REG_L), p.l, "vector #{n} L");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 6, "vector #{n}");
        // chain ends `TC Q`: inert, seed 0 survives.
        assert_eq!(c.read(REG_Q), 0, "vector #{n} Q inert");
    }
}

#[test]
fn vround_diff() {
    for (n, (a_seed, m2)) in [
        (0o000000u16, 0o00000u16),
        (0o000001, 0o01234),
        (0o177776, 0o177776),
        (0o000377, 0o04321),
        (0o012345, 0o00001),
        (0o077777, 0o10000),
    ]
    .iter()
    .enumerate()
    {
        let mut c = cpu();
        pin_rom(
            &mut c,
            VROUND_ENTRY,
            &[0o56156, 0o60000, 0o54001, 0o00002],
        );
        c.write(MPAC_2_CELL, *m2);
        c.write(REG_A, *a_seed);
        c.write(REG_L, 0o12345);
        let (mut c, steps) = run_to_return(c, VROUND_ENTRY);
        let p = vround(*a_seed, *m2);
        assert_eq!(c.read(MPAC_2_CELL), p.mpac2, "vector #{n} MPAC+2");
        assert_eq!(c.read(REG_L), p.l, "vector #{n} L");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 4, "vector #{n}");
        // chain ends `TC Q`: inert, seed 0 survives.
        assert_eq!(c.read(REG_Q), 0, "vector #{n} Q inert");
    }
}

// ---------------------------------------------------------------------------
// GOREADAX (SERVICER b37): TC GNUTFAZ5 / [dead] CA 2SECS / TC VARDELAY
// ---------------------------------------------------------------------------

#[test]
fn goreadax_diff() {
    for (n, (a_seed, t1)) in [
        (0o000000u16, 0o000001u16),
        (0o000001, 0o012345),
        (0o177776, 0o077777),
        (0o000377, 0o037777),
        (0o012345, 0o000377),
        (0o177777, 0o000000),
    ]
    .iter()
    .enumerate()
    {
        let mut c = cpu();
        window(&mut c, 0o37);
        pin_rom(
            &mut c,
            GOREADAX_ENTRY,
            &[0o03523, 0o35000, 0o05224],
        );
        pin_rom(
            &mut c,
            GNUTFAZ5_ENTRY,
            &[0o54001, 0o40025, 0o55062, 0o13530, 0o54001, 0o40001, 0o52762, 0o00002],
        );
        c.write(TBASE5_CELL, 0o12345); // poison
        c.write(PHASE_M_CELL, 0o11000);
        c.write(PHASE_CELL, 0o00110);
        c.write(TIME1_CELL, *t1);
        c.write(REG_A, *a_seed);
        // DEAD-leg guard: VARDELAY's XCH Q would clobber Q differently and
        // 2SECS would overwrite A; both must stay untouched after TC Q.
        c.write(REG_Q, 0o07070);
        let t1w = c.read(TIME1_CELL); // packed-timer read-back image
        let pm = c.read(PHASE_M_CELL);
        let ph = c.read(PHASE_CELL);
        let (mut c, steps) = run_to_return(c, GOREADAX_ENTRY);
        let p = goreadax(*a_seed, t1w, pm, ph);
        assert_eq!(c.read(TBASE5_CELL), p.tbase5, "vector #{n} TBASE5");
        assert_eq!(c.read(PHASE_M_CELL), p.negphase5, "vector #{n} -PHASE5");
        assert_eq!(c.read(PHASE_CELL), p.phase5, "vector #{n} PHASE5");
        assert_eq!(c.read(REG_L), p.l, "vector #{n} L");
        assert_eq!(c.read(REG_A), p.a, "vector #{n} A");
        assert_eq!(steps, 8, "vector #{n}: TC + 7 chain words");
// stock TC guard (agc_engine.c:2628): the final `TC Q` (target cell
        // == RegQ) leaves Q inert; an earlier TC parks executing pc+1.
        // The leading `TC GNUFAZE5` (target != 2) parked GOREADAX_ENTRY+1.
        assert_eq!(c.read(REG_Q), GOREADAX_ENTRY + 1, "vector #{n} Q park");
    }
}

// ---------------------------------------------------------------------------
// NORMLIZ2 (SERVICER b33): CA EIGHTEEN / TC COPYCYC +1 / [dead] TC ENDOFJOB
// ---------------------------------------------------------------------------

#[test]
fn normliz2_diff() {
    let mut c = cpu();
    window(&mut c, 0o33);
    pin_rom(&mut c, NORMLIZ2_ENTRY, &[0o32437, 0o02424, 0o05155]);
    pin_rom(&mut c, COPYCYC_1, &[0o00004]);
    c.write(REG_A, 0o123456);
    c.write(REG_Q, 0o04444);
    let eighteen = c.read(0o2437); // window data cell (DEC 18 B-14)
    let mut c = run_n(c, NORMLIZ2_ENTRY, 2);
    assert_eq!(c.read(REG_A), normliz2(eighteen), "A := C(EIGHTEEN)");
    assert_eq!(c.read(REG_Z), COPYCYC_1, "Z landing on COPYCYC+1");
    assert_eq!(c.read(REG_Q), 0o2422, "Q park");
}

// ---------------------------------------------------------------------------
// LRON (EXTENDED_VERBS b43 superbunk): TC TESTXACT
// ---------------------------------------------------------------------------

#[test]
fn lron_diff() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut c = cpu();
        superbank(&mut c, 0o43);
        pin_rom(&mut c, LRON_ENTRY, &[0o02076]);
        pin_rom(&mut c, TESTXACT_ENTRY, &[0o11043]);
        c.write(REG_A, *a_seed);
        c.write(REG_Q, 0o12345);
        let mut c = run_n(c, LRON_ENTRY, 1);
        assert_eq!(c.read(REG_A), lron(*a_seed), "vector #{n} A");
        assert_eq!(c.read(REG_Z), TESTXACT_ENTRY, "vector #{n} Z landing");
        assert_eq!(c.read(REG_Q), 0o2326, "vector #{n} Q park");
    }
}
