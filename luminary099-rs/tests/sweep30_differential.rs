//! sw-28 symtab sweep-11 differential tests: twelve size-3/4 roots
//! resolved by SYMTAB anchoring (`scripts/rom_locate.py --symtab`,
//! SELFCHECK against the .agc opcode classes at the computed rope cell),
//! picked as the smallest remaining SELFCHECK-OK unported sections from
//! the sweep29 clean-tail pool. All bodies run to completion before the
//! tail `TCF`: new helper shapes TS/CS/TCF, CS/TS/TCF, TS/TS/TCF,
//! CS/AD/TCF, CAF/TC, CAF/TS(L)/TCF, CA-CS bracketing a TS, CAF/TS/TS,
//! and the CS/MASK/TS trio. ragc quirks mirrored, never patched:
//! * a CS-loaded A is `!se(word)`: bit15 == bit14 survives the
//!   complement, so every TS fed by CS|CA|CAF has its clamp arms
//!   structurally unreachable — those roots run all words on every seed.
//!   Only BADEND and DEFUNCT (raw-A TS first) have armed arms: the clamp
//!   skips exactly the word at own+1 and the TCF at own+2 still runs
//!   (Z = land on both arms); DEFUNCT's skipped second TS leaves its
//!   fresh-zero cell.
//! * `POS2CHK`'s `TC POSTST` parks the executing pc cell (entry + 2)
//!   into Q; its trailing `TCF UPDATCHK` is a dead tail (never
//!   executes — ported live prefix only, ledger note).
//! * MASK is the standalone cls-7 op through the read_s15 port; in the
//!   SERVICER pair the MASK operand cell IS the later TS store cell —
//!   MASK reads the seed before the TS overwrites it.
//! * operands are read LIVE: pool cells 0o4755/0o4762/0o4745/0o4752/
//!   0o4736 are ROM-backed constant-pool words; FMAXODD 0o2002 and
//!   OCT63 0o2351 are windowed ROM cells of their root's own FBANK row.
//! Skipped by design (ledger notes): WRITEV (`TS L` + numeric CA +
//! `TCF -9D` negative-label corner), IRIG1 (`TS EBANK` bank-register
//! re-encode), and all pool entries whose first word jumps away or that
//! hit INDEX-fold/EXTEND re-decode corners (sweep-8/9 notes still apply).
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

/// Seed an erasable operand cell and return its LIVE read-back value.
fn seed(cpu: &mut AgcCpu<'static>, cell: usize, v: u16) -> u16 {
    cpu.write(cell, v);
    cpu.read(cell)
}

/// One raw-A TS-first root: `TS / <skip-target> / TCF` — armed clamp
/// (band 0x8000 -> 0xFFFE, 0x4000 -> 1) skips word 2, TCF still runs.
fn ts_first_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    op_cell: usize,
    store: usize,
    port: fn(u16, u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o40001] {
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
        c.step();
        let (a, stored, z) = port(a0, op);
        assert_eq!(
            c.read(store), stored,
            "C({:06o}/0x{:04X}) = wr15(pre-clamp A {:06o}/0x{:04X})",
            store, store as u16, a0, a0
        );
        assert_eq!(
            c.read(REG_A), a,
            "A {} (seed {:06o}/0x{:04X}, op {:06o}/0x{:04X})",
            if armed { "clamped" } else { "loaded" },
            a0,
            a0,
            op,
            op
        );
        assert_eq!(c.read(REG_Z), z, "Z TCF land (seed {:06o})", a0);
        assert_eq!(c.read(REG_Q), 0o05671, "Q untouched (seed {:06o})", a0);
    }
}

