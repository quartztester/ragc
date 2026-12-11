//! sw-84 batch-53 differential: GYROBUSY, REGSLEEP, GYROAGRE (prefix,
//! IMU_MODE_SWITCHING_ROUTINES.agc b0o7, all SHARED-VERBATIM in
//! Comanche055) + NEXTCORE (DIFFERS), CORFOUND (SHARED-VERBATIM)
//! (EXECUTIVE.agc b0o1) + T4JUMP (DIFFERS, T4RUPT_PROGRAM.agc b0o6)
//! + MAGSUB (COMANCHE-ABSENT, P20-P25.agc b0o2 fixed).
//! Pool hygiene: GYROAGRE ported as a live 9-word prefix ending at TC
//! TPAGREE (TPAGREE itself PORTED; the 0o3350 return leg stays open);
//! sweep surfaced 1090 SELFCHECK-OK unported labels, 87 in-family size
//! 8-40; culled here: FINDVAC2 (label-only line, dump-unsafe), NORMT4
//! (pseudo-op word tail runs as live junk), NOEND (section-extract 1
//! word, chained tail), SOMEKEY (ch16 RAND hardwired 0 => single weak
//! leg, deferred to weak-leg tier).

use agc_sw_support::{corfound, gyroagre, gyrobusy, magsub, nextcore,
                     regsleep, t4jump};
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
// GYROBUSY @b7:0o3360..0o3364 (5 words, ends 0o3364): EXTEND / DCA BUF2
// (pair 133->A 134->L) / DXCH MPAC(154/155) / CAF LGWAKE(cell 3375) / TCF
// JOBSLEEP raw 0o5133. Q untouched.
// ---------------------------------------------------------------------------
const GYROBUSY_W: [u16; 5] = [0o00006, 0o30134, 0o52155, 0o33375, 0o15133];

#[test]
fn gyrobusy_diff() {
    for (tag, b2lo, b2hi, mp, mp1) in
        [("u1", 0o00100u16, 0o00200u16, 0o12345u16, 0o66666u16),
         ("u2", 0o00001u16, 0o77777u16, 0o00007u16, 0o00000u16)] {
        let mut c = win(0o7, 0o3360, &GYROBUSY_W);
        c.write(0o133, b2lo); c.write(0o134, b2hi);
        c.write(0o154, mp); c.write(0o155, mp1);
        c.write(REG_A, 0o33333); c.write(REG_L, 0o04000);
        c.write(REG_Q, 0o07654);
        let lgwake = c.read(0o3375);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3360 || z > 0o3364 { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = gyrobusy(a0, l0, q0, b2lo, b2hi, mp, mp1, lgwake);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "mpac", eng c.read(0o154), port p.mpac);
        ck!(tag, "mpac1", eng c.read(0o155), port p.mpac_1);
        assert_eq!(z, 0o5133, "{tag}: JOBSLEEP raw land");
        assert_eq!(c.read(0o133), b2lo, "{tag}: SWRETURN lo intact");
        assert_eq!(c.read(0o134), b2hi, "{tag}: SWRETURN hi intact");
    }
}

// ---------------------------------------------------------------------------
// REGSLEEP @b7:0o3363..0o3364 (2 words): CAF LGWAKE / TCF JOBSLEEP.
// ---------------------------------------------------------------------------
const REGSLEEP_W: [u16; 2] = [0o33375, 0o15133];

#[test]
fn regsleep_diff() {
    for (tag, l0) in [("r1", 0o04000u16), ("r2", 0o02222u16)] {
        let mut c = win(0o7, 0o3363, &REGSLEEP_W);
        c.write(REG_A, 0o33333); c.write(REG_L, l0);
        c.write(REG_Q, 0o07654);
        let lgwake = c.read(0o3375);
        let a0 = c.read(REG_A); let l0r = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3363 || z > 0o3364 { break; }
            c.step(); steps += 1;
            assert!(steps < 5, "{tag}: runaway");
        }
        let p = regsleep(a0, l0r, q0, lgwake);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(z, 0o5133, "{tag}: JOBSLEEP raw land");
    }
}

// ---------------------------------------------------------------------------
// GYROAGRE @b7:0o3337..0o3347 (9-word live prefix, ends 0o3347 TC TPAGREE):
// DOUBLE assembles as AD A (0o60000). EXTEND latch survives INDEX: DCA word
// 0o31401+idx runs EXTENDED, EB-window pair (1400+idx, 1401+idx). Fold
// restricted: raw A after the two ADs in 0..2. TC parks Q=0o3350, raw land
// Z=0o7262.
// ---------------------------------------------------------------------------
const GYROAGRE_W: [u16; 9] = [0o54157, 0o60000, 0o60061, 0o54160, 0o00006,
                              0o50000, 0o31401, 0o52155, 0o07262];

