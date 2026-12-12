//! Differential harness for the ten SUBROUTINES-module "small roots":
//! Rust ports (`agc-sw-support`) vs the original Luminary 131 assembly
//! running under the real LUMINARY131 rope on ragc.
//!
//! Method (same idiom as `uptime_differential.rs`, per
//! `docs/SOFTWARE_REWRITE.md`):
//! * Entries were located by instruction-pattern scan of the rope binary
//!   (`python3 scripts/rom_locate.py`). Every test first *asserts* the
//!   concrete ROM words at its entry through the machine, pinning both the
//!   scan and ragc's bank mapping at run time.
//! * No caller word: the harness parks with `update_pc(entry)` + `Q := 0o102`
//!   and self-park words `TC 0o102`/`TC 0o103` at erasable 0o102/0o103 (the
//!   second covers MARKTYPE's INCR Q). ragc's `tc(Q)` jumps to *operand* 0o2
//!   and re-reads C(Q) as the next instruction, so `Z == 0o2` right after
//!   the routine's final `TC Q` is the data-independent stop condition.
//! * Inputs are seeded through the machine; the port is fed the exact live
//!   word values the ROM consumed, then outputs are compared.
//!
//! ragc-quirk coverage notes (per the no-silent-downgrade rule):
//! * ragc's `ts` has "overflow" arms (A & 0o160000 in {0o100000, 0o140000}
//!   clamps A to -2/+1 and skips the next instruction). setncadr/setebank
//!   vector both arms; LASTCHG's matrix stays inside `A_SAFE` because an
//!   overflow there skips the routine's own `TC Q` (the ports document the
//!   arms; LASTCHG does not model the skip).
//! * MARKTYPE's `CCS` -0 (+3) branch is structurally unreachable (masked A
//!   is never negative); the zero/nonzero branch is compared via step count
//!   (ragc's `tc(Q)` quirk overwrites Q with the return PC, see test).
//! All ten routines are ROM-diffed; none needed vectors-only downgrade.

use agc_sw_support::*;
use luminary099_rs::addr::*;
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

const PARK1: u16 = 0o102;
const PARK2: u16 = 0o103;

fn build_cpu() -> AgcCpu<'static> {
    // Same idiom as uptime_differential.rs: leaked spsc queue, no reset()
    // (power-on keeps gint = false => no RUPTs).
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(NoPeriph));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    AgcCpu::new(mm)
}

fn oct(v: usize) -> String {
    if v == 0 {
        return "0o00000".into();
    }
    let mut d = Vec::new();
    let mut x = v;
    while x != 0 {
        d.push((b'0' + (x & 7) as u8) as char);
        x >>= 3;
    }
    let mut s = String::from("0o");
    for c in d.iter().rev() {
        s.push(*c);
    }
    s
}

/// Select the FBANK window row for banks whose entry is addressed through
/// 0o2000-0o3777 (fixed-bank entries pass `None`). Must be called before
/// `pin_rom` so the read-back goes through the same path as the fetch.
fn window(cpu: &mut AgcCpu<'static>, bank: Option<u16>) {
    if let Some(b) = bank {
        cpu.write(0o4, b << 10);
    }
}

fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {}:{}",
            oct(entry as usize + j),
            oct(*w as usize)
        );
    }
}

/// Run `entry`'s routine to its final `TC Q`; returns the CPU and the number
/// of executed steps (the step count exposes skip-vs-no-skip branches such
/// as MARKTYPE's CCS).
fn run_to_return(mut cpu: AgcCpu<'static>, entry: u16) -> (AgcCpu<'static>, u32) {
    cpu.write(PARK1 as usize, 0o00102); // TC 0o102 (self-park)
    cpu.write(PARK2 as usize, 0o00103); // TC 0o103 (INCR Q variant)
    cpu.write(REG_Q, 0o102);
    cpu.update_pc(entry);
    let mut steps = 0;
    while steps < 16 {
        cpu.step();
        steps += 1;
        if cpu.read(0o5) == 0o2 {
            break; // ragc tc(Q): PC (Z cell) := operand 0o2
        }
    }
    assert!(
        steps < 16,
        "routine at {} did not return via TC Q",
        oct(entry as usize)
    );
    (cpu, steps)
}

