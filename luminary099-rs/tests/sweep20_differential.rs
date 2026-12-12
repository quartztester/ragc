//! sw-20 sweep-9 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest self-terminating sections of the
//! 1951 selfcheck-passing unported labels. Skipped by design: OVERSUB2 /
//! STARTSTO (INDEX-fold re-decode, issue #19 class), ACCEPTUP / R21LEM1 /
//! CALCRGVG / REDOMANC / REDOMANN (legs reached only through live NOVAC /
//! INTPRET chains), TPSL1 (ADS-into-MPAC re-decode, the ADSUM corner),
//! R21LEM9 (TC KILLTASK chain head), the P51-P53 chains.
//! ragc quirks mirrored, never patched:
//! * `tc` parks Q := own+1 and lands Z on the RAW operand; tails to
//!   fixed-bank labels (FINDVAC/NOVAC/IBNKCALL/DOTICK) assert raw lands.
//! * channel 1 IS the L register in ragc's memory map, so `RXOR LCHAN`
//!   XORs against live L, not io_mem (FLIP, same as RMODINV).
//! * `ts` stores pre-clamp `wr15(A)`, clamp arms skip only the NEXT
//!   instruction (FLIP's tail `TC Q` gets skipped: Z parks after it, Q
//!   keeps its seed).
//! * ragc extended `bzf` lands Z on the RAW operand with NO Q park.
//! * superbank (banks >= 0o40) is reached via the UNSHIFTED channel-7 bit
//!   0o100 + fbank 0o30..0o33 (2RNDEND row 32, TSTLTS2 row 33).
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
    cpu.superbank_strap(true);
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

/// `2RNDEND` @b40:0o3227: TC Q (superbank row 32).
#[test]
fn two_rndend_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        superbank(&mut c, 0o40);
        pin_rom(&mut c, 0o3227, &[0o2, 0o10162, 0o4145, 0o2]);
        c.write(REG_Q, q0);
        c.update_pc(0o3227);
        c.step();
        let (z, _q) = two_rndend();
        assert_eq!(c.read(REG_Z), z, "Z/PC");
        // sw-111: `TC Q` targets cell 2 == RegQ -> stock parks nothing
        // (agc_engine.c:2628); the seed survives.
        assert_eq!(c.read(REG_Q), q0, "tc q inert (seed {:06o}/0x{:04X})", q0, q0);
    }
}

/// `ENGOFTSK` @b36:0o3546: TC IBNKCALL; CADR + tail TC TASKOVER DEAD.
#[test]
fn engoftsk_diff() {
    for q0 in [0o00001u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o36);
        pin_rom(&mut c, 0o3546, &[0o4674, 0o75551, 0o5261]);
        c.write(REG_Q, q0);
        c.update_pc(0o3546);
        c.step();
        let (z, q) = engoftsk();
        assert_eq!(c.read(REG_Z), z, "Z raw-lands IBNKCALL");
        assert_eq!(c.read(REG_Q), q, "tc park Q (seed {:06o})", q0);
    }
}

/// Shared runner for the seven `CAF <pool> / TC FINDVAC|NOVAC / dead tail`
/// roots: 2 steps, asserts (A, Z, Q) against the port.
fn caf_exec(
    c: &mut AgcCpu<'static>,
    entry: u16,
    pool_cell: usize,
    words: &[u16],
    q0: u16,
    steps: usize,
) -> (u16, u16, u16, u16) {
    pin_rom(c, entry, words);
    let prio = c.read(pool_cell);
    c.write(REG_Q, q0);
    c.update_pc(entry);
    for _ in 0..steps {
        c.step();
    }
    (prio, c.read(REG_A), c.read(REG_Z), c.read(REG_Q))
}

/// `P20LEMD2` @b24:0o2277: CAF PRIO26 / TC FINDVAC / dead tails.
#[test]
fn p20lemd2_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o24);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o2277, 0o7717, &[0o37717, 0o5105, 0o2211, 0o50067, 0o5261], q0, 2);
        let (pa, pz, pq) = p20lemd2(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z raw-lands FINDVAC");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `P25LEM2` @b24:0o2437: CAF PRIO14 / TC FINDVAC / dead tails.
#[test]
fn p25lem2_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o24);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o2437, 0o5024, &[0o35024, 0o5105, 0o2414, 0o50067, 0o5261], q0, 2);
        let (pa, pz, pq) = p25lem2(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `R61C+L2` @b23:0o2275: CAF PRIO26 / TC FINDVAC / dead tails.
#[test]
fn r61c_l2_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o23);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o2275, 0o7717, &[0o37717, 0o5105, 0o2127, 0o46067, 0o5261], q0, 2);
        let (pa, pz, pq) = r61c_l2(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `STARTPIP` @b37:0o2161: CAF PRIO20 / TC FINDVAC / dead tails.
#[test]
fn startpip_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o37);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o2161, 0o4736, &[0o34736, 0o5105, 0o2166, 0o76065, 0o5261], q0, 2);
        let (pa, pz, pq) = startpip(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `SURFJOB` @b7:0o2603: CAF PRIO15 / TC NOVAC / dead tails.
#[test]
fn surfjob_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o7);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o2603, 0o5025, &[0o35025, 0o5072, 0o2610, 0o16067, 0o5270], q0, 2);
        let (pa, pz, pq) = surfjob(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z raw-lands NOVAC");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `TSTLTS2` @b41:0o3700: CAF CHRPRIO / TC NOVAC / dead tails (superbank
/// row 33: fbank 0o31 + superbunk bit).
#[test]
fn tstlts2_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        superbank(&mut c, 0o41);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o3700, 0o4355, &[0o34355, 0o5072, 0o3705, 0o62102, 0o5261], q0, 2);
        let (pa, pz, pq) = tstlts2(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z raw-lands NOVAC");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `UPDTCALL` @b22:0o3206: CAF PRIO26 / TC FINDVAC / dead tails.
#[test]
fn updtcall_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o22);
        let (prio, a, z, q) =
            caf_exec(&mut c, 0o3206, 0o7717, &[0o37717, 0o5105, 0o3003, 0o44066, 0o5261], q0, 2);
        let (pa, pz, pq) = updtcall(prio);
        assert_eq!(a, pa, "A prio={:06o}/0x{:04X}", prio, prio);
        assert_eq!(z, pz, "Z");
        assert_eq!(q, pq, "tc park (seed {:06o})", q0);
    }
}

