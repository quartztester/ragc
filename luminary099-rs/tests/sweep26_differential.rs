//! sw-26 sweep-7 differential tests: twelve self-contained roots whose
//! entries were resolved by SYMTAB anchoring (`scripts/rom_locate.py
//! --symtab`, SELFCHECK against the .agc opcode classes at the computed
//! rope cell), picked as the smallest remaining sections of the 1880
//! selfcheck-passing unported labels. Skipped by design: the INDEX-fold/
//! EXT-MP re-decode class (issue #19/#20), live NOVAC/INTPRET legs, the
//! P51-P53 chains, ADS re-decode corners, plus ZDATA2 (`DXCH ALTSAVE`,
//! extended-kaddr corner) and ZEROING (`TS L`, register-clamp corner).
//! ragc quirks mirrored, never patched:
//! * CAF/CA of pool cells reads the LIVE cell into A as `se(word)` —
//!   UP70/UP71/UP72 alias the ZERO/ONE/TWO cells 0o4755/0o4753/0o4752 and
//!   BIT1 aliases ONE at 0o4753 (GTSGO+ON / POSFNCT1 / SETMARK / SETNORM /
//!   TPMODE / TRANS4 / V7xUPDAT); FOURTEEN is a fixed cell 0o4317
//!   (LRPOSCAN); `CA FUNCTION` reads erasable 0o1750, which is seedable —
//!   plain-RAM reads do not alias (SCALSTRT).
//! * every cls-1 word with nonzero exb nibble is an UNCONDITIONAL TCF
//!   landing Z on `inst_data & 0o7777`: FORWARD into fixed bank 3
//!   (TPMODE -> NEWMODE 0o6063), yaYUL-resolved offsets (`TCF +2` ->
//!   own+2 POSFNCT1 0o3232; `GOQTRIMG +1` -> 0o3115 GTSGO+ON;
//!   `V73UPDAT +1` -> 0o3760 V7xUPDAT, mid-routine past the head).
//! * `TS k` stores `wr15(pre-clamp A)`; the clamp arms (A bits 15-14 ==
//!   10 -> 0xFFFE, 01 -> 1) clamp A and SKIP the next word, so the armed
//!   path lands Z on own+2 = 0o2200 instead of the TCF target 0o2232
//!   (TSENSE).
//! * V7xUPDAT entries live in SUPERBANK 0o43 (rope row 0o43), reachable
//!   only via `write_io(0o7, 0o000100)` UNSHIFTED plus cell 0o4 =
//!   (0o43 - 0o10) << 10.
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