/// Sign-magnitude matrix (ragc 16-bit A patterns): both zeros, ±1, +max,
/// mask-relevant bit patterns, plus both ragc ts-overflow-arm entries
/// (0o077777 -> `a & 0xC000 == 0x4000`, 0o100001 -> `== 0x8000`). Valid for
/// routines whose *first* instruction is a TS (the ports model the clamp +
/// next-instruction skip); routines whose last TS feeds `TC Q` must stay in
/// `A_SAFE` below, since an overflow there skips the return itself.
const A_EDGES: [u16; 8] = [
    0o000000, // +0
    0o177777, // -0
    0o000001, // +1
    0o177776, // -1
    0o077777, // +32767 (ts-overflow: A clamps to +1, next instr skipped)
    0o100001, // -32766 (ts-overflow: A clamps to -2, next instr skipped)
    0o000377, // exactly LOW8
    0o012345, // mid pattern
];

/// A matrix for routines whose TS result reaching an overflow band would
/// skip `TC Q` and leave the machine in the surrounding code: results stay
/// in the well-behaved bands for these seeds.
const A_SAFE: [u16; 6] = [
    0o000000, // +0
    0o177777, // -0
    0o000001, // +1
    0o177776, // -1
    0o000377, // mid pattern (negates to 0o176700, negative band)
    0o012345, // mid pattern (negates to 0o165432, negative band)
];

// ---------------------------------------------------------------------------
// ZEROICDU: CAF ZERO / TS CDUX / TS CDUY / TS CDUZ / TC Q
// ---------------------------------------------------------------------------

const ZEROICDU_WORDS: [u16; 5] = [0o34755, 0o54032, 0o54033, 0o54034, 0o00002];

#[test]
fn zeroicdu_port_matches_rom() {
    // Pre-seed A with garbage incl. sign-magnitude edges: CAF clobbers it.
    for (n, a_seed) in [0o000000u16, 0o177777, 0o077777].iter().enumerate() {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, ZEROICDU, &ZEROICDU_WORDS);
        for c in CDUX..CDUX + 3 {
            cpu.write(c, 0o12345); // sentinels
        }
        cpu.write(REG_A, *a_seed);
        let zero_cell = cpu.read(ZERO_CELL); // live ROM constant-pool word
        let (mut cpu, _steps) = run_to_return(cpu, ZEROICDU);
        let rom = (
            cpu.read(CDUX),
            cpu.read(CDUX + 1),
            cpu.read(CDUX + 2),
            cpu.read(REG_A),
        );
        let p = zeroicdu(zero_cell);
        assert_eq!(
            rom,
            (p.cdus, p.cdus, p.cdus, p.a),
            "vector #{n} (A seed {a_seed:06o})"
        );
    }
}

// ---------------------------------------------------------------------------
// SETNCADR / SETEBANK: TS NOUNCADR / TS EBANK / MASK LOW8 / AD OCT1400 / ...
// ---------------------------------------------------------------------------

const SETNCADR_WORDS: [u16; 6] = [0o55016, 0o54003, 0o74357, 0o65007, 0o54145, 0o00002];
const SETEBANK_WORDS: [u16; 4] = [0o54003, 0o74357, 0o65007, 0o00002];

#[test]
fn setncadr_port_matches_rom() {
    for (n, a_seed) in A_EDGES.iter().enumerate() {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, SETNCADR, &SETNCADR_WORDS);
        cpu.write(NOUNCADR, 0o12345);
        cpu.write(NOUNADD, 0o54321);
        cpu.write(REG_A, *a_seed);
        let low8 = cpu.read(LOW8_CELL);
        let oct1400 = cpu.read(OCT1400_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, SETNCADR);
        let rom = (
            cpu.read(NOUNCADR),
            cpu.read(EBANK_CELL),
            cpu.read(NOUNADD),
            cpu.read(REG_A),
        );
        let p = setncadr(*a_seed, low8, oct1400);
        assert_eq!(
            rom,
            (p.nouncadr, p.ebank, p.nounadd, p.a),
            "vector #{n} (A seed {a_seed:06o}): nouncadr/ebank/nounadd/A"
        );
    }
}

#[test]
fn setebank_port_matches_rom() {
    for (n, a_seed) in A_EDGES.iter().enumerate() {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, SETEBANK, &SETEBANK_WORDS);
        cpu.write(REG_A, *a_seed);
        let low8 = cpu.read(LOW8_CELL);
        let oct1400 = cpu.read(OCT1400_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, SETEBANK);
        let rom = (cpu.read(EBANK_CELL), cpu.read(REG_A));
        let p = setebank(*a_seed, low8, oct1400);
        assert_eq!(rom, (p.ebank, p.a), "vector #{n} (A seed {a_seed:06o})");
    }
}