/// One fully-run root (clamp structurally unarmable): `steps` steps on
/// every seed; A seeds prove the leading load overwrites unconditionally.
fn linear_diff(
    bank: u16,
    entry: u16,
    words: &[u16],
    steps: u8,
    mut setup: impl FnMut(&mut AgcCpu<'static>, u16) -> u16,
    port: fn(u16) -> (u16, u16, u16),
    store: usize,
    label: &str,
) {
    for a0 in [0o12345u16, 0xFFFF] {
        let mut c = cpu();
        window(&mut c, bank);
        pin_rom(&mut c, entry, words);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        let h = setup(&mut c, a0);
        c.update_pc(entry);
        for _ in 0..steps {
            c.step();
        }
        let (a, stored, z) = port(h);
        assert_eq!(
            c.read(store), stored,
            "{label}: C({:06o}/0x{:04X}) = {:06o}/0x{:04X} (h {:06o})",
            store, store as u16, stored, stored, h
        );
        assert_eq!(c.read(REG_A), a, "{label}: A (h {:06o}/0x{:04X})", h, h);
        assert_eq!(c.read(REG_Z), z, "{label}: Z land (h {:06o})", h);
        assert_eq!(c.read(REG_Q), 0o05671, "{label}: Q untouched");
    }
}

/// `BADEND` @b7:0o3653: TS RUPTREG2 / CS ZERO / TCF GOODEND+2.
#[test]
fn badend_diff() {
    ts_first_diff(
        0o7,
        0o3653,
        &[0o54071, 0o44755, 0o13660],
        0o4755,
        0o71,
        badend,
    );
}

/// `DEFUNCT` @b21:0o3237: TS K2CNTRAL / TS K2CNTRAL+1 / TCF FUNCT2.
/// Armed: second store never happens (cell stays the fresh 0).
#[test]
fn defunct_diff() {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o40001] {
        let mut c = cpu();
        window(&mut c, 0o21);
        pin_rom(&mut c, 0o3237, &[0o55741, 0o55742, 0o13246]);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(0o3237);
        c.step();
        let armed = matches!(a0 & 0xC000, 0x8000 | 0x4000);
        if !armed {
            c.step();
        }
        c.step();
        let (a, st0, st1, z) = defunct(a0);
        assert_eq!(
            c.read(0o1741), st0,
            "C(K2CNTRAL {:06o}) = wr15({:06o}) seed {:06o}",
            st0, a0, a0
        );
        assert_eq!(
            c.read(0o1742), st1,
            "C(K2CNTRAL+1) {} seed {:06o}",
            if armed { "skipped (fresh 0)" } else { "stored" },
            a0
        );
        assert_eq!(c.read(REG_A), a, "A {} seed {:06o}", if armed { "clamped" } else { "same" }, a0);
        assert_eq!(c.read(REG_Z), z, "Z FUNCT2 land");
        assert_eq!(c.read(REG_Q), 0o05671, "Q untouched");
    }
}

/// `IGNITE1` @b36:0o3122: CS CNTDNDEX(pool 0o4762) / TS DISPDEX / TCF
/// ENDOFJOB. 3 steps, clamp cannot arm; A seed is dead (overwritten).
#[test]
fn ignite1_diff() {
    linear_diff(
        0o36,
        0o3122,
        &[0o44762, 0o55162, 0o15155],
        3,
        |c, _a0| c.read(0o4762),
        ignite1,
        0o1162,
        "IGNITE1",
    );
}

/// `ZERODATA` @b21:0o3047: CAF ZERO / TS L / TCF ZDATA2. TS onto the L
/// register cell 0o1 goes through the plain wr15 cell port.
#[test]
fn zerodata_diff() {
    linear_diff(
        0o21,
        0o3047,
        &[0o34755, 0o54001, 0o12261],
        3,
        |c, _a0| c.read(0o4755),
        zerodata,
        REG_L,
        "ZERODATA",
    );
}

