//! sw-29 symtab sweep-12 differential tests: twelve SIZE-1 `TC <land>`
//! roots resolved by SYMTAB anchoring (`scripts/rom_locate.py --symtab`,
//! SELFCHECK against the .agc opcode classes at the computed rope cell),
//! the smallest remaining SELFCHECK-OK unported sections — one
//! self-terminating instruction each, so the root never falls through.
//! ragc quirks mirrored, never patched:
//! * `tc` lands Z on `inst_data & 0o7777` and ALWAYS parks the
//!   executing pc cell (own+1 in program order) into the L/Q cell
//!   (REG_LR == cell 2), even though a bare `TC` looks Q-neutral on the
//!   real AGC; A is untouched.
//! * `LRALT`'s operand is the assembled `INITREAD - 1` predecessor cell
//!   (0o3122) — ragc lands on the raw operand field verbatim.
//! * P70/P71 share the identical LEGAL? word (0o2105) and P74 reuses
//!   the P72/P73 AVFLAGP word — each kept and pinned separately for
//!   mutation coverage.
//! * Four roots sit in SUPERBANK binsource banks 0o40-0o41: window via
//!   `write_io(0o7, 0o000100)` UNSHIFTED plus cell 0o4 =
//!   (binsource - 0o10) << 10; the rest use the plain FBANK window.
//! Skipped by design (ledger notes): the rest of the size-1 pool is
//! `CAF/CA/TS <cell>` fall-in glues (tail word belongs to the next
//! label's live chain — DEFER with it, same cull as sweep-10: 2SECDELY,
//! CNTRCHK, COPIES, FLATOUT, MARKWAKE, NEEDLES, PLAYJUM1, PREMON1,
//! PRIODSP, REQDATZ, SETPOS2, SETUP71, VBAD, ZACCDOT, ...), OCT/DEC
//! data-word labels (6SECS, DT/TAU, ELRCODE1, RNDCON, VNDSPCON),
//! INDEX-fold corners (Q+10000, issue #19 class), the AGC self-check
//! SOPTION*/SOPTON10 chain (SELFCHK targets DEFER), P57OPT2/R51.2
//! (P51-P53 live chains), and NDCMPTST (`TC L` register-cell landing —
//! Z lands on erasable cell 0o1 whose next fetch is unseeded).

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

/// `CL1/NET+` @b20:0o3466: TC DO1/NET+ (0o3730).
#[test]
fn cl1_net_plus_diff() {
    tc_diff(0o20, false, 0o3466, 0o03730, cl1_net_plus);
}

/// `DKALT` @b16:0o3445: TC ALTSYST (0o3435).
#[test]
fn dkalt_diff() {
    tc_diff(0o16, false, 0o3445, 0o03435, dkalt);
}

/// `DP1OUTSF` @b40-super:0o2744: TC DPOUT (0o2757).
#[test]
fn dp1outsf_diff() {
    tc_diff(0o40, true, 0o2744, 0o02757, dp1outsf);
}

/// `END2DEC` @b40-super:0o3341: TC DSPDCWD1 (0o3267).
#[test]
fn end2dec_diff() {
    tc_diff(0o40, true, 0o3341, 0o03267, end2dec);
}

/// `ENDCHKG` @b37:0o2366: TC QPLACE (0o1417).
#[test]
fn endchkg_diff() {
    tc_diff(0o37, false, 0o2366, 0o01417, endchkg);
}

/// `GOPROG2` @b5:0o2766: TC STARTSB2 (0o3157).
#[test]
fn goprog2_diff() {
    tc_diff(0o5, false, 0o2766, 0o03157, goprog2);
}

/// `LOADLV1` @b41-super:0o2001: TC LOADLV (0o3020).
#[test]
fn loadlv1_diff() {
    tc_diff(0o41, true, 0o2001, 0o03020, loadlv1);
}

/// `LRALT` @b25:0o3102: TC INITREAD - 1 (0o3122).
#[test]
fn lralt_diff() {
    tc_diff(0o25, false, 0o3102, 0o03122, lralt);
}

/// `NVSUBB` @b41-super:0o2000: TC NVSUB1 (0o3557).
#[test]
fn nvsubb_diff() {
    tc_diff(0o41, true, 0o2000, 0o03557, nvsubb);
}

/// `P70` @b21:0o2067: TC LEGAL? (0o2105).
#[test]
fn p70_diff() {
    tc_diff(0o21, false, 0o2067, 0o02105, p70);
}

/// `P71` @b21:0o2072: TC LEGAL? (0o2105).
#[test]
fn p71_diff() {
    tc_diff(0o21, false, 0o2072, 0o02105, p71);
}

/// `P74` @b35:0o2457: TC AVFLAGP (0o2361).
#[test]
fn p74_diff() {
    tc_diff(0o35, false, 0o2457, 0o02361, p74);
}
