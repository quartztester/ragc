//! Port of `ASM101S/ibmHex.py` — IBM System/360 hexadecimal floating-point
//! literal conversion, the assembler's `DC D'…'` / `DC E'…'` numeric core.
//!
//! Byte-for-byte fidelity requirements ported here:
//! * stock arithmetic runs in `decimal.Decimal` with `prec=20`,
//!   ROUND_HALF_EVEN for `*` and `/`; literals construct EXACTLY (any
//!   digit count) and only round on the first operation;
//! * `hround` uses ROUND_HALF_UP (away from zero);
//! * the carry-out-of-fraction renormalisation (`D'0.232830643653869628E-9'`)
//!   shifts one HEXADECIMAL digit;
//! * `fromFloatIBM` reproduces Python's exact rounding sequence:
//!   e >= 0 -> single correct rounding of the exact rational `f*16^e/2^56`;
//!   e < 0  -> `float(f)` RNE conversion, then exact power-of-two scalings;
//! * all printed floats use CPython `repr()` formatting.

/// Decimal with coefficient limited to 20 significant digits after any
/// context operation; `value = c * 10^e`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dec {
    pub c: i128,
    pub e: i64,
}

const PREC: u32 = 20;

fn ndigits(mut a: i128) -> u32 {
    if a == 0 {
        return 1;
    }
    if a < 0 {
        a = -a;
    }
    let mut n = 0;
    while a > 0 {
        a /= 10;
        n += 1;
    }
    n
}

fn pow10i(k: u32) -> i128 {
    let mut v: i128 = 1;
    for _ in 0..k {
        v *= 10;
    }
    v
}

impl Dec {
    fn norm(c: i128, e: i64) -> Dec {
        let (mut c, mut e) = (c, e);
        if c == 0 {
            return Dec { c: 0, e: 0 };
        }
        while c % 10 == 0 {
            c /= 10;
            e += 1;
        }
        Dec { c, e }
    }

    /// Round an exact coefficient to PREC significant digits, half-even
    /// (the stock default context), then normalize.
    fn round20(c: i128, e: i64) -> Dec {
        let neg = c < 0;
        let mut a = if neg { -c } else { c };
        let d = ndigits(a);
        let mut e = e;
        if d > PREC {
            let k = d - PREC;
            let div = pow10i(k);
            let mut q = a / div;
            let r = a % div;
            let half = div / 2;
            if r > half || (r == half && q % 2 == 1) {
                q += 1;
            }
            a = q;
            e += k as i64; // value-preserving: digits dropped, exp raised
        }
        let c = if neg { -a } else { a };
        Dec::norm(c, e)
    }

    fn is_zero(&self) -> bool {
        self.c == 0
    }

    /// Compare magnitudes of two positive Decs.
    fn magnitude_cmp(&self, other: &Dec) -> std::cmp::Ordering {
        let p1 = ndigits(self.c) as i64 + self.e;
        let p2 = ndigits(other.c) as i64 + other.e;
        if p1 != p2 {
            return p1.cmp(&p2);
        }
        // Same decimal-point position: aligning the smaller exponent up
        // keeps both coefficients within PREC digits (<= 20), so i128 is
        // safe by construction.
        let (mut a, mut b, mut ea, mut eb) = (self.c, other.c, self.e, other.e);
        while ea > eb {
            a *= 10;
            ea -= 1;
        }
        while eb > ea {
            b *= 10;
            eb -= 1;
        }
        a.cmp(&b)
    }

    fn ge(&self, other: &Dec) -> bool {
        self.magnitude_cmp(other) != std::cmp::Ordering::Less
    }

    fn lt(&self, other: &Dec) -> bool {
        self.magnitude_cmp(other) == std::cmp::Ordering::Less
    }

    /// `d *= k * 10^ke` where the constant is exact: product, then one
    /// context rounding.  (c: <=20 digits) * (17-digit 2^56) fits i128.
    fn mul_exact(&self, k: i128, ke: i64) -> Dec {
        Dec::round20(self.c * k, self.e + ke)
    }

