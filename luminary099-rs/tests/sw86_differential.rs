//! sw-86 batch-55 differential: ENDMODE + GOODEND + MAJ- + NEXTCDU
//! (IMU_MODE_SWITCHING_ROUTINES.agc b0o7) + CHKTEMX (SERVICER.agc b0o37,
//! COMANCHE SHARED VERBATIM vs SERVICER207; MAJ-/NEXTCDU SHARED VERBATIM;
//! ENDMODE/GOODEND COMANCHE DIFFERS).
//! Pool hygiene: none of the five labels is a PORTED dict entry in
//! scripts/porting_ledger.py (NEXTCDU appeared only as a COARS2-inlined
//! sub-root comment — no standalone test existed) and every .agc label line
//! is a code heading. ENDMODE was carried in the batch-54 pool as "ENMODE"
//! (typo; label absent from symtab — resolved to ENDMODE @0o3677).

use agc_sw_support::{chktemx, endmode, goodend, majneg, minneg, nextcdu};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use ragc_core::utils::overflow_correction;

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
/// s15_add fold mirror for expected-kaddr assertions (engine-verified
/// helper semantics, recomputed independently of the port).
fn s15f(ir: u16, idx: u16) -> u16 {
    let mut r = ir as u32 + idx as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16
}
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o}/{:04X} port {:06o}/{:04X}",
            $tag, $name, $e, $e, $p, $p);
    };
}

// ---------------------------------------------------------------------------
// ENDMODE @b7:0o3677..0o3702 (COMANCHE differs, continuation-label style):
// CA RUPTREG3 / INDEX RUPTREG2 / TS MODECADR(0o1301+fold) / TCF TASKOVER.
// Single straight leg; fold selects the MODECADR slot; TCF raw-lands
// fixed-bank 0o5261 (not entered), no Q park. 4 steps.
// ---------------------------------------------------------------------------
const ENDMODE_W: [u16; 4] = [0o030072, 0o050071, 0o055301, 0o015261];

#[test]
fn endmode_diff() {
    for (tag, ru2, ru3) in [("e0", 0o000001u16, 0o000001u16),
                            ("e1", 0o000002u16, 0o012345u16),
                            ("e2", 0o000000u16, 0o077776u16)] {
        let mut c = win(0o7, 0o3677, &ENDMODE_W);
        c.write(0o071, ru2);
        c.write(0o072, ru3);
        c.write(REG_A, 0o44444); c.write(REG_L, 0o05555);
        c.write(REG_Q, 0o06666);
        let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3677..=0o3702).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = endmode(0o44444, l0, q0, ru2, ru3);
        ck!(tag, "k",  eng s15f(0o55301, ru2) & 0o1777, port p.modecadr_k);
        ck!(tag, "mc", eng c.read(p.modecadr_k as usize), port p.modecadr);
        ck!(tag, "a",  eng c.read(REG_A), port p.a);
        ck!(tag, "l",  eng c.read(REG_L), port p.l);
        ck!(tag, "q",  eng c.read(REG_Q), port p.q);
        ck!(tag, "z",  eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(p.z, 0o5261, "{tag}: TASKOVER raw land");
        assert_eq!(c.read(0o072), ru3, "{tag}: RUPTREG3 untouched");
    }
}

// ---------------------------------------------------------------------------
// GOODEND @b7:0o3656..0o3670 (COMANCHE DIFFERS: TCF +2, no EXTEND/BZF):
// CCS MODECADR arm table; -0 skip-3 lands the BZF word UNLATCHED = plain
// TCF 0o3700 (never a latched BZF). Wake chain ends TC JOBWAKE 0o5137,
// Q park own+1 = 0o3671.
// ---------------------------------------------------------------------------
const GOODEND_W: [u16; 13] = [0o054071, 0o044753, 0o054072, 0o050071,
                              0o011301, 0o013667, 0o013677, 0o000006,
                              0o013700, 0o034755, 0o050071, 0o057301,
                              0o005137];

