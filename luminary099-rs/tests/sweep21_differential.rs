//! sw-21 sweep-4 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest sections of the 1929 selfcheck-
//! passing unported labels (sweep-3 list continued past the sw-20 skips).
//! Skipped by design: OVERSUB2 / STARTSTO (INDEX-fold re-decode, issue
//! #19 class), ACCEPTUP / R21LEM1 / CALCRGVG / REDOMANC / REDOMANN (live
//! NOVAC / INTPRET legs), TPSL1 (ADS re-decode corner), the P51-P53 chains.
//! ragc quirks mirrored, never patched:
//! * ragc disassembles EVERY cls-1 word with the exb nibble (bits 11-10 of
//!   the 15-bit field) nonzero as an UNCONDITIONAL `tcf` landing Z on
//!   `inst_data & 0o7777`, no Q park (ABRTJADR / ASCTERM3 / +RMIN / -XMIN /
//!   DECQTIMR / DECRTIMR / COMFAIL3 / GODSP2 / NEGSHAFT / BRSPOT1).
//! * PRIO12's `TCF 10000` (word 0o12000, operand bit10 doubling as the
//!   exb nibble) still dispatches as TCF and lands Z on the raw 13-bit
//!   data 0o2000, NOT on the intended 0o10000 target (PRIO12).
//! * CA/CS operands go through the 13-bit data mask: `CA 14MS` hits the
//!   in-window ROM cell 0o3136 and `CS TEN` the fixed cell 0o4363 — both
//!   feed live words, seeds on 0o1136/0o0363 are DEAD (plus_rmin,
//!   minus_xmin).
//! * `tc` parks Q := own+1 and lands Z on the RAW operand (TCFINDVC).
//! * `ts` stores the pre-clamp `wr15(A)`; the clamp arms pre-arm Z to
//!   own+2, skipping the tail TCF (DECQTIMR / DECRTIMR).
//! * CA operand 0o5 IS the Z cell: it reads its own pc+1 (COMFAIL3).
//! * windowed-ROM operand cells drop writes — the AD operand is fed as the
//!   live rope word (NEGSHAFT).
//! * INDEX folds `C(0o1346)` into the next instruction word with the 15-bit
//!   ones-complement s15_add BEFORE decode (BRSPOT1, small idx only).
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z};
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

/// FBANK window: binsource bank.
fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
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

/// `ABRTJADR` @b5:0o3416: bare `TCF ABRTJASK` (exb 3). Z lands 0o3417.
#[test]
fn abrtjadr_diff() {
    for (a0, q0) in [(0o12345u16, 0o04321u16), (0, 0), (0xFFFF, 0o77777)] {
        let mut c = cpu();
        window(&mut c, 0o5);
        pin_rom(&mut c, 0o3416, &[0o13417, 0o33477]);
        c.write(REG_A, a0);
        c.write(REG_Q, q0);
        c.update_pc(0o3416);
        c.step();
        assert_eq!(c.read(REG_Z), abrtjadr(), "Z raw TCF land");
        assert_eq!(c.read(REG_A), a0, "A passthrough");
        assert_eq!(c.read(REG_Q), q0, "tcf never parks Q");
    }
}

/// `ASCTERM3` @b30:0o2755: bare `TCF ENDOFJOB`, lands FIXED cell 0o5155.
#[test]
fn ascterm3_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o30);
        pin_rom(&mut c, 0o2755, &[0o15155]);
        c.write(REG_Q, q0);
        c.update_pc(0o2755);
        c.step();
        assert_eq!(c.read(REG_Z), ascterm3(), "Z lands fixed 0o5155");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `PRIO12` @fixed 0o4644: word 0o12000 dispatches as unconditional TCF,
/// raw-landing Z on 0o2000, A/Q untouched whatever the seed.
#[test]
fn prio12_diff() {
    for a0 in [0o000000u16, 0o12345, 0o77777, 0xFFFF] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4644, &[0o12000, 0o35012]);
        c.write(REG_A, a0);
        c.update_pc(0o4644);
        c.step();
        assert_eq!(c.read(REG_Z), prio12(), "raw TCF land a0={:06o}", a0);
        assert_eq!(c.read(REG_A), a0, "A passthrough a0={:06o}", a0);
    }
}

/// `TCFINDVC` @fixed 0o4354: bare `TC FINDVAC`, Q parked.
#[test]
fn tcfindvc_diff() {
    for q0 in [0o12345u16, 0o77777] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4354, &[0o5105]);
        c.write(REG_Q, q0);
        c.update_pc(0o4354);
        c.step();
        let (z, q) = tcfindvc();
        assert_eq!(c.read(REG_Z), z, "Z raw-lands FINDVAC");
        assert_eq!(c.read(REG_Q), q, "tc park (seed {:06o})", q0);
    }
}

/// `+RMIN` @b17:0o2314: `CA 14MS / TCF +2` — operand is the IN-WINDOW ROM
/// cell 0o3136 (writes dropped): the port is fed the live rope word.
#[test]
fn plus_rmin_diff() {
    let mut c = cpu();
    window(&mut c, 0o17);
    pin_rom(&mut c, 0o2314, &[0o33136, 0o12317]);
    let w = c.read(0o3136);
    c.update_pc(0o2314);
    for _ in 0..2 {
        c.step();
    }
    let (a, z) = plus_rmin(w);
    assert_eq!(c.read(REG_A), a, "A live operand {:06o}/0x{:04X}", w, w);
    assert_eq!(c.read(REG_Z), z, "Z");
}