    /// `d /= 16` under Decimal semantics: round(exact quotient, 20,
    /// HALF_EVEN).  Exact rational scaling: 16 | 10^4, so multiplying the
    /// coefficient by 10^k for the least k in 0..=4 that divides and
    /// subtracting k from the exponent reproduces the exact quotient.
    fn div16(&self) -> Dec {
        if self.c == 0 {
            return *self;
        }
        let c = self.c;
        let mut k = 0u32;
        while (c * pow10i(k)) % 16 != 0 {
            k += 1;
        }
        let q = (c * pow10i(k)) / 16;
        let e = self.e - k as i64;
        Dec::round20(q, e)
    }

    /// `int(to_integral_value(rounding=ROUND_HALF_UP))` — halves away from
    /// zero.  Stock callers only reach here with |d| < 2^57.
    fn to_integral_half_up(&self) -> i128 {
        let (mut c, e) = (self.c, self.e);
        if c == 0 {
            return 0;
        }
        if e >= 0 {
            for _ in 0..e {
                c *= 10;
            }
            return c;
        }
        let div = pow10i((-e) as u32);
        let neg = c < 0;
        let a = if neg { -c } else { c };
        let mut q = a / div;
        let r = a % div;
        if 2 * r >= div {
            q += 1;
        }
        if neg {
            -q
        } else {
            q
        }
    }

    fn negate(&self) -> Dec {
        Dec { c: -self.c, e: self.e }
    }
}

/// Exact literal parse: returns (negative, digits without '.', decimal
/// exponent), value = sign * 0.digits * 10^(len+exp) form — i.e. the
/// digits are an integer mantissa M with value = M * 10^exp.
/// None on InvalidOperation (stock: exception -> CLI crash).
pub fn parse_decimal_exact(s: &str) -> Option<(bool, String, i64)> {
    let b: Vec<char> = s.trim().chars().collect();
    if b.is_empty() {
        return None;
    }
    let mut i = 0;
    let mut neg = false;
    if b[0] == '+' || b[0] == '-' {
        neg = b[0] == '-';
        i = 1;
    }
    let mut digits = String::new();
    let mut dot = false;
    let mut frac_exp = 0i64;
    let mut any = false;
    let mut any_after_dot = false;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            digits.push(c);
            any = true;
            if dot {
                frac_exp -= 1;
                any_after_dot = true;
            }
        } else if c == '.' && !dot {
            dot = true;
        } else {
            break;
        }
        i += 1;
    }
    if !any {
        return None;
    }
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        i += 1;
        let mut esign = 1i64;
        if i < b.len() && (b[i] == '+' || b[i] == '-') {
            if b[i] == '-' {
                esign = -1;
            }
            i += 1;
        }
        let mut e = 0i64;
        let mut anye = false;
        while i < b.len() && b[i].is_ascii_digit() {
            e = e.saturating_mul(10) + (b[i] as i64 - '0' as i64);
            anye = true;
            i += 1;
        }
        if !anye || e > 1_000_000_000 {
            // stock loops ~1e9 times too — effectively hangs either way
            return None;
        }
        frac_exp += esign * e;
    }
    if i < b.len() {
        return None; // trailing garbage -> InvalidOperation
    }
    let _ = any_after_dot;
    // strip leading zeros (they don't change the integer mantissa's value
    // because exp stays anchored to the LAST digit position)
    let lead = digits.len() - digits.trim_start_matches('0').len();
    let mut d: String = digits.chars().skip(lead).collect();
    let mut exp = frac_exp;
    // strip trailing zeros of the mantissa, bumping exp
    while d.len() > 1 && d.ends_with('0') {
        d.pop();
        exp += 1;
    }
    if d.is_empty() {
        d = "0".to_string();
        exp = 0;
    }
    Some((neg, d, exp))
}

