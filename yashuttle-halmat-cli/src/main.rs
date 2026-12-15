#![forbid(unsafe_code)]
//! yaHALMAT2 CLI (Rust port, H4 tier). Runs the ported dispatch; the
//! execution hand-off itself prints an honest diagnostic until the H3
//! executor tier lands (#48 row 15).

use std::io::{IsTerminal, Write};
use yashuttle_halmat_cli::cli::{run, Outcome};

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let stdout_tty = std::io::stdout().is_terminal();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let mut err = std::io::stderr();
    let rc = match run(&argv, stdout_tty, &mut out, &mut err) {
        Outcome::Exit(rc) => rc,
        Outcome::Execute(plan) => {
            // shortcut: executor seam — upgrade when the H3 interp tier
            // wires interp_run(&plan) here.
            let _ = writeln!(
                err,
                "yaHALMAT2: execution of '{}' awaits the H3 interpreter tier (#48 row 15)",
                plan.args.path
            );
            2
        }
    };
    let _ = out.flush();
    std::process::exit(rc);
}
