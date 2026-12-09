//! sw-25 sweep-6 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest sections of the 1898 selfcheck-
//! passing unported labels. Skipped by design: the INDEX-fold/EXT-MP
//! re-decode class (issue #19/#20), live NOVAC/INTPRET legs (STARTSIM,
//! GENMARK, SGNAGREE, RRZ2, IMUFINED, STOPCLOK), the P51-P53 chains, ADS
//! re-decode corners. ragc quirks mirrored, never patched:
//! * CAF/CA of pool cells (0o4755/0o4753/0o4746) or in-window/in-fixed ROM
//!   cells (0o3524/0o3521/0o2151) reads the LIVE cell into A as `se(word)`
//!   — erasable seeds alias only on writes (KEEPPRIO / MARKCOP / SETPRIO /
//!   MARKFORM / NEGDRIVE / POS1CHK / NOSHIFT / NORMUNX1 / SETMINDB).
//! * every cls-1 word with nonzero exb nibble is an UNCONDITIONAL TCF
//!   landing Z on `inst_data & 0o7777`; yaYUL has already resolved offset
//!   operands (`+2` -> own+3, `X+1`, `X-2`) into the word, so the landing
//!   can skip a routine head (NEGDRIVE 0o3575, POS1CHK 0o2541, NORMUNX1
//!   0o3730) or run BACKWARD (NOSHIFT 0o3765, SETMINDB 0o2131).
//! * `TS k` stores `wr15(pre-clamp A)`; the clamp arms (A bits 15-14 == 10
//!   -> 0xFFFE, 01 -> 1) clamp A and SKIP the next word, so the armed path
//!   lands Z on own+2 instead of executing the TCF (PRIOPLAY / GUIDSUB /
//!   JOBSLP2).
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

/// One CAF/CA + TCF root: 2 steps, A = live operand read, Z = TCF land,
/// Q passes through the whole root.
fn caf_tcf_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    operand_cell: usize,
    port: fn(u16) -> (u16, u16),
) {
    for q0 in [0o12345u16, 0, 0o77777, 0xFFFF] {
        let mut c = cpu();
        window(&mut c, bank);
        pin_rom(&mut c, entry, words);
        let op = c.read(operand_cell);
        c.write(REG_A, 0o13571);
        c.write(REG_Q, q0);
        c.update_pc(entry);
        for _ in 0..2 {
            c.step();
        }
        let (a, z) = port(op);
        assert_eq!(
            c.read(REG_A), a,
            "A = se(C({:06o}/0x{:04X}) = {:06o}/0x{:04X})",
            operand_cell, operand_cell as u16, op, op
        );
        assert_eq!(c.read(REG_Z), z, "Z TCF land (A {:06o}/0x{:04X})", a, a);
        assert_eq!(c.read(REG_Q), q0, "Q untouched (seed {:06o}/0x{:04X})", q0, q0);
    }
}

/// `KEEPPRIO` @b10:0o2545: `CAF ZERO / TCF PRIOPLAY`, pool 0o4755 live.
#[test]
fn keepprio_diff() {
    caf_tcf_diff(0o10, 0o2545, &[0o34755, 0o12617], 0o4755, keepprio);
}

/// `MARKCOP` @b10:0o2414: `CAF ONE / TCF PRIOPLAY`, pool 0o4753 live.
#[test]
fn markcop_diff() {
    caf_tcf_diff(0o10, 0o2414, &[0o34753, 0o12617], 0o4753, markcop);
}

/// `SETPRIO` @b10:0o2511: `CAF BITS7+4 / TCF GOFLASH2`, fixed 0o3524 live.
#[test]
fn setprio_diff() {
    caf_tcf_diff(0o10, 0o2511, &[0o33524, 0o12501], 0o03524, setprio);
}

/// `MARKFORM` @b10:0o2340: `CAF MPERFMSK / TCF GOFLASH2`, fixed 0o3521 live.
#[test]
fn markform_diff() {
    caf_tcf_diff(0o10, 0o2340, &[0o33521, 0o12501], 0o03521, markform);
}

