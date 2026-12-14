//! Port of stock `hal_matrix.c`/`hal_matrix.h` (yaHALMAT2 H2 tier):
//! RUNASM/MM14SN + MM14S3 + MM12SN (single precision) and MM14DN +
//! MM14D3 (double precision) — the MATRIX**(-1)/INVERSE and DETERMINANT
//! built-ins. All arithmetic rides the shared hrfp_* primitives.

use crate::fpu::FpuState;
use crate::random::{hrfp_add_e, hrfp_div_e, hrfp_mul_e, hrfp_mul_qe_e, hrfp_sub_e};
use crate::value::Scalar;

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

/// hal_matrix_determinant_single — MM12SN.asm general-N (n>=4) path ONLY
/// (real HALSFC dispatch: N==2/N==3 go elsewhere; caller owns that).
pub fn determinant_single(inm: &[Scalar], n: usize) -> Scalar {
    let mut m = [[0u32; HAL_MATRIX_MAX_N]; HAL_MATRIX_MAX_N];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = inm[i * n + j].msw;
        }
    }
    let mut det = 0x4110_0000u32; // LFLI F4,1

    for k in 0..n - 1 {
        let mut big = 0u32;
        let mut i1 = k;
        let mut j1 = k;
        for i in k..n {
            for j in k..n {
                let cand_abs = mx_abs(m[i][j]);
                if (cand_abs as i32) > (big as i32) {
                    big = cand_abs;
                    i1 = i;
                    j1 = j;
                }
            }
        }

        if i1 != k {
            det = mx_negate_ws(det); // LECR F4,F4
            for j in k..n {
                let t = m[k][j];
                m[k][j] = m[i1][j];
                m[i1][j] = t;
            }
        }
        if j1 != k {
            det = mx_negate_ws(det); // LECR F4,F4
            for i in k..n {
                let t = m[i][k];
                m[i][k] = m[i][j1];
                m[i][j1] = t;
            }
        }

        let pivot = m[k][k]; // LE F0,A(K,K)
        det = mx_mul(det, pivot); // MER F4,F0
        let recip = mx_div(0x4110_0000, pivot); // LFLI F0,1 ; DER F0,F4

        for i in k + 1..n {
            let temp1 = mx_mul(mx_negate_ws(m[i][k]), recip); // LECR ; MER
            for j in k + 1..n {
                let prod = mx_mul(m[k][j], temp1); // MER F4,F2
                m[i][j] = mx_add(prod, m[i][j]); // AE F4,A(I,J)
            }
        }
    }
    det = mx_mul(det, m[n - 1][n - 1]); // final ME F4,A(N,N)

    Scalar { double_precision: false, msw: det, lsw: 0 }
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
