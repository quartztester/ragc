// CLI tier parity with stock `yaLVDC` (main() core path from
// yaLVDC.c + parseCommandLineArguments.c + readAssemblies.c +
// readWriteCore.c). Documented-skip (named): EstablishSocket/connectCheck
// (virtual wiring socket bind), dPrintouts (empty), the wall-clock-driven
// emulation loop + panel-pause + kbhit REPL (gdbInterface banner =
// increment 3), .src line-level parse (existence checked only), and
// symbol/source sortTables (debugger-only).
//
// Exit-code parity: every stock early-abort path returns 1, reproduced
// here. On full success stock enters the (skipped) REPL loop; this binary
// prints the marker line `reached-emulation-loop` and exits 0 — the
// differential harness compares stdout-prefix + core-file bytes for
// success cases instead of full stdout/rc.

use std::io::Write;
use std::path::PathBuf;
use yalvdc_rs::{core_corrupted, loader, pack_state, unpack_state, State, STATE_BYTES};

const HELP: &str = include_str!("../../oracle/helpMessage.txt");

/// sscanf(" --port=%d")-style strict %d: ws, sign, >=1 digit; trailing
/// garbage allowed (scanf consumed the digits and returns 1).
fn sscanf_int(s: &str) -> Option<i32> {
    let t = s.trim_start();
    let (neg, d) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let n = d.len() - d.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if n == 0 {
        return None;
    }
    // strtol wraps into int like C.
    let v: i64 = d[..n].parse().unwrap_or(i64::MAX);
    Some((if neg { -v } else { v }).wrapping_add(0) as i32)
}

