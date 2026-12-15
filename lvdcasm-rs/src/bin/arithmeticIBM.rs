//! Port of arithmeticIBM.py --test/--check (wave-2 standalone tool).
//! Models IBM 7090/7094 (default) or 360 float; unlike arithmetic360 it
//! supports '-', a --check listing cross-check, and a sign complement in
//! ibmToOctal.
#![forbid(unsafe_code)]

use lvdcasm_rs::ibm::{ibm_to_octal, repl_lines, to_ibm, System};
use lvdcasm_rs::pyfmt::*;
use std::io::Read;

fn main() {
    let mut test = false;
    let mut check = false;
    let mut system_type = 7090i64;
    for parm in std::env::args().skip(1) {
        if parm == "--test" {
            test = true;
        } else if parm == "--check" {
            check = true;
        } else if let Some(v) = parm.strip_prefix("--system=") {
            system_type = match v.parse::<i64>() {
                Ok(v) => v,
                Err(_) => std::process::exit(1), // stock int() ValueError traceback
            };
        }
    }
    let sys = match system_type {
        7090 => System { ebase_bits: 1, bias: 128, mant_bits: 27, signed_octal: true },
        360 => System { ebase_bits: 4, bias: 64, mant_bits: 24, signed_octal: true },
        _ => {
            println!("Unknown system type");
            std::process::exit(1);
        }
    };
    println!(
        "{}",
        pyfmt(
            "System type IBM %d.  Exponent base bits %d, bias %d.  Mantissa bits %d.",
            &[FmtArg::I(system_type as i128), FmtArg::I(sys.ebase_bits as i128), FmtArg::I(sys.bias as i128), FmtArg::I(sys.mant_bits as i128)]
        )
    );

    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok();

    // --check: partially-working listing cross-check (stock's own words).
    if check {
        for raw in text.lines() {
            let line = format!("{}\n", raw); // stock readlines keeps \n
            if line.chars().count() < 70 || !line.starts_with(' ') {
                continue;
            }
            let ch: Vec<char> = line.chars().collect();
            if ch[38] != ' ' || ch[48] != ' ' {
                continue;
            }
            let constant_string: String = ch[39..48].iter().collect();
            if !constant_string.chars().all(|c| ('0'..='7').contains(&c)) {
                continue;
            }
            let tail: String = ch[58..].iter().collect();
            let fields: Vec<&str> = tail.trim().split_whitespace().collect();
            if fields.len() < 2 || fields[0] == "OCT" {
                continue;
            }
            let operand = fields[1].to_string();
            // stock splits the operand on "B" for a scale and then IGNORES
            // the scale in ibmToOctal (default 26); transcribed verbatim.
            // The int() on the B-scale is OUTSIDE stock's try -> rc1 crash.
            let parts: Vec<&str> = operand.split('B').collect();
            if parts.len() > 1 && py_int(parts[1], 10).is_none() {
                std::process::exit(1);
            }
            let value = parts[0].to_string();
            if py_float(&value).is_none() {
                continue;
            }
            let octal = ibm_to_octal(&sys, to_ibm(&sys, &value), 26);
            let tag = if octal == constant_string { "Match:   " } else { "Mismatch:" };
            // stock: print(tag, octal, line); line carries its own \n and
            // print adds another, so each hit is followed by a blank line.
            println!("{} {} {}", tag, octal, line);
        }
    }

    if test {
        repl_lines(&sys, true, &text);
    }
}
