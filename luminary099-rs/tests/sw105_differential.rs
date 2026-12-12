//! sw-105 (batch 74): ROM-differential tests for five small clean-shape
//! roots mined from the >30-band final sweep (all COMANCHE-ABSENT, L131-only
//! bodies): NETNEG (0o3744 b0o20), DOFSTRT1 (0o2477 b5), MXMYMZ (0o2763
//! b0o26), CHECKCTR (0o2644 b0o12), READCDUK (0o2403 b0o22).  Each was
//! engine-probed first this batch; the census pal-sizes of the last three are
//! data-tail artifacts (real bodies 3/11/9/7/5 words).  Engine = ground truth.

use agc_sw_support::{
    checkctr_105, dofstrt1_105, mxmymz_105, netneg_105, readcduk_105,
};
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
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o} port {:06o}", $tag, $name, $e, $p);
    };
}

// -------------------------------- NETNEG ----------------------------------

#[test]
fn sw105_netneg_diff() {
    for (tag, a0, q0, l0) in [
        ("a", 0o44444u16, 0o1234u16, 0o5670u16),
        ("b", 0o00000u16, 0o77777u16, 0o77777u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10); // fbank window 0o20
        c.write(REG_A, a0);
        c.write(REG_L, l0);
        c.write(REG_Q, q0);
        // operands BEFORE update_pc (sw-99)
        let cs_const = c.read(0o3770) as u16; // -.03R/S2 window const
        c.update_pc(0o3744);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o3744..=0o3746).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = netneg_105(cs_const, q0, l0);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "157", eng c.read(0o157) as u16, port p.anet);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "l", eng c.read(REG_L) as u16, port l0);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ------------------------------- DOFSTRT1 ---------------------------------

#[test]
fn sw105_dofstrt1_diff() {
    for (tag, a0, q0) in [
        ("a", 0o44444u16, 0o1234u16),
        ("b", 0o77777u16, 0o0000u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 5 << 10); // fbank window 5
        c.write(REG_A, a0);
        c.write(REG_Q, q0);
        // pool operands (fixed-bank reads, sw-93 bypass), BEFORE update_pc
        let four = c.read(0o4751) as u16;
        let prio30 = c.read(0o4355) as u16;
        let zero = c.read(0o4755) as u16;
        c.update_pc(0o2477);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2477..=0o2511).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = dofstrt1_105(four, prio30, zero, q0);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        // Store cells = k-field &0o1777 (sw-104): 055262->0o1262,
        // 054366->0o366, 054245->0o245, 055371->0o1371, 055071->0o1071,
        // 054257->0o257, 054260->0o260, 054273->0o273.
        let cells = [0o1262usize, 0o366, 0o245, 0o1371, 0o1071, 0o257, 0o260, 0o273];
        for (i, cell) in cells.iter().enumerate() {
            ck!(tag, i, eng c.read(*cell) as u16, port p.stores[i]);
        }
        ck!(tag, "q", eng c.read(REG_Q) as u16, port q0);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// -------------------------------- MXMYMZ ----------------------------------

#[test]
fn sw105_mxmymz_diff() {
    for (tag, aig, amg, aog) in [
        ("a", 0o12345u16, 0o00001u16, 0o37777u16),
        ("b", 0o40001u16, 0o77777u16, 0o66666u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o26 << 10); // fbank window 0o26 (root's own bank)
        // Era seeds must be pre-seeded into every EBANK slot (sw-41): the
        // harness write path and the engine's ebank-reamed read route
        // differently; the root's `TS BBANK` lands ebank = 0o54067&7 = 7.
        for e in 0..8u16 {
            c.write(0o3, e << 8);
            c.write(0o1457, aig);
            c.write(0o1460, amg);
            c.write(0o1461, aog);
        }
        c.write(0o3, 4 << 8);
        c.write(REG_A, 0o44444);
        c.write(REG_Q, 0o1234);
        // operands BEFORE update_pc (sw-99)
        let aigbank = c.read(0o3332) as u16; // window const 0o54067 (ebank 7)
        let aig0 = c.read(0o1457) as u16;
        let amg0 = c.read(0o1460) as u16;
        let aog0 = c.read(0o1461) as u16;
        let eb0 = c.read(0o3) as u16;
        assert_eq!(eb0 & 0o3400, 4 << 8, "{tag}: EB seed view");
        c.update_pc(0o2763);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2763..=0o2773).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = mxmymz_105(aigbank, aig0, amg0, aog0, 0o1234);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "765", eng c.read(0o765) as u16, port p.cduspot.0);
        ck!(tag, "767", eng c.read(0o767) as u16, port p.cduspot.1);
        ck!(tag, "771", eng c.read(0o771) as u16, port p.cduspot.2);
        ck!(tag, "bb", eng c.read(6) as u16, port p.bb);
        ck!(tag, "fb", eng c.read(4) as u16, port p.fb);
        ck!(tag, "eb", eng c.read(3) as u16, port p.eb);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ------------------------------- CHECKCTR ---------------------------------

#[test]
fn sw105_checkctr_diff() {
    for (tag, fixloc, foldcell0) in [
        ("plain", 0o40u16, 0o100u16),
        ("clamp", 0o50u16, 0o40000u16),
        ("mzero", 0o60u16, 0o37777u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o12 << 10); // fbank window 0o12
        c.write(REG_A, 0o44444);
        c.write(REG_Q, 0o1234);
        c.write(0o120, fixloc); // FIXLOC era cell
        let folded = 0o26 + fixloc; // INDEX fold target (class-stable band)
        // keep the folded cell out of the 0o32..=0o60 special window where
        // harness reads/writes are opaque (sw-40): fixloc >= 0o40 here.
        assert!(folded > 0o60 && folded < 0o120);
        c.write(folded as usize, foldcell0);
        c.write(0o154, 0o5252); // MPAC
        // operands BEFORE update_pc (sw-99)
        let one = c.read(0o4753) as u16;
        let fx = c.read(0o120) as u16;
        let fc0 = c.read(folded as usize) as u16;
        let mp0 = c.read(0o154) as u16;
        c.update_pc(0o2644);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2644..=0o2652).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = checkctr_105(one, fx, fc0, mp0, 0o1234);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "fold", eng c.read(folded as usize) as u16, port p.foldcell);
        ck!(tag, "154", eng c.read(0o154) as u16, port p.mpac);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ------------------------------- READCDUK ---------------------------------

#[test]
fn sw105_readcduk_diff() {
    for (tag, q0, l0) in [
        ("a", 0o1234u16, 0o5670u16),
        ("b", 0o0000u16, 0o77777u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o22 << 10); // fbank window 0o22
        c.write(REG_A, 0o44444);
        c.write(REG_L, l0);
        c.write(REG_Q, q0);
        // special-window operands: harness read == engine read_s16 (sw-100)
        let cduz = c.read(0o34) as u16;
        let cdux = c.read(0o32) as u16;
        let cduy = c.read(0o33) as u16;
        c.update_pc(0o2403);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2403..=0o2407).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = readcduk_105(cduz, cdux, cduy, q0);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "156", eng c.read(0o156) as u16, port p.mpac2);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}
