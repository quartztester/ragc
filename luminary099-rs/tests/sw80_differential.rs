//! sw-80 batch-49 differential: LASTSEG, FUNCT2, ROOTCYCL, GTSQRT (head),
//! IMUZERO (prefix), LOUPE. Engine (ragc-core on the LUMINARY131 rope,
//! bank-pinned FBANK window) vs the agc-sw-support ports. Break predicate:
//! Z outside the root's own word window (external landings and next-label
//! heads stop BEFORE executing the landing word). Named-pool culls this
//! batch: ROOTHALF is an OCTAL data constant (0o26501), not an executable
//! routine — hard cull; COARS2 is a bounded loop that in-lines the already
//! ported COMPOS/COMNEG/NEXTCDU sub-roots with three external exits —
//! deferred to batch 50 (deepest real-logic shape in the pool).

use agc_sw_support::{funct2, gtsqrt, imuzero, lastseg, loupe, rootcycl};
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
// LASTSEG (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3521, 5 words + 2CADR
// data tail). TS GYROCMD clamp (raw-A 0x4000/0x8000 mirror) eats the
// EXTEND -> MP word re-decodes plain cls7 MASK (4 steps vs 5). GYROCMD
// cell 0o47 = special window: store INVISIBLE, documented dead sink.
// ---------------------------------------------------------------------------
const LASTSEG: [u16; 5] = [0o054047, 0o000006, 0o074742, 0o066250, 0o005203];

#[test]
fn lastseg_diff() {
    // (tag, A seed raw16)
    for (tag, a0) in [
        ("s1-mp",   0o000001u16),  // 1 x BIT10: MP leg
        ("s2-mp-b", 0o044444),     // big MP leg
        ("s3-mp-m0", 0o77777),     // -0 multiplicand leg
        ("s4-clmp", 0o040001),     // positive-overflow clamp -> MASK
        ("s5-clmn", 0o140005),     // negative-overflow clamp -> MASK
    ] {
        let mut c = win(0o7, 0o3521, &LASTSEG);
        c.write(REG_A, a0); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let (bit10, three) = (c.read(0o4742), c.read(0o6250));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3521 || z > 0o3525 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = lastseg(a0, 0o12345, 0o06666, bit10, three);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(c.read(REG_Q), 0o3526, "{tag}: WAITLIST trampoline park");
    }
}

// ---------------------------------------------------------------------------
// FUNCT2 (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3246, 3 words): EXTEND /
// DCA A2CNTRAL / DAS K2CNTRAL, falls into FUNCT3 (Z = 0o3251 pin).
// ---------------------------------------------------------------------------
const FUNCT2: [u16; 3] = [0o000006, 0o031746, 0o021742];

#[test]
fn funct2_diff() {
    // (tag, A2 pair 1745/1746, K2 pair 1741/1742)
    for (tag, (a2u, a2l), (k2u, k2l)) in [
        ("f1-zero", (0o00000u16, 0o00000u16), (0o00000u16, 0o00000u16)),
        ("f2-pos",  (0o00002u16, 0o00001u16), (0o00005u16, 0o00003u16)),
        ("f3-neg",  (0o40000u16, 0o00001u16), (0o00002u16, 0o00001u16)),
        ("f4-m0",   (0o77777u16, 0o00001u16), (0o00000u16, 0o00001u16)),
        // lower carry: 0o20000 + 0o20000 = bit-14 overflow -> token +1
        ("f5-lcar", (0o00002u16, 0o20000u16), (0o00000u16, 0o20000u16)),
        // negative overflow token from the high pair
        ("f6-nofl", (0o37777u16, 0o57777u16), (0o00001u16, 0o00001u16)),
    ] {
        let mut c = win(0o21, 0o3246, &FUNCT2);
        c.write(0o1745, a2u); c.write(0o1746, a2l);
        c.write(0o1741, k2u); c.write(0o1742, k2l);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3246 || z > 0o3250 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = funct2(0o044444, 0o12345, 0o06666, a2u, a2l, k2u, k2l);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port 0o06666); // DCA/DAS: untouched
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "k2u", eng c.read(0o1741), port p.k2lo);
        ck!(tag, "k2l", eng c.read(0o1742), port p.k2hi);
        ck!(tag, "a2u", eng c.read(0o1745), port a2u); // DCA read-only
        ck!(tag, "a2l", eng c.read(0o1746), port a2l);
    }
}