#[test]
fn goodend_diff() {
    let one = { let mut c = cpu(); c.read(0o4753) };
    let zero = { let mut c = cpu(); c.read(0o4755) };
    assert_eq!(one, 0o000001); assert_eq!(zero, 0o000000);
    // (tag, a0 [device index seed], MODECADR-slot raw seed)
    for (tag, a0, mcv) in [("g-pos", 0o000002u16, 0o000005u16),
                           ("g-zero", 0o000000u16, 0o000000u16),
                           ("g-neg", 0o000001u16, 0o070000u16),
                           ("g-bzf", 0o000001u16, 0o077776u16),
                           ("g-m0", 0o000001u16, 0o077777u16)] {
        let mut c = win(0o7, 0o3656, &GOODEND_W);
        let idx = overflow_correction(a0) & 0o77777; // TS store = wr15(a0)
        let k = s15f(0o11301, idx) & 0o1777;
        c.write(k as usize, mcv);
        c.write(REG_A, a0); c.write(REG_L, 0o01010);
        c.write(REG_Q, 0o02020);
        let a0r = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3656..=0o3672).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 16, "{tag}: runaway");
        }
        let p = goodend(a0r, l0, q0, mcv, one, zero);
        ck!(tag, "ccsk", eng k, port p.ccs_k);
        ck!(tag, "xchk", eng s15f(0o57301, idx) & 0o1777, port p.xch_k);
        ck!(tag, "ru2", eng c.read(0o071), port p.ru2);
        ck!(tag, "ru3", eng c.read(0o072), port p.ru3);
        ck!(tag, "mc", eng c.read(k as usize), port p.mcadr);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        match tag {
            "g-pos" => { assert_eq!((p.z, p.steps), (0o5137, 10)); }
            "g-zero" => { assert_eq!((p.z, p.steps), (0o3677, 6)); }
            "g-neg" => { assert_eq!((p.z, p.steps), (0o5137, 11)); }
            "g-bzf" => { assert_eq!((p.z, p.steps), (0o3700, 7)); }
            _ => { assert_eq!((p.z, p.steps), (0o3700, 6)); }
        }
    }
}

// ---------------------------------------------------------------------------
// MAJ- @b7:0o3600..0o3616 (COMANCHE SHARED VERBATIM): EXT DCS GYROFRAC /
// DAS RUPTREG1 pair / ITEMP4+BIT9 / EXT WOR CHAN14 / pair re-setup / MASK
// LOW7(pool 0o6077) / COM / XCH RUPTREG2 / COM / TCF GMERGE 0o3471.
// Straight-line 15 steps; A/L seeds DEAD (DCS overwrites both).
// ---------------------------------------------------------------------------
/// MAJ-'s MASK LOW7 pool operand: the engine's `mask` masks via
/// `get_kaddr()` (FULL 12 bits, instr/logic.rs), so this reads fixed-bank
/// 3 cell 0o6077, NOT the &0o1777 era alias 0o0077.
#[test]
fn maj_low7_full12_mask_addr() {
    let mut c = cpu();
    assert_eq!(c.read(0o6077), 0o000177, "MASK k=0o6077 pool read");
    c.write(0o0077, 0o000000);
    assert_eq!(c.read(0o6077), 0o000177, "alias write must not touch pool");
}

const MAJ_W: [u16; 15] = [0o000006, 0o043621, 0o020071, 0o030064,
                          0o064743, 0o000006, 0o005014, 0o040070,
                          0o054070, 0o040071, 0o076077, 0o040000,
                          0o056071, 0o040000, 0o013471];

