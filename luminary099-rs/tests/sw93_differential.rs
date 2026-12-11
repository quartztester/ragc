//! sw-93 batch-62 differential: PEGI + ALGORTHM (named pool, COMANCHE-ABSENT).
//! All machine words engine-probe decoded through ragc's disasm.rs table
//! (sw-92): never hand-decode PAL mnemonics.  Pool operands (ZERO 0o4755,
//! PBIT 0o4742, BIT5 0o4747, BIT14 0o4736, POSMAX 0o4733) and the CDUX
//! special-cell 0o32 view are read live from the engine and passed into the
//! port; seeds are handed to the port AS THE ENGINE READS THEM.

use agc_sw_support::{algorthm, pegi};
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

// PEGI root words 0o3304..0o3340 (last), SELFCHECKed against the rope.
const PEGI_W: [u16; 29] = [0o030032, 0o055634, 0o034755, 0o055446,
                           0o055447, 0o055464, 0o011427, 0o003316,
                           0o003316, 0o003316, 0o055736, 0o061476,
                           0o000006, 0o063331, 0o031445, 0o000006,
                           0o063331, 0o041262, 0o074742, 0o027262,
                           0o013334, 0o044742, 0o071262, 0o055262,
                           0o041427, 0o000006, 0o071550, 0o020001,
                           0o002310];

#[test]
fn pegi_diff() {
    // (edotp, tdb, tcp, rcsf, anetp)
    for (tag, edotp, tdb, tcp, rcsf, anetp) in [
        ("fire",       0o000005u16, 0o000100u16, 0o000100u16, 0o000000u16, 0o000004u16),
        ("bz1taken",   0o000001,     0o040000,    0o000100,     0o000040,     0o000004),
        ("bz2taken",   0o000005,     0o000100,    0o000000,     0o000040,     0o000004),
        ("zero-arm",   0o000000,     0o000003,    0o000100,     0o000040,     0o000000),
        ("neg-arm",    0o040010,     0o000003,    0o000100,     0o000040,     0o000004),
        ("mzero-arm",  0o077777,     0o000003,    0o000100,     0o000040,     0o000004),
        ("clamp-abs",  0o060000,     0o000003,    0o000100,     0o000040,     0o000004),
        ("neg-edotp",  0o077776,     0o000000,    0o000100,     0o000040,     0o000004),
        ("fire-bigl",  0o000005,     0o000100,    0o000100,     0o040010,     0o000021),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        for (j, w) in PEGI_W.iter().enumerate() {
            assert_eq!(c.read(0o3304 + j), *w, "SELFCHECK 0o{:o}", 0o3304 + j);
        }
        c.write(0o1427, edotp);
        c.write(0o1476, tdb);
        c.write(0o1445, tcp);
        c.write(0o1262, rcsf);
        c.write(0o1550, anetp);
        let (zero, pbit, cdux) = (c.read(0o4755), c.read(0o4742), c.read(0o32));
        let p = pegi(cdux, zero, c.read(0o1427), c.read(0o1476),
                     c.read(0o1445), c.read(0o1262), pbit, c.read(0o1550));
        c.update_pc(0o3304);
        for _ in 0..p.steps { c.step(); }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("a", c.read(REG_A), p.a);
        ck!("l", c.read(REG_L), p.l);
        ck!("q", c.read(REG_Q), p.q);
        ck!("z", c.read(REG_Z), p.z);
        ck!("c1634", c.read(0o1634), p.cduxd);
        ck!("c1446", c.read(0o1446), p.dxerr);
        ck!("c1447", c.read(0o1447), p.dxerr);
        ck!("c1464", c.read(0o1464), p.dxerr);
        ck!("c1736", c.read(0o1736), p.absotp);
        ck!("c1262", c.read(0o1262), p.rcsflags);
        assert_eq!(p.z, 0o2310, "{tag} terminal OVERSUB raw land");
    }
}

