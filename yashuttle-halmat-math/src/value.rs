//! Port of stock `value.c`/`value.h` (yaHALMAT2 H2 tier): HALMAT value
//! cells holding IBM System/360-style hexadecimal floating point
//! (1 sign + 7-bit excess-64 characteristic + 24/56-bit hex fraction,
//! stored as the packed msw/lsw wire pair — NOT IEEE-754).
//!
//! Private seam: stock value.c reaches into literal.c (the H1 loader
//! tier) for `ibm_hex_float_to_double`; this crate re-implements it
//! privately because this port must not depend on the sibling
//! yashuttle-halmat-loader crate. Post-H1 dedupe: the one call site in
//! `Scalar::to_double` can switch to the loader crate's exported decoder
//! once it lands on master (bit-identical function, pinned by the shared
//! value goldens).

/// halmat_scalar_t — packed on-the-wire IBM hex-float words. Short
/// (single-precision) values use only `msw`; `lsw` is 0 for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scalar {
    pub double_precision: bool,
    pub msw: u32,
    pub lsw: u32,
}

/// Seam (see module doc): literal.c's `ibm_hex_float_to_double` verbatim
/// semantics. All steps are exact for in-range characteristics (fraction
/// < 2^56 divided by 2^56, times an exact power of 16), so Rust f64 ops
/// reproduce the C `pow()`-based sequence bit-for-bit.
pub(crate) fn ibm_hex_float_to_double(msw: u32, lsw: u32) -> f64 {
    let sign = (msw >> 31) & 1;
    let characteristic = ((msw >> 24) & 0x7F) as i32;
    let fraction56 = (((msw & 0x00FF_FFFF) as u64) << 32) | lsw as u64;
    if fraction56 == 0 {
        return if sign != 0 { -0.0 } else { 0.0 };
    }
    let mut value = (fraction56 as f64) / (2f64).powi(56);
    value *= (16f64).powi(characteristic - 64);
    if sign != 0 {
        -value
    } else {
        value
    }
}

impl Scalar {
    /// halmat_scalar_zero: true zero (sign=0, characteristic=0, frac=0).
    pub fn zero(double_precision: bool) -> Scalar {
        Scalar { double_precision, msw: 0, lsw: 0 }
    }

    /// halmat_scalar_from_ibm_words
    pub fn from_ibm_words(msw: u32, lsw: u32, double_precision: bool) -> Scalar {
        Scalar { double_precision, msw, lsw: if double_precision { lsw } else { 0 } }
    }

    /// halmat_scalar_from_integer — exact for any value representable in
    /// the target fraction width (6 hex digits short / 14 long); larger
    /// magnitudes drop low-order hex digits (hardware significance limit,
    /// not a bug).
    pub fn from_integer(value: i32, double_precision: bool) -> Scalar {
        let mut s = Scalar::zero(double_precision);
        if value == 0 {
            return s;
        }
        let magnitude: u32 = if value < 0 { (-(value as i64)) as u32 } else { value as u32 };
        let sign: u32 = if value < 0 { 1 } else { 0 };

        // Count hex digits k in magnitude (magnitude in [16^(k-1), 16^k)).
        let mut k = 0u32;
        {
            let mut t = magnitude;
            while t != 0 {
                k += 1;
                t >>= 4;
            }
        }
        let max_hex_digits = if double_precision { 14u32 } else { 6u32 };
        let fraction: u64 = if k <= max_hex_digits {
            (magnitude as u64) << (4 * (max_hex_digits - k))
        } else {
            (magnitude as u64) >> (4 * (k - max_hex_digits))
        };
        let characteristic = (64 + k) as u32;

        if double_precision {
            s.msw = (sign << 31) | (characteristic << 24) | (((fraction >> 32) & 0x00FF_FFFF) as u32);
            s.lsw = (fraction & 0xFFFF_FFFF) as u32;
        } else {
            s.msw = (sign << 31) | (characteristic << 24) | (fraction as u32 & 0x00FF_FFFF);
            s.lsw = 0;
        }
        s
    }

    /// halmat_scalar_to_integer — round to nearest with exact-.5 ties
    /// TOWARD zero (ETOH.asm CVFX probe, class-6/STOI.md), clamped to the
    /// FPMCVFX handler's real interrupt values 32767/-32767.
    pub fn to_integer(s: Scalar) -> i32 {
        let d = round_to_integer(Scalar::to_double(s));
        if d > 32767.0 {
            return 32767;
        }
        if d < -32768.0 {
            return -32767; // FPMCVFX's real X'8001', not the manual's -32768
        }
        d as i32
    }