#[test]
fn majneg_diff() {
    let low7 = { let mut c = cpu(); c.read(0o6077) };
    let bit9 = { let mut c = cpu(); c.read(0o4743) };
    assert_eq!(low7, 0o000177); assert_eq!(bit9, 0o000400); // full-12-bit pool addr (see maj_low7_full12_mask_addr)
    for (tag, r1, r2, it4, ch) in [
        ("m0", 0o000000u16, 0o000000u16, 0o000001u16, 0o000000u16),
        ("m1", 0o000007u16, 0o017777u16, 0o000004u16, 0o040000u16),
        ("m2", 0o077777u16, 0o077776u16, 0o040001u16, 0o000014u16),
    ] {
        let mut c = win(0o7, 0o3600, &MAJ_W);
        let g0 = c.read(0o3620); let g1 = c.read(0o3621); // ROM window pair
        c.write(0o070, r1); c.write(0o071, r2); c.write(0o064, it4);
        c.write_io(0o14, ch);
        c.write(REG_A, 0o33333); c.write(REG_L, 0o44444);
        c.write(REG_Q, 0o05555);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3600..=0o3616).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 24, "{tag}: runaway");
        }
        let p = majneg(a0, l0, q0, g0, g1, r1, r2, it4, bit9, low7, ch);
        ck!(tag, "r1", eng c.read(0o070), port p.r1);
        ck!(tag, "r2", eng c.read(0o071), port p.r2);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "ch14", eng c.read_io(0o14), port p.ch14);
        ck!(tag, "steps", eng steps, port p.steps);
        assert_eq!(p.z, 0o3471, "{tag}: GMERGE raw land");
    }
}

// ---------------------------------------------------------------------------
// CHKTEMX @b0o37:0o3636..0o3652 (COMANCHE SHARED VERBATIM vs SERVICER207):
// CCS TEMX arms; pos stores !se(TEMX) into DELVX, zero/neg store the arm
// A, -0 exits TCF REPIP1 (2 steps, Z 0o3554). PIPAX DXCH pair (0o37,0o40)
// is the ragc special window: seeds are LIVE pre-run reads, stores dead.
// ---------------------------------------------------------------------------
const CHK_W: [u16; 11] = [0o011253, 0o041253, 0o013643, 0o013637,
                          0o013554, 0o054324, 0o041254, 0o054326,
                          0o044755, 0o052040, 0o013562];

#[test]
fn chktemx_diff() {
    let zero = { let mut c = cpu(); c.read(0o4755) };
    for (tag, temx, temy) in [("c-pos", 0o000005u16, 0o000123u16),
                              ("c-zero", 0o000000u16, 0o000123u16),
                              ("c-neg", 0o070000u16, 0o000011u16),
                              ("c-m0", 0o077777u16, 0o000011u16)] {
        let mut c = win(0o37, 0o3636, &CHK_W);
        c.write(0o1253, temx);
        c.write(0o1254, temy);
        let px = c.read(0o037); let py = c.read(0o040); // special-window live
        c.write(REG_A, 0o32100); c.write(REG_L, 0o01717);
        c.write(REG_Q, 0o02727);
        let a0 = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3636..=0o3652).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 16, "{tag}: runaway");
        }
        let p = chktemx(a0, l0, q0, temx, temy, zero, px, py);
        ck!(tag, "delvx", eng c.read(0o324), port p.delvx);
        ck!(tag, "delvy", eng c.read(0o326), port p.delvy);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        match tag {
            "c-pos" => { assert_eq!((p.z, p.steps), (0o3562, 9)); }
            "c-zero" => { assert_eq!((p.z, p.steps), (0o3562, 8)); }
            "c-neg" => { assert_eq!((p.z, p.steps), (0o3562, 10)); }
            _ => { assert_eq!((p.z, p.steps), (0o3554, 2)); }
        }
    }
}

// ---------------------------------------------------------------------------
// NEXTCDU @b7:0o3051..0o3061 (+DEC tail word) COMANCHE SHARED VERBATIM:
// INCR ITEMP1 / AD NEG0 / INDEX CDUIND / TS CDUXCMD (0o50+fold, ragc
// special window INVISIBLE) / CCS CDUIND / TC COARS2+3 / CCS ITEMP1 /
// TCF SENDPULS / TC FIXDELAY. Sinks: ITEMP1 cell, final A, Z, Q, steps.
// ---------------------------------------------------------------------------
const NCDU_W: [u16; 10] = [0o024061, 0o064754, 0o051474, 0o054050,
                           0o011474, 0o003034, 0o010061, 0o013124,
                           0o005221, 0o000226];

