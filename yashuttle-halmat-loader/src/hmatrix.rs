//! Vendor copy (sw-164): the bit-exact RUNASM/MM14 matrix-inversion RTL
//! port from the yashuttle-halmat-math crate (H2 tier, stock
//! `hal_matrix.c` + value.c's hrfp_* extended primitives + hal_fpu.c's
//! FpuState), vendored verbatim because the poison harnesses copy THIS
//! crate standalone (a cross-crate path dep would break their build
//! gate). Bit-identity is pinned by the vendored algorithm's own math-
//! crate goldens plus the new errfix_matrix deck (INVERSE/MINV goldens
//! captured from the stock C oracle).

#![allow(dead_code)]

use crate::scalar::Scalar;

/// hal_fpu_state_t (hal_fpu.c: odd F-register companions; fresh init = 0)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FpuState {
    pub f1: u32,
    pub f3: u32,
    pub f5: u32,
    pub f7: u32,
}

impl FpuState {
    /// hal_fpu_init: zero = a fresh process's register reset (every odd
    /// register's first appearance in a program is 0 until an extended
    /// instruction first writes it — confirmed via a real yaGPC2 trace).
    pub fn init() -> FpuState {
        FpuState { f1: 0, f3: 0, f5: 0, f7: 0 }
    }
}

// ---- hrfp_* extended-precision IBM hex-float primitives (value.c) ----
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

// ---- MM14 inversion (hal_matrix.c) ----
const HAL_MATRIX_MAX_N: usize = 8;

fn mk(msw: u32, lsw: u32) -> Scalar {
    Scalar { double_precision: true, msw, lsw }
}

// Plain single-precision (msw-only) wrappers — a real single F-register
// has no paired low word, so every intermediate truncates back to 32 bits.
fn mx_mul(a: u32, b: u32) -> u32 {
    hrfp_mul_e(&mk(a, 0), &mk(b, 0)).msw
}
fn mx_div(a: u32, b: u32) -> u32 {
    hrfp_div_e(&mk(a, 0), &mk(b, 0)).msw
}
fn mx_add(a: u32, b: u32) -> u32 {
    hrfp_add_e(&mk(a, 0), &mk(b, 0)).msw
}
fn mx_sub(a: u32, b: u32) -> u32 {
    hrfp_sub_e(&mk(a, 0), &mk(b, 0)).msw
}
// LECR with the documented hardware bug: exact zero stays un-negated.
fn mx_negate_ws(a: u32) -> u32 {
    if a == 0 {
        a
    } else {
        a ^ 0x8000_0000
    }
}
fn mx_abs(a: u32) -> u32 {
    a & 0x7FFF_FFFF
}