    /// halmat_scalar_to_integer_wide — same rounding, clamped only at the
    /// true int32 bounds (no CVFX interrupt modeling; see stock header).
    pub fn to_integer_wide(s: Scalar) -> i32 {
        double_to_integer_wide(Scalar::to_double(s))
    }

    /// halmat_scalar_to_double
    pub fn to_double(s: Scalar) -> f64 {
        ibm_hex_float_to_double(s.msw, s.lsw)
    }

    /// halmat_scalar_add — genuine IBM hex-float add (AP-101S Sec. 8),
    /// incl. the hrfp_addsub alignment that retains one extra hex digit
    /// of the smaller operand (id 40). Result is double if either
    /// operand is. Characteristic overflow/underflow clamps to [0,127]
    /// rather than raising the real ERROR CONDITION (documented stock
    /// limitation).
    pub fn add(a: Scalar, b: Scalar) -> Scalar {
        let dbl = a.double_precision || b.double_precision;
        let sign_a = (a.msw >> 31) & 1;
        let sign_b = (b.msw >> 31) & 1;
        let char_a = ((a.msw >> 24) & 0x7F) as i32;
        let char_b = ((b.msw >> 24) & 0x7F) as i32;
        let mut frac_a = (((a.msw & 0x00FF_FFFF) as u64) << 32) | a.lsw as u64;
        let mut frac_b = (((b.msw & 0x00FF_FFFF) as u64) << 32) | b.lsw as u64;

        // True-zero rule (AP-101S Sec. 8.2): zero fraction yields the
        // other operand re-cast to the result precision.
        if frac_a == 0 && frac_b == 0 {
            return Scalar::zero(dbl);
        }
        if frac_a == 0 {
            return Scalar::from_ibm_words(b.msw, b.lsw, dbl);
        }
        if frac_b == 0 {
            return Scalar::from_ibm_words(a.msw, a.lsw, dbl);
        }

        let mut char_r: i32;
        if char_a == char_b {
            frac_a <<= 4;
            frac_b <<= 4;
            char_r = char_a;
        } else if char_a < char_b {
            let shift = char_b - char_a - 1;
            char_r = char_b;
            if shift > 0 {
                frac_a = if shift >= 14 { 0 } else { frac_a >> (shift * 4) };
            }
            frac_b <<= 4;
        } else {
            let shift = char_a - char_b - 1;
            char_r = char_a;
            if shift > 0 {
                frac_b = if shift >= 14 { 0 } else { frac_b >> (shift * 4) };
            }
            frac_a <<= 4;
        }

        let signed_a = frac_a as i64; // C's (int64_t)frac bit-cast
        let signed_b = frac_b as i64;
        let signed_a = if sign_a != 0 { signed_a.wrapping_neg() } else { signed_a };
        let signed_b = if sign_b != 0 { signed_b.wrapping_neg() } else { signed_b };
        let sum = signed_a.wrapping_add(signed_b);

        let result_sign: u32 = if sum < 0 { 1 } else { 0 };
        let mut result_frac: u64 = if sum < 0 { (sum as u64).wrapping_neg() } else { sum as u64 };

        if result_frac == 0 {
            return Scalar::zero(dbl);
        }

        // hrfp_addsub's exact 3-way renormalization branch (id 40).
        if result_frac & (0xFu64 << 60) != 0 {
            result_frac >>= 8;
            char_r += 1;
        } else if result_frac & (0xFu64 << 56) != 0 {
            result_frac >>= 4;
        } else {
            char_r -= 1;
            while result_frac & (0xFu64 << 52) == 0 {
                result_frac <<= 4;
                char_r -= 1;
            }
        }
        char_r = char_r.clamp(0, 127);

        pack_scalar(result_sign, char_r, result_frac, dbl)
    }

    /// halmat_scalar_negate — true zero's sign stays positive.
    pub fn negate(a: Scalar) -> Scalar {
        let mut r = a;
        if r.msw != 0 || r.lsw != 0 {
            r.msw ^= 0x8000_0000;
        }
        r
    }

    /// halmat_scalar_sub
    pub fn sub(a: Scalar, b: Scalar) -> Scalar {
        Scalar::add(a, Scalar::negate(b))
    }

