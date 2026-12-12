//! sw-22 sweep-5 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest sections of the 1917 selfcheck-
//! passing unported labels (sweep-4 list continued past the sw-21 skips).
//! Skipped by design: BRSPOT2/BRSPOT3/BRSPOT4/COMFAIL1/EXITSPOT/FRSTZERO
//! (INDEX-fold re-decode, issue #19/#20 class), TCNOVAC (live NOVAC leg),
//! the P51-P53 chains, ADS re-decode corners.
//! ragc quirks mirrored, never patched:
//! * ragc disassembles EVERY cls-1 word with the exb nibble (bits 11-10 of
//!   the 15-bit field) nonzero as an UNCONDITIONAL `tcf` landing Z on
//!   `inst_data & 0o7777`, no Q park (ACCHERE / ADR77770 / DISPNOT /
//!   ENTERDAT / IMUGOOD / SNAPEND / STARTSW / IMUBAD / GOMARS / P70A).
//! * `tc` parks Q := own+1 and lands Z on the RAW OPERAND: `TC Q` lands on
//!   the Q register cell itself, Z = 0o2, NOT C(Q) (360-CDUE); `TC
//!   TASKOVER` lands on the fixed entry 0o5261 (TCTSKOVR).
//! * CAF/CS pool operands (0o34755/0o44755/0o34735) read the ROM-backed
//!   0o47xx cells LIVE: erasable seeds at the 11-bit aliases are DEAD for
//!   reads, so the harness feeds `cpu.read` of the pool cell (IMUBAD /
//!   GOMARS / P70A).
//! * superbank (rope row 32 = binsource bank 0o40) is visible only after
//!   `write_io(0o7, 0o100)` UNSHIFTED plus fbank 0o30 in cell 0o4
//!   (360-CDUE).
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

/// Superbank flag: bit 0o100 UNSHIFTED on the BB port (cell 0o7).
fn superbank(cpu: &mut AgcCpu<'static>) {
    cpu.superbank_strap(true);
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

/// `360-CDUE` @b40:0o2634 (row 32: superbank + fbank 0o30): bare `TC Q`.
/// Z lands on the RAW operand = the Q register CELL 0o2 (not C(Q)); Q is
/// parked own+1 = 0o2635 whatever was seeded.
#[test]
fn c360_cdue_diff() {
    for q0 in [0o12345u16, 0, 0o77777, 0xFFFF] {
        let mut c = cpu();
        superbank(&mut c);
        window(&mut c, 0o30);
        pin_rom(&mut c, 0o2634, &[0o00002, 0o00006]);
        c.write(REG_Q, q0);
        c.update_pc(0o2634);
        c.step();
        let (z, _q) = c360_cdue();
        assert_eq!(c.read(REG_Z), z, "Z raw-lands Q cell 0o2 (seed {:06o}/0x{:04X})", q0, q0);
        // sw-111: bare `TC Q` targets cell 2 == RegQ -> stock parks
        // nothing (agc_engine.c:2628); the seed survives.
        assert_eq!(c.read(REG_Q), q0, "tc q inert (seed {:06o})", q0);
    }
}

/// `ACCHERE` @b20:0o3435: bare `TCF ACCTHERE` (word 0o13467, exb 1).
/// Z lands 0o3467; A/Q pass through.
#[test]
fn acchere_diff() {
    for (a0, q0) in [(0o12345u16, 0o04321u16), (0, 0), (0xFFFF, 0o77777)] {
        let mut c = cpu();
        window(&mut c, 0o20);
        pin_rom(&mut c, 0o3435, &[0o13467]);
        c.write(REG_A, a0);
        c.write(REG_Q, q0);
        c.update_pc(0o3435);
        c.step();
        assert_eq!(c.read(REG_Z), acchere(), "Z raw TCF land");
        assert_eq!(c.read(REG_A), a0, "A passthrough");
        assert_eq!(c.read(REG_Q), q0, "tcf never parks Q");
    }
}

/// `ADR77770` @fixed 0o5731: bare `TCF OCT77770` (word 0o15650, exb 2).
/// Z lands on the OCT77770 CONSTANT CELL 0o5650 — the address, never the
/// constant word itself.
#[test]
fn adr77770_diff() {
    for (a0, q0) in [(0o12345u16, 0o04321u16), (0, 0), (0xFFFF, 0o77777)] {
        let mut c = cpu();
        pin_rom(&mut c, 0o5731, &[0o15650]);
        c.write(REG_A, a0);
        c.write(REG_Q, q0);
        c.update_pc(0o5731);
        c.step();
        assert_eq!(c.read(REG_Z), adr77770(), "Z lands 0o5650");
        assert_eq!(c.read(REG_A), a0, "A passthrough");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `DISPNOT` @b36:0o3016: bare `TCF ENDOFJOB` (word 0o15155, exb 2 —
/// identical encoding to ASCTERM3). Z lands the fixed cell 0o5155.
#[test]
fn dispnot_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o36);
        pin_rom(&mut c, 0o3016, &[0o15155]);
        c.write(REG_Q, q0);
        c.update_pc(0o3016);
        c.step();
        assert_eq!(c.read(REG_Z), dispnot(), "Z lands fixed 0o5155");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `ENTERDAT` @b7:0o2073: bare `TCF GETDAT` (word 0o12063, exb 1) —
/// BACKWARD landing on 0o2063 inside the same window.
#[test]
fn enterdat_diff() {
    for (a0, q0) in [(0o12345u16, 0o04321u16), (0, 0), (0xFFFF, 0o77777)] {
        let mut c = cpu();
        window(&mut c, 0o7);
        pin_rom(&mut c, 0o2073, &[0o12063]);
        c.write(REG_A, a0);
        c.write(REG_Q, q0);
        c.update_pc(0o2073);
        c.step();
        assert_eq!(c.read(REG_Z), enterdat(), "Z backward-lands 0o2063");
        assert_eq!(c.read(REG_A), a0, "A passthrough");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `IMUGOOD` @b7:0o3627: bare `TCF GOODEND` (word 0o13656, exb 1). Z 0o3656.
#[test]
fn imugood_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o7);
        pin_rom(&mut c, 0o3627, &[0o13656]);
        c.write(REG_Q, q0);
        c.update_pc(0o3627);
        c.step();
        assert_eq!(c.read(REG_Z), imugood(), "Z lands 0o3656");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `SNAPEND` @b5:0o3664: bare `TCF DNTMEXIT` (word 0o13713, exb 1). Z 0o3713.
#[test]
fn snapend_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o5);
        pin_rom(&mut c, 0o3664, &[0o13713]);
        c.write(REG_Q, q0);
        c.update_pc(0o3664);
        c.step();
        assert_eq!(c.read(REG_Z), snapend(), "Z lands 0o3713");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `STARTSW` @b5:0o2451: bare `TCF SKIPSIM` (word 0o12456, exb 1). Z 0o2456.
#[test]
fn startsw_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o5);
        pin_rom(&mut c, 0o2451, &[0o12456]);
        c.write(REG_Q, q0);
        c.update_pc(0o2451);
        c.step();
        assert_eq!(c.read(REG_Z), startsw(), "Z lands 0o2456");
        assert_eq!(c.read(REG_Q), q0, "Q seed kept");
    }
}

