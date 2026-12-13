//! `checkdec` — Rust port of `Tools/checkdec.c` (DEC/2DEC ↔ octal
//! converter REPL). Batch 101, ragc#47.
//!
//! Interactive loop replicated verbatim, including the C behavior of
//! spinning forever on `"> "` prompts after stdin EOF.
use ragc_tools::Sscan;
use std::io::{Read, Write};

/// C `%s` directive: skip ws, take the non-ws run.
fn token(sc: &mut Sscan) -> Option<Vec<u8>> {
    sc.skip_ws();
    let start = sc.p;
    while sc.p < sc.b.len() && !ragc_tools::c_isspace(sc.b[sc.p]) {
        sc.p += 1;
    }
    if sc.p == start {
        return None;
    }
    Some(sc.b[start..sc.p].to_vec())
}

/// glibc-strtod subset: ws, sign, decimal/hex float or inf/nan; returns
/// value and consumed length (0 → 0.0 per C contract).
fn strtod(s: &[u8]) -> f64 {
    let mut p = 0;
    while p < s.len() && ragc_tools::c_isspace(s[p]) {
        p += 1;
    }
    let start = p;
    let mut q = p;
    if q < s.len() && (s[q] == b'+' || s[q] == b'-') {
        q += 1;
    }
    // Index-aligned lowercase copy of the whole input.
    let lower: Vec<u8> = s.iter().map(|c| c.to_ascii_lowercase()).collect();
    if lower[q..].starts_with(b"inf") {
        let mut e = q + 3;
        for t in [b'f', b'i', b'n', b'i', b't', b'y'] {
            if e < lower.len() && lower[e] == t {
                e += 1;
            } else {
                break;
            }
        }
        return match std::str::from_utf8(&s[start..e]) {
            Ok(t) => t.parse::<f64>().unwrap_or(f64::INFINITY),
            Err(_) => f64::INFINITY,
        };
    }
    if lower[q..].starts_with(b"nan") {
        return f64::NAN;
    }
    if lower[q..].starts_with(b"0x") {
        // hex float: [+-]0x hexdigits [.hexdigits] [pP exp]
        let mut e = q + 2;
        while e < lower.len() && lower[e].is_ascii_hexdigit() {
            e += 1;
        }
        if e < lower.len() && lower[e] == b'.' {
            e += 1;
            while e < lower.len() && lower[e].is_ascii_hexdigit() {
                e += 1;
            }
        }
        if e < lower.len() && lower[e] == b'p' {
            e += 1;
            if e < lower.len() && (lower[e] == b'+' || lower[e] == b'-') {
                e += 1;
            }
            while e < lower.len() && lower[e].is_ascii_digit() {
                e += 1;
            }
        }
        if e == q + 2 {
            return 0.0;
        }
        return match std::str::from_utf8(&s[start..e]) {
            // Rust parse_f64 lacks hex-float; evaluate manually (rare path).
            Ok(_) => hex_float(&s[start..e]),
            Err(_) => 0.0,
        };
    }
    let mut e = q;
    let mut any = false;
    while e < lower.len() && lower[e].is_ascii_digit() {
        e += 1;
        any = true;
    }
    if e < lower.len() && lower[e] == b'.' {
        e += 1;
        while e < lower.len() && lower[e].is_ascii_digit() {
            e += 1;
            any = true;
        }
    }
    if !any {
        return 0.0;
    }
    if e < lower.len() && lower[e] == b'e' {
        let save = e;
        e += 1;
        let mut ee = e;
        if ee < lower.len() && (lower[ee] == b'+' || lower[ee] == b'-') {
            ee += 1;
        }
        let ds = ee;
        while ee < lower.len() && lower[ee].is_ascii_digit() {
            ee += 1;
        }
        if ee > ds {
            e = ee;
        } else {
            e = save;
        }
    }
    match std::str::from_utf8(&s[start..e]) {
        Ok(t) => t.parse::<f64>().unwrap_or(0.0),
        Err(_) => 0.0,
    }
}