    /// halmat_scalar_multiply — AP-101S Sec. 8.24: true zero forces true
    /// zero; characteristic sum -64; top-56-bits product; postnormalize.
    pub fn multiply(a: Scalar, b: Scalar) -> Scalar {
        let dbl = a.double_precision || b.double_precision;
        let sign_a = (a.msw >> 31) & 1;
        let sign_b = (b.msw >> 31) & 1;
        let char_a = ((a.msw >> 24) & 0x7F) as i32;
        let char_b = ((b.msw >> 24) & 0x7F) as i32;
        let frac_a = (((a.msw & 0x00FF_FFFF) as u64) << 32) | a.lsw as u64;
        let frac_b = (((b.msw & 0x00FF_FFFF) as u64) << 32) | b.lsw as u64;

        if frac_a == 0 || frac_b == 0 {
            return Scalar::zero(dbl);
        }

        let (prod_hi, prod_lo) = mul64x64(frac_a, frac_b);
        let mut char_r = char_a + char_b - 64;
        let mut result_frac = (prod_hi << 8) | (prod_lo >> 56);
        let result_sign = sign_a ^ sign_b;

        if result_frac == 0 {
            return Scalar::zero(dbl);
        }
        postnormalize(&mut result_frac, &mut char_r);

        pack_scalar(result_sign, char_r, result_frac, dbl)
    }

    /// halmat_scalar_divide — false on a zero divisor (real floating
    /// point divide exception on hardware; dividend left unchanged there
    /// by real hardware — caller must fail loudly, per stock header).
    pub fn divide(a: Scalar, b: Scalar) -> Option<Scalar> {
        let dbl = a.double_precision || b.double_precision;
        let sign_a = (a.msw >> 31) & 1;
        let sign_b = (b.msw >> 31) & 1;
        let char_a = ((a.msw >> 24) & 0x7F) as i32;
        let char_b = ((b.msw >> 24) & 0x7F) as i32;
        let frac_a = (((a.msw & 0x00FF_FFFF) as u64) << 32) | a.lsw as u64;
        let frac_b = (((b.msw & 0x00FF_FFFF) as u64) << 32) | b.lsw as u64;

        if frac_b == 0 {
            return None;
        }
        if frac_a == 0 {
            return Some(Scalar::zero(dbl)); // Sec. 8.16 true-zero dividend
        }

        // frac_a << 56 as a 128-bit dividend, divided by frac_b.
        let dividend_hi = frac_a >> 8;
        let dividend_lo = frac_a << 56;
        let mut quotient = div128by64(dividend_hi, dividend_lo, frac_b);

        let mut char_r = char_a - char_b + 64;
        let result_sign = sign_a ^ sign_b;

        if quotient == 0 {
            return Some(Scalar::zero(dbl));
        }
        postnormalize(&mut quotient, &mut char_r);
        Some(pack_scalar(result_sign, char_r, quotient, dbl))
    }

    /// halmat_scalar_from_double — inverse of to_double (not a
    /// primary-source algorithm; stock header). Used for READ parsing.
    pub fn from_double(value: f64, double_precision: bool) -> Scalar {
        if value == 0.0 {
            return Scalar::zero(double_precision);
        }
        let sign: u32 = if value < 0.0 { 1 } else { 0 };
        let mut mag = if value < 0.0 { -value } else { value };
        let mut characteristic = 64i32;

        while mag >= 1.0 {
            mag /= 16.0;
            characteristic += 1;
        }
        while mag < 0.0625 {
            mag *= 16.0;
            characteristic -= 1;
        }

        let mut frac = (mag * 72057594037927936.0f64 /* 2^56 */ + 0.5) as u64;
        if frac >= 1u64 << 56 {
            frac >>= 4;
            characteristic += 1;
        }
        characteristic = characteristic.clamp(0, 127);

        if frac == 0 {
            return Scalar::zero(double_precision);
        }
        pack_scalar(sign, characteristic, frac, double_precision)
    }

    /// halmat_scalar_format — WRITE-statement/STOC fixed-width field
    /// (class-2/STOC.md + USA003087 App. F zero rule): blank/'-' sign,
    /// 7 fractional digits single / 16 double, exact-zero special case,
    /// total field width 14/23 with blank padding.
    pub fn format(s: Scalar) -> String {
        let frac_digits = if s.double_precision { 16 } else { 7 };
        let width = if s.double_precision { 23 } else { 14 };
        let value = Scalar::to_double(s);

        if value == 0.0 {
            // USA003087 App. F: exact zero formats as " 0.0" padded to
            // the usual fixed field width (blank-padded, not zero-padded).
            return format!("{:<width$}", " 0.0", width = width);
        }

        let sign = if value < 0.0 { '-' } else { ' ' };
        let mut mag = if value < 0.0 { -value } else { value };
        let mut exponent = mag.log10().floor() as i32;
        // Stock does mag /= pow(10.0, exponent): ONE correctly-rounded
        // libm pow. Rust's built-in powi is repeated-squaring (multiple
        // roundings) and lands 1 ULP off at 17 digits — decimal parse
        // IS correctly rounded (Eisel-Lemire), matching glibc pow for
        // exact powers of ten.
        mag /= format!("1e{}", exponent).parse::<f64>().unwrap();
        if mag >= 10.0 {
            mag /= 10.0;
            exponent += 1;
        } // guard rounding at the boundary
        if mag < 1.0 {
            mag *= 10.0;
            exponent -= 1;
        }

        let exp_sign = if exponent < 0 { '-' } else { '+' };
        let exp_abs = if exponent < 0 { -exponent } else { exponent };
        format!("{sign}{mag:.prec$}E{exp_sign}{exp_abs:02}", prec = frac_digits)
    }
}

