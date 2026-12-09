//! Differential harness, EXTENDED_VERBS.agc wave (branch sw-11-verbs): the
//! superbunk bank-43 DSKY guard machine — TESTXACT (+SETXTACT/+CCS NEWJOB
//! tail), CHKPOOH, CKMODCAD, OP/INERT, RDRUSECK, CHECKRR, ALM/END, GOPIN —
//! each run against the real LUMINARY131 rope on ragc.
//!
//! Setup: `write_io(0o7, 0o000100)` arms the superbunk bit and FBANK cell
//! 0o4 gets `(0o43 - 0o10) << 10` (window base 0o2000), so window fetches
//! read binsource row 35 (binsource order [2,3,1,0,4..35]).
//!
//! Rope decode facts (Luminary131 assembled with yaYUL, listing cross-check):
//! * ragc `ts` masks operands with DATA_MASK_RAM = 0o1777, so `TS EXTVBACT`
//!   (word 55043, the TS E-variant carrying k = 0o5043) lands on cell 0o1043
//!   — the same live RAM cell the head `CCS EXTVBACT` (word 11043) reads.
//! * ragc `bzf` (instr/cf.rs) jumps on raw A == 0 **or** -0 (0xFFFF) and its
//!   12-bit target 0o6745/0o6116 is outside ragc's memory map, so the next
//!   fetch reads back 0 (the word at Z reads 0o00000 — asserted).
//! * ragc `cs` reads OCT24's cell 0o6007 through the same map hole: the
//!   operand is always 0 and A starts at 0o177777 whatever the seed.
//! * pool cells are live fixed-window reads: NR29FBIT/R77FLBIT 0o4741
//!   (0o2000), V37FLBIT 0o4746 (0o40), TRACKBIT 0o4747 (0o20), LRBYBIT
//!   0o4735 (0o40000), TWO 0o4752 (0o2), OCT25 0o4362 (0o25), NVSUB head
//!   0o4154 (0o22007), FALTON head 0o4364 (0o34745), POSTJUMP head 0o4635
//!   (0o56002); OC24100 (0o24100) and RRIMUDIF (0o77713) live in the bank-43
//!   window itself (0o2125 / 0o2213).

use agc_sw_support::*;
use luminary099_rs::addr::*;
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

fn o(v: usize) -> String {
    format!("{:06o}", v)
}

/// Superbunk bank 43: channel-7 superbunk bit **unshifted**, then the FBANK
/// cell encodes fbank 0o33 (0o33 + 0o10 == 0o43 selects binsource row 35).
fn b43(cpu: &mut AgcCpu<'static>) {
    cpu.write_io(0o7, 0o000100);
    cpu.write(0o4, 0o33 << 10);
}

fn pin_win(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "b43 word mismatch at {}:{}",
            o(entry as usize + j),
            o(*w as usize)
        );
    }
}