#[test]
fn gyroagre_diff() {
    for (tag, a0, it1, widx) in [("g1", 0o00000u16, 0o00001u16, 0o0001u16),
                                 ("g2", 0o00001u16, 0o00000u16, 0o0002u16)] {
        let mut c = win(0o7, 0o3337, &GYROAGRE_W);
        c.write(0o061, it1);
        for (i, cc) in [0o1400usize, 0o1401, 0o1402, 0o1403].iter().enumerate()
        {
            c.write(*cc, 0o1000 + i as u16);
        }
        c.write(0o154, 0o12345); c.write(0o155, 0o66666);
        c.write(REG_A, a0); c.write(REG_L, 0o04000);
        c.write(REG_Q, 0o07654);
        let win4 = [c.read(0o1400), c.read(0o1401), c.read(0o1402),
                    c.read(0o1403)];
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3337 || z > 0o3347 { break; }
            c.step(); steps += 1;
            assert!(steps < 11, "{tag}: runaway");
        }
        let p = gyroagre(a0, l0, q0, it1, win4, 0o12345, 0o66666);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "mpac3", eng c.read(0o157), port p.mpac3);
        ck!(tag, "mpac4", eng c.read(0o160), port p.mpac4);
        ck!(tag, "mpac", eng c.read(0o154), port p.mpac);
        ck!(tag, "mpac1", eng c.read(0o155), port p.mpac_1);
        ck!(tag, "idx", eng widx, port p.idx);
        assert_eq!(z, 0o7262, "{tag}: TPAGREE raw land");
        assert_eq!(c.read(REG_Q), 0o3350, "{tag}: TC park");
    }
}

// ---------------------------------------------------------------------------
// MAGSUB @b2 fixed:0o4512..0o4522 (9 words, ends 0o4522). Legs: first BZMF
// fall (A in (0,0x8000)) skips COM, costs 7; first taken runs COM
// (raw !A); tail leg taken Z=0o6744, fall Z=0o6742 (raw lands, not
// entered). AD folds Q -> AD C(Q): seeds use real parked DEC cell 0o4553
// (ROM 0o65673) and era cell 0o1000 (positive const, fall+fall leg).
// ---------------------------------------------------------------------------
const MAGSUB_W: [u16; 9] = [0o00006, 0o64515, 0o14516, 0o40000, 0o50002,
                            0o60000, 0o00006, 0o66744, 0o16742];

#[test]
fn magsub_diff() {
    for (tag, a0, q0, era) in
        [("s1", 0x1000u16, 0o4553u16, 0u16),     // fall-first, tail taken
         ("s2", 0x8000u16, 0o4553u16, 0u16),     // taken-first, tail fall (8)
         ("s3", 0x0000u16, 0o4553u16, 0u16),     // taken-first, tail taken
         ("s4", 0x1000u16, 0o1000u16, 0o00005)]  // fall+fall
    {
        let mut c = win(0o2, 0o4512, &MAGSUB_W);
        c.write(REG_A, a0); c.write(REG_L, 0o06000);
        c.write(REG_Q, q0);
        if era != 0 { c.write(0o1000, era); }
        let qconst = c.read(q0 as usize);
        let a_seed = c.read(REG_A); let l0 = c.read(REG_L);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o4512 || z > 0o4522 { break; }
            c.step(); steps += 1;
            assert!(steps < 11, "{tag}: runaway");
        }
        let p = magsub(a_seed, l0, q0, qconst);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert!(z == 0o6744 || z == 0o6742, "{tag}: tail land");
    }
    // both tail legs must occur
    let mut taken = 0; let mut fell = 0;
    for (a0, q0) in [(0x1000u16, 0o4553u16), (0x8000, 0o4553)] {
        match magsub(a0, 0, q0, 0o65673).z { 0o6744 => taken += 1,
                                              _ => fell += 1 }
    }
    assert_eq!((taken, fell), (1, 1), "both MAGSUB tail legs");
}

// ---------------------------------------------------------------------------
// NEXTCORE @b1:0o2675..0o2703 (7 words, ends 0o2703 TC BAILOUT1, OCT 31202
// dead tail). CCS EXECTEM2 arm table (probe-verified): pos Z=0o2631 4 steps;
// zero LXCH+CA Q+TC 6; neg CA Q+TC 5; -0 TC 4 A=0.
// ---------------------------------------------------------------------------
const NEXTCORE_W: [u16; 7] = [0o33034, 0o26064, 0o10062, 0o12631, 0o22061,
                              0o30002, 0o05706];

