//! Port of stock `hal_random.c`/`hal_random.h` (yaHALMAT2 H2 tier):
//! bit-exact RUNASM/RANDOM.asm replication (RANDOM/RANDOMG built-ins)
//! plus the shared extended-precision IBM hex-float primitives
//! (hrfp_addE/subE/mulQeE/mulE/divE/cvfl) that every other H2 RUNASM
//! port (and future H3 dispatch) rides on.

use crate::fpu::FpuState;
use crate::value::Scalar;

const FRAC56_MASK: u64 = (1u64 << 56) - 1;
const FRAC56_TOP_HEX_MASK: u64 = 0xFu64 << 52;

fn gsign(f: &Scalar) -> i32 {
    if f.msw & 0x8000_0000 != 0 {
        -1
    } else {
        1
    }
}

fn ssign(f: &mut Scalar, x: i32) {
    if x <= 0 {
        f.msw |= 0x8000_0000;
    } else {
        f.msw &= 0x7FFF_FFFF;
    }
}

fn gexp(f: &Scalar) -> i32 {
    (((f.msw >> 24) & 0x7F) as i32) - 64
}

fn sexp(f: &mut Scalar, x: i32) {
    f.msw = (f.msw & 0x80FF_FFFF) | ((((x as u32).wrapping_add(64)) & 0x7F) << 24);
}

fn gfracbits(f: &Scalar) -> u64 {
    (((f.msw & 0x00FF_FFFF) as u64) << 32) | f.lsw as u64
}

fn sfrac(f: &mut Scalar, v: u64) {
    let v = v & FRAC56_MASK;
    f.msw = (f.msw & 0xFF00_0000) | (((v >> 32) & 0x00FF_FFFF) as u32);
    f.lsw = (v & 0xFFFF_FFFF) as u32;
}

fn normalize(f: &mut Scalar) {
    let mut frac = gfracbits(f);
    if frac == 0 {
        return;
    }
    while frac & FRAC56_TOP_HEX_MASK == 0 {
        frac <<= 4;
        let e = gexp(f) - 1;
        sexp(f, e);
    }
    sfrac(f, frac);
}

fn hrfp_zero() -> Scalar {
    Scalar { double_precision: true, msw: 0, lsw: 0 }
}

/// hrfp_cvfl — CVFL F0,R6 (32-bit integer to short IBM hex float).
pub fn hrfp_cvfl(x: i32) -> Scalar {
    if x == 0 {
        return hrfp_zero();
    }
    let mut res = hrfp_zero();
    let neg = x < 0;
    let mag: u32 = if neg {
        ((x as u32) ^ 0xFFFF_FFFF).wrapping_add(1)
    } else {
        x as u32
    };
    // msw's low 24 bits = mag>>8, lsw's top byte = mag's low byte.
    res.msw = (mag >> 8) & 0x00FF_FFFF;
    res.lsw = (mag & 0xFF) << 24;
    if neg {
        ssign(&mut res, -1);
    }
    sexp(&mut res, 4);
    normalize(&mut res);
    res
}

/// Shared add/subtract core (floatIBM.c's addsubE + pack_addsub_result).
/// Exponent overflow/underflow is not signaled (stock scope note: the
/// extended-pair paths never approach it in the ported RTL algorithms).
fn hrfp_addsub(x_in: &Scalar, y_in: &Scalar, subtract_b: bool) -> Scalar {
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
                a_mant = if shift >= 14 { 0 } else { a_mant >> (shift * 4) };
                if a_mant == 0 {
                    a_sign = b_sign;
                    a_mant = b_mant;
                    let mut r = hrfp_zero();
                    if a_sign {
                        ssign(&mut r, -1);
                    }
                    sexp(&mut r, a_exp - 64);
                    sfrac(&mut r, a_mant);
                    return r;
                }
            }
            b_mant <<= 4;
        } else {
            let shift = a_exp - b_exp - 1;
            if shift > 0 {
                b_mant = if shift >= 14 { 0 } else { b_mant >> (shift * 4) };
                if b_mant == 0 {
                    let mut r = hrfp_zero();
                    if a_sign {
                        ssign(&mut r, -1);
                    }
                    sexp(&mut r, a_exp - 64);
                    sfrac(&mut r, a_mant);
                    return r;
                }
            }
            a_mant <<= 4;
        }

        let r_mant: u64;
        let r_sign: bool;
        if a_sign == b_sign {
            r_sign = a_sign;
            r_mant = a_mant.wrapping_add(b_mant);
        } else if a_mant == b_mant {
            return hrfp_zero();
        } else if a_mant > b_mant {
            r_sign = a_sign;
            r_mant = a_mant - b_mant;
        } else {
            r_sign = b_sign;
            r_mant = b_mant - a_mant;
        }

        let mut r_mant = r_mant;
        let mut a_exp = a_exp;
        if r_mant & (0xFu64 << 60) != 0 {
            r_mant >>= 8;
            a_exp += 1;
        } else if r_mant & (0xFu64 << 56) != 0 {
            r_mant >>= 4;
        } else {
            a_exp -= 1;
            if r_mant == 0 {
                return hrfp_zero();
            }
            while r_mant & FRAC56_TOP_HEX_MASK == 0 {
                r_mant <<= 4;
                a_exp -= 1;
            }
        }

        let mut r = hrfp_zero();
        if r_sign {
            ssign(&mut r, -1);
        }
        sexp(&mut r, a_exp - 64);
        sfrac(&mut r, r_mant);
        return r;
    }

    if b_zero && a_zero {
        return hrfp_zero();
    }
    let mut a_mant = a_mant;
    let mut a_exp = a_exp;
    let mut a_sign = a_sign;
    if a_zero {
        a_sign = b_sign;
        a_exp = b_exp;
        a_mant = b_mant;
    }
    // needsRenorm passthrough (operand already normalized on entry).
    let mut r = hrfp_zero();
    if a_sign {
        ssign(&mut r, -1);
    }
    sexp(&mut r, a_exp - 64);
    sfrac(&mut r, a_mant);
    r
}

