//! Python-value semantics shared by the whole port: arbitrary-ish int/float
//! typing (Num), CPython `repr(float)`, `Decimal(...).to_integral_value(
//! ROUND_HALF_UP)` (hround), `int(s, radix)` / `float(s)` parsers, and the
//! runtime `%`-format mini-interpreter (yaASM.py formats lines through
//! runtime format strings, so a compile-time format! cannot be used).
//!
//! shortcut: ints are i128, not arbitrary precision, and int/int division
//! converts through f64; when to upgrade: if a golden ever shows a >2^127
//! constant or a >2^53 division differing from Python's correctly-rounded
//! true division.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Num {
    I(i128),
    F(f64),
}

impl Num {
    pub fn as_f(&self) -> f64 {
        match self {
            Num::I(i) => *i as f64,
            Num::F(f) => *f,
        }
    }
    pub fn is_int(&self) -> bool {
        match self {
            Num::I(_) => true,
            Num::F(f) => f.is_finite() && f.fract() == 0.0,
        }
    }
    /// str()/str(x).upper() call sites use this.
    pub fn py_str(&self) -> String {
        match self {
            Num::I(i) => i.to_string(),
            Num::F(f) => py_float_repr(*f),
        }
    }
    pub fn as_i(&self) -> Option<i128> {
        match self {
            Num::I(i) => Some(*i),
            Num::F(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1.7014118346046923e38 => {
                Some(*f as i128)
            }
            _ => None,
        }
    }
}

fn mix(a: &Num, b: &Num) -> bool {
    matches!(a, Num::F(_)) || matches!(b, Num::F(_))
}

pub fn num_add(a: &Num, b: &Num) -> Num {
    if mix(a, b) {
        Num::F(a.as_f() + b.as_f())
    } else {
        Num::I(a.as_i().unwrap() + b.as_i().unwrap())
    }
}
pub fn num_sub(a: &Num, b: &Num) -> Num {
    if mix(a, b) {
        Num::F(a.as_f() - b.as_f())
    } else {
        Num::I(a.as_i().unwrap() - b.as_i().unwrap())
    }
}
pub fn num_mul(a: &Num, b: &Num) -> Num {
    if mix(a, b) {
        Num::F(a.as_f() * b.as_f())
    } else {
        Num::I(a.as_i().unwrap() * b.as_i().unwrap())
    }
}
/// Python `/` always produces a float.
pub fn num_div(a: &Num, b: &Num) -> Num {
    Num::F(a.as_f() / b.as_f())
}
/// Python `**`: int**int is int unless the exponent is negative.
pub fn num_pow(a: &Num, b: &Num) -> Num {
    match (a, b) {
        (Num::I(base), Num::I(exp)) if *exp >= 0 => match u32::try_from(*exp) {
            Ok(e) => match base.checked_pow(e) {
                Some(v) => Num::I(v),
                None => Num::F((*base as f64).powf(*exp as f64)),
            },
            Err(_) => Num::F((*base as f64).powf(*exp as f64)),
        },
        _ => Num::F(a.as_f().powf(b.as_f())),
    }
}
pub fn num_neg(a: &Num) -> Num {
    match a {
        Num::I(i) => Num::I(-i),
        Num::F(f) => Num::F(-f),
    }
}
/// Python numeric `==` across int/float.
pub fn num_eq(a: &Num, b: &Num) -> bool {
    match (a, b) {
        (Num::I(x), Num::I(y)) => x == y,
        _ => a.as_f() == b.as_f(),
    }
}
pub fn num_lt(a: &Num, b: &Num) -> bool {
    match (a, b) {
        (Num::I(x), Num::I(y)) => x < y,
        _ => a.as_f() < b.as_f(),
    }
}
pub fn num_gt(a: &Num, b: &Num) -> bool {
    match (a, b) {
        (Num::I(x), Num::I(y)) => x > y,
        _ => a.as_f() > b.as_f(),
    }
}

/// CPython repr() of a float (shortest round-trip digits, fixed form when
/// -4 < decpt <= 16, exponent form with 2-digit exponent otherwise).
pub fn py_float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let neg = f.is_sign_negative();
    let af = f.abs();
    // Rust's LowerExp with no precision also yields shortest round-trip
    // digits: e.g. "1.2345e-7".  Digits and exponent match CPython's choice.
    let esc = format!("{:e}", af);
    let (mant, exp) = esc.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();
    // Ryu ties-away vs CPython ties-to-even on exact decimal midpoints.
    // Detect a tie exactly: format the value to 31 significant digits (exact
    // for any f64 needing <=31); if the digits past ryu's shortest length
    // are '5' followed by all zeros, the exact value is the midpoint between
    // the two shortest candidates and CPython prints the even-last-digit one.
    // A no-op for every other value, so wave-1 goldens are unaffected.
    if digits.len() >= 2 {
        let wide = format!("{:.30e}", af);
        let wd: String = wide
            .split('e')
            .next()
            .unwrap()
            .chars()
            .filter(|c| *c != '.')
            .collect();
        let l = digits.len();
        if wd.len() > l && wd.as_bytes()[l] == b'5' && wd.as_bytes()[l + 1..].iter().all(|&c| c == b'0') {
            let last = *digits.as_bytes().last().unwrap();
            if (last - b'0') % 2 == 1 {
                let mut alt: String = digits[..l - 1].into();
                alt.push((last - 1) as char);
                digits = alt;
            }
        }
    }
    let decpt = exp + 1; // value == 0.<digits> * 10^decpt
    let body = if decpt <= -4 || decpt > 16 {
        // exponential form
        let mut s = String::new();
        s.push_str(&digits[..1]);
        if digits.len() > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        let e = decpt - 1;
        let _ = write!(s, "e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
        s
    } else if decpt <= 0 {
        let mut s = String::from("0.");
        for _ in 0..(-decpt) {
            s.push('0');
        }
        s.push_str(&digits);
        s
    } else if (decpt as usize) < digits.len() {
        let mut s = String::new();
        s.push_str(&digits[..decpt as usize]);
        s.push('.');
        s.push_str(&digits[decpt as usize..]);
        s
    } else {
        let mut s = digits.clone();
        for _ in 0..(decpt as usize - digits.len()) {
            s.push('0');
        }
        s.push_str(".0");
        s
    };
    if neg {
        format!("-{}", body)
    } else {
        body
    }
}

/// hround(): Decimal(x).to_integral_value(ROUND_HALF_UP) — half away from
/// zero, exact for decimal strings.  None on parse failure (Python returns
/// None on its bare except).
pub fn hround(x: &HroundIn) -> Option<Num> {
    match x {
        HroundIn::Num(Num::I(i)) => Some(Num::I(*i)),
        HroundIn::Num(Num::F(f)) => {
            if !f.is_finite() {
                return None; // Decimal(inf) raises InvalidOperation
            }
            let t = f.trunc();
            let frac = f - t;
            if frac.abs() >= 0.5 {
                let r = if *f >= 0.0 { t + 1.0 } else { t - 1.0 };
                Some(Num::I(r as i128))
            } else {
                Some(Num::I(t as i128))
            }
        }
        HroundIn::Str(s) => hround_decimal_str(s),
    }
}

pub enum HroundIn<'a> {
    Num(&'a Num),
    Str(&'a str),
}

/// Exact decimal-string half-up rounding, mimicking Decimal(s) +
/// to_integral_value(ROUND_HALF_UP).
fn hround_decimal_str(s: &str) -> Option<Num> {
    let t = s.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if t.is_empty() {
        return None;
    }
    let (mant, exp) = match t.split_once(['e', 'E']) {
        Some((m, e)) => {
            let e: i32 = e.trim().parse().ok()?;
            (m, e)
        }
        None => (t, 0),
    };
    if mant.is_empty() {
        return None;
    }
    let (ip, fp) = match mant.split_once('.') {
        Some((a, b)) => (a, b),
        None => (mant, ""),
    };
    if !ip.chars().all(|c| c.is_ascii_digit()) || !fp.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if ip.is_empty() && fp.is_empty() {
        return None;
    }
    let raw: Vec<u8> = format!("{}{}", ip, fp).bytes().map(|b| b - b'0').collect();
    // Decimal point sits at index ip.len() within raw; exponent shifts it.
    let p = ip.len() as i32 + exp;
    let mut intpart: String = String::new();
    let round_up: bool;
    if p <= 0 || raw.is_empty() {
        // |value| < 1: integer part is 0, first fractional digit decides.
        let first = if (-p) as usize >= raw.len() {
            0
        } else {
            raw[(-p) as usize]
        };
        round_up = first >= 5;
    } else {
        let p = p as usize;
        if p >= raw.len() {
            for d in &raw {
                intpart.push((b'0' + d) as char);
            }
            for _ in 0..(p - raw.len()) {
                intpart.push('0');
            }
            round_up = false;
        } else {
            for d in &raw[..p] {
                intpart.push((b'0' + d) as char);
            }
            round_up = raw[p] >= 5;
        }
    }
    if intpart.is_empty() {
        intpart.push('0');
    }
    let mut val: i128 = intpart.parse().ok()?;
    if round_up {
        val += 1;
    }
    if neg {
        val = -val;
    }
    Some(Num::I(val))
}

/// Python int(string, radix): strips surrounding whitespace, allows sign;
/// underscores permitted between digits (skipped).  None => ValueError.
pub fn py_int(s: &str, radix: u32) -> Option<i128> {
    let t = s.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let mut acc: i128 = 0;
    let mut seen = false;
    let mut prev_underscore = true; // no leading/trailing underscore allowed
    for c in t.chars() {
        if c == '_' {
            if prev_underscore {
                return None;
            }
            prev_underscore = true;
            continue;
        }
        let d = c.to_digit(radix)?;
        acc = acc.checked_mul(radix as i128)?.checked_add(d as i128)?;
        seen = true;
        prev_underscore = false;
    }
    if !seen || prev_underscore {
        return None;
    }
    Some(if neg { -acc } else { acc })
}

/// Python float(string): tolerant of whitespace, leading '+', '.',
/// trailing '.', 'inf'/'Infinity'/'nan'.  None => ValueError.
pub fn py_float(s: &str) -> Option<f64> {
    let t = s.trim().replace('_', "");
    let tl = t.to_lowercase();
    if tl == "inf" || tl == "+inf" || tl == "infinity" || tl == "+infinity" {
        return Some(f64::INFINITY);
    }
    if tl == "-inf" || tl == "-infinity" {
        return Some(f64::NEG_INFINITY);
    }
    if tl == "nan" || tl == "+nan" || tl == "-nan" {
        return Some(f64::NAN);
    }
    if t.is_empty() {
        return None;
    }
    // Normalize ".5" -> "0.5" and "5." -> "5.0" for Rust's stricter parser.
    let (sign, body) = match t.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", t.strip_prefix('+').unwrap_or(&t)),
    };
    if body.is_empty() {
        return None;
    }
    let mut nb = body.to_string();
    if nb.starts_with('.') {
        nb.insert(0, '0');
    }
    if nb.ends_with('.') {
        nb.push('0');
    }
    // "1e" / trailing exponent sign are invalid in both languages.
    if nb.parse::<f64>().is_ok() {
        nb.parse::<f64>().map(|v| if sign.is_empty() { v } else { -v }).ok()
    } else {
        None
    }
}

/// A value that Python's `%` sees.
pub enum FmtArg {
    S(String),
    I(i128),
    F(f64),
}
impl FmtArg {
    pub fn st(s: impl Into<String>) -> FmtArg {
        FmtArg::S(s.into())
    }
}

/// Runtime Python `%`-formatting for the spec subset used by yaASM.py:
/// %[flags][width][.prec]sdiox with flags in "-+ 0", '*' widths, signed
/// octal/dec/hex with CPython's zero-padding-with-sign behavior.
pub fn pyfmt(spec: &str, args: &[FmtArg]) -> String {
    let mut out = String::new();
    let sb: Vec<char> = spec.chars().collect();
    let mut ai = 0usize;
    let mut i = 0usize;
    while i < sb.len() {
        if sb[i] != '%' {
            out.push(sb[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i < sb.len() && sb[i] == '%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut left = false;
        let mut plus = false;
        let mut space = false;
        let mut zero = false;
        let mut alt = false;
        loop {
            match sb.get(i) {
                Some('-') => left = true,
                Some('+') => plus = true,
                Some(' ') => space = true,
                Some('0') => zero = true,
                Some('#') => alt = true,
                _ => break,
            }
            i += 1;
        }
        let star = sb.get(i) == Some(&'*');
        let mut width: usize = 0;
        if star {
            width = match &args[ai] {
                FmtArg::I(v) => (*v).max(0) as usize,
                _ => 0,
            };
            ai += 1;
            i += 1;
        } else {
            while i < sb.len() && sb[i].is_ascii_digit() {
                width = width * 10 + (sb[i] as usize - '0' as usize);
                i += 1;
            }
        }
        let mut prec: Option<usize> = None;
        if sb.get(i) == Some(&'.') {
            i += 1;
            prec = Some(0);
            if sb.get(i) == Some(&'*') {
                prec = Some(match &args[ai] {
                    FmtArg::I(v) => (*v).max(0) as usize,
                    _ => 0,
                });
                ai += 1;
                i += 1;
            } else {
                let mut p = 0usize;
                let mut any = false;
                while i < sb.len() && sb[i].is_ascii_digit() {
                    p = p * 10 + (sb[i] as usize - '0' as usize);
                    any = true;
                    i += 1;
                }
                let _ = any;
                prec = Some(p);
            }
        }
        // skip length modifiers (never used here, harmless)
        while matches!(sb.get(i), Some('l') | Some('h')) {
            i += 1;
        }
        let conv = *sb.get(i).unwrap_or(&'s');
        i += 1;
        let arg = &args[ai];
        ai += 1;
        let body = match conv {
            's' => {
                let raw = match arg {
                    FmtArg::S(s) => s.clone(),
                    FmtArg::I(v) => v.to_string(),
                    FmtArg::F(f) => py_float_repr(*f),
                };
                let raw = match prec {
                    Some(p) => raw.chars().take(p).collect(),
                    None => raw,
                };
                // Python pads strings with spaces only (the '0' flag is
                // ignored for %s); sign flags ignored too.
                let pad = width.saturating_sub(raw.chars().count());
                if left {
                    raw + &" ".repeat(pad)
                } else {
                    " ".repeat(pad) + &raw
                }
            }
            'd' | 'i' | 'o' | 'x' | 'X' => {
                let v: i128 = match arg {
                    FmtArg::I(v) => *v,
                    FmtArg::F(f) => *f as i128, // %d of float raises in py; not reached
                    FmtArg::S(_) => 0,
                };
                let neg = v < 0;
                let digits = if conv == 'o' {
                    format!("{:o}", v.unsigned_abs())
                } else if conv == 'x' || conv == 'X' {
                    let h = format!("{:x}", v.unsigned_abs());
                    if conv == 'X' {
                        h.to_uppercase()
                    } else {
                        h
                    }
                } else {
                    v.unsigned_abs().to_string()
                };
                // Python: precision on int conversions = min digits (0-padded);
                // %.0d of 0 yields "".
                let digits = match prec {
                    Some(p) if digits.is_empty() || digits == "0" && p == 0 => String::new(),
                    Some(p) if digits.chars().count() < p => {
                        "0".repeat(p - digits.chars().count()) + &digits
                    }
                    _ => digits,
                };
                let mut s = String::new();
                if neg {
                    s.push('-');
                } else if plus {
                    s.push('+');
                } else if space {
                    s.push(' ');
                }
                if alt && (conv == 'x' || conv == 'X') && v != 0 {
                    s.push('%');
                }
                let pad = width.saturating_sub(s.chars().count() + digits.chars().count());
                if left {
                    s.push_str(&digits);
                    s.push_str(&" ".repeat(pad));
                } else if zero && !digits.is_empty() {
                    s.push_str(&"0".repeat(pad));
                    s.push_str(&digits);
                } else {
                    s.push_str(&" ".repeat(pad));
                    s.push_str(&digits);
                }
                s
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' => {
                let f = match arg {
                    FmtArg::F(f) => *f,
                    FmtArg::I(v) => *v as f64,
                    FmtArg::S(_) => 0.0,
                };
                let p = prec.unwrap_or(6);
                match conv {
                    'e' | 'E' => format!("{:.*}", p, f),
                    _ => format!("{:.*}", p, f),
                }
            }
            _ => String::new(),
        };
        out.push_str(&body);
    }
    out
}

#[cfg(test)]
mod selfcheck {
    use super::*;

    #[test]
    fn float_repr_matches_cpython_shape() {
        assert_eq!(py_float_repr(1.0), "1.0");
        assert_eq!(py_float_repr(-0.0), "-0.0");
        assert_eq!(py_float_repr(0.5), "0.5");
        assert_eq!(py_float_repr(1e16), "1e+16");
        assert_eq!(py_float_repr(1e-5), "1e-05");
        assert_eq!(py_float_repr(0.0001), "0.0001");
        assert_eq!(py_float_repr(-0.99999999), "-0.99999999");
        assert_eq!(py_float_repr(0.0), "0.0");
        assert_eq!(py_float_repr(2.0 / 3.0), "0.6666666666666666");
        assert_eq!(py_float_repr(f64::INFINITY), "inf");
    }

    #[test]
    fn hround_half_away_from_zero() {
        assert_eq!(hround(&HroundIn::Num(&Num::F(2.5))).unwrap().py_str(), "3");
        assert_eq!(hround(&HroundIn::Num(&Num::F(-2.5))).unwrap().py_str(), "-3");
        assert_eq!(hround(&HroundIn::Num(&Num::F(2.4999999))).unwrap().py_str(), "2");
        assert_eq!(hround(&HroundIn::Str("0.49999999999999999999")).unwrap().py_str(), "0");
        assert_eq!(hround(&HroundIn::Str("0.5")).unwrap().py_str(), "1");
        assert_eq!(hround(&HroundIn::Str("-0.5")).unwrap().py_str(), "-1");
        assert_eq!(hround(&HroundIn::Str("42")).unwrap().py_str(), "42");
        assert_eq!(hround(&HroundIn::Str("1e3")).unwrap().py_str(), "1000");
        assert_eq!(hround(&HroundIn::Num(&Num::F(f64::NAN))), None);
    }

    #[test]
    fn fmt_subsets() {
        assert_eq!(pyfmt("%09o", &[FmtArg::I(42)]), "000000052");
        assert_eq!(pyfmt("%09o", &[FmtArg::I(-2)]), "-00000002");
        assert_eq!(pyfmt("%o", &[FmtArg::I(-1)]), "-1");
        assert_eq!(pyfmt("%-9s", &[FmtArg::st("ABC")]), "ABC      ");
        assert_eq!(pyfmt("%9s", &[FmtArg::st("ABC")]), "      ABC");
        assert_eq!(pyfmt("%1s", &[FmtArg::st("")]), " "); // Python pads to width
        assert_eq!(pyfmt("   %2s ", &[FmtArg::st("3")]), "    3 ");
        assert_eq!(pyfmt("%*s", &[FmtArg::I(3), FmtArg::st("x")]), "  x");
        assert_eq!(pyfmt("%03o %o %02o", &[FmtArg::I(8), FmtArg::I(1), FmtArg::I(15)]), "010 1 17");
        assert_eq!(pyfmt("%03s", &[FmtArg::st("7")]), "  7");
    }

    #[test]
    fn int_float_parse() {
        assert_eq!(py_int("17", 8), Some(15));
        assert_eq!(py_int("  77 ", 8), Some(63));
        assert_eq!(py_int("8", 8), None);
        assert_eq!(py_int("", 8), None);
        assert_eq!(py_int("0", 8), Some(0));
        assert_eq!(py_float(" 3.25 "), Some(3.25));
        assert_eq!(py_float("+.5"), Some(0.5));
        assert_eq!(py_float("1."), Some(1.0));
        assert_eq!(py_float("1e3"), Some(1000.0));
        assert_eq!(py_float("abc"), None);
    }

    #[test]
    fn pynum_typing() {
        assert_eq!(num_div(&Num::I(1), &Num::I(2)), Num::F(0.5));
        assert_eq!(num_mul(&Num::I(2), &Num::I(3)), Num::I(6));
        assert_eq!(num_pow(&Num::I(2), &Num::I(8)), Num::I(256));
        assert_eq!(num_pow(&Num::I(2), &Num::I(-1)), Num::F(0.5));
        assert!(num_eq(&Num::I(1), &Num::F(1.0)));
        assert_eq!(Num::F(1.0).py_str(), "1.0"); // str(1.0) == '1.0'
    }
}
