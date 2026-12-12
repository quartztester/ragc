// Task 52: whole-program golden-trace regression for the RETREAD50 ROM.
//
// RETREAD50 was the Apollo 11 backup DSKY program (Luminary family); its
// rope ships in ragc-ropes/res/RETREAD50.ROM. This test runs the whole
// program from reset for a FIXED, bounded cycle window and asserts the
// Z-register (program counter) trace matches a golden file captured from
// the `ragc retread50` CLI under RAGC_TURBO=1.
//
// Trace semantics replicate ragc/src/main.rs exactly (turbo mode, which is
// the deterministic path — paced mode depends on host wall-clock):
//   outer loop: batch = 0; while batch < 4096 { batch += step() };
//               total += batch;
//               if total - last_logged >= 4096 { last_logged = total;
//                   log "MCT: {total} Z: {REG_PC:05o}" }
// The window stops after the last log line whose MCT <= WINDOW_MCT, so the
// trace is exactly the golden's 511 lines regardless of run speed.
//
// Hang detector: the engine's watchdogs (TC-trap after 1282 consecutive TC
// MCTs, night watchman, rupt-lock) each latch a bit in CH77 before their
// GOJAM restart (cpu.rs handle_tc_trap / handle_nightwatch). We sample
// CH77 at every log tick and require TC_TRAP (0o4), RUPT_LOCK (0o10) and
// NIGHT_WATCHMAN (0o20) all clear. CH77 latches are write-clear only, so a
// latch trip is sticky until ROM code clears it; if a trip ever happened
// mid-window AND software cleared the latch before the next tick, the GOJAM
// itself would still perturb this golden Z-trace, so the two checks cover
// each other.
use ragc_core::consts::cpu::REG_PC;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

// sw-109 (issue #43): MCT re-pinned. The ledger now counts REAL machine
// cycles, i.e. instruction MCTs plus the yaAGC ExtraDelay stall cycles
// billed by scaler ticks (agc_engine.c:1964-1967 stall early-out runs
// after ScalerCounter += SCALER_DIVIDER at :1933, and tick blocks at
// :2156-2191 add ExtraDelay), exactly like yaAGC CycleCounter.
// sw-110 re-pin (FULL ORACLE PARITY): the Z column moved at 374/511
// sample lines. Samples are taken at fixed REAL-MCT boundaries
// (4096-cycle log ticks); the pre-sw-110 engine ran 1-2 instruction
// cycles ahead of hardware per scaler tick (PINC double-charge +
// prescan over-pump), so its Z@MCT samples landed on the wrong
// instructions. This golden now matches the stock yaAGC oracle exactly:
// per-event stream AND cycle ledger, 0 diffs / 19,749 events (sw107_oracle
// cyc_dump+cmp; agc_engine.c:2002-2003, :2158-2191, :2307, :2489/:2550).
// Determinism re-verified 2/2 before re-pinning.
/// Inclusive upper bound of the golden window (octal-free, decimal MCTs).
const WINDOW_MCT: i64 = 2_097_152; // 0o10000000
/// Turbo-mode batch size from ragc/src/main.rs.
const BATCH_MCT: i64 = 4_096;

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

const CH77_WATCHDOGS: u16 = 0o00004 | 0o00010 | 0o00020; // TC_TRAP|RUPT_LOCK|NIGHT_WATCHMAN

fn run_window() -> Vec<String> {
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mut downrupt = NoPeriph;
    let mut dsky = NoPeriph;
    let mm = AgcMemoryMap::new(ragc_ropes::RETREAD50_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();

    let mut trace = Vec::new();
    let mut total: i64 = 0;
    let mut last_logged: i64 = 0;
    loop {
        let mut batch: i64 = 0;
        while batch < BATCH_MCT {
            batch += cpu.step() as i64;
        }
        total += batch;
        if total - last_logged >= BATCH_MCT {
            last_logged = total;
            let z = cpu.read(REG_PC);
            let ch77 = cpu.read_io(0o77);
            assert_eq!(
                ch77 & CH77_WATCHDOGS,
                0,
                "watchdog latch fired at MCT {total} (Z=0o{z:05o}/0x{z:04X}): \
                 CH77=0o{ch77:06o}/0x{ch77:04X}"
            );
            if total > WINDOW_MCT {
                break; // golden keeps only lines with MCT <= WINDOW_MCT
            }
            trace.push(format!("MCT: {total} Z: {z:05o}"));
        }
    }
    trace
}

#[test]
fn retread50_whole_program_ztrace_matches_golden() {
    let golden_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/retread50_mct2097152_ztrace.txt"
    );
    let golden = std::fs::read_to_string(golden_path)
        .unwrap_or_else(|e| panic!("cannot read golden {golden_path}: {e}"));
    let expected: Vec<&str> = golden.lines().collect();
    let got = run_window();

    assert!(!expected.is_empty(), "golden file is empty");
    let n = expected.len().min(got.len());
    for i in 0..n {
        assert_eq!(
            got[i], expected[i],
            "Z-trace diverges at golden line {i} (1-based {}:)",
            i + 1
        );
    }
    assert_eq!(
        got.len(),
        expected.len(),
        "trace length mismatch: got {} lines, golden has {} (last got: {:?}, \
         last golden: {:?})",
        got.len(),
        expected.len(),
        got.last(),
        expected.last()
    );
}
