//! Function-surface mirror of oracle/fnprobe.py (stock ibmHex functions).
use asm101s_rs::ibmhex::{from_float_ibm, py_float_repr, round_float_ibm_short, to_float_ibm};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let fnname = &a[0];
    let args = &a[1..];
    match fnname.as_str() {
        "tof" => {
            let scale = args.get(1).cloned().unwrap_or_else(|| "1".to_string());
            match to_float_ibm(&args[0], &scale) {
                Some((msw, lsw)) => println!("{:08X} {:08X}", msw, lsw),
                None => std::process::exit(1),
            }
        }
        "rshort" => {
            let msw = u32::from_str_radix(trim_hex(&args[0]), 16).unwrap();
            let lsw = u32::from_str_radix(trim_hex(&args[1]), 16).unwrap();
            println!("{:08X}", round_float_ibm_short(msw, lsw));
        }
        "fromf" => {
            let msw = i64::from_str_radix(trim_hex(&args[0]), 16).unwrap();
            let lsw = i64::from_str_radix(trim_hex(&args[1]), 16).unwrap();
            println!("{}", py_float_repr(from_float_ibm(msw, lsw)));
        }
        "dbg" => {
            // stage dump for differential surgery (not golden-diffed)
            let scale = args.get(1).cloned().unwrap_or_else(|| "1".to_string());
            let a = asm101s_rs::ibmhex::parse_decimal_exact(&args[0]).unwrap();
            let b = asm101s_rs::ibmhex::parse_decimal_exact(&scale).unwrap();
            eprintln!("a={:?} b={:?}", a, b);
            match to_float_ibm(&args[0], &scale) {
                Some(v) => println!("{:08X} {:08X}", v.0, v.1),
                None => std::process::exit(1),
            }
        }
        _ => {
            println!("unknown fn {}", fnname);
            std::process::exit(2);
        }
    }
}

fn trim_hex(s: &str) -> &str {
    let s = s.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        &s[2..]
    } else {
        s
    }
}
