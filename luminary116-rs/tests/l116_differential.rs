//! sw-124 (batch 97) Luminary116 differential harness: L116-unique roots
//! ported to `agc-sw-support` vs the LUMINARY116 rope under ragc.
//!
//! Entries come from the yaYUL symtab rebuilt from the pinned Luminary116
//! PAL (assembled MAIN.agc.bin byte-identical to
//! `ragc-ropes/res/LUMINARY116.ROM`, sha 97e38893..., binsource bank order
//! 2,3,0,1). Every window is pinned and SELFCHECKed against the ROM inside
//! `win()`. All four roots land on fixed-bank >= 0o4000 terminal-TC parks
//! (PC stop predicate; plain TC also parks Q := TC-word cell + 1). L116
//! RESUME/TASKOVER cells (0o5270/0o5261) are NOT the C055 cells and are
//! not used by any root here.
use agc_sw_support::{flashh, one_star, spt27, trglp};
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
        ragc_ropes::LUMINARY116_ROPE,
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

/// Step until Z lands on the fixed-bank landing cell (`want_pc` >= 0o4000
/// cannot false-match the FBANK window sweep). Returns engine steps taken;
/// panics past the watchdog so an infinite root can never hang the suite.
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

// ------------------------------------------------------------- TR*GL**P ----
// MASK SIX / TS TEM3 / INDEX TEM3 / CA CDUSPOT(idx) / DXCH MPAC pair /
// DXCH VBUF+4 pair / TC USPRCADR. b0o23 @ 0o3562 (7 words, no separate
// EXTEND word). Restricted: CDUSPOT fold cells pre-dirtied distinct.
const TRGL: [u16; 7] = [
    0o76245, 0o54143, 0o50143, 0o30765, 0o52155, 0o52127, 0o04713,
];

#[test]
fn trglp_diff() {
    for a_seed in [0o012345u16, 0o000002, 0o037777] {
        let mut c = win(0o23, 0o3562, &TRGL);
        let six = c.read(0o6245); // MASK kaddr = fixed pool SIX
        assert_eq!(six, 0o000006, "TRGL pool SIX word");
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o055555);
        c.write(0o143, 0o077777); // TEM3 pre-dirty
        for (i, cell) in (0o765u16..=0o771).enumerate() {
            c.write(cell as usize, 0o0100 + i as u16); // CDUSPOT fold cells
        }
        for (i, cell) in [0o154usize, 0o155, 0o126, 0o127].iter().enumerate() {
            c.write(*cell, 0o0200 + i as u16); // MPAC / VBUF+4 pairs
        }
        let idx = (a_seed & six) as u16;
        assert!(idx <= 6, "TRGL fold bound");
        let cdusp = c.read(0o765 + idx as usize);
        let out = trglp(
            six,
            cdusp,
            c.read(0o154),
            c.read(0o155),
            c.read(0o126),
            c.read(0o127),
            c.read(REG_A),
            c.read(REG_L),
            c.read(REG_Q),
        );
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read(0o143), out.tem3, "TRGL TEM3");
        ck!(c.read(0o154), out.p1lo, "TRGL MPAC lo");
        ck!(c.read(0o155), out.p1hi, "TRGL MPAC hi");
        ck!(c.read(0o126), out.p2lo, "TRGL VBUF+4 lo");
        ck!(c.read(0o127), out.p2hi, "TRGL VBUF+4 hi");
        ck!(c.read(REG_A), out.a, "TRGL A");
        ck!(c.read(REG_L), out.l, "TRGL L");
        ck!(c.read(REG_Q), out.q, "TRGL Q");
        ck!(steps, out.steps, "TRGL steps");
    }
}

// --------------------------------------------------------------- FLASHH? ----
// MASK FLGWRD11 / EXTEND BZF FLASHV? / CA HLITE / TS L / TC FLIP.
// b0o21 @ 0o2022. RESTRICTED ARM: MASK-nonzero (BZF arm leaves to unported
// FLASHV? — zero-result seeds documented cull arm).
const FLASHH: [u16; 6] = [0o70107, 0o6, 0o12030, 0o34747, 0o54001, 0o4606];

#[test]
fn flashh_diff() {
    for (flg, a_seed) in [(0o077777u16, 0o012345u16), (0o000003, 0o000003)] {
        let mut c = win(0o21, 0o2022, &FLASHH);
        c.write(REG_A, a_seed);
        c.write(REG_L, 0o024670);
        c.write(REG_Q, 0o055555);
        c.write(0o107, flg); // FLGWRD11
        let hlite = c.read(0o4747);
        assert_eq!(hlite, 0o000020, "FLASHH? pool HLITE word");
        let out = flashh(flg, hlite, a_seed, c.read(REG_L), c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 32);
        ck!(c.read(REG_A), out.a, "FLASHH? A");
        ck!(c.read(REG_L), out.l, "FLASHH? L (TS L)");
        ck!(c.read(REG_Q), out.q, "FLASHH? Q");
        ck!(steps, out.steps, "FLASHH? steps");
    }
}

// ---------------------------------------------------------------- 1STAR ----
// CAF BIT1 / TS STARIND / TC PHASCHNG. b0o15 @ 0o3032.
const ONE_STAR: [u16; 3] = [0o34753, 0o55757, 0o5353];

#[test]
fn one_star_diff() {
    let mut c = win(0o15, 0o3032, &ONE_STAR);
    c.write(REG_A, 0o037777);
    c.write(REG_Q, 0o055555);
    c.write(0o1757, 0o077777); // STARIND pre-dirty
    let bit1 = c.read(0o4753);
    assert_eq!(bit1, 0o000001, "1STAR pool BIT1 word");
    let out = one_star(bit1, c.read(0o1757), c.read(REG_A));
    let steps = run_to_pc(&mut c, out.pc, 16);
    ck!(c.read(REG_A), out.a, "1STAR A");
    ck!(c.read(0o1757), out.starind, "1STAR STARIND");
    ck!(c.read(REG_Q), out.q, "1STAR Q");
    ck!(steps, out.steps, "1STAR steps");
}

// --------------------------------------------------------------- 2.7SPT ----
// AD OCT40072 (window operand @ visible 0o2371) / TC PHSCHNGA.
// b0o4 @ 0o2130.
const SPT27: [u16; 2] = [0o62371, 0o5357];

#[test]
fn spt27_diff() {
    for a_seed in [0o037777u16, 0o000001, 0o020000] {
        let mut c = win(0o4, 0o2130, &SPT27);
        c.write(REG_A, a_seed);
        c.write(REG_Q, 0o055555);
        let oct40072 = c.read(0o2371);
        assert_eq!(oct40072, 0o040072, "2.7SPT window operand");
        let out = spt27(oct40072, a_seed, c.read(REG_Q));
        let steps = run_to_pc(&mut c, out.pc, 16);
        ck!(c.read(REG_A), out.a, "2.7SPT A");
        ck!(c.read(REG_Q), out.q, "2.7SPT Q");
        ck!(steps, out.steps, "2.7SPT steps");
    }
}
