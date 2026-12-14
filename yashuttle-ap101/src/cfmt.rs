//! The C printf subsets stock ap101.c uses that Rust does not format
//! identically. Everything else (`%05x`, `%.1f`, `%-9ld`, …) maps 1:1 onto
//! Rust `format!` and is written inline at the call site.

/// C `printf("%g", x)` (precision 6) for the values reachable here:
/// finite only (snapshot times come from atof of ASCII decimals).
/// shortcut: no inf/nan/hex-float handling; stock %g only ever sees
/// snapshot-file time values, all finite by construction.
pub fn g(x: f64) -> String {
    if x == 0.0 {
        // C prints "-0" for negative zero.
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let neg = x < 0.0;
    let ax = x.abs();
    // %.5e is the 6-significant-digit rounding %g uses; its exponent is
    // already the rounded exponent, so the style test can't be fooled by a
    // carry (e.g. 0.9999999 -> "1e0").
    let sci = format!("{:.5e}", ax);
    let (mant, expo) = sci.split_once('e').expect("rust {:e} shape");
    let y: i32 = expo.parse().expect("rust {:e} exponent");
    let body = if (-4..=5).contains(&y) {
        // fixed style, precision 5 - y, then strip trailing zeros + dot
        let mut s = format!("{:.*}", (5 - y).max(0) as usize, ax);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        s
    } else {
        // scientific style, mantissa zeros stripped, e+NN (>=2 digits)
        let mut m = mant.to_string();
        if m.contains('.') {
            while m.ends_with('0') {
                m.pop();
            }
            if m.ends_with('.') {
                m.pop();
            }
        }
        format!("{}e{:+03}", m, y)
    };
    format!("{}{}", if neg { "-" } else { "" }, body)
}

#[cfg(test)]
mod tests {
    use super::g;

    #[test]
    fn c_g_matches_c99_g_style() {
        // pinned against the stock probe's snapshot filenames + hand checks
        assert_eq!(g(0.0), "0");
        assert_eq!(g(-0.0), "-0");
        assert_eq!(g(0.0002), "0.0002");
        assert_eq!(g(0.0004), "0.0004");
        assert_eq!(g(1.5), "1.5");
        assert_eq!(g(2.0), "2");
        assert_eq!(g(0.0001), "0.0001"); // Y=-4: fixed
        assert_eq!(g(0.00001), "1e-05"); // Y=-5: scientific
        assert_eq!(g(999999.0), "999999");
        assert_eq!(g(1000000.0), "1e+06");
        assert_eq!(g(123456.7), "123457"); // rounds to 6 sig digits
        assert_eq!(g(-0.0002), "-0.0002");
        assert_eq!(g(0.9999999), "1"); // carry into style/fixed boundary
    }
}
