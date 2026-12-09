//! sw-29 symtab sweep-10 differential tests: twelve SIZE-1 `TC <land>`
//! roots resolved by SYMTAB anchoring (`scripts/rom_locate.py --symtab`,
//! SELFCHECK against the .agc opcode classes at the computed rope cell),
//! the smallest remaining SELFCHECK-OK unported sections — one
//! self-terminating instruction each, so the root never falls through.
//! ragc quirks mirrored, never patched:
//! * `tc` lands Z on `inst_data & 0o7777` and ALWAYS parks the
//!   executing pc cell (own+1 in program order) into the L/Q cell
//!   (REG_LR == cell 2), even though a bare `TC` looks Q-neutral on the
//!   real AGC; A is untouched.
//! * Four roots sit in SUPERBANK binsource banks 0o41-0o43: window via
//!   `write_io(0o7, 0o000100)` UNSHIFTED plus cell 0o4 =
//!   (binsource - 0o10) << 10; the rest use the plain FBANK window or
//!   the fixed bank.
//! * P72/P73 share the identical AVFLAGP word — both kept, literal
//!   pinned separately for mutation coverage.
//! Skipped by design (ledger notes): LDANZIG (`TCF DANZIG` — INTERPRETER
//! row/fbank mismatch under probe), size-1 `CAF/CA/TS <cell>` fall-in
//! glues (GODSP, COPYNORM, ... — tail word belongs to the next label's
//! live chain), OCT/DEC data-word labels, and TC roots named in ledger
//! DEFER chains.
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

/// One size-1 `TC <land>` root: one step lands Z on `word & 0o7777` and
/// parks own+1 into the Q cell; A untouched on every seed.
/// `superbank`: binsource 0o40-0o43 (window via I/O 7 unshifted bit).
fn tc_diff(
    bank: u16,
    superbank: bool,
    entry: u16,
    word: u16,
    port: fn(u16) -> (u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0o40001] {
        let mut c = cpu();
        if superbank {
            c.write_io(0o7, 0o000100);
            c.write(0o4, (bank - 0o10) << 10);
        } else {
            c.write(0o4, bank << 10);
        }
        pin_rom(&mut c, entry, &[word]);
        c.write(REG_A, a0);
        let a_seed = c.read(REG_A);
        c.write(REG_Q, 0o05671);
        c.update_pc(entry);
        c.step();
        let (z, park) = port(entry + 1);
        assert_eq!(
            c.read(REG_Z),
            z,
            "Z TC land (word {:06o}/0x{:04X}, entry {:06o}/0x{:04X})",
            word,
            word,
            entry,
            entry
        );
        assert_eq!(
            c.read(REG_Q),
            park,
            "Q parked own+1 (entry {:06o}/0x{:04X})",
            entry,
            entry
        );
        assert_eq!(c.read(REG_A), a_seed, "A untouched (seed {:06o}/0x{:04X})", a0, a0);
    }
}

/// `ENDLRH` @b34:0o3617: TC ENDOFJOB (0o5155).
#[test]
fn endlrh_diff() {
    tc_diff(0o34, false, 0o3617, 0o005155, endlrh);
}

/// `ENDPASTE` @fixed:0o4143: TC ENDOFJOB (0o5155).
#[test]
fn endpaste_diff() {
    tc_diff(0o2, false, 0o4143, 0o005155, endpaste);
}

/// `UPDTMEND` @b42-super:0o2032: TC ENDEXT (0o5472).
#[test]
fn updtmend_diff() {
    tc_diff(0o42, true, 0o2032, 0o005472, updtmend);
}

/// `THDUMP` @b31:0o2326: TC RTNHOLD (0o1607).
#[test]
fn thdump_diff() {
    tc_diff(0o31, false, 0o2326, 0o001607, thdump);
}

/// `ULLAGOFF` @b36:0o2566: TC NOULLAGE (0o2657).
#[test]
fn ullagoff_diff() {
    tc_diff(0o36, false, 0o2566, 0o002657, ullagoff);
}

/// `P72` @b35:0o2036: TC AVFLAGP (0o2361).
#[test]
fn p72_diff() {
    tc_diff(0o35, false, 0o2036, 0o002361, p72);
}

/// `P73` @b35:0o2225: TC AVFLAGP (0o2361).
#[test]
fn p73_diff() {
    tc_diff(0o35, false, 0o2225, 0o002361, p73);
}

/// `MIXAD` @b41-super:0o2260: TC MIXTEMP (0o0125).
#[test]
fn mixad_diff() {
    tc_diff(0o41, true, 0o2260, 0o000125, mixad);
}

/// `TCWAIT` @fixed:0o4352: TC WAITLIST (0o5203).
#[test]
fn tcwait_diff() {
    tc_diff(0o2, false, 0o4352, 0o005203, tcwait);
}

/// `SELFCHK` @b43-super:0o3363: TC SMODECHK (0o3326).
#[test]
fn selfchk_diff() {
    tc_diff(0o43, true, 0o3363, 0o003326, selfchk);
}

/// `GEOIMUTT` @b37:0o2004: TC IMUZERR (0o2325).
#[test]
fn geoimutt_diff() {
    tc_diff(0o37, false, 0o2004, 0o002325, geoimutt);
}

/// `GOALMCYC` @b41-super:0o2352: TC ALMCYCLE (0o4145).
#[test]
fn goalmcyc_diff() {
    tc_diff(0o41, true, 0o2352, 0o004145, goalmcyc);
}