/// hal_matrix_invert_single — MM14SN.asm (N==2 closed form, N==3 via
/// MM14S3/MM12S3 Sarrus, general-N complete-pivoting Gauss-Jordan).
/// `fpu` threads the N==2 branch's genuine F1 companion read/write
/// (id 51/72: the general/N==3 companions are modeled freshly-zeroed per
/// the corrected RTL). False for exactly-singular matrices.
pub fn invert_single(inm: &[Scalar], n: usize, fpu: &mut FpuState) -> Option<Vec<Scalar>> {
    if n == 0 || n > HAL_MATRIX_MAX_N {
        return None;
    }
    let n = n;
    let mut m = [[0u32; HAL_MATRIX_MAX_N]; HAL_MATRIX_MAX_N];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = inm[i * n + j].msw;
        }
    }
    let mut out = vec![Scalar::zero(false); n * n];

    if n == 2 {
        let (a, b, c, d) = (m[0][0], m[0][1], m[1][0], m[1][1]);
        // SEDR F0,F2 genuinely READS the incoming fpu->f1 as the
        // minuend's (ad's) companion half.
        let ad = mk(mx_mul(a, d), fpu.f1);
        let bc = mk(mx_mul(b, c), 0);
        let det_ext = hrfp_sub_e(&ad, &bc);
        fpu.f1 = det_ext.lsw;
        let det = det_ext.msw;
        if det == 0 {
            return None;
        }
        out[0] = Scalar { double_precision: false, msw: mx_div(d, det), lsw: 0 };
        out[1] = Scalar { double_precision: false, msw: mx_div(mx_negate_ws(b), det), lsw: 0 };
        out[2] = Scalar { double_precision: false, msw: mx_div(mx_negate_ws(c), det), lsw: 0 };
        out[3] = Scalar { double_precision: false, msw: mx_div(a, det), lsw: 0 };
        return Some(out);
    }

    if n == 3 {
        // MM12S3 Sarrus determinant in exact source instruction order.
        let (m11, m12, m13) = (m[0][0], m[0][1], m[0][2]);
        let (m21, m22, m23) = (m[1][0], m[1][1], m[1][2]);
        let (m31, m32, m33) = (m[2][0], m[2][1], m[2][2]);

        let mut det = mx_add(
            mx_add(
                mx_mul(mx_mul(m11, m22), m33),
                mx_mul(mx_mul(m12, m23), m31),
            ),
            mx_mul(mx_mul(m13, m21), m32),
        );
        det = mx_sub(
            mx_sub(det, mx_mul(mx_mul(m31, m22), m13)),
            mx_mul(mx_mul(m32, m23), m11),
        );
        det = mx_sub(det, mx_mul(mx_mul(m33, m21), m12));
        if det == 0 {
            return None; // AOUT: singular
        }

        // MM14S3's 9-way adjugate/DET division; each block's SEDR
        // companions freshly zeroed (id 72 corrected-RTL model), the
        // following DER a plain single divide on the difference's msw.
        let mut out9 = [0u32; 9];
        // (dest_is_f2: swap only changes operand order of the extended
        // subtract, both companions zero)
        let mut block = |dest_is_f2: bool, a: u32, b: u32, c: u32, d: u32, idx: usize| {
            let pa = mx_mul(a, b);
            let pb = mx_mul(c, d);
            let (va, vb) = if dest_is_f2 { (mk(pa, 0), mk(pb, 0)) } else { (mk(pb, 0), mk(pa, 0)) };
            let diff = hrfp_sub_e(&va, &vb);
            out9[idx] = mx_div(diff.msw, det);
        };
        block(true, m22, m33, m32, m23, 0); // I(1,1)
        block(false, m12, m33, m32, m13, 1); // I(1,2)
        block(true, m12, m23, m22, m13, 2); // I(1,3)
        block(false, m21, m33, m31, m23, 3); // I(2,1)
        block(true, m11, m33, m31, m13, 4); // I(2,2)
        block(false, m11, m23, m21, m13, 5); // I(2,3)
        block(true, m21, m32, m31, m22, 6); // I(3,1)
        block(false, m11, m32, m31, m12, 7); // I(3,2)
        block(true, m11, m22, m21, m12, 8); // I(3,3)

        for (o, v) in out9.iter().enumerate() {
            out[o] = Scalar { double_precision: false, msw: *v, lsw: 0 };
        }
        return Some(out);
    }

    // General N (>=4): complete (row+column) pivoting Gauss-Jordan.
    let mut isw = [0usize; HAL_MATRIX_MAX_N];
    let mut jsw = [0usize; HAL_MATRIX_MAX_N];

    for k in 0..n {
        let mut big = 0u32;
        let mut big_abs = 0u32;
        let mut i1 = k;
        let mut j1 = k;
        for i in k..n {
            for j in k..n {
                let cand_abs = mx_abs(m[i][j]);
                if (cand_abs as i32) > (big_abs as i32) {
                    big = m[i][j];
                    big_abs = cand_abs;
                    i1 = i;
                    j1 = j;
                }
            }
        }
        isw[k] = i1;
        jsw[k] = j1;
        if big == 0 {
            return None; // AOUT: genuinely singular (exact zero)
        }

        if i1 != k {
            for j in 0..n {
                let old_i1 = m[i1][j];
                let old_k = m[k][j];
                m[k][j] = old_i1;
                m[i1][j] = mx_negate_ws(old_k);
            }
        }
        if j1 != k {
            for i in 0..n {
                let old_k = m[i][k];
                let old_j1 = m[i][j1];
                m[i][j1] = mx_negate_ws(old_k);
                m[i][k] = old_j1;
            }
        }

        // DIVIDE KTH COLUMN, EXCEPT FOR KTH ELEMENT, BY -BIG.
        for i in 0..n {
            if i == k {
                continue;
            }
            m[i][k] = mx_div(mx_negate_ws(m[i][k]), big);
        }

        // REDUCE MATRIX — both AEDR companions freshly zeroed each step
        // (id 72 corrected-RTL model).
        for i in 0..n {
            if m[i][k] == 0 || i == k {
                continue;
            }
            for j in 0..n {
                if j == k {
                    continue;
                }
                let prod = mx_mul(m[i][k], m[k][j]);
                let sum = hrfp_add_e(&mk(m[i][j], 0), &mk(prod, 0));
                m[i][j] = sum.msw;
            }
        }

        // DIVIDE KTH ROW, EXCEPT FOR KTH ELEMENT, BY BIG; PIVOT -> RECIP.
        for j in 0..n {
            if j == k {
                continue;
            }
            m[k][j] = mx_div(m[k][j], big);
        }
        // LFLI F2,1 — 1.0 single
        m[k][k] = hrfp_div_e(&mk(0x4110_0000, 0), &mk(big, 0)).msw;
    }

    // FINAL ROW/COLUMN SWITCHES, K = n-1 down to 0.
    for k in (0..n).rev() {
        if jsw[k] != k {
            for j in 0..n {
                let old_k = m[k][j];
                let old_jsw = m[jsw[k]][j];
                m[k][j] = mx_negate_ws(old_jsw);
                m[jsw[k]][j] = old_k;
            }
        }
        if isw[k] != k {
            for i in 0..n {
                let old_k = m[i][k];
                let old_isw = m[i][isw[k]];
                m[i][k] = mx_negate_ws(old_isw);
                m[i][isw[k]] = old_k;
            }
        }
    }

    for i in 0..n {
        for j in 0..n {
            out[i * n + j] = Scalar { double_precision: false, msw: m[i][j], lsw: 0 };
        }
    }
    Some(out)
}
// Genuine extended-pair wrappers for the double-precision routines.
// mxd_mul is MED/MEDR (rounded), NOT the exact ME/MER the single path
// uses — a genuine primary-source distinction.
fn mxd_mul(a: Scalar, b: Scalar) -> Scalar {
    hrfp_mul_qe_e(&a, &b)
}
fn mxd_add(a: Scalar, b: Scalar) -> Scalar {
    hrfp_add_e(&a, &b)
}
fn mxd_sub(a: Scalar, b: Scalar) -> Scalar {
    hrfp_sub_e(&a, &b)
}
fn mxd_negate(mut a: Scalar) -> Scalar {
    if a.msw != 0 {
        a.msw ^= 0x8000_0000; // LECR bug workaround
    }
    a
}

