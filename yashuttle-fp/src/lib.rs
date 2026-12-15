//! IBM hexadecimal floating-point (System/360-style) — Rust port of
//! yaGPC2 `src/floatIBM.c` (ragc #48 row 13, batch sw-149, tier fp).
//!
//! Straight transcription of the stock C: same struct (big-endian 8 bytes),
//! same exception codes, same rounding/normalization paths, quirk for quirk
//! (see NOTES.md). The only structural difference: the C's portable
//! 64x64->128 `mul64x64` (written that way to avoid `__int128` for MSVC)
//! becomes Rust's native `u128` multiply — bit-identical result.
#![forbid(unsafe_code)]

/// POO 2.5.2 interrupt codes (stock floatIBM.h enum).
pub const FP_EXC_OK: i32 = 0;
pub const FP_EXC_SIGNIFICANCE: i32 = 0x0005;
pub const FP_EXC_EXP_UNDERFLOW: i32 = 0x0009;
pub const FP_EXC_CONVERT_OVERFLOW: i32 = 0x000A;
pub const FP_EXC_EXP_OVERFLOW: i32 = 0x000B;
pub const FP_EXC_DIVIDE: i32 = 0x000C;

const FRAC56_MASK: u64 = (1 << 56) - 1;
/// bits 52-55: top hex digit of a 56-bit fraction.
const FRAC56_TOP_HEX_MASK: u64 = 0xF << 52;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FloatIBM {
    /// big-endian; short precision fits in data8[0..3]
    pub data8: [u8; 8],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FloatIBMResult {
    pub result: FloatIBM,
    pub exc: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FloatIBMCvfxResult {
    pub result: i32,
    pub exc: i32,
}

pub fn zero() -> FloatIBM {
    FloatIBM { data8: [0; 8] }
}

pub fn from32(x: u32) -> FloatIBM {
    let mut f = zero();
    f.data8[0] = (x >> 24) as u8;
    f.data8[1] = (x >> 16) as u8;
    f.data8[2] = (x >> 8) as u8;
    f.data8[3] = x as u8;
    f
}

pub fn from64(x1: u32, x2: u32) -> FloatIBM {
    let mut f = zero();
    f.data8[0..4].copy_from_slice(&x1.to_be_bytes());
    f.data8[4..8].copy_from_slice(&x2.to_be_bytes());
    f
}

pub fn to32(f: &FloatIBM) -> u32 {
    u32::from_be_bytes([f.data8[0], f.data8[1], f.data8[2], f.data8[3]])
}

pub fn to64x(f: &FloatIBM) -> u32 {
    to32(f)
}

pub fn to64y(f: &FloatIBM) -> u32 {
    u32::from_be_bytes([f.data8[4], f.data8[5], f.data8[6], f.data8[7]])
}

/// +1 or -1
pub fn gsign(f: &FloatIBM) -> i32 {
    if f.data8[0] & 0x80 != 0 {
        -1
    } else {
        1
    }
}

/// x <= 0 -> negative (stock quirk: 0 means negative, not positive)
pub fn ssign(f: &mut FloatIBM, x: i32) {
    if x <= 0 {
        f.data8[0] = (f.data8[0] & 0x7f) | 0x80;
    } else {
        f.data8[0] &= 0x7f;
    }
}

/// unbiased characteristic
pub fn gexp(f: &FloatIBM) -> i32 {
    (f.data8[0] & 0x7f) as i32 - 64
}

pub fn sexp(f: &mut FloatIBM, x: i32) {
    f.data8[0] = (f.data8[0] & 0x80) | ((x + 64) as u8 & 0xff);
}

/// low 56 bits significant
pub fn gfracbits(f: &FloatIBM) -> u64 {
    let mut v = 0u64;
    for &b in &f.data8[1..] {
        v = (v << 8) | b as u64;
    }
    v
}

/// stores low 56 bits of v
pub fn sfrac(f: &mut FloatIBM, v: u64) {
    let v = v & FRAC56_MASK;
    for i in 0..7 {
        f.data8[1 + i] = (v >> (8 * (6 - i))) as u8;
    }
}

pub fn normalize(f: &mut FloatIBM) {
    let mut frac = gfracbits(f);
    if frac == 0 {
        return;
    }
    while frac & FRAC56_TOP_HEX_MASK == 0 {
        frac <<= 4;
        let e = gexp(f);
        sexp(f, e - 1);
    }
    sfrac(f, frac);
}

/* ------------------------------------------------------------------
 * IEEE754 double <-> FloatIBM
 * ---------------------------------------------------------------- */

pub fn from_float(x: f64) -> FloatIBM {
    if x == 0.0 {
        return zero();
    }
    let bits = x.to_bits();
    let sign = if (bits >> 63) & 1 == 1 { -1 } else { 1 };
    let exponent = ((bits >> 52) & 0x7FF) as i32 - 0x3FF;
    // 53-bit mantissa with the implicit leading 1 bit injected.
    let mantissa_bits = (bits & 0x000F_FFFF_FFFF_FFFF) | (1u64 << 52);

    let mut exp = exponent + 4;
    let mut frac_bits = mantissa_bits;

    // C %-truncation semantics: Rust's % matches for negative exp.
    let addl_bits = if exp % 4 != 0 {
        if exp < 0 {
            -(exp % 4)
        } else {
            4 - (exp % 4)
        }
    } else {
        0
    };
    exp += addl_bits;
    frac_bits >>= addl_bits;

    let mut f = zero();
    ssign(&mut f, sign);
    sexp(&mut f, exp / 4);
    sfrac(&mut f, frac_bits);
    normalize(&mut f);
    f
}

fn gfrac(f: &FloatIBM) -> f64 {
    let frac = gfracbits(f);
    // stock computes (double)high * pow(16,-6) + (double)low * pow(16,-14);
    // 16^-6 = 2^-24 and 16^-14 = 2^-56 are exact, so divide by the exact
    // powers of two instead of calling pow.
    let high = (frac >> 32) as f64 / 16777216.0; // 2^24
    let low = (frac & 0xFFFF_FFFF) as f64 / 72_057_594_037_927_936.0; // 2^56
    high + low
}

pub fn to_float(f: &FloatIBM) -> f64 {
    // stock: (double)gsign * gfrac * pow(16.0, (double)gexp); 16^e = 2^(4e)
    // with e in [-64,63] is always exact in f64, so powi is bit-identical.
    (gsign(f) as f64 * gfrac(f)) * 16f64.powi(gexp(f))
}

/* ------------------------------------------------------------------
 * Compare (POO 8.11 anomaly-aware)
 * ---------------------------------------------------------------- */

/// POO 8.11 hardware anomaly: false equality when the prealigned fraction
/// difference is exactly 0x8000000. Returns CC: 0=equal, 1=a>b, 3=a<b.
pub fn compe_anomalous(x: &FloatIBM, y: &FloatIBM) -> i32 {
    let a_sign = gsign(x) < 0;
    let a_exp = gexp(x) + 64;
    let mut a_mant = gfracbits(x);
    let b_sign = gsign(y) < 0;
    let b_exp = gexp(y) + 64;
    let mut b_mant = gfracbits(y);

    let a_zero = a_mant == 0;
    let b_zero = b_mant == 0;
    if a_zero && b_zero {
        return 0;
    }
    if a_zero {
        return if b_sign { 1 } else { 3 };
    }
    if b_zero {
        return if a_sign { 3 } else { 1 };
    }

    if a_exp == b_exp {
        a_mant <<= 4;
        b_mant <<= 4;
    } else if a_exp < b_exp {
        let shift = b_exp - a_exp - 1;
        if shift > 0 {
            if shift >= 14 {
                return if b_sign { 1 } else { 3 };
            }
            a_mant >>= shift * 4;
            if a_mant == 0 {
                return if b_sign { 1 } else { 3 };
            }
        }
        b_mant <<= 4;
    } else {
        let shift = a_exp - b_exp - 1;
        if shift > 0 {
            if shift >= 14 {
                return if a_sign { 3 } else { 1 };
            }
            b_mant >>= shift * 4;
            if b_mant == 0 {
                return if a_sign { 3 } else { 1 };
            }
        }
        a_mant <<= 4;
    }

    let r_mant: u64;
    let r_sign: bool;
    if a_sign != b_sign {
        r_mant = a_mant + b_mant;
        r_sign = a_sign;
    } else if a_mant >= b_mant {
        r_mant = a_mant - b_mant;
        r_sign = a_sign;
    } else {
        r_mant = b_mant - a_mant;
        r_sign = !a_sign;
    }

    if r_mant == 0x0800_0000 {
        return 0; // POO 8.11 anomaly
    }
    if r_mant == 0 {
        return 0;
    }
    if r_sign {
        3
    } else {
        1
    }
}

/* ------------------------------------------------------------------
 * Add/Subtract
 * ---------------------------------------------------------------- */

fn pack_addsub_result(
    sign: bool,
    mut biased_exp: i32,
    mut mant: u64,
    needs_renorm: bool,
) -> FloatIBMResult {
    if needs_renorm {
        if mant == 0 {
            return FloatIBMResult {
                result: zero(),
                exc: FP_EXC_SIGNIFICANCE,
            };
        }
        while mant & FRAC56_TOP_HEX_MASK == 0 {
            mant <<= 4;
            biased_exp -= 1;
        }
    }

    let mut result = zero();
    if biased_exp > 127 {
        if sign {
            ssign(&mut result, -1);
        }
        sexp(&mut result, (biased_exp & 0x7F) - 64);
        sfrac(&mut result, mant);
        return FloatIBMResult {
            result,
            exc: FP_EXC_EXP_OVERFLOW,
        };
    }
    if biased_exp < 0 {
        return FloatIBMResult {
            result,
            exc: FP_EXC_EXP_UNDERFLOW,
        };
    }
    if sign {
        ssign(&mut result, -1);
    }
    sexp(&mut result, biased_exp - 64);
    sfrac(&mut result, mant);
    FloatIBMResult {
        result,
        exc: FP_EXC_OK,
    }
}

fn addsub_e(x_in: &FloatIBM, y_in: &FloatIBM, subtract_b: bool) -> FloatIBMResult {
    let mut a_sign = gsign(x_in) < 0;
    let mut a_exp = gexp(x_in) + 64;
    let mut a_mant = gfracbits(x_in);
    let mut b_sign = gsign(y_in) < 0;
    let b_exp = gexp(y_in) + 64;
    let mut b_mant = gfracbits(y_in);
    if subtract_b {
        b_sign = !b_sign;
    }

    let a_zero = a_mant == 0;
    let b_zero = b_mant == 0;

    if !b_zero && !a_zero {
        if a_exp == b_exp {
            a_mant <<= 4;
            b_mant <<= 4;
        } else if a_exp < b_exp {
            let shift = b_exp - a_exp - 1;
            a_exp = b_exp;
            if shift > 0 {
                if shift >= 14 {
                    a_mant = 0;
                } else {
                    a_mant >>= shift * 4;
                }
                if a_mant == 0 {
                    return pack_addsub_result(b_sign, a_exp, b_mant, false);
                }
            }
            b_mant <<= 4;
        } else {
            let shift = a_exp - b_exp - 1;
            if shift > 0 {
                if shift >= 14 {
                    b_mant = 0;
                } else {
                    b_mant >>= shift * 4;
                }
                if b_mant == 0 {
                    return pack_addsub_result(a_sign, a_exp, a_mant, false);
                }
            }
            a_mant <<= 4;
        }

        let mut r_mant: u64;
        let r_sign: bool;
        if a_sign == b_sign {
            r_sign = a_sign;
            r_mant = a_mant + b_mant;
        } else if a_mant == b_mant {
            return FloatIBMResult {
                result: zero(),
                exc: FP_EXC_SIGNIFICANCE,
            };
        } else if a_mant > b_mant {
            r_sign = a_sign;
            r_mant = a_mant - b_mant;
        } else {
            r_sign = b_sign;
            r_mant = b_mant - a_mant;
        }

        if r_mant & (0xF << 60) != 0 {
            r_mant >>= 8;
            a_exp += 1;
        } else if r_mant & (0xF << 56) != 0 {
            r_mant >>= 4;
        } else {
            a_exp -= 1;
            if r_mant == 0 {
                return FloatIBMResult {
                    result: zero(),
                    exc: FP_EXC_SIGNIFICANCE,
                };
            }
            while r_mant & FRAC56_TOP_HEX_MASK == 0 {
                r_mant <<= 4;
                a_exp -= 1;
            }
        }

        return pack_addsub_result(r_sign, a_exp, r_mant, false);
    }

    if b_zero && a_zero {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_SIGNIFICANCE,
        };
    }
    if a_zero {
        a_sign = b_sign;
        a_exp = b_exp;
        a_mant = b_mant;
    }
    pack_addsub_result(a_sign, a_exp, a_mant, true)
}

pub fn add_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    addsub_e(x, y, false)
}

