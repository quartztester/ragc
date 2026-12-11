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
