//! sw-17 sweep-6 differential tests: four INTERPRETER bank-3 roots (DCOMP,
//! ENDDPUSH, DPAGREE, TPAGREE) run on the real LUMINARY131 rope through ragc,
//! compared cell-for-cell against the ports in `agc-sw-support`. Entries
//! located by rope-pattern scan: DANZIG @0o6064, NEWMODE @0o6063,
//! BRANCH @0o6726, MPAC+2 = cell 0o156. Pool operands fed from live
//! `cpu.read()`. ragc quirks mirrored, never patched: `ts` clamp arm
//! unreachable from `CS` results (DCOMP); `tc` parks Q := own+1; `lxch`
//! swaps the L register, not A.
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

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {:06o}: want {:06o}/0x{:04X} got {:06o}/0x{:04X}",
            entry as usize + j,
            *w,
            *w,
            cpu.read(entry as usize + j),
            cpu.read(entry as usize + j)
        );
    }
}

fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> (AgcCpu<'static>, u16, u16, u16) {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    let z = cpu.read(REG_Z);
    let a = cpu.read(REG_A);
    let q = cpu.read(REG_Q);
    (cpu, z, a, q)
}

/// DCOMP @0o7710: CS MPAC+2 / TS MPAC+2 / TCF DANZIG. ragc ts clamp arm is
/// structurally unreachable from a CS result (see port doc): every seed
/// lands on DANZIG in 3 steps.
#[test]
fn dcomp_diff() {
    for m in [0o00000u16, 0o17777, 0o40000, 0o52525, 0o77777] {
        let mut c = cpu();
        pin_rom(&mut c, 0o7710, &[0o40156, 0o54156, 0o16064]);
        c.write(0o156, m);
        let v = c.read(0o156);
        let (mut c, z, a, _) = run_n(c, 0o7710, 3);
        let (pa, pcell, pz) = dcomp(v);
        assert_eq!(a, pa, "A m={:06o}/0x{:04X}", m, m);
        assert_eq!(c.read(0o156), pcell, "c156 m={:06o}", m);
        assert_eq!(z, pz, "Z m={:06o}", m);
        assert_eq!(pz, 0o6064);
    }
}

/// ENDDPUSH @0o6553: TS MPAC+2 / TCF DANZIG on the entry A. The ragc TS
/// overflow arm (A & 0xC000 == 0x4000) clamps A to +1, stores wr15(pre) and
/// skips the TCF: Z = 0o6555 in 2 steps.
#[test]
fn endpush_diff() {
    for a_in in [0o000001u16, 0o040000, 0o77777, 0o40000, 0o37777] {
        let mut c = cpu();
        pin_rom(&mut c, 0o6553, &[0o54156, 0o16064]);
        c.write(0o156, 0o12345);
        c.write(REG_A, a_in);
        let clamp = a_in & 0xC000 == 0x4000 || a_in & 0xC000 == 0x8000;
        let nsteps: u8 = if clamp { 1 } else { 2 };
        let (mut c, z, a, _) = run_n(c, 0o6553, nsteps);
        let (pa, pcell, pz) = endpush(a_in);
        assert_eq!(a, pa, "A a={:06o}/0x{:04X}", a_in, a_in);
        assert_eq!(c.read(0o156), pcell, "c156 a={:06o}", a_in);
        assert_eq!(z, pz, "Z a={:06o} clamp={}", a_in, clamp);
    }
}

/// DPAGREE @0o7260: CAF ZERO / TS MPAC+2, fall-through boundary Z = 0o7262
/// (TPAGREE). A = 0 -> TS clamp unreachable; cell 0o156 zeroed whatever it
/// held.
#[test]
fn dpagree_diff() {
    for m in [0o00000u16, 0o40000, 0o52525] {
        let mut c = cpu();
        pin_rom(&mut c, 0o7260, &[0o34755, 0o54156, 0o22002]);
        c.write(0o156, m);
        let zero = c.read(0o4755);
        let (mut c, z, a, _) = run_n(c, 0o7260, 2);
        let (pa, pcell, pz) = dpagree(zero);
        assert_eq!(a, pa, "A m={:06o}", m);
        assert_eq!(c.read(0o156), pcell, "c156 m={:06o}", m);
        assert_eq!(z, pz, "Z m={:06o}", m);
        assert_eq!(pz, 0o7262);
    }
}

/// TPAGREE @0o7262: LXCH Q / TC BRANCH. ragc `lxch` swaps L <-> cell 2
/// (never A); `tc` parks Q := own+1 = 0o7263 over whatever cell 2 held and
/// lands Z on the raw operand 0o6726 (BRANCH).
#[test]
fn tpagree_diff() {
    for (a_in, q_seed, l_seed) in [
        (0o000001u16, 0o04220u16, 0o000000u16),
        (0o12345, 0o077777, 0o40000),
        (0o77777, 0o000001, 0o000001),
    ] {
        let mut c = cpu();
        pin_rom(&mut c, 0o7262, &[0o22002, 0o06726]);
        c.write(REG_A, a_in);
        c.write(REG_Q, q_seed);
        c.write(REG_L, l_seed);
        let (mut c, z, a, q) = run_n(c, 0o7262, 2);
        let (pa, pq, pl, pz) = tpagree(a_in, q_seed, l_seed);
        assert_eq!(a, pa, "A a={:06o}", a_in);
        assert_eq!(q, pq, "Q a={:06o}", a_in);
        assert_eq!(c.read(REG_L), pl, "L a={:06o}", a_in);
        assert_eq!(z, pz, "Z a={:06o}", a_in);
    }
}