#[test]
fn nextcdu_diff() {
    let neg0 = { let mut c = cpu(); c.read(0o4754) };
    assert_eq!(neg0, 0o077777);
    // (tag, a0 seed, ITEMP1 seed, CDUIND raw seed)
    for (tag, a0, it1, ci) in [("n-pos", 0o012345u16, 0o000001u16, 0o000005u16),
                               ("n-zero-p", 0o012345u16, 0o000001u16, 0o000000u16),
                               ("n-zero-z", 0o012345u16, 0o037777u16, 0o000000u16),
                               ("n-zero-m0", 0o012345u16, 0o077776u16, 0o000000u16),
                               ("n-m0", 0o012345u16, 0o000001u16, 0o077777u16),
                               ("n-neg", 0o012345u16, 0o000001u16, 0o070000u16),
                               ("n-clamp", 0o040000u16, 0o000001u16, 0o000005u16)] {
        let mut c = win(0o7, 0o3051, &NCDU_W);
        c.write(0o061, it1);
        c.write(0o1474, ci);
        c.write(REG_A, a0); c.write(REG_L, 0o03030);
        c.write(REG_Q, 0o04040);
        let a0r = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3051..=0o3061).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = nextcdu(a0r, l0, q0, it1, ci, neg0);
        ck!(tag, "it1", eng c.read(0o061), port p.itemp1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        match tag {
            "n-pos" => { assert_eq!((p.z, p.q, p.steps), (0o3034, 0o3057, 6)); }
            "n-zero-p" => { assert_eq!((p.z, p.steps), (0o3124, 7)); }
            "n-zero-z" => { assert_eq!((p.z, p.q, p.steps), (0o5221, 0o3062, 7)); }
            "n-zero-m0" => { assert_eq!((p.z, p.steps), (0o3063, 6)); }
            "n-m0" => { assert_eq!((p.z, p.q, p.steps), (0o5221, 0o3062, 6)); }
            "n-neg" => { assert_eq!((p.z, p.steps), (0o3124, 6)); }
            _ => { assert_eq!((p.z, p.q, p.steps), (0o3034, 0o3057, 5)); }
        }
        // landing-cell sanity: TC parks are own+1 in OCTAL
        assert!(p.z != 0o3061, "{tag}: never run the DEC data word");
    }
}

// ---------------------------------------------------------------------------
// MIN- @b7:0o3575..0o3577 COMANCHE SHARED VERBATIM: AD -GYROMIN(0o3511) /
// EXTEND / BZMF STRTGYR2 (3 steps both legs). Both legs across vectors.
// ---------------------------------------------------------------------------
const MIN_W: [u16; 3] = [0o063511, 0o000006, 0o063402];

#[test]
fn minneg_diff() {
    let mut lands = std::collections::HashSet::new();
    for (tag, a0) in [("M-taken", 0o000000u16), ("M-fall", 0o001000u16),
                      ("M-taken2", 0o177776u16)] {
        let mut c = win(0o7, 0o3575, &MIN_W);
        let gm = c.read(0o3511); // ROM const via window
        c.write(REG_A, a0); c.write(REG_L, 0o02222);
        c.write(REG_Q, 0o03333);
        let a0r = c.read(REG_A); let l0 = c.read(REG_L); let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o3575..=0o3577).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 8, "{tag}: runaway");
        }
        let p = minneg(a0r, l0, q0, gm);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        assert!(p.z == 0o3402 || p.z == 0o3600, "{tag}: BZMF legs");
        if p.z == 0o3600 {
            // the fall leg's next word is MAJ-'s own EXTEND head: assert
            // the landing is the real ROM word, not a phantom cell.
            let mut e2 = cpu();
            e2.write(0o4, 0o7 << 10);
            assert_eq!(e2.read(0o3600usize), 0o000006, "{tag}: MAJ- head");
        }
        lands.insert(p.z);
    }
    assert!(lands.contains(&0o3402) && lands.contains(&0o3600),
        "both MIN- legs exercised");
}