/// `NEGDRIVE` @b21:0o3572: `CA BIT1 / TCF +2` (resolves own+3 = 0o3575,
/// skipping POSDRIVE's CS BIT1), pool 0o4753 live.
#[test]
fn negdrive_diff() {
    caf_tcf_diff(0o21, 0o3572, &[0o34753, 0o13575], 0o4753, negdrive);
}

/// `POS1CHK` @b33:0o2536: `CAF BIT6 / TCF +2` (own+3 = 0o2541), pool
/// 0o4746 live.
#[test]
fn pos1chk_diff() {
    caf_tcf_diff(0o33, 0o2536, &[0o34746, 0o12541], 0o4746, pos1chk);
}

/// `NOSHIFT` @b10:0o3771: `CAF ZERO / TCF OFFTUNIT-2` — BACKWARD land on
/// 0o3765, pool 0o4755 live.
#[test]
fn noshift_diff() {
    caf_tcf_diff(0o10, 0o3771, &[0o34755, 0o13765], 0o4755, noshift);
}

/// `NORMUNX1` @b10:0o3725: `CAF ONE / TCF NORMUNIT+1` — lands MID-ROUTINE
/// on 0o3730 (NORMUNIT at 0o3727), pool 0o4753 live.
#[test]
fn normunx1_diff() {
    caf_tcf_diff(0o10, 0o3725, &[0o34753, 0o13730], 0o4753, normunx1);
}

/// `SETMINDB` @b20:0o2141: `CAF NARROWDB / TCF SETMAXDB+1` — in-window ROM
/// operand 0o2151 (writes drop), BACKWARD land 0o2131.
#[test]
fn setmindb_diff() {
    caf_tcf_diff(0o20, 0o2141, &[0o32151, 0o12131], 0o02151, setmindb);
}

/// One TS + TCF root: unarmed seeds run 2 steps and land on the TCF
/// target; armed clamp seeds (0x8000 -> 0xFFFE, 0x4000 -> 1) run 1 step
/// and land own+2. The TS store is `wr15(pre-clamp A)` in both arms.
fn ts_tcf_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    cell: usize,
    port: fn(u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o177777, 0o40001] {
        let mut c = cpu();
        window(&mut c, bank);
        pin_rom(&mut c, entry, words);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(entry);
        c.step();
        let (a, stored, z) = port(a0);
        assert_eq!(c.read(cell), stored, "cell {:06o} store wr15(pre-clamp)", cell);
        assert_eq!(c.read(REG_A), a, "A after TS (seed {:06o}/0x{:04X})", a0, a0);
        let armed = matches!(a0 & 0xC000, 0x8000 | 0x4000);
        if !armed {
            c.step();
        }
        assert_eq!(
            c.read(REG_Z), z,
            "Z {} land (seed {:06o}/0x{:04X})",
            if armed { "skip own+2" } else { "TCF" },
            a0,
            a0
        );
        assert_eq!(c.read(REG_Q), 0o05671, "Q untouched");
    }
}

/// `PRIOPLAY` @b10:0o2617: `TS COPINDEX / TCF GOPLAY` (0o3071; armed skip
/// lands 0o2621).
#[test]
fn prioplay_diff() {
    ts_tcf_diff(0o10, 0o2617, &[0o54164, 0o13071], 0o0164, prioplay);
}

/// `GUIDSUB` @b31:0o2421: `TS NGUIDSUB / TCF CALCRGVG` (0o2753; armed skip
/// lands 0o2423).
#[test]
fn guidsub_diff() {
    ts_tcf_diff(0o31, 0o2421, &[0o55647, 0o12753], 0o1647, guidsub);
}

/// `JOBSLP2` @b1:0o3010: `TS BUF+1 / TCF EJSCAN` (0o3121; armed skip lands
/// 0o3012).
#[test]
fn jobslp2_diff() {
    ts_tcf_diff(0o1, 0o3010, &[0o54131, 0o13121], 0o0131, jobslp2);
}
