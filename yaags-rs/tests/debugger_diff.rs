//! Debugger-tier differential: the scripted `--debug` session in
//! `fixtures/syn2/session.txt` replayed through `Aea::step_ex` +
//! `debugger::Debugger`, compared byte-identically against the golden
//! captured from the stock-linking oracle (`oracle/debugger_probe.c`,
//! see `oracle/build_debugger.sh`): `tests/golden/dbg_session_stock.txt`.

use yaags_rs::debugger::{DebugCtx, Debugger};
use yaags_rs::symtab::Symtab;
use yaags_rs::Aea;

#[test]
fn debugger_session_matches_stock_oracle() {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::env::set_current_dir(dir).unwrap();
    let symtab_path = format!("{dir}/fixtures/syn2/s2.symtab");

    // Probe order: ReadSymbolTable preload first (silent on success,
    // stock prints nothing), then aea_engine_init (the two loader
    // printfs), then STEPS calls of aea_engine with DebugModeAGS=2.
    let mut st = Symtab::new();
    let mut sink: Vec<u8> = Vec::new();
    let have_symbols = st.read(&symtab_path, &mut sink) == 0;
    assert!(have_symbols);

    let mut aea = Aea::new();
    let loaded = aea.load_rom_image(std::fs::read("fixtures/syn2/s2.bin").unwrap().as_slice()).unwrap();
    let mut out = String::new();
    aea.reset_from_rom(loaded, &mut out);

    let mut dbg = Debugger::new();
    dbg.debug_mode = 2;
    dbg.have_symbols = true;
    dbg.symbol_file = symtab_path.clone();
    for line in std::fs::read_to_string("fixtures/syn2/session.txt").unwrap().lines() {
        dbg.lines.push_back(line.to_string());
    }
    let mut ctx = DebugCtx { dbg, st };

    for _ in 0..40 {
        aea.step_ex(&mut out, Some(&mut ctx));
        if ctx.dbg.exited {
            break;
        }
    }

    // Probe's terminal SLINE state-pin (same format).
    use std::fmt::Write;
    let _ = write!(
        out,
        "SLINE PC={:04o} A={:06o} Q={:06o} X={:04o} OV={} H={} CY={} M4002={:06o} M4020={:06o}\n",
        aea.program_counter,
        aea.accumulator,
        aea.quotient,
        aea.index,
        aea.overflow,
        aea.halt,
        aea.cycle_counter,
        aea.memory[0o4002],
        aea.memory[0o4020]
    );

    let golden = std::fs::read_to_string("tests/golden/dbg_session_stock.txt").unwrap();
    if out != golden {
        // First differing line for the failure message.
        let a: Vec<&str> = out.lines().collect();
        let b: Vec<&str> = golden.lines().collect();
        for i in 0..a.len().max(b.len()) {
            if a.get(i) != b.get(i) {
                panic!(
                    "first diff at line {} (0-based {}):\n rust={:?}\n stock={:?}",
                    i + 1,
                    i,
                    a.get(i).unwrap_or(&"<eof>"),
                    b.get(i).unwrap_or(&"<eof>")
                );
            }
        }
        panic!("same lines, different bytes/trailing");
    }
    // Session ended via final CONT; state pins:
    assert_eq!(aea.program_counter, 0o4040);
    assert_eq!(aea.halt, 1);
    assert_eq!(aea.index, 2);
}
