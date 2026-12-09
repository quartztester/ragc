//! sw-27 symtab sweep-8 differential tests: twelve size-3 DISPLAY_INTERFACE
//! roots (`TS PLAYTEM1 / CAF <mask> / TCF <land>`) resolved by SYMTAB
//! anchoring (`scripts/rom_locate.py --symtab`, SELFCHECK against the .agc
//! opcode classes at the computed rope cell), picked as the smallest
//! remaining SELFCHECK-OK unported sections. Skipped by design: the size-2
//! roots GOPERF4R/WHATEXIT/C33JMP (land mid-routine into unexecuted
//! unported targets, not self-contained), the INDEX-fold roots
//! POSCHECK/SETTIME/ENDMODE (issue #19 class), EXTEND-BZMF CHKLIST and
//! EXTEND-DCA POSEC (re-decode corners). ragc quirks mirrored, never
//! patched:
//! * `TS k` (word 0o54155, PLAYTEM1 = erasable 0o155) stores
//!   `wr15(pre-clamp A)`; the clamp arms (A bits 15-14 == 10 -> 0xFFFE,
//!   01 -> 1) SKIP the next word — here the CAF — so the armed path runs
//!   2 steps instead of 3, A stays clamped, and the TCF at own+2 STILL
//!   runs: Z = the TCF land on both arms (unlike TSENSE where the skip
//!   jumped over the TCF itself).
//! * CAF reads the LIVE operand into A as `se(word)`: windowed ROM cells
//!   0o3506/0o3507/0o3032/0o3502/0o3476/0o3505 (MARK3MSK/MARK4MSK/
//!   MARKFMSK/PERF2MSK/PERFMASK/REDOMASK) and pool cells 0o4735/0o4736
//!   (BIT15/BIT14), never seed shadows.
//! * TCF lands Z on the raw operand: GOFLASH2 0o2501 (word 0o12501),
//!   GODSPRS 0o2640 (word 0o12640), GODSPR2 0o2454 (word 0o12454) — all
//!   inside the bank 0o10 FBANK window.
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

/// One `TS PLAYTEM1 / CAF op / TCF land` root in the bank 0o10 window.
/// Unarmed seeds run 3 steps; armed clamp seeds (0x8000 -> 0xFFFE,
/// 0x4000 -> 1) skip the CAF and run 2 — Z lands on `land` either way.
fn ts_caf_tcf_diff(
    entry: u16,
    words: &[u16],
    op_cell: usize,
    port: fn(u16, u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o177777, 0o40001] {
        let mut c = cpu();
        window(&mut c, 0o10);
        pin_rom(&mut c, entry, words);
        let op = c.read(op_cell);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(entry);
        c.step();
        let armed = matches!(a0 & 0xC000, 0x8000 | 0x4000);
        if !armed {
            c.step();
        }
        c.step(); // the TCF at own+2 runs on both arms
        let (a, stored, z) = port(a0, op);
        assert_eq!(
            c.read(0o155), stored,
            "PLAYTEM1 0o155/0x006D store wr15(pre-clamp A {:06o}/0x{:04X})",
            a0, a0
        );
        assert_eq!(
            c.read(REG_A), a,
            "A {} (seed {:06o}/0x{:04X}, C({:06o}/0x{:04X})={:06o}/0x{:04X})",
            if armed { "clamped" } else { "= se(op)" },
            a0, a0, op_cell, op_cell as u16, op, op
        );
        assert_eq!(c.read(REG_Z), z, "Z TCF land (seed {:06o}/0x{:04X})", a0, a0);
        assert_eq!(
            c.read(REG_Q), 0o05671,
            "Q untouched (seed {:06o}/0x{:04X})",
            0o05671, 0o05671
        );
    }
}

/// `GOMARK3` @b10:0o2342: `TS PLAYTEM1 / CAF MARK3MSK / TCF GOFLASH2`
/// (0o2501); MARK3MSK = windowed 0o3506.
#[test]
fn gomark3_diff() {
    ts_caf_tcf_diff(0o2342, &[0o54155, 0o33506, 0o12501], 0o3506, gomark3);
}

