//! sw-101 (batch 70): ROM-differential tests for the >30-band survivor
//! re-mine roots GOTOGTS (b0o17 2CADR DTCB dispatch,
//! Q,R-AXES_RCS_AUTOPILOT.agc) and C33TEST (b0o6 Chan33 change scanner,
//! T4RUPT_PROGRAM.agc). Engine = ground truth; ports in agc-sw-support
//! must match cell-for-cell.

use agc_sw_support::{c33test_101, gotogts_101, r29dpas1_101};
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
// GOTOGTS @b0o17:0o2636..0o2640: EXTEND / DCA GTSCADR(0o2654: pair
// 0o03076/0o42106 = 2CADR GTS b5) / DTCB(=DXCH 6: L<->BB window moves,
// A<->Z). Ends at GTS raw land 0o3076 (not entered), A = 0o2641 = DTCB
// own+1, Q untouched, 3 steps. GOCLOSE shape (sw-85).
// ---------------------------------------------------------------------------
const GOTOGTS_W: [u16; 3] = [0o000006, 0o032654, 0o052006];

#[test]
fn sw101_gotogts_diff() {
    for (tag, q0s, a0s, l0s) in [
        ("g1", 0o04002u16, 0o11111u16, 0o02222u16),
        ("g2", 0o07777u16, 0o77777u16, 0o76000u16),
    ] {
        let mut c = win(0o17, 0o2636, &GOTOGTS_W);
        c.write(REG_A, a0s); c.write(REG_L, l0s); c.write(REG_Q, q0s);
        // capture operands BEFORE update_pc (sw-99 store-alias rule)
        let cadr_addr = c.read(0o2653) as u16;
        let bb_live = c.read(0o6) as u16;
        let a0 = c.read(REG_A) as u16; let l0 = c.read(REG_L) as u16;
        let q0 = c.read(REG_Q) as u16;
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if z < 0o2636 || z > 0o2640 { break; }
            c.step(); steps += 1;
            assert!(steps < 6, "{tag}: runaway");
        }
        let p = gotogts_101(a0, l0, q0, cadr_addr, bb_live);
        let z = c.read(REG_Z) as u16;
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(z, 0o3076, "{tag}: GTS 2CADR land");
        assert_eq!(cadr_addr, 0o03076, "{tag}: 2CADR addr field");
        let bb = c.read(0o6) as u16;
        assert_ne!(bb, bb_live, "{tag}: DTCB moved the bank window");
    }
}

// ---------------------------------------------------------------------------
// C33TEST @b0o6:0o2374..0o2431: Chan33 change scanner. BZF-taken leg
// lands GLOCKMON 0o2434 (10 steps); fall legs scan the changed-bit loop
// (clamp exit) and end at the INDEX-folded TC C33JMP 0o2763+INCR count,
// Q parks 0o2432. RUPTREG2 (0o71) store is a transient XCH bank-index
// sink: not asserted (QUIKFAZ5 rule).
// ---------------------------------------------------------------------------
const C33TEST_ENTRY: u16 = 0o2374;

#[test]
fn sw101_c33test_diff() {
    for (tag, im, r70s, r71s, q0s) in [
        ("c1", 0o000000u16, 0o000055u16, 0o000066u16, 0o004002u16),
        ("c2", 0o016000, 0o000055, 0o000066, 0o004002),   // BZF taken
        ("c3", 0o040000, 0o000001, 0o000002, 0o007777),
        ("c4", 0o014000, 0o000000, 0o077777, 0o001234),   // 2x INCR leg
        ("c5", 0o054000, 0o000000, 0o000000, 0o000000),   // se-image leg
        ("c6", 0o002000, 0o000077, 0o000001, 0o000001),   // 1-step mask leg
        ("c7", 0o077777, 0o000010, 0o000020, 0o000040),   // -0 BZF taken
    ] {
        let mut c = cpu();
        c.write(0o4, 0o6 << 10);
        c.write(0o1300, im);
        c.write(0o70, r70s);
        c.write(0o71, r71s);
        c.write(REG_Q, q0s);
        // capture operands BEFORE update_pc (sw-99 store-alias rule)
        let imv = c.read(0o1300) as u16;
        let r70v = c.read(0o70) as u16;
        let r71v = c.read(0o71) as u16;
        let q0 = c.read(REG_Q) as u16;
        let mask = c.read(0o5026) as u16;
        let zero = c.read(0o4755) as u16;
        let p13 = c.read(0o4737) as u16;
        let p40 = c.read(0o4740) as u16;
        let p41 = c.read(0o4741) as u16;
        c.update_pc(C33TEST_ENTRY);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if z < 0o2374 || z > 0o2433 { break; }
            c.step(); steps += 1;
            assert!(steps < 64, "{tag}: runaway at z 0o{z:o}");
        }
        let p = c33test_101(imv, r70v, r71v, q0, mask, zero, p13, p40, p41);
        let z = c.read(REG_Z) as u16;
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "imode", eng c.read(0o1300) as u16, port p.imode_new);
        ck!(tag, "r70", eng c.read(0o70) as u16, port p.r70);
        assert!((z == 0o2434 && p.taken) || (z >= 0o2763 && z <= 0o2765),
            "{tag}: landing 0o{z:o} not a C33TEST exit");
    }
}