/// AED (Add Extended Double)
pub fn hrfp_add_e(x: &Scalar, y: &Scalar) -> Scalar {
    hrfp_addsub(x, y, false)
}

/// SED (Subtract Extended Double)
pub fn hrfp_sub_e(x: &Scalar, y: &Scalar) -> Scalar {
    hrfp_addsub(x, y, true)
}

fn round_once(mant: &mut u64, biased_exp: &mut i32) {
    let mut rounded = *mant + (1u64 << 24);
    if rounded & (1u64 << 56) != 0 {
        rounded >>= 4;
        *biased_exp += 1;
    }
    *mant = rounded & !((1u64 << 25) - 1);
}

/// MED (Multiply Extended, rounded to 31 bits per operand first).
pub fn hrfp_mul_qe_e(x: &Scalar, y: &Scalar) -> Scalar {
    let mut x_frac = gfracbits(x);
    let mut y_frac = gfracbits(y);
    if x_frac == 0 || y_frac == 0 {
        return hrfp_zero();
    }

    let result_sign = gsign(x) * gsign(y);
    let mut x_exp = gexp(x) + 64;
    let mut y_exp = gexp(y) + 64;
    while x_frac & FRAC56_TOP_HEX_MASK == 0 {
        x_frac <<= 4;
        x_exp -= 1;
    }
    while y_frac & FRAC56_TOP_HEX_MASK == 0 {
        y_frac <<= 4;
        y_exp -= 1;
    }

    round_once(&mut x_frac, &mut x_exp);
    round_once(&mut y_frac, &mut y_exp);

    let a31 = x_frac >> 25;
    let b31 = y_frac >> 25;
    let prod = a31 * b31;
    let target = prod >> 6;

    if target == 0 {
        return hrfp_zero();
    }

    let r_mant: u64;
    let r_exp: i32;
    if target & FRAC56_TOP_HEX_MASK != 0 {
        r_mant = target & FRAC56_MASK;
        r_exp = x_exp + y_exp - 64;
    } else {
        r_mant = (prod >> 2) & FRAC56_MASK;
        r_exp = x_exp + y_exp - 65;
    }

    let mut result = hrfp_zero();
    if result_sign < 0 {
        ssign(&mut result, -1);
    }
    sexp(&mut result, r_exp - 64);
    sfrac(&mut result, r_mant);
    result
}

/// ME/MER (Multiply Extended, exact 56x56 product truncated to 56 bits,
/// no guard digit — the MED-vs-ME distinction is real hardware's).
pub fn hrfp_mul_e(x: &Scalar, y: &Scalar) -> Scalar {
    let mut x_frac = gfracbits(x);
    let mut y_frac = gfracbits(y);
    if x_frac == 0 || y_frac == 0 {
        return hrfp_zero();
    }

    let result_sign = gsign(x) * gsign(y);
    let mut x_exp = gexp(x) + 64;
    let mut y_exp = gexp(y) + 64;
    while x_frac & FRAC56_TOP_HEX_MASK == 0 {
        x_frac <<= 4;
        x_exp -= 1;
    }
    while y_frac & FRAC56_TOP_HEX_MASK == 0 {
        y_frac <<= 4;
        y_exp -= 1;
    }

    let prod = (x_frac as u128) * (y_frac as u128);

    let r_mant: u64;
    let r_exp: i32;
    if prod & (0xFu128 << 108) != 0 {
        r_mant = ((prod >> 56) as u64) & FRAC56_MASK;
        r_exp = x_exp + y_exp - 64;
    } else {
        r_mant = ((prod >> 52) as u64) & FRAC56_MASK;
        r_exp = x_exp + y_exp - 65;
    }
    if r_mant == 0 {
        return hrfp_zero();
    }

    let mut result = hrfp_zero();
    if result_sign < 0 {
        ssign(&mut result, -1);
    }
    sexp(&mut result, r_exp - 64);
    sfrac(&mut result, r_mant);
    result
}