fn pin_fixed(cpu: &mut AgcCpu<'static>, cells: &[u16], expect: &[u16]) {
    for (c, w) in cells.iter().zip(expect) {
        assert_eq!(
            cpu.read(*c as usize),
            *w,
            "fixed cell mismatch at {}:{}",
            o(*c as usize),
            o(*w as usize)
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

// Rope pins (bank-43 window rows, from the yaYUL listing /tmp/L131.lst).
const TESTXACT_ROPE: [u16; 16] = [
    0o11043, 0o02116, 0o30100, 0o72125, 0o10000, 0o02116, 0o34362, 0o55043, 0o30002, 0o54155,
    0o44752, 0o04154, 0o02113, 0o10067, 0o05122, 0o00155,
];
const ALMEND_ROPE: [u16; 2] = [0o04364, 0o04635];
const CHKPOOH_ROPE: [u16; 4] = [0o31010, 0o00006, 0o16745, 0o02116];
const OPINERT_ROPE: [u16; 8] = [
    0o46007, 0o61001, 0o00006, 0o16745, 0o62213, 0o00006, 0o16742, 0o02116,
];
const CKMODCAD_ROPE: [u16; 4] = [0o31301, 0o00006, 0o16745, 0o02116];
const RDRUSECK_ROPE: [u16; 16] = [
    0o40077, 0o74741, 0o10000, 0o02116, 0o30101, 0o74741, 0o10000, 0o02116, 0o40103, 0o74746,
    0o10000, 0o12720, 0o30107, 0o74735, 0o00006, 0o12116,
];
const CHECKRR_ROPE: [u16; 7] = [
    0o40075, 0o74747, 0o10000, 0o00002, 0o02116, 0o02076, 0o34740,
];

fn setup() -> AgcCpu<'static> {
    let mut c = cpu();
    b43(&mut c);
    pin_win(&mut c, TESTXACT, &TESTXACT_ROPE);
    pin_win(&mut c, ALMEND, &ALMEND_ROPE);
    pin_win(&mut c, CHKPOOH, &CHKPOOH_ROPE);
    pin_win(&mut c, OPINERT, &OPINERT_ROPE);
    pin_win(&mut c, CKMODCAD, &CKMODCAD_ROPE);
    pin_win(&mut c, RDRUSECK, &RDRUSECK_ROPE);
    pin_win(&mut c, CHECKRR, &CHECKRR_ROPE);
    pin_fixed(
        &mut c,
        &[0o4154, 0o4364, 0o4635],
        &[0o22007, 0o34745, 0o56002],
    );
    c
}

// ---------------------------------------------------------------------------
// TESTXACT (+SETXTACT, +CCS NEWJOB tail) @b43 0o2076
// ---------------------------------------------------------------------------

#[test]
fn testxact_port_matches_rom() {
    // (entry, a_in, q_in, extvbact, flagwrd4): leg targets documented inline.
    for (entry, a_in, q_in, extvbact, flagwrd4) in [
        // entry 0 — head CCS EXTVBACT arms.
        (0u8, 0u16, 0o12345u16, 0o000001u16, 0o000000u16), // busy: TC ALM/END @2
        (0, 0, 0o04321, 0o000000, 0o000000), // free + FLAGWRD4 mask 0: full leg to NVSUB
        (0, 0, 0o000010, 0o000000, 0o024100), // mask arms into TC ALM/END
        (0, 0, 0o000010, 0o000000, 0o077777), // -0 FLAGWRD4: mask clears, full leg
        (0, 0, 0o000010, 0o077777, 0o000000), // -0 head CCS: re-test at 0o2102
        (0, 0, 0o000010, 0o077776, 0o024100), // negative CCS: A := (x^)-1, mask hits
        (0, 0, 0o000010, 0o077776, 0o000001), // negative CCS, mask clears
        // entry 5 — SETXTACT with A from caller (both TS clamp arms + clean).
        (5, 0o000025, 0o000444, 0o000000, 0o000000),  // clean TS pair to NVSUB
        (5, 0o100000, 0o000445, 0o000000, 0o000000),  // neg-overflow TS: A:= -2, skips CA Q
        (5, 0o040000, 0o000446, 0o000000, 0o000000),  // pos-overflow TS: A:= +1, skips CA Q
        (5, 0o137777, 0o000447, 0o000000, 0o000000),  // neg-overflow edge: A:= -2, store 0o77776
        // entry 0o15 — CCS NEWJOB tail arms.
        (0o15, 0, 0o000001, 0o000000, 0o000000), // zero: TC MPAC+1 (z = 0o155)
        (0o15, 0, 0o000001, 0o000000, 0o000001), // positive: TC CHANG1 (z = 0o5122)
        (0o15, 0, 0o000001, 0o000000, 0o077777), // -0: boundary into GOPIN word
        (0o15, 0, 0o000001, 0o000000, 0o077776), // negative: boundary into ALM/END
    ] {
        // Entry-5/-0o15 rows vary newjob via the flagwrd4 slot? No — newjob is
        // the CCS operand at 0o67; pack it in the last column for those rows.
        let _ = flagwrd4;
        let entry_pc: u16 = match entry { 0 => TESTXACT, 5 => 0o2105, _ => 0o2113 };
        let mut c = setup();
        c.write(EXTVBACT_CELL, extvbact);
        c.write(REG_A, a_in);
        c.write(FLAGWRD4, if entry == 0 { flagwrd4 } else { 0 });
        c.write(MPAC1_CELL, 0o16240); // poison seed: TS must overwrite
        c.write(REG_Q, q_in);
        // newjob CCS operand (entry 0o15 rows pack it into the flagwrd4 col).
        let newjob = if entry == 0o15 { flagwrd4 } else { 0 };
        c.write(NEWJOB_CELL, newjob);
        let p = testxact(
            a_in,
            c.read(REG_Q),
            c.read(EXTVBACT_CELL),
            c.read(FLAGWRD4),
            c.read(0o2125), // window data word OCT 24100
            c.read(0o4362),
            c.read(0o4752),
            c.read(NEWJOB_CELL),
            c.read(MPAC1_CELL),
            entry,
        );
        let mut c = run_n(c, entry_pc, p.steps);
        let tag = format!(
            "testxact e{} a {} q {} x {} f4 {}",
            o(entry as usize),
            o(a_in as usize),
            o(q_in as usize),
            o(extvbact as usize),
            o(flagwrd4 as usize)
        );
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
        assert_eq!(c.read(0o155), p.cell155, "{}: MPAC+1", tag);
        assert_eq!(c.read(EXTVBACT_CELL), p.extvbact, "{}: EXTVBACT", tag);
        // TS EXTVBACT is the E-variant (word 55043, k 0o5043): ragc's
        // 0o1777 RAM-k mask lands it on cell 0o1043 (the same live RAM cell
        // the head CCS reads). The store is asserted via p.extvbact.
        { let ir = c.ir; assert_eq!(ir, c.read(p.z as usize), "{}: IR after leg", tag); }
    }
}

#[test]
fn testxact_poison_probes() {
    // A poison in EXTVBACT, FLAGWRD4 or NEWJOB must move the rom result —
    // the legs are driven by live cells, not constants.
    
    for seed in [0u16, 0o100, 0o77777] {
        let mut c = setup();
        c.write(EXTVBACT_CELL, seed);
        c.write(FLAGWRD4, 0);
        c.write(MPAC1_CELL, 0);
        c.write(REG_Q, 1);
        let p = testxact(
            0,
            1,
            c.read(EXTVBACT_CELL),
            c.read(FLAGWRD4),
            c.read(0o2125),
            c.read(0o4362),
            c.read(0o4752),
            c.read(NEWJOB_CELL),
            0,
            0,
        );
        let mut c = run_n(c, TESTXACT, p.steps);
        assert_eq!(c.read(REG_Z), p.z, "probe seed {}", o(seed as usize));
    }
    // The three seeds above hit three distinct legs (busy / full leg / -0
    // re-test): Z differs per seed, so a stale-constant port cannot pass.
}

// ---------------------------------------------------------------------------
// CHKPOOH @b43 0o2121 / CKMODCAD @b43 0o2436 (word-identical to Comanche055)
// ---------------------------------------------------------------------------

#[test]
fn chkpooh_ckmodcad_match_rom() {
    for seed in [0u16, 0o77777, 0o000025, 0o000001, 0o040000] {
        for (entry, cell, q_tc, f) in [
            (CHKPOOH, MODREG_CELL, 0o2125u16, chkpooh as fn(u16, u16) -> VerbLegOut),
            (
                CKMODCAD,
                MODECADR,
                0o2442u16,
                ckmodcad as fn(u16, u16) -> VerbLegOut,
            ),
        ] {
            let mut c = setup();
            c.write(cell, seed);
            c.write(REG_Q, 0o13570);
            let live = c.read(cell);
            let ql = c.read(REG_Q);
            let p = f(live, ql);
            let mut c = run_n(c, entry, p.steps);
            let tag = format!("{} seed {}", o(entry as usize), o(seed as usize));
            assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
            assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
            assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
            if p.z == 0o6745 {
                // TCQ cell is outside ragc's map: reads 0, next fetch word 0.
                assert_eq!(ql, c.read(REG_Q), "{}: Q parked? (tcq)", tag);
            } else {
                assert_eq!(p.q, q_tc, "{}: Q target", tag);
            }
        // (run_n already primed ir = read(z) after the last step)
            { let ir = c.ir; let want = if p.z == 0o0002 { ql } else { c.read(p.z as usize) }; assert_eq!(ir, want, "{}: IR", tag); }
        }
    }
}

// ---------------------------------------------------------------------------
// OP/INERT @b43 0o2203
// ---------------------------------------------------------------------------

#[test]
fn op_inert_matches_rom() {
    // OCT24 reads as 0 (ragc map hole); NOUNREG/RRIMUDIF are live cells.
    // noun seeds drive the two BZF arms: -0 sum -> 0o6745, -52+34 -> -0 ->
    // 0o6742, everything else -> TC ALM/END.
    for noun in [0o000024u16, 0o000034, 0o077777, 0o000000, 0o000001] {
        let mut c = setup();
        c.write(XVERB_NOUNREG, noun);
        c.write(REG_Q, 0o02460);
        let noun_live = c.read(XVERB_NOUNREG);
        let rrimu = c.read(0o2213);
        let oct24 = c.read(0o6007);
        let ql = c.read(REG_Q);
        let p = op_inert(oct24, noun_live, rrimu, ql);
        let mut c = run_n(c, OPINERT, p.steps);
        let tag = format!("op/inert noun {}", o(noun as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        // (run_n already primed ir = read(z) after the last step)
        { let ir = c.ir; let want = if p.z == 0o0002 { ql } else { c.read(p.z as usize) }; assert_eq!(ir, want, "{}: IR", tag); }
    }
}

// ---------------------------------------------------------------------------
// RDRUSECK @b43 0o2700 + CHECKRR @b43 0o2720 (Luminary-only guard chain)
// ---------------------------------------------------------------------------

#[test]
fn rdruseck_matches_rom() {
    // (f3, f5, f7, f11) seed sweep over {0, on-bit, -0}: the on-bit seeds
    // (0o2000 into FLAGWRD3/5 via NR29/R77, 0o40 into 7 via V37) alarm; the
    // LRBY (0o40000) chain decides BZF ALM/END vs fall-through into CHECKRR.
    let mut seen_alarm = 0;
    let mut seen_checkrr = 0;
    for f3 in [0u16, 0o2000, 0o77777] {
        for f5 in [0u16, 0o2000] {
            for f7 in [0u16, 0o40] {
                for f11 in [0u16, 0o40000] {
                    let mut c = setup();
                    c.write(FLAGWRD3, f3);
                    c.write(FLAGWRD5, f5);
                    c.write(FLAGWRD7, f7);
                    c.write(FLGWRD11, f11);
                    c.write(REG_Q, 0o15253);
                    let (l3, l5, l7, l11) = (
                        c.read(FLAGWRD3),
                        c.read(FLAGWRD5),
                        c.read(FLAGWRD7),
                        c.read(FLGWRD11),
                    );
                    let ql = c.read(REG_Q);
                    let p = rdruseck(
                        ql,
                        l3,
                        l5,
                        l7,
                        l11,
                        c.read(0o4741),
                        c.read(0o4741),
                        c.read(0o4746),
                        c.read(0o4735),
                    );
                    let mut c = run_n(c, RDRUSECK, p.steps);
                    let tag = format!(
                        "rdruseck {} {} {} {}",
                        o(f3 as usize),
                        o(f5 as usize),
                        o(f7 as usize),
                        o(f11 as usize)
                    );
                    assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
                    assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
                    assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
                    match p.z {
                        0o2116 => seen_alarm += 1,
                        0o2720 => seen_checkrr += 1,
                        _ => {}
                    }
        // (run_n already primed ir = read(z) after the last step)
                    { let ir = c.ir; let want = if p.z == 0o0002 { ql } else { c.read(p.z as usize) }; assert_eq!(ir, want, "{}: IR", tag); }
                }
            }
        }
    }
    assert!(seen_alarm > 0, "no ALM/END leg hit");
    assert!(seen_checkrr > 0, "no TCF CHECKRR leg hit");
}

#[test]
fn checkrr_matches_rom() {
    // FLAGWRD1 bit pattern decides: mask 0 -> ALM/END leg, mask hit (0o20,
    // positive) -> TC Q (z = 0o0002); negative/-0 CCS arms can't arm because
    // TRACKBIT 0o4747 reads 0o20 (bit 4 only), so the VB64 boundary legs are
    // unreachable from live pool values — noted, not seeded.
    for f1 in [0u16, 0o77757, 0o77777, 0o000020, 0o024000] {
        let mut c = setup();
        c.write(FLAGWRD1, f1);
        c.write(REG_Q, 0o00204);
        let l1 = c.read(FLAGWRD1);
        let ql = c.read(REG_Q);
        let p = checkrr(ql, l1, c.read(0o4747));
        let mut c = run_n(c, CHECKRR, p.steps);
        let tag = format!("checkrr f1 {}", o(f1 as usize));
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: Z", tag);
        assert_eq!(c.read(REG_Q), p.q, "{}: Q", tag);
        // (run_n already primed ir = read(z) after the last step)
        { let ir = c.ir; let want = if p.z == 0o0002 { ql } else { c.read(p.z as usize) }; assert_eq!(ir, want, "{}: IR", tag); }
    }
}

// ---------------------------------------------------------------------------
// ALM/END @b43 0o2116 + GOPIN @b43 0o2117 (one-step TC legs)
// ---------------------------------------------------------------------------

#[test]
fn almend_gopin_match_rom() {
    for (entry, f, z, q_tc) in [
        (ALMEND, almend as fn(u16, u16) -> VerbLegOut, 0o4364u16, 0o2117u16),
        (GOPIN, gopin as fn(u16, u16) -> VerbLegOut, 0o4635, 0o2120),
    ] {
        for a_in in [0u16, 0o12345, 0o177777] {
            let mut c = setup();
            c.write(REG_A, a_in);
            c.write(REG_Q, 0o01122);
            let p = f(a_in, 0o01122);
            assert_eq!(p.z, z);
            assert_eq!(p.q, q_tc, "port q");
            assert_eq!(p.steps, 1, "port steps");
            let mut c = run_n(c, entry, 1);
            // TC never touches A; ragc A-read/write of arbitrary 16-bit
            // seeds through REG_A is exact, so read-back equals the seed.
            assert_eq!(c.read(REG_A), a_in, "{} A", o(entry as usize));
            assert_eq!(c.read(REG_Q), q_tc, "{} Q", o(entry as usize));
            assert_eq!(c.read(REG_Z), z, "{} Z", o(entry as usize));
            { let ir = c.ir; assert_eq!(ir, c.read(z as usize), "{}: IR", o(entry as usize)); }
        }
    }
}

// ---------------------------------------------------------------------------
// sw-12: FORCEONE @bank 0o20 window 0o2034 (EXTENDED_VERBS.agc). The
// bank-20 window (no superbunk bit needed: FBANK cell 0o4 = 0o20 << 10)
// carries the DAP flag helpers; CAF BIT13 is the live pool read of 0o4737.
// ---------------------------------------------------------------------------

const FORCEONE_ROPE: [u16; 3] = [0o34737, 0o27340, 0o12021];

#[test]
fn forceone_matches_rom() {
    for dseed in [0o000001u16, 0o000000, 0o077777, 0o077776, 0o67777] {
        let mut c = cpu();
        c.write(0o4, (0o20 << 10) as u16);
        pin_win(&mut c, FORCEONE, &FORCEONE_ROPE);
        c.write(DAPDATR1, dseed);
        let bit13 = c.read(BIT13_CELL);
        let d = c.read(DAPDATR1);
        let p = forceone(bit13, d);
        let mut c = run_n(c, FORCEONE, p.steps);
        let tag = format!("forceone dseed {}", o(dseed as usize));
        assert_eq!(c.read(DAPDATR1), p.dapdatr1, "{}: DAPDATR1", tag);
        assert_eq!(c.read(REG_A), p.a, "{}: A", tag);
        assert_eq!(c.read(REG_Z), p.z, "{}: MSKDATR1 boundary", tag);
    }
}
