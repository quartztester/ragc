//! sw-81 batch-50 differential: MODEEXIT, IMUCOARS, IMUZEROA/IMUZERO2/
//! IMUZERO3 live continuations, COARS2+3 bounded CDUIND walk
//! (IMU_MODE_SWITCHING_ROUTINES.agc b0o7; all six VERBATIM in Comanche055).
//! Named-pool culls this batch: GOODARG/ZEROHIGH/ZEROOT/SCALLOOP/GMERGE/
//! ZEROICDU already shipped in earlier sweeps (ledger PORTED — test-name
//! collision, culled); TWELVE is `EQUALS OCT14` (data, not code).
//! Break predicate: Z leaves the root's own executed-word regions; landing
//! pins asserted per port.

use agc_sw_support::{coars2, imucoars, imuzero2, imuzero3, imuzeroa,
                     modeexit};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 { 0 }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 { 0 }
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
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w,
            "SELFCHECK ROM cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o}/{:04X} port {:06o}/{:04X}",
            $tag, $name, $e, $e, $p, $p);
    };
}

// ---------------------------------------------------------------------------
// MODEEXIT @0o2746 (2 words): RELINT / TCF SWRETURN — ragc TCF lands the
// raw 12-bit field 0o4631 (exb nibble kept as address), no Q park.
// ---------------------------------------------------------------------------
const MODEEXIT_W: [u16; 2] = [0o000003, 0o014631];

#[test]
fn modeexit_diff() {
    for (tag, a0) in [("m1-pos", 0o044444u16), ("m2-neg", 0o177776),
                      ("m3-m0", 0o77777)] {
        let mut c = win(0o7, 0o2746, &MODEEXIT_W);
        c.write(REG_A, a0); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2746 || z > 0o2747 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = modeexit(a0, 0o12345, 0o06666);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(c.read(REG_Z), 0o04631, "{tag}: raw TCF land");
    }
}

// ---------------------------------------------------------------------------
// IMUCOARS head @0o2771 (2 words): INHINT / TC CAGETSTJ (0o3644, park
// 0o2773). Words past the TC are the callee return-continuation (dead tail).
// ---------------------------------------------------------------------------
const IMUCOARS_W: [u16; 2] = [0o000004, 0o003644];

#[test]
fn imucoars_diff() {
    for (tag, a0) in [("k1", 0o000001u16), ("k2", 0o12345)] {
        let mut c = win(0o7, 0o2771, &IMUCOARS_W);
        c.write(REG_A, a0); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2771 || z > 0o2772 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = imucoars(a0, 0o12345, 0o06666);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(c.read(REG_Q), 0o2773, "{tag}: TC park own+1");
    }
}

// ---------------------------------------------------------------------------
// IMUZEROA continuation @0o2716..0o2727 (10 words, prefix port after the
// `TC CAGETSTJ` bounce). Pool 0o4773/0o5741/0o4771 live; ch12 writeback
// visible; landing TC NOATTOFF 0o3257, park 0o2730.
// ---------------------------------------------------------------------------
const IMUZEROA_W: [u16; 10] = [0o041300, 0o074773, 0o027300, 0o041277,
    0o075741, 0o027277, 0o044771, 0o000006, 0o003012, 0o003257];

#[test]
fn imuzeroa_diff() {
    // (tag, IMODES33, IMODES30, ch12 seed)
    for (tag, i33_0, i30_0, ch12_0) in [
        ("z1", 0o00020u16, 0o00130u16, 0o7711u16),
        ("z2", 0o00017, 0o00000, 0o00000),
        ("z3", 0o00777, 0o07400, 0o1234),
    ] {
        let mut c = win(0o7, 0o2716, &IMUZEROA_W);
        c.write(0o1300, i33_0); c.write(0o1277, i30_0);
        c.write_io(0o12, ch12_0);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (sup011, b34, b46) =
            (c.read(0o4773), c.read(0o5741), c.read(0o4771));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2716 || z > 0o2727 { break; }
            c.step(); steps += 1;
            assert!(steps < 24, "{tag}: runaway");
        }
        let p = imuzeroa(0o044444, 0o12345, 0o06666, i33_0, i30_0,
                         sup011, b34, b46, ch12_0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "i33", eng c.read(0o1300), port p.imodes33);
        ck!(tag, "i30", eng c.read(0o1277), port p.imodes30);
        ck!(tag, "ch12", eng c.read_io(0o12), port p.ch12);
    }
}

// ---------------------------------------------------------------------------
// IMUZERO2 continuation @0o2752..0o2756 (5 words): CS BIT5 / EXT WAND
// CHAN12 / CAF BIT11 (clobbers WAND A) / TC VARDELAY 0o5224, park 0o2757.
// ---------------------------------------------------------------------------
const IMUZERO2_W: [u16; 5] = [0o044747, 0o000006, 0o003012, 0o034741,
    0o005224];

#[test]
fn imuzero2_diff() {
    for (tag, ch12_0) in [("w1", 0o4321u16), ("w2", 0o00000),
                          ("w3", 0o77777)] {
        let mut c = win(0o7, 0o2752, &IMUZERO2_W);
        c.write_io(0o12, ch12_0);
        c.write(REG_A, 0o000000); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (b5, b11) = (c.read(0o4747), c.read(0o4741));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2752 || z > 0o2756 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = imuzero2(0, 0o12345, 0o06666, b5, b11, ch12_0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "ch12", eng c.read_io(0o12), port p.ch12);
    }
}