// ---------------------------------------------------------------------------
// MAKECADR: CAF LOW10 / MASK BUF2 / AD BUF2+1 / TC Q
// ---------------------------------------------------------------------------

const MAKECADR_WORDS: [u16; 4] = [0o35012, 0o70133, 0o60134, 0o00002];

#[test]
fn makecadr_port_matches_rom() {
    // (C(BUF2), C(BUF2+1)) pairs exercising MASK against -0/+0 and the
    // ones-complement carry path of the final AD.
    let pairs = [
        (0o00000u16, 0o00000u16),
        (0o77777, 0o77777),
        (0o77777, 0o77776),
        (0o00000, 0o77777),
        (0o02042, 0o35000),
        (0o75757, 0o00001),
    ];
    for (n, (b2, b21)) in pairs.iter().enumerate() {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, MAKECADR, &MAKECADR_WORDS);
        cpu.write(BUF2, *b2);
        cpu.write(BUF2_1, *b21);
        cpu.write(REG_A, 0o123456); // clobbered by CAF
        let low10 = cpu.read(LOW10_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, MAKECADR);
        let rom = cpu.read(REG_A);
        let p = makecadr(low10, *b2, *b21);
        assert_eq!(rom, p.a, "vector #{n} (BUF2 {b2:05o}, BUF2+1 {b21:05o})");
    }
}

// ---------------------------------------------------------------------------
// NOULLAGE / ONULLAGE (FBANK window 0o36)
// ---------------------------------------------------------------------------

const NOULLAGE_WORDS: [u16; 4] = [0o44746, 0o70111, 0o54111, 0o00002];
const ONULLAGE_WORDS: [u16; 4] = [0o40111, 0o74746, 0o26111, 0o00002];

#[test]
fn noullage_port_matches_rom() {
    // DAPBOOLS incl. bit6 set/clear, -0 (all bits set), +0, -max-minus-bit.
    for (n, d) in [0o00000u16, 0o77777, 0o00040, 0o77737, 0o00001, 0o40040]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, Some(NOULLAGE_BANK));
        pin_rom(&mut cpu, NOULLAGE, &NOULLAGE_WORDS);
        cpu.write(DAPBOOLS, *d);
        let ullager = cpu.read(ULLAGER_CELL); // pool BIT6 word
        let (mut cpu, _steps) = run_to_return(cpu, NOULLAGE);
        let rom = (cpu.read(DAPBOOLS), cpu.read(REG_A));
        let p = noullage(ullager, *d);
        assert_eq!(rom, (p.dapbools, p.a), "vector #{n} (DAPBOOLS {d:05o})");
    }
}

#[test]
fn onullage_port_matches_rom() {
    for (n, d) in [0o00000u16, 0o77777, 0o00040, 0o77737, 0o00001]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, Some(NOULLAGE_BANK));
        pin_rom(&mut cpu, ONULLAGE, &ONULLAGE_WORDS);
        cpu.write(DAPBOOLS, *d);
        let ullager = cpu.read(ULLAGER_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, ONULLAGE);
        let rom = (cpu.read(DAPBOOLS), cpu.read(REG_A));
        let p = onullage(*d, ullager);
        assert_eq!(rom, (p.dapbools, p.a), "vector #{n} (DAPBOOLS {d:05o})");
    }
}

// ---------------------------------------------------------------------------
// LASTCHG (FBANK window 0o17): CS A / AD NEG0 / TS T6FURTHA / TC Q
// ---------------------------------------------------------------------------

const LASTCHG_WORDS: [u16; 4] = [0o40000, 0o64754, 0o55470, 0o00002];

#[test]
fn lastchg_port_matches_rom() {
    for (n, a_seed) in A_SAFE.iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, Some(LASTCHG_BANK));
        pin_rom(&mut cpu, LASTCHG, &LASTCHG_WORDS);
        cpu.write(T6FURTHA, 0o12345);
        cpu.write(REG_A, *a_seed);
        let neg0 = cpu.read(NEG0_CELL); // pool -0 word
        let (mut cpu, _steps) = run_to_return(cpu, LASTCHG);
        let rom = (cpu.read(T6FURTHA), cpu.read(REG_A));
        let p = lastchg(*a_seed, neg0);
        assert_eq!(rom, (p.t6furtha, p.a), "vector #{n} (A seed {a_seed:06o})");
    }
}

// ---------------------------------------------------------------------------
// ZAPTJ (FBANK window 0o21): CA ZERO / INDEX AXISCTR / TS TJU / TC Q
// ---------------------------------------------------------------------------

