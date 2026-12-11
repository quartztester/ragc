//! sw-89 batch-58 differential: FINETIME (IMU_PERFORMANCE_TESTS_2.agc,
//! Comanche DIFFERS) + FWCOMP / DOPIF+FASTCHNG (THROTTLE_CONTROL_ROUTINES.
//! agc, COMANCHE-ABSENT).  Pool hygiene: none in the PORTED dict; DOIT head
//! 0o2251 is the sweep68-shipped boundary (DOPIF stops one word short).
//! SetUPER1 / AFDUMP / MASSMULT culled: word-0 TC INTPRET / TC MASSMULT and
//! the DMP+TPAGREE interpreter-subroutine chains (rule 5b).

use agc_sw_support::{dopif, finetime, fwcomp};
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
// FINETIME @b0o2-window 0o4102..0o4123 (IMU_PERFORMANCE_TESTS_2.agc):
// INHINT / EXT READ ch4 / TS L / EXT RXOR ch4 / EXT BZMF +4 (full-field
// operand: skip-arm would hit RAM 0o115 — never runs, RXOR-0 leaves A=0 so
// BOTH BZMF skip-arms are unarmed and the whole tail stays live) / ... /
// TC Q (parks Q := 0o4124, Z := 2).  Scalar channels read the boot scaler
// (0, no tick inside the budget) so A is 0 at both BZMFs — deterministic
// 15-dispatch run, no dead leg, no vector for the 0o115 arm (asserted dead
// by construction: RXOR of a zero scaler can only yield 0).
// ---------------------------------------------------------------------------
const FINETIME_W: [u16; 18] = [0o000004, 0o000006, 0o000004, 0o054001,
                               0o000006, 0o006004, 0o000006, 0o014115,
                               0o000006, 0o000004, 0o054001, 0o044733,
                               0o060001, 0o000006, 0o014103, 0o000006,
                               0o000003, 0o000002];

#[test]
fn finetime_diff() {
    for (tag, q0) in [("f-q", 0o006001u16), ("f-q2", 0o000000u16)] {
        let mut c = win(0o2, 0o4102, &FINETIME_W);
        c.write(REG_Q, q0);
        c.write(REG_L, 0o030000); // L skew — overwritten by TS L
        c.write(REG_A, 0o026666); // A skew — overwritten by READ
        let pm = c.read(0o4733); // POSMAX windowed read (dead operand)
        // boot scalar frozen inside the dispatch budget
        assert_eq!(c.read_io(0o4), 0, "{tag}: ch4 boot");
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o4102..=0o4123).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = finetime(pm, q0, 0o030000);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps as u32);
    }
}

// ---------------------------------------------------------------------------
// FWCOMP @b0o31:0o2274..0o2325 (THROTTLE): 26-word straight-line FWEIGHT
// chain; CCS PIF arms {pos 25 / zero 24 / neg 24 / -0 23 steps}; the mid TCF
// is unconditional so pos and zero both jump the second AD ONE.  Operands
// are live windowed reads (fbank pinned 0o31): fetch == data path.
// ---------------------------------------------------------------------------
const FWCOMP_W: [u16; 26] = [0o035000, 0o054002, 0o000006, 0o074746,
                             0o022131, 0o040130, 0o060025, 0o062004,
                             0o074357, 0o022007, 0o000006, 0o010002,
                             0o000006, 0o071612, 0o060000, 0o053611,
                             0o011612, 0o064753, 0o012320, 0o064753,
                             0o000006, 0o071612, 0o000006, 0o010131,
                             0o022007, 0o021611];

#[test]
fn fwcomp_diff() {
    // (tag, PIF raw: pos / zero / neg / -0, L seed)
    for (tag, pif, l0) in [("w-pos", 0o000010u16, 0o000005u16),
                           ("w-zero", 0o000000u16, 0o000005u16),
                           ("w-neg", 0o040010u16, 0o015000u16),
                           ("w-m0", 0o077777u16, 0o000005u16),
                           ("w-pos2", 0o000176u16, 0o040001u16)] {
        let mut c = win(0o31, 0o2274, &FWCOMP_W);
        c.write(0o130, 0o000023); // BUF
        c.write(0o131, 0o000007); // BUF+1 (LXCH target / DV divisor)
        c.write(0o25, 0o000004);  // TIME1 (live readback fed)
        c.write(0o2004, 0o000012); // THROTLAG (live readback fed)
        c.write(0o1612, pif);     // PIF
        c.write(0o1610, 0o000031); // FWEIGHT hi
        c.write(0o1611, 0o000032); // FWEIGHT lo
        c.write(REG_L, l0);
        let (secs, bit6) = (c.read(0o5000), c.read(0o4746));
        let (buf0, buf1) = (c.read(0o130), c.read(0o131));
        let (t1, thl) = (c.read(0o25), c.read(0o2004));
        let (low8, one) = (c.read(0o4357), c.read(0o4753));
        let (fwh, fwl) = (c.read(0o1610), c.read(0o1611));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o2274..=0o2325).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 30, "{tag}: runaway");
        }
        let p = fwcomp(secs, bit6, buf0, buf1, t1, thl, low8, pif, one,
                       fwh, fwl, l0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "buf1", eng c.read(0o131), port p.buf1);
        ck!(tag, "fwh", eng c.read(0o1610), port p.fw_hi);
        ck!(tag, "fwlo", eng c.read(0o1611), port p.fw_lo);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps as u32);
    }
}