/// `-XMIN` @b16:0o3062: `CS TEN / TCF +2` — operand is the FIXED constant
/// cell 0o4363: the port is fed the live word.
#[test]
fn minus_xmin_diff() {
    let mut c = cpu();
    window(&mut c, 0o16);
    pin_rom(&mut c, 0o3062, &[0o44363, 0o13065]);
    let w = c.read(0o4363);
    c.update_pc(0o3062);
    for _ in 0..2 {
        c.step();
    }
    let (a, z) = minus_xmin(w);
    assert_eq!(c.read(REG_A), a, "A live operand {:06o}/0x{:04X}", w, w);
    assert_eq!(c.read(REG_Z), z, "Z");
}

/// `COMFAIL3` @b36:0o2616: `CA Z / TCF +2` — the CA reads its own pc+1.
#[test]
fn comfail3_diff() {
    let mut c = cpu();
    window(&mut c, 0o36);
    pin_rom(&mut c, 0o2616, &[0o30005, 0o12621]);
    c.write(REG_A, 0o12345);
    c.update_pc(0o2616);
    for _ in 0..2 {
        c.step();
    }
    let (a, z) = comfail3();
    assert_eq!(c.read(REG_A), a, "A = own+1 read through Z cell");
    assert_eq!(c.read(REG_Z), z, "Z TCF land");
}

/// `GODSP2` @b10:0o2445: `CAF ZERO / TCF GOFLASH2`, pool word fed live.
#[test]
fn godsp2_diff() {
    let mut c = cpu();
    window(&mut c, 0o10);
    pin_rom(&mut c, 0o2445, &[0o34755, 0o12501]);
    let zero = c.read(0o4755);
    c.update_pc(0o2445);
    for _ in 0..2 {
        c.step();
    }
    let (a, z) = godsp2(zero);
    assert_eq!(c.read(REG_A), a, "A = pool ZERO {:06o}", zero);
    assert_eq!(c.read(REG_Z), z, "Z TCF land 0o2501");
}

/// `DECQTIMR` @b16:0o2710: `TS QGIMTIMR / TCF CHKRTIMR`, clamp ±arms.
#[test]
fn decqtimr_diff() {
    for a0 in [
        0o000000u16, // normal
        0o77777,     // -0 normal
        0o12345,     // normal
        0x4000,      // +ovf arm -> A := +1, skip TCF
        0x8000,      // -ovf arm -> A := -2, skip TCF
        0o37777,     // normal top
    ] {
        let mut c = cpu();
        window(&mut c, 0o16);
        pin_rom(&mut c, 0o2710, &[0o55631, 0o12672]);
        c.write(REG_A, a0);
        c.update_pc(0o2710);
        c.step();
        if !decqtimr(a0).clamped {
            c.step();
        }
        let out = decqtimr(a0);
        assert_eq!(c.read(0o1631), out.cell, "C(0o1631) a0={:06o}", a0);
        assert_eq!(c.read(REG_A), out.a, "A a0={:06o} clamped={}", a0, out.clamped);
        assert_eq!(c.read(REG_Z), out.z, "Z a0={:06o} clamped={}", a0, out.clamped);
    }
}

/// `DECRTIMR` @b16:0o2712: `TS RGIMTIMR / TCF CHKRTIMR+3`.
#[test]
fn decrtimr_diff() {
    for a0 in [0o000000u16, 0o77777, 0o12345, 0x4000, 0x8000] {
        let mut c = cpu();
        window(&mut c, 0o16);
        pin_rom(&mut c, 0o2712, &[0o55633, 0o12675]);
        c.write(REG_A, a0);
        c.update_pc(0o2712);
        c.step();
        if !decrtimr(a0).clamped {
            c.step();
        }
        let out = decrtimr(a0);
        assert_eq!(c.read(0o1633), out.cell, "C(0o1633) a0={:06o}", a0);
        assert_eq!(c.read(REG_A), out.a, "A a0={:06o} clamped={}", a0, out.clamped);
        assert_eq!(c.read(REG_Z), out.z, "Z a0={:06o} clamped={}", a0, out.clamped);
    }
}

/// `NEGSHAFT` @b25:0o2601: `AD 20.5DEGS / TCF SHAFTLIM` — operand is the
/// in-window ROM word fed live; ±0 and carry edges on A.
#[test]
fn negshaft_diff() {
    let mut c = cpu();
    window(&mut c, 0o25);
    pin_rom(&mut c, 0o2601, &[0o62603, 0o12575, 0o3512]);
    let degs = c.read(0o2603);
    for a0 in [0o000000u16, 0o77777, 0o04265, 0o77776] {
        let mut c = cpu();
        window(&mut c, 0o25);
        pin_rom(&mut c, 0o2601, &[0o62603, 0o12575, 0o3512]);
        c.write(REG_A, a0);
        c.update_pc(0o2601);
        for _ in 0..2 {
            c.step();
        }
        let (a, z) = negshaft(a0, degs);
        assert_eq!(c.read(REG_A), a, "A a0={:06o}/0x{:04X} degs={:06o}", a0, a0, degs);
        assert_eq!(c.read(REG_Z), z, "Z a0={:06o}", a0);
    }
}

/// `BRSPOT1` @b31:0o2545: `INDEX WCHPHASE / TCF NEWPHASE` — the 15-bit
/// ones-complement fold into the TCF word, phase values 0..4 plus -0.
#[test]
fn brspot1_diff() {
    for w in [0o000000u16, 0o000001, 0o000002, 0o000003, 0o000004, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o31);
        pin_rom(&mut c, 0o2545, &[0o51346, 0o12362]);
        c.write(0o1346, w);
        c.update_pc(0o2545);
        for _ in 0..2 {
            c.step();
        }
        assert_eq!(
            c.read(REG_Z),
            brspot1(w),
            "Z idx={:06o}/0x{:04X}",
            w,
            w
        );
    }
}