pub fn sub_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    addsub_e(x, y, true)
}

pub fn comp_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBM {
    addsub_e(x, y, true).result
}

/* ------------------------------------------------------------------
 * Multiply
 * ---------------------------------------------------------------- */

/// Shared epilogue of mulE/mulQeE/mulQeS in the stock C: pack
/// {sign, biasedExp, mant} with the same overflow/underflow branches.
fn pack_mul(result_sign: i32, r_biased_exp: i32, r_mant: u64) -> FloatIBMResult {
    let mut result = zero();
    if r_biased_exp > 127 {
        if result_sign < 0 {
            ssign(&mut result, -1);
        }
        sexp(&mut result, (r_biased_exp & 0x7F) - 64);
        sfrac(&mut result, r_mant);
        return FloatIBMResult {
            result,
            exc: FP_EXC_EXP_OVERFLOW,
        };
    }
    if r_biased_exp < 0 {
        return FloatIBMResult {
            result,
            exc: FP_EXC_EXP_UNDERFLOW,
        };
    }
    if result_sign < 0 {
        ssign(&mut result, -1);
    }
    sexp(&mut result, r_biased_exp - 64);
    sfrac(&mut result, r_mant);
    FloatIBMResult {
        result,
        exc: FP_EXC_OK,
    }
}