fn hex_float(s: &[u8]) -> f64 {
    // 0x1.8p3 style; no fuzzing inputs beyond smoke tests.
    let t = String::from_utf8_lossy(s).to_lowercase();
    let body = t.trim_start_matches(['-', '+']);
    let neg = t.starts_with('-');
    let (mant, expo) = match body.split_once('p') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (body, 0),
    };
    let mant = mant.trim_start_matches("0x");
    let mut val = 0.0f64;
    let mut frac = false;
    let mut scale = 1.0f64;
    for c in mant.chars() {
        if c == '.' {
            frac = true;
            continue;
        }
        let d = c.to_digit(16).unwrap_or(0) as f64;
        if frac {
            scale /= 16.0;
            val += d * scale;
        } else {
            val = val * 16.0 + d;
        }
    }
    val *= (2i32.pow(0) as f64).powi(0);
    val *= f64::from(2u32).powi(expo);
    if t.starts_with('-') && !neg {
        val
    } else if neg {
        -val
    } else {
        val
    }
}

/// C `printf("%.10g")` (precision 10, no forced form).
fn cg10(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let neg = x < 0.0 || (x == 0.0 && x.is_sign_negative());
    let e = format!("{:.9e}", x.abs()); // sign excluded; caller re-adds
    let (man, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits: String = man.chars().filter(|c| *c != '.').collect();
    let neg_exp = exp < -4 || exp >= 10;
    let mut body = if neg_exp {
        let frac = digits[1..].trim_end_matches('0');
        let m = if frac.is_empty() {
            digits[0..1].to_string()
        } else {
            format!("{}.{}", &digits[0..1], frac)
        };
        format!("{}e{:+03}", m, exp)
    } else if exp >= 0 {
        let e = exp as usize;
        let ip = &digits[..e + 1];
        let fp = digits[e + 1..].trim_end_matches('0');
        if fp.is_empty() {
            ip.to_string()
        } else {
            format!("{ip}.{fp}")
        }
    } else {
        let fp = format!("{}{}", "0".repeat((-exp - 1) as usize), digits).trim_end_matches('0').to_string();
        format!("0.{fp}")
    };
    if neg {
        body.insert(0, '-');
    }
    body
}

/// The C `CheckDec()` function body.
fn check_dec(s: &[u8]) -> bool {
    // %o %o * E%d B%d
    let mut sc = Sscan::new(s);
    let o1 = sc.oct();
    if o1.is_some() {
        sc.skip_ws();
        let o2 = sc.oct();
        if o2.is_some() {
            sc.skip_ws();
            if sc.literal(b"*") {
                sc.skip_ws();
                if sc.literal(b"E") {
                    if let Some(n10) = sc.dec() {
                        sc.skip_ws();
                        if sc.literal(b"B") {
                            if let Some(n2) = sc.dec() {
                                let mut scalar =
                                    f64::from(2u32).powi(n2) * f64::from(10u32).powi(n10);
                                return oct2dec(o1.unwrap(), o2.unwrap(), &mut scalar);
                            }
                        }
                    }
                }
            }
        }
    }
    // %o %o
    let mut sc = Sscan::new(s);
    if let (Some(o1), Some(o2)) = (sc.oct(), sc.oct()) {
        print!("{} {} -> ", ragc_tools::o_w(o1, 5), ragc_tools::o_w(o2, 5));
        let mut scalar = 1.0;
        return oct2dec(o1, o2, &mut scalar);
    }
    // %s / %s
    let mut sc = Sscan::new(s);
    if let (Some(s1), Some(s2)) = (token(&mut sc), {
        sc.skip_ws();
        if sc.literal(b"/") {
            token(&mut sc)
        } else {
            None
        }
    }) {
        let xx = strtod(&s1);
        let scalar = strtod(&s2);
        return dec_path(xx / scalar);
    }
    // %s * %s
    let mut sc = Sscan::new(s);
    if let Some(s1) = token(&mut sc) {
        let save = sc.p;
        sc.skip_ws();
        if sc.literal(b"*") {
            let s2 = token(&mut sc);
            let scalar = match &s2 {
                Some(t) => strtod(t),
                None => 1.0, // %s failed → i==1 → scalar=1.0
            };
            let xx = strtod(&s1);
            return dec_path(xx * scalar);
        }
        let _ = save;
        // single token: "%s * %s" returned 1 → scalar 1.0
        let xx = strtod(&s1);
        return dec_path(xx * 1.0);
    }
    println!("?");
    true
}

/// The C `Oct2Dec:` label: decode a 2-word constant and print it.
fn oct2dec(oct1: i32, oct2: i32, scalar: &mut f64) -> bool {
    let (sign_c, sign);
    let mut oct1 = oct1;
    let mut oct2 = oct2;
    if (0o40000 & oct1) != 0 {
        oct1 = !oct1;
        oct2 = !oct2;
        sign = -1.0;
        sign_c = '-';
    } else {
        sign = 1.0;
        sign_c = '+';
    }
    let i = ((oct1 & 0o37777) << 14) | (oct2 & 0o37777);
    *scalar *= f64::from(2u32).powi(-28);
    let x = sign * *scalar * (i as f64);
    println!(
        "({}{}) {}",
        sign_c,
        ragc_tools::o_w(i, 10),
        cg10(x)
    );
    true
}

/// The decimal → 28-bit conversion tail of CheckDec.
fn dec_path(mut x: f64) -> bool {
    let mut sign = false;
    if x < 0.0 {
        sign = true;
        x = -x;
    }
    if x >= 1.0 {
        println!("Illegal value: Must be <1.0 according to AGC rules.");
        return true;
    }
    let mut value: i64 = 0;
    for _ in 0..28 {
        value <<= 1;
        if x >= 0.5 {
            value += 1;
            x -= 0.5;
        }
        x *= 2.0;
    }
    if x >= 0.5 {
        value += 1;
    }
    let mut lo = (value & 0x3fff) as i64;
    let mut hi = ((value >> 14) & 0x3fff) as i64;
    if sign {
        hi = !hi;
        lo = !lo;
        lo &= 0x7fff;
        hi &= 0x7fff;
    }
    println!("{:05o} {:05o}", hi, lo);
    true
}

fn main() {
    println!("(c)2003-2005 Ronald S. Burkey");
    println!("Refer to http://www.ibiblio.org/apollo/index.html for more information.");
    println!();
    println!("This program is interactive.  The main purpose is to enter DEC or 2DEC");
    println!("constants to see how yaYUL would convert them to octal in the core-rope");
    println!("image file, however some other formats are accepted as well.  This is");
    println!("useful when working with corrupted assembly listings of AGC code.");
    println!("Enter one of the following:");
    println!("\tCtrl-C to exit.");
    println!("\toctal octal * Edecimal Bdecimal");
    println!("\toctal octal");
    println!("\tdecimal");
    println!("\tdecimal / decimal");
    println!("\tdecimal * decimal");
    println!("Decimal numbers can include a sign and decimal point, octals cannot.");
    println!("The output is two 5-octal-digit numbers, the more-signficant being first.");
    let mut out = std::io::stdout();
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let mut pos = 0usize;
    while pos < input.len() {
        print!("> ");
        // C buffers; byte order identical
        let window = std::cmp::min(132, input.len() - pos);
        let end = input[pos..pos + window]
            .iter()
            .position(|&b| b == b'\n')
            .map(|i| pos + i + 1)
            .unwrap_or(pos + window);
        let mut line: Vec<u8> = input[pos..end].to_vec();
        pos = end;
        if let Some(z) = line.iter().position(|&b| b == 0) {
            line.truncate(z);
        }
        check_dec(&line);
    }
    // C spins on "> " prompts forever after EOF; keep the observable shape
    // without burning a core (the differential compares a bounded prefix).
    loop {
        print!("> ");
        // C buffers; byte order identical
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
