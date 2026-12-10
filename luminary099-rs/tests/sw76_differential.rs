//! sw-76 batch-45 differential: SERVIDLE / ABTKLEAN / PHSCHNG2 / MARKCHEX.
//! Engine (ragc-core on LUMINARY131 rope, bank-pinned window) vs the
//! agc-sw-support ports. Every vector asserts registers, step count and
//! touched cells.

use agc_sw_support::{abtklean, markchex, phschng2, servidle};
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

const SERVIDLE: [u16; 29] = [0o000006,0o033360,0o053252,0o040103,0o074745,
    0o026103,0o034735,0o054107,0o000006,0o034755,0o052752,0o030102,0o074744,
    0o010000,0o013344,0o000006,0o034755,0o052754,0o000006,0o034755,0o052756,
    0o000006,0o034755,0o052764,0o034764,0o054001,0o040000,0o052760,0o015634];
const ABTKLEAN: [u16; 10] = [0o000006,0o034755,0o052756,0o000006,0o034755,
    0o052752,0o000006,0o034755,0o052764,0o000002];
const PHSCHNG2: [u16; 20] = [0o022073,0o030065,0o074757,0o060000,0o054061,
    0o030065,0o075030,0o000006,0o074740,0o054062,0o030065,0o074101,0o056065,
    0o075024,0o010000,0o015370,0o030062,0o050061,0o054750,0o010066];
const MARKCHEX: [u16; 15] = [0o041307,0o074740,0o027307,0o075004,0o055551,
    0o034755,0o055552,0o031307,0o075015,0o054001,0o035015,0o000006,0o006001,
    0o000006,0o012241];

#[test]
fn servidle_diff() {
    let mut s = win(0o27, 0o3322, &SERVIDLE);
    assert_eq!(s.read(0o4745), 0o000100);   // IDLEFBIT
    assert_eq!(s.read(0o4744), 0o000200);   // MUNFLBIT
    assert_eq!(s.read(0o4735), 0o040000);   // LRBYBIT
    assert_eq!(s.read(0o4754), 0o077777);   // NEG0
    assert_eq!(s.read(0o4764), 0o000033);   // OCT33
    assert_eq!(s.read(0o3357), 0o003746);   // SVEXTADR hi
    assert_eq!(s.read(0o3360), 0o064067);   // SVEXTADR lo
    for (tag, f7, f6) in [
        ("s1-zero", 0o040404u16, 0o000000u16),
        ("s2-mun", 0o040404u16, 0o000200u16),
        ("s3-idleset", 0o040504u16, 0o000000u16),
        ("s4-m1", 0o077777u16, 0o000200u16),
        ("s5-m0", 0o000000u16, 0o000000u16),
    ] {
        let mut c = win(0o27, 0o3322, &SERVIDLE);
        let svext = (c.read(0o3357), c.read(0o3360));
        c.write(0o103, f7); c.write(0o102, f6);
        c.write(0o1251, 0o044444); c.write(0o1252, 0o055555);
        c.write(0o751, 0o077777); c.write(0o752, 0o040000);
        c.write(0o753, 0o012345); c.write(0o754, 0o065432);
        c.write(0o755, 0o022222); c.write(0o756, 0o040001);
        c.write(0o757, 0o010000); c.write(0o760, 0o030000);
        c.write(0o763, 0o070000); c.write(0o764, 0o077777);
        c.write(REG_A, 0o077777); c.write(REG_L, 0o00321);
        c.write(REG_Q, 0o05111);
        let mut steps = 0u32;
        loop {
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
            if c.read(REG_Z) == 0o5634 { break; }
        }
        let p = servidle(f7, f6, 0o044444, 0o055555,
            (0o077777, 0o040000), (0o012345, 0o065432), (0o022222, 0o040001),
            (0o010000, 0o030000), (0o070000, 0o077777), 0o05111, svext);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "f7", eng c.read(0o103), port p.f7);
        ck!(tag, "f11", eng c.read(0o107), port p.f11);
        ck!(tag, "avg1", eng c.read(0o1251), port p.avg1);
        ck!(tag, "avg2", eng c.read(0o1252), port p.avg2);
        for (j, cell) in [0o751usize,0o752,0o753,0o754,0o755,0o756,0o757,0o760,0o763,0o764].iter().enumerate() {
            ck!(tag, "ph", eng c.read(*cell), port p.ph[j]);
        }
    }
}