/// normalized copies + shared prologue of the three multiplies.
fn mul_prologue(x: &FloatIBM, y: &FloatIBM) -> Option<(i32, u64, i32, u64, i32)> {
    let mut x_frac = gfracbits(x);
    let mut y_frac = gfracbits(y);
    if x_frac == 0 || y_frac == 0 {
        return None;
    }
    let result_sign = gsign(x) * gsign(y);
    let mut x_biased_exp = gexp(x) + 64;
    let mut y_biased_exp = gexp(y) + 64;
    while x_frac & FRAC56_TOP_HEX_MASK == 0 {
        x_frac <<= 4;
        x_biased_exp -= 1;
    }
    while y_frac & FRAC56_TOP_HEX_MASK == 0 {
        y_frac <<= 4;
        y_biased_exp -= 1;
    }
    Some((result_sign, x_frac, x_biased_exp, y_frac, y_biased_exp))
}

pub fn mul_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    let Some((result_sign, x_frac, x_biased_exp, y_frac, y_biased_exp)) =
        mul_prologue(x, y)
    else {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    };

    // Stock C builds the 112-bit product with a hand-rolled 64x64->128
    // mulhilo to dodge __int128 (MSVC); Rust's u128 is the same product.
    let prod = (x_frac as u128) * (y_frac as u128);
    let prod_hi = (prod >> 64) as u64;

    let r_mant: u64;
    let r_biased_exp: i32;
    // bits 108-111 of the 128-bit product == bits 44-47 of prodHi.
    if prod_hi & (0xFu64 << 44) != 0 {
        r_mant = (prod >> 56) as u64 & FRAC56_MASK;
        r_biased_exp = x_biased_exp + y_biased_exp - 64;
    } else {
        r_mant = (prod >> 52) as u64 & FRAC56_MASK;
        r_biased_exp = x_biased_exp + y_biased_exp - 65;
    }
    pack_mul(result_sign, r_biased_exp, r_mant)
}

