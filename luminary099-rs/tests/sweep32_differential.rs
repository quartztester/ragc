//! sw-30 REAL-LOGIC differential tests: eight self-contained size-4..8
//! arithmetic/logic roots resolved by SYMTAB anchoring
//! (`scripts/rom_locate.py --symtab`, SELFCHECK-OK against the .agc opcode
//! classes), the jump/glue tier left behind:
//! * `COMZERO` @b7:0o3120 `CAF ZERO / INDEX CDUIND / XCH COMMAND / TC NEXTCDU`
//! * `COMNEG`  @b7:0o3110 `AD -COMMAX / EXTEND / BZMF COMZERO / COM / INDEX /
//!   TS COMMAND / CA -COMMAX- / TC NEXTCDU` (BZMF arm lands on COMZERO,
//!   ported in this same batch)
//! * `LATVNEG` @b21:0o2765 and `NEGVMAXY` @b21:0o2717 (INDEX ITEMP5 folds,
//!   EXT BZMF arm, straight-line fixed-point math; landings LVMINLM /
//!   ZEROLSTY(+3) label cells)
//! * `SETNEGU` @b21:0o3362 (COM + armable-but-unobservable TS clamp,
//!   landings POSALPH / POSALPH+2)
//! * `ZEROHIGH` @b21:0o3453 (XCH exchange chain, landing GOODARG+1)
//! * `+EL`     @b11:0o2376 (ragc `ads`: 11-bit read-then-store sum, landing
//!   RESETRPT)
//! * `NEGFNCT1` @b21:0o3231 (CCS-cell scanner: TS stores a constant so the
//!   negative arm always wins; lands on `TCF NEGFNCT2`'s operand)
//! ragc quirks mirrored, never patched: CS complements INTO A (COM = CS 0);
//! XCH/TS/CCS/ADS address via the 11-bit kaddr_ram (RUPTREG3 word 0o56072
//! lands on cell 0o72, COMMAND/ELINCR1/DEL keep bit11); CA/CS/AD use the
//! 12-bit data field; pool cells 0o4753/0o4755/0o4757 read LIVE from fixed
//! bank 2; windowed-ROM operand cells (0o3736/0o3737 in b7, 0o2403 in b11,
//! 0o2005 in b21) feed the ports verbatim; `tc` parks own+1 into Q, TCF
//! and EXT BZMF never park; TCF/TCF-style Z lands the raw operand field.
//! Dead-by-construction states documented in lib.rs (CS-fed TS clamp,
//! NEGFNCT1 CCS arms, NEGVMAXY A seed) carry no vectors.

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

/// ragc 15-bit ones-complement add (INDEX fold target computation).
fn s15_idx(word: u16, idx: u16) -> u16 {
    let mut r = word as u32 + idx as u32;
    if r & 0o100000 != 0 {
        r += 1;
    }
    (r & 0o77777) as u16
}

/// FBANK window for a binsource bank, entry pinned, Q/A seeded, PC set.
fn win(bank: u16, entry: u16, words: &[u16], a0: u16) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    pin_rom(&mut c, entry, words);
    c.write(REG_A, a0);
    c.write(REG_Q, 0o05671);
    c.update_pc(entry);
    c
}

// ---------------------------------------------------------------- COMZERO