/// atoi() = strtol with no failure condition.
fn atoi(s: &str) -> i32 {
    sscanf_int(s).unwrap_or(0)
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::io::stdout();
    let mut assemblies: Vec<String> = Vec::new();
    let mut core_filename = "yaLVDC.core".to_string();
    let mut cold_start = false;
    let mut ptc = false;
    let mut pio_log_flags = 0i32;

    // parseCommandLineArguments(): first violation prints + help + exit 1.
    let mut bad: Option<String> = None;
    let mut it = argv.iter().peekable();
    while let Some(a) = it.next() {
        let a = a.as_str();
        if let Some(b) = a.strip_prefix("--assembly=") {
            if assemblies.len() >= 16 {
                let _ = writeln!(out, "Too many --assembly arguments");
                bad = Some(String::new());
                break;
            }
            assemblies.push(b.to_string());
        } else if let Some(b) = a.strip_prefix("--core=") {
            core_filename = b.to_string();
        } else if let Some(b) = a.strip_prefix("--log-pio=") {
            // atoi(): always consumed, even on garbage.
            pio_log_flags = atoi(b);
            if pio_log_flags != 0 {
                // Stock opens yaLVDC.pio "w" right here (side-effect file).
                let _ = std::fs::File::create("yaLVDC.pio");
            }
        } else if a == "--ptc" {
            ptc = true;
        } else if let Some(b) = a.strip_prefix("--port=") {
            match sscanf_int(b) {
                Some(_n) => {} // stored; socket bind skipped (see header)
                None => {
                    bad = Some(a.to_string());
                    break;
                }
            }
        } else if a == "--cold-start" {
            cold_start = true;
        } else if a == "--run" || a == "--panel-pause" {
        } else if let Some(b) = a.strip_prefix("--divisor=") {
            if sscanf_int(b).is_none() {
                bad = Some(a.to_string());
                break;
            }
        } else if let Some(b) = a.strip_prefix("--multiplier=") {
            if sscanf_int(b).is_none() {
                bad = Some(a.to_string());
                break;
            }
        } else if a == "--help" {
            bad = Some(String::new());
            break;
        } else {
            let _ = writeln!(out, "Unrecognized command-line argument: {}", a);
            bad = Some(String::new());
            break;
        }
    }
    let _ = it;
    if bad.is_some() {
        let _ = std::io::stderr().write_all(HELP.as_bytes());
        std::process::exit(1);
    }

    // EstablishSocket(): skipped (virtual-wiring bind; golden runs on free
    // ports where stock's bind succeeds).

    // readAssemblies(): fresh zeroed state w/ -1 core cells + change latches.
    let mut st = State::new();
    let repl_mode = std::env::var_os("YALVDC_REPL").is_some();
    let mut asms: Vec<yalvdc_rs::loader::Asm> = Vec::new();
    for (ai, name) in assemblies.iter().enumerate() {
        let mut asm = yalvdc_rs::loader::Asm { name: name.clone(), ..Default::default() };
        let tsv = format!("{}.tsv", name);
        let text = match std::fs::read_to_string(&tsv) {
            Ok(t) => t,
            Err(_) => {
                let _ = writeln!(out, "Reading octal file {}", tsv);
                let _ = writeln!(out, "Cannot open file: {}", tsv);
                std::process::exit(1);
            }
        };
        let mut meta = loader::AsmMeta::default();
        if loader::load_tsv(&mut out, &mut st, name, &text, &mut meta).is_err() {
            let _ = out.flush();
            std::process::exit(1);
        }
        asm.code_words = meta.code_words;
        asm.data_words = meta.data_words;
        let sym = format!("{}.sym", name);
        let _ = writeln!(out, "Reading symbol file {}", sym);
        match std::fs::read_to_string(&sym) {
            Ok(t) => {
                let r = if repl_mode {
                    loader::load_sym(&mut out, &t, ai, &mut asm.symbols)
                } else {
                    loader::check_sym(&mut out, &sym, &t)
                };
                if r.is_err() {
                    let _ = out.flush();
                    std::process::exit(1);
                }
            }
            Err(_) => {
                let _ = writeln!(out, "Cannot open file: {}", sym);
                let _ = out.flush();
                std::process::exit(1);
            }
        }
        let src = format!("{}.src", name);
        let _ = writeln!(out, "Reading source file {}", src);
        if repl_mode {
            // full .src parse + sortTables parity (debugger tier)
            match std::fs::read_to_string(&src) {
                Ok(t) => {
                    if loader::load_src(&mut out, &t, &mut asm.src).is_err() {
                        let _ = out.flush();
                        std::process::exit(1);
                    }
                }
                Err(_) => {
                    let _ = writeln!(out, "Cannot open file: {}", src);
                    let _ = out.flush();
                    std::process::exit(1);
                }
            }
        } else if !PathBuf::from(&src).exists() {
            // Line-level .src parse deferred (existence check is fatal-path).
            let _ = writeln!(out, "Cannot open file: {}", src);
            let _ = out.flush();
            std::process::exit(1);
        }
        loader::sort_dedup_symbols(&mut asm.symbols);
        loader::sort_dedup_src(&mut asm.src);
        asms.push(asm);
    }
    let _ = out.flush();

    // readCore(): a missing file is not an error — writeCore() creates it.
    if !cold_start {
        match std::fs::read(&core_filename) {
            Ok(bytes) => {
                // stock: `1 != fread(&state, sizeof(state), 1, fp)`.
                if bytes.len() != STATE_BYTES {
                    println!("Cannot read core-memory file: {}", core_filename);
                    std::process::exit(1);
                }
                let file_st = unpack_state(&bytes);
                if core_corrupted(&file_st) {
                    println!("Core-memory file corrupted: {}", core_filename);
                    std::process::exit(1);
                }
                st = file_st;
                if let Err(_) = std::fs::write(&core_filename, pack_state(&st)) {
                    println!("Cannot create core-memory file: {}", core_filename);
                    std::process::exit(1);
                }
            }
            Err(_) => {
                if std::fs::write(&core_filename, pack_state(&st)).is_err() {
                    println!("Cannot create core-memory file: {}", core_filename);
                    std::process::exit(1);
                }
            }
        }
    }

    // Stock: dPrintouts, hopSaver=0, hop=0, then the wall-clock emulation
    // loop / REPL (skipped; deterministic stepping lives in the probe tier).
    st.hop_saver = 0;
    st.hop = 0;
    if repl_mode {
        // gdbInterface tier seam (increment 4): enter the REPL exactly as
        // stock's default (no --run) path does, drive it from stdin, exit
        // with stock's rc on QUIT/fatal. No marker line (stock prints none).
        let lv = yalvdc_rs::Lvdc::boot(st, ptc);
        let mut sess = yalvdc_rs::repl::Session::new(lv, ptc, cold_start, asms, &mut out, 0, 0);
        match sess.run() {
            yalvdc_rs::repl::Exit::Quit(rc) => {
                let _ = out.flush();
                std::process::exit(rc);
            }
        }
    }
    println!("reached-emulation-loop");

    // --ptc wiring. Stock's global `ptc` selects PTC-vs-LVDC decode
    // semantics for the entire emulation loop (runOneInstruction/fetchData)
    // and the free-run panel display; the loop tier itself is the named
    // skip above. To make the wiring observable, the test-only seam
    // YALVDC_CORUN=<steps> boots the engine exactly as stock's loop entry
    // would — Lvdc::boot(st, ptc), every engine arm reading Lvdc.ptc —
    // and emits the per-step stream in oracle/lvdc_probe.c format, so the
    // goldens are stock-produceable (probe with/without the LVDC arg).
    if let Ok(n) = std::env::var("YALVDC_CORUN") {
        let steps: u32 = n.parse().unwrap_or(0);
        let mut lv = yalvdc_rs::Lvdc::boot(st, ptc);
        lv.co_run(&mut out, steps);
        let _ = out.flush();
    }
}