fn round_once(mant: &mut u64, biased_exp: &mut i32) {
    let mut rounded = *mant + (1u64 << 24);
    if rounded & (1u64 << 56) != 0 {
        rounded >>= 4;
        *biased_exp += 1;
    }
    *mant = rounded & !((1u64 << 25) - 1);
}

/// AP-101S extended multiply (MEDR/MED), IBM-85-C67-001 8.x: multiply the
/// three most significant 28-bit partial-product pairs (AC, AD, BC); BD
/// does not participate. That is the whole difference from mulQeE (AP-101
/// C/M), which rounds each OPERAND to 31 bits before multiplying.
pub fn mul_qe_s(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    let Some((result_sign, x_frac, x_biased_exp, y_frac, y_biased_exp)) =
        mul_prologue(x, y)
    else {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    };

    const MASK28: u64 = (1 << 28) - 1;
    let a = x_frac >> 28;
    let b = x_frac & MASK28;
    let c = y_frac >> 28;
    let d = y_frac & MASK28;
    let ac = a * c;
    let mid = a * d + b * c;
    let inter = (ac << 8) + (mid >> 20);

    if inter == 0 {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    }

    let mut frac = (inter >> 8) & FRAC56_MASK;
    let mut r_biased_exp = x_biased_exp + y_biased_exp - 64;
    if frac & FRAC56_TOP_HEX_MASK == 0 {
        // postnormalize one hex digit within the intermediate, then truncate
        frac = (inter >> 4) & FRAC56_MASK;
        r_biased_exp -= 1;
    }
    pack_mul(result_sign, r_biased_exp, frac)
}