/// `COMZERO` @b7:0o3120. XCH folds `(0o57471 + C(0o1474)) & 0o1777`
/// (cells 0o1471+idx seeded distinct); CAF pool ZERO reads live.
#[test]
fn comzero_diff() {
    for idx in 0..=2u16 {
        for cmdpat in [0o12345u16, 0o77777, 0, 0o40000] {
            let mut c = win(0o7, 0o3120, &[0o034755, 0o051474, 0o057471, 0o03051], 0xFFFF);
            let zero_pool = c.read(0o4755); // pool ZERO, live fixed bank 2
            c.write(0o1474, idx); // CDUIND
            let cell = (0o1471 + idx) & 0o1777; // folded XCH cell
            c.write(cell as usize, cmdpat);
            c.write(0o1476, 0o11); // neighbour untouched
            for _ in 0..4 {
                c.step();
            }
            let (stored, a, z, park) = comzero(zero_pool, cmdpat);
            assert_eq!(
                c.read(cell as usize),
                stored,
                "COMMAND {:06o}/0x{:04X} (idx {})",
                cell,
                cell,
                idx
            );
            assert_eq!(c.read(REG_A), a, "A from cell {:06o}/0x{:04X}", cell, cell);
            assert_eq!(c.read(REG_Z), z, "Z after TC NEXTCDU");
            assert_eq!(c.read(REG_Q), park, "TC parks own+1");
            assert_eq!(c.read(0o1476), 0o11, "neighbour cell untouched");
        }
    }
}

// ----------------------------------------------------------------- COMNEG

/// `COMNEG` @b7:0o3110. AD reads the windowed ROM 0o3736 live; the BZMF
/// arm (seeds 0 and 0xFFFF land the AD result outside 0<A<0o100000) parks
/// nothing and stops on COMZERO @0o3120; the fall path stores wr15(~A)
/// into the folded COMMAND cell, reloads A from the live 0o3737 word and
/// parks own+1 on TC.
#[test]
fn comneg_diff() {
    for a_seed in [0u16, 0xFFFF, 0x1000, 0x1240, 0x4000] {
        for idx in 0..=2u16 {
            let mut c = win(0o7, 0o3110, &[0o063736, 0o000006, 0o063120, 0o040000, 0o051474, 0o055471, 0o033737, 0o03051], a_seed);
            let negcommax = c.read(0o3736); // windowed ROM -COMMAX, live
            let commax_u = c.read(0o3737); // windowed ROM -COMMAX-, live
            c.write(0o1474, idx); // CDUIND
            let cell = (0o1471 + idx) & 0o1777;
            let cmdpat = 0o33333u16 + idx;
            c.write(cell as usize, cmdpat);
            let out = comneg(a_seed, negcommax, cmdpat, commax_u);
            for _ in 0..out.steps {
                c.step();
            }
            assert_eq!(
                c.read(REG_A),
                out.a,
                "A (seed {:06o}/0x{:04X} idx {})",
                a_seed,
                a_seed,
                idx
            );
            match out.command {
                Some(v) => assert_eq!(
                    c.read(cell as usize),
                    v,
                    "COMMAND store {:06o}/0x{:04X} (idx {})",
                    cell,
                    cell,
                    idx
                ),
                None => assert_eq!(
                    c.read(cell as usize),
                    cmdpat,
                    "BZMF arm left COMMAND {:06o}/0x{:04X} (idx {})",
                    cell,
                    cell,
                    idx
                ),
            }
            assert_eq!(c.read(REG_Z), out.z, "Z landing (seed {:06o})", a_seed);
            match out.park {
                Some(p) => assert_eq!(c.read(REG_Q), p, "TC park"),
                None => assert_eq!(c.read(REG_Q), 0o05671, "BZMF arm no park"),
            }
        }
    }
}

// ---------------------------------------------------------------- LATVNEG

/// `LATVNEG` @b21:0o2765. EXT BZMF arms: LATVEL seeds 0 and 0o77777 (se
/// -> 0xFFFF) take the LVMINLM arm; 0o1234 falls through to the CS word.
#[test]
fn latvneg_diff() {
    for idx in 0..=2u16 {
        for (lv, lm) in [
            (0u16, 0o77777u16),
            (0o77777, 0),
            (0o1234, 0o56701),
            (0o4000, 0o4000),
        ] {
            let mut c = win(0o21, 0o2765, &[0o050065, 0o031700, 0o000006, 0o063017, 0o050065, 0o041676, 0o013023], 0o74747);
            c.write(0o65, idx); // ITEMP5
            let ca_cell_k = s15_idx(0o031700, idx) & 0o7777;
            let cs_cell_k = s15_idx(0o041676, idx) & 0o7777;
            c.write(ca_cell_k as usize, lv);
            c.write(cs_cell_k as usize, lm);
            let (a, z, steps) = latvneg(idx, lv, lm);
            for _ in 0..steps {
                c.step();
            }
            assert_eq!(
                c.read(REG_A),
                a,
                "A (idx {} LATVEL {:06o}/0x{:04X})",
                idx,
                lv,
                lv
            );
            assert_eq!(c.read(REG_Z), z, "Z landing (idx {} LATVEL {:06o})", idx, lv);
            assert_eq!(c.read(REG_Q), 0o05671, "TCF/BZMF never park");
        }
    }
}

