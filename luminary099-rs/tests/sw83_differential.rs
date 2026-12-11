//! sw-83 batch-52 differential: GWAKE, STRTGYR2, MODEGOOD(+MG2 tail),
//! MODABORT (IMU_MODE_SWITCHING_ROUTINES.agc b0o7; GWAKE/STRTGYR2/MODEGOOD
//! SHARED-VERBATIM in Comanche055, MODABORT DIFFERS) + DONEYET, ZEROLOUP
//! (3-word prefix onto the ported LOUPE head), POSALPH
//! (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21, all COMANCHE-ABSENT).
//! Pool hygiene: CHKCORS kept culled (EXT-INDEX fold leg), IMUPULSE /
//! MODESLP / GWAKE2 hard-culled mid-body-TC/TC-head, MULBUSH culled
//! (CA NEG2 operand 0o7751 = BANK_IDX_REF path, issue #19 class).

use agc_sw_support::{doneyet, gwake, modegood, modabort, posalph, strtgyr2,
                     zeroloup};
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
// GWAKE @b7:0o3365..0o3374 (8 words, ends 0o3374): CCS LGYRO(1311); pos
// runs the unconditional TCF raw-land 0o3363 (REGSLEEP); zero skips it,
// TS MPAC+2(156) / EXT / DCA MPAC(155 pair 154,155) / DXCH BUF2(134 pair
// 133,134) / CAF ONE pool 4753 / TCF GWAKE2 raw 0o3325. Neg/-0 arms are
// excluded restricted-legs (EXTEND-redecoded TS->INDEX fold trap).
// ---------------------------------------------------------------------------
const GWAKE_W: [u16; 8] = [0o11311, 0o13363, 0o54156, 0o00006,
                           0o30155, 0o52134, 0o34753, 0o13325];

#[test]
fn gwake_diff() {
    for (tag, lg) in [("g1", 0o00002u16), ("g2", 0o00000u16)] {
        let mut c = win(0o7, 0o3365, &GWAKE_W);
        c.write(0o1311, lg);
        c.write(0o154, 0o12345); c.write(0o155, 0o66666);
        c.write(0o133, 0o00100); c.write(0o134, 0o00200);
        c.write(REG_A, 0o33333); c.write(REG_L, 0o40000 & 0x7FFF);
        c.write(REG_Q, 0o07654);
        let caf_one = c.read(0o4753);
        let (c154, c155, b2lo, b2hi) =
            (c.read(0o154), c.read(0o155), c.read(0o133), c.read(0o134));
        let a0 = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3365 || z > 0o3374 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = gwake(a0, l0, q0, lg, c154, c155, b2lo, b2hi, caf_one);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "mpac2", eng c.read(0o156), port p.mpac2);
        ck!(tag, "b2lo", eng c.read(0o133), port p.b2lo);
        ck!(tag, "b2hi", eng c.read(0o134), port p.b2hi);
        let want_z = if lg != 0 { 0o3363 } else { 0o3325 };
        assert_eq!(z, want_z, "{tag}: landing");
    }
}

// ---------------------------------------------------------------------------
// STRTGYR2 @b7:0o3402..0o3406 (5 words): CA LGYRO / EXT / MP BIT4(pool
// 4750 raw 0o10) / INDEX A / TCF +1 folded raw land 0o3407+A. A = mag>>11
// (mp upper = (mag*8)>>14): LGYRO 0o10000/0o20000/0o30000 -> Z +2/+4/+6;
// +2/+6 land the OCT table words running as broken class-0 TC lands
// (asserted verbatim, never entered).
// ---------------------------------------------------------------------------
const STRTGYR2_W: [u16; 5] = [0o31311, 0o00006, 0o74750, 0o50000, 0o13407];

#[test]
fn strtgyr2_diff() {
    for (tag, lg) in [("t0", 0o00000u16), ("t1", 0o10000u16),
                      ("t2", 0o20000u16), ("t3", 0o30000u16)] {
        let mut c = win(0o7, 0o3402, &STRTGYR2_W);
        c.write(0o1311, lg);
        c.write(REG_A, 0o00000); c.write(REG_L, 0o55555);
        c.write(REG_Q, 0o01234);
        let bit4 = c.read(0o4750);
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3402 || z > 0o3406 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = strtgyr2(0, l0, q0, lg, bit4);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(z, 0o3407 + (p.a & 0o7777), "{tag}: fold land");
    }
}

