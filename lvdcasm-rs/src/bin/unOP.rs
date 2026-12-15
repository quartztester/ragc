//! Port of unOP.py (standalone dev tool, wave 2): parse an LVDC assembled
//! syllable given in octal on stdin into its fields. EOF ends the loop
//! (stock loops over `for line in sys.stdin` which ends at EOF identically).
#![forbid(unsafe_code)]

use lvdcasm_rs::pyfmt::*;

const INSTRUCTIONS: [&str; 16] = [
    "HOP", "MPY", "SUB", "DIV", "TNZ", "MPH", "AND", "ADD", "TRA", "XOR", "PIO", "STO", "TMI",
    "RSU", "", "CLA",
];

use std::io::BufRead;

fn main() {
    println!("For syllable 1 (left-hand column in assembly listings), enter a 5-digit");
    println!("octal number.  For syllable 0 (right-hand column), enter a space");
    println!("character followed by a 5-digit octal number.  Only one value can be");
    println!("input per line!  Hit control-C to exit.");
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        // shortcut: Python bigint inputs beyond i128 diverge; listings are
        // 5-6 digit octals. Upgrade if ever fed huge values.
        let syllable: i128 = if line.starts_with(' ') {
            match py_int(&line[1..], 8) {
                Some(v) => {
                    println!("Syllable 0 (right) detected.");
                    v
                }
                None => {
                    println!("Unrecognized input, try again.");
                    continue;
                }
            }
        } else {
            match py_int(&line, 8) {
                Some(v) => {
                    println!("Syllable 1 (left) detected.");
                    v >> 1
                }
                None => {
                    println!("Unrecognized input, try again.");
                    continue;
                }
            }
        };
        let syllable_1 = syllable >> 1;
        let op = syllable_1 & 0x0F;
        if op == 0o16 {
            if (syllable & 32) == 0 {
                let dm = (syllable >> 7) & 3;
                let ds = (syllable >> 10) & 15;
                println!("{}", pyfmt("CDS %o,%02o", &[FmtArg::I(dm), FmtArg::I(ds)]));
            } else if (syllable & 0o10000) == 0 {
                let address = (syllable >> 6) & 0o63;
                match address {
                    0 => println!("SHL 0"),
                    1 => println!("SHR 1"),
                    2 => println!("SHR 2"),
                    16 => println!("SHL 1"),
                    32 => println!("SHL 2"),
                    _ => println!("{}", pyfmt("SHF %03o", &[FmtArg::I(address)])),
                }
            } else {
                let left = (syllable >> 11) & 3;
                let middle = (syllable >> 10) & 1;
                let right = (syllable >> 6) & 15;
                println!(
                    "{}",
                    pyfmt("EXM %o,%o,%02o", &[FmtArg::I(left), FmtArg::I(middle), FmtArg::I(right)])
                );
            }
        } else {
            let a9 = (syllable_1 >> 4) & 0x01;
            let a8_1 = (syllable_1 >> 5) & 0xFF;
            let instruction = INSTRUCTIONS[op as usize]; // op & 0x0F is always 0..15
            let address = ((syllable >> 6) & 0xFF) | ((syllable << 3) & 0x100);
            print!("{}", pyfmt("%03o %o %02o   ", &[FmtArg::I(a8_1), FmtArg::I(a9), FmtArg::I(op)]));
            println!("{}", pyfmt("%s %03o", &[FmtArg::st(instruction), FmtArg::I(address)]));
        }
    }
}