/// DER/DE (Divide Extended) — truncating, no guard digit. Divide-by-zero
/// is not handled (unreachable for the ported callers, stock note).
pub fn hrfp_div_e(x: &Scalar, y: &Scalar) -> Scalar {
    let x_frac = gfracbits(x);
    let y_frac = gfracbits(y);
    if x_frac == 0 {
        return hrfp_zero();
    }

    let result_sign = gsign(x) * gsign(y);
    let mut x_frac = x_frac;
    let mut y_frac = y_frac;
    let mut x_exp = gexp(x) + 64;
    let mut y_exp = gexp(y) + 64;
    while x_frac & FRAC56_TOP_HEX_MASK == 0 {
        x_frac <<= 4;
        x_exp -= 1;
    }
    while y_frac & FRAC56_TOP_HEX_MASK == 0 {
        y_frac <<= 4;
        y_exp -= 1;
    }

    let dividend = (x_frac as u128) << 56;
    let mut quot = (dividend / y_frac as u128) as u64;
    let mut r_exp = x_exp - y_exp + 64;
    while quot >> 56 != 0 {
        quot >>= 4;
        r_exp += 1;
    }
    while quot != 0 && quot & FRAC56_TOP_HEX_MASK == 0 {
        quot <<= 4;
        r_exp -= 1;
    }
    let r_mant = quot & FRAC56_MASK;
    if r_mant == 0 {
        return hrfp_zero();
    }

    let mut result = hrfp_zero();
    if result_sign < 0 {
        ssign(&mut result, -1);
    }
    sexp(&mut result, r_exp - 64);
    sfrac(&mut result, r_mant);
    result
}

/// hal_random_state_t — RANDOM.asm's own persistent LCG state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomState {
    pub seed: i32,
}

impl RandomState {
    /// hal_random_init: SEED DC F'1435'
    pub fn init() -> RandomState {
        RandomState { seed: 1435 }
    }
}

/// RUNASM/RANDOM.asm's RANU, shared by RANDOM and RANDOMG alike.
fn ranu_raw(rng: &mut RandomState, fpu: &mut FpuState) -> Scalar {
    // Net effect of M R6,SEED / SRDA R6,1 / LR: truncating 32-bit
    // multiply by 65539 (id 36 derivation), then the NEGMAX signed
    // fixup for a negative product.
    let product = 65539i64.wrapping_mul(rng.seed as i64);
    let mut r6 = (product as u64 & 0xFFFF_FFFF) as u32 as i32;
    if r6 < 0 {
        r6 = (r6 as u32).wrapping_sub(0x8000_0000) as i32;
    }
    rng.seed = r6; // ST R6,SEED

    let f0 = hrfp_cvfl(r6); // CVFL F0,R6 — stores F0's half only
    // MED F0,=X'3D20000000000000' (=2^-15) reads F0:F1 as one extended
    // pair — F1 is the shared register-file leak (hal_fpu.h).
    let v1 = Scalar { double_precision: true, msw: f0.msw, lsw: fpu.f1 };
    let v2 = Scalar { double_precision: true, msw: 0x3D20_0000, lsw: 0 };
    let result = hrfp_mul_qe_e(&v1, &v2);
    fpu.f1 = result.lsw; // MED sets F1 too — carries into the next draw
    result
}

/// HAL/S `X = RANDOM;` — one RANU draw (double-precision SCALAR).
pub fn next(rng: &mut RandomState, fpu: &mut FpuState) -> Scalar {
    ranu_raw(rng, fpu)
}

/// HAL/S `X = RANDOMG;` — twelve RANU draws summed, recentered -6.0
/// (Irwin-Hall Gaussian), per RANDOM.asm's RANDG entry point.
pub fn nextg(rng: &mut RandomState, fpu: &mut FpuState) -> Scalar {
    let mut acc = hrfp_zero();
    for _ in 0..12 {
        let ru = ranu_raw(rng, fpu);
        acc = hrfp_add_e(&acc, &ru);
    }
    // 6.0's exact IBM hex-float pattern (0x41600000/0), a compile-time
    // constant in the stock source — not a runtime conversion.
    let six = Scalar { double_precision: true, msw: 0x4160_0000, lsw: 0 };
    let result = hrfp_sub_e(&acc, &six);
    // LER F0,F2 ; LER F1,F3 "FAKE D.P. LOAD" — leaks result.lsw to F1.
    fpu.f1 = result.lsw;
    result
}