#[test]
fn abtklean_diff() {
    win(0o5, 0o2653, &ABTKLEAN);
    for (tag, p31, p62) in [
        ("a1", 0o040000u16, 0o077777u16),
        ("a2", 0o000000u16, 0o000001u16),
        ("a3", 0o012345u16, 0o065432u16),
    ] {
        let mut c = win(0o5, 0o2653, &ABTKLEAN);
        c.write(0o751, 0o011111); c.write(0o752, p31);
        c.write(0o755, 0o022222); c.write(0o756, 0o033333);
        c.write(0o763, p62);      c.write(0o764, 0o055555);
        c.write(REG_A, 0o030000); c.write(REG_L, 0o077777);
        c.write(REG_Q, 0o05111);
        let mut steps = 0u32;
        loop {
            c.step(); steps += 1;
            assert!(steps < 30, "{tag}: runaway");
            if c.read(REG_Z) < 0o100 { break; }
        }
        let p = abtklean((0o022222, 0o033333), (0o011111, p31), (p62, 0o055555));
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        for (j, cell) in [0o751usize,0o752,0o755,0o756,0o763,0o764].iter().enumerate() {
            ck!(tag, "ph", eng c.read(*cell), port p.ph[j]);
        }
    }
}

#[test]
fn phschng2_diff() {
    win(0o10, 0o2224, &PHSCHNG2);
    for (tag, sw, c73, l0) in [
        ("p1-zero", 0o000000u16, 0o012345u16, 0o076543u16),
        ("p2-mun", 0o023456u16, 0o000001u16, 0o040000u16),
        ("p3-bit12", 0o014000u16, 0o077777u16, 0o000000u16),
        ("p4-m0", 0o077777u16, 0o007777u16, 0o020000u16),
        ("p5-60k", 0o060000u16, 0o000010u16, 0o000002u16),
        ("p6-bit7", 0o000004u16, 0o040000u16, 0o017770u16),
        ("p7-big", 0o020001u16, 0o000000u16, 0o077777u16),
    ] {
        let mut c = win(0o10, 0o2224, &PHSCHNG2);
        c.write(0o65, sw); c.write(0o73, c73);
        c.write(REG_A, 0o033333); c.write(REG_L, l0);
        c.write(REG_Q, 0o05111);
        let mut steps = 0u32;
        loop {
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway");
            let z = c.read(REG_Z);
            if z == 0o5370 || z == 0o2247 { break; }
        }
        let p = phschng2(sw, c73, l0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "tempg", eng c.read(0o61), port p.tempg);
        ck!(tag, "tempp", eng c.read(0o62), port p.tempp);
        ck!(tag, "tempsw", eng c.read(0o65), port p.tempsw);
        ck!(tag, "tbbcn", eng c.read(0o73), port p.tbbcn);
        if p.ts_leg { ck!(tag, "ts", eng c.read(p.ts_addr as usize), port p.ts_cell); }
    }
}

#[test]
fn markchex_diff() {
    let mut s = win(0o7, 0o2216, &MARKCHEX);
    assert_eq!(s.read(0o5004), 0o000777);   // LOW9
    assert_eq!(s.read(0o4755), 0o000000);   // ZERO
    for (tag, ms) in [
        ("m1-m1", 0o077777u16),
        ("m2-zero", 0o000000u16),
        ("m3-all7", 0o007777u16),
        ("m4-bit12", 0o004000u16),
        ("m5-lo", 0o000007u16),
    ] {
        let mut c = win(0o7, 0o2216, &MARKCHEX);
        let (low9, prio3) = (c.read(0o5004), c.read(0o5015));
        c.write(0o1307, ms);
        c.write(REG_A, 0o077777); c.write(REG_L, 0o01234);
        c.write(REG_Q, 0o00777);
        let mut steps = 0u32;
        loop {
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway");
            let z = c.read(REG_Z);
            if z == 0o2241 || z == 0o2235 { break; }
        }
        let p = markchex(ms, low9, prio3, 0o01234, 0o00777);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "ms", eng c.read(0o1307), port p.markstat);
        ck!(tag, "xy", eng c.read(0o1551), port p.xymark);
        ck!(tag, "dk", eng c.read(0o1552), port p.mkdex);
    }
}
