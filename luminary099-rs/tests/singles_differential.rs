//! ROM-differential tests for the Luminary 131 SINGLE_PRECISION_SUBROUTINES
//! chain (`SPCOS -> SPSIN -> SPT -> [tail leg] -> POLLEY -> ARG90`), ported
//! in `agc-sw-support`.
//!
//! Entry points were located with a word-signature scan of the ragc
//! LUMINARY131 rope (fixed bank 2; regenerate with `scripts/rom_locate.py`):
//! SPCOS @0o5032, SPSIN @0o5033, SPT @0o5036, tail leg @0o5041, POLLEY
//! @0o5051, ARG90 @0o5067; TEMK = 0o1075, SQ = 0o1076; pool HALF @0o4736,
//! LIMITS @0o4734, C5/2 @0o5005, C3/2 @0o7742, C1/2 @0o7722.
//!
//! ragc `tc(Q)` parks the machine at cell 0o2 instead of resuming the
//! caller, so every row drives the ROM to its first `TC Q` (Z := 2) and
//! compares A, L, C(TEMK), C(SQ), the executed-instruction count, and the Q
//! cell (POLLEY park = 0o5067; ARG90 park = 0o5072).
//!
//! Ported legs (all ROM-diffed here): the clean path, the head `TS TEMK`
//! overflow skip (`CS TEMK` leg), the `TS`@SPT overflow skip into the tail
//! leg (including the tail's `INDEX TEMK` re-decode into CS/AD/MASK — a ragc
//! quirk where the instruction word is re-decoded after adding the index),
//! and the final-`TS` overflow into the ARG90 park leg.
//!
//! Documented ceilings (mirrored, not modeled; matrix stays clear except
//! the flagged ceiling rows):
//! - ragc re-decodes `AD LIMITS` by `s15_add(0o64734, idx)` before the
//!   opcode dispatch — some indices shift it out of the CS/AD/MASK nibbles
//!   into CA/INDEX/jump/octal space (`SptOut::unmodeled`).
//! - ragc-core candidate issue: real AGC `TS` has no overflow skip at all;
//!   these clamp+skip arms (and the INDEX re-decode) are ragc semantics the
//!   ROM tests here follow verbatim.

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

fn build_cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(NoPeriph));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    AgcCpu::new(mm)
}

/// Snapshot every cell the ports may consult (15-bit words; live RAM seed
/// values included) as a pure lookup.
fn snap_cell(cpu: &mut AgcCpu<'static>) -> impl Fn(usize) -> u16 {
    let rom: Vec<u16> = (0o2000..0o10000).map(|k| cpu.read(k)).collect();
    let ram: Vec<u16> = (0..0o2000).map(|k| cpu.read(k)).collect();
    move |k| {
        if k < 0o2000 {
            ram[k]
        } else {
            rom[k - 0o2000]
        }
    }
}

fn run_to_park(mut cpu: AgcCpu<'static>, entry: u16) -> (AgcCpu<'static>, u32) {
    cpu.write(0o102, 0o00102);
    cpu.write(0o103, 0o00103);
    cpu.write(REG_Q, 0o102);
    cpu.update_pc(entry);
    let mut steps = 0u32;
    while steps < 96 {
        cpu.step();
        steps += 1;
        if cpu.read(REG_Z) == 0o2 {
            break;
        }
    }
    (cpu, steps)
}