/// mxd_qdedr — identical Newton-refined extended divide as
/// hal_transcendental.rs's qdedr_double (see that one's header comment).
fn mxd_qdedr(dividend: Scalar, divisor: Scalar) -> Scalar {
    let dividend_narrow = mk(dividend.msw, 0);
    let divisor_narrow = mk(divisor.msw, 0);
    let approx_msw = hrfp_div_e(&dividend_narrow, &divisor_narrow).msw; // DER narrow
    let approx = mk(approx_msw, dividend.lsw); // companion NOT written
    let mut err = hrfp_mul_qe_e(&approx, &divisor); // MED extended
    err = hrfp_sub_e(&err, &dividend); // SED extended
    let err_narrow = mk(err.msw, 0);
    let err_div_msw = hrfp_div_e(&err_narrow, &divisor_narrow).msw; // DE narrow
    let err_div = mk(err_div_msw, err.lsw); // companion = err's SED lsw
    hrfp_sub_e(&approx, &err_div) // SEDR
}

fn mxd_abs_msw(a: Scalar) -> u32 {
    a.msw & 0x7FFF_FFFF
}

/// hal_matrix_invert_double — MM14DN.asm (N==2 + general N) and
/// MM14D3.asm (N==3), genuine double precision, no odd-companion leak.
pub fn invert_double(inm: &[Scalar], n: usize) -> Option<Vec<Scalar>> {
    if n == 0 || n > HAL_MATRIX_MAX_N {
        return None;
    }
    let mut m = [[mk(0, 0); HAL_MATRIX_MAX_N]; HAL_MATRIX_MAX_N];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = mk(inm[i * n + j].msw, inm[i * n + j].lsw);
        }
    }
    let mut out = vec![mk(0, 0); n * n];

    if n == 2 {
        let (a, b, c, d) = (m[0][0], m[0][1], m[1][0], m[1][1]);
        let det = mxd_sub(mxd_mul(a, d), mxd_mul(b, c));
        if det.msw == 0 {
            return None;
        }
        let recip = mxd_qdedr(mk(0x4110_0000, 0), det); // LFLI F4,1 ; QDEDR
        out[0] = mxd_mul(d, recip);
        out[1] = mxd_mul(mxd_negate(b), recip);
        out[2] = mxd_mul(mxd_negate(c), recip);
        out[3] = mxd_mul(a, recip);
        return Some(out);
    }

    if n == 3 {
        let (m11, m12, m13) = (m[0][0], m[0][1], m[0][2]);
        let (m21, m22, m23) = (m[1][0], m[1][1], m[1][2]);
        let (m31, m32, m33) = (m[2][0], m[2][1], m[2][2]);

        let mut det = mxd_add(
            mxd_add(mxd_mul(mxd_mul(m11, m22), m33), mxd_mul(mxd_mul(m12, m23), m31)),
            mxd_mul(mxd_mul(m13, m21), m32),
        );
        det = mxd_sub(
            mxd_sub(det, mxd_mul(mxd_mul(m31, m22), m13)),
            mxd_mul(mxd_mul(m32, m23), m11),
        );
        det = mxd_sub(det, mxd_mul(mxd_mul(m33, m21), m12));
        if det.msw == 0 {
            return None;
        }
        let recip = mxd_qdedr(mk(0x4110_0000, 0), det);

        let mut out9 = [mk(0, 0); 9];
        let mut block = |a: Scalar, b: Scalar, c: Scalar, d: Scalar, idx: usize| {
            let diff = mxd_sub(mxd_mul(a, b), mxd_mul(c, d));
            out9[idx] = mxd_mul(diff, recip);
        };
        block(m22, m33, m32, m23, 0); // I(1,1)
        block(m32, m13, m12, m33, 1); // I(1,2)
        block(m12, m23, m22, m13, 2); // I(1,3)
        block(m31, m23, m21, m33, 3); // I(2,1)
        block(m11, m33, m31, m13, 4); // I(2,2)
        block(m21, m13, m11, m23, 5); // I(2,3)
        block(m21, m32, m31, m22, 6); // I(3,1)
        block(m31, m12, m11, m32, 7); // I(3,2)
        block(m11, m22, m21, m12, 8); // I(3,3)
        for i in 0..9 {
            out[i] = out9[i];
        }
        return Some(out);
    }

    // General N — same complete-pivoting Gauss-Jordan as MM14SN's, but
    // every operand a fresh LED pair, reciprocals via QDEDR.
    let mut isw = [0usize; HAL_MATRIX_MAX_N];
    let mut jsw = [0usize; HAL_MATRIX_MAX_N];

    for k in 0..n {
        let mut big = mk(0, 0);
        let mut big_abs = 0u32;
        let mut i1 = k;
        let mut j1 = k;
        for i in k..n {
            for j in k..n {
                let cand_abs = mxd_abs_msw(m[i][j]);
                if (cand_abs as i32) > (big_abs as i32) {
                    big = m[i][j];
                    big_abs = cand_abs;
                    i1 = i;
                    j1 = j;
                }
            }
        }
        isw[k] = i1;
        jsw[k] = j1;
        if big.msw == 0 {
            return None; // AOUT: genuinely singular
        }

        if i1 != k {
            for j in 0..n {
                let old_i1 = m[i1][j];
                let old_k = m[k][j];
                m[k][j] = old_i1;
                m[i1][j] = mxd_negate(old_k);
            }
        }
        if j1 != k {
            for i in 0..n {
                let old_k = m[i][k];
                let old_j1 = m[i][j1];
                m[i][j1] = mxd_negate(old_k);
                m[i][k] = old_j1;
            }
        }

        let recip = mxd_qdedr(mk(0x4110_0000, 0), big); // LFLI F0,1 ; QDEDR

        // DIVIDE KTH COLUMN (except pivot) BY -BIG via recip.
        for i in 0..n {
            if i == k {
                continue;
            }
            m[i][k] = mxd_mul(mxd_negate(m[i][k]), recip);
        }

        // REDUCE MATRIX.
        for i in 0..n {
            if m[i][k].msw == 0 || i == k {
                continue;
            }
            for j in 0..n {
                if j == k {
                    continue;
                }
                m[i][j] = mxd_add(m[i][j], mxd_mul(m[i][k], m[k][j]));
            }
        }

        // DIVIDE KTH ROW (except pivot) BY BIG; PIVOT -> RECIP.
        for j in 0..n {
            if j == k {
                continue;
            }
            m[k][j] = mxd_mul(m[k][j], recip);
        }
        m[k][k] = recip;
    }

    // FINAL ROW/COLUMN SWITCHES (JSW row, ISW column — opposite roles
    // from the forward pass, per MM14DN.asm's own REVERS label).
    for k in (0..n).rev() {
        if jsw[k] != k {
            for j in 0..n {
                let old_k = m[k][j];
                let old_jsw = m[jsw[k]][j];
                m[k][j] = mxd_negate(old_jsw);
                m[jsw[k]][j] = old_k;
            }
        }
        if isw[k] != k {
            for i in 0..n {
                let old_k = m[i][k];
                let old_isw = m[i][isw[k]];
                m[i][k] = mxd_negate(old_isw);
                m[i][isw[k]] = old_k;
            }
        }
    }

    for i in 0..n {
        for j in 0..n {
            out[i * n + j] = m[i][j];
        }
    }
    Some(out)
}