// ---------------------------------------------------------------------------
// ROOTCYCL (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3635, 8 words):
/// TS SCRATCH / TS SR / CA HALFARG / ZL(=LXCH 7!) / EXTEND / DV SCRATCH /
// AD SR / TC Q. Clamp leg eats the TS SR (7 steps vs 8). SR (cell 0o21)
// is the edit shift register (v>>1 | v&0o40000 store port).
// ---------------------------------------------------------------------------
const ROOTCYCL: [u16; 8] = [0o055745, 0o054021, 0o031746, 0o022007,
                            0o000006, 0o011745, 0o060021, 0o000002];

#[test]
fn rootcycl_diff() {
    // (tag, A guess, HALFARG raw, SR seed raw). ragc cell 7 = REG_ZERO
    // (hardwired read 0), so the ZL leg drives DV's lower half to 0.
    for (tag, a0, halfarg, srseed) in [
        ("r1-mp",   0o00004u16, 0o00010u16, 0o00000u16),
        ("r2-big",  0o00020u16, 0o00400u16, 0o00007u16),
        // |upper| == |divisor| equal-magnitude DV arm
        ("r3-abseq", 0o00004u16, 0o00004u16, 0o00000u16),
        // zero dividend (HALFARG 0 -> upper 0, ZL forces lower 0) arm
        ("r4-zdiv", 0o00002u16, 0o00000u16, 0o00011u16),
        // negative HALFARG -> negative DV quotient legs
        ("r4b-neg", 0o00004u16, 0o40010u16, 0o00000u16),
        // clamp legs: eat the TS SR, SR keeps its seed view
        ("r5-clmp", 0o040001u16, 0o00010u16, 0o00005u16),
        ("r6-clmn", 0o140005u16, 0o00400u16, 0o00005u16),
    ] {
        let mut c = win(0o21, 0o3635, &ROOTCYCL);
        c.write(0o1746, halfarg);
        c.write(0o21, srseed);
        let sr0 = c.read(0o21);
        c.write(REG_A, a0); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3635 || z > 0o3644 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = rootcycl(a0, 0o12345, 0o06666, halfarg, sr0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "scratch", eng c.read(0o1745), port p.scratch);
        ck!(tag, "sr", eng c.read(0o21), port p.sr);
        ck!(tag, "r7", eng c.read(7), port p.r7);
    }
}

// ---------------------------------------------------------------------------
// GTSQRT head prefix (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3440,
// words 0o3440..0o3452): CCS FUNCTION dispatcher + in-root ZEROOT tail.
// GOODARG/ZEROHIGH are ported-label raw landing pins (break predicate).
// ---------------------------------------------------------------------------
const GTSQRT: [u16; 11] = [0o011750, 0o013457, 0o013444, 0o013450, 0o031751,
                           0o000006, 0o063450, 0o013453, 0o034755, 0o055740,
                           0o000002];

#[test]
fn gtsqrt_diff() {
    // (tag, FUNCTION raw, FUNCTION+1 raw)
    for (tag, fhi, flo) in [
        ("q1-pos",   0o00005u16, 0o00007u16), // TCF GOODARG pin
        ("q2-neg",   0o40005u16, 0o00007u16), // TCF ZEROOT -> TC Q
        ("q3-z-take", 0o00000u16, 0o00000u16), // BZMF taken -> ZEROOT
        ("q4-z-fall", 0o00000u16, 0o00007u16), // BZMF fall -> TCF ZEROHIGH
        ("q5-z-neg", 0o00000u16, 0o40001u16), // se >= 0x8000 -> BZMF taken
        ("q6-m0-take", 0o77777u16, 0o00000u16),
        ("q7-m0-fall", 0o77777u16, 0o00007u16),
    ] {
        let mut c = win(0o21, 0o3440, &GTSQRT);
        c.write(0o1750, fhi); c.write(0o1751, flo);
        c.write(0o1740, 0o00777); // SHFTFLAG skew: only ZEROOT legs wipe it
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3440 || z > 0o3452 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = gtsqrt(0o044444, 0o12345, 0o06666, fhi, flo, 0o00777);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "shft", eng c.read(0o1740), port p.shftflag);
    }
}