// --------------------------------------------------------------- NEGVMAXY

/// `NEGVMAXY` @b21:0o2717. Straight-line math: AD adds the live windowed
/// ROM word at fixed cell 0o2005 (unindexed); XCH lands on cell (0o72+idx) through the
/// 11-bit kaddr_ram mask; the pool CS overwrites A. A seed is dead input.
#[test]
fn negvmaxy_diff() {
    for a_seed in [0u16, 0xFFFF, 0o12345] {
        for idx in 0..=2u16 {
            let mut c = win(0o21, 0o2717, &[0o050065, 0o031676, 0o062005, 0o040000, 0o050065, 0o056072, 0o044753, 0o013026], a_seed);
            let three_pool = c.read(0o4753); // live
            c.write(0o65, idx); // ITEMP5
            let ca_k = s15_idx(0o031676, idx) & 0o7777;
            let xch_k = s15_idx(0o056072, idx) & 0o1777; // 11-bit port
            let latvmetr = 0o56701u16 ^ idx;
            let rupt = 0o23456u16 ^ (idx * 3);
            c.write(ca_k as usize, latvmetr);
            // AD MAXVBITS has NO preceding INDEX: fixed windowed ROM cell
            // 0o2005 (probe-proven: only the CA/XCH words fold ITEMP5).
            let maxvbits = c.read(0o2005);
            pin_rom(&mut c, 0o2005, &[maxvbits]);
            c.write(xch_k as usize, rupt);
            let (a, stored, z) = negvmaxy(a_seed, latvmetr, maxvbits, rupt, three_pool);
            for _ in 0..8 {
                c.step();
            }
            assert_eq!(c.read(xch_k as usize), stored, "RUPTREG3 {:06o}/0x{:04X}", xch_k, xch_k);
            assert_eq!(c.read(REG_A), a, "A after CS THREE (seed {:06o} idx {})", a_seed, idx);
            assert_eq!(c.read(REG_Z), z, "Z after TCF ZEROLSTY+3");
            assert_eq!(c.read(REG_Q), 0o05671, "no park");
        }
    }
}

// ---------------------------------------------------------------- SETNEGU

