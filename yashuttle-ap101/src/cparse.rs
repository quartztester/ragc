//! C string->number prefix parsers: the exact `strtol`/`strtoul`/`strtod`
//! and `sscanf %lf/%x/%d/%s` prefix semantics stock ap101.c parses its
//! YAGPC_* env specs with (including the endptr `== start` "no digits"
//! tests its loops key on).

/// C `strtoul(s, &end, 16)` / `strtol` shape: leading whitespace, optional
/// sign, optional 0x, then hex digits. Returns (value wrapping u64, end
/// byte index, had_any_digit). On no digits: (0, start, false) — matching
/// C's endptr == nptr (whitespace included in "start" is fine for the
/// `end == p` comparisons, which always re-start at the same position).
pub fn hex(s: &str) -> (u64, usize, bool) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || (b[i] >= 0x09 && b[i] <= 0x0d)) {
        i += 1;
    }
    let mut neg = false;
    let mut j = i;
    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
        neg = b[j] == b'-';
        j += 1;
    }
    if j + 1 < b.len() && b[j] == b'0' && (b[j + 1] | 0x20) == b'x' {
        j += 2;
    }
    let ds = j;
    let mut v: u64 = 0;
    while j < b.len() {
        let d = (b[j] as char).to_digit(16);
        match d {
            Some(d) => {
                v = v.wrapping_mul(16).wrapping_add(d as u64);
                j += 1;
            }
            None => break,
        }
    }
    if j == ds {
        return (0, i, false);
    }
    (if neg { v.wrapping_neg() } else { v }, j, true)
}

/// C `strtod`/`atof` prefix: whitespace, sign, decimal digits with
/// optional fraction and exponent. Returns (value, end index); on no
/// conversion (0.0, unchanged start). Exponential form handled; inf/nan
/// are not (scenario times are finite decimals).
pub fn dec(s: &str) -> (f64, usize) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || (b[i] >= 0x09 && b[i] <= 0x0d)) {
        i += 1;
    }
    let mut j = i;
    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
        j += 1;
    }
    let mut digits = false;
    while j < b.len() && b[j].is_ascii_digit() {
        digits = true;
        j += 1;
    }
    if j < b.len() && b[j] == b'.' {
        j += 1;
        while j < b.len() && b[j].is_ascii_digit() {
            digits = true;
            j += 1;
        }
    }
    if !digits {
        return (0.0, i);
    }
    if j < b.len() && (b[j] | 0x20) == b'e' {
        let mut k = j + 1;
        if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
            k += 1;
        }
        let es = k;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
        }
        if k > es {
            j = k;
        }
    }
    match s[i..j].parse::<f64>() {
        Ok(v) => (v, j),
        Err(_) => (0.0, i),
    }
}

/// C `sscanf %d` prefix (whitespace, sign, decimal). (value, end, matched)
pub fn cint(s: &str) -> (i64, usize, bool) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || (b[i] >= 0x09 && b[i] <= 0x0d)) {
        i += 1;
    }
    let mut j = i;
    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
        j += 1;
    }
    let ds = j;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j == ds {
        return (0, i, false);
    }
    (s[i..j].parse::<i64>().unwrap_or(0), j, true)
}

#[cfg(test)]
mod tests {
    use super::{cint, dec, hex};

    #[test]
    fn hex_prefix_c_semantics() {
        assert_eq!(hex("dead"), (0xdead, 4, true));
        assert_eq!(hex("0x1f,"), (0x1f, 4, true));
        assert_eq!(hex("zz,05"), (0, 0, false)); // end == start quirk
        assert_eq!(hex(" 12-34"), (0x12, 3, true));
        assert_eq!(hex("-8"), ((0u64).wrapping_sub(8), 2, true));
    }

    #[test]
    fn dec_prefix_c_semantics() {
        assert_eq!(dec("500:abc"), (500.0, 3));
        assert_eq!(dec("1e-4:x"), (0.0001, 4));
        assert_eq!(dec("junk"), (0.0, 0));
        assert_eq!(dec(" 2.5,"), (2.5, 4));
        assert_eq!(cint("0-2"), (0, 1, true));
        assert_eq!(cint("x"), (0, 0, false));
    }
}