/// `TCTSKOVR` @fixed 0o4353: bare `TC TASKOVER`. Q parked own+1=0o4354,
/// Z raw-lands the fixed TASKOVER entry 0o5261.
#[test]
fn tctskovr_diff() {
    for q0 in [0o12345u16, 0o77777, 0] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4353, &[0o05261]);
        c.write(REG_Q, q0);
        c.update_pc(0o4353);
        c.step();
        let (z, q) = tctskovr();
        assert_eq!(c.read(REG_Z), z, "Z raw-lands TASKOVER (seed {:06o})", q0);
        assert_eq!(c.read(REG_Q), q, "tc park (seed {:06o})", q0);
    }
}

/// `IMUBAD` @b7:0o3630: `CAF ZERO / TCF BADEND` — pool ZERO word fed LIVE
/// (erasable alias seeds are DEAD for pool reads).
#[test]
fn imubad_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o7);
        pin_rom(&mut c, 0o3630, &[0o34755, 0o13653]);
        let zero = c.read(0o4755);
        c.write(REG_Q, q0);
        c.update_pc(0o3630);
        for _ in 0..2 {
            c.step();
        }
        let (a, z) = imubad(zero);
        assert_eq!(c.read(REG_A), a, "A = pool ZERO {:06o}/0x{:04X}", zero, zero);
        assert_eq!(c.read(REG_Z), z, "Z TCF land 0o3653");
        assert_eq!(c.read(REG_Q), q0, "Q untouched");
    }
}

/// `GOMARS` @b10:0o2331: `CAF BIT15 / TCF GOFLASH2` — pool BIT15 (cell
/// 0o4735) fed live; TCF landing 0o2501, same target as GODSP2.
#[test]
fn gomars_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o10);
        pin_rom(&mut c, 0o2331, &[0o34735, 0o12501]);
        let bit15 = c.read(0o4735);
        c.write(REG_Q, q0);
        c.update_pc(0o2331);
        for _ in 0..2 {
            c.step();
        }
        let (a, z) = gomars(bit15);
        assert_eq!(c.read(REG_A), a, "A = pool BIT15 {:06o}/0x{:04X}", bit15, bit15);
        assert_eq!(c.read(REG_Z), z, "Z TCF land 0o2501");
        assert_eq!(c.read(REG_Q), q0, "Q untouched");
    }
}

/// `P70A` @b21:0o2070: `CS ZERO / TCF +3` — pool ZERO complemented into A,
/// TCF lands own+3 = 0o2074.
#[test]
fn p70a_diff() {
    for q0 in [0o12345u16, 0, 0o77777] {
        let mut c = cpu();
        window(&mut c, 0o21);
        pin_rom(&mut c, 0o2070, &[0o44755, 0o12074]);
        let zero = c.read(0o4755);
        c.write(REG_Q, q0);
        c.update_pc(0o2070);
        for _ in 0..2 {
            c.step();
        }
        let (a, z) = p70a(zero);
        assert_eq!(c.read(REG_A), a, "A = CS pool ZERO {:06o}/0x{:04X}", zero, zero);
        assert_eq!(c.read(REG_Z), z, "Z TCF land 0o2074");
        assert_eq!(c.read(REG_Q), q0, "Q untouched");
    }
}
