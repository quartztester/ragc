//! sw-106 (batch 75): ROM-differential test for AVESTAR (0o2241 b0o7), the
//! last portable root of the >30-band census (AOTMARK.agc, COMANCHE-ABSENT,
//! Luminary131-only).  The other 20 band survivors are evidence-culled this
//! batch — see the ledger cull block.  Engine = ground truth.

use agc_sw_support::avestar_106;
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
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o} port {:06o}", $tag, $name, $e, $p);
    };
}

// -------------------------------- AVESTAR ---------------------------------

#[test]
fn sw106_avestar_diff() {
    // (markcntr@slot0o150, xymark@slot0o151, mkdex@slot0o152, fixloc@0o120)
    for (tag, mkcntr, xymark, mkdex, fixloc) in [
        ("a", 0o01000u16, 0o00000u16, 0o00012u16, 0o040u16), // unarmed: A = L
        ("b", 0o00000u16, 0o40000u16, 0o00001u16, 0o050u16), // clamp -0xFFFE
        ("c", 0o77776u16, 0o40000u16, 0o07777u16, 0o060u16), // clamp +1 (A=0o40005)
        ("c6", 0o01000u16, 0o37777u16, 0o07777u16, 0o060u16), // A=0xB400 clamp-
        ("c8", 0o77776u16, 0o00004u16, 0o07777u16, 0o060u16), // A=0x8001 clamp-
        ("d", 0o00002u16, 0o00001u16, 0o00000u16, 0o000u16), // unarmed, fold cell 0o46 opaque
    ] {
        let mut c = cpu();
        c.write(0o4, 7 << 10); // fbank window 7
        c.write(0o150, mkcntr);
        c.write(0o151, xymark);
        c.write(0o152, mkdex);
        c.write(0o120, fixloc);
        // pool consts are fixed-bank ROM reads (sw-100); operands captured
        // BEFORE update_pc (sw-99).
        let bit12 = c.read(0o4740) as u16;
        let six = c.read(0o6245) as u16;
        c.update_pc(0o2241);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2241..=0o2254).contains(&z) {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 40, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = avestar_106(bit12, mkdex, mkcntr, xymark, six, fixloc);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "mkdex", eng c.read(0o152) as u16, port p.mkdex);
        let fold = (0o0046 + fixloc as usize) & 0o1777;
        if fixloc >= 0o40 {
            ck!(tag, "fold", eng c.read(fold) as u16, port p.foldcell);
        } else {
            // FIXLOC 0: folded TS lands cell 0o46, inside the 0o32..=0o60
            // special opaque window — store invisible (sw-105).
            ck!(tag, "fold-opaque", eng c.read(fold) as u16, port 0u16);
        }
        ck!(tag, "pushloc", eng c.read(0o166) as u16, port p.pushloc);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
    }
}
