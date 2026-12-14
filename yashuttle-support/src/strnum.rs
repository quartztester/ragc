//! C-lexical helpers shared by json.rs and opts.rs: the *prefix-parsing*
//! semantics of `strtol` / `atoi` / `atof` (parse the longest valid
//! prefix, saturate, never fail). `atof("0.5abc") == 0.5`, `strtol("1f",16)
//! == 31` — JS-parseInt parity, which the whole opts/JSON layer leans on.

/// C `strtol(s, NULL, 10|16)` on ASCII bytes: optional leading spaces,
/// optional sign, longest run of digits in `base`, saturating at i64
/// extremes; 0 when no digits parse.
pub fn strtol(s: &[u8], base: u32) -> i64 {
    let mut i = 0;
    while i < s.len() && s[i] == b' ' {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let ds = |c: u8| -> Option<u32> {
        let v = match c {
            b'0'..=b'9' => (c - b'0') as u32,
            b'a'..=b'f' => 10 + (c - b'a') as u32,
            b'A'..=b'F' => 10 + (c - b'A') as u32,
            _ => return None,
        };
        if v < base {
            Some(v)
        } else {
            None
        }
    };
    let mut acc: u64 = 0;
    let mut any = false;
    let mut ovf = false;
    while i < s.len() {
        match ds(s[i]) {
            Some(v) => {
                any = true;
                acc = match acc.checked_mul(base as u64).and_then(|a| a.checked_add(v as u64)) {
                    Some(x) => x,
                    None => {
                        ovf = true;
                        break;
                    }
                };
                i += 1;
            }
            None => break,
        }
    }
    if !any {
        return 0;
    }
    if ovf || acc > (i64::MAX as u64) + (neg as u64) {
        return if neg { i64::MIN } else { i64::MAX };
    }
    let a = acc as i64;
    if neg {
        -a
    } else {
        a
    }
}

/// C `atoi(s)` == `strtol(s, NULL, 10)` truncated to i32. glibc does not
/// trap overflow; model the common path (i64 clamped into i32 range).
pub fn atoi(s: &[u8]) -> i32 {
    let v = strtol(s, 10);
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// C `strtod(s, NULL)` / `atof(s)`: longest numeric prefix, else 0.0.
/// Accepts decimal and hex float (`0x1p3`), `inf`, `nan`; no errno.
pub fn strtod(s: &[u8]) -> f64 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (0x09..=0x0d).contains(&s[i])) {
        i += 1;
    }
    let sign_start = i;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        i += 1;
    }
    // inf / nan spellings (case-insensitive)
    let rest = &s[i..];
    let starts = |p: &str| rest.len() >= p.len() && rest[..p.len()].eq_ignore_ascii_case(p.as_bytes());
    if starts("inf") {
        return if s[sign_start] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    if starts("nan") {
        return f64::NAN;
    }
    // hex float: 0x... [p...]
    let hexfloat = i + 1 < s.len() && s[i] == b'0' && (s[i + 1] == b'x' || s[i + 1] == b'X');
    let mut j = i;
    if hexfloat {
        j += 2;
        let mut any_hex = false;
        while j < s.len() && (s[j] as char).is_ascii_hexdigit() || j < s.len() && s[j] == b'.' {
            if s[j] != b'.' {
                any_hex = true;
            }
            j += 1;
        }
        if !any_hex {
            return 0.0;
        }
        if j < s.len() && (s[j] == b'p' || s[j] == b'P') {
            j += 1;
            if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
                j += 1;
            }
            while j < s.len() && (s[j] as char).is_ascii_digit() {
                j += 1;
            }
        }
    } else {
        let mut any_digit = false;
        while j < s.len() && (s[j] as char).is_ascii_digit() {
            any_digit = true;
            j += 1;
        }
        if j < s.len() && s[j] == b'.' {
            j += 1;
            while j < s.len() && (s[j] as char).is_ascii_digit() {
                any_digit = true;
                j += 1;
            }
        }
        if !any_digit {
            return 0.0;
        }
        if j < s.len() && (s[j] == b'e' || s[j] == b'E') {
            let save = j;
            j += 1;
            if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
                j += 1;
            }
            if j < s.len() && (s[j] as char).is_ascii_digit() {
                while j < s.len() && (s[j] as char).is_ascii_digit() {
                    j += 1;
                }
            } else {
                j = save; // 'e' not followed by digits: not part of the number
            }
        }
    }
    match std::str::from_utf8(&s[0..j]) {
        Ok(t) => t.parse::<f64>().unwrap_or(if s[sign_start] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY }),
        Err(_) => 0.0,
    }
}
