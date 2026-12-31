//! sw-79 batch-48 differential: NEGUSUM, ADDITIN, RSTOFGTS, LONGGYRO, AUG3.
//! Engine (ragc-core on the LUMINARY131 rope, bank-pinned FBANK window) vs
//! the agc-sw-support ports. Every vector asserts registers, step counts
//! and touched cells. Break predicate: Z outside the root's own word
//! window (external TC/TCF/CCS-skip landings and next-section heads all
//! stop BEFORE executing the landing word). NEGATE/GYROEXIT/NEGDRIVE from
//! the batch-48 named pool were found ALREADY PORTED (ledger
//! negate_diff/gyroexit_diff/negdrive_diff) — culled as duplicates, not
//! re-ported here.

use agc_sw_support::{additin, aug3, longgyro, negusum, rstofgts};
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
    c.write(0o3, 1 << 8); // EB=1: window seeds off the Erasable[0] planes
                          // (fix5 stock aliasing at EB=0).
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
// NEGUSUM (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3565, 9-word prefix;
// every leg terminates on the TS L at 0o3575 -> Z = 0o3576)
// ---------------------------------------------------------------------------
const NEGUSUM: [u16; 9] = [
    0o011736, 0o013572, 0o013571, 0o013574, 0o011737,
    0o034753, 0o013575, 0o044753, 0o054001,
];

