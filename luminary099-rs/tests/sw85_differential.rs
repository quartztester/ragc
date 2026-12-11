//! sw-85 batch-54 differential: MODE2CHK + RRLIMOK (P20-P25.agc fixed b2,
//! COMANCHE-ABSENT) + CHANGEVB (AOTMARK.agc b0o7, COMANCHE-ABSENT, composes
//! the ported MARKTYPE) + GOCLOSE (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21,
//! COMANCHE-ABSENT, LOUPE zero-arm continuation past 0o3623) + R24LEM4
//! (P20-P25.agc b0o24, COMANCHE-ABSENT).
//! Pool hygiene: all five labels absent from scripts/porting_ledger.py and
//! code headings in the .agc (not OCTAL/EQUALS data). Culled this batch:
//! ISSZERO (TC IBNKCALL/WAITLIST multi-bank executive chain, not
//! self-contained), R24END + R24LEM2 (word-0 TC heads into EXECUTIVE with
//! dead tails), DONEYET (TC IBNKCALL chain mid-body).

use agc_sw_support::{changevb, goclose, mode2chk, r24lem4, rrlimok};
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
// MODE2CHK @fixed b2:0o4550..0o4557 (ends 0o4557): CAF 82DEGS(pool 0o4563)
// / AD ITEMP2(0o62) / TC MAGSUB -> composes MAGSUB (0o4512..0o4522 in the
// run window); tail raw-lands the 0o6744/0o6742 b3 relays. Dead tail words
// 0o4554.. never run in ragc. Steps 3+7/8.
// ---------------------------------------------------------------------------
const MODE2CHK_W: [u16; 8] = [0o034563, 0o060062, 0o004512, 0o065673,
                              0o000001, 0o030061, 0o004512, 0o051615];

#[test]
fn mode2chk_diff() {
    for (tag, it2) in [("m1", 0o00000u16), ("m2", 0o077776u16),
                       ("m3", 0o170000u16)] {
        let mut c = win(0o2, 0o4550, &MODE2CHK_W);
        c.write(0o062, it2);
        c.write(REG_A, 0o12345); c.write(REG_L, 0o06000);
        c.write(REG_Q, 0o03333);
        let degs82 = c.read(0o4563);
        let qconst = c.read(0o4553);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !((0o4550..=0o4557).contains(&z)
                 || (0o4512..=0o4522).contains(&z)) { break; }
            c.step(); steps += 1;
            assert!(steps < 14, "{tag}: runaway");
        }
        let p = mode2chk(a0, l0, q0, it2, degs82, qconst);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert!(z == 0o6744 || z == 0o6742, "{tag}: MAGSUB relay land");
        assert_eq!(c.read(REG_Q), 0o4553, "{tag}: DEC-cell Q park");
    }
    // both MAGSUB tail legs must occur across vectors
    let mut lands = std::collections::HashSet::new();
    for it2 in [0o00000u16, 0o077776u16, 0o170000u16] {
        lands.insert(mode2chk(0, 0, 0, it2, 0o16450, 0o65673).z);
    }
    assert!(lands.contains(&0o6744) && lands.contains(&0o6742),
        "both MODE2CHK/MAGSUB tail legs");
}

// ---------------------------------------------------------------------------
// RRLIMOK @fixed b2:0o4560..0o4561: INDEX L folds raw L into the TC word
// (s15f end-around), raw land Z = fold & 0xFFF, Q parks 0o4562. 2 steps.
// ---------------------------------------------------------------------------
const RRLIMOK_W: [u16; 2] = [0o050001, 0o000001];

#[test]
fn rrlimok_diff() {
    for (tag, l0) in [("k0", 0o00000u16), ("k1", 0o00100u16),
                      ("k77", 0o007776u16)] {
        let mut c = win(0o2, 0o4560, &RRLIMOK_W);
        c.write(REG_A, 0o04445); c.write(REG_L, l0);
        c.write(REG_Q, 0o05556);
        let a0 = c.read(REG_A); let l0r = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o4560 || z > 0o4561 { break; }
            c.step(); steps += 1;
            assert!(steps < 5, "{tag}: runaway");
        }
        let p = rrlimok(a0, l0r, q0);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}

// ---------------------------------------------------------------------------
// CHANGEVB @b7:0o2610..0o2614 (ends 0o2614) + MARKTYPE 0o2513..0o2517 in
// the run window. TC Q re-arms IR from REG_Q before clobbering: the cell-2
// dispatch executes the return-address WORD IMAGE as a class-0 TC (lands
// at its own value). Inflight: INDEX/CAF-skip/TC PASTIT (9, Q=0o2615,
// Z=0o2211). Surface: bounce 0o2611 -> real TCF raw-lands DSPV6N79 0o2626
// (7, Q=3 bounce park).
// ---------------------------------------------------------------------------
const CHANGEVB_W: [u16; 5] = [0o002513, 0o012626, 0o051552, 0o032615,
                              0o002211];
