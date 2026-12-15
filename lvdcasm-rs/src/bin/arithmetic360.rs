//! Port of arithmetic360.py --test (wave-2 standalone tool): model of IBM
//! 360 single-precision floating point for LVDC constant rounding studies.
//! 360 has no --check mode and no '-' operator (stock quirk preserved).
#![forbid(unsafe_code)]

use lvdcasm_rs::ibm::{repl_lines, IBM360};
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--test") {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).ok();
        repl_lines(&IBM360, false, &text);
    }
}
