//! CLI shim: argv -> yaasm_rs::run -> stdout/stderr/yaASM.bin,
//! exit code. Writes exactly what the stock assembler writes.
#![forbid(unsafe_code)]

use std::io::Write;
use std::os::unix::ffi::OsStringExt;

fn main() {
    let args: Vec<Vec<u8>> = std::env::args_os()
        .skip(1)
        .map(|a| a.into_vec())
        .collect();
    let out = yaasm_rs::run(&args);
    let mut so = std::io::stdout();
    let mut se = std::io::stderr();
    let _ = so.write_all(&out.stdout);
    let _ = se.write_all(&out.stderr);
    let mut rc = out.rc;
    if let Some(bin) = &out.bin {
        if std::fs::File::create("yaASM.bin").and_then(|mut f| f.write_all(bin)).is_err() {
            let _ = se.write_all(b"Error: Cannot create the output file yaASM.bin.\n");
            rc = 1;
        }
    }
    std::process::exit(rc);
}