const MARKTYPE_W: [u16; 5] = [0o040104, 0o074744, 0o010000, 0o024002,
                              0o000002];

#[test]
fn changevb_diff() {
    for (tag, fw, mkdex) in [("cv-in", 0o00000u16, 0o00002u16),
                             ("cv-surf", 0o00200u16, 0o00000u16)] {
        let mut c = win(0o7, 0o2610, &CHANGEVB_W);
        for (j, w) in MARKTYPE_W.iter().enumerate() {
            assert_eq!(c.read(0o2513 + j), *w,
                "SELFCHECK MARKTYPE cell 0o{:o}", 0o2513 + j);
        }
        c.write(0o104, fw); // FLAGWRD8 era cell
        c.write(0o1552, mkdex); // MKDEX folds the CAF kaddr
        c.write(REG_A, 0o13571); c.write(REG_L, 0o02467);
        c.write(REG_Q, 0o03572);
        let bit8 = c.read(0o4744);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !((0o2610..=0o2614).contains(&z)
                 || (0o2513..=0o2517).contains(&z)
                 || z == 2) { break; }
            c.step(); steps += 1;
            assert!(steps < 13, "{tag}: runaway");
        }
        let vnrow = [c.read(0o2615), c.read(0o2616), c.read(0o2617),
                     c.read(0o2620)];
        let p = changevb(a0, l0, q0, fw, bit8, mkdex, vnrow);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        if tag == "cv-in" {
            assert_eq!(z, 0o2211, "{tag}: PASTIT land");
            assert_eq!(c.read(REG_A), 0o15107, "{tag}: folded CAF A");
            assert_eq!(c.read(REG_Q), 0o2615, "{tag}: PASTIT park");
        } else {
            assert_eq!(z, 0o2626, "{tag}: DSPV6N79 raw land");
        }
    }
}

// ---------------------------------------------------------------------------
// GOCLOSE @b0o21:0o3624..0o3626 (ends 0o3626): EXTEND / DCA 0o3630 (A :=
// se(C(0o3627)) = 2CADR word 0o03270, L := raw C(0o3630)) / DTCB = DXCH 6:
// L <-> BB (window moves), A <-> Z (Z := 0o3270, IR re-armed through the
// moved window; landing not entered). A = 0o3627 = DTCB own+1. 3 steps.
// ---------------------------------------------------------------------------
const GOCLOSE_W: [u16; 3] = [0o000006, 0o033630, 0o052006];

#[test]
fn goclose_diff() {
    for (tag, q0s) in [("g1", 0o04002u16), ("g2", 0o07777u16)] {
        let mut c = win(0o21, 0o3624, &GOCLOSE_W);
        c.write(REG_A, 0o11111); c.write(REG_L, 0o02222);
        c.write(REG_Q, q0s);
        let cadr = c.read(0o3627);
        let bb_live = c.read(0o6);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3624 || z > 0o3626 { break; }
            c.step(); steps += 1;
            assert!(steps < 6, "{tag}: runaway");
        }
        let p = goclose(a0, l0, q0, cadr, bb_live);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(z, 0o3270, "{tag}: CLOSEOUT 2CADR land");
        // window moved: BB cell re-encoded from the parked L word
        let bb = c.read(0o6);
        assert_ne!(bb, bb_live, "{tag}: DTCB moved the bank window");
    }
}

// ---------------------------------------------------------------------------
// R24LEM4 @b0o24:0o3252..0o3254 (ends 0o3254): CAF ZERO(pool 0o4755) /
// TS RADCADR(era 0o1303) / TC 0o3220 (R24LEM2 raw land, not entered),
// Q parks 0o3255. 3 steps.
// ---------------------------------------------------------------------------
const R24LEM4_W: [u16; 3] = [0o034755, 0o055303, 0o003220];

#[test]
fn r24lem4_diff() {
    for (tag, pre) in [("r1", 0o055565u16), ("r2", 0o000001u16)] {
        let mut c = win(0o24, 0o3252, &R24LEM4_W);
        c.write(0o1303, pre); // skew RADCADR: store must zero it
        c.write(REG_A, 0o14444); c.write(REG_L, 0o02222);
        c.write(REG_Q, 0o03333);
        let zero = c.read(0o4755);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3252 || z > 0o3254 { break; }
            c.step(); steps += 1;
            assert!(steps < 6, "{tag}: runaway");
        }
        let p = r24lem4(a0, l0, q0, zero);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "radcadr", eng c.read(0o1303), port p.radcadr);
        assert_eq!(z, 0o3220, "{tag}: R24LEM2 raw land");
        assert_eq!(c.read(REG_Q), 0o3255, "{tag}: TC park");
    }
}
