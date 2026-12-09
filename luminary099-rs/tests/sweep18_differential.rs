//! sw-18 sweep-7 differential tests: four roots whose entries were resolved
//! by SYMTAB anchoring (`scripts/rom_locate.py --symtab`), not signature
//! pinning: TPUSH @b0:0o3272, ENDTPUSH @b3:0o6555, SIZETST @b0o42:0o3561,
//! BLANKCHK @b0o10:0o3133. Each symtab (bank, win) was self-checked against
//! the .agc source opcode classes at the computed rope cell before porting.
//! SUBTR @b0:0o3702 was REJECTED by that self-check (module-dump rope reads
//! 0o6 0o40155 where the reconstructed .agc assembles EXTEND / DCS MPAC).
//! ragc quirks mirrored, never patched: `tc` parks Q := own+1 while `tcf`
//! does not; word 0o6 decodes as EXTEND; `xch` k 0o3777 hits the 11-bit
//! erasable mask (cell 0o1777, issue #19 path); BZMF/TC land Z on the raw
//! k operand.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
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

/// FBANK window: binsource bank (0/1 are legal fixed window banks here).
fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}

/// Superbank (>= 0o40): channel-7 superbunk bit UNSHIFTED + window index.
fn superbank(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write_io(0o7, 0o000100);
    cpu.write(0o4, (bank - 0o10) << 10);
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {:06o}/0x{:04X}: want {:06o}/0x{:04X} got {:06o}/0x{:04X}",
            entry as usize + j,
            (entry as usize + j) as u16,
            *w,
            *w,
            cpu.read(entry as usize + j),
            cpu.read(entry as usize + j)
        );
    }
}

/// TPUSH @0o3272 (FBANK=0): CA MPAC+2 / TCF 0o6557. 2 steps; TCF parks no Q.
#[test]
fn tpush_diff() {
    for m in [0o00000u16, 0o000001, 0o17777, 0o40000, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0);
        pin_rom(&mut c, 0o3272, &[0o30156, 0o16557]);
        c.write(0o156, m);
        c.update_pc(0o3272);
        for _ in 0..2 {
            c.step();
        }
        let (pa, pz) = tpush(m);
        assert_eq!(c.read(REG_A), pa, "A m={:06o}/0x{:04X}", m, m);
        assert_eq!(c.read(REG_Z), pz, "Z m={:06o}", m);
        assert_eq!(pz, 0o6557);
        assert_eq!(c.read(REG_Q), 0, "TCF must not park Q, m={:06o}", m);
        assert_eq!(c.read(0o156), m, "c156 m={:06o}", m);
    }
}

/// ENDTPUSH @0o6555: TS MODE / XCH 156 / INDEX 166 / XCH 1777 / TCF DANZIG.
/// TS clamp bands (A bits15..14 == 01/10) skip the MPAC+2 XCH.
#[test]
fn endtpush_diff() {
    for (a, l, m156, c1776, c1777) in [
        (0o000001u16, 0o000000u16, 0o12345u16, 0o000000u16, 0o000000u16), // plain
        (0o000001, 0o12345, 0o000000, 0o000001, 0o000002), // all five live
        (0o000000, 0o000001, 0o000001, 0o000001, 0o000001), // +0
        (0o77777, 0o000001, 0o000000, 0o000002, 0o000003),  // -0 band -> clamp
        (0o40000, 0o000007, 0o77777, 0o000004, 0o000005),   // +ovf -> clamp
        (0o70000, 0o000001, 0o000000, 0o000006, 0o000007),  // -ovf -> clamp
    ] {
        let mut c = cpu();
        pin_rom(
            &mut c,
            0o6555,
            &[0o54163, 0o56156, 0o50166, 0o53777, 0o16064],
        );
        c.write(REG_A, a);
        c.write(REG_L, l);
        c.write(0o163, 0o04000); // MODE garbage: TS overwrites unconditionally
        c.write(0o156, m156);
        c.write(0o1776, c1776);
        c.write(0o1777, c1777);
        c.update_pc(0o6555);
        let mut steps = 0;
        while steps < 6 {
            c.step();
            steps += 1;
            if c.read(REG_Z) == 0o6064 {
                break;
            }
        }
        assert_eq!(c.read(REG_Z), 0o6064, "no DANZIG, a={:06o}", a);
        let skip = a & 0xC000 == 0x4000 || a & 0xC000 == 0x8000;
        assert_eq!(steps, if skip { 4 } else { 5 }, "steps a={:06o}", a);
        let (pa, pl, pm156, pmode, pc1776, pc1777, _z) = endtpush(a, l, m156, c1776, c1777);
        assert_eq!(c.read(REG_A), pa, "A a={:06o}/0x{:04X}", a, a);
        assert_eq!(c.read(REG_L), pl, "L a={:06o}", a);
        assert_eq!(c.read(0o156), pm156, "c156 a={:06o}", a);
        assert_eq!(c.read(0o163), pmode, "c163 a={:06o}", a);
        assert_eq!(c.read(0o1776), pc1776, "c1776 a={:06o}", a);
        assert_eq!(c.read(0o1777), pc1777, "c1777 a={:06o}", a);
    }
}