/// `FCOMPSET` @b31:0o2226: CS FMAXODD(win 0o2002 live) / AD FP(0o1467) /
/// TCF FLATOUT2. Two-operand port; setup returns the FP seed.
#[test]
fn fcompset_diff() {
    let mut c = cpu();
    window(&mut c, 0o31);
    pin_rom(&mut c, 0o2226, &[0o42002, 0o61467, 0o12240]);
    let fmaxodd = c.read(0o2002);
    for fp0 in [0o04321u16, 0o00007] {
        let mut c = cpu();
        window(&mut c, 0o31);
        pin_rom(&mut c, 0o2226, &[0o42002, 0o61467, 0o12240]);
        let fp = seed(&mut c, 0o1467, fp0);
        c.write(REG_A, 0o12345);
        c.write(REG_Q, 0o05671);
        c.update_pc(0o2226);
        for _ in 0..3 {
            c.step();
        }
        let (a, z) = fcompset(fmaxodd, fp);
        assert_eq!(c.read(REG_A), a, "FCOMPSET: A fp {:06o}/0x{:04X}", fp, fp);
        assert_eq!(c.read(REG_Z), z, "FCOMPSET: Z FLATOUT2 land");
        assert_eq!(c.read(REG_Q), 0o05671, "FCOMPSET: Q untouched");
    }
}

/// `POS2CHK` @b33:0o2540: CAF BIT7(pool 0o4745 live) / TC POSTST. 2
/// steps; Q parked with the executing pc cell (entry + 2 = 0o2542).
#[test]
fn pos2chk_diff() {
    let mut c = cpu();
    window(&mut c, 0o33);
    pin_rom(&mut c, 0o2540, &[0o34745, 0o3674, 0o13115]);
    let bit7 = c.read(0o4745);
    for a0 in [0o12345u16, 0xFFFF] {
        let mut c = cpu();
        window(&mut c, 0o33);
        pin_rom(&mut c, 0o2540, &[0o34745, 0o3674, 0o13115]);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(0o2540);
        c.step();
        c.step();
        let (a, z, q) = pos2chk(bit7, 0o2542);
        assert_eq!(c.read(REG_A), a, "POS2CHK: A = se(BIT7 {:06o})", bit7);
        assert_eq!(c.read(REG_Z), z, "POS2CHK: Z POSTST land 0o3674");
        assert_eq!(c.read(REG_Q), q, "POS2CHK: Q parked own+2 0o2542");
    }
}

/// `+QMIN` @b17:0o2304: CA 14MS(win 0o3136 LIVE: k = word & 0o7777, the
/// bit-11 is address, not opcode) / TS TJU / CS 14MS / TCF MINQR.
#[test]
fn plus_qmin_diff() {
    linear_diff(
        0o17,
        0o2304,
        &[0o33136, 0o55525, 0o43136, 0o12320],
        4,
        |c, _a0| c.read(0o3136),
        plus_qmin,
        0o1525,
        "+QMIN",
    );
}

/// `-QMIN` @b17:0o2310: CS 14MS / TS TJU / CA 14MS / TCF MINQR.
#[test]
fn minus_qmin_diff() {
    linear_diff(
        0o17,
        0o2310,
        &[0o43136, 0o55525, 0o33136, 0o12320],
        4,
        |c, _a0| c.read(0o3136),
        minus_qmin,
        0o1525,
        "-QMIN",
    );
}

/// `DOWNGTS` @b20:0o3712: CAF ZERO / TS ALLOWGTS / TS INGTS / TCF
/// DOCKTEST. Both stores take the same value.
#[test]
fn downgts_diff() {
    for a0 in [0o12345u16, 0xFFFF] {
        let mut c = cpu();
        window(&mut c, 0o20);
        pin_rom(&mut c, 0o3712, &[0o34755, 0o55502, 0o55632, 0o12777]);
        let zero = c.read(0o4755);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(0o3712);
        for _ in 0..4 {
            c.step();
        }
        let (a, st0, st1, z) = downgts(zero);
        assert_eq!(
            c.read(0o1502), st0,
            "DOWNGTS: C(ALLOWGTS {:06o}/0x{:04X}) zero {:06o}/0x{:04X}",
            st0, st0, zero, zero
        );
        assert_eq!(c.read(0o1632), st1, "DOWNGTS: C(INGTS)");
        assert_eq!(c.read(REG_A), a, "DOWNGTS: A");
        assert_eq!(c.read(REG_Z), z, "DOWNGTS: Z DOCKTEST land 0o2777");
        assert_eq!(c.read(REG_Q), 0o05671, "DOWNGTS: Q untouched");
    }
}

