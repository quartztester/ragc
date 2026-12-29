//! `yaags-cli` — CLI-surface port of stock `mainAGS.c` (tracker #47,
//! increment 2). Flag parsing, banner, usage text, core-rope init and
//! the init-error message map are byte-faithful; the differential test
//! (`tests/cli_diff.rs`) pins every deterministic exit-1 path against
//! goldens captured from a stock `yaAGS` build.
//!
//! Flag matrix vs mainAGS.c (the complete stock surface — there is NO
//! `--opcode-trace`, no `nonrealtime`, and `--core=` takes the ROM
//! image, not a core-dump; `aea_engine_init`'s CoreDump parameter is
//! never fed by stock mainAGS):
//!
//! | flag            | stock                          | this port |
//! |---|---|---|
//! | `--help`, `/?`  | break -> usage, exit 1         | ported    |
//! | `--core=F`      | RomImage=F (last wins)         | ported    |
//! | `--debug`       | DebugModeAGS=2 (debugger tier) | accepted, behavior deferred (DebuggerHookAGS tier, NOTES) |
//! | `--debug-deda`  | DebugDeda=1 (DEDA printfs)     | accepted, behavior deferred (SocketAPI_AGS tier) |
//! | `--symtab=F`    | loads symtab (inverted-bool bug) | accepted, behavior deferred (symbol_table tier) |
//! | unknown         | `Unknown option: "X"` + usage, exit 1 | ported |
//!
//! Deviations (documented, not silently different):
//! - After a successful init, stock free-runs forever pacing to
//!   wall-clock via times(); this port free-runs WITHOUT pacing
//!   (untestable in CI either way). `YAAGS_STEPS=N` (env, invisible to
//!   argv parity) runs N engine steps to stdout and exits 0 — test
//!   hook only.
//! - Banner prints `env!("CARGO_PKG_VERSION")` and compile date/time
//!   where stock prints NVER/__DATE__/__TIME__; the differential test
//!   normalizes that line (both sides' build stamps differ).
//! - Directory as `--core=`: stock ftell()s -1 on the opened dir and
//!   reports "size a multiple of 4" (n = -1, n & 3 == 3); this port
//!   reproduces that mapping from the read error.

use std::env;
use std::ffi::OsString;
use std::io::Read;
use std::process::ExitCode;

fn usage() {
    // Adjacent literals (not line-continuations) so the stock literal
    // leading whitespace survives verbatim.
    print!(
        concat!(
            "USAGE:\n",
            "\tyaAGS --core=filename [OPTIONS]\n",
            "\n",
            "The core filename is a binary image of the program,\n",
            "constants, and so forth, that are supposed to be in\n",
            "the AEA's core-rope memory.  Such a file can be\n",
            "created from AGS assembly language using the yaLEMAP\n",
            "assembler.\n",
            "OPTIONS:.\n",
            "--help                Shows this screen and exits.\n",
            "--debug               Enter debug mode.\n",
            "--debug-deda          Print messages showing how input\n",
            "                      data from the DEDA is parsed.\n",
            "--symtab=filename     Load symbol table from file.\n"
        )
    );
}

