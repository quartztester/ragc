//! C-lexical `strtod` / `scanf("%lf")` prefix parsing (the semantics the
//! stock rtpacer knobs and `fscanf(f, "%lf")` on the rate file are written
//! against; Rust's `f64::from_str` accepts/rejects a different set).

/// Scan the longest C `strtod`-valid float prefix of `buf` at `i`
/// (leading ASCII whitespace skipped, like `strtod` and `scanf("%lf")`).
/// Returns `(value, index-after-parse)` or `None` when no prefix parses.
pub fn scan_f64(buf: &[u8], mut i: usize) -> Option<(f64, usize)> {
    while i < buf.len() && (buf[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let neg = match buf.get(i) {
        Some(b'+') => { i += 1; false }
        Some(b'-') => { i += 1; true }
        _ => false,
    };
    let sign = if neg { -1.0 } else { 1.0 };
    let rest = &buf[i..];
    // inf / infinity / nan, case-insensitive (glibc strtod).
    // shortcut: bare `nan` only — nan(payload) is never a knob value here.
    if starts_ci(rest, b"inf") {
        let len = if starts_ci(&rest[(3.min(rest.len()))..], b"inity") { 8 } else { 3 };
        return Some((sign * f64::INFINITY, i + len));
    }
    if starts_ci(rest, b"nan") {
        return Some((f64::NAN, i + 3));
    }
    // Hex float 0x<hex>[.hex][p±dec]: glibc strtod accepts it (p optional,
    // "0x10" == 16) and glibc scanf("%lf") reads it too — both pinned by
    // the probe goldens, so the Rust side must match whichever glibc does.
    if starts_ci(rest, b"0x") {
        let mut j = i + 2;
        let mut mant: u128 = 0;
        let mut sticky = false;
        let mut digits = 0usize;
        let mut frac_digits = 0usize;
        let mut frac = false;
        loop {
            if j < buf.len() {
                if buf[j] == b'.' && !frac {
                    frac = true;
                    j += 1;
                    continue;
                }
                if let Some(d) = (buf[j] as char).to_digit(16) {
                    sticky |= mant >> 124 != 0; // top 4 bits fall off on *16
                    mant = mant.wrapping_mul(16).wrapping_add(d as u128);
                    digits += 1;
                    if frac {
                        frac_digits += 1;
                    }
                    j += 1;
                    continue;
                }
            }
            break;
        }
        if digits == 0 {
            return None;
        }
        let mut e2 = -4 * frac_digits as i32;
        if j < buf.len() && (buf[j] | 0x20) == b'p' {
            let mut k = j + 1;
            let psign: i32 = match buf.get(k) {
                Some(b'+') => { k += 1; 1 }
                Some(b'-') => { k += 1; -1 }
                _ => 1,
            };
            let mut pe: i32 = 0;
            let mut pd = 0;
            while k < buf.len() {
                match (buf[k] as char).to_digit(10) {
                    Some(d) => { pe = (pe * 10 + d as i32).min(1 << 20); pd += 1; k += 1; }
                    None => break,
                }
            }
            if pd > 0 {
                e2 += psign * pe;
                j = k;
            }
            // pd == 0: "0x1p" — glibc backtracks, the 'p' is not consumed
            // and contributes nothing; digits before it stand.
        }
        return Some((sign * scale_u128(mant, sticky, e2), j));
    }
    // Decimal: digits[.digits] | .digits (>=1 digit total), optional e±digits
    // with >=1 digit (glibc backtracks past a dangling 'e').
    let start = i;
    let mut j = i;
    while j < buf.len() && (buf[j] as char).is_ascii_digit() { j += 1; }
    let mut int_digits = j - i;
    if j < buf.len() && buf[j] == b'.' {
        let mut k = j + 1;
        while k < buf.len() && (buf[k] as char).is_ascii_digit() { k += 1; }
        if int_digits + (k - j - 1) > 0 {
            int_digits += k - j - 1;
            j = k;
        }
    }
    if int_digits == 0 {
        return None;
    }
    let mut end = j;
    if j < buf.len() && (buf[j] | 0x20) == b'e' {
        let mut k = j + 1;
        if matches!(buf.get(k), Some(b'+') | Some(b'-')) { k += 1; }
        let mut ed = 0;
        while k < buf.len() && (buf[k] as char).is_ascii_digit() { k += 1; ed += 1; }
        if ed > 0 { end = k; }
    }
    let span = std::str::from_utf8(&buf[start..end]).ok()?;
    // Decimal spans parse identically in from_str (correctly rounded).
    // Out-of-range is the one divergence: glibc strtod returns inf/0 with
    // ERANGE, Rust from_str errors with no inspectable kind — decide by
    // decimal-exponent bounds instead (309/325 are the f64 extremes).
    let v: f64 = match span.parse() {
        Ok(v) => v,
        Err(_) => match dec_exp(span) {
            Some(x) if x >= 309 => f64::INFINITY,
            Some(x) if x <= -325 => 0.0,
            _ => return None,
        },
    };
    Some((sign * v, end))
}

/// Decimal exponent (position of the first significant digit) of a
/// signless strtod span; `None` if it has no significant digit.
fn dec_exp(span: &str) -> Option<i32> {
    let (mant, exp) = match span.split_once(['e', 'E']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (span, 0),
    };
    let bytes = mant.as_bytes();
    let dot = bytes.iter().position(|c| *c == b'.').unwrap_or(bytes.len());
    let int_part = &bytes[..dot];
    let lead = int_part.iter().take_while(|c| **c == b'0').count();
    let int_digits = (int_part.len() - lead) as i32;
    if int_digits > 0 {
        return Some(exp + int_digits - 1);
    }
    let frac = &bytes[dot + 1..];
    let lz = frac.iter().take_while(|c| **c == b'0').count() as i32;
    if frac.len() as i32 > lz {
        Some(exp - lz - 1)
    } else {
        None // "0", "0.0", "0.0e5": no significant digit
    }
}

/// `strtod` where the WHOLE string must parse (glibc: `end != NULL &&
/// *end == '\0'` — leading whitespace fine, trailing junk or space fails).
pub fn strtod_full(s: &str) -> Option<f64> {
    let (v, end) = scan_f64(s.as_bytes(), 0)?;
    (end == s.len()).then_some(v)
}

/// `fscanf(f, "%lf", &v)` prefix semantics: `None` = the `fscanf` return
/// was not 1 (no valid prefix).
pub fn fscanf_f64(buf: &[u8]) -> Option<f64> {
    scan_f64(buf, 0).map(|(v, _)| v)
}

fn starts_ci(rest: &[u8], pat: &[u8]) -> bool {
    rest.len() >= pat.len()
        && pat.iter()
            .enumerate()
            .all(|(k, p)| (rest[k] | 0x20) == (p | 0x20))
}

/// mant * 2^e, correctly rounded for the half-even tie while the mantissa
/// needs more than 53 bits (glibc-style). shortcut: overflow saturates via
/// the powi ladder to ±inf (matches strtod's ERANGE result); subnormals
/// lose tie-correctness — no rtpacer knob value reaches that range.
fn scale_u128(mut mant: u128, sticky: bool, mut e: i32) -> f64 {
    if mant == 0 {
        return 0.0;
    }
    let lead = mant.ilog2(); // index of the top set bit
    if lead > 52 {
        let shift = lead - 52;
        let m = mant >> shift;
        let lost = mant & ((1u128 << shift) - 1);
        let half = 1u128 << (shift - 1);
        let mut m = m as u64;
        if lost > half || (lost == half && (sticky || (m & 1) == 1)) {
            m += 1; // may carry to 2^53: fine, the ladder below is still exact
        }
        mant = m as u128;
        e += shift as i32;
    }
    let mut v = mant as f64;
    let mut ee = e;
    while ee > 0 { let s = ee.min(512); v *= (2.0f64).powi(s); ee -= s; }
    while ee < 0 { let s = (-ee).min(512); v /= (2.0f64).powi(s); ee += s; }
    v
}