// ---------------------------------------------------------------------------
// MODEGOOD @b7:0o3722..0o3725 with MG2 0o3717..0o3721 tail: CCS A reg arms.
// pos -> TCF MODABORT 0o3732; zero -> INCR BUF2(133) + MG2; neg -> MG2;
// -0 -> skip3 lands MODESLP TC head 0o3726 (edge, TC not entered).
// MG2 INDEX RUPTREG2(071) folds TS MODECADR word 55301 -> k 1301+idx.
// ---------------------------------------------------------------------------
const MODEGOOD_W: [u16; 4] = [0o10000, 0o13732, 0o24133, 0o13717];

#[test]
fn modegood_diff() {
    for (tag, a0, r2) in [("m+", 0o20000u16, 0o00000u16),
                          ("m0", 0o00000u16, 0o00001u16),
                          ("m-", 0o177776u16, 0o00002u16),
                          ("m-0", 0o177777u16, 0o00000u16)] {
        let mut c = win(0o7, 0o3722, &MODEGOOD_W);
        c.write(0o071, r2);
        c.write(0o133, 0o01234);
        c.write(0o1301 + r2 as usize, 0o12345);
        c.write(REG_A, a0); c.write(REG_L, 0o42424 & 0x7FFF);
        c.write(REG_Q, 0o05555);
        let buf2_0 = c.read(0o133);
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3717 || z > 0o3725 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = modegood(a0, l0, q0, r2, buf2_0);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "buf2", eng c.read(0o133), port p.buf2);
        if p.steps >= 5 {
            ck!(tag, "mcadr", eng c.read(p.modecadr_k as usize),
                port p.modecadr);
        }
    }
}

// ---------------------------------------------------------------------------
// MODABORT @b7:0o3732..0o3733 (2 words): DXCH BUF2(134 pair 133,134) /
// TC BAILOUT1 raw 0o5706, Q parks own+1 = 0o3734. OCT 31210 dead tail.
// ---------------------------------------------------------------------------
const MODABORT_W: [u16; 2] = [0o52134, 0o05706];

#[test]
fn modabort_diff() {
    for (tag, a0, l0) in [("d1", 0o15252u16, 0o06363u16),
                          ("d2", 0o00000u16, 0o77777u16)] {
        let mut c = win(0o7, 0o3732, &MODABORT_W);
        c.write(0o133, 0o00111); c.write(0o134, 0o00222);
        c.write(REG_A, a0); c.write(REG_L, l0);
        c.write(REG_Q, 0o04321);
        let (b2lo, b2hi) = (c.read(0o133), c.read(0o134));
        let l0r = c.read(REG_L);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3732 || z > 0o3733 { break; }
            c.step(); steps += 1;
            assert!(steps < 5, "{tag}: runaway");
        }
        let p = modabort(a0, l0r, 0o04321, b2lo, b2hi);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "b2lo", eng c.read(0o133), port p.b2lo);
        ck!(tag, "b2hi", eng c.read(0o134), port p.b2hi);
        assert_eq!(z, 0o5706, "{tag}: BAILOUT1 raw land");
        assert_eq!(c.read(REG_Q), 0o3734, "{tag}: TC park");
    }
}

// ---------------------------------------------------------------------------
// DONEYET @b0o21:0o3426..0o3432 (5 words): CCS QRNDXER(066) arms; pos ->
// TCF TIMQGMBL raw 0o3335; zero -> DXCH RUPTREG3(073 pair 072,073) + DXCH
// ITEMP2(063 pair 062,063) + TC IBNKCALL raw 0o4674 Q=0o3433; neg skips
// the first DXCH; -0 runs the TC alone.
// ---------------------------------------------------------------------------
const DONEYET_W: [u16; 5] = [0o10066, 0o13335, 0o52073, 0o52063, 0o04674];