// ---------------------------------------------------------------------------
// IMUZERO prefix (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o2705, words
// 0o2705..0o2714): INHINT / CS DSPTAB+11D / MASK BITS4&6 / CCS A.
// BITS4&6 raw 0o50 -> mask image < 0x4000: CCS neg/-0 arms structurally
// DEAD (assert-restricted, documented). Landing pins: IMUZEROA 0o2715,
// TC ALARM raw data 0o5567 (Q parked 0o2713).
// ---------------------------------------------------------------------------
const IMUZERO: [u16; 8] = [0o000004, 0o041035, 0o074771, 0o010000,
                           0o012715, 0o005567, 0o000206, 0o013650];

#[test]
fn imuzero_diff() {
    // (tag, DSPTAB+11D cell seed)
    for (tag, dsp) in [
        ("z1-zero", 0o00777u16), // ~se(0o777) & 0o50 = 0 -> TC ALARM
        ("z2-pos50", 0o00000u16), // ~0 & 0o50 = 0o50 -> TCF IMUZEROA
        ("z3-pos10", 0o177767u16), // ~0x7FFF & 0o50: bit-3-only image
    ] {
        let mut c = win(0o7, 0o2705, &IMUZERO);
        c.write(0o1035, dsp);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let bits46 = c.read(0o4771);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2705 || z > 0o2714 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = imuzero(0o044444, 0o12345, 0o06666, dsp, bits46);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ---------------------------------------------------------------------------
// LOUPE (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3620, words
// 0o3620..0o3626): CCS QRCNTR / TCF GOQTRIMG / CA SAVESR / TS SR /
// EXTEND / DCA CLOSEADR / DTCB. ragc decodes DTCB (word 0o52006) as
// DXCH 6: L <-> BB cell 6, A <-> Z/PC cell 5, IR re-armed from Z. The
// post-DXCH PC cell = oc(DCA upper) = 0o3270, the harness break value.
// ---------------------------------------------------------------------------
const LOUPE: [u16; 7] = [0o011747, 0o013114, 0o031505, 0o054021,
                         0o000006, 0o033630, 0o052006];

#[test]
fn loupe_diff() {
    // (tag, QRCNTR raw, SAVESR raw, SR seed)
    for (tag, qrc, savesr, srseed) in [
        ("p1-pos",  0o00002u16, 0o00007u16, 0o00003u16), // TCF GOQTRIMG pin
        ("p2-zero", 0o00000u16, 0o00007u16, 0o00003u16), // CA/TS/DCA/DTCB
        ("p3-neg",  0o40005u16, 0o00007u16, 0o00003u16), // TS SR stores token
        ("p4-m0",   0o77777u16, 0o00007u16, 0o00003u16), // skip to EXTEND
    ] {
        let mut c = win(0o21, 0o3620, &LOUPE);
        c.write(0o1747, qrc);
        c.write(0o1505, savesr);
        c.write(0o21, srseed);
        let sr0 = c.read(0o21);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (bb6, dcau, dcal) =
            (c.read(6), c.read(0o3627), c.read(0o3630));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3620 || z > 0o3626 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = loupe(0o044444, 0o12345, 0o06666, qrc, savesr, sr0,
                      bb6, dcau, dcal);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "sr", eng c.read(0o21), port p.sr);
        ck!(tag, "bb", eng c.read(6), port p.bb);
    }
}
