//! sw-94 batch-63 differential: CDUWXFR (named pool survivor, deferred by
//! batch 62, COMANCHE-ABSENT).  Root `CA TWO` 0o3431 .. `TC INTPRET` 0o3470,
//! islands ONESTO2S 0o3734 / LIMITSUB 0o3720.  All decodes come from the
//! engine trace (ragc disasm table, sw-92 authority), never PAL mnemonics.
//! Engine-probe sw94: the root closes at the `TC 0o6042` raw land; the
//! engine's MCT pump injects one TIME-PINC bubble step mid LIMITSUB pass 3
//! (121 total steps for this cycle profile; the port encodes +1 bubble).

use agc_sw_support::cduwxfr;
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

// Root words 0o3431..0o3470 (all 32 cells) + LIMITSUB island words
// 0o3720..0o3726/0o3730..0o3731 and ONESTO2S 0o3734..0o3736, SELFCHECKed.
const ROOT_W: [u16; 32] = [0o034752, 0o054142, 0o050142, 0o031674, 0o000006,
                           0o073765, 0o003734, 0o050142, 0o055637, 0o050142,
                           0o011642, 0o064753, 0o013447, 0o064753, 0o000006,
                           0o050142, 0o071642, 0o000006, 0o074741, 0o000006,
                           0o050142, 0o011530, 0o054001, 0o033762,                           0o003720, 0o050142, 0o055274, 0o010142, 0o013432,
                           0o031645, 0o054003, 0o006042];

#[test]
fn cduwxfr_diff() {
    // (delgmb Y/Z/X-ish triple, omegapd triple, 1JACC triple, ECDUWUSR)
    for (tag, dg, pd, j, ecd) in [
        ("clean",     [0o000000u16, 0, 0], [0u16, 0, 0], [0u16, 0, 0], 0o000000u16),
        ("ca-big",    [0o37776, 0o10000, 0o1], [0, 0, 0], [0, 0, 0], 0),
        ("ca-mixed",  [0o77777, 0o20000, 0o5], [0, 0, 0], [0, 0, 0], 0),
        ("jacc3",     [0o37776, 0, 0], [0, 0, 0], [0o1, 0, 0], 0),
        ("ecd-neg",   [0, 0, 0], [0, 0, 0], [0, 0, 0], 0o62345),
        ("omega-pos", [0, 0, 0], [0, 0, 0o20], [0, 0, 0], 0),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o30 << 10); // bank 30 window (fb <= 0o33: no superbank)
        for (i, w) in ROOT_W.iter().enumerate() {
            assert_eq!(c.read(0o3431 + i), *w, "SELFCHECK 0o{:o}", 0o3431 + i);
        }
        for (a, w) in [(0o3720, 0o054141), (0o3721, 0o034755), (0o3722, 0o000006),
                       (0o3723, 0o010141), (0o3724, 0o010000), (0o3725, 0o022141),
                       (0o3726, 0o013730), (0o3730, 0o030001), (0o3731, 0o000002),
                       (0o3734, 0o010000), (0o3735, 0o064753), (0o3736, 0o000002)] {
            assert_eq!(c.read(a), w, "SELFCHECK island 0o{:o}", a);
        }
        for i in 0..3 {
            c.write(0o1674 + i, dg[i]);
            c.write(0o1642 + i, pd[i]);
            c.write(0o1530 + i, j[i]);
        }
        c.write(0o1645, ecd);
        let p = cduwxfr(c.read(0o4752), c.read(0o4753), c.read(0o3765),
                        c.read(0o4741), c.read(0o4755), c.read(0o3762),
                        c.read(0o1645),
                        [c.read(0o1674), c.read(0o1675), c.read(0o1676)],
                        [c.read(0o1642), c.read(0o1643), c.read(0o1644)],
                        [c.read(0o1530), c.read(0o1531), c.read(0o1532)]);
        c.update_pc(0o3431);
        let mut n = 0u32;
        while n < 140 {
            c.step();
            n += 1;
            if c.read(REG_Z) == 0o6042 && c.read(REG_Q) == 0o3471 { break; }
        }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("steps", n, p.steps);
        ck!("a", c.read(REG_A), p.a);
        ck!("l", c.read(REG_L), p.l);
        ck!("q", c.read(REG_Q), p.q);
        ck!("z", c.read(REG_Z), p.z);
        ck!("tem2", c.read(0o142), p.tem2);
        ck!("tem3", c.read(0o141), p.tem3);
        for i in 0..3 {
            ck!("delcdux", c.read(0o1637 + i), p.delcdux[i]);
            ck!("delperor", c.read(0o1274 + i), p.delperor[i]);
        }
    }
}

// ---- COMADRS + NXTSUPR (AGC_BLOCK_TWO_SELF-CHECK.agc, b43, SHARED-VERBATIM)
use agc_sw_support::{comadrs, nxtsupr};

fn b43(c: &mut AgcCpu<'static>) {
    c.write_io(0o7, 0o000100); // superbank bit, UNSHIFTED, I/O ch7
    c.write(0o4, (0o43 - 0o10) << 10);
}

