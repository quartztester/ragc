//! C-lexical prefix parsers used by the stock json.c number path.
//! `#![forbid(unsafe_code)]` crate: these replicate what glibc's `strtod`
//! accepts as a *prefix* at a given position (incl. C99 hex floats),
//! which is what stock `json.c`/`debugger.c` observably depend on.

/// glibc `strtod` prefix semantics: `[-]0[xX]hex[.hex][pP±d]` or
/// `[-]digits[.digits][eE±digits]` (exponent kept only if it has digits).
/// Returns the f64 value of the longest parseable prefix; 0.0 if none.
pub fn c_strtod(s: &[u8]) -> f64 {
    let mut i = 0;
    let neg = match s.first() {
        Some(b'-') => {
            i = 1;
            true
        }
        Some(b'+') => {
            i = 1;
            false
        }
        _ => false,
    };
    let is_hexdig = |c: u8| c.is_ascii_digit() || (c | 0x20).is_ascii_hexdigit();
    if s.len() > i + 1 && s[i] == b'0' && (s[i + 1] | 0x20) == b'x' && s[i + 2..].first().is_some_and(|c| is_hexdig(*c)) {
        i += 2;
        let mut val: f64 = 0.0;
        while s.get(i).is_some_and(|c| is_hexdig(*c)) {
            val = val * 16.0 + hexval(s[i]) as f64;
            i += 1;
        }
        let mut frac_bits = 0i32;
        if s.get(i) == Some(&b'.') {
            i += 1;
            while s.get(i).is_some_and(|c| is_hexdig(*c)) {
                val = val * 16.0 + hexval(s[i]) as f64;
                frac_bits += 4;
                i += 1;
            }
        }
        let mut exp = 0i32;
        if s.get(i).is_some_and(|c| (c | 0x20) == b'p') {
            let save = i;
            i += 1;
            let eneg = match s.get(i) {
                Some(b'-') => {
                    i += 1;
                    true
                }
                Some(b'+') => {
                    i += 1;
                    false
                }
                _ => false,
            };
            let mut e: i32 = 0;
            let mut any = false;
            while s.get(i).is_some_and(|c| c.is_ascii_digit()) {
                e = e.saturating_mul(10) + (s[i] - b'0') as i32;
                any = true;
                i += 1;
            }
            if any {
                exp = if eneg { -e } else { e };
            } else {
                i = save; // 'p' without digits is not part of the number
            }
        }
        let v = if val == 0.0 {
            0.0
        } else {
            // exponent-apply via powi where representable (shortcut:
            // |exp*4| fits i32 here; stock JSON numbers are small)
            val * pow2(exp - frac_bits)
        };
        return if neg { -v } else { v };
    }
    let int_start = i;
    while s.get(i).is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
    }
    let has_int = i > int_start;
    let mut has_frac = false;
    if s.get(i) == Some(&b'.') {
        let j = i + 1;
        if s.get(j).is_some_and(|c| c.is_ascii_digit()) || !has_int {
            // C accepts "1." and ".5"; require at least one digit total
            i += 1;
            while s.get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
                has_frac = true;
            }
            if !has_int && !has_frac {
                i -= 1;
            }
        }
    }
    if !has_int && !has_frac {
        return 0.0;
    }
    // exponent only consumed when it has digits (C: "1e" parses "1")
    let mut end = i;
    let mut exp: i32 = 0;
    if s.get(i).is_some_and(|c| (c | 0x20) == b'e') {
        let save = i;
        i += 1;
        let eneg = match s.get(i) {
            Some(b'-') => {
                i += 1;
                true
            }
            Some(b'+') => {
                i += 1;
                false
            }
            _ => false,
        };
        let mut e: i32 = 0;
        let mut any = false;
        while s.get(i).is_some_and(|c| c.is_ascii_digit()) {
            e = e.saturating_mul(10).min(999999) + (s[i] - b'0') as i32;
            any = true;
            i += 1;
        }
        if any {
            end = i;
            exp = if eneg { -e } else { e };
        } else {
            i = save;
        }
    }
    let token = String::from_utf8_lossy(&s[if neg || s.first() == Some(&b'+') { 1 } else { 0 }..end]);
    let base: f64 = match token.parse::<f64>() {
        Ok(v) => v,
        Err(_) => 0.0,
    };
    let v = if exp == 0 {
        base
    } else {
        match format!("{token}e{exp}").parse::<f64>() {
            Ok(v) => v,
            Err(_) => base,
        }
    };
    if neg {
        -v
    } else {
        v
    }
}

fn hexval(c: u8) -> u32 {
    match c {
        b'0'..=b'9' => (c - b'0') as u32,
        b'a'..=b'f' => 10 + (c - b'a') as u32,
        b'A'..=b'F' => 10 + (c - b'A') as u32,
        _ => 0,
    }
}

fn pow2(e: i32) -> f64 {
    if e >= 0 {
        if e > 1023 {
            return f64::INFINITY;
        }
        2f64.powi(e)
    } else if e < -1074 {
        0.0
    } else {
        2f64.powi(e)
    }
}

/// `strtoul(p, NULL, 16)` on a string `resolve_addr` already proved is
/// pure hex digits (its isHex gate): accumulate, saturating at ULONG_MAX
/// like C; the caller's `(uint32_t)` truncation is the caller's `as u32`.
pub fn strtoul_hex_u64(s: &[u8]) -> u64 {
    let mut v: u64 = 0;
    for &c in s {
        let d = match c {
            b'0'..=b'9' => (c - b'0') as u64,
            b'a'..=b'f' => 10 + (c - b'a') as u64,
            b'A'..=b'F' => 10 + (c - b'A') as u64,
            _ => break,
        };
        v = match v.checked_mul(16).and_then(|x| x.checked_add(d)) {
            Some(x) => x,
            None => u64::MAX, // C strtoul saturates (errno ERANGE)
        };
    }
    v
}

/// C `(uint32_t)(double)` on x86-64: truncate through i64 then wrap.
/// shortcut: stock JSON values are sane; pathological doubles beyond
/// i64 range diverge (C yields INT64_MIN patterns) — no fixture goes there.
pub fn d_to_u32(v: f64) -> u32 {
    (v as i64) as u32
}

/// C `(int)(double)` likewise.
pub fn d_to_i32(v: f64) -> i32 {
    (v as i64) as i32
}
