//! sw-75 batch-44 differential: C13STAL1 / WAKETEST / DOSHIFT / RADAREAD.
//! Engine (ragc-core on LUMINARY131 rope, bank-pinned window) vs the
//! agc-sw-support ports. Every vector asserts registers, step count and
//! touched cells.

use agc_sw_support::{c13stal1, doshift, radaread, waketest};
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
    if bank >= 0o40 {
        c.superbank_strap(true);
        c.write(0o4, (bank - 0o10) << 10);
    } else if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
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

const C13STAL1: [u16; 23] = [0o055266,0o034750,0o000006,0o002013,0o000006,
    0o012050,0o012031,0o000006,0o000004,0o061267,0o064736,0o064736,0o056001,
    0o032053,0o061270,0o000006,0o060001,0o000006,0o062050,0o062054,0o000006,
    0o062030,0o022002];

#[test]
fn c13stal1_diff() {
    let mut s = win(0o17, 0o2022, &C13STAL1);
    println!("SELFCHECK c13: 2053 {:06o}/{:04X} 2054 {:06o}/{:04X} pool4750 {:06o} pool4736 {:06o}",
        s.read(0o2053), s.read(0o2053), s.read(0o2054), s.read(0o2054),
        s.read(0o4750), s.read(0o4736));
    assert_eq!(s.read(0o4750), 0o000010);      // BIT4
    assert_eq!(s.read(0o4736), 0o020000);      // BIT14
    assert_eq!(s.read(0o2053), 0o000440);      // C13STALL const
    assert_eq!(s.read(0o2054), 0o077754);      // -19 const
    for (tag, a0, ch13, rt, rd) in [
        ("c1-bzf", 0o777u16, 0o0u16, 0o100u16, 0o50u16),
        ("c2-clampf", 0o40000u16, 0o0u16, 0o100u16, 0o50u16),
        ("c3-exit", 0o777u16, 0o10u16, 0o100u16, 0o50u16),
        ("c4-loop", 0o777u16, 0o10u16, 0o70000u16, 0o50u16),
        ("c5-fall", 0o777u16, 0o10u16, 0o400u16, 0o70000u16),
        ("c6-bzmf2", 0o777u16, 0o10u16, 0o1u16, 0o0u16),
    ] {
        let mut c = win(0o17, 0o2022, &C13STAL1);
        c.write_io(0o13, ch13);
        c.write(REG_A, a0); c.write(0o1267, rt); c.write(0o1270, rd);
        c.write(REG_L, 0o5222); c.write(REG_Q, 0o5111);
        let mut steps = 0u32;
        loop {
            let before = c.read(REG_Z);
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
            let z = c.read(REG_Z);
            if z >= 0o2051 { break; }
            if z == 0o2030 && before != 0o2027 { break; } // BZMF->loop jump
        }
        let p = c13stal1(a0, ch13, 0, rt, rd, 0o5222, 0o5111);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "fsav", eng c.read(0o1266), port p.fsav);
        println!("OK {tag}: A {:06o}/{:04X} Z {:06o}/{:04X} steps {}",
            p.a, p.a, p.z, p.z, p.steps);
    }
}

const WAKETEST: [u16; 23] = [0o040065,0o050064,0o060164,0o000006,0o013053,
    0o013036,0o050064,0o040167,0o054063,0o050064,0o054167,0o044350,0o070065,
    0o064741,0o056065,0o074350,0o050064,0o060165,0o054066,0o010064,0o012662,
    0o012652,0o054164];

#[test]
fn waketest_diff() {
    let mut s = win(0o1, 0o3045, &WAKETEST);
    println!("SELFCHECK waketest: 4350 {:06o}/{:04X} 4741 {:06o}",
        s.read(0o4350), s.read(0o4350), s.read(0o4741));
    for (tag, locctr, nl0, nl1, nl2, loc, pr) in [
        ("w1-full", 0o1u16, 0o25u16, 0o25u16, 0o33u16, 0o10u16, 0o5u16),
        ("w2-jump", 0o1u16, 0o25u16, 0o30u16, 0o33u16, 0o0u16, 0o5u16),
        ("w3-spectest", 0o0u16, 0o0u16, 0o25u16, 0o33u16, 0o0u16, 0o5u16),
        ("w4-neg", 0o1u16, 0o25u16, 0o10u16, 0o33u16, 0o0u16, 0o7u16),
    ] {
        let mut c = win(0o1, 0o3045, &WAKETEST);
        c.write(0o064, locctr); c.write(0o065, nl0); c.write(0o066, nl1);
        c.write(0o067, nl2);
        c.write(0o164, loc); c.write(0o165, nl1); c.write(0o166, 0o400);
        c.write(0o167, pr); c.write(0o170, 0o600); c.write(0o171, 0o700);
        let (fbanks, k2000) = (c.read(0o4350), c.read(0o4741));
        let c1xx = [c.read(0o164), c.read(0o165), c.read(0o166),
            c.read(0o167), c.read(0o170), c.read(0o171), 0, 0];
        let mut steps = 0u32;
        loop {
            let before = c.read(REG_Z);
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
            let z = c.read(REG_Z);
            if z != before.wrapping_add(1) && (z < 0o3000 || z == 0o3036) { break; }
        }
        let p = waketest(locctr, nl0, c1xx, fbanks, k2000);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        if p.steps == 20 {
            ck!(tag, "newprio", eng c.read(0o063), port p.newprio);
            ck!(tag, "newloc", eng c.read(0o065), port p.newloc);
            ck!(tag, "newloc1", eng c.read(0o066), port p.newloc1);
            let pri_cell = if p.hit170 { 0o170 } else { 0o167 };
            ck!(tag, "priority", eng c.read(pri_cell), port p.priority);
        }
        println!("OK {tag}: A {:06o}/{:04X} Z {:06o}/{:04X} steps {} match={}",
            p.a, p.a, p.z, p.z, p.steps, p.steps == 20);
    }
}