/// `SETNEGU` @b21:0o3362. BZMF arms (A seeds 0, 0xFFFF, 0o40000) land on
/// POSALPH @0o3370 without touching ITEMP2; fall-through seeds 0o1234
/// (no clamp), 0o4123 (COM result 0xBEDC in the TS 0x8000 clamp band —
/// store and final A identical either way, see lib.rs) and 0o77777
/// (0x7FEF, fall) all store wr15(~A) into ITEMP2 @0o62.
#[test]
fn setnegu_diff() {
    for a_seed in [0u16, 0xFFFF, 0o40000, 0x1234, 0x4123, 0o77777] {
        let mut c = win(0o21, 0o3362, &[0o000006, 0o063370, 0o040000, 0o054062, 0o044753, 0o013372], a_seed);
        let three_pool = c.read(0o4753);
        c.write(0o62, 0o44444);
        let (a, store, z, steps) = setnegu(a_seed, three_pool);
        for _ in 0..steps {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A (seed {:06o}/0x{:04X})", a_seed, a_seed);
        match store {
            Some(v) => assert_eq!(c.read(0o62), v, "ITEMP2 store (seed {:06o})", a_seed),
            None => assert_eq!(c.read(0o62), 0o44444, "BZMF arm leaves ITEMP2"),
        }
        assert_eq!(c.read(REG_Z), z, "Z landing (seed {:06o})", a_seed);
        assert_eq!(c.read(REG_Q), 0o05671, "no park");
    }
}

// --------------------------------------------------------------- ZEROHIGH

/// `ZEROHIGH` @b21:0o3453. Exchange chain FUNCTION(0o1750)/FUNCTION+1
/// with A, then pool CA SEVEN (cell 0o4757 live).
#[test]
fn zerohigh_diff() {
    for (a0, f0, f1) in [
        (0u16, 0u16, 0u16),
        (0xFFFF, 0o77777, 0),
        (0o12345, 0o77777, 0o77777),
        (0o77777, 0o40001, 0o23456),
    ] {
        let mut c = win(0o21, 0o3453, &[0o057750, 0o057751, 0o034757, 0o013460], a0);
        let seven_pool = c.read(0o4757);
        c.write(0o1750, f0);
        c.write(0o1751, f1);
        let (s0, s1, a, z) = zerohigh(a0, f0, f1, seven_pool);
        for _ in 0..4 {
            c.step();
        }
        assert_eq!(c.read(0o1750), s0, "FUNCTION after XCH chain (A0 {:06o})", a0);
        assert_eq!(c.read(0o1751), s1, "FUNCTION+1 (f0 {:06o})", f0);
        assert_eq!(c.read(REG_A), a, "A after CA SEVEN pool live {:06o}", seven_pool);
        assert_eq!(c.read(REG_Z), z, "Z after TCF GOODARG+1");
    }
}

// -------------------------------------------------------------------- +EL

/// `+EL` @b11:0o2376. ragc `ads`: A := A + se(C(0o1446)) ones-complement,
/// the SUM stores back through wr15; link untouched.
#[test]
fn plus_el_diff() {
    for el in [0u16, 0o77777, 0o12345, 0o40000] {
        let mut c = win(0o11, 0o2376, &[0o032403, 0o027446, 0o012342], 0xFFFF);
        let azeach = c.read(0o2403); // in-window ROM constant, live
        pin_rom(&mut c, 0o2403, &[azeach]);
        c.write(0o1446, el);
        let a_link_before = c.read(1);
        let (a, stored, z) = plus_el(azeach, el);
        for _ in 0..3 {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A after ADS (ELINCR1 {:06o}/0x{:04X})", el, el);
        assert_eq!(c.read(0o1446), stored, "ELINCR1 stores the sum");
        assert_eq!(c.read(REG_Z), z, "Z after TCF RESETRPT");
        assert_eq!(c.read(1), a_link_before, "ragc ads leaves L untouched");
    }
}

// --------------------------------------------------------------- NEGFNCT1

/// `NEGFNCT1` @b21:0o3231. The TS stores wr15(~se(C(0o4753))) = 0o77776
/// for EVERY seed, so CCS always takes the negative arm: A := 0, PC :=
/// own+3, the `TCF NEGFNCT2` word runs, Z := 0o3243. The pre-run DEL seed
/// is dead (overwritten before the CCS read) — skewed on purpose.
#[test]
fn negfnct1_diff() {
    for del_seed in [0u16, 0o77777, 0o33333] {
        let mut c = win(0o21, 0o3231, &[0o044753, 0o055744, 0o011744, 0o013246, 0o013237, 0o013243], 0o12121);
        let three_pool = c.read(0o4753);
        c.write(0o1744, del_seed); // DEL: dead input, overwritten by TS
        let (a, del, z) = negfnct1(three_pool);
        for _ in 0..4 {
            c.step();
        }
        assert_eq!(c.read(REG_A), a, "A after CCS negative arm (DEL seed {:06o})", del_seed);
        assert_eq!(c.read(0o1744), del, "DEL stores the TS constant");
        assert_eq!(z, 0o03243);
        assert_eq!(c.read(REG_Z), z, "Z after TCF NEGFNCT2");
    }
}
