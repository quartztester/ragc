//! Port of lvdcMultiply.py --test (wave-2 standalone tool).
//! Stock quirk, do not "fix": lvdcMultiply() computes p but returns the
//! constant 0o777777776, so every parsed input line prints 777777776.
//! The dead computation itself is not ported — it has no observable effect.
//! Unparsable input lines are silently ignored (stock bare except). EOF
//! ends the loop (see NOTES.md about the stock infinite loop / oracle shim).
#![forbid(unsafe_code)]

use lvdcasm_rs::pyfmt::*;
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--test") {
        return;
    }
    println!("Input two 9-digit octals and a binary scale. Prints 9-digit octal product.");
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok();
    for raw in text.lines() {
        print!("> ");
        let fields: Vec<&str> = raw.trim().split_whitespace().collect();
        if fields.len() < 3 {
            continue; // stock IndexError inside try -> pass
        }
        let (v1, v2, b) = match (py_int(fields[0], 8), py_int(fields[1], 8), py_int(fields[2], 10)) {
            (Some(a), Some(c), Some(d)) => (a, c, d),
            _ => continue,
        };
        let _ = (v1, v2, b);
        println!("{}", pyfmt("%09o", &[FmtArg::I(0o777777776)]));
    }
    // stock prints the prompt *before* readline, so EOF costs one more prompt.
    print!("> ");
}