/// halmat_double_to_integer_wide
pub fn double_to_integer_wide(raw: f64) -> i32 {
    let d = round_to_integer(raw);
    if d > 2147483647.0 {
        return i32::MAX;
    }
    if d < -2147483648.0 {
        return i32::MIN;
    }
    d as i32
}

/// value.c's shared rounding core: round to nearest, exact-.5 ties
/// truncate toward zero. No clamping (callers apply their own).
fn round_to_integer(raw: f64) -> f64 {
    let mut d = raw.trunc();
    let frac = raw - d; // signed remainder, |frac| < 1
    if frac.abs() > 0.5 {
        d += if raw >= 0.0 { 1.0 } else { -1.0 };
    }
    d
}

fn hex_digit_count64(mut v: u64) -> u32 {
    let mut n = 0;
    while v != 0 {
        n += 1;
        v >>= 4;
    }
    n
}

/// Shared postnormalize step: bring a nonzero fraction to exactly 14 hex
/// digits (56 bits), adjusting the characteristic; clamp to [0,127].
fn postnormalize(frac: &mut u64, characteristic: &mut i32) {
    let k = hex_digit_count64(*frac);
    const MAX_HEX_DIGITS: u32 = 14;
    if k > MAX_HEX_DIGITS {
        *frac >>= 4 * (k - MAX_HEX_DIGITS);
        *characteristic += (k - MAX_HEX_DIGITS) as i32;
    } else if k < MAX_HEX_DIGITS {
        *frac <<= 4 * (MAX_HEX_DIGITS - k);
        *characteristic -= (MAX_HEX_DIGITS - k) as i32;
    }
    *characteristic = (*characteristic).clamp(0, 127);
}

fn pack_scalar(sign: u32, characteristic: i32, frac: u64, dbl: bool) -> Scalar {
    if dbl {
        Scalar {
            double_precision: true,
            msw: (sign << 31) | ((characteristic as u32) << 24) | (((frac >> 32) & 0x00FF_FFFF) as u32),
            lsw: (frac & 0xFFFF_FFFF) as u32,
        }
    } else {
        let short_frac = frac >> 32; // top 6 hex digits only
        Scalar {
            double_precision: false,
            msw: (sign << 31) | ((characteristic as u32) << 24) | (short_frac as u32 & 0x00FF_FFFF),
            lsw: 0,
        }
    }
}

/// Portable 64x64->128 unsigned multiply (schoolbook 32-bit limbs).
fn mul64x64(a: u64, b: u64) -> (u64, u64) {
    let a_lo = a & 0xFFFF_FFFF;
    let a_hi = a >> 32;
    let b_lo = b & 0xFFFF_FFFF;
    let b_hi = b >> 32;

    let lo_lo = a_lo * b_lo;
    let hi_lo = a_hi * b_lo;
    let lo_hi = a_lo * b_hi;
    let hi_hi = a_hi * b_hi;

    let cross = (lo_lo >> 32) + (hi_lo & 0xFFFF_FFFF) + (lo_hi & 0xFFFF_FFFF);
    let lo = (cross << 32) | (lo_lo & 0xFFFF_FFFF);
    let hi = hi_hi + (hi_lo >> 32) + (lo_hi >> 32) + (cross >> 32);
    (hi, lo)
}

/// Portable 128-by-64 unsigned restoring division, 64-bit quotient.
fn div128by64(dividend_hi: u64, dividend_lo: u64, divisor: u64) -> u64 {
    let mut remainder: u64 = 0;
    let mut quotient: u64 = 0;
    for i in (0..128).rev() {
        let bit = if i >= 64 {
            (dividend_hi >> (i - 64)) & 1
        } else {
            (dividend_lo >> i) & 1
        };
        remainder = (remainder << 1) | bit;
        if remainder >= divisor {
            remainder -= divisor;
            if i < 64 {
                quotient |= 1u64 << i;
            }
        }
    }
    quotient
}
