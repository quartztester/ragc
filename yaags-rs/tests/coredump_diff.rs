//! Increment-2 gate: `MakeCoreDumpAGS` + `aea_engine_init`'s CoreDump
//! branch, differential vs the stock-C probe (`oracle/aea_probe.c`
//! argv 4 = coredump-in, argv 5 = dumpfile-out).
//!
//! STOCK QUIRKS pinned here (replicated, not "fixed"):
//! 1. MakeCoreDumpAGS writes the "erasable memory" section with loop
//!    bound `NUM_IO` (17 words), but the loader reads 04000 words —
//!    stock dump files are NOT reloadable: aea_engine_init returns
//!    RetVal 5 (file-read error) with the cells it managed to read
//!    before EOF left overwritten (partial application).
//! 2. Stock yaAGS itself never calls MakeCoreDumpAGS (library API
//!    only); nothing in the engine or mainAGS dumps on halt.

use yaags_rs::Aea;

const BIN: &[u8] = include_bytes!("../fixtures/wake.bin");
const RAW_DUMP: &str = include_str!("../fixtures/wake_raw.dump");
const GOOD_DUMP: &str = include_str!("../fixtures/good.dump");
const DUMP_BYTES_GOLDEN: &str = include_str!("../fixtures/wake_raw.dump");
const RELOAD_RAW_GOLDEN: &str = include_str!("golden/ags_core_raw_reload40.txt");
const RELOAD_GOOD_GOLDEN: &str = include_str!("golden/ags_core_good_reload40.txt");
const DUMP_STREAM_GOLDEN: &str = include_str!("golden/ags_wake_s1408_dump.txt");

fn run_steps(cpu: &mut Aea, steps: usize, out: &mut String, start: usize) {
    for step in start..start + steps {
        cpu.step(out);
        let ck: u32 = cpu.memory[..0o4000].iter().map(|&w| w as u32).sum();
        let _ = std::fmt::Write::write_fmt(
            out,
            format_args!(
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
            ),
        );
    }
}

fn init_stream(cpu: &mut Aea, out: &mut String) {
    let n = cpu.load_rom_image(BIN).unwrap();
    cpu.reset_from_rom(n, out);
}

/// Same state => byte-identical dump file (stock wrote
/// fixtures/wake_raw.dump via probe argv 5 at step 1408).
#[test]
fn core_dump_bytes_match_stock_at_step_1408() {
    let mut cpu = Aea::new();
    let mut out = String::new();
    init_stream(&mut cpu, &mut out);
    run_steps(&mut cpu, 1408, &mut out, 1);
    assert_eq!(cpu.make_core_dump(), DUMP_BYTES_GOLDEN);
}

/// The dump-mode probe stream: engine steps + the stock
/// "Core-dump file \"wake.dump\" created." printf (DebugModeAGS = 0).
#[test]
fn core_dump_stream_with_created_message_matches_stock() {
    let mut cpu = Aea::new();
    let mut out = String::new();
    init_stream(&mut cpu, &mut out);
    run_steps(&mut cpu, 1408, &mut out, 1);
    let _ = cpu.make_core_dump();
    out.push_str("Core-dump file \"wake.dump\" created.\n");
    assert_eq!(out, DUMP_STREAM_GOLDEN);
}

/// Stock round-trip is broken (quirk 1): reload of the raw dump fails
/// with RetVal 5, and the run continues from the PARTIALLY applied
/// state — the stream pins which cells the fscanf loop consumed before
/// EOF on both engines.
#[test]
fn raw_dump_reload_partial_application_matches_stock() {
    assert_eq!(RAW_DUMP.split_whitespace().count(), 17 * 3 + 6);
    let mut cpu = Aea::new();
    let mut out = String::new();
    init_stream(&mut cpu, &mut out);
    let ret = cpu.apply_core_dump(RAW_DUMP);
    out.push_str(&format!(
        "INITRET={}\n",
        match ret {
            Ok(()) => 0,
            Err(e) => e,
        }
    ));
    assert_eq!(ret, Err(5), "stock parity: raw dump must fail RetVal 5");
    run_steps(&mut cpu, 40, &mut out, 1);
    assert_eq!(out, RELOAD_RAW_GOLDEN);
}

/// Loadable (hand-made, full 04000-word) dump: full application path,
/// including the 64-bit octal CycleCounter field (%llo — this fixture
/// uses a value beyond i32 width to pin the wide read).
#[test]
fn good_dump_reload_matches_stock() {
    let mut cpu = Aea::new();
    let mut out = String::new();
    init_stream(&mut cpu, &mut out);
    cpu.apply_core_dump(GOOD_DUMP).expect("good dump must load");
    out.push_str("INITRET=0\n");
    run_steps(&mut cpu, 40, &mut out, 1);
    assert_eq!(out, RELOAD_GOOD_GOLDEN);
    // CY from the dump flows through the stream above (dump value +
    // consumed µs visible in the CY column each step).
}