const DOSHIFT: [u16; 20] = [0o031743,0o000006,0o074736,0o027740,0o000006,
    0o013562,0o051740,0o034735,0o057741,0o000006,0o071741,0o021737,0o057741,
    0o000006,0o071742,0o027737,0o054001,0o013561,0o027736,0o013565];

#[test]
fn doshift_diff() {
    let mut s = win(0o21, 0o3536, &DOSHIFT);
    println!("SELFCHECK doshift: 4735 {:06o}/{:04X} 4736 {:06o}/{:04X} 4737 {:06o}",
        s.read(0o4735), s.read(0o4735), s.read(0o4736), s.read(0o4736),
        s.read(0o4737));
    for (tag, inidx, shf, k2c, k2c1, k2t) in [
        ("d1-bzf", 0o0u16, 0o0u16, 0o123u16, 0o456u16, 0o777u16),
        ("d2-fold1", 0o1u16, 0o1u16, 0o10000u16, 0o20000u16, 0o30000u16),
        ("d3-neg", 0o77776u16, 0o3u16, 0o1u16, 0o2u16, 0o3u16),
        ("d4-neg", 0o1u16, 0o2u16, 0o77777u16, 0o1u16, 0o40000u16),
    ] {
        let mut c = win(0o21, 0o3536, &DOSHIFT);
        c.write(0o1743, inidx); c.write(0o1740, shf); c.write(0o1741, k2c);
        c.write(0o1742, k2c1); c.write(0o1736, k2t); c.write(0o1737, k2t ^ 0o7);
        let mut steps = 0u32;
        loop {
            let before = c.read(REG_Z);
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
            if c.read(REG_Z) != before.wrapping_add(1) { break; }
        }
        let sf = c.read(0o1740);
        let poolfold = c.read((0o4735 + sf as usize) & 0o7777);
        let p = doshift(inidx, shf, k2c, k2c1, k2t, k2t ^ 0o7, poolfold);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "shftflag", eng sf, port p.shftflag);
        ck!(tag, "k2central", eng c.read(0o1741), port p.k2central);
        ck!(tag, "k2theta", eng c.read(0o1736), port p.k2theta);
        ck!(tag, "k2theta+1", eng c.read(0o1737), port p.k2theta_1);
        println!("OK {tag}: A {:06o}/{:04X} L {:06o}/{:04X} Z {:06o}/{:04X} steps {}",
            p.a, p.a, p.l, p.l, p.z, p.z, p.steps);
    }
}

const RADAREAD: [u16; 17] = [0o000006,0o004007,0o054016,0o000006,0o022012,
    0o000006,0o031454,0o053272,0o034757,0o000006,0o002013,0o055332,0o000006,
    0o013200,0o030046,0o051332,0o055327];

#[test]
fn radaread_diff() {
    let mut s = win(0o25, 0o3157, &RADAREAD);
    println!("SELFCHECK radaread: ch7 {:06o} w1453 {:06o} w1454 {:06o} trycount-word {:06o}",
        s.read_io(7), s.read(0o1453), s.read(0o1454), s.read(0o3200));
    for (tag, ch13, a0) in [
        ("r1-bzf", 0o0u16, 0o777u16),
        ("r2-full", 0o27, 0o777),
        ("r3-full2", 0o7, 0o1234),
        ("r4-hib", 0o7, 0o77777u16),
    ] {
        let mut c = win(0o25, 0o3157, &RADAREAD);
        c.write_io(0o13, ch13);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o5111); c.write(REG_L, 0o5222);
        c.write(0o1453, 0o14531); c.write(0o1454, 0o14541);
        c.write(0o1271, 0o12711); c.write(0o1272, 0o12722);
        c.write(0o012, 0o0012); c.write(0o046, 0o0046); c.write(0o051, 0o0051);
        // sw-114: cell 0o46 sits in the 0o32..=0o60 window that stock
        // models as plain Erasable cells (agc_engine.c FindMemoryWord
        // :2444-2447, Assign :879-883) — the CA C(0o46) operand reads the
        // retained seed back, not the old engine's synthesized 0.
        let c46 = c.read(0o046);
        let mut steps = 0u32;
        loop {
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
            if c.read(REG_Z) == 0o3200 { break; }
        }
        let p = radaread(a0, ch13, 0o0012, 0o5222, 0o5111,
            (0o14531, 0o14541), (0o12711, 0o12722), c46);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "bankrupt", eng c.read(0o016), port p.bankrupt);
        ck!(tag, "qrupt", eng c.read(0o012), port p.qrupt);
        ck!(tag, "dnindex", eng c.read(0o1332), port p.dnindex);
        let rng = (0o1327 + p.dnindex as usize) & 0o1777;
        ck!(tag, "dnrrange-1", eng c.read(rng), port p.dnrrange_1);
        ck!(tag, "ttotig", eng c.read(0o1271), port p.ttotig);
        ck!(tag, "ttotig+1", eng c.read(0o1272), port p.ttotig_1);
        println!("OK {tag}: A {:06o}/{:04X} Z {:06o}/{:04X} steps {} loopleg {}",
            p.a, p.a, p.z, p.z, p.steps, p.took_loop_leg);
    }
}