// ALGORTHM prefix words 0o3142..0o3176 + HUGEQUOT island 0o3177..0o3201.
const ALG_W: [u16; 32] = [0o000006, 0o071740, 0o023736, 0o000006, 0o074747,
                          0o053737, 0o000006, 0o074747, 0o027737, 0o041743,
                          0o000006, 0o074736, 0o000006, 0o071743, 0o061740,
                          0o000006, 0o063177, 0o000006, 0o040001, 0o061740,
                          0o000006, 0o011740, 0o057745, 0o030001, 0o022007,
                          0o000006, 0o011740, 0o057746, 0o013202, 0o034733,
                          0o054001, 0o053746];

#[test]
fn algorthm_diff() {
    // (a_in, l_in, kc, ac, k2l0, k2u0, a2l0, a2u0)
    for (tag, a0, l0, kc, ac, k2l0, k2u0, a2l0, a2u0) in [
        ("straight-pos", 0o000012u16, 0o000000u16, 0o000020u16, 0o000005u16, 0o000111u16, 0o000222u16, 0o000333u16, 0o000444u16),
        ("straight-neg", 0o000012, 0o000000, 0o000020, 0o000176, 0o000111, 0o000222, 0o000333, 0o000444),
        ("straight-frac", 0o000002, 0o000001, 0o000001, 0o000001, 0o000002, 0o000222, 0o000333, 0o000444),
        ("kc-neg", 0o040012, 0o000000, 0o040020, 0o000005, 0o000111, 0o000222, 0o000333, 0o000444),
        ("l-seed", 0o000012, 0o000024, 0o000020, 0o000005, 0o000111, 0o000222, 0o000333, 0o000444),
        ("take", 0o000012, 0o000000, 0o000020, 0o077770, 0o000111, 0o000222, 0o000333, 0o000444),
        ("take-mp0", 0o000000, 0o000000, 0o000020, 0o077770, 0o000111, 0o000222, 0o000333, 0o000444),
        ("take-bigkc", 0o000012, 0o000000, 0o040020, 0o077770, 0o000111, 0o000222, 0o000333, 0o000444),
        ("mp-sign", 0o000012, 0o000000, 0o000020, 0o077774, 0o000111, 0o000222, 0o000333, 0o000444),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o21 << 10);
        for (j, w) in ALG_W.iter().enumerate() {
            assert_eq!(c.read(0o3142 + j), *w, "SELFCHECK 0o{:o}", 0o3142 + j);
        }
        c.write(REG_A, a0);
        c.write(REG_L, l0);
        c.write(0o1740, kc);
        c.write(0o1743, ac);
        c.write(0o1736, k2l0);
        c.write(0o1737, k2u0);
        c.write(0o1745, a2l0);
        c.write(0o1746, a2u0);
        let (p5, p14, pmax) = (c.read(0o4747), c.read(0o4736), c.read(0o4733));
        let p = algorthm(c.read(REG_A), c.read(REG_L), c.read(0o1740),
                         c.read(0o1743), c.read(0o1736), c.read(0o1737),
                         c.read(0o1745), c.read(0o1746), p5, p14, pmax);
        c.update_pc(0o3142);
        for _ in 0..p.steps { c.step(); }
        macro_rules! ck {
            ($n:expr, $e:expr, $v:expr) => {
                assert_eq!($e, $v, "{tag} {}: eng {:06o} port {:06o}", $n, $e, $v);
            };
        }
        ck!("a", c.read(REG_A), p.a);
        ck!("l", c.read(REG_L), p.l);
        ck!("q", c.read(REG_Q), p.q);
        ck!("z", c.read(REG_Z), p.z);
        ck!("c1736", c.read(0o1736), p.k2l);
        ck!("c1737", c.read(0o1737), p.k2u);
        ck!("c1745", c.read(0o1745), p.a2l);
        ck!("c1746", c.read(0o1746), p.a2u);
        assert_eq!(p.z, 0o3202, "{tag} landing pin (HAVEQUOT, ported)");
    }
}