pub fn mul_qe_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    let Some((result_sign, mut x_frac, mut x_biased_exp, mut y_frac, mut y_biased_exp)) =
        mul_prologue(x, y)
    else {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    };

    round_once(&mut x_frac, &mut x_biased_exp);
    round_once(&mut y_frac, &mut y_biased_exp);

    if x_biased_exp > 127 || y_biased_exp > 127 {
        // stock quirk pinned: this branch stores NO fraction (stays zero).
        let mut result = zero();
        if result_sign < 0 {
            ssign(&mut result, -1);
        }
        // NOTES: verbatim stock overflow quirk (floatIBM.c:515); 127 & 0x7F folds equal operands.
        #[allow(clippy::eq_op)]
        sexp(&mut result, (127 & 0x7F) - 64);
        return FloatIBMResult {
            result,
            exc: FP_EXC_EXP_OVERFLOW,
        };
    }

    let a31 = x_frac >> 25;
    let b31 = y_frac >> 25;
    let prod = a31 * b31;
    let target = prod >> 6;

    if target == 0 {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    }

    let r_mant: u64;
    let r_biased_exp: i32;
    if target & FRAC56_TOP_HEX_MASK != 0 {
        r_mant = target & FRAC56_MASK;
        r_biased_exp = x_biased_exp + y_biased_exp - 64;
    } else {
        // The C/M postnormalize shifts the 62-bit intermediate and fills
        // low bits with ZEROS — it does not reach back into the product.
        r_mant = (target << 4) & FRAC56_MASK;
        r_biased_exp = x_biased_exp + y_biased_exp - 65;
    }
    pack_mul(result_sign, r_biased_exp, r_mant)
}

/* ------------------------------------------------------------------
 * Divide
 * ---------------------------------------------------------------- */