// ---------------------------------------------------------------------------
// DOPIF @b0o31:0o2241..0o2250 + FASTCHNG shim (THROTTLE): TC parks Q=0o2242,
// DXCH moves it into A, TC A (word 0) dispatches cell-0 = the return address
// image (bounce parks Q := 1), head = DCA FCODD / TS FCOLD / DXCH PIF /
// DCS FP / DAS PIF, landing on the shipped DOIT head 0o2251 (not entered).
// ---------------------------------------------------------------------------
const DOPIF_W: [u16; 10] = [0o003677, 0o000006, 0o031466, 0o055620,
                            0o053613, 0o000006, 0o041470, 0o021613,
                            0o031612, 0o061606];
const FASTCHNG_W: [u16; 6] = [0o035007, 0o056003, 0o052002, 0o055442,
                              0o022003, 0o000000];

#[test]
fn dopif_diff() {
    for (tag, l0, pif_h, pif_l) in [
        ("d-1", 0o000005u16, 0o000001u16, 0o000002u16),
        ("d-2", 0o000005u16, 0o000003u16, 0o000004u16),
        ("d-3", 0o000176u16, 0o000000u16, 0o000000u16),
    ] {
        let mut c = win(0o31, 0o2241, &DOPIF_W);
        for (j, w) in FASTCHNG_W.iter().enumerate() {
            let cell = if j == 0 { 0o3677 } else { 0o3700 + j as u16 - 1 };
            assert_eq!(c.read(cell as usize), *w, "SELFCHECK FASTCHNG {}", j);
        }
        c.write(0o3, 0o000000);       // EBANK cell
        c.write(REG_L, l0);
        c.write(REG_A, 0o024000);     // skew
        c.write(0o1465, 0o000041);    // FCODD hi
        c.write(0o1466, 0o000042);    // FCODD lo
        c.write(0o1612, pif_h);       // PIF pair
        c.write(0o1613, pif_l);
        c.write(0o1467, 0o000027);    // DCS hi cell
        c.write(0o1470, 0o000020);    // FP / DCS lo cell
        let (e3, eb0) = (c.read(0o5007), c.read(0o3));
        let (fch, fcl) = (c.read(0o1465), c.read(0o1466));
        let (dcsa, dcsl) = (c.read(0o1467), c.read(0o1470));
        let mut steps = 0u32;
        let mut phsmid: Option<u16> = None;
        loop {
            let z = c.read(REG_Z);
            if !(matches!(z, 0o3677 | 0) || (0o3700..=0o3704).contains(&z)
                || (0o2241..=0o2250).contains(&z)) { break; }
            c.step(); steps += 1;
            if z == 0o3702 { phsmid = Some(c.read(0o1442)); } // TS store pin
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = dopif(eb0, e3, l0, fch, fcl, pif_h, pif_l, dcsa, dcsl);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "eb", eng c.read(0o3), port p.eb);
        ck!(tag, "phs", eng phsmid.expect("TS step seen"), port p.phs);
        ck!(tag, "phsh", eng c.read(0o1442), port 0u16); // ebank-shifted away
        ck!(tag, "fcold", eng c.read(0o1620), port p.fcold);
        ck!(tag, "pifh", eng c.read(0o1612), port p.pif_hi);
        ck!(tag, "pifl", eng c.read(0o1613), port p.pif_lo);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps as u32);
    }
}



fn one(inst: u16, setup: impl FnOnce(&mut AgcCpu<'static>))
    -> (u16, u16, u16, [u16; 6]) {
    let mut c = cpu();
    setup(&mut c);
    c.update_pc(0o100); // IR := ROM[0o100]?? no — need inst; use ir override
    c.ir = inst;
    c.write(0o100, inst);
    c.update_pc(0o100);
    c.step();
    (c.read(REG_A), c.read(REG_L), c.read(REG_Q),
     [c.read(0o1), c.read(0o2), c.read(0o3), c.read(0o4), c.read(0o5007), c.read(0o442)])
}