// ---------------------------------------------------------------------------
// IMUZERO3 continuation @0o2760..0o2766 (7 words): CS pool / MASK RAM-cell
// / TS pairs, TC IBNKCALL 0o4674 park 0o2767.
// ---------------------------------------------------------------------------
const IMUZERO3_W: [u16; 7] = [0o045741, 0o071277, 0o055277, 0o044773,
    0o071300, 0o055300, 0o004674];

#[test]
fn imuzero3_diff() {
    // (tag, IMODES30, IMODES33)
    for (tag, i30_0, i33_0) in [("u1", 0o01730u16, 0o00067u16),
                                ("u2", 0o00000, 0o00000),
                                ("u3", 0o47777, 0o77777)] {
        let mut c = win(0o7, 0o2760, &IMUZERO3_W);
        c.write(0o1277, i30_0); c.write(0o1300, i33_0);
        c.write(REG_A, 0o000000); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (b34, sup011) = (c.read(0o5741), c.read(0o4773));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2760 || z > 0o2766 { break; }
            c.step(); steps += 1;
            assert!(steps < 16, "{tag}: runaway");
        }
        let p = imuzero3(0, 0o12345, 0o06666, b34, i30_0, sup011, i33_0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "i30", eng c.read(0o1277), port p.imodes30);
        ck!(tag, "i33", eng c.read(0o1300), port p.imodes33);
    }
}

// ---------------------------------------------------------------------------
// COARS2 + 3 walk @0o3034..0o3061 + in-line COMNEG/COMZERO 0o3110..0o3123.
// Exits: TCF SENDPULS Z=0o3124 (no park) or TC FIXDELAY Z=0o5221 park
// 0o3062. CDUIND walk A0=2 -> 1 -> 0; COMMAND cells in the EB window
// (EBANK latch 0: era seeds visible; live-readback-asserted below).
// ---------------------------------------------------------------------------
const COARS2_W: [u16; 22] = [
    0o055474, 0o051474, 0o011471, 0o003043, 0o003052, 0o003110, // 3034-3041
    0o003052, 0o063736, 0o000006, 0o063120, 0o051474, 0o055471, // 3042-3047
    0o043737, 0o024061, 0o064754, 0o051474, 0o054050, 0o011474, // 3050-3055
    0o003034, 0o010061, 0o013124, 0o005221,                     // 3056-3061
];
const COMX_W: [u16; 12] = [
    0o063736, 0o000006, 0o063120, 0o040000, 0o051474, 0o055471, // 3110-3115
    0o033737, 0o003051, 0o034755, 0o051474, 0o057471, 0o003051, // 3116-3123
];

#[test]
fn coars2_diff() {
    // (tag, cmd0, cmd1, cmd2, ITEMP1 seed) — entry A0 = 2 (CAF TWO walk)
    let mut base = win(0o7, 0o3034, &COARS2_W);
    let (negcommax, negcommax_u) =
        (base.read(0o3736), base.read(0o3737));
    let (neg0, zero_pool) = (base.read(0o4754), base.read(0o4755));
    let commax = (!negcommax) & 0o77777; // -COMMAX raw -> COMMAX magnitude
    for (tag, c0, c1, c2, it0) in [
        ("g1-zero", 0o00000u16, 0o00000u16, 0o00000u16, 0o00000u16),
        ("g2-mix", 0o00005, 0o00000, 0o77770, 0o00000),
        ("g3-redu", 0o00000, 0o00000, (commax + 2) & 0o77777, 0o00000),
        ("g4-negs", 0o77770, 0o77765, 0o00000, 0o00000),
        ("g5-wraps", 0o00000, 0o00000, 0o00000, 0o37777),
    ] {
        let mut c = win(0o7, 0o3034, &COARS2_W);
        for (j, w) in COMX_W.iter().enumerate() {
            assert_eq!(c.read(0o3110usize + j), *w,
                "SELFCHECK COMX cell 0o{:o}", 0o3110 + j as u16);
        }
        c.write(0o1471, c0); c.write(0o1472, c1); c.write(0o1473, c2);
        assert_eq!((c.read(0o1471), c.read(0o1472), c.read(0o1473)),
                   (c0, c1, c2), "{tag}: EB-window era seed visibility");
        c.write(0o61, it0);
        c.write(REG_A, 2); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        let mut z;
        let mut pin = None;
        loop {
            z = c.read(REG_Z);
            let inloop = (0o3034..=0o3061).contains(&z);
            let insub = (0o3110..=0o3123).contains(&z);
            if !(inloop || insub) { break; }
            if z == 0o3055 && pin.is_none() { pin = Some(c.read(REG_A)); }
            c.step(); steps += 1;
            assert!(steps < 80, "{tag}: runaway at Z=0o{:o}", z);
        }
        let p = coars2(2, 0o12345, 0o06666, [c0, c1, c2], it0,
                       negcommax, negcommax_u, neg0, zero_pool);
        ck!(tag, "pin", eng pin.unwrap(), port p.a_pinned);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "it1", eng c.read(0o61), port p.itemp1);
        ck!(tag, "cduind", eng c.read(0o1474), port p.cduind);
        for k in 0..3 {
            ck!(tag, "cmd", eng c.read(0o1471 + k), port p.cmd[k]);
        }
        assert!(z == 0o3124 || z == 0o5221, "{tag}: exit land 0o{:o}", z);
    }
}