pub fn div_e(x: &FloatIBM, y: &FloatIBM) -> FloatIBMResult {
    let mut x_frac = gfracbits(x);
    let mut y_frac = gfracbits(y);

    if y_frac == 0 {
        // stock divide-by-zero sentinel: DEADBEEF DEADBEEF
        let result = FloatIBM {
            data8: [0xDE, 0xAD, 0xBE, 0xEF, 0xDE, 0xAD, 0xBE, 0xEF],
        };
        return FloatIBMResult {
            result,
            exc: FP_EXC_DIVIDE,
        };
    }
    if x_frac == 0 {
        return FloatIBMResult {
            result: zero(),
            exc: FP_EXC_OK,
        };
    }

    let result_sign = gsign(x) * gsign(y);
    let mut x_biased_exp = gexp(x) + 64;
    let mut y_biased_exp = gexp(y) + 64;
    while x_frac & FRAC56_TOP_HEX_MASK == 0 {
        x_frac <<= 4;
        x_biased_exp -= 1;
    }
    while y_frac & FRAC56_TOP_HEX_MASK == 0 {
        y_frac <<= 4;
        y_biased_exp -= 1;
    }

    let r_biased_exp: i32;
    if x_frac < y_frac {
        r_biased_exp = x_biased_exp - y_biased_exp + 64;
    } else {
        r_biased_exp = x_biased_exp - y_biased_exp + 65;
        y_frac <<= 4;
    }

    let mut wk2 = x_frac / y_frac;
    let mut wk = (x_frac - wk2 * y_frac) << 4;
    for _ in 0..13 {
        wk2 = (wk2 << 4) | (wk / y_frac);
        wk = (wk - (wk / y_frac) * y_frac) << 4;
    }
    let result_frac = (wk2 << 4) | (wk / y_frac);

    pack_mul(result_sign, r_biased_exp, result_frac)
}

/* ------------------------------------------------------------------
 * Convert
 * ---------------------------------------------------------------- */

pub fn cvfx(x: &FloatIBM) -> FloatIBMCvfxResult {
    if gfracbits(x) == 0 {
        return FloatIBMCvfxResult {
            result: 0,
            exc: FP_EXC_OK,
        };
    }

    let mut work = from64(to64x(x), to64y(x));
    normalize(&mut work);
    let sign = gsign(&work) < 0;
    let chr = (work.data8[0] & 0x7F) as i32;
    let mant = gfracbits(&work);

    let shift = 4 * chr - 296;

    // OVERFLOW STILL STORES, AND WHAT IT STORES IS THE TRUNCATION
    // (AP-101S sec.8.13; ledger #267) — pinned stock behavior.
    let overflow: bool;
    let low: u32;
    if shift > 8 {
        overflow = true;
        low = if shift >= 64 {
            0
        } else {
            (mant << shift) as u32
        };
    } else {
        let mag64 = if shift >= 0 {
            mant << shift
        } else {
            let rs = -shift;
            if rs >= 64 {
                0
            } else {
                mant >> rs
            }
        };
        low = (mag64 & 0xFFFF_FFFF) as u32;
        overflow = (mag64 >> 32) != 0 || (sign && low > 0x8000_0000) || (!sign && low > 0x7FFF_FFFF);
    }
    FloatIBMCvfxResult {
        result: if sign { low.wrapping_neg() as i32 } else { low as i32 },
        exc: if overflow { FP_EXC_CONVERT_OVERFLOW } else { FP_EXC_OK },
    }
}

pub fn cvfl(x: i32) -> FloatIBM {
    if x == 0 {
        return zero();
    }
    let mut res = zero();
    let mag: u32;
    if x < 0 {
        mag = (x as u32 ^ 0xFFFF_FFFF).wrapping_add(1);
        ssign(&mut res, -1);
    } else {
        mag = x as u32;
    }
    res.data8[1] = (mag >> 24) as u8;
    res.data8[2] = (mag >> 16) as u8;
    res.data8[3] = (mag >> 8) as u8;
    res.data8[4] = mag as u8;
    sexp(&mut res, 4);
    normalize(&mut res);
    res
}