/// Round an exact digit-mantissa (MSB-first digit values, no leading
/// zeros) to PREC significant digits, half-even, folding into i128.
/// The exact value is `mantissa * 10^exp`.
fn round_mantissa(neg: bool, d: &[u8], exp: i64) -> Dec {
    let n = d.len();
    let fold = |r: &[u8]| -> i128 {
        let mut v: i128 = 0;
        for x in r {
            v = v * 10 + *x as i128;
        }
        v
    };
    let (headv, e) = if n > PREC as usize {
        let mut hv = fold(&d[..PREC as usize]);
        let next = d[PREC as usize];
        let rest_nonzero = d[PREC as usize + 1..].iter().any(|x| *x != 0);
        let roundup = match next {
            0..=4 => false,
            6..=9 => true,
            _ => rest_nonzero || hv % 2 == 1,
        };
        let mut ex = exp + n as i64 - PREC as i64;
        if roundup {
            hv += 1;
            if hv == pow10i(PREC) {
                hv /= 10;
                ex += 1;
            }
        }
        (hv, ex)
    } else {
        (fold(d), exp)
    };
    if headv == 0 {
        return Dec { c: 0, e: 0 };
    }
    Dec::norm(if neg { -headv } else { headv }, e)
}

/// Exact product of two decimal literals, rounded once to 20 digits
/// half-even — mirrors `Decimal(a) * Decimal(b)` in the stock context.
fn mul_str(a: (bool, String, i64), b: (bool, String, i64)) -> Dec {
    let av: Vec<u8> = a.1.bytes().map(|c| c - b'0').collect();
    let bv: Vec<u8> = b.1.bytes().map(|c| c - b'0').collect();
    if a.1 == "0" || b.1 == "0" {
        return Dec { c: 0, e: 0 };
    }
    let mut prod = vec![0u32; av.len() + bv.len()]; // LSB-first
    for (i, x) in av.iter().rev().enumerate() {
        for (j, y) in bv.iter().rev().enumerate() {
            prod[i + j] += (*x as u32) * (*y as u32);
        }
    }
    for k in 0..prod.len() - 1 {
        if prod[k] >= 10 {
            prod[k + 1] += prod[k] / 10;
            prod[k] %= 10;
        }
    }
    let mut top = prod.len() - 1;
    while top > 0 && prod[top] == 0 {
        top -= 1;
    }
    if top == 0 && prod[0] == 0 {
        return Dec { c: 0, e: 0 };
    }
    // MSB-first digit slice, value = mantissa * 10^(a.exp + b.exp)
    let msb: Vec<u8> = (0..=top).rev().map(|k| prod[k] as u8).collect();
    round_mantissa(a.0 ^ b.0, &msb, a.2 + b.2)
}

pub fn dec_from_str(s: &str) -> Option<Dec> {
    let p = parse_decimal_exact(s)?;
    Some(mul_str(p, (false, "1".to_string(), 0)))
}

const TWO_TO_56: i128 = 72057594037927936;
const TWO_TO_52: i128 = 4503599627370496;

/// Port of `ibmHex.toFloatIBM(x, scale)` — string interface.  Returns
/// (msw, lsw), with 0xff000000 on overflow; None = stock InvalidOperation.
pub fn to_float_ibm(x: &str, scale: &str) -> Option<(u32, u32)> {
    let a = parse_decimal_exact(x)?;
    let b = parse_decimal_exact(scale)?;
    let mut d = mul_str(a, b);
    if d.is_zero() {
        return Some((0, 0));
    }
    let s: u32 = if d.c < 0 {
        d = d.negate();
        1
    } else {
        0
    };
    // Shift left by 24 bits (stock comment) == *2^56
    d = d.mul_exact(TWO_TO_56, 0);
    let two52 = Dec { c: TWO_TO_52, e: 0 };
    let two56 = Dec { c: TWO_TO_56, e: 0 };
    let mut e: i32 = 64;
    while d.lt(&two52) {
        e -= 1;
        d = d.mul_exact(16, 0);
    }
    while d.ge(&two56) {
        e += 1;
        d = d.div16();
    }
    if e < 0 {
        e = 0;
    }
    if e > 127 {
        return Some((0xff000000, 0));
    }
    let mut f = d.to_integral_half_up();
    // ROUND CAN CARRY OUT OF THE FRACTION (see D'0.232830643653869628E-9')
    if f >= TWO_TO_56 {
        f /= 16;
        e += 1;
        if e > 127 {
            return Some((0xff000000, 0));
        }
    }
    let msw = (s << 31) | ((e as u32) << 24) | ((f >> 32) as u32 & 0xffffff);
    let lsw = (f & 0xffffffff) as u32;
    Some((msw, lsw))
}