#[test]
fn comadrs_diff() {
    let mut chk = cpu();
    b43(&mut chk);
    for (i, w) in [0o031374u16, 0o054001, 0o074350, 0o061373, 0o004651]
        .iter().enumerate()
    {
        assert_eq!(chk.read(0o3560 + i), *w, "SELFCHECK 0o{:o}", 0o3560 + i);
    }
    for (tag, s4, s3) in [
        ("clean",   0o000000u16, 0o000000u16),
        ("seed",    0o012345,    0o000012),
        ("big-neg", 0o037777,    0o040001),
        ("neg4",    0o040010,    0o037777),
    ] {
        let mut c = cpu();
        b43(&mut c);
        c.write(0o1374, s4);
        c.write(0o1373, s3);
        let p = comadrs(c.read(0o1374), c.read(0o1373), c.read(0o4350));
        c.update_pc(0o3560);
        let mut n = 0u32;
        while n < 20 { c.step(); n += 1; if c.read(REG_Z) == 0o4651 { break; } }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("steps", n, p.steps);
        ck!("a", c.read(REG_A), p.a);
        ck!("l", c.read(REG_L), p.l);
        ck!("q", c.read(REG_Q), p.q);
    }
}

#[test]
fn nxtsupr_diff() {
    let mut chk = cpu();
    b43(&mut chk);
    for (i, w) in [0o063264u16, 0o027374, 0o011377, 0o003552, 0o034753,
                   0o003570, 0o034745]
        .iter().enumerate()
    {
        assert_eq!(chk.read(0o3705 + i), *w, "SELFCHECK 0o{:o}", 0o3705 + i);
    }
    for (tag, a0, s4, s7, zpin) in [
        ("pos",   0o000000u16, 0o012345u16, 0o000002u16, 0o3552u16),
        ("zero",  0o000001,    0o000012,    0o000000,    0o3570),
        ("neg",   0o000000,    0o037777,    0o040010,    0o3570),
        ("mzero", 0o000000,    0o000001,    0o077777,    0o3552),
        ("posbig",0o040000,    0o076000,    0o037777,    0o3552),
    ] {
        let mut c = cpu();
        b43(&mut c);
        c.write(REG_A, a0);
        c.write(0o1374, s4);
        c.write(0o1377, s7);
        let p = nxtsupr(c.read(REG_A), c.read(0o1374), c.read(0o1377),
                        c.read(0o3264), c.read(0o4753), c.read(0o4745));
        c.update_pc(0o3705);
        let mut n = 0u32;
        while n < 20 { c.step(); n += 1; if c.read(REG_Z) == zpin { break; } }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("steps", n, p.steps);
        ck!("a", c.read(REG_A), p.a);
        ck!("cell4", c.read(0o1374), p.cell4);
        ck!("q", c.read(REG_Q), p.q);
        ck!("z", c.read(REG_Z), p.z);
    }
}

// ---- DEGCOM (PINBALL_GAME__BUTTONS_AND_LIGHTS.agc, b40, SHARED-VERBATIM)
use agc_sw_support::degcom;

fn b40(c: &mut AgcCpu<'static>) {
    c.write_io(0o7, 0o000100); // superbank bit (b40 >= 0o40)
    c.write(0o4, (0o40 - 0o10) << 10);
}

#[test]
fn degcom_diff() {
    let mut chk = cpu();
    b40(&mut chk);
    for (i, w) in [0o000006u16, 0o050156, 0o032730, 0o052155, 0o007312]
        .iter().enumerate()
    {
        assert_eq!(chk.read(0o2717 + i), *w, "SELFCHECK 0o{:o}", 0o2717 + i);
    }
    for (tag, t, mh, ml) in [
        ("t0",     0o0000u16, 0o000000u16, 0o000000u16),
        ("t1",     0o0001,    0o012345,    0o037777),
        ("t2",     0o0002,    0o040001,    0o000012),
        ("t3",     0o0003,    0o077777,    0o040010),
        ("t3b",    0o0003,    0o000000,    0o000001),
        ("bit15",  0o0001,    0o140000,    0o160001),
    ] {
        let mut c = cpu();
        b40(&mut c);
        c.write(0o156, t);
        c.write(0o154, mh);
        c.write(0o155, ml);
        c.write(REG_A, 0o33333);
        c.write(REG_L, 0o44444);
        let p = degcom(c.read(0o2727 + t as usize), c.read(0o2730 + t as usize),
                       c.read(0o154), c.read(0o155));
        c.update_pc(0o2717);
        let mut n = 0u32;
        while n < 20 { c.step(); n += 1; if c.read(REG_Z) == 0o7312 { break; } }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("steps", n, p.steps);
        ck!("a", c.read(REG_A), p.a);
        ck!("l", c.read(REG_L), p.l);
        ck!("154", c.read(0o154), p.cell154);
        ck!("155", c.read(0o155), p.cell155);
        ck!("q", c.read(REG_Q), p.q);
    }
}
