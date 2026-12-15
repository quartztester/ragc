#![forbid(unsafe_code)]
//! yaHALMAT2 CLI (Rust port, H4 tier). Runs the ported dispatch; the
//! single-program hand-off executes through the H3 interpreter tier
//! (#48 row 15); linked-archive/@list and --debug runs keep the seam.

use std::io::{IsTerminal, Read, Write};
use yashuttle_halmat_cli::cli::{run, Outcome};
use yashuttle_halmat_loader::interp::Interp;

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let stdout_tty = std::io::stdout().is_terminal();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let mut err = std::io::stderr();
    let rc = match run(&argv, stdout_tty, &mut out, &mut err) {
        Outcome::Exit(rc) => rc,
        Outcome::Execute(plan) => match (&plan.program, plan.args.debug_mode) {
            (Some(prog), false) => {
                let mut it = Interp::new(prog, plan.literals.as_ref(), plan.symtab.as_ref());
                // Stock READ device 5 is stdin; read-to-EOF up front
                // (interactive tty READs are the documented limit here).
                let mut sin = Vec::new();
                let _ = std::io::stdin().read_to_end(&mut sin);
                it.set_stdin(sin);
                for r in &plan.args.raf_maps {
                    // shortcut: set_raf models stock's single RAF channel.
                    it.set_raf(r.record_size, std::path::Path::new(&r.path));
                }
                let rc = it.run();
                let _ = out.write_all(&it.out);
                let _ = err.write_all(&it.stderr_bytes);
                rc
            }
            _ => {
                // shortcut: linked-archive/@list and --debug (debug_run
                // REPL) execution — upgrade when the H3 tier wires these.
                let _ = writeln!(
                    err,
                    "yaHALMAT2: execution of '{}' awaits the H3 interpreter tier (#48 row 15)",
                    plan.args.path
                );
                2
            }
        },
    };
    let _ = out.flush();
    std::process::exit(rc);
}