/// stock matrix_invert (interp.c 1863): any DOUBLE-declared element
/// routes to the MM14DN/MM14D3 double port, else MM14SN/MM14S3 single.
/// None = exactly-singular (or n>8): the caller applies the USA003090
/// App. C error-27 fixup (identity) via the ERON table.
pub fn matrix_invert(inm: &[crate::scalar::Scalar], n: usize, fpu: &mut FpuState) -> Option<Vec<crate::scalar::Scalar>> {
    if inm.iter().any(|s| s.double_precision) {
        invert_double(inm, n)
    } else {
        invert_single(inm, n, fpu)
    }
}

/// fill_identity_matrix (interp.c 1889): 1.0 on the diagonal, precision
/// of the widest input element.
pub fn fill_identity(src: &[crate::scalar::Scalar], n: usize) -> Vec<crate::scalar::Scalar> {
    let dbl = src.iter().take(n * n).any(|s| s.double_precision);
    let mut out = Vec::with_capacity(n * n);
    for r in 0..n {
        for c in 0..n {
            out.push(if r == c { crate::scalar::Scalar::from_integer(1, dbl) } else { crate::scalar::Scalar::zero(dbl) });
        }
    }
    out
}

// ----------------------------------------------------------------- SQRT
// hal_sqrt_single — vendored verbatim from the math crate's
// hal_transcendental.c port (RUNASM/SQRT.asm), sw-168: same standalone-
// vendor rationale as this file's header. Hyperbolic-approximation
// initial guess + two Newton passes; assumes X>0; id 71 leaks F1/F3
// onward through the shared FpuState.