/// SUPERBANK 0o43 window (rope row 0o43): unshifted superbank bit on I/O
/// channel 7, fbank index 0o33 - 0o10 in cell 0o4.
fn window43(cpu: &mut AgcCpu<'static>) {
    cpu.write_io(0o7, 0o000100);
    cpu.write(0o4, (0o43 - 0o10) << 10);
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
/// Q passes through the whole root. `pre` arms the bank window.
fn caf_tcf_diff(
    pre: fn(&mut AgcCpu<'static>),
    entry: u16,
    words: &[u16],
    operand_cell: usize,
    port: fn(u16) -> (u16, u16),
) {
    for q0 in [0o12345u16, 0, 0o77777, 0xFFFF] {
        let mut c = cpu();
        pre(&mut c);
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
        assert_eq!(
            c.read(REG_Q), q0,
            "Q untouched (seed {:06o}/0x{:04X})",
            q0, q0
        );
    }
}

fn w10(c: &mut AgcCpu<'static>) {
    window(c, 0o10);
}
fn w17(c: &mut AgcCpu<'static>) {
    window(c, 0o17);
}
fn w21(c: &mut AgcCpu<'static>) {
    window(c, 0o21);
}
fn w25(c: &mut AgcCpu<'static>) {
    window(c, 0o25);
}
fn w43(c: &mut AgcCpu<'static>) {
    window43(c);
}

/// `GTSGO+ON` @b21:0o3112: `CAF TWO / TCF GOQTRIMG +1` (0o3115), pool
/// 0o4752 live.
#[test]
fn gtsgo_on_diff() {
    caf_tcf_diff(w21, 0o3112, &[0o34752, 0o13115], 0o4752, gtsgo_on);
}

/// `LRPOSCAN` @b25:0o3526: `CAF FOURTEEN / TCF LRPOSNXT` (0o3475), fixed
/// cell 0o4317 live.
#[test]
fn lrposcan_diff() {
    caf_tcf_diff(w25, 0o3526, &[0o34317, 0o13475], 0o4317, lrposcan);
}

/// `POSFNCT1` @b21:0o3227: `CAF BIT1 / TCF +2` (own+2 = 0o3232), pool
/// 0o4753 live.
#[test]
fn posfnct1_diff() {
    caf_tcf_diff(w21, 0o3227, &[0o34753, 0o13232], 0o4753, posfnct1);
}

/// `SETMARK` @b10:0o2527: `CAF ZERO / TCF JOBXCHS` (0o2775), pool 0o4755.
#[test]
fn setmark_diff() {
    caf_tcf_diff(w10, 0o2527, &[0o34755, 0o12775], 0o4755, setmark);
}

/// `SETNORM` @b10:0o2535: `CAF ONE / TCF JOBXCHS` (0o2775), pool 0o4753.
#[test]
fn setnorm_diff() {
    caf_tcf_diff(w10, 0o2535, &[0o34753, 0o12775], 0o4753, setnorm);
}

/// `TPMODE` @b10:0o3634: `CAF ONE / TCF NEWMODE` — FORWARD land into
/// fixed bank 3 at 0o6063, pool 0o4753 live.
#[test]
fn tpmode_diff() {
    caf_tcf_diff(w10, 0o3634, &[0o34753, 0o16063], 0o4753, tpmode);
}

/// `TRANS4` @b17:0o2352: `CA FOUR / TCF TSNUMBRT` (0o2216), pool 0o4751.
#[test]
fn trans4_diff() {
    caf_tcf_diff(w17, 0o2352, &[0o34751, 0o12216], 0o4751, trans4);
}

/// `V70UPDAT` @b43:0o3751: `CAF UP70 / TCF V73UPDAT +1` (0o3760) —
/// SUPERBANK 0o43, pool 0o4755 live.
#[test]
fn v70updat_diff() {
    caf_tcf_diff(w43, 0o3751, &[0o34755, 0o13760], 0o4755, v70updat);
}

/// `V71UPDAT` @b43:0o3753: `CAF UP71 / TCF V73UPDAT +1` (0o3760) —
/// SUPERBANK 0o43, pool 0o4753 live.
#[test]
fn v71updat_diff() {
    caf_tcf_diff(w43, 0o3753, &[0o34753, 0o13760], 0o4753, v71updat);
}

/// `V72UPDAT` @b43:0o3755: `CAF UP72 / TCF V73UPDAT +1` (0o3760) —
/// SUPERBANK 0o43, pool 0o4752 live.
#[test]
fn v72updat_diff() {
    caf_tcf_diff(w43, 0o3755, &[0o34752, 0o13760], 0o4752, v72updat);
}

/// `SCALSTRT` @b21:0o3464: `CA FUNCTION / TCF SCALDONE` (0o3506). The
/// operand is erasable 0o1750: seed it, CA reads the live cell back
/// (plain-RAM reads do not alias mod 0o2000).
#[test]
fn scalstrt_diff() {
    for seed in [0o12345u16, 0, 0o77777, 0xFFFF, 0o177777, 0x8000] {
        for q0 in [0o05671u16, 0] {
            let mut c = cpu();
            window(&mut c, 0o21);
            pin_rom(&mut c, 0o3464, &[0o31750, 0o13506]);
            c.write(0o1750, seed);
            let op = c.read(0o1750);
            c.write(REG_A, 0o13571);
            c.write(REG_Q, q0);
            c.update_pc(0o3464);
            for _ in 0..2 {
                c.step();
            }
            let (a, z) = scalstrt(op);
            assert_eq!(
                c.read(REG_A), a,
                "A = se(C(0o1750 = {:06o}/0x{:04X}))",
                op, op
            );
            assert_eq!(c.read(REG_Z), z, "Z TCF land 0o3506");
            assert_eq!(
                c.read(REG_Q), q0,
                "Q untouched (seed {:06o}/0x{:04X})",
                q0, q0
            );
        }
    }
}

/// One TS + TCF root: unarmed seeds run 2 steps and land on the TCF
/// target; armed clamp seeds (0x8000 -> 0xFFFE, 0x4000 -> 1) run 1 step
/// and land own+2. The TS store is `wr15(pre-clamp A)` in both arms.
fn ts_tcf_diff(
    entry: u16,
    words: &[u16],
    cell: usize,
    port: fn(u16) -> (u16, u16, u16),
) {
    for a0 in [0o12345u16, 0, 0o77777, 0xFFFF, 0x8000, 0x4000, 0o177777, 0o40001] {
        let mut c = cpu();
        window(&mut c, 0o17);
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

/// `TSENSE` @b17:0o2176: `TS SENSETYP / TCF QRCONTRL` (0o2232; armed skip
/// lands own+2 = 0o2200).
#[test]
fn tsense_diff() {
    ts_tcf_diff(0o2176, &[0o55500, 0o12232], 0o1500, tsense);
}
