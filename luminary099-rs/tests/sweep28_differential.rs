//! sw-28 symtab sweep-9 differential tests: twelve size-3 roots resolved
//! by SYMTAB anchoring (`scripts/rom_locate.py --symtab`, SELFCHECK against
//! the .agc opcode classes at the computed rope cell), picked as the
//! smallest remaining SELFCHECK-OK unported sections. Seven DISPLAY /
//! P20-25 roots keep the sweep-8 `TS <cell> / CAF <op> / TCF <land>` shape
//! (store cell parameterized); four other-bank roots invert it
//! (`CAF|CA <op> / TS <cell> / TCF <land>`). Skipped by design:
//! GOPERF4R/WHATEXIT/C33JMP (TC tail jumps away — the second word never
//! executes, not self-contained), MARKPERF (standalone MASK re-decode
//! corner), POSCHECK/SETTIME/ENDMODE (INDEX-fold, issue #19 class),
//! EXTEND-BZMF CHKLIST and EXTEND-DCA POSEC (re-decode corners). ragc
//! quirks mirrored, never patched:
//! * `TS k` stores `wr15(pre-clamp A)`; the clamp arms (A & 0xC000 ==
//!   0x8000 -> 0xFFFE, 0x4000 -> 1) SKIP only the next word — the CAF —
//!   so the armed path runs 2 steps instead of 3 and A stays clamped,
//!   while the TCF at own+2 STILL runs: Z = the land on both arms.
//! * In the CAF-first shape, A = `se(live op word)` has bit15 == bit14,
//!   so the TS clamp structurally cannot arm: 3 steps on every seed.
//! * CAF/CA reads the LIVE operand cell: windowed ROM cells
//!   0o3544/0o3524/0o3502/0o3476 (CLOCKCON/BITS7+4/PERF2MSK/PERFMASK),
//!   pool 0o4746/0o4755 (BIT6/ZERO), fixed 0o7737 (BIT15+6), erasable
//!   0o1670 (LRLCTR) and windowed 0o2370 (V37QCAD) — never seed shadows.
//! * TCF lands Z on the raw operand inside each root's FBANK window:
//!   GOFLASH2 0o2501, GODSPRS 0o2640, GODSPRS1 0o2642, RR1AXIS 0o2257,
//!   DESRTRN 0o2463, RATERROR 0o3232, VMEASCHK 0o3250, GOGOPROG 0o2230.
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

/// One `TS <store> / CAF <op> / TCF <land>` root in an FBANK window.
/// Unarmed seeds run 3 steps; armed clamp seeds (0x8000 -> 0xFFFE,
/// 0x4000 -> 1) skip the CAF and run 2 — Z lands on `land` either way.
fn ts_caf_tcf_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    op_cell: usize,
    store_cell: usize,
    port: fn(u16, u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o177777, 0o40001] {
        let mut c = cpu();
        window(&mut c, bank);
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
            c.read(store_cell), stored,
            "C({:06o}/0x{:04X}) store wr15(pre-clamp A {:06o}/0x{:04X})",
            store_cell, store_cell as u16, a0, a0
        );
        assert_eq!(
            c.read(REG_A), a,
            "A {} (seed {:06o}/0x{:04X}, C({:06o}/0x{:04X})={:06o}/0x{:04X})",
            if armed { "clamped" } else { "= se(op)" },
            a0,
            a0,
            op_cell,
            op_cell as u16,
            op,
            op
        );
        assert_eq!(c.read(REG_Z), z, "Z TCF land (seed {:06o}/0x{:04X})", a0, a0);
        assert_eq!(
            c.read(REG_Q), 0o05671,
            "Q untouched (seed {:06o}/0x{:04X})",
            0o05671,
            0o05671
        );
    }
}

/// One `CAF|CA <op> / TS <store> / TCF <land>` root. The CA loads
/// `se(live op word)`; its TS clamp cannot arm (bit15 == bit14), so all
/// seeds run 3 steps and A == stored path is uniform.
fn caf_ts_tcf_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    op_cell: usize,
    store_cell: usize,
    port: fn(u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0o40001] {
        let mut c = cpu();
        window(&mut c, bank);
        pin_rom(&mut c, entry, words);
        let op = c.read(op_cell);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(entry);
        c.step();
        c.step();
        c.step();
        let (a, stored, z) = port(op);
        assert_eq!(
            c.read(store_cell), stored,
            "C({:06o}/0x{:04X}) store wr15(se(op)) (op {:06o}/0x{:04X}, seed A {:06o}/0x{:04X})",
            store_cell, store_cell as u16, op, op, a0, a0
        );
        assert_eq!(
            c.read(REG_A), a,
            "A = se(op {:06o}/0x{:04X})",
            op,
            op
        );
        assert_eq!(c.read(REG_Z), z, "Z TCF land (op {:06o}/0x{:04X})", op, op);
        assert_eq!(
            c.read(REG_Q), 0o05671,
            "Q untouched (op {:06o}/0x{:04X})",
            op,
            op
        );
    }
}