/// Port of `ibmHex.roundFloatIBMShort`.
pub fn round_float_ibm_short(msw: u32, lsw: u32) -> u32 {
    if lsw < 0x80000000 {
        return msw;
    }
    let s = msw & 0x80000000;
    let mut e = (msw >> 24) & 0x7f;
    let mut f = (msw & 0xffffff) + 1;
    if f > 0xffffff {
        f >>= 4;
        e += 1;
        if e > 127 {
            return 0xff000000;
        }
    }
    s | (e << 24) | f
}

/// Exact decimal expansion of an f64: (negative, mantissa digits MSB-first
/// as integer, decimal exponent), value = -?digits * 10^exp.
pub fn f64_exact(f: f64) -> (bool, String, i64) {
    assert!(f.is_finite());
    let bits = f.to_bits();
    let neg = bits >> 63 == 1;
    let raw_e = ((bits >> 52) & 0x7ff) as i64;
    let mant = bits & ((1u64 << 52) - 1);
    let (m, e) = if raw_e == 0 {
        (mant as u128, -1022 - 52)
    } else {
        (mant as u128 + (1u64 << 52) as u128, raw_e - 1023 - 52)
    };
    let mut digits = String::new();
    {
        let mut v = m;
        if v == 0 {
            digits.push('0');
        }
        while v > 0 {
            digits.insert(0, char::from(b'0' + (v % 10) as u8));
            v /= 10;
        }
    }
    let mut exp = 0i64;
    {
        // multiply decimal digits in place by k
        let mul_small = |s: &mut String, k: u32| {
            // digits is ASCII-only by construction
            let bytes = unsafe { s.as_bytes_mut() };
            let mut carry = 0u32;
            for ch in bytes.iter_mut().rev() {
                let v = (*ch as u32 - b'0' as u32) * k + carry;
                *ch = b'0' + (v % 10) as u8;
                carry = v / 10;
            }
            while carry > 0 {
                s.insert(0, (b'0' + (carry % 10) as u8) as char);
                carry /= 10;
            }
        };
        if e >= 0 {
            for _ in 0..e {
                mul_small(&mut digits, 2);
            }
        } else {
            for _ in 0..(-e) {
                mul_small(&mut digits, 5);
            }
            exp = e;
        }
    }
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
        exp += 1;
    }
    (neg, digits, exp)
}

/// Python `repr(float)` formatting (shortest round-trip digits; CPython
/// switches to scientific when the decimal-point position is <= -4 or
/// >= 17).
pub fn py_float_repr(f: f64) -> String {
    if f == 0.0 {
        return if f.is_sign_negative() {
            "-0.0".to_string()
        } else {
            "0.0".to_string()
        };
    }
    if f.is_nan() {
        return "nan".to_string();
    }
    if f.is_infinite() {
        return if f < 0.0 { "-inf".to_string() } else { "inf".to_string() };
    }
    let neg = f < 0.0;
    let a = f.abs();
    // shortest digits + exponent via {:e}
    let sci = format!("{:e}", a); // e.g. "1.5e-5", "1e16", "9999999999999998e0"
    let (man, exps) = sci.split_once('e').unwrap();
    let exp: i32 = exps.parse().unwrap();
    let digits: String = man.chars().filter(|c| *c != '.').collect();
    let decpt = exp + 1;
    let mut out = String::new();
    if decpt <= -4 || decpt >= 17 {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if decpt - 1 >= 0 { '+' } else { '-' });
        out.push_str(&format!("{:02}", (decpt - 1).abs()));
    } else if decpt <= 0 {
        out.push_str("0.");
        for _ in 0..(-decpt) {
            out.push('0');
        }
        out.push_str(&digits);
    } else if (decpt as usize) >= digits.len() {
        out.push_str(&digits);
        for _ in 0..(decpt as usize - digits.len()) {
            out.push('0');
        }
        out.push_str(".0");
    } else {
        let d = decpt as usize;
        out.push_str(&digits[..d]);
        out.push('.');
        out.push_str(&digits[d..]);
    }
    if neg {
        out.insert(0, '-');
    }
    out
}

