// Issue #15: the TC-trap alarm must produce its side effects, not just the
// GOJAM restart (which was verified equivalent to yaAGC in issue #7).
//
// Contract under test (yaAGC agc_engine.c, line numbers from the
// virtualagc fork at /home/erik/workspace/agc-tools-virtualagc/yaAGC):
//   - every alarm monitor latches a bit in input channel 077 with a direct
//     OR that bypasses the write-clear path: TC TRAP 0o4 (:2143-2144),
//     RUPT LOCK 0o10 (:2125), NIGHT WATCHMAN 0o20 (:2075);
//   - CH77 reads return the raw latch cell, no clear-on-read
//     (ReadIO, :557-565); a CPU write resets every latch to 0
//     (CpuWriteIO, :641-649);
//   - the alarm GOJAM raises the DSKY RESTART light (:2293-2298), which
//     UpdateChannel163 mirrors into channel-0163 bit 0200 (:1703-1705);
//     CH11 bit 10 (CAUTION RESET) writes clear it (:650-657), while CH11
//     bit 7 (SPARE) must never light it.
//
// Probe: a `TC 0100` self-loop parked in erasable 0o100 trips the stock
// TC-trap monitor. Stock does NOT count consecutive TCs: the monitor arms
// on scaler phase (sc1&037)==020 (agc_engine.c:2129-2132) and checks
// 12 ticks later at (sc1&037)==000 (:2133-2144). At 1 scaler tick per
// 1024 machine cycles (:2006-2014, 3200 ticks/s) and 1 cycle per TC, the
// trip lands 11k-15k steps into a tight TC loop, sets the CH77 latch, and
// queues the GOJAM (TriggeredAlarm -> :2240).
#![cfg(feature = "vagc-periph")]

use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;
use ragc_periph::vagc::dsky::DskyDisplay;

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

/// Park a `TC 0100` self-loop (opcode 011, 12-bit target -> 0o6100) in
/// erasable 0o100 and run until the TC-trap alarm fires. Returns the number
/// of steps taken; panics if the trap never fires within a safe window.
fn run_into_tc_trap(cpu: &mut AgcCpu) -> u32 {
    cpu.write(0o100, 0o6100);
    cpu.update_pc(0o100);
    for n in 1..=60000u32 {
        cpu.step();
        if cpu.read_io(0o77) & 0o00004 != 0 {
            // The latch lands the step the monitor trips; the alarm GOJAM
            // itself is queued and executes on the next step (lighting the
            // RESTART lamp). Run it so callers see post-GOJAM state.
            cpu.step();
            return n;
        }
    }
    panic!("TC-trap alarm never fired within 60000 steps");
}

#[test]
fn tc_trap_latches_ch77_bit_survives_read_clears_on_write() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    // Latch register starts clean (yaAGC InputChannel is zero-initialized).
    assert_eq!(cpu.read_io(0o77), 0o00000, "CH77 must reset to 0");

    let trip = run_into_tc_trap(&mut cpu);
    // Trip lands at the TC-trap CHECK scaler phase 12 ticks after the
    // ARM phase (agc_engine.c:2129-2144). Tick cadence is pinned against
    // stock by the retread50/l131 goldens; measured here at ~844 steps,
    // so allow one full arm-period of slack either way. NoTC never
    // survives (a TC retires each step) — TCTrap alone holds the trip.
    assert!(
        trip >= 400 && trip <= 2000,
        "trip step {trip} outside the arm+check scaler window (:2129-2144)"
    );

    // TC TRAP bit 0o4 latched (yaAGC :2144)...
    assert_eq!(cpu.read_io(0o77) & 0o00004, 0o00004, "CH77 TC TRAP bit");
    // ...no clear-on-read (raw ReadIO, :557-565)...
    assert_eq!(cpu.read_io(0o77) & 0o00004, 0o00004, "CH77 must not clear on read");
    // ...and the alarm GOJAM itself must not clear it (:2267-2285 clears
    // channels 5,6,10,11,12,13,14,34,35 only — never 77).
    assert_eq!(cpu.read_io(0o77) & 0o00004, 0o00004, "GOJAM must not clear CH77");

    // A CPU write resets the whole Restart Monitor Alarm Box latch
    // (CpuWriteIO, :641-649); the written value is ignored.
    cpu.write_io(0o77, 0o77777);
    assert_eq!(cpu.read_io(0o77), 0o00000, "CH77 write must clear all latches");
}

#[test]
fn alarm_gojam_raises_restart_lamp_until_caution_reset() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    // Real vagc DskyDisplay so the RESTART lamp flows through the same
    // output_flags/ch163 path the flashing thread broadcasts as yaAGC
    // 0o163 packets; state is queried through the CPU read path
    // (CH163 -> DskyDisplay::get_channel_value).
    let mut dsky = DskyDisplay::new();
    let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    assert_eq!(cpu.read_io(0o163) & 0o00200, 0, "RESTART lamp off before alarm");

    run_into_tc_trap(&mut cpu);

    // Alarm GOJAM lit RESTART (yaAGC :2293-2298 mirrored at :1703-1705).
    assert_ne!(cpu.read_io(0o163) & 0o00200, 0, "RESTART lamp must light on alarm GOJAM");

    // CH11 bit 7 is SPARE and must not touch the lamp (:1703-1705 drives
    // ch163 bit 0200 from the hardware flip-flop only).
    cpu.write_io(0o11, 0o00200);
    assert_ne!(cpu.read_io(0o163) & 0o00200, 0, "CH11 spare bit must not clobber RESTART lamp");
    // The regular bit 3-6 mirror still works (OPER ERR).
    cpu.write_io(0o11, 0o00100);
    assert_ne!(cpu.read_io(0o163) & 0o00100, 0, "CH11 OPER ERR mirror");

    // CH11 bit 10 CAUTION RESET clears the flip-flop (CpuWriteIO :650-657).
    cpu.write_io(0o11, 0o01000);
    assert_eq!(cpu.read_io(0o163) & 0o00200, 0, "CH11 bit 10 must extinguish RESTART lamp");
}