fn main() -> ExitCode {
    println!(
        "LM Abort Guidance System simulation, ver. {}, built {} {}",
        env!("CARGO_PKG_VERSION"),
        option_env!("DATE").unwrap_or("unknown"),
        option_env!("TIME").unwrap_or("00:00:00")
    );
    print!("(c)2005,2009 Ronald S. Burkey.\n");
    println!("Refer to http://www.ibiblio.org/apollo for additional information.");

    // Stock arg loop: `break` on --help or unknown; loop var survives.
    let argv: Vec<OsString> = env::args_os().skip(1).collect();
    let argc = argv.len();
    let mut rom_image: Option<std::path::PathBuf> = None;
    let mut debug_mode_ags = 0i32; // --debug -> 2 (debugger tier, deferred)
    let mut debug_deda = 0i32; // --debug-deda -> 1 (DEDA tier, deferred)
    let mut i = 0usize;
    while i < argc {
        let a = argv[i].to_string_lossy().into_owned();
        if a == "--help" || a == "/?" {
            break;
        } else if let Some(rest) = a.strip_prefix("--core=") {
            rom_image = Some(rest.into());
        } else if a == "--debug" {
            debug_mode_ags = 2;
        } else if a == "--debug-deda" {
            debug_deda = 1;
        } else if a.starts_with("--symtab=") {
            // Symbol table load deferred (symbol_table tier); stock
            // stores the name and flips HaveSymbolsAGS (with an
            // inverted-success bug) — no stdout effect pre-engine.
        } else {
            println!("Unknown option: \"{a}\"");
            break;
        }
        i += 1;
    }
    let _ = (debug_mode_ags, debug_deda);
    if argc == 0 || i < argc || rom_image.is_none() {
        usage();
        return ExitCode::from(1);
    }

    // aea_engine_init(&State, RomImage, NULL): open -> ftell checks ->
    // read loop -> reset values. Error codes mirror the stock RetVals.
    let mut cpu = yaags_rs::Aea::new();
    let ret = match load_init(&mut cpu, rom_image.as_deref().unwrap()) {
        Ok(()) => 0,
        Err(e) => e,
    };
    match ret {
        0 => {}
        1 => print!("Specified core-rope image file not found.\n"),
        2 => print!("Core-rope image larger than core memory.\n"),
        3 => print!("Core-rope image file must size a multiple of 4.\n"),
        5 => print!("Core-rope image file read error.\n"),
        _ => print!("Initialization implementation error.\n"),
    }
    if ret != 0 {
        return ExitCode::from(1);
    }

    // Stock: infinite real-time catch-up loop (times()/nanosleep).
    // Untestable in CI; un-paced free-run, bounded via YAAGS_STEPS.
    let steps: Option<usize> = env::var("YAAGS_STEPS").ok().and_then(|v| v.parse().ok());
    let mut out = String::new();
    let mut n = 0usize;
    loop {
        cpu.step(&mut out);
        if !out.is_empty() {
            print!("{out}");
            out.clear();
        }
        n += 1;
        if steps.map_or(false, |s| n >= s) {
            return ExitCode::SUCCESS;
        }
    }
}

fn load_init(
    cpu: &mut yaags_rs::Aea,
    path: &std::path::Path,
) -> Result<(), i32> {
    // rfopen.c: try the path as-is, then InstallationPath + "/" + path.
    // INSTALLDIR was "" in the oracle build, so `--core=` (empty)
    // falls through to fopen("/") — opening the root *directory*
    // succeeds, and the later ftell()/read of a dir yields -1 ->
    // RetVal 3 ("size a multiple of 4"), which stock reports instead
    // of "not found". Replicated, quirk and all; on Windows the
    // unqualified "/" is not openable, so use the current drive root.
    let root = std::env::current_dir()
        .map(|d| d.ancestors().last().unwrap_or(std::path::Path::new("/")).to_path_buf())
        .unwrap_or_else(|_| std::path::PathBuf::from("/"));
    // Windows File::open cannot open a directory at all (CreateFile needs
    // FILE_FLAG_BACKUP_SEMANTICS) while stock fopen succeeded and the
    // later size/read failed; an existing directory therefore maps to
    // RetVal 3, not 1, on either candidate path.
    let cand = root.join(path);
    let mut f = match std::fs::File::open(path).or_else(|_| std::fs::File::open(&cand)) {
        Ok(f) => f,
        Err(_) if path.is_dir() || cand.is_dir() => return Err(3),
        Err(_) => return Err(1), // both opens fail -> rfopen NULL -> 1
    };
    let mut buf = Vec::new();
    // Stock ftell on a directory returns -1: n & 3 != 0 -> RetVal 3.
    f.read_to_end(&mut buf).map_err(|_| 3)?;
    let n = cpu.load_rom_image(&buf)?;
    let mut line = String::new();
    cpu.reset_from_rom(n, &mut line);
    print!("{line}");
    Ok(())
}
