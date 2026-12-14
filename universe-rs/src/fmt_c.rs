//! C `printf` float formatting replicas (glibc semantics, correctly-rounded
//! decimal conversion — matches glibc `%E`/`%.Nf` digit-for-digit).

/// glibc `%+.6E` for finite doubles: sign always shown, one leading
/// mantissa digit, 6 fraction digits, `E`, signed exponent, min 2 digits.
/// Rust's `{:.6E}` yields e.g. `-8.764592E-2` (unsigned, unpadded exponent).
pub fn pct_le(v: f64) -> String {
    let a = format!("{:.6E}", v);
    let (mant, exp) = a.split_once('E').expect("rustfmt E form");
    let neg_e = exp.starts_with('-');
    let e: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let mant = mant.trim_start_matches(['-', '+']);
    format!(
        "{}{}E{}{:02}",
        if neg { '-' } else { '+' },
        mant,
        if neg_e { '-' } else { '+' },
        e.abs()
    )
}

/// glibc `%.2f` (no forced sign); field width handled by callers.
pub fn pct_2f(v: f64) -> String {
    format!("{:.2}", v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e_form_matches_glibc_samples() {
        // Samples captured from the stock C oracle.
        assert_eq!(pct_le(4.217934623969971e9), "+4.217935E+09");
        assert_eq!(pct_le(-3.027677e4), "-3.027677E+04");
        assert_eq!(pct_le(-8.7645920123e-02), "-8.764592E-02");
        assert_eq!(pct_le(0.0), "+0.000000E+00");
        assert_eq!(pct_le(1e-100), "+1.000000E-100"); // 3-digit exponent
        assert_eq!(pct_le(-0.0), "-0.000000E+00");
    }
}