/// SIZETST @0o3561 (superbank 0o42): full tail incl. ragc-side EXTEND word
/// 0o6, BZMF arms, and the ALMCYCLE / TC Q branch pair.
#[test]
fn sizetst_diff() {
    for (a, m1, m2) in [
        (0o000010u16, 0o000000u16, 0o000000u16), // +0 CCS arm
        (0o000010, 0o000005, 0o000010),          // + arm
        (0o000010, 0o000010, 0o000010),          // + arm, |m1| == m2
        (0o000010, 0o040000, 0o000010),          // - arm
        (0o000001, 0o77777, 0o000005),           // -0 arm
        (0o000010, 0o000005, 0o70000),           // BZMF leg: A ends negative
        (0o40000, 0o000005, 0o000010),           // TS clamp skips CCS
        (0o000001, 0o000001, 0o77777),           // A ends -0 -> BZMF leg
    ] {
        let mut c = cpu();
        superbank(&mut c, 0o42);
        pin_rom(
            &mut c,
            0o3561,
            &[
                0o54156, 0o10155, 0o64753, 0o13566, 0o64753, 0o60156, 0o6, 0o63572, 0o4145, 0o2,
            ],
        );
        let one = c.read(0o4753);
        c.write(REG_A, a);
        c.write(0o155, m1);
        c.write(0o156, m2);
        c.update_pc(0o3561);
        let mut steps = 0;
        loop {
            c.step();
            steps += 1;
            let z = c.read(REG_Z);
            assert!(steps < 10, "runaway, a={:06o} m1={:06o} m2={:06o}", a, m1, m2);
            if z == 0o4145 || z == 0o2 {
                break;
            }
        }
        let (pa, pm156, pz, pq) = sizetst(a, m1, m2, one);
        assert_eq!(c.read(REG_A), pa, "A a={:06o} m1={:06o} m2={:06o}", a, m1, m2);
        assert_eq!(
            c.read(0o156), pm156,
            "c156 a={:06o} m1={:06o} m2={:06o}",
            a, m1, m2
        );
        assert_eq!(c.read(REG_Z), pz, "Z a={:06o} m1={:06o} m2={:06o}", a, m1, m2);
        assert_eq!(c.read(REG_Q), pq, "Q a={:06o} m1={:06o} m2={:06o}", a, m1, m2);
    }
}

/// BLANKCHK @0o3133 (window bank 0o10): CA TEMPOR2 / TC BLANKSUB; TCF NVDSP
/// is dead behind the unconditional TC.
#[test]
fn blankchk_diff() {
    for t in [0o000000u16, 0o000001, 0o12345, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o10);
        pin_rom(&mut c, 0o3133, &[0o30160, 0o4255, 0o13071]);
        c.write(0o160, t);
        c.update_pc(0o3133);
        for _ in 0..2 {
            c.step();
        }
        let (pa, pz, pq) = blankchk(t);
        assert_eq!(c.read(REG_A), pa, "A t={:06o}/0x{:04X}", t, t);
        assert_eq!(c.read(REG_Z), pz, "Z t={:06o}", t);
        assert_eq!(c.read(REG_Q), pq, "Q t={:06o}", t);
        assert_eq!(c.read(REG_Z), 0o4255);
        assert_eq!(c.read(0o160), t, "c160 t={:06o}", t);
    }
}

/// SUBTR @0o3702 (FBANK=0): EXTEND / DCS MPAC / AD HALF / DXCH MPAC /
/// TC ESCAPE2. 5 steps; boundary Z = raw operand 0o137, Q parked 0o3707.
#[test]
fn subtr_diff() {
    for (m154, m155) in [
        (0o000010u16, 0o000000u16),
        (0o000000, 0o000001),
        (0o040000, 0o000002),
        (0o000001, 0o000000), // -0 complement edge
        (0o77777, 0o77777),   // -0 inputs
    ] {
        let mut c = cpu();
        window(&mut c, 0);
        pin_rom(&mut c, 0o3702, &[0o6, 0o40155, 0o64736, 0o52155, 0o137]);
        let half = c.read(0o4736);
        c.write(0o154, m154);
        c.write(0o155, m155);
        c.write(REG_L, 0o55555);
        c.update_pc(0o3702);
        for _ in 0..5 {
            c.step();
        }
        let (pa, pl, pc154, pc155, pz, pq) = subtr(m154, m155, half);
        assert_eq!(c.read(REG_A), pa, "A m154={:06o} m155={:06o}", m154, m155);
        assert_eq!(c.read(REG_L), pl, "L m154={:06o}", m154);
        assert_eq!(c.read(0o154), pc154, "c154 m154={:06o}", m154);
        assert_eq!(c.read(0o155), pc155, "c155 m155={:06o}", m155);
        assert_eq!(c.read(REG_Z), pz, "Z m154={:06o}", m154);
        assert_eq!(c.read(REG_Q), pq, "Q m154={:06o}", m154);
    }
}