const ZAPTJ_WORDS: [u16; 4] = [0o34755, 0o51505, 0o55525, 0o00002];

#[test]
fn zaptj_port_matches_rom() {
    // AXISCTR selects TJU+0/1/2; the store cell is (55525 & 0o1777) + idx.
    for (n, idx) in [0o00000u16, 0o00001, 0o00002].iter().enumerate() {
        let mut cpu = build_cpu();
        window(&mut cpu, Some(ZAPTJ_BANK));
        pin_rom(&mut cpu, ZAPTJ, &ZAPTJ_WORDS);
        for c in 0..3 {
            cpu.write(TJU_BASE + c, 0o12345);
        }
        cpu.write(AXISCTR, *idx);
        let zero_cell = cpu.read(ZERO_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, ZAPTJ);
        let p = zaptj(zero_cell, *idx);
        let rom_cells: [u16; 3] = [
            cpu.read(TJU_BASE),
            cpu.read(TJU_BASE + 1),
            cpu.read(TJU_BASE + 2),
        ];
        for (i, w) in rom_cells.iter().enumerate() {
            let expect = if i as u16 == *idx { p.stored } else { 0o12345 };
            assert_eq!(*w, expect, "vector #{n}: TJU+{i}");
        }
        assert_eq!(p.store_cell, TJU_BASE as u16 + *idx, "vector #{n}");
        assert_eq!(cpu.read(REG_A), p.a, "vector #{n}: A");
    }
}

// ---------------------------------------------------------------------------
// KILMONON: CAF BIT15 / TS MONSAVE1 / TC Q
// ---------------------------------------------------------------------------

const KILMONON_WORDS: [u16; 3] = [0o34735, 0o55020, 0o00002];

#[test]
fn kilmonon_port_matches_rom() {
    for (n, pre) in [0o00000u16, 0o77777, 0o00001].iter().enumerate() {
        let mut cpu = build_cpu();
        pin_rom(&mut cpu, KILMONON, &KILMONON_WORDS);
        cpu.write(MONSAVE1, *pre);
        let bit15 = cpu.read(BIT15_CELL);
        let (mut cpu, _steps) = run_to_return(cpu, KILMONON);
        let rom = (cpu.read(MONSAVE1), cpu.read(REG_A));
        let p = kilmonon(bit15);
        assert_eq!(
            rom,
            (p.monsave1, p.a),
            "vector #{n} (MONSAVE1 seed {pre:05o})"
        );
    }
}

// ---------------------------------------------------------------------------
// MARKTYPE (FBANK window 0o7): CS FLAGWRD8 / MASK BIT8 / CCS A / INCR Q / TC Q
// ---------------------------------------------------------------------------

const MARKTYPE_WORDS: [u16; 5] = [0o40104, 0o74744, 0o10000, 0o24002, 0o00002];

#[test]
fn marktype_port_matches_rom() {
    // FLAGWRD8 seeds: BIT8 clear (+0 / -0 masked-to-zero paths) and BIT8
    // set. Positive CCS executes ragc's `A := A - 1` pinch, then INCR Q.
    for (n, f8) in [0o00000u16, 0o77777, 0o00200, 0o77577, 0o40200]
        .iter()
        .enumerate()
    {
        let mut cpu = build_cpu();
        window(&mut cpu, Some(MARKTYPE_BANK));
        pin_rom(&mut cpu, MARKTYPE, &MARKTYPE_WORDS);
        cpu.write(FLAGWRD8, *f8);
        let bit8 = cpu.read(BIT8_CELL); // pool BIT8 word (0o200)
        let (mut cpu, steps) = run_to_return(cpu, MARKTYPE);
        let p = marktype(*f8, bit8, 0o102);
        // The CCS branch is observable through the step count: skip of
        // INCR Q = 4 steps, INCR Q executed = 5.
        let expect_steps = if p.q == 0o102 { 4 } else { 5 };
        assert_eq!(steps, expect_steps, "vector #{n} (FLAGWRD8 {f8:05o})");
        assert_eq!(cpu.read(REG_A), p.a, "vector #{n} (FLAGWRD8 {f8:05o})");
        // sw-111 re-pin: stock `TC Q` targets cell 2 == RegQ and parks
        // nothing (agc_engine.c:2628), so the INCR Q on the long leg is
        // visible: Q = seed 0o102 (skip leg) or 0o103 (INCR leg).
        assert_eq!(cpu.read(REG_Q), if p.q == 0o102 { 0o102 } else { 0o103 },
                   "vector #{n}: Q seed / seed+INCR");
    }
}