#[test]
fn doneyet_diff() {
    for (tag, qr) in [("y+", 0o00001u16), ("y0", 0o00000u16),
                      ("y-", 0o177776u16), ("y-0", 0o77777u16)] {
        let mut c = win(0o21, 0o3426, &DONEYET_W);
        c.write(0o066, qr);
        c.write(0o072, 0o01201); c.write(0o073, 0o01202);
        c.write(0o062, 0o01301); c.write(0o063, 0o01302);
        c.write(REG_A, 0o14444 & 0x7FFF); c.write(REG_L, 0o25555 & 0x7FFF);
        c.write(REG_Q, 0o02222);
        let (r3lo, r3hi, i2lo, i2hi) =
            (c.read(0o072), c.read(0o073), c.read(0o062), c.read(0o063));
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3426 || z > 0o3432 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = doneyet(a0, l0, q0, qr, r3lo, r3hi, i2lo, i2hi);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "r3lo", eng c.read(0o072), port p.r3lo);
        ck!(tag, "r3hi", eng c.read(0o073), port p.r3hi);
        ck!(tag, "i2lo", eng c.read(0o062), port p.i2lo);
        ck!(tag, "i2hi", eng c.read(0o063), port p.i2hi);
        assert_eq!(z, p.z, "{tag}: landing assert");
    }
}

// ---------------------------------------------------------------------------
// ZEROLOUP @b0o21:0o3615..0o3617 (3-word PREFIX, tail is ported LOUPE):
// CS RCSFLAGS(1262) / MASK CALLGMBL(pool 4747 RAW) / ADS RCSFLAGS, land
// Z=0o3620 (LOUPE head).
// ---------------------------------------------------------------------------
const ZEROLOUP_W: [u16; 3] = [0o41262, 0o74747, 0o27262];

#[test]
fn zeroloup_diff() {
    for (tag, rcs) in [("z1", 0o00005u16), ("z2", 0o77777u16),
                       ("z3", 0o40001u16)] {
        let mut c = win(0o21, 0o3615, &ZEROLOUP_W);
        c.write(0o1262, rcs);
        c.write(REG_A, 0o44444 & 0x7FFF); c.write(REG_L, 0o10000);
        c.write(REG_Q, 0o07777);
        let callgmbl = c.read(0o4747);
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3615 || z > 0o3617 { break; }
            c.step(); steps += 1;
            assert!(steps < 6, "{tag}: runaway");
        }
        let p = zeroloup(0, l0, q0, rcs, callgmbl);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "rcs", eng c.read(0o1262), port p.rcsflags);
        assert_eq!(z, 0o3620, "{tag}: LOUPE head land");
    }
}

// ---------------------------------------------------------------------------
// POSALPH @b0o21:0o3370..0o3401 (10 words): TS ITEMP2(062) / CA BIT1(4753)
// / INDEX QRNDXER(066) / TS NEGUQ word 55501 -> k 1501+idx / CA
// NZACCDOT(063) / EXT / MP BIT12(4740 raw 4000) / AD ITEMP2 / EXT / BZMF
// 063416: taken Z=0o3416, fall Z=0o3402, both 10 steps.
// ---------------------------------------------------------------------------
const POSALPH_W: [u16; 10] = [0o54062, 0o34753, 0o50066, 0o55501, 0o30063,
                              0o00006, 0o74740, 0o60062, 0o00006,
                              0o63416];

#[test]
fn posalph_diff() {
    for (tag, a0, qr, nz) in
        [("p1", 0x1234u16, 0o00000u16, 0o10000u16),
         ("p2", 0x1234u16, 0o00001u16, 0o177776u16),
         ("p3", 0xD224u16, 0o00001u16, 0o00005u16)] {
        let mut c = win(0o21, 0o3370, &POSALPH_W);
        c.write(0o066, qr);
        c.write(0o063, nz);
        c.write(0o1501 + qr as usize, 0o03000);
        c.write(REG_A, a0); c.write(REG_L, 0o06666);
        c.write(REG_Q, 0o01111);
        let (bit1, bit12) = (c.read(0o4753), c.read(0o4740));
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3370 || z > 0o3401 { break; }
            c.step(); steps += 1;
            assert!(steps < 13, "{tag}: runaway");
        }
        let p = posalph(a0, l0, q0, qr, bit1, nz, bit12);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "itemp2", eng c.read(0o062), port p.itemp2);
        ck!(tag, "neguq", eng c.read(p.neguq_k as usize), port p.neguq);
        ck!(tag, "neguq_k", eng 0o1501 + qr as u16, port p.neguq_k);
        assert!(p.z == 0o3416 || p.z == 0o3402, "{tag}: leg z");
    }
    // both legs must actually occur across vectors
    let taken = posalph(0xD224, 0, 0, 1, 0o1, 5, 0o4000).z;
    let fell = posalph(0x1234, 0, 0, 0, 0o1, 0o10000, 0o4000).z;
    assert_eq!((taken, fell), (0o3416, 0o3402), "both BZMF legs covered");
}
