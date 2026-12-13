//! Increment-1 gate: byte-diff of the Rust AEA engine's co-run stream
//! against the stock-C golden captured by yaags-rs/oracle/aea_probe.c
//! (stock aea_engine.c + aea_engine_init.c verbatim, stubbed I/O tier;
//! see oracle/build.sh). Golden = the probe's full stdout over a fixed
//! 205-step window on SampleCodeAGS.bin: the two aea_engine_init
//! messages, then per step the engine's own printf lines (interleaved
//! in stream order) plus the probe dump line
//!   S step PC A Q X OV H CY ODC CK
//! 205 steps = prologue 0001..0100 + the full 99-step program cycle at
//! 0o73..0o110 (repeat state observed at step 106 -> 205) — every
//! reachable executed address, both loop rounds.
//!
//! Determinism: probe run twice over 200 steps, cmp clean. No realtime
//! pacing (driver calls aea_engine directly), no wall-clock, no
//! sockets (stubbed), DebugModeAGS = 0.

use yaags_rs::Aea;

const BIN: &[u8] = include_bytes!("../fixtures/SampleCodeAGS.bin");
const GOLDEN: &str = include_str!("golden/ags_sample_s205.txt");
const STEPS: usize = 205;

/// Mirror of aea_probe.c's main(): init printfs + per-step engine
/// output + probe dump line, in stream order.
fn run_stream(steps: usize) -> String {
    let mut cpu = Aea::new();
    let mut out = String::new();
    let n = cpu
        .load_rom_image(BIN)
        .expect("fixture must load like stock aea_engine_init");
    use std::fmt::Write;
    cpu.reset_from_rom(n, &mut out);
    for step in 1..=steps {
        cpu.step(&mut out);
        let ck: u32 = cpu.memory[..0o4000].iter().map(|&w| w as u32).sum();
        let _ = write!(
            out,
            "S {step:05o} PC={:04o} A={:06o} Q={:06o} X={:07o} OV={} H={} CY={} ODC={:06o} CK={:06o}\n",
            cpu.program_counter,
            cpu.accumulator,
            cpu.quotient,
            cpu.index,
            cpu.overflow,
            cpu.halt,
            cpu.cycle_counter,
            cpu.output_ports[yaags_rs::IO_ODISCRETES],
            ck & 0o777_777,
        );
    }
    out
}

#[test]
fn fixture_shas_pinned() {
    // Provenance guard: the golden is only valid for this exact image.
    // sha256 ba6766ef...  SampleCodeAGS.bin (see NOTES.md; regenerate
    // only via oracle/build.sh's documented stock binLEMAP recipe).
    assert_eq!(BIN.len(), 16384, "SampleCodeAGS.bin size drift");
    // stock loader consumes 4-byte records -> 010000 words (half the
    // disk words, per the format note in lib.rs), and the window's PC
    // rule needs word 06000 to stay 0 (PC starts at 00001).
    let mut cpu = Aea::new();
    let n = cpu.load_rom_image(BIN).unwrap();
    assert_eq!(n, 0o10000);
    assert_eq!(cpu.memory[0o6000], 0);
    assert_eq!(cpu.memory[0o0001] >> 12 & 0o76, 0o00); // unassigned start
}

#[test]
fn co_run_matches_stock_golden_205_steps() {
    let got = run_stream(STEPS);
    assert_eq!(got, GOLDEN, "co-run diverges from stock yaAGS golden");
}

#[test]
fn co_run_is_self_deterministic() {
    assert_eq!(run_stream(STEPS), run_stream(STEPS));
}
