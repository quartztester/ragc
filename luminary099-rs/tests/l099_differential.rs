//! sw-125 (batch 98) Luminary099 differential harness: L099-unique roots
//! ported to `agc-sw-support` vs the LUMINARY099 rope under ragc.
//!
//! Entries come from the yaYUL symtab rebuilt from the pinned Luminary099
//! PAL (assembled MAIN.agc.bin byte-identical to
//! `ragc-ropes/res/LUMINARY099.ROM`, sha 1f5326e0...). Every window is
//! pinned and SELFCHECKed against the rope inside `win()`. FAIL3/MULTFAIL
//! retire through the MULTEXIT INDEX-fold tail (PC lands OC(SE(itemp1)+1));
//! R12LITES retires through ISWRETRN's TC Q (PC := seeded Q sentinel).
//! L099 RESUME/TASKOVER cells are 0o5270/0o5261; no root here lands on them.
use agc_sw_support::{fail3, multfail, r12lites};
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
        ragc_ropes::LUMINARY099_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}
/// Pin a window at `entry` (FBANK bank<<10 at cell 0o4 unless fixed-bank
/// visible >= 0o4000) and SELFCHECK every pinned word against the rope.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            c.read(entry as usize + j),
            *w,
            "SELFCHECK cell 0o{:o} bank 0o{:o}",
            entry as usize + j,
            bank
        );
    }
    c.update_pc(entry);
    c
}

const REG_A: usize = 0o0;
const REG_L: usize = 0o1;
const REG_Q: usize = 0o2;
const REG_Z: usize = 0o5;

/// Step until Z lands on `want_pc` (>= 0o4000 cannot false-match the FBANK
/// window sweep; 0o1101/0o5100 are never traversed on these paths).
/// Panics past the watchdog so an infinite root can never hang the suite.
fn run_to_pc(c: &mut AgcCpu<'static>, want_pc: u16, max: u32) -> u32 {
    for n in 1..=max {
        c.step();
        if c.read(REG_Z) == want_pc {
            return n;
        }
    }
    panic!(
        "run_to_pc watchdog: PC never reached 0o{:o} in {} steps (PC=0o{:o})",
        want_pc,
        max,
        c.read(REG_Z)
    );
}

macro_rules! ck {
    ($got:expr, $want:expr, $name:expr) => {
        assert_eq!(
            $got, $want,
            "{} (got 0o{:o}/0x{:x}, want 0o{:o}/0x{:x})",
            $name, $got, $got, $want, $want
        );
    };
}

// ------------------------------------------------------------- MULTEXIT ----
// XCH ITEMP1(0o61) / RELINT / INDEX A / TC L -> PC := OC(SE(itemp1)+1).
const MULTEXIT: [u16; 4] = [0o56061, 0o3, 0o50000, 0o1];
// ISWRETRN: XCH 0o1073 / XCH cell 4 / XCH 0o1073 / TC Q.
const ISWRETRN: [u16; 4] = [0o56073, 0o56004, 0o56073, 0o72];

/// SELFCHECK the shared fixed-bank tails on a fresh cpu.
fn tails(c: &mut AgcCpu<'static>) {
    for (j, w) in MULTEXIT.iter().enumerate() {
        assert_eq!(c.read(0o5624 + j), *w, "SELFCHECK MULTEXIT 0o{:o}", 0o5624 + j);
    }
    for (j, w) in ISWRETRN.iter().enumerate() {
        assert_eq!(c.read(0o4707 + j), *w, "SELFCHECK ISWRETRN 0o{:o}", 0o4707 + j);
    }
}

// ----------------------------------------------------------------- FAIL3 ----
// CA FAILREG+2(0o377) / MASK POSMAX(0o4733) / CCS A / TCF MULTFAIL /
// LXCH FAILREG+2 / TCF MULTEXIT. Zero arm skips the TCF (ragc CCS skips on
// zero); plus arm runs MULTFAIL then MULTEXIT. Q parks 0o5630.
const FAIL3: [u16; 6] = [0o30377, 0o74733, 0o10000, 0o15630, 0o22377, 0o15624];
const MULTFAIL: [u16; 4] = [0o30001, 0o64735, 0o54377, 0o15624];

