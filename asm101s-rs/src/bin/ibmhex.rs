//! Byte-exact CLI mirror of `ASM101S/ibmHex.py` __main__.
//! Stock crashes (InvalidOperation/NameError -> traceback) are mirrored as
//! rc=1 after flushing all stdout accumulated so far (Python flushes its
//! block buffer on exit); stderr text is Python-specific and not diffed.
use asm101s_rs::ibmhex::{fmt8x, from_float_ibm, py_float_repr, py_int16, to_float_ibm};

fn emit(out: &mut String, s: &str) {
    out.push_str(s);
    out.push('\n');
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = String::new();
    for parm in &args {
        if parm == "--help" {
            emit(&mut out, "");
            emit(&mut out, "Utility for converting human floating-point numbers to IBM");
            emit(&mut out, "hexadecimal floating-point format and vice-versa. Usage:");
            emit(&mut out, "");
            emit(&mut out, "\tibmHex.py arg1 arg2 arg3 ...");
            emit(&mut out, "");
            emit(&mut out, "The arguments can take any of the forms listed below.");
            emit(&mut out, "");
            emit(&mut out, "--help");
            emit(&mut out, "\tPrints this message.");
            emit(&mut out, "--test");
            emit(&mut out, "\tPrints several examples of conversions");
            emit(&mut out, "number");
            emit(&mut out, "\tConverts a single floating-point from human-readable form");
            emit(&mut out, "\tto IBM hexadecimal floating-point.");
            emit(&mut out, "hex1,hex2");
            emit(&mut out, "\tConverts an IBM hexadecimal floating-point number, expressed");
            emit(&mut out, "\tas a pair of 32-bit hexadecimal numbers, to human-readable");
            emit(&mut out, "\tfloating-point number.");
            emit(&mut out, "--test");
            emit(&mut out, "\tPrints seveveral examples of conversions");
            emit(&mut out, "");
        } else if parm == "--test" {
            // for s in range(-1, 2, 2): for e in range(-10, 11):
            for s in [-1i32, 1] {
                for e in -10..=10i32 {
                    // python: s * 10 ** e  — int when e >= 0, float below
                    let (xstr, fval): (String, Option<f64>) = if e >= 0 {
                        let mut v: i128 = 1;
                        for _ in 0..e {
                            v *= 10;
                        }
                        (format!("{}", (s as i128) * v), None)
                    } else {
                        let f = (s as f64) * 10f64.powi(e);
                        (py_float_repr(f), Some(f))
                    };
                    let x_for_conv = if e >= 0 { xstr.clone() } else { exact_of(fval.unwrap()) };
                    let (msw, lsw) = match to_float_ibm(&x_for_conv, "1") {
                        Some(v) => v,
                        None => crash(&out),
                    };
                    let y = from_float_ibm(msw as i64, lsw as i64);
                    let cell = format!("-> {},{} ->", fmt8x(msw), fmt8x(lsw));
                    emit(&mut out, &format!("{:>15} {} {}", pad15(&xstr), cell, py_float_repr(y)));
                }
            }
        } else if parm.contains(',') {
            let fields: Vec<&str> = parm.split(',').collect();
            if fields.len() != 2 {
                emit(&mut out, &format!("Too many commas in {}.", parm));
                continue;
            }
            let hex1 = py_int16(fields[0]);
            if hex1.is_none() {
                emit(&mut out, &format!("Not hexadecimal: {}", fields[0]));
            }
            let hex2 = py_int16(fields[1]);
            if hex2.is_none() {
                emit(&mut out, &format!("Not hexadecimal: {}", fields[1]));
            }
            let (h1, h2) = match (hex1, hex2) {
                (Some(a), Some(b)) => (a, b),
                _ => crash(&out), // NameError on undefined hex1/hex2
            };
            let f = from_float_ibm(h1, h2);
            let (msw, lsw) = match to_float_ibm(&exact_of(f), "1") {
                Some(v) => v,
                None => crash(&out),
            };
            emit(&mut out, &format!("-> {} -> {},{}", py_float_repr(f), fmt8x(msw), fmt8x(lsw)));
        } else {
            let (msw, lsw) = match to_float_ibm(parm, "1") {
                Some(v) => v,
                None => crash(&out), // Decimal InvalidOperation
            };
            if msw == 0xFF000000 {
                emit(&mut out, "Cannot be converted to IBM hexadecimal floating-point");
            } else {
                let y = from_float_ibm(msw as i64, lsw as i64);
                emit(&mut out, &format!("-> {},{} -> {}", fmt8x(msw), fmt8x(lsw), py_float_repr(y)));
            }
        }
    }
    print!("{}", out);
}

fn crash(flushed: &str) -> ! {
    // stdout was flushed by the interpreter on exit; mirror that, then die.
    print!("{}", flushed);
    std::io::Write::flush(&mut std::io::stdout()).ok();
    eprintln!("stock-mirror: uncaught exception (traceback elided)");
    std::process::exit(1);
}

/// Exact decimal expansion of f64 as `digits*10^exp` string for
/// to_float_ibm's string interface.
fn exact_of(f: f64) -> String {
    let (neg, digits, exp) = asm101s_rs::ibmhex::f64_exact(f);
    let s = if neg { "-" } else { "" };
    if exp == 0 {
        format!("{}{}", s, digits)
    } else {
        format!("{}{}e{}", s, digits, exp)
    }
}

fn pad15(s: &str) -> String {
    let n = s.chars().count();
    if n >= 15 {
        s.to_string()
    } else {
        format!("{}{}", " ".repeat(15 - n), s)
    }
}