/// Correctly-rounded `m * 2^E` for m < 2^57, single RNE — Python's
/// `int/int` true division of the exact product `f*16**e / 2**56`.
/// All reachable exponents are normal (E in [-312, 196], value < 2^252).
fn round_pow2(m: u64, e: i32) -> f64 {
    if m == 0 {
        return 0.0;
    }
    let mb = 64 - m.leading_zeros(); // bit length
    let mut keep: u64;
    let mut exp: i32;
    if mb <= 53 {
        keep = m << (53 - mb);
        exp = e + mb as i32 - 1;
    } else {
        let sh = mb - 53;
        keep = m >> sh;
        let sticky = m & ((1u64 << sh) - 1);
        let half = 1u64 << (sh - 1);
        if sticky > half || (sticky == half && keep & 1 == 1) {
            keep += 1;
        }
        exp = e + mb as i32 - 1;
    }
    if keep == 1u64 << 53 {
        keep >>= 1;
        exp += 1;
    }
    let biased = (exp + 1023) as u64;
    let frac = keep & ((1u64 << 52) - 1);
    f64::from_bits((biased << 52) | frac)
}

/// Port of `ibmHex.fromFloatIBM(msw, lsw)`.
pub fn from_float_ibm(msw: i64, lsw: i64) -> f64 {
    let s = (msw >> 31) & 1;
    let e = ((msw >> 24) & 0x7f) - 64;
    let f: u64 = (((msw & 0x00ffffff) as u64) << 32) | (lsw as u64 & 0xffffffff);
    let mut x: f64;
    if e >= 0 {
        // exact int product, then true division: one correct rounding
        x = round_pow2(f, (4 * e - 56) as i32);
    } else {
        // Python: f * (16**e) / (2**56) where 16**e is a float: the only
        // rounding is f -> f64 (RNE); both scalings are exact powers of 2.
        x = (f as f64) * 2f64.powi((4 * e) as i32) / 2f64.powi(56);
    }
    if s != 0 {
        x = -x;
    }
    x
}

/// Python `int(text, 16)` for the shapes `hex1,hex2` accepts: optional
/// surrounding whitespace, optional sign, optional 0x prefix, ASCII hex
/// digits, underscore separators between digits.
pub fn py_int16(text: &str) -> Option<i64> {
    let t = text.trim();
    let b: Vec<char> = t.chars().collect();
    if b.is_empty() {
        return None;
    }
    let mut i = 0;
    let mut neg = false;
    if b[0] == '+' || b[0] == '-' {
        neg = b[0] == '-';
        i = 1;
    }
    if i + 1 < b.len() && b[i] == '0' && (b[i + 1] == 'x' || b[i + 1] == 'X') {
        i += 2;
    }
    let start = i;
    let mut acc: i64 = 0;
    let mut prev_digit = false;
    while i < b.len() {
        let c = b[i];
        if c == '_' {
            if !prev_digit || i + 1 >= b.len() {
                return None;
            }
            prev_digit = false;
            i += 1;
            continue;
        }
        let d = c.to_digit(16)?;
        acc = acc.checked_mul(16)?.checked_add(d as i64)?;
        prev_digit = true;
        i += 1;
    }
    if i == start {
        return None; // no digits
    }
    Some(if neg { -acc } else { acc })
}

/// `"%08X"` on the always-non-negative pairs this module produces.
pub fn fmt8x(v: u32) -> String {
    format!("{:08X}", v)
}