/// `GOMARK4` @b10:0o2345: `TS PLAYTEM1 / CAF MARK4MSK / TCF GOFLASH2`;
/// MARK4MSK = windowed 0o3507.
#[test]
fn gomark4_diff() {
    ts_caf_tcf_diff(0o2345, &[0o54155, 0o33507, 0o12501], 0o3507, gomark4);
}

/// `GOMARKF` @b10:0o2334: `TS PLAYTEM1 / CAF MARKFMSK / TCF GOFLASH2`;
/// MARKFMSK = windowed 0o3032.
#[test]
fn gomarkf_diff() {
    ts_caf_tcf_diff(0o2334, &[0o54155, 0o33032, 0o12501], 0o3032, gomarkf);
}

/// `GOMARK3R` @b10:0o2362: `TS PLAYTEM1 / CAF MARK3MSK / TCF GODSPRS`
/// (0o2640).
#[test]
fn gomark3r_diff() {
    ts_caf_tcf_diff(0o2362, &[0o54155, 0o33506, 0o12640], 0o3506, gomark3r);
}

/// `GOMARKFR` @b10:0o2353: `TS PLAYTEM1 / CAF MARKFMSK / TCF GODSPRS`
/// (0o2640).
#[test]
fn gomarkfr_diff() {
    ts_caf_tcf_diff(0o2353, &[0o54155, 0o33032, 0o12640], 0o3032, gomarkfr);
}

/// `GOMARKR` @b10:0o2350: `TS PLAYTEM1 / CAF BIT15 / TCF GODSPR2`
/// (0o2454); BIT15 = pool 0o4735.
#[test]
fn gomarkr_diff() {
    ts_caf_tcf_diff(0o2350, &[0o54155, 0o34735, 0o12454], 0o4735, gomarkr);
}

/// `GOPERF2` @b10:0o2631: `TS PLAYTEM1 / CAF PERF2MSK / TCF GOFLASH2`;
/// PERF2MSK = windowed 0o3502.
#[test]
fn goperf2_diff() {
    ts_caf_tcf_diff(0o2631, &[0o54155, 0o33502, 0o12501], 0o3502, goperf2);
}

/// `GOPERFS` @b10:0o2626: `TS PLAYTEM1 / CAF PERFMASK / TCF GOFLASH2`;
/// PERFMASK = windowed 0o3476.
#[test]
fn goperfs_diff() {
    ts_caf_tcf_diff(0o2626, &[0o54155, 0o33476, 0o12501], 0o3476, goperfs);
}

/// `REFLASH` @b10:0o2460: `TS PLAYTEM1 / CAF REDOMASK / TCF GOFLASH2`;
/// REDOMASK = windowed 0o3505.
#[test]
fn reflash_diff() {
    ts_caf_tcf_diff(0o2460, &[0o54155, 0o33505, 0o12501], 0o3505, reflash);
}

/// `REFLASHR` @b10:0o2463: `TS PLAYTEM1 / CAF REDOMASK / TCF GODSPRS`
/// (0o2640).
#[test]
fn reflashr_diff() {
    ts_caf_tcf_diff(0o2463, &[0o54155, 0o33505, 0o12640], 0o3505, reflashr);
}

/// `REGODSP` @b10:0o2466: `TS PLAYTEM1 / CAF BIT14 / TCF GOFLASH2`; BIT14
/// = pool 0o4736.
#[test]
fn regodsp_diff() {
    ts_caf_tcf_diff(0o2466, &[0o54155, 0o34736, 0o12501], 0o4736, regodsp);
}

/// `REGODSPR` @b10:0o2471: `TS PLAYTEM1 / CAF BIT14 / TCF GODSPR2`
/// (0o2454).
#[test]
fn regodspr_diff() {
    ts_caf_tcf_diff(0o2471, &[0o54155, 0o34736, 0o12454], 0o4736, regodspr);
}
