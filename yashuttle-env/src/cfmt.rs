//! C `printf("%g")` (default precision 6) — needed for the rtpacer rate
//! change notice (`rate %g -> %g`). Fixed-precision fields (`%.2f` etc.)
//! need no helper: Rust's `{:.N}` rounds half-to-even exactly like glibc
//! (pinned by the report-line goldens).

/// `printf("%g", v)` with glibc's default precision 6.
pub fn g(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf".into() } else { "inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // Round to 6 significant digits via {:.5e} (correctly rounded,
    // half-even — glibc's rule too), then pick %g's two output forms.
    let es = format!("{:.5e}", v); // e.g. "-1.23457e6"
    let (sign, digits, exp) = split_exp(&es);
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if exp < -4 || exp >= 6 {
        let tail = if digits.len() > 1 { format!(".{}", &digits[1..]) } else { String::new() };
        format!("{sign}{}{tail}e{:+03}", &digits[0..1], exp)
    } else if exp < 0 {
        format!("{sign}0.{}{}", "0".repeat((-exp - 1) as usize), digits)
    } else if (exp as usize) + 1 >= digits.len() {
        format!("{sign}{}{}", digits, "0".repeat(exp as usize + 1 - digits.len()))
    } else {
        let k = exp as usize + 1;
        format!("{sign}{}.{}", &digits[..k], &digits[k..])
    }
}

/// Split `format!("{:.5e}", v)` into (sign prefix, 6 mantissa digits, decimal exponent).
fn split_exp(es: &str) -> (String, String, i32) {
    let (sign, rest) = match es.strip_prefix('-') {
        Some(r) => ("-".to_string(), r),
        None => (String::new(), es),
    };
    let (mant, exp) = rest.split_once('e').unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    (sign, digits, exp.parse().unwrap())
}
