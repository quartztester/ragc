//! sw-93 batch-62 differential: PEGI (named pool, COMANCHE-ABSENT).
//! All machine words engine-probe decoded through ragc's disasm.rs table
//! (sw-92): the PAL `CCS EDOTP / TC +3 / TC +2 / TC +1` arm table assembles
//! to three identical `TC 0o3316` words, so every CCS arm converges on the
//! TS ABSEDOTP landing; only the parked Q (own+1 of the dispatched TC word)
//! and the step count differ per arm.  Pool operands (ZERO 0o4755,
//! PBIT 0o4742) and the CDUX special-cell 0o32 view are read live from the
//! engine and passed into the port.

use agc_sw_support::pegi;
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

// Root words 0o3304..0o3340 (last), SELFCHECKed against the rope.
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
    for (tag, edotp, tdb, tcp, rcsf, anetp) in [
        ("fire",       0o000005u16, 0o000100u16, 0o000100u16, 0o000000u16, 0o000004u16),
        ("bz1taken",   0o000001,     0o040000,    0o000100,     0o000040,     0o000004),
        ("bz2taken",   0o000005,     0o000100,    0o000000,     0o000040,     0o000004),
        ("zero-arm",   0o000000,     0o000003,    0o000100,     0o000040,     0o000000),
        ("neg-arm",    0o040010,     0o000003,    0o000100,     0o000040,     0o000004),
        ("mzero-arm",  0o077777,     0o000003,    0o000100,     0o000040,     0o000004),
        ("clamp-abs",  0o060000,     0o000003,    0o000100,     0o000040,     0o000004),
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
        // terminal pin: Z == OVERSUB raw land, next fetch address.
        assert_eq!(p.z, 0o2310);
    }
}