#[test]
fn nextcore_diff() {
    for (tag, seed) in [("n+", 0o00002u16), ("n0", 0o00000u16),
                        ("n-", 0o177776u16), ("n-0", 0o77777u16)] {
        let mut c = win(0o1, 0o2675, &NEXTCORE_W);
        c.write(0o062, seed); c.write(0o064, 0o00001);
        c.write(0o061, 0o07777);
        c.write(REG_A, 0o11111); c.write(REG_L, 0o02222);
        c.write(REG_Q, 0o03333);
        let coreinc = c.read(0o3034);
        let (loc0, e2, e1) = (c.read(0o064), c.read(0o062), c.read(0o061));
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2675 || z > 0o2703 { break; }
            c.step(); steps += 1;
            assert!(steps < 9, "{tag}: runaway");
        }
        let p = nextcore(a0, l0, q0, coreinc, loc0, e2, e1);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "locctr", eng c.read(0o064), port p.locctr);
        ck!(tag, "exectem1", eng c.read(0o061), port p.exectem1);
        let want = if seed != 0 && seed <= 0o37777 { 0o2631 } else { 0o5706 };
        assert_eq!(z, want, "{tag}: landing");
    }
}

// ---------------------------------------------------------------------------
// CORFOUND @b1:0o2637..0o2651 (11 words, ends 0o2651 TS FIXLOC, land pin
// 0o2652 SPECTEST head). Folded TS stores walk on negative LOCCTR seeds
// (idx = rd15 view: 0o77776/0o77777 -> 0xFFFF -> k 166/165).
// ---------------------------------------------------------------------------
const CORFOUND_W: [u16; 11] = [0o30063, 0o50064, 0o54167, 0o75004, 0o50064,
                               0o54166, 0o10064, 0o12662, 0o54121, 0o30166,
                               0o54120];

#[test]
fn corfound_diff() {
    for (tag, seed) in [("c+", 0o00002u16), ("c0", 0o00000u16),
                        ("c-", 0o177776u16), ("c-0", 0o77777u16)] {
        let mut c = win(0o1, 0o2637, &CORFOUND_W);
        c.write(0o063, 0o00007); c.write(0o064, seed);
        for cc in [0o164usize, 0o165, 0o166, 0o167, 0o170, 0o171] {
            c.write(cc, 0o05000 + cc as u16);
        }
        c.write(0o120, 0o07000); c.write(0o121, 0o07001);
        c.write(REG_A, 0o14444); c.write(REG_L, 0o02222);
        c.write(REG_Q, 0o03333);
        let (np, lc, low9) = (c.read(0o063), c.read(0o064), c.read(0o5004));
        let (p166, o121, f120) = (c.read(0o166), c.read(0o121), c.read(0o120));
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2637 || z > 0o2651 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = corfound(a0, l0, q0, np, lc, low9, p166, o121, f120);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "prio", eng c.read(p.prio_k as usize), port p.prio);
        ck!(tag, "push", eng c.read(p.push_k as usize), port p.push);
        ck!(tag, "ovfind", eng c.read(0o121), port p.ovfind);
        ck!(tag, "fixloc", eng c.read(0o120), port p.fixloc);
        assert_eq!(z, p.z, "{tag}: landing pin");
    }
    // pos leg lands the SETLOC raw land; skip arms land SPECTEST head
    assert_eq!(corfound(0, 0, 0, 7, 2, 0o777, 0, 0, 0).z, 0o2662);
    assert_eq!(corfound(0, 0, 0, 7, 0, 0o777, 0, 0, 0).z, 0o2652);
}

// ---------------------------------------------------------------------------
// T4JUMP @b6:0o2116..0o2117 (2 words + 8-word table): INDEX RUPTREG1 / TCF
// +1 folded raw land 0o2120+RUPTREG1 (table words TC/TCF, never entered).
// ---------------------------------------------------------------------------
const T4JUMP_W: [u16; 2] = [0o50070, 0o12120];

#[test]
fn t4jump_diff() {
    for (tag, r1) in [("j0", 0o00000u16), ("j3", 0o00003u16),
                      ("j7", 0o00007u16)] {
        let mut c = win(0o6, 0o2116, &T4JUMP_W);
        c.write(0o070, r1);
        c.write(REG_A, 0o01111); c.write(REG_L, 0o02222);
        c.write(REG_Q, 0o03333);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o2116 || z > 0o2117 { break; }
            c.step(); steps += 1;
            assert!(steps < 5, "{tag}: runaway");
        }
        let p = t4jump(a0, l0, q0, r1);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(z, 0o2120 + r1, "{tag}: folded table land");
    }
}