fn seed(mut cpu: AgcCpu<'static>, a: u16, l: u16) -> AgcCpu<'static> {
    cpu.write(REG_A, a);
    cpu.write(REG_L, l);
    cpu.write(TEMK, 0o12345);
    cpu.write(SQ_CELL, 0o54321);
    cpu
}

macro_rules! assert_parked {
    ($cpu:expr, $steps:expr, $p:expr, $tag:expr) => {{
        let cpu = &mut $cpu;
        let p = &$p;
        assert!(!p.unmodeled, "{}: port flagged unmodeled leg", $tag);
        assert_eq!(cpu.read(REG_A), p.a, "{}: A", $tag);
        assert_eq!(cpu.read(REG_L), p.l, "{}: L", $tag);
        assert_eq!(cpu.read(TEMK), p.temk, "{}: TEMK", $tag);
        assert_eq!(cpu.read(SQ_CELL), p.sq, "{}: SQ", $tag);
        assert_eq!($steps as u8, p.steps, "{}: steps", $tag);
        assert_eq!(cpu.read(REG_Q), p.park, "{}: Q (park site)", $tag);
    }};
}

#[test]
fn spsin_port_matches_rom() {
    // ±0 (ones-complement +0/−0), ±1, ±2, mid-scale, head-ts-overflow arms
    // (0o44000 -> +clamp, 0o120443 -> −clamp), head skip + body skip
    // cascade (0o75757), body skip (0o100000), final-ts ARG90 park (0o157776).
    for a in [
        0o000000u16, 0o177777, 0o000001, 0o177776, 0o000002, 0o177775, 0o012345, 0o075757,
        0o044000, 0o055777, 0o120443, 0o000003, 0o177774, 0o100000, 0o157776, 0o140000,
    ] {
        let mut cpu = seed(build_cpu(), a, 0);
        let cell = snap_cell(&mut cpu);
        let port = luminary099_rs::spsin(a, &cell);
        let (mut cpu, steps) = run_to_park(cpu, SPSIN);
        assert_parked!(cpu, steps, port, format!("SPSIN a={a:06o}"));
    }
}

#[test]
fn spcos_port_matches_rom() {
    // AD HALF shifts every seed one band over; includes double-skip legs
    // (0o000000: body skip + tail TS skip -> ARG90 park at step 15 with SQ
    // untouched) and the final-ts ARG90 legs (0o000001, 22/28 steps).
    for a in [
        0o000000u16, 0o177777, 0o177776, 0o177775, 0o177774, 0o177773, 0o012345, 0o055777,
        0o123456, 0o000001, 0o024652, 0o157776,
    ] {
        let mut cpu = seed(build_cpu(), a, 0);
        let cell = snap_cell(&mut cpu);
        let port = luminary099_rs::spcos(a, &cell);
        let (mut cpu, steps) = run_to_park(cpu, SPCOS);
        assert_parked!(cpu, steps, port, format!("SPCOS a={a:06o}"));
    }
}

#[test]
fn spt_port_matches_rom() {
    for a in [
        0o000000u16, 0o177777, 0o000001, 0o177776, 0o000002, 0o012345, 0o100000, 0o157776,
        0o075757,
    ] {
        let mut cpu = seed(build_cpu(), a, 0);
        let cell = snap_cell(&mut cpu);
        let port = luminary099_rs::spt(a, &cell);
        let (mut cpu, steps) = run_to_park(cpu, SPT);
        assert_parked!(cpu, steps, port, format!("SPT a={a:06o}"));
    }
}

#[test]
fn polley_port_matches_rom() {
    // Direct-entry matrix: ±u edges (u = C(TEMK)), zero-product arms of
    // ragc's mp, ones-complement sign combinations.
    for (a, t) in [
        (0o000000u16, 0o020000u16),
        (0, 0),
        (0o177777, 0),
        (0o177777, 0o12345),
        (0o012345, 0o77777),
        (0o177776, 0o00001),
        (0, 0o77777),
        (0o177776, 0o77777),
        (0, 0o01000),
        (0, 0o76777),
        (0o177776, 0o12345),
    ] {
        let mut cpu = seed(build_cpu(), a, 0o00007);
        cpu.write(TEMK, t);
        let c5 = cpu.read(C52_CELL);
        let c3 = cpu.read(C32_CELL);
        let c1 = cpu.read(C12_CELL);
        let port = luminary099_rs::polley(a, t, c5, c3, c1);
        let (mut cpu, steps) = run_to_park(cpu, POLLEY);
        assert_eq!(steps, 14, "seed a={a:06o} t={t:05o} left the 14-step envelope");
        assert_eq!(cpu.read(REG_A), port.a, "POLLEY a={a:06o} t={t:05o} A");
        assert_eq!(cpu.read(REG_L), port.l, "POLLEY a={a:06o} t={t:05o} L");
        assert_eq!(cpu.read(TEMK), port.temk, "POLLEY a={a:06o} t={t:05o} TEMK");
        assert_eq!(cpu.read(SQ_CELL), port.sq, "POLLEY a={a:06o} t={t:05o} SQ");
        // sw-111: POLLEY tail `TC Q` (target == RegQ) parks nothing
        // (agc_engine.c:2628); the build_cpu seed 0o102 survives.
        assert_eq!(cpu.read(REG_Q), 0o0102, "POLLEY a={a:06o} t={t:05o} inert");
    }
}

#[test]
fn spt_tail_matches_rom() {
    // Tail-leg entry @0o5041: AD (kind 6) and MASK (kind 7) re-decodes, the
    // tail TS-skip -> TCF ARG90 park leg (L/SQ stay at seed values), and
    // zero/carry edges of the re-decoded operand.
    for (a, t) in [
        (0o000000u16, 0o12345u16),
        (0o000001, 0o30000),
        (0o000002, 0),
        (0o000003, 0o40000),
        (0o012345, 0o04777),
        (0o177777, 0),
        (0, 0),
        (0, 0o3042),
        (0, 0o13042),
        (0, 0o20000),
        (0o011000, 0o12345),
        (0o177776, 0o10000),
        (0o177776, 0o12345),
    ] {
        let mut cpu = seed(build_cpu(), a, 0o00005);
        cpu.write(TEMK, t);
        let cell = snap_cell(&mut cpu);
        let port = luminary099_rs::spt_tail(a, &cell);
        let (mut cpu, steps) = run_to_park(cpu, SPT_TAIL);
        assert_parked!(cpu, steps, port, format!("SPT_TAIL a={a:06o} t={t:05o}"));
    }
}

#[test]
fn arg90_port_matches_rom() {
    // Two-phase use: resolve the re-decoded operand cell, feed the live
    // word, then compare against the ROM park. All seeds re-decode to the
    // CS arm (kind 4).
    for a in [
        0o000000u16, 0o000001, 0o000002, 0o000017, 0o000377, 0o003043, 0o177777, 0o177776,
    ] {
        let mut cpu = build_cpu();
        cpu.write(REG_A, a);
        let probe = luminary099_rs::arg90(a, 0);
        assert_eq!(probe.kind, 4, "seed a={a:06o} left the CS band");
        let look = cpu.read(probe.look_cell as usize);
        let port = luminary099_rs::arg90(a, look);
        let (mut cpu, steps) = run_to_park(cpu, ARG90);
        assert_eq!(cpu.read(REG_A), port.a, "ARG90 a={a:06o}");
        assert_eq!(steps, 3, "ARG90 a={a:06o} steps");
        // sw-111: ARG90 tail `TC Q` parks nothing (agc_engine.c:2628).
        assert_eq!(cpu.read(REG_Q), 0o0102, "ARG90 a={a:06o} inert");
    }
}

#[test]
fn spt_tail_index_redecode_ceiling_is_flagged() {
    // INDEX re-decode (stock-verified fold: agc_engine.c:2472-2473, batch
    // 85 audit docs/sw-112-engine-audit.md), far side: a = 0o57777
    // re-decodes the AD word into nibble 0 (CA/index space) — ragc then
    // leaves programmed control (ROM spins, as stock does); the port
    // refuses the leg with `unmodeled`.
    let mut cpu = seed(build_cpu(), 0o057777, 0);
    cpu.write(TEMK, 0o12345);
    let cell = snap_cell(&mut cpu);
    let port = luminary099_rs::spt_tail(0o057777, &cell);
    assert!(port.unmodeled, "expected the re-decode ceiling to be flagged");
}