/// `CHECKIN` @b17:0o2300: CS TEMP31(0o1736) / MASK OCT63(win 0o2351) /
/// TS OLDQRMIN(0o1461) / TCF XTRANS.
#[test]
fn checkin_diff() {
    let mut c = cpu();
    window(&mut c, 0o17);
    let oct63 = c.read(0o2351);
    for t0 in [0o04321u16, 0o07777] {
        let mut c = cpu();
        window(&mut c, 0o17);
        pin_rom(&mut c, 0o2300, &[0o41736, 0o72351, 0o55461, 0o13112]);
        let temp31 = seed(&mut c, 0o1736, t0);
        c.write(REG_A, 0o12345);
        c.write(REG_Q, 0o05671);
        c.update_pc(0o2300);
        for _ in 0..4 {
            c.step();
        }
        let (a, stored, z) = checkin(temp31, oct63);
        assert_eq!(
            c.read(0o1461), stored,
            "CHECKIN: C(OLDQRMIN {:06o}/0x{:04X}) temp31 {:06o}/0x{:04X} oct63 {:06o}/0x{:04X}",
            stored, stored, temp31, temp31, oct63, oct63
        );
        assert_eq!(c.read(REG_A), a, "CHECKIN: A");
        assert_eq!(c.read(REG_Z), z, "CHECKIN: Z XTRANS land 0o3112");
        assert_eq!(c.read(REG_Q), 0o05671, "CHECKIN: Q untouched");
    }
}

/// One SERVICER CS/MASK/TS root where the MASK reads the store cell's
/// seed before the TS overwrites it (pool op cell read live).
fn servicer_mask_diff(
    entry: u16,
    words: &[u16],
    pool_cell: usize,
    rw_cell: usize,
    rw0: u16,
    z_lit: u16,
    port: fn(u16, u16) -> (u16, u16, u16),
    label: &str,
) {
    let mut c = cpu();
    window(&mut c, 0o33);
    let pool = c.read(pool_cell);
    for a0 in [0o12345u16, 0xFFFF] {
        let mut c = cpu();
        window(&mut c, 0o33);
        pin_rom(&mut c, entry, words);
        let rw = seed(&mut c, rw_cell, rw0);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o05671);
        c.update_pc(entry);
        for _ in 0..4 {
            c.step();
        }
        let (a, stored, z) = port(pool, rw);
        assert_eq!(
            c.read(rw_cell), stored,
            "{label}: C({:06o}) = {:06o}/0x{:04X} (pool {:06o} rw-seed {:06o})",
            rw_cell, stored, stored, pool, rw
        );
        assert_eq!(c.read(REG_A), a, "{label}: A");
        assert_eq!(c.read(REG_Z), z, "{label}: Z land {:06o}", z_lit);
        assert_eq!(c.read(REG_Q), 0o05671, "{label}: Q untouched");
    }
}

/// `NODVMON1` @b33:0o2342: CS AUXFLBIT(0o4752) / MASK FLAGWRD6 / TS
/// FLAGWRD6 / TCF USEJETS.
#[test]
fn nodvmon1_diff() {
    servicer_mask_diff(
        0o2342,
        &[0o44752, 0o70102, 0o54102, 0o12375],
        0o4752,
        0o102,
        0o04321,
        0o2375,
        nodvmon1,
        "NODVMON1",
    );
}

/// `USEGTS` @b33:0o2336: CS USEQRJTS(0o4736) / MASK DAPBOOLS / TS
/// DAPBOOLS / TCF SERVOUT.
#[test]
fn usegts_diff() {
    servicer_mask_diff(
        0o2336,
        &[0o44736, 0o70111, 0o54111, 0o12400],
        0o4736,
        0o111,
        0o07777,
        0o2400,
        usegts,
        "USEGTS",
    );
}
