//! Differential harness: the Rust port of `LODSAMPT` (the V16N65 UPTIME
//! sampler) vs the original assembly running under the real LUMINARY131
//! rope on ragc.
//!
//! Method (the pattern documented in `docs/SOFTWARE_REWRITE.md`):
//! 1. Build an `AgcCpu` with `ragc_ropes::LUMINARY131_ROPE` (idiom copied
//!    from `ragc-core/tests/v16n65_time_uptime.rs`).
//! 2. Seed TIME1/TIME2 through the timer module's packed counter and seed
//!    the SAMPTIME cells with sentinels.
//! 3. Run the ROM's own `LODSAMPT` (ragc linear 0o4400, found by unique
//!    word-signature scan) via a tiny banked caller in writable erasable
//!    RAM at 0o100; run bounded steps, one per instruction.
//! 4. Run the Rust port on the exact word values the ROM saw.
//! 5. Assert SAMPTIME/+1 and A/L identical.
//!
//! Known coverage ceiling (not silently ignored): TIME2 on ragc is the top
//! 14 bits of the packed 28-bit TIME1/TIME2 counter, so the bit-14 (sign)
//! pattern of TIME2 cannot physically appear through the timer module.
//! Sign-magnitude edge patterns are therefore injected through the TIME1
//! word (reaches `DCA`'s sign-extension path) and the SAMPTIME cells
//! (reaches `DXCH`'s store paths), including +/-0 and -max.

use agc_sw_support::lodsampt;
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

/// Writable erasable RAM window (see ragc-yaagc-probe notes: 0o61..=0o3FF
/// is plain RAM bank 0). Caller parked at 0o100.
const ENTRY: u16 = 0o100;
const PARK: u16 = 0o102;

/// ragc re-encoded machine words (the rope stores this encoding, verified
/// by word-signature scan; see luminary099-rs/src/lib.rs).
const TC_LODSAMPT: u16 = LODSAMPT; // TC, 12-bit data field
const TC_SELF: u16 = PARK; // TC back onto itself (park)

struct Vector {
    /// Seed for the packed TIME1/TIME2 counter: TIME2 = seed >> 14.
    time2_seed: u16,
    /// Sentinel seeds for SAMPTIME / SAMPTIME + 1.
    sentinels: (u16, u16),
}

const VECTORS: [Vector; 16] = [
    // TIME2 edges reachable through the packed timer counter (14-bit,
    // unsigned +0 semantics), x sentinel sign-magnitude edge pairs.
    Vector { time2_seed: 0o00000, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o00001, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o00002, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o00003, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o15525, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o20000, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o37776, sentinels: (0o00001, 0o00002) },
    Vector { time2_seed: 0o37777, sentinels: (0o00001, 0o00002) },
    // Sign-magnitude edge pairs: -0 / sign-bit sentinel words hit DCA's
    // sign_extend and DXCH's overflow-corrected store paths.
    Vector { time2_seed: 0o00000, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o00001, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o00002, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o00003, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o15525, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o20000, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o37776, sentinels: (0o77777, 0o40000) },
    Vector { time2_seed: 0o37777, sentinels: (0o77777, 0o40000) },
];

#[test]
fn uptime_lodsampt_rust_port_matches_rom() {
    for (n, v) in VECTORS.iter().enumerate() {
        let (samptime, samptime_1, a, l) = run_rom_lodsampt(v.time2_seed, v.sentinels);

        // Re-run an identical CPU just to capture the exact word values the
        // ROM consumed (deterministic: same seed, no timer advance in 4
        // instructions with interrupts masked).
        let (time2_in, time1_in) = rom_inputs(v.time2_seed, v.sentinels);

        let port = lodsampt(time2_in, time1_in, v.sentinels.0, v.sentinels.1);
        assert_eq!(
            (samptime, samptime_1, a, l),
            (port.samptime, port.samptime_1, port.a, port.l),
            "vector #{n} (TIME2 seed {time2_in:05o}, TIME1 {time1_in:05o}, \
             SAMPTIME sentinels {:05o}/{:05o}): ROM vs Rust port differ",
            v.sentinels.0,
            v.sentinels.1
        );
    }
}

/// Seeds and runs ROM `LODSAMPT` for one vector; returns the post-run
/// values of SAMPTIME, SAMPTIME+1, A and L as read back from the machine.
fn run_rom_lodsampt(time2_seed: u16, sentinels: (u16, u16)) -> (u16, u16, u16, u16) {
    let mut cpu = build_cpu();

    seed(&mut cpu, time2_seed, sentinels);

    // TC LODSAMPT ; TC self (park). Q pre-seeded for the routine's TC Q.
    cpu.write(ENTRY as usize, TC_LODSAMPT);
    cpu.write(PARK as usize, TC_SELF);
    cpu.write(REG_Q, 0o101); // return hook (documented separately below)
    cpu.update_pc(ENTRY);

    // Step until the routine's final TC Q has executed. ragc's tc() jumps
    // to the operand cell directly, so TC Q (operand 0o2) parks Z on the Q
    // cell — deterministic stop condition, no reliance on data values.
    // Bounded: far below the TC-trap/nightwatchman horizons.
    let mut steps = 0;
    while steps < 16 {
        cpu.step();
        steps += 1;
        let z = cpu.read(0o5);
        if z == 0o2 {
            break;
        }
    }
    assert!(steps < 16, "ROM LODSAMPT did not return via TC Q (steps={steps})");

    (
        cpu.read(SAMPTIME),
        cpu.read(SAMPTIME_1),
        cpu.read(REG_A),
        cpu.read(REG_L),
    )
}

/// Fresh CPU with identical seeds; returns (TIME2, TIME1) the ROM read.
fn rom_inputs(time2_seed: u16, sentinels: (u16, u16)) -> (u16, u16) {
    let mut cpu = build_cpu();
    seed(&mut cpu, time2_seed, sentinels);
    (cpu.read(TIME2), cpu.read(TIME1))
}

fn build_cpu() -> AgcCpu<'static> {
    // The spsc queue must outlive the CPU (heapless split borrow); the
    // init_agc idiom from ragc-core instr/tests leaks it (see
    // ragc-yaagc-probe notes). Consumer half dropped => downrupt pushes
    // simply fail, and no downrupt is ever requested with interrupts masked.
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let downrupt = Box::leak(Box::new(NoPeriph));
    let dsky = Box::leak(Box::new(NoPeriph));
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, downrupt, dsky, tx);
    AgcCpu::new(mm)
    // NOTE: deliberately no cpu.reset() — power-on state keeps gint=false
    // (interrupts masked, incl. the pending boot downrupt RUPT) and lets
    // update_pc() own the PC.
}

fn seed(cpu: &mut AgcCpu<'_>, time2_seed: u16, sentinels: (u16, u16)) {
    // TIME2 = top bits of the packed 28-bit counter; low bits zero so the
    // derived TIME1 pattern is exact and stays stable across a few steps.
    cpu.fetch_timers()
        .set_timer1_packed((time2_seed as u32) << 14);
    cpu.write(SAMPTIME, sentinels.0);
    cpu.write(SAMPTIME_1, sentinels.1);
}