const SQRT_CONST_A0: u32 = 0x21AE_7D00;
const SQRT_CONST_A1: u32 = 0x206B_9F40;
const SQRT_CONST_B0: u32 = 0xFF5B_02F1;
const SQRT_CONST_B1: u32 = 0xFFD6_C0BD;
const SQRT_CONST_C0: u32 = 0x35CF_C610;
const SQRT_CONST_C1: u32 = 0x75CF_C610;
const SQRT_CONST_ROUND: u32 = 0x0000_0001;
const SQRT_CONST_HALF: u32 = 0x4080_0000;

// A real single F-register has no paired low word: every single-operand
// intermediate truncates back to 32 bits (math crate's s_* wrappers).
fn exp_q31_div(hi: u32, lo: u32, divisor: u32) -> u32 {
    let d = divisor as i32;
    let dividend_bits = ((hi as u64) << 32) | lo as u64;
    let dividend = dividend_bits as i64;
    let raw = if d == -1 {
        (0u64.wrapping_sub(dividend as u64)) as i64
    } else {
        dividend / (d as i64)
    };
    (raw >> 1) as i32 as u32
}

fn sq_s(a: u32) -> Scalar {
    Scalar { double_precision: true, msw: a, lsw: 0 }
}
fn s_add(a: u32, b: u32) -> u32 {
    hrfp_add_e(&sq_s(a), &sq_s(b)).msw
}
fn s_mul(a: u32, b: u32) -> u32 {
    hrfp_mul_e(&sq_s(a), &sq_s(b)).msw
}
fn s_div(a: u32, b: u32) -> u32 {
    hrfp_div_e(&sq_s(a), &sq_s(b)).msw
}
fn s_sub(a: u32, b: u32) -> u32 {
    hrfp_sub_e(&sq_s(a), &sq_s(b)).msw
}