#[test]
fn negusum_diff() {
    // (tag, high K2THETA raw, low K2THETA+1 raw)
    for (tag, hi, lo) in [
        ("u1-pos",    0o00001u16, 0o00007u16), // pos: low stage never runs
        ("u2-neg",    0o40000, 0o00007),       // neg: TCF POSDRIVE
        ("u3-z-pos",  0o00000, 0o00007),
        ("u4-z-neg",  0o00000, 0o40001),
        ("u5-z-zero", 0o00000, 0o00000),
        ("u6-z-m0",   0o00000, 0o77777),
        ("u7-m0-pos", 0o77777, 0o00007),
        ("u8-m0-neg", 0o77777, 0o40001),
        ("u9-m0-z",   0o77777, 0o00000),
        ("ua-m0-m0",  0o77777, 0o77777),
    ] {
        let mut c = win(0o21, 0o3565, &NEGUSUM);
        c.write(0o1736, hi); c.write(0o1737, lo);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let bit1 = c.read(0o4753);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3565 || z > 0o3575 { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = negusum(0o044444, 0o12345, 0o06666, hi, lo, bit1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ---------------------------------------------------------------------------
// ADDITIN (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3562, 3 words + the
// NEGUSUM block; legs break at the NEGUSUM TS L, Z = 0o3576)
// ---------------------------------------------------------------------------
const ADDITIN: [u16; 12] = [
    0o000006, 0o031742, 0o021737,
    0o011736, 0o013572, 0o013571, 0o013574, 0o011737,
    0o034753, 0o013575, 0o044753, 0o054001,
];

#[test]
fn additin_diff() {
    // (tag, K2CNTRAL pair 1741/1742, K2THETA pair 1736/1737)
    for (tag, (k2c, k2c1), (k2th, k2th1)) in [
        // sums all zero: CCS-high zero arm, CCS-low zero arm.
        ("a1-zerozero", (0o00000u16, 0o00000u16), (0o00000u16, 0o00000u16)),
        // small positive sums -> CCS-high positive.
        ("a2-pos",      (0o00002, 0o00001), (0o00005, 0o00003)),
        // A negative se-image sum 0xC002 -> stored high raw15 0o40002 ->
        // CCS-high negative.
        ("a3-neg",      (0o40000, 0o00001), (0o00002, 0o00001)),
        // -0 sum: 0xFFFF stored -> high raw 0o77777 -> CCS-high -0.
        ("a4-m0",       (0o77777, 0o00001), (0o00000, 0o00001)),
        // lower-half positive overflow: rl = 0x4000 -> ru += 1, rl -> 0;
        // ru = 2 + 0 + 1 = 3 -> CCS-high positive.
        ("a5-lowercar", (0o00002, 0o20000), (0o00000, 0o20000)),
        // negative lower overflow feeding a negative high sum.
        ("a6-negcar",   (0o37777, 0o57777), (0o00001, 0o00001)),
    ] {
        let mut c = win(0o21, 0o3562, &ADDITIN);
        c.write(0o1741, k2c); c.write(0o1742, k2c1);
        c.write(0o1736, k2th); c.write(0o1737, k2th1);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let bit1 = c.read(0o4753);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3562 || z > 0o3575 { break; }
            c.step(); steps += 1;
            assert!(steps < 25, "{tag}: runaway");
        }
        let p = additin(0o044444, 0o12345, 0o06666,
                        k2c, k2c1, k2th, k2th1, bit1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "k2th", eng c.read(0o1736), port p.k2th_m);
        ck!(tag, "k2th1", eng c.read(0o1737), port p.k2th1_m);
        ck!(tag, "k2c", eng c.read(0o1741), port p.k2c); // DCA: read-only
        ck!(tag, "k2c1", eng c.read(0o1742), port p.k2c1);
    }
}

// ---------------------------------------------------------------------------
// RSTOFGTS (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3523, 1-word TC GTSQRT)
// ---------------------------------------------------------------------------
#[test]
fn rstofgts_diff() {
    let mut c = win(0o21, 0o3523, &[0o003440]);
    c.write(REG_A, 0o044444); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
    let mut steps = 0u32;
    while c.read(REG_Z) == 0o3523 {
        c.step(); steps += 1;
        assert!(steps < 5, "runaway");
    }
    let (a, l, q, z, st) = rstofgts(0o044444, 0o12345, 0o06666);
    ck!("rf-a", "a", eng c.read(REG_A), port a);
    ck!("rf-l", "l", eng c.read(REG_L), port l);
    ck!("rf-q", "q", eng c.read(REG_Q), port q); // Q parked 0o3524: observable
    ck!("rf-z", "z", eng c.read(REG_Z), port z);
    ck!("rf-steps", "steps", eng steps, port st);
    assert_eq!(c.read(REG_Q), 0o3524);
}

// ---------------------------------------------------------------------------
// LONGGYRO (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3534, 9 words; every
// leg: TS clamp ALWAYS armed -> MASK re-decode, 8 steps, lands 0o5203)
// ---------------------------------------------------------------------------
const LONGGYRO: [u16; 9] = [
    0o50061, 0o53401, 0o34736, 0o60062, 0o54047,
    0o000006, 0o74742, 0o67750, 0o005203,
];

#[test]
fn longgyro_diff() {
    // (tag, ITEMP1 idx, DXCH low seed, DXCH high seed, ITEMP2 seed)
    for (tag, idx, lo0, hi0, t2) in [
        // Latched MP leg: 0x2000 + 8 = 0x2008, no clamp, 9 steps.
        ("g1-mp",     0o0000u16, 0o00777u16, 0o12345u16, 0o00010u16),
        // ITEMP1 = 2 folds k onto the 1402/1403 pair; AD result 0x4008 ->
        // positive-overflow clamp eats the EXTEND: MASK re-decode, 8 steps.
        ("g2-clamp",  0o0002, 0o00777, 0o12345, 0o20010),
        // -0 ITEMP2: AD wraps back to 0x2000 -> plain MP leg.
        ("g3-m0",     0o0000, 0o00600, 0o40000, 0o77777),
    ] {
        let mut c = win(0o7, 0o3534, &LONGGYRO);
        let k = (0o1401 + idx) & 0o1777;
        c.write(0o61, idx);
        c.write((k - 1) as usize, lo0); c.write(k as usize, hi0);
        c.write(0o62, t2);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let (bit14, bit10, neg3) =
            (c.read(0o4736), c.read(0o4742), c.read(0o7750));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3534 || z > 0o3544 { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = longgyro(0o044444, 0o12345, 0o06666, idx, lo0,
                         hi0, bit14, t2, bit10, neg3);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        // GYROCMD 0o47 = ragc SG_GYROCTR: special-window store is INVISIBLE
        // (sw-35/sw-40 class) — gyrocmd is a documented dead sink, not
        // asserted.
        ck!(tag, "lo", eng c.read((k - 1) as usize), port p.lo_m);
        ck!(tag, "hi", eng c.read(k as usize), port p.hi_m);
    }
}

// ---------------------------------------------------------------------------
// AUG3 (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3541, 4 words: EXTEND /
// MP BIT10 / AD NEG3 / TC WAITLIST — latch live at entry, no re-decode)
// ---------------------------------------------------------------------------
const AUG3: [u16; 4] = [0o000006, 0o74742, 0o67750, 0o005203];

#[test]
fn aug3_diff() {
    for (tag, a0) in [
        ("w1-one",   0o00001u16),   // 1 x BIT10: hi 0, L 0o1000, A -3
        ("w2-big",   0o044444),     // multi-unit augment
        ("w3-m0",    0o77777),      // -0 multiplicand: ragc zero-x-sign leg
    ] {
        let mut c = win(0o7, 0o3541, &AUG3);
        c.write(REG_A, a0); c.write(REG_L, 0o12345); c.write(REG_Q, 0o06666);
        let (bit10, neg3) = (c.read(0o4742), c.read(0o7750));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3541 || z > 0o3544 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = aug3(a0, 0o12345, 0o06666, bit10, neg3);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}