/// `CLOCPLAY` @b10:0o2474: TS PLAYTEM1 / CAF CLOCKCON (0o3544) / TCF
/// GOFLASH2 (0o2501).
#[test]
fn clocplay_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2474,
        &[0o54155, 0o33544, 0o12501],
        0o3544,
        0o155,
        clocplay,
    );
}

/// `EXDSPRET` @b10:0o2621: TS PLAYTEM1 / CAF BIT15+6 (0o7737) / TCF
/// GOFLASH2 (0o2501).
#[test]
fn exdspret_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2621,
        &[0o54155, 0o37737, 0o12501],
        0o7737,
        0o155,
        exdspret,
    );
}

/// `GODSPRET` @b10:0o2447: TS PLAYTEM1 / CAF BIT6 (0o4746) / TCF
/// GOFLASH2 (0o2501).
#[test]
fn godspret_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2447,
        &[0o54155, 0o34746, 0o12501],
        0o4746,
        0o155,
        godspret,
    );
}

/// `PRIODSPR` @b10:0o2505: TS PLAYTEM1 / CAF BITS7+4 (0o3524) / TCF
/// GODSPRS (0o2640).
#[test]
fn priodspr_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2505,
        &[0o54155, 0o33524, 0o12640],
        0o3524,
        0o155,
        priodspr,
    );
}

/// `GOPERF2R` @b10:0o2711: TS PLAYTEM1 / CAF PERF2MSK (0o3502) / TCF
/// GODSPRS (0o2640).
#[test]
fn goperf2r_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2711,
        &[0o54155, 0o33502, 0o12640],
        0o3502,
        0o155,
        goperf2r,
    );
}

/// `GOPERFRS` @b10:0o2706: TS PLAYTEM1 / CAF PERFMASK (0o3476) / TCF
/// GODSPRS (0o2640).
#[test]
fn goperfrs_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2706,
        &[0o54155, 0o33476, 0o12640],
        0o3476,
        0o155,
        goperfrs,
    );
}

/// `GODSPR2` @b10:0o2454: TS PLAYTEM4 (0o160) / CAF ZERO (0o4755) / TCF
/// GODSPRS1 (0o2642).
#[test]
fn godspr2_diff() {
    ts_caf_tcf_diff(
        0o10,
        0o2454,
        &[0o54160, 0o34755, 0o12642],
        0o4755,
        0o160,
        godspr2,
    );
}

/// `RRTONLY` @b25:0o2252: TS RDES (0o1313) / CAF ZERO (0o4755) / TCF
/// RR1AXIS (0o2257).
#[test]
fn rrtonly_diff() {
    ts_caf_tcf_diff(
        0o25,
        0o2252,
        &[0o55313, 0o34755, 0o12257],
        0o4755,
        0o1313,
        rrtonly,
    );
}

/// `NORDSTAL` @b25:0o2467: CAF ZERO (0o4755) / TS RADCADR (0o1303) / TCF
/// DESRTRN (0o2463).
#[test]
fn nordstal_diff() {
    caf_ts_tcf_diff(
        0o25,
        0o2467,
        &[0o34755, 0o55303, 0o12463],
        0o4755,
        0o1303,
        nordstal,
    );
}

/// `RATEDAMP` @b16:0o3220: CA ZERO (0o4755) / TS P-RHCCTR (0o0043) / TCF
/// RATERROR (0o3232).
#[test]
fn ratedamp_diff() {
    caf_ts_tcf_diff(
        0o16,
        0o3220,
        &[0o34755, 0o54043, 0o13232],
        0o4755,
        0o0043,
        ratedamp,
    );
}

/// `NORLITE` @b33:0o3532: CA LRLCTR (0o1670) / TS LRRCTR (0o1671) / TCF
/// VMEASCHK (0o3250).
#[test]
fn norlite_diff() {
    caf_ts_tcf_diff(
        0o33,
        0o3532,
        &[0o31670, 0o55671, 0o13250],
        0o1670,
        0o1671,
        norlite,
    );
}

/// `POOFIZZ` @b4:0o2263: CAF V37QCAD (0o2370 window) / TS TEMPFLSH
/// (0o0374) / TCF GOGOPROG (0o2230).
#[test]
fn poofizz_diff() {
    caf_ts_tcf_diff(
        0o4,
        0o2263,
        &[0o32370, 0o54374, 0o12230],
        0o2370,
        0o0374,
        poofizz,
    );
}
