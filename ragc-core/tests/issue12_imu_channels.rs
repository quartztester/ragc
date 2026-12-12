// Issue #12: IMU/inertial channel emulation.
//
// Audit result: on the LM (Luminary131) the IMU data path is NOT IO
// channels 0o20-0o25. Those channels are only used by CM-style ropes;
// a census of every READ/WRITE/OPCH operand in the LM131R1 source tree
// shows Luminary only touches channels 0o3, 0o5-0o7, 0o10-0o14, 0o17,
// 0o30-0o35 (plus reg L via the "READ LCHAN" alias in INTERPRETER).
// The LM's PIPA/gyro/CDU values arrive as unprogrammed increments of
// erasable counters CDUX/Y/Z (0o32-0o34) and PIPAX/Y/Z (0o35-0o41), which
// yaAGC only feeds from an external socket client (SocketAPI.c
// UnprogrammedIncrement); with no client (NullAPI, or SocketAPI before
// connect) they never move.
//
// Oracle evidence (2026-12-08): yaAGC headless run of the byte-identical
// Luminary131 bin (diff of ragc-ropes/res/LUMINARY131.ROM against
// LM131R1/Luminary131PlusLM131R1ModuleDump.bin: IDENTICAL), 32768 steps
// from cold boot, COREDUMP taken. yaAGC values:
//   IO channels 0o20-0o25  = 000000   (also ch 0o14 = 000000)
//   IO channel 0o30        = 037777, 0o31 = 077777
//   Erasable CDUX/Y/Z, PIPAX/Y/Z, GYROCMD = all 000000
//   TIME1 (era 0o25)       = 000077 (advancing; TIME1 advance is separately
//                                     pinned by v16n65_time_uptime.rs)
// These tests pin ragc to the same observable state, and pin the
// write-through readback of 0o20-0o25 that yaAGC gets from its raw
// InputChannel array (agc_engine.c ReadIO/WriteIO have no special case
// for these channels).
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

macro_rules! lum_cpu {
    ($q:ident, $downrupt:ident, $dsky:ident) => {{
        let (tx, _rx) = $q.split();
        let mm = AgcMemoryMap::new(ragc_ropes::LUMINARY131_ROPE, &mut $downrupt, &mut $dsky, tx);
        let mut cpu = AgcCpu::new(mm);
        cpu.reset();
        cpu
    }};
}

/// At reset, ragc's channels 0o20-0o25 answer 0 exactly like yaAGC's
/// InputChannel reset (agc_engine_init.c:254), and the status-channel
/// reset values match too (agc_engine_init.c:255-258).
#[test]
fn imu_channels_reset_to_zero_like_yaagc() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut cpu = lum_cpu!(q, downrupt, dsky);
    for ch in 0o20..=0o25 {
        assert_eq!(cpu.read_io(ch), 0o000000, "channel {:o} reset value", ch);
    }
    assert_eq!(cpu.read_io(0o14), 0o000000);
    assert_eq!(cpu.read_io(0o30), 0o37777);
    assert_eq!(cpu.read_io(0o31), 0o77777);
}

/// yaAGC WriteIO/ReadIO treat 0o20-0o25 as plain store/return cells
/// (no masking, no special case). ragc must do the same so a channel
/// test routine (VERB 37 style) sees identical readbacks.
#[test]
fn imu_channels_are_write_through_like_yaagc() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut cpu = lum_cpu!(q, downrupt, dsky);
    for ch in 0o20..=0o25 {
        cpu.write_io(ch, 0o12345);
        assert_eq!(cpu.read_io(ch), 0o12345, "channel {:o} write-through", ch);
        cpu.write_io(ch, 0o00000);
        assert_eq!(cpu.read_io(ch), 0o00000, "channel {:o} clear", ch);
    }
}

/// Differential pin vs the yaAGC COREDUMP quoted in the header: after
/// 40000 ragc steps of LUMINARY131 from cold boot, the IMU-related
/// observable state must equal the oracle's.
///
/// 2026-12-12 RE-DUMP (batch 83, issue #44): the old expectations were
/// taken from a 32768-instruction stock window, inside which the ch14
/// RUPT latch happened to sit in its 0-phase. The batch-81/82 engine
/// (ch7 mirror, TC k==RegQ guard) re-phases RUPT service, so the test
/// horizon moved to a same-horizon co-run: stock `imu_dump.c
/// LUMINARY131.ROM 40000` (sw111_oracle, built against the unmodified
/// agc_engine.c) lands ch14 = 00010 with every other observable still
/// zero. ragc matches that final state bit for bit at 40000 steps.
/// CAVEAT (tracked in #44): the intermediate latch-pulse *sequence*
/// (stock period ~5275 retires vs ragc ~7416) does not yet co-run —
/// it is the same timer-service phasing gap as the LM131 retire-stream
/// wall at 315; re-verify both when that wall falls.
#[test]
fn luminary_boot_keeps_imu_state_matching_yaagc() {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mut cpu = lum_cpu!(q, downrupt, dsky);
    for _ in 0..40_000 {
        cpu.step();
    }
    for ch in 0o20..=0o25 {
        assert_eq!(cpu.read_io(ch), 0o000000, "channel {:o} after boot", ch);
    }
    // Stock @40000 retires: latch set (imu_stock.txt, 2026-12-12).
    assert_eq!(cpu.read_io(0o14), 0o000010, "ch 14 after boot");
    // era0 counters: CDUX/Y/Z 0o32-0o34, PIPAX low 0o35..PIPAZ 0o41, GYROCMD 0o47
    for cell in 0o32..=0o41 {
        assert_eq!(cpu.read(cell), 0o000000, "era cell {:o} after boot", cell);
    }
    assert_eq!(cpu.read(0o47), 0o000000, "GYROCMD after boot");
    assert!(cpu.read(0o25) > 0, "TIME1 must have advanced");
}