#[test]
fn fail3_diff() {
    for (fr, l_seed) in [(0o000000u16, 0o020000u16), (0o77777, 0o000001), (0o77777, 0o037777)] {
        let mut c = win(0o2, 0o5613, &FAIL3);
        tails(&mut c);
        for (j, w) in MULTFAIL.iter().enumerate() {
            assert_eq!(c.read(0o5630 + j), *w, "SELFCHECK MULTFAIL 0o{:o}", 0o5630 + j);
        }
        let posmax = c.read(0o4733);
        let bit15 = c.read(0o4735);
        assert_eq!(posmax, 0o037777, "FAIL3 pool POSMAX word");
        assert_eq!(bit15, 0o040000, "FAIL3 pool BIT15 word");
        c.write(0o377, fr); // FAILREG+2
        c.write(0o376, 0o04321); // FAILREG+1 (DXCH pair mate, zero arm zeroes it)
        c.write(0o61, 0o01100); // ITEMP1 (return-cell - 1)
        c.write(REG_L, l_seed);
        c.write(REG_A, 0o012345);
        c.write(REG_Q, 0o055555);
        c.gint = false;
        let out = fail3(fr, posmax, bit15, l_seed, 0o01100, false);
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read(REG_A), out.a, "FAIL3 A");
        ck!(c.read(0o377), out.failreg, "FAIL3 FAILREG+2");
        ck!(c.read(REG_L), out.lcell, "FAIL3 L (DXCH pair)");
        ck!(c.read(0o376), 0o04321, "FAIL3 FAILREG+1 (era-view: unchanged)");
        ck!(c.read(0o61), out.itemp1, "FAIL3 ITEMP1");
        ck!(c.read(REG_Q), out.q, "FAIL3 Q");
        assert_eq!(c.gint, out.gint, "FAIL3 gint (RELINT)");
        ck!(steps, out.steps, "FAIL3 steps");
    }
}

// ------------------------------------------------------------- MULTFAIL ----
// Own-root entry: CA L / AD BIT15 / TS FAILREG+2 / TCF MULTEXIT.
#[test]
fn multfail_diff() {
    for l_seed in [0o020000u16, 0o000001, 0o037777] {
        let mut c = win(0o2, 0o5630, &MULTFAIL);
        tails(&mut c);
        let bit15 = c.read(0o4735);
        assert_eq!(bit15, 0o040000, "MULTFAIL pool BIT15 word");
        c.write(0o377, 0o033333); // FAILREG+2 pre-dirty
        c.write(0o61, 0o01100); // ITEMP1
        c.write(REG_L, l_seed);
        c.write(REG_A, 0o012345);
        c.write(REG_Q, 0o055555);
        c.gint = false;
        let out = multfail(bit15, l_seed, 0o01100, false);
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read(REG_A), out.a, "MULTFAIL A");
        ck!(c.read(0o377), out.failreg, "MULTFAIL FAILREG+2");
        ck!(c.read(0o61), out.itemp1, "MULTFAIL ITEMP1");
        ck!(c.read(REG_Q), out.q, "MULTFAIL Q");
        assert_eq!(c.gint, out.gint, "MULTFAIL gint (RELINT)");
        ck!(steps, out.steps, "MULTFAIL steps");
    }
}

// ------------------------------------------------------------- R12LITES ----
// CA ONE(0o4753) / MASK IMODES33(0o1303) / CCS A / TCF ISWRETRN (fixed
// 0o4707, XCH ISW_a/cell4/ISW_a + TC Q). RESTRICTED: MASK-zero arm skips to
// unported TC HLIGHT (ragc CCS plus does NOT skip; only m == 0 skips).
const R12L: [u16; 4] = [0o34753, 0o71303, 0o10000, 0o14707];

#[test]
fn r12lites_diff() {
    for imodes in [0o077777u16, 0o000003] {
        let mut c = win(0o25, 0o3607, &R12L);
        tails(&mut c);
        let one = c.read(0o4753);
        assert_eq!(one, 0o000001, "R12LITES pool ONE word");
        assert_ne!(one & imodes & 0o77777, 0, "restricted arm: nonzero MASK");
        let fb4 = c.read(0o4); // pinned FBANK = 0o25 << 10
        c.write(0o1303, imodes); // IMODES33
        c.write(0o1073, 0o01234); // era-view trap: visible idx keeps seed
        c.write(REG_A, 0o037777);
        c.write(REG_Q, 0o05100); // unused: ragc TC Q parks Z := 0o72
        let out = r12lites(one, imodes, 0o01234, fb4, 0o05100);
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(REG_A), out.a, "R12LITES A");
        ck!(c.read(0o1073), out.iswa, "R12LITES ISW_a (visible view)");
        ck!(c.read(0o4), out.fbank4, "R12LITES cell 4 (XCH2 store)");
        ck!(c.read(REG_Q), out.q, "R12LITES Q");
        ck!(steps, out.steps, "R12LITES steps");
    }
}