/// `FLIP` @fixed 0o4606: CA DSPTAB+11 / EXTEND RXOR LCHAN / MASK POSMAX /
/// AD BIT15 / TS DSPTAB+11 / TC Q. AD BIT15 arms the TS clamp on the
/// 01/10 bands; the armed leg skips `TC Q` (Z parks at 0o4615, Q keeps
/// its seed).
#[test]
fn flip_diff() {
    // (c1035, L, Q seed): normal, ±0, +ovf arm (0o40000), -ovf arm.
    for (d0, l0, q0) in [
        (0o000000u16, 0o000000u16, 0o12345u16), // A=0+BIT15=0o40000: +ovf arm
        (0o10000u16, 0o000000, 0o000000),       // 0o50000: -ovf arm
        (0o77777u16, 0o77777u16, 0o000001),     // -0 edges: normal leg
        (0o41414u16, 0o10000, 0o000002),        // normal leg
        (0o37777u16, 0o37777, 0o000003),        // ^ cancels, +ovf arm
    ] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4606, &[0o31035, 0o6, 0o6001, 0o74733, 0o64735, 0o55035, 0o2]);
        let posmax = c.read(0o4733);
        let bit15 = c.read(0o4735);
        c.write(0o1035, d0);
        c.write(REG_L, l0);
        c.write(REG_Q, q0);
        c.update_pc(0o4606);
        for _ in 0..7 {
            c.step();
        }
        let out = flip(d0, l0, posmax, bit15, q0);
        assert_eq!(c.read(REG_A), out.a, "A d={:06o} l={:06o}", d0, l0);
        assert_eq!(c.read(0o1035), out.dtab, "DSPTAB+11 d={:06o}", d0);
        assert_eq!(c.read(REG_Z), out.z, "Z d={:06o} clamped={}", d0, out.clamped);
        assert_eq!(c.read(REG_Q), out.q, "Q d={:06o}", d0);
    }
}

/// `TICKTEST` @b22:0o3430: CAF BIT5 / MASK EXTVBACT / CCS A / TC DOTICK.
/// ragc `ccs` skips the `TC` when the mask is zero (NOVAC leg lives) and
/// DECREMENTS A when it is not.
#[test]
fn ticktest_diff() {
    for c1043 in [0o000000u16, 0o77777u16, 0o10020u16, 0o12345u16] {
        let mut c = cpu();
        window(&mut c, 0o22);
        pin_rom(
            &mut c,
            0o3430,
            &[0o34747, 0o71043, 0o10000, 0o3441, 0o37716, 0o5072],
        );
        let bit5 = c.read(0o4747);
        let prio25 = c.read(0o7716);
        c.write(0o1043, c1043);
        c.update_pc(0o3430);
        let (a, z, q, zeroed) = ticktest(bit5, c1043, prio25);
        for _ in 0..if zeroed { 5 } else { 4 } {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A c1043={:06o}/0x{:04X}", c1043, c1043);
        assert_eq!(c.read(REG_Z), z, "Z c1043={:06o} zeroed={}", c1043, zeroed);
        assert_eq!(c.read(REG_Q), q, "tc park");
    }
}

/// `ROLLOVER` @b27:0o3247: CA FLAGWRD6 / MASK GMBDRBIT / EXTEND BZF
/// PITCHOFF+4 / CAF PRIO10 / TC NOVAC. Zero-mask branches (raw land, no
/// Q park); else the unconditional TC NOVAC raw-lands with Q parked.
#[test]
fn rollover_diff() {
    for (f6, q0) in [
        (0o000000u16, 0o12345u16), // mask -> 0: BZF branch leg
        (0o77777u16, 0o000001),    // -0: mask live GMBDR bits: fall leg
        (0o00102u16, 0o000002),    // FLAGWRD6's own bit: fall leg
    ] {
        let mut c = cpu();
        window(&mut c, 0o27);
        pin_rom(
            &mut c,
            0o3247,
            &[0o30102, 0o74742, 0o6, 0o13264, 0o34737, 0o5072],
        );
        let gmbdr = c.read(0o4742);
        let prio10 = c.read(0o4737);
        c.write(0o102, f6);
        c.write(REG_Q, q0);
        c.update_pc(0o3247);
        let branch = rd15(f6) & rd15(gmbdr) == 0;
        for _ in 0..if branch { 4 } else { 6 } {
            c.step();
        }
        let out = rollover(f6, gmbdr, prio10, q0);
        assert_eq!(out.branched, branch, "leg selector f6={:06o}", f6);
        assert_eq!(c.read(REG_A), out.a, "A f6={:06o}/0x{:04X}", f6, f6);
        assert_eq!(c.read(REG_Z), out.z, "Z f6={:06o} branch={}", f6, branch);
        assert_eq!(c.read(REG_Q), out.q, "Q f6={:06o}", f6);
    }
}