// ---------------------------------------------------------------------------
// R29DPAS1 @b0o32:0o2564..0o2577 (P20-P25.agc, COMANCHE-ABSENT):
// EXTEND / INDEX Q / DCA LOSSM / INDEX Q / DXCH MPAC+1 / CCS TANG /
// TCF R29DVEND / EXTEND / INDEX Q / DCA LOSVDT/4 / INDEX Q / DAS MPAC+1.
// Q folds every operand; CCS arms: pos 7 steps (TCF), zero 11 (EXTEND
// leg, DCA2), neg 10 (plain INDEX leg, unlatched CA), -0 9 (skip-3 onto
// the plain CA word). All non-pos legs DAS the Q-folded pair; root ends
// at R29DVEND 0o2600 (window-edge fall, not entered).
// ---------------------------------------------------------------------------
const R29DPAS1_W: [u16; 12] = [0o000006, 0o050002, 0o031101, 0o050002,
                               0o052156, 0o011106, 0o012600, 0o000006,
                               0o050002, 0o031761, 0o050002, 0o020156];

#[test]
fn sw101_r29dpas1_diff() {
    for (tag, q0, tang) in [("pos", 0o0002u16, 0o000005u16),
                            ("zero", 0o0002, 0o000000),
                            ("neg", 0o0000, 0o040000),
                            ("m0", 0o0001, 0o077777)] {
        let mut c = win(0o32, 0o2564, &R29DPAS1_W);
        c.write(REG_Q, q0);
        c.write(REG_A, 0o31234);
        c.write(REG_L, 0o42222);
        c.write(0o1100, 0o11101); c.write(0o1101, 0o11102);
        c.write(0o1102, 0o11103); c.write(0o1103, 0o11104);
        c.write(0o1760, 0o17610); c.write(0o1761, 0o17611);
        c.write(0o1762, 0o17612); c.write(0o1763, 0o17613);
        c.write(0o154, 0o01554); c.write(0o155, 0o01555);
        c.write(0o156, 0o01556); c.write(0o157, 0o01557);
        c.write(0o160, 0o01560);
        c.write(0o1106, tang);
        // capture operands BEFORE update_pc (sw-99 store-alias rule)
        let i1 = q0 as usize;
        let (l1, l2) = (c.read(0o1100 + i1) as u16, c.read(0o1101 + i1) as u16);
        let (v1, v2) = (c.read(0o1760 + i1) as u16, c.read(0o1761 + i1) as u16);
        let (m1, m2) = (c.read(0o155 + i1) as u16, c.read(0o156 + i1) as u16);
        let tg = c.read(0o1106) as u16;
        let pca = c.read(0o1761) as u16; // -0 leg CA runs UNfolded (idx consumed)
        let mut steps = 0u32;
        for _ in 0..24 {
            let z = c.read(REG_Z) as u16;
            if z < 0o2564 || z > 0o2577 { break; }
            c.step(); steps += 1;
        }
        assert!(steps < 24, "{tag}: watchdog {steps}");
        let port = r29dpas1_101(0o31234, 0o42222, q0, l1, l2, v1, v2, pca, m1, m2, tg);
        assert_eq!((c.read(REG_Z) as u16, c.read(REG_A) as u16,
                    c.read(REG_L) as u16, c.read(REG_Q) as u16, steps),
                   (port.z, port.a, port.l, port.q, port.steps),
                   "{tag} regs");
        assert_eq!((c.read(0o155 + i1) as u16, c.read(0o156 + i1) as u16),
                   (port.pair_hi, port.pair_lo), "{tag} MPAC pair");
    }
}