pub fn sqrt_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let mut f0 = x_in.msw; // INPUT F0
    let mut f2 = f0; // LER F2,F0

    // LFXR R7,F0 ; XR R6,R6 ; SLDL R6,7 ; SLL R6,24 — Q into R7's sign,
    // raw characteristic into R6's top byte.
    let mut r7 = f0;
    let mut r6: u32 = 0;
    {
        let pair64 = ((((r6 as u64) << 32) | r7 as u64)) << 7;
        r6 = (pair64 >> 32) as u32;
        r7 = (pair64 & 0xFFFF_FFFF) as u32;
    }
    r6 <<= 24;

    // LR R7,R7 ; BCF 5,GORP — Q=1 iff shifted R7 negative.
    let is_q1 = (r7 as i32) < 0;
    if is_q1 {
        r6 = r6.wrapping_add(0x0100u32 << 16); // AHI R6,X'0100'
    }

    // GORP: LR R5,R6 ; SRA R7,1 ; A R7,C ; L R6,B ; DR R6,R7 ; A R6,A ;
    // AR R6,R5 — DR's divisor is R7 itself (self-referential, trace-OK).
    let r5 = r6;
    r7 = ((r7 as i32) >> 1) as u32;
    r7 = r7.wrapping_add(if is_q1 { SQRT_CONST_C1 } else { SQRT_CONST_C0 });
    r6 = if is_q1 { SQRT_CONST_B1 } else { SQRT_CONST_B0 };
    r6 = exp_q31_div(r6, r7, r7);
    r6 = r6.wrapping_add(if is_q1 { SQRT_CONST_A1 } else { SQRT_CONST_A0 });
    r6 = r6.wrapping_add(r5);
    let mut f1 = r6; // LFLR F1,R6

    // TWO PASSES OF THE NEWTON-RAPHSON ITERATION.
    f0 = s_div(f0, f1); // DER F0,F1
    f0 = s_add(f0, f1); // AER F0,F1
    let f3 = SQRT_CONST_HALF; // LE F3,FHALF
    f0 = s_mul(f0, f3); // MER F0,F3
    f2 = s_div(f2, f0); // DER F2,F0

    // NHI R6,X'FF00' ; A R6,ROUND ; LFLR F1,R6 ; AER F0,F1 — R6 still
    // holds the approx's characteristic (nothing wrote R6 since LFLR).
    r6 = f1 & 0xFF00_0000;
    r6 = r6.wrapping_add(SQRT_CONST_ROUND);
    f1 = r6;
    f0 = s_add(f0, f1);

    f0 = s_sub(f0, f2); // SER F0,F2
    f0 = s_mul(f0, f3); // MER F0,F3
    f0 = s_add(f0, f2); // AER F0,F2 — ANSWER IN F0

    // id 71: F1/F3 leave as direct single loads — leak onward.
    fpu.f1 = f1;
    fpu.f3 = f3;

    Scalar { double_precision: false, msw: f0, lsw: 0 }
}
