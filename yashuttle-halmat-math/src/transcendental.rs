//! Port of stock `hal_transcendental.c`/`.h` (yaHALMAT2 H2 tier): the
//! bit-exact AP-101S RUNASM ports for EXP/LOG/ATANH/ASINH/SINH/COSH/
//! TANH/ACOSH/SQRT/DSQRT/TAN/DTAN/EATAN2/DATAN2 plus the shared QDEDR
//! extended divide. Every routine keeps the stock's instruction-order
//! register threading (see each function's comments for the quirks that
//! must NOT be "cleaned up"); odd-companion FPU state is threaded
//! exactly as documented in the stock headers.

use crate::fpu::FpuState;
use crate::random::{hrfp_add_e, hrfp_cvfl, hrfp_div_e, hrfp_mul_e, hrfp_mul_qe_e, hrfp_sub_e};
use crate::value::Scalar;

fn mk(msw: u32, lsw: u32) -> Scalar {
    Scalar { double_precision: true, msw, lsw }
}

/// LECR — negate with the documented hardware bug: exact zero stays
/// un-negated (EATAN2/MM14SN/SINH/TANH's own "WORKAROUND" comments).
fn negate_ws(a: u32) -> u32 {
    if a == 0 {
        a
    } else {
        a ^ 0x8000_0000
    }
}

// "Single" (msw-only) wrappers — a real single F-register has no paired
// low word, so every intermediate truncates back to 32 bits.
fn s_sub(a: u32, b: u32) -> u32 {
    hrfp_sub_e(&mk(a, 0), &mk(b, 0)).msw
}
fn s_mul(a: u32, b: u32) -> u32 {
    hrfp_mul_e(&mk(a, 0), &mk(b, 0)).msw
}
fn s_add(a: u32, b: u32) -> u32 {
    hrfp_add_e(&mk(a, 0), &mk(b, 0)).msw
}
fn s_div(a: u32, b: u32) -> u32 {
    hrfp_div_e(&mk(a, 0), &mk(b, 0)).msw
}

// ---------------------------------------------------------------- EXP

// EXP.asm's own DC constants (transcribed verbatim from RUNASM/EXP.asm).
const EXP_LOG2E_MSW: u32 = 0x415C_551D; // 4*LOG base 2 of e, double
const EXP_LOG2E_LSW: u32 = 0x94AE_0BF8;
const EXP_CH47_MSW: u32 = 0x4710_0000; // 16**7
const EXP_CONST_A: u32 = 0x576A_E119; // 87.417497 (B7)
const EXP_CONST_B: u32 = 0x269F_8E6B; // 617.97227 (B11)
const EXP_CONST_C: u32 = 0xB905_9003; // -0.03465736 (B-4)
const EXP_CONST_D: u32 = 0xB05C_FCE3; // -9.95459578 (B4)
const EXP_CONST_FONE: u32 = 0x0200_0000;
const EXP_CONST_ONE: u32 = 0x0110_0000;

/// MR/M (even-register multiply), Q31 fixed-point (yaGPC2 q31.c).
fn exp_q31_mul(a: u32, b: u32) -> (u32, u32) {
    let product = (a as i32 as i64) * (b as i32 as i64);
    let bits = (product as u64) << 1;
    ((bits >> 32) as u32, (bits & 0xFFFF_FFFF) as u32)
}

/// DR (register-pair divide), Q31 fixed-point; writes quotient only.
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

/// hal_exp_single — RUNASM/EXP.asm (BFNC selector 5). Domain guard
/// (X>174.673 / X<-180.218) is the caller's responsibility (stock conv).
pub fn exp_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    // INPUT F0 — a DOUBLE X is architecturally narrowed on load.
    let mut f0 = x_in.msw;

    // LER F2,F0: X's ORIGINAL sign, "positive" = sign clear AND
    // fraction nonzero (genuine hex-float BNP test).
    let x_positive = (f0 & 0x8000_0000 == 0) && (f0 & 0x00FF_FFFF != 0);

    // SER F1,F1 ; MED F0,LOG2E
    let log2e = mk(EXP_LOG2E_MSW, EXP_LOG2E_LSW);
    let med = hrfp_mul_qe_e(&mk(f0, 0), &log2e);
    let mut f1 = med.lsw;
    f0 = med.msw;

    // BM MINUS — CH47 (=16**7) bias trick separates 4R from S+T.
    let med_negative = f0 & 0x8000_0000 != 0;
    let ch47 = mk(EXP_CH47_MSW, 0);
    let pair = mk(f0, f1);
    let adj = if med_negative { hrfp_sub_e(&pair, &ch47) } else { hrfp_add_e(&pair, &ch47) };
    f0 = adj.msw;
    f1 = adj.lsw;

    // TOG: LFXR R1,F0 ; LFXR R3,F1 — pure bit-copies.
    let mut r1 = f0;
    let mut r3 = f1;

    // BNP NEG — X>0: one's-complement both halves to unify encodings.
    if x_positive {
        r1 = !r1;
        r3 = !r3;
    }

    // NEG: SLL R1,24 ; AHI R1,X'C000' (immediate lands in the HIGH halfword).
    r1 = r1 << 24;
    r1 = r1.wrapping_add(0xC000u32 << 16);

    // SR R2,R2 ; SLDL R2,2 — S down into R2, T up into R3.
    let mut r2: u32 = 0;
    {
        let pair64 = (((r2 as u64) << 32) | r3 as u64) << 2;
        r2 = (pair64 >> 32) as u32;
        r3 = (pair64 & 0xFFFF_FFFF) as u32;
    }
    // SLL R2,16 — S parked in R2's top halfword; the SRL R4,58 below
    // reads it back via register-indirect shift-count addressing.
    r2 <<= 16;
    r3 >>= 4; // SRL R3,4

    // LR R6,R3 ; MR R6,R6 ; SRDL R6,1 — R6:R7 <- T*T.
    let mut r6 = r3;
    let mut r7;
    (r6, r7) = exp_q31_mul(r6, r6);
    {
        let pair64 = (((r6 as u64) << 32) | r7 as u64) >> 1;
        r6 = (pair64 >> 32) as u32;
        r7 = (pair64 & 0xFFFF_FFFF) as u32;
    }

    // LR R4,R6 ; M R4,C ; SRA R4,1 — R4 <- C*T*T.
    let mut r4 = r6;
    // (low half of C*T*T lands in R5 here but is never read — R5 is
    // reloaded below, matching the stock register discipline)
    let mut r5: u32;
    r4 = exp_q31_mul(r4, EXP_CONST_C).0;
    r4 = ((r4 as i32) >> 1) as u32;

    // A R6,A ; LR R5,R6 ; L R6,B ; DR R6,R5 — R6 <- B/(A+T*T).
    r6 = r6.wrapping_add(EXP_CONST_A);
    r5 = r6;
    r6 = exp_q31_div(EXP_CONST_B, r7, r5);

    // SRL R3,1 ; SR R6,R3 ; A R6,D ; AR R6,R4.
    r3 >>= 1;
    r6 = r6.wrapping_sub(r3);
    r6 = r6.wrapping_add(EXP_CONST_D);
    r6 = r6.wrapping_add(r4);

    // LR R4,R3 ; SRL R4,1 ; DR R4,R6 ; SRA R4,4. `r5` deliberately NOT
    // reset — stale A+T*T reused as this DR's dividend low half (trace-
    // confirmed register carryover, not an oversight).
    r4 = r3 >> 1;
    r4 = exp_q31_div(r4, r5, r6);
    r4 = ((r4 as i32) >> 4) as u32;

    r4 = r4.wrapping_add(EXP_CONST_FONE); // A R4,FONE

    // SRL R4,58 — count 58 > 55 ceiling means the REAL shift comes from
    // R2's bits 16-21 (register-indirect shift count, still holding S).
    {
        let shift_count = (r2 >> 16) & 0x3F;
        r4 = if shift_count >= 32 { 0 } else { r4 >> shift_count };
    }

    r4 = r4.wrapping_sub(0xFFFF_FFFF); // S R4,ALLF (round, add 1)

    // C R4,FONE ; ... BL READY — compare captured before the shift.
    let carry_fixup_needed = !((r4 as i32) < (EXP_CONST_FONE as i32));
    r4 >>= 1; // SRL R4,1
    if carry_fixup_needed {
        r4 = EXP_CONST_ONE; // L R4,ONE ("FIXUP OCCURS HERE")
    }

    r4 = r4.wrapping_sub(r1); // READY: SR R4,R1 — multiply by 16**R

    fpu.f1 = f1; // leaks into whatever RTL call comes next
    Scalar { double_precision: false, msw: r4, lsw: 0 } // LFLR F0,R4
}

// ---------------------------------------------------------------- LOG

// LOG.asm's own DC constants.
const LOG_CONST_LIMIT: u32 = 0x5A82_79D8; // SQRT(2)/2
const LOG_CONST_ROUND: u32 = 0xF000_0000; // crafted low word for AEDR rounding
const LOG_CONST_LOGE2: u32 = 0x40B1_7219; // LOG(E)2 + FUDGE
const LOG_CONST_R: u32 = 0x408D_8BC7; // 0.55291413
const LOG_CONST_S: u32 = 0x416A_298C; // 6.6351437
const LOG_CONST_HALF: u32 = 0x4080_0000;
const LOG_CONST_QUARTER: u32 = 0x4040_0000;
const LOG_CONST_ONE: u32 = 0x4110_0000;

/// hal_log_single — RUNASM/LOG.asm (BFNC selector 6). Assumes X>0.
/// Returns single precision (lsw 0) but writes its genuine final f1
/// back to `*fpu`; a TOP-LEVEL call site resets F1 itself afterward
/// (stock header: internal ACALL LOG sites must NOT).
pub fn log_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let mut f0 = x_in.msw;
    let mut f1: u32 = 0; // SER F1,F1

    // LFXR R6,F0 ; SR R7,R7 ; SRDL R6,24 ; SRL R7,1
    let mut r6: u32;
    let mut r7: u32;
    {
        let pair64 = ((f0 as u64) << 32) >> 24;
        r6 = (pair64 >> 32) as u32;
        r7 = (pair64 & 0xFFFF_FFFF) as u32;
    }
    r7 >>= 1;

    // NCT R5,R7 — count leading duplicate bit pairs (renormalize M,
    // extract Q 0<=Q<=3; exec_NCT semantics).
    let r5: u32;
    {
        let mut v2 = r7;
        let mut count = 0u32;
        if v2 != 0 {
            while count < 32 {
                let bit0 = (v2 >> 31) & 1;
                let bit1 = (v2 >> 30) & 1;
                if bit0 != bit1 {
                    break;
                }
                v2 <<= 1;
                count += 1;
            }
        }
        r7 = v2;
        r5 = count << 16;
    }

    // SLL R6,18 ; SR R6,R5 — (4P-Q)+offset in R6's top halfword.
    r6 <<= 18;
    r6 = r6.wrapping_sub(r5);

    // LFLI F2,1 ; LE F3,HALF — default A=1,B=0 (M>SQRT(2)/2).
    let mut f2 = LOG_CONST_ONE;
    let mut f3 = LOG_CONST_HALF;
    // C R7,LIMIT ; BH POS — plain signed-32 compare (both positive here).
    if !((r7 as i32) > (LOG_CONST_LIMIT as i32)) {
        // LE F2,HALF ; LE F3,QUARTER ; AHI R6,X'FFFF' — A=1/2,B=1.
        f2 = LOG_CONST_HALF;
        f3 = LOG_CONST_QUARTER;
        r6 = r6.wrapping_add(0xFFFFu32 << 16);
    }
    r6 = r6.wrapping_add(0xFF00u32 << 16); // AHI R6,X'FF00'

    // SRL R7,7 ; AHI R7,X'4000' ; LFLR F0,R7 — float M into F0.
    r7 >>= 7;
    r7 = r7.wrapping_add(0x4000u32 << 16);
    f0 = r7;

    // LER F4,F0 ; SER F0,F2 — M-A.
    let mut f4 = f0;
    f0 = s_sub(f0, f2);

    if f0 != 0 {
        // BZ ELSPETH — Z!=0: W = 2Z = 2(M-A)/(M+A), rational approx.
        f4 = s_mul(f4, LOG_CONST_HALF); // ME F4,HALF
        f4 = s_add(f4, f3); // AER F4,F3
        f0 = s_div(f0, f4); // DER F0,F4

        let f2 = f0; // LER F2,F0
        f0 = s_mul(f0, f0); // MER F0,F0 — W**2

        f4 = s_sub(LOG_CONST_S, f0); // LE F4,S ; SER F4,F0
        f0 = s_mul(f0, LOG_CONST_R); // ME F0,R
        f0 = s_div(f0, f4); // DER F0,F4
        f0 = s_mul(f0, f2); // MER F0,F2

        // LE F3,ROUND ; AEDR F0,F2 — genuine extended add with the
        // crafted F3 low word.
        f3 = LOG_CONST_ROUND;
        let sum = hrfp_add_e(&mk(f0, f1), &mk(f2, f3));
        f0 = sum.msw;
        f1 = sum.lsw;
    }

    // ELSPETH: CVFL F2,R6 ; ME F2,LOGE2.
    let n = hrfp_cvfl(r6 as i32);
    let mut f2 = n.msw;
    f2 = s_mul(f2, LOG_CONST_LOGE2);

    // AEDR F0,F2 — F3 STILL ROUND's pattern (reused, trace-confirmed).
    let sum = hrfp_add_e(&mk(f0, f1), &mk(f2, f3));
    f0 = sum.msw;
    f1 = sum.lsw;

    // Declared "OUTPUT F0 SCALAR SP": the returned value is single; the
    // genuine f1 goes to the shared register file (stock header comment).
    fpu.f1 = f1;
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

// -------------------------------------------------------------- ATANH

// ATANH.asm's own DC constants.
const ATANH_CONST_ONE: u32 = 0x4110_0000;
const ATANH_CONST_TWO: u32 = 0x4120_0000;
const ATANH_CONST_SMALL: u32 = 0x4030_0000; // 0.1875
const ATANH_CONST_TINY: u32 = 0x3D2B_2329; // 4.1138977E-05
const ATANH_CONST_THIRD: u32 = 0x4055_5555;
const ATANH_CONST_FIFTH: u32 = 0x4033_3333;

/// hal_atanh_single — RUNASM/ATANH.asm (selector 46). Assumes |X|<1.
pub fn atanh_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let mut f0 = x_in.msw;
    let mut f2 = f0 & 0x7FFF_FFFF; // F2 = |X|

    // CE F2,TINY ; BL EXIT — too small to change the leading term.
    if (f2 as i32) < (ATANH_CONST_TINY as i32) {
        return Scalar { double_precision: false, msw: f0, lsw: 0 };
    }

    if (f2 as i32) <= (ATANH_CONST_SMALL as i32) {
        // Taylor: X + X**3/3 + X**5/5 (|X|**2/|X|**4 x signed X).
        f2 = s_mul(f2, f2); // |X|**2
        let mut f4 = f2;
        f4 = s_mul(f4, f4); // |X|**4
        f2 = s_mul(f2, f0); // |X|**2 * X
        f4 = s_mul(f4, f0); // |X|**4 * X
        f2 = s_mul(f2, ATANH_CONST_THIRD);
        f4 = s_mul(f4, ATANH_CONST_FIFTH);
        f2 = s_add(f2, f4);
        f0 = s_add(f0, f2);
        return Scalar { double_precision: false, msw: f0, lsw: 0 };
    }

    // NORMAL: sign(X) * 0.5*LOG((1+|X|)/(1-|X|)) via ACALL LOG — fpu
    // passes through, NOT reset after (stock header).
    let x_was_negative = f0 & 0x8000_0000 != 0;
    f0 = ATANH_CONST_ONE;
    let mut f4 = f0;
    f0 = s_add(f0, f2); // 1+|X|
    f4 = s_sub(f4, f2); // 1-|X|
    f0 = s_div(f0, f4);
    let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
    f0 = log_single(arg, fpu).msw;
    f0 = s_div(f0, ATANH_CONST_TWO); // DE F0,TWO
    if x_was_negative {
        f0 ^= 0x8000_0000; // LECR — ARCTANH is odd
    }
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

// -------------------------------------------------------------- ASINH

// ASINH.asm's own DC constants. LN2 (X'40B17218') differs by one ULP
// from LOG.asm's LOGE2 — a genuine per-file constant, never substituted.
const ASINH_CONST_ONE: u32 = 0x4110_0000;
const ASINH_CONST_XBEST: u32 = 0x3E3A_25DA;
const ASINH_CONST_BIG: u32 = 0x4710_0000;
const ASINH_CONST_POLYBEST: u32 = 0x4037_614E;
const ASINH_CONST_A1: u32 = 0xC02A_AAAB;
const ASINH_CONST_A2: u32 = 0x4013_3333;
const ASINH_CONST_LN2: u32 = 0x40B1_7218;

/// hal_asinh_single — RUNASM/ASINH.asm (selector 45), full real line.
pub fn asinh_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let x_bits = x_in.msw; // LFXR R2,F0 (signed original)
    let mut f0 = if x_bits & 0x8000_0000 != 0 { x_bits ^ 0x8000_0000 } else { x_bits };

    // CE F0,XBEST ; BNL HAUSDORF — tiny: return X (signed) unchanged.
    if (f0 as i32) < (ASINH_CONST_XBEST as i32) {
        return Scalar { double_precision: false, msw: x_bits, lsw: 0 };
    }

    if (f0 as i32) >= (ASINH_CONST_BIG as i32) {
        // HAUSDORF: LOG(X)+LN2 (avoid pointless overflow-prone X**2).
        let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
        f0 = log_single(arg, fpu).msw;
        f0 = s_add(f0, ASINH_CONST_LN2);
    } else if (f0 as i32) <= (ASINH_CONST_POLYBEST as i32) {
        // REGULAR: |X|*(1 + A1*X**2 + A2*X**4).
        let f2 = s_mul(f0, f0);
        let mut f4 = s_mul(f2, ASINH_CONST_A2);
        f4 = s_add(f4, ASINH_CONST_A1);
        f4 = s_mul(f4, f2);
        f4 = s_add(f4, ASINH_CONST_ONE);
        f0 = s_mul(f0, f4);
    } else {
        // NORMAL: LOG(|X| + SQRT(X**2+1)) via ABAL SQRT + ACALL LOG.
        let buf = f0; // STE F0,BUFF
        f0 = s_mul(f0, f0);
        f0 = s_add(f0, ASINH_CONST_ONE);
        let sqrt_in = Scalar { double_precision: false, msw: f0, lsw: 0 };
        f0 = sqrt_single(sqrt_in, fpu).msw;
        f0 = s_add(f0, buf);
        let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
        f0 = log_single(arg, fpu).msw;
    }

    // SIGN: ARCSINH is odd.
    if x_bits & 0x8000_0000 != 0 {
        f0 ^= 0x8000_0000;
    }
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

// ---------------------------------------------------------- SINH/COSH

// SINH.asm's own DC constants (one file, both entry points). UNFLO is a
// genuine EQU alias for C3's storage location — same bit pattern.
const SINHCOSH_LIMIT_MSW: u32 = 0x4110_0000; // 1.0
const SINHCOSH_VSQ_MSW: u32 = 0x403F_DF95; // V**2 = 0.2495053
const SINHCOSH_LNV_MSW: u32 = 0xC0B1_B300; // LN(V) = -0.6941376
const SINHCOSH_DELTA_MSW: u32 = 0x3E40_F043; // 1/(2V)-1
const SINHCOSH_C1_MSW: u32 = 0x402A_AAB8;
const SINHCOSH_C2_MSW: u32 = 0x3F22_1E8C;
const SINHCOSH_C3_MSW: u32 = 0x3DD5_D8B3;
const SINHCOSH_UNFLO_MSW: u32 = SINHCOSH_C3_MSW;

/// Shared core for SINH.asm's two entry points (is_cosh selects COSH).
/// Assumes |X|<=MAX (175.366) — domain guard is the caller's (error 9).
fn sinhcosh_core(f0_in: u32, is_cosh: bool, fpu: &mut FpuState) -> u32 {
    let f5 = f0_in; // original signed X (SIGN step, SINH only)
    let negative = f5 & 0x8000_0000 != 0;
    let mut f0 = if negative { negate_ws(f5) } else { f5 }; // F0 = |X|

    if !is_cosh {
        // SINH's small-X fast paths (COSH's AENTRY has neither).
        if (f0 as i32) < (SINHCOSH_LIMIT_MSW as i32) {
            if (f0 as i32) < (SINHCOSH_UNFLO_MSW as i32) {
                return f5; // |X| tiny: SINH(X)=X
            }
            // Polynomial X + C1*X**3 + C2*X**5 + C3*X**7.
            let xsq = s_mul(f0, f0);
            let f2 = xsq;
            let mut p = s_mul(xsq, SINHCOSH_C3_MSW);
            p = s_add(p, SINHCOSH_C2_MSW);
            p = s_mul(p, f2);
            p = s_add(p, SINHCOSH_C1_MSW);
            p = s_mul(p, f2);
            p = s_mul(p, f5); // times ORIGINAL signed X
            p = s_add(p, f5);
            return p;
        }
    }

    // JOIN: AE F0,LNV ; ACALL EXP — no F1 reset after (stock rationale).
    f0 = s_add(f0, SINHCOSH_LNV_MSW);
    let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
    f0 = exp_single(arg, fpu).msw;

    let f2 = s_div(SINHCOSH_VSQ_MSW, f0); // LE F2,VSQ ; DER F2,F0

    if is_cosh {
        f0 = s_add(f0, f2); // V(E**X + E**(-X))
    } else {
        f0 = s_sub(f0, f2); // ESINH: always subtract (|X| throughout)
    }

    // ROUND: genuine extended add; F1 still EXP's leftover companion,
    // F3 crafted as LNV's pattern (same idiom as LOG's ROUND constant).
    {
        let pre = f0; // LER F2,F0 BEFORE the ME
        let muled = s_mul(f0, SINHCOSH_DELTA_MSW); // ME F0,DELTA
        let sum = hrfp_add_e(&mk(muled, fpu.f1), &mk(pre, SINHCOSH_LNV_MSW));
        f0 = sum.msw;
    }

    if !is_cosh && negative {
        f0 = negate_ws(f0); // SIGN (SINH only)
    }
    f0
}

/// hal_sinh_single — SINH.asm's SINH entry (selector 22).
pub fn sinh_single(x: Scalar, fpu: &mut FpuState) -> Scalar {
    Scalar { double_precision: false, msw: sinhcosh_core(x.msw, false, fpu), lsw: 0 }
}

/// hal_cosh_single — SINH.asm's COSH entry (selector 17).
pub fn cosh_single(x: Scalar, fpu: &mut FpuState) -> Scalar {
    Scalar { double_precision: false, msw: sinhcosh_core(x.msw, true, fpu), lsw: 0 }
}

// ----------------------------------------------------------------- TANH

// TANH.asm's own DC constants.
const TANH_CONST_A: u32 = 0xBEF7_EA70; // -0.003782895
const TANH_CONST_B: u32 = 0xC0D0_8756; // -0.81456511
const TANH_CONST_C: u32 = 0x4127_8C49; // 2.4717498
const TANH_CONST_HILIM: u32 = 0x4190_2D0E; // 9.011
const TANH_CONST_LOLIM: u32 = 0x3E10_0000; // 16**-3
const TANH_CONST_MLIM: u32 = 0x40B3_3333; // 0.7
const TANH_CONST_FLONE: u32 = 0x4110_0000; // 1.0

/// hal_tanh_single — RUNASM/TANH.asm (selector 25).
pub fn tanh_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let f5 = x_in.msw; // LER F5,F0 — ORIGINAL signed X
    let negative = f5 & 0x8000_0000 != 0;
    let mut f0 = if negative { negate_ws(f5) } else { f5 };

    if (f0 as i32) <= (TANH_CONST_MLIM as i32) {
        // SMALL
        if (f0 as i32) <= (TANH_CONST_LOLIM as i32) {
            return Scalar { double_precision: false, msw: f5, lsw: 0 }; // TANH(X)=X
        }
        let xsq = s_mul(f0, f0);
        let f4 = s_add(TANH_CONST_C, xsq);
        let mut f2 = s_div(TANH_CONST_B, f4);
        f2 = s_add(f2, TANH_CONST_A);
        let mut f0v = s_mul(xsq, f2);
        f0v = s_mul(f0v, f5); // times ORIGINAL signed X
        f0v = s_add(f0v, f5);
        return Scalar { double_precision: false, msw: f0v, lsw: 0 };
    }

    if (f0 as i32) >= (TANH_CONST_HILIM as i32) {
        // BIG: exactly +/-1.
        let mut r = TANH_CONST_FLONE;
        if negative {
            r = negate_ws(r);
        }
        return Scalar { double_precision: false, msw: r, lsw: 0 };
    }

    // NORMAL: 1 - 2/(EXP(2|X|)+1) via EXP(|X|)**2. fpu threaded to
    // ACALL EXP purely for its onward-leak side effect.
    let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
    f0 = exp_single(arg, fpu).msw;
    let f4 = TANH_CONST_FLONE;
    f0 = s_mul(f0, f0);
    f0 = s_add(f0, f4);
    let mut f2 = s_add(f4, f4); // = 2
    f2 = s_div(f2, f0);
    f0 = s_sub(f4, f2);

    if negative {
        f0 = negate_ws(f0);
    }
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

// ---------------------------------------------------------------- ACOSH

// ACOSH.asm's own DC constants (LN2 matches ASINH's bit-for-bit here).
const ACOSH_CONST_ONE: u32 = 0x4110_0000;
const ACOSH_CONST_LN2: u32 = 0x40B1_7218;
const ACOSH_CONST_BIG: u32 = 0x4710_0000;

/// hal_arccosh_single — RUNASM/ACOSH.asm (selector 44). Assumes X>=1.
pub fn arccosh_single(x_in: Scalar, fpu: &mut FpuState) -> Scalar {
    let mut f0 = x_in.msw;

    if (f0 as i32) >= (ACOSH_CONST_BIG as i32) {
        // LOG(X)+LN2 shortcut (no-reset-after-ACALL-LOG rationale).
        let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
        f0 = log_single(arg, fpu).msw;
        f0 = s_add(f0, ACOSH_CONST_LN2);
        return Scalar { double_precision: false, msw: f0, lsw: 0 };
    }

    // NORMAL: LOG(X+SQRT(X**2-1)), X**2-1 as (X+1)*(X-1).
    let buf = f0; // STE F0,BUFF
    let mut f2 = ACOSH_CONST_ONE;
    f0 = s_sub(f0, f2); // X-1
    f2 = s_add(f2, buf); // 1+X
    f0 = s_mul(f0, f2);
    let sqrt_in = Scalar { double_precision: false, msw: f0, lsw: 0 };
    f0 = sqrt_single(sqrt_in, fpu).msw;
    f0 = s_add(f0, buf);
    let arg = Scalar { double_precision: false, msw: f0, lsw: 0 };
    f0 = log_single(arg, fpu).msw;
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

// ----------------------------------------------------------------- SQRT

// SQRT.asm's own DC constants — each with a distinct Q=1 variant picked
// by the genuine hardware Q/mantissa-extraction test (not a threshold).
const SQRT_CONST_A0: u32 = 0x21AE_7D00;
const SQRT_CONST_A1: u32 = 0x206B_9F40;
const SQRT_CONST_B0: u32 = 0xFF5B_02F1;
const SQRT_CONST_B1: u32 = 0xFFD6_C0BD;
const SQRT_CONST_C0: u32 = 0x35CF_C610;
const SQRT_CONST_C1: u32 = 0x75CF_C610;
const SQRT_CONST_ROUND: u32 = 0x0000_0001;
const SQRT_CONST_HALF: u32 = 0x4080_0000;

/// hal_sqrt_single — RUNASM/SQRT.asm (selector 24): hyperbolic-
/// approximation initial guess + two Newton passes. Assumes X>0.
/// id 71: writes F1/F3 into the shared FPU state on the way out.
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

// ---------------------------------------------------------------- DSQRT

// DSQRT.asm's own DC constants — a genuinely different quadratic-fit
// table than SQRT.asm's (X*A+B times X +C via plain MH/AH/MR/AH half-
// word math, </>= 0x20000000 mantissa test, not a Q1 sign test).
const DSQRT_CONST_A0: i16 = 0xAF76u16 as i16; // MANTISSA LT 0.25
const DSQRT_CONST_A1: i16 = 0xF5EFu16 as i16; // MANTISSA GE 0.25
const DSQRT_CONST_B0: u32 = 0x433E;
const DSQRT_CONST_B1: u32 = 0x219F;
const DSQRT_CONST_C0: u32 = 0x0427;
const DSQRT_CONST_C1: u32 = 0x084D;
const DSQRT_CONST_HALF: u32 = 0x4080_0000;
const DSQRT_CONST_MSK: u32 = 0xFFC0_0000; // "SAVE FIRST 10 BITS CLEAR REM"

// AER/SER/MER/DER/ME shared shape: both operands single (lsw 0), exact
// core, TRUNCATED back to 32 bits (fibm_to32 — top word only).
fn ds_add(a: u32, b: u32) -> u32 {
    hrfp_add_e(&mk(a, 0), &mk(b, 0)).msw
}
fn ds_mul(a: u32, b: u32) -> u32 {
    hrfp_mul_e(&mk(a, 0), &mk(b, 0)).msw
}
fn ds_div(a: u32, b: u32) -> u32 {
    hrfp_div_e(&mk(a, 0), &mk(b, 0)).msw
}

/// Q15 fixed-point multiply (MH/MR → q15_mul): operands are each
/// register's upper 16 bits, doubled and truncated to 32 bits.
fn dsqrt_q15_mul(a: i32, b: i32) -> u32 {
    let product = (a as i64) * (b as i64);
    ((product as u64) << 1) as u32
}

/// hal_sqrt_double — RUNASM/DSQRT.asm: single-precision quadratic guess
/// + single Newton pass, then ONE genuine double correction pass; the
/// final lsw masked to its top 10 bits ("31 BITS ACCURACY"). Assumes
/// X>0; no fpu parameter (nothing in this call shape leaks).
pub fn sqrt_double(x_in: Scalar) -> Scalar {
    // AER F4,F0 against a true zero is exactly X's msw (stock proof).
    let mut f4 = x_in.msw;

    // START: LFXR R7,F4 ; AHI R7,X'4100' (upper-halfword convention).
    let mut r7 = f4.wrapping_add(0x4100_0000);
    let mut r6: u32 = 0;

    // SLDL R6,7 ; SLL R6,6 ; XHI R7,X'8000' ; SLDL R6,1 ; SLL R6,17 ;
    // AHI R6,X'0005' ; SRL R7,1 — trace-pinned shift sequence.
    {
        let pair = ((((r6 as u64) << 32) | r7 as u64)) << 7;
        r6 = (pair >> 32) as u32;
        r7 = pair as u32;
    }
    r6 <<= 6;
    r7 ^= 0x8000_0000;
    {
        let pair = ((((r6 as u64) << 32) | r7 as u64)) << 1;
        r6 = (pair >> 32) as u32;
        r7 = pair as u32;
    }
    r6 <<= 17;
    r6 = r6.wrapping_add(0x0005_0000);
    r7 >>= 1;

    // CHI R7,X'2000' ; BC 2,LESS — plain 32-bit compare vs 0x2000<<16.
    let ge025 = (r7 as i32) >= 0x2000_0000i32;
    let coef_a: i32 = if ge025 { DSQRT_CONST_A1 as i32 } else { DSQRT_CONST_A0 as i32 };
    let coef_b = (if ge025 { DSQRT_CONST_B1 } else { DSQRT_CONST_B0 }) << 16;
    let coef_c = (if ge025 { DSQRT_CONST_C1 } else { DSQRT_CONST_C0 }) << 16;

    // LESS: LR R5,R7 ; MH R5,A ; AH R5,B ; MR R5,R7 ; AH R5,C —
    // the quadratic (AX+B)X+C.
    let mut r5 = r7;
    r5 = dsqrt_q15_mul((r5 as i32) >> 16, coef_a);
    r5 = r5.wrapping_add(coef_b);
    r5 = dsqrt_q15_mul((r5 as i32) >> 16, (r7 as i32) >> 16);
    r5 = r5.wrapping_add(coef_c);

    // SRL R5,62 — register-indirect shift count from R6's upper
    // halfword (cpu_g_shift_cnt), clamped to 0 if >= 32.
    {
        let shift = (r6 >> 16) & 0x3F;
        r5 = if shift >= 32 { 0 } else { r5 >> shift };
    }
    r6 &= 0xFF00_0000; // NHI R6,X'FF00'
    r6 |= r5; // OR R6,R5
    let f2 = r6; // LFLR F2,R6 — X1, the initial guess

    // FIRST NEWTON PASS (single): X2 = (X/X1 + X1)/2.
    f4 = ds_div(f4, f2);
    f4 = ds_add(f4, f2);
    f4 = ds_mul(f4, DSQRT_CONST_HALF); // X2

    // LER F2,F4 ; MER F2,F4 — X2*X2 (exact-product MER).
    let x2sq_msw = ds_mul(f4, f4);

    // SEDR F0,F2 — genuine double correction step: the ORIGINAL full-
    // double X minus X2**2 (lsw 0).
    let diff = hrfp_sub_e(&x_in, &mk(x2sq_msw, 0));

    // LER F2,F4 ; AER F2,F2 — X2+X2, single.
    let two_x2 = ds_add(f4, f4);

    // DER F0,F2 — genuinely single-register: only diff's msw
    // participates; F1 (diff.lsw) carries forward STALE into the AEDR
    // (real hardware quirk, faithfully reproduced).
    let correction_msw = ds_div(diff.msw, two_x2);

    // AEDR F0,F4 — X2 + correction as (correction_msw, diff.lsw) + X2.
    let mut result = hrfp_add_e(&mk(correction_msw, diff.lsw), &mk(f4, 0));

    // LFXR R6,F1 ; N R6,MSK ; LFLR F1,R6 — top 10 bits of lsw only.
    result.lsw &= DSQRT_CONST_MSK;
    result
}

// ---------------------------------------------------------------- ATAN

// EATAN2.asm's own DC constants. DATA = table offsets 0, PI/6, -PI/2,
// -PI/3 indexed by which reduction paths ran.
const ATAN2_CONST_FLONE: u32 = 0x4110_0000;
const ATAN2_CONST_PI: u32 = 0x4132_43F7;
const ATAN2_CONST_PIOV2: u32 = 0x4119_21FB;
const ATAN2_CONST_LOWLIM: u32 = 0x3B10_0000;
const ATAN2_CONST_HIGHLIM: u32 = 0x4710_0000;
const ATAN2_CONST_A: u32 = 0x4116_8A5E;
const ATAN2_CONST_B: u32 = 0x408F_239C;
const ATAN2_CONST_C: u32 = 0xBFD3_5F49;
const ATAN2_CONST_D: u32 = 0x409A_6524;
const ATAN2_CONST_RT3M1: u32 = 0x40BB_67AF;
const ATAN2_CONST_RT3: u32 = 0x411B_B67B;
const ATAN2_CONST_SMALL: u32 = 0x3E10_0000;
const ATAN2_CONST_TAN15: u32 = 0x4044_9851;
const ATAN2_DATA0: u32 = 0x0000_0000;
const ATAN2_DATA1: u32 = 0x4086_0A92; // PI/6
const ATAN2_DATA2: u32 = 0xC119_21FB; // -PI/2
const ATAN2_DATA3: u32 = 0xC110_C152; // -PI/3

/// Shared core for EATAN2.asm's ATAN (is_atan2=false) and ARCTAN2
/// (is_atan2=true) entry points. Never touches an odd companion.
fn atan_or_atan2_single(sinarg_bits: u32, cosarg_bits: u32, is_atan2: bool) -> Scalar {
    let r6 = sinarg_bits; // original signed SINARG (STEST source)
    let mut f0 = if r6 & 0x8000_0000 != 0 { negate_ws(r6) } else { r6 };
    let mut r2_data = ATAN2_DATA0;

    'stest: {
        if is_atan2 {
            let r7 = cosarg_bits;
            if r7 == 0 {
                if r6 == 0 {
                    // ERROR (both zero) — caller's responsibility; zero.
                    return Scalar { double_precision: false, msw: 0, lsw: 0 };
                }
                f0 = ATAN2_CONST_PIOV2; // exactly +/-PI/2
                break 'stest;
            }
            // Overflow protection: EXP(SIN)-EXP(COS) >= 7 -> +/-PI/2.
            if f0 != 0 {
                let exp_sin = f0 & 0x7F00_0000;
                let exp_cos = cosarg_bits & 0x7F00_0000;
                let delta = (exp_sin as i32).wrapping_sub(exp_cos as i32);
                if delta >= (0x0700_0000i32) {
                    f0 = ATAN2_CONST_PIOV2;
                    break 'stest;
                }
            }
            // TANDIV: X = SINARG/COSARG (COSARG's sign still carried).
            f0 = hrfp_div_e(&mk(f0, 0), &mk(cosarg_bits, 0)).msw;
            if (r7 as i32) < 0 {
                f0 = negate_ws(f0); // COSARG<0 — make X positive
                if (f0 as i32) <= (ATAN2_CONST_LOWLIM as i32) {
                    f0 = ATAN2_CONST_PI;
                    break 'stest;
                }
            }
            if (f0 as i32) > (ATAN2_CONST_HIGHLIM as i32) {
                f0 = ATAN2_CONST_PIOV2;
                break 'stest;
            }
        }

        // ATAN1 main circuit.
        if (f0 as i32) > (ATAN2_CONST_FLONE as i32) {
            // X>1: invert, offset DATA2 (-PI/2).
            f0 = hrfp_div_e(&mk(ATAN2_CONST_FLONE, 0), &mk(f0, 0)).msw;
            r2_data = ATAN2_DATA2;
        }

        if (f0 as i32) < (ATAN2_CONST_SMALL as i32) {
            // REDUC: X<16**-3 — ATAN(X)~=X, F0 already holds it.
        } else {
            if (f0 as i32) > (ATAN2_CONST_TAN15 as i32) {
                // SQRT3 reduction, X(SQRT3-1)-1+X rewrite.
                let mut f2 = f0;
                f0 = s_mul(f0, ATAN2_CONST_RT3M1);
                f0 = s_sub(f0, ATAN2_CONST_FLONE);
                f0 = s_add(f0, f2);
                f2 = s_add(f2, ATAN2_CONST_RT3);
                f0 = s_div(f0, f2);
                r2_data = if r2_data == ATAN2_DATA2 { ATAN2_DATA3 } else { ATAN2_DATA1 };
            }
            // OK: ATAN(X)/X = D + C*X**2 + B/(X**2+A), times X.
            let f4 = f0;
            f0 = s_mul(f0, f0);
            let mut f2 = f0;
            f0 = s_mul(f0, ATAN2_CONST_C);
            f2 = s_add(f2, ATAN2_CONST_A);
            let mut f6 = ATAN2_CONST_B;
            f6 = s_div(f6, f2);
            f0 = s_add(f0, f6);
            f0 = s_add(f0, ATAN2_CONST_D);
            f0 = s_mul(f0, f4);
        }

        // READY: table offset, then force positive.
        f0 = s_add(f0, r2_data);
        if (f0 as i32) < 0 {
            f0 = negate_ws(f0);
        }

        if is_atan2 {
            // POSOK: COSARG<0 — reflect through PI-F0.
            if (cosarg_bits as i32) < 0 {
                f0 = s_sub(ATAN2_CONST_PI, f0);
                if (f0 as i32) < 0 {
                    f0 = negate_ws(f0);
                }
            }
        }
    }

    // STEST: answer's sign agrees with the ORIGINAL SINARG's.
    if (r6 as i32) < 0 && f0 != 0 {
        f0 = negate_ws(f0);
    }
    Scalar { double_precision: false, msw: f0, lsw: 0 }
}

/// hal_atan_single — EATAN2.asm's ATAN entry (selector 37).
pub fn atan_single(x: Scalar) -> Scalar {
    atan_or_atan2_single(x.msw, 0, false)
}

/// hal_atan2_single — EATAN2.asm's EATAN2 entry (selector 47). Domain
/// guard (both zero, error 62) is the caller's.
pub fn atan2_single(sinarg: Scalar, cosarg: Scalar) -> Scalar {
    atan_or_atan2_single(sinarg.msw, cosarg.msw, true)
}

// ---------------------------------------------------------- DATAN2/QDEDR

// DATAN2.asm's own DC constants (verbatim {msw,lsw} pairs). DATA2/DATA3
// carry a genuine +1 bias cancelled by the ZERO/ONE-selected SED step.
const DATAN2_FLONE_MSW: u32 = 0x4110_0000;
const DATAN2_PI_MSW: u32 = 0x4132_43F6;
const DATAN2_PI_LSW: u32 = 0xA888_5A2F;
const DATAN2_PIOV2_MSW: u32 = 0x4119_21FB;
const DATAN2_PIOV2_LSW: u32 = 0x5444_2D18;
const DATAN2_LOWLIM_MSW: u32 = 0x3310_0000; // 16**-14
const DATAN2_HIGHLIM_MSW: u32 = 0x4F10_0000; // 16**14
const DATAN2_NEG3_SHIFTED: u32 = 0xFD00_0000; // -3 pre-shifted to char byte
const DATAN2_THIRTEEN_SHIFTED: u32 = 0x0D00_0000; // 13, same convention
const DATAN2_C1: (u32, u32) = (0xBF1E_31FF, 0x1784_B965);
const DATAN2_C2: (u32, u32) = (0xC0AC_DB34, 0xC0D1_B35D);
const DATAN2_C3: (u32, u32) = (0x412B_7CE4, 0x5AF5_C165);
const DATAN2_C4: (u32, u32) = (0xC11A_8F92, 0x3B17_8C78);
const DATAN2_C5: (u32, u32) = (0x412A_B4FD, 0x5D43_3FF6);
const DATAN2_C6: (u32, u32) = (0xC022_98BB, 0x68CF_D869);
const DATAN2_C7: (u32, u32) = (0x4115_4CEE, 0x8B70_CA99);
const DATAN2_RT3M1: (u32, u32) = (0x40BB_67AE, 0x8584_CAA8);
const DATAN2_RT3: (u32, u32) = (0x411B_B67A, 0xE858_4CAB);
const DATAN2_SMALL_MSW: u32 = 0x3A10_0000; // 16**-7
const DATAN2_TAN15_MSW: u32 = 0x4044_9851; // compare is msw-only in the stock code (DC lsw unused)
const DATAN2_DATA1: (u32, u32) = (0x4086_0A91, 0xC16B_9B2C); // PI/6
const DATAN2_DATA2: (u32, u32) = (0xC092_1FB5, 0x4442_D184); // -PI/2+1
const DATAN2_DATA3: (u32, u32) = (0xBFC1_5238, 0x2D73_6574); // -PI/3+1

/// QDEDR/QDED — Newton-refined extended divide (datan2_qdedr): DER/DE
/// are NARROWING divides — both operands msw-only, destination
/// companion left as the dividend's original lsw; one genuinely
/// extended correction pass. No zero-divisor guard (stock contract).
pub fn qdedr_double(dividend: Scalar, divisor: Scalar) -> Scalar {
    datan2_qdedr(dividend, divisor)
}

fn datan2_qdedr(dividend: Scalar, divisor: Scalar) -> Scalar {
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

/// hal_atan2_double — DATAN2.asm's DATAN2 entry: genuine extended
/// (F0:F1) arithmetic throughout, plus the CHKHI/CHKLO/SCALE exponent
/// rescale EATAN2 doesn't need. Domain guard (both zero) is the caller's.
pub fn atan2_double(sinarg: Scalar, cosarg: Scalar) -> Scalar {
    let r6 = sinarg.msw; // original SINARG sign (STEST)
    let (mut f0, mut f1, posok) = atan2_double_core(sinarg, cosarg);

    // POSOK: reached on the normal path and the ARCTAN(0) path.
    if posok && (cosarg.msw as i32) < 0 {
        let diff = hrfp_sub_e(&mk(DATAN2_PI_MSW, DATAN2_PI_LSW), &mk(f0, f1)); // SEDR
        f0 = diff.msw;
        f1 = diff.lsw;
        if (f0 as i32) < 0 {
            f0 = negate_ws(f0); // BNM STEST ; LECR
        }
    }

    // STEST
    if (r6 as i32) < 0 && f0 != 0 {
        f0 = negate_ws(f0);
    }
    mk(f0, f1)
}

/// Returns (f0, f1, reached_posok). `goto stest` exits are
/// reached_posok=false; `goto posok` (the ARCTAN(0) path) true.
fn atan2_double_core(sinarg: Scalar, cosarg: Scalar) -> (u32, u32, bool) {
    let r6 = sinarg.msw;
    let mut f0 = sinarg.msw;
    let mut f1 = sinarg.lsw;
    if (f0 as i32) < 0 {
        f0 = negate_ws(f0); // |SINARG| (lsw has no sign of its own)
    }
    let r7 = cosarg.msw;
    let mut f2 = cosarg.msw;
    let f3 = cosarg.lsw;

    if f2 == 0 {
        if r6 == 0 {
            return (0, 0, false); // ERROR (caller-guarded), straight stest
        }
        return (DATAN2_PIOV2_MSW, DATAN2_PIOV2_LSW, false); // +/-PI/2
    }

    if f0 != 0 {
        let exp_sin = f0 & 0x7F00_0000;
        let exp_cos = f2 & 0x7F00_0000;
        let delta = (exp_sin as i32).wrapping_sub(exp_cos as i32);
        if delta >= (0x0F00_0000i32) {
            // DELTA >= 15*16**2 -> +/-PI/2.
            return (DATAN2_PIOV2_MSW, DATAN2_PIOV2_LSW, false);
        }
        if delta < ((-51i32 * 0x0100_0000) as u32 as i32) {
            // DELTA < -51*16**2 -> ARCTAN(0), straight posok.
            return (0, 0, true);
        }
        // CHKHI/CHKLO/SCALE — rescale both exponents (+13 or -3) for
        // SINARG exponents (raw excess-64 byte) outside [13,61).
        if (exp_sin as i32) >= (0x7D00_0000i32) || (exp_sin as i32) < (0x0D00_0000i32) {
            let scale: u32 =
                if (exp_sin as i32) >= (0x7D00_0000i32) { DATAN2_NEG3_SHIFTED } else { DATAN2_THIRTEEN_SHIFTED };
            let r5 = (f2 & 0x7FFF_0000).wrapping_add(scale); // NHI ; AR R5,R2
            let r4 = (f0 & 0x7FFF_0000).wrapping_add(scale); // NHI ; AR R4,R2
            f0 = r4 | (f0 & 0x0000_FFFF); // ZRB ; OR ; LFLR F0,R4
            f2 = r5 | (f2 & 0x0000_7FFF); // ZRB ; OR ; LFLR F2,R5
        }
    }

    // TANDIV: X = |SINARG|/COSARG (COSARG's sign still carried).
    let q = datan2_qdedr(mk(f0, f1), mk(f2, f3));
    f0 = q.msw;
    f1 = q.lsw;

    if (r7 as i32) < 0 {
        f0 = negate_ws(f0); // COSARG<0 — X positive
        if (f0 as i32) <= (DATAN2_LOWLIM_MSW as i32) {
            return (DATAN2_PI_MSW, DATAN2_PI_LSW, false);
        }
    }
    if (f0 as i32) > (DATAN2_HIGHLIM_MSW as i32) {
        return (DATAN2_PIOV2_MSW, DATAN2_PIOV2_LSW, false);
    }

    // DATAN1: main circuit.
    let mut data = mk(0, 0); // r2: DATA[0] default
    let mut zo = mk(0, 0); // r3: ZERO default

    if (f0 as i32) > (DATAN2_FLONE_MSW as i32) {
        // X>1: invert via 1/X, DATA2 (-PI/2+1), subtract the +1 back.
        let inv = datan2_qdedr(mk(DATAN2_FLONE_MSW, 0), mk(f0, f1));
        f0 = inv.msw;
        f1 = inv.lsw;
        data = mk(DATAN2_DATA2.0, DATAN2_DATA2.1);
        zo = mk(DATAN2_FLONE_MSW, 0);
    }

    if (f0 as i32) >= (DATAN2_SMALL_MSW as i32) {
        if (f0 as i32) > (DATAN2_TAN15_MSW as i32) {
            // SQRT3 reduction (X(SQRT3-1)-1+X), QDEDR divide.
            let xsave = mk(f0, f1);
            let one = mk(DATAN2_FLONE_MSW, 0);
            let mut t = hrfp_mul_qe_e(&xsave, &mk(DATAN2_RT3M1.0, DATAN2_RT3M1.1)); // MED
            t = hrfp_sub_e(&t, &one); // SED
            t = hrfp_add_e(&t, &xsave); // AEDR
            let denom = hrfp_add_e(&xsave, &mk(DATAN2_RT3.0, DATAN2_RT3.1)); // AED
            let q = datan2_qdedr(t, denom);
            f0 = q.msw;
            f1 = q.lsw;
            data = if data.msw == DATAN2_DATA2.0 && data.lsw == DATAN2_DATA2.1 {
                mk(DATAN2_DATA3.0, DATAN2_DATA3.1)
            } else {
                mk(DATAN2_DATA1.0, DATAN2_DATA1.1)
            };
        }
        // OK: Horner-nested ATAN polynomial via QDEDR (stock order).
        let xv = mk(f0, f1);
        let f6 = xv; // LER F6,F0 ; LER F7,F1
        let xsq = hrfp_mul_qe_e(&xv, &xv); // MEDR F0,F0
        let f4v = hrfp_add_e(&mk(DATAN2_C7.0, DATAN2_C7.1), &xsq); // AEDR F4,F0
        let mut f2v = datan2_qdedr(mk(DATAN2_C6.0, DATAN2_C6.1), f4v); // QDEDR F2,F4
        f2v = hrfp_add_e(&f2v, &mk(DATAN2_C5.0, DATAN2_C5.1)); // AED
        f2v = hrfp_add_e(&f2v, &xsq); // AEDR
        let f4v = datan2_qdedr(mk(DATAN2_C4.0, DATAN2_C4.1), f2v); // QDEDR F4,F2
        let mut f4v = hrfp_add_e(&f4v, &mk(DATAN2_C3.0, DATAN2_C3.1)); // AED
        f4v = hrfp_add_e(&f4v, &xsq); // AEDR
        f2v = datan2_qdedr(mk(DATAN2_C2.0, DATAN2_C2.1), f4v); // QDEDR F2,F4
        f2v = hrfp_add_e(&f2v, &mk(DATAN2_C1.0, DATAN2_C1.1)); // AED
        let mut r = hrfp_mul_qe_e(&xsq, &f2v); // MEDR F0,F2
        r = hrfp_mul_qe_e(&r, &f6); // MEDR F0,F6
        r = hrfp_add_e(&r, &f6); // AEDR F0,F6
        f0 = r.msw;
        f1 = r.lsw;
    }
    // else REDUC: X<16**-7 — ATAN(X)~=X, F0:F1 already holds X (or 1/X).

    // READY: F0 += DATA[r2] ; F0 -= (ZERO or ONE) — ONE cancels the
    // DATA2/DATA3 +1 bias.
    let mut r = hrfp_add_e(&mk(f0, f1), &data); // AED
    r = hrfp_sub_e(&r, &zo); // SED
    f0 = r.msw;
    f1 = r.lsw;
    if (f0 as i32) < 0 {
        f0 = negate_ws(f0); // BNM POSOK ; LECR
    }

    let _ = &r6;
    (f0, f1, true)
}

// -------------------------------------------------------- TAN / DTAN

// TAN.asm's own DC constants.
const TAN_CONST_FOVPI: (u32, u32) = (0x4114_5F30, 0x6DC9_C883);
const TAN_CONST_CHAR46_MSW: u32 = 0x4610_0000;
const TAN_CONST_ONE_MSW: u32 = 0x4110_0000;
const TAN_CONST_HALF_MSW: u32 = 0x4080_0000;
const TAN_CONST_UNFLO_MSW: u32 = 0x3B10_0000;
const TAN_CONST_B2_MSW: u32 = 0xC028_C93F;
const TAN_CONST_B1_MSW: u32 = 0x415B_40FD;
const TAN_CONST_B0_MSW: u32 = 0xC1AC_5D33;
const TAN_CONST_A0_MSW: u32 = 0xC187_5FDC;

/// hal_tan_single — RUNASM/TAN.asm (selector 15). Domain guard (|X| >=
/// PI*2**18, error 11) is the caller's; `singular` flags error 12
/// (near-singularity) instead of returning a value. Every step is the
/// EXACT (non-D-suffixed) ME/MER/AE/DER family, per the primary source.
pub fn tan_single(x_in: Scalar, singular: &mut bool) -> Scalar {
    *singular = false;
    let was_negative = x_in.msw & 0x8000_0000 != 0;
    let f0 = if was_negative { negate_ws(x_in.msw) } else { x_in.msw }; // |X|

    let red = hrfp_mul_qe_e(&mk(f0, 0), &mk(TAN_CONST_FOVPI.0, TAN_CONST_FOVPI.1)); // MED

    // LFXR R5,F0 ; N R5,MASK ; A R5,QTAN ; ST R5,COMPR
    let compr = (red.msw & 0xFF00_0000).wrapping_add(8);

    let red_msw_d = Scalar::to_double(Scalar { double_precision: false, msw: red.msw, lsw: 0 });
    let frac: Scalar;
    let octant: u32;
    if red_msw_d < 1.0 {
        // CER/BNL NORMAL not taken — X*4/PI is its own fraction.
        frac = red;
        octant = 0;
    } else {
        let char46 = mk(TAN_CONST_CHAR46_MSW, 0);
        let biased = hrfp_add_e(&red, &char46); // AED F0,CHAR46
        octant = biased.msw; // bit-test source
        let int_part_narrow = mk(biased.msw, 0); // F2:F3, F3=0
        let mut fr = hrfp_sub_e(&red, &int_part_narrow); // SEDR
        if octant & 1 != 0 {
            fr = hrfp_sub_e(&fr, &mk(TAN_CONST_ONE_MSW, 0)); // SED F0,ONE
        }
        frac = fr;
    }

    // JOIN: W = |fraction| (F0 keeps its raw sign — stock economy).
    let f4 = if frac.msw & 0x8000_0000 != 0 { negate_ws(frac.msw) } else { frac.msw };

    let f4d = Scalar::to_double(Scalar { double_precision: false, msw: f4, lsw: 0 });
    let unflo_d = Scalar::to_double(Scalar {
        double_precision: false,
        msw: TAN_CONST_UNFLO_MSW,
        lsw: 0,
    });

    let p: Scalar;
    let q: Scalar;
    if f4d < unflo_d {
        // SKIP shortcut: Q=B0 alone; F0 (raw sign) skips the squaring.
        q = hrfp_add_e(&mk(0, 0), &mk(TAN_CONST_B0_MSW, 0)); // AE F2,B0
        let frac_a0 = hrfp_add_e(&frac, &mk(TAN_CONST_A0_MSW, 0)); // AE F0,A0
        p = hrfp_mul_e(&frac_a0, &mk(f4, 0)); // MER F0,F4
    } else {
        let mut u = hrfp_mul_e(&mk(frac.msw, 0), &mk(frac.msw, 0)); // MER — U=W**2
        u = hrfp_mul_e(&u, &mk(TAN_CONST_HALF_MSW, 0)); // ME — U=W**2/2
        let mut q2 = hrfp_mul_e(&u, &mk(TAN_CONST_B2_MSW, 0)); // ME F2,B2
        q2 = hrfp_add_e(&q2, &mk(TAN_CONST_B1_MSW, 0)); // AE F2,B1
        q2 = hrfp_mul_e(&q2, &u); // MER F2,F0
        q = hrfp_add_e(&q2, &mk(TAN_CONST_B0_MSW, 0)); // AE F2,B0
        let p2 = hrfp_add_e(&u, &mk(TAN_CONST_A0_MSW, 0)); // AE F0,A0
        p = hrfp_mul_e(&p2, &mk(f4, 0)); // MER F0,F4
    }

    let use_cot = (octant & 3) == 1 || (octant & 3) == 2; // TRB R7,X'0003'
    let mut result_msw;
    if !use_cot {
        result_msw = hrfp_div_e(&p, &q).msw; // DER — TAN(W*PI/4)=P/Q
    } else {
        let compr_d =
            Scalar::to_double(Scalar { double_precision: false, msw: compr, lsw: 0 });
        if f4d <= compr_d {
            // CE F4,COMPR ; BNH ERROR2 — singularity fixup is caller's.
            *singular = true;
            return Scalar { double_precision: false, msw: 0, lsw: 0 };
        }
        result_msw = hrfp_div_e(&q, &p).msw; // DER — COT(W*PI/4)=Q/P
    }

    if (octant & 2) != 0 {
        result_msw = negate_ws(result_msw); // TRB R7,X'0002'
    }
    if was_negative {
        result_msw = negate_ws(result_msw);
    }
    Scalar { double_precision: false, msw: result_msw, lsw: 0 }
}

// DTAN.asm's own DC constants — FOUROVPI's lsw (...C882) genuinely
// differs from TAN.asm's FOVPI (...C883); NOT interchangeable.
const DTAN_CONST_FOUROVPI: (u32, u32) = (0x4114_5F30, 0x6DC9_C882);
const DTAN_CONST_CH4E_MSW: u32 = 0x4E10_0000;
const DTAN_CONST_ONE_MSW: u32 = 0x4110_0000;
const DTAN_CONST_UNFLO_MSW: u32 = 0x3540_0000;
const DTAN_CONST_A2: (u32, u32) = (0xC325_FD4A, 0x8735_7CAF);
const DTAN_CONST_A1: (u32, u32) = (0x44AF_FA63, 0x9315_9226);
const DTAN_CONST_A0: (u32, u32) = (0xC58A_FDD0, 0xA419_92D4);
const DTAN_CONST_B3: (u32, u32) = (0x4223_76F1, 0x71F7_2282);
const DTAN_CONST_B2: (u32, u32) = (0xC419_26DB, 0xBB1F_469B);
const DTAN_CONST_B1: (u32, u32) = (0x4532_644B, 0x1E45_A133);
const DTAN_CONST_B0: (u32, u32) = (0xC5B0_F82C, 0x871A_3B68);

/// hal_tan_double — RUNASM/DTAN.asm: same octant-reduction shape as
/// tan_single but CUBIC polynomial, genuinely-extended AED/MEDR ops,
/// QDEDR for the final divide. Domain guard (|X| >= PI*2**50) is the
/// caller's; same `singular` out-param convention.
pub fn tan_double(x_in: Scalar, singular: &mut bool) -> Scalar {
    *singular = false;
    let was_negative = x_in.msw & 0x8000_0000 != 0;
    let xf = if was_negative { mk(x_in.msw ^ 0x8000_0000, x_in.lsw) } else { x_in }; // |X|

    let red = hrfp_mul_qe_e(&xf, &mk(DTAN_CONST_FOUROVPI.0, DTAN_CONST_FOUROVPI.1)); // MED

    // LFXR/NHI/STH into TEST: msw = red's masked top byte, lsw stays
    // INIT's untouched 0x00000008 (byte-splice confirmed by trace).
    let test_d = mk(red.msw & 0xFF00_0000, 0x0000_0008);

    // CER F0,F4 reads F0's own msw only.
    let red_msw_d = Scalar::to_double(Scalar { double_precision: true, msw: red.msw, lsw: 0 });
    let frac: Scalar;
    let octant: u32;
    if red_msw_d < 1.0 {
        frac = red; // BNL NORMAL not taken — octant forced 0
        octant = 0;
    } else {
        let ch4e = mk(DTAN_CONST_CH4E_MSW, 0);
        let biased = hrfp_add_e(&red, &ch4e); // AED F2,CH4E
        octant = biased.msw; // STED source, BEFORE subtracting back out
        let int_part = hrfp_sub_e(&biased, &ch4e); // SED F2,CH4E
        let mut fr = hrfp_sub_e(&red, &int_part); // SEDR (red never biased)
        if octant & 1 != 0 {
            fr = hrfp_sub_e(&fr, &mk(DTAN_CONST_ONE_MSW, 0)); // SEDR
        }
        frac = fr;
    }

    // JOIN: W=|fraction| a separate copy; frac keeps its raw sign.
    let w = if frac.msw & 0x8000_0000 != 0 {
        mk(frac.msw ^ 0x8000_0000, frac.lsw)
    } else {
        frac
    };

    let wd = Scalar::to_double(w);
    let unflo_d = Scalar::to_double(mk(DTAN_CONST_UNFLO_MSW, 0));

    let p: Scalar;
    let q: Scalar;
    if wd < unflo_d {
        // SKIP: Q keeps a genuine rounded B3*frac linear term; P's
        // "*1.0" step is NOT a no-op (MEDR rounds the OTHER operand).
        let q2 = hrfp_mul_qe_e(&mk(DTAN_CONST_B3.0, DTAN_CONST_B3.1), &frac); // MEDR
        q = hrfp_add_e(&q2, &mk(DTAN_CONST_B0.0, DTAN_CONST_B0.1)); // AED
        let frac_x1 = hrfp_mul_qe_e(&frac, &mk(DTAN_CONST_ONE_MSW, 0)); // MEDR F0,1.0
        let p2 = hrfp_add_e(&frac_x1, &mk(DTAN_CONST_A0.0, DTAN_CONST_A0.1)); // AED
        p = hrfp_mul_qe_e(&p2, &w); // MEDR F0,F4
    } else {
        let u = hrfp_mul_qe_e(&frac, &frac); // MEDR — U=W**2, rounded
        let mut inner = hrfp_add_e(&u, &mk(DTAN_CONST_A2.0, DTAN_CONST_A2.1)); // AED
        inner = hrfp_mul_qe_e(&inner, &u); // MEDR
        inner = hrfp_add_e(&inner, &mk(DTAN_CONST_A1.0, DTAN_CONST_A1.1)); // AED

        let mut q2 = hrfp_mul_qe_e(&mk(DTAN_CONST_B3.0, DTAN_CONST_B3.1), &u); // MEDR
        q2 = hrfp_add_e(&q2, &mk(DTAN_CONST_B2.0, DTAN_CONST_B2.1)); // AED
        q2 = hrfp_mul_qe_e(&q2, &u); // MEDR
        q2 = hrfp_add_e(&q2, &mk(DTAN_CONST_B1.0, DTAN_CONST_B1.1)); // AED
        q2 = hrfp_mul_qe_e(&q2, &u); // MEDR (SKIP label)
        q = hrfp_add_e(&q2, &mk(DTAN_CONST_B0.0, DTAN_CONST_B0.1)); // AED

        let mut p2 = hrfp_mul_qe_e(&u, &inner); // MEDR
        p2 = hrfp_add_e(&p2, &mk(DTAN_CONST_A0.0, DTAN_CONST_A0.1)); // AED
        p = hrfp_mul_qe_e(&p2, &w); // MEDR — P(W)=P_partial*W
    }

    let use_cot = (octant & 3) == 1 || (octant & 3) == 2; // TB X'0003'
    let mut result;
    if !use_cot {
        result = datan2_qdedr(p, q); // QDEDR — TAN(W*PI/4)=P/Q
    } else {
        let test_dv = Scalar::to_double(test_d);
        if wd <= test_dv {
            // CED/BNH ERROR2 — singularity fixup is caller's.
            *singular = true;
            return mk(0, 0);
        }
        result = datan2_qdedr(q, p); // QDEDR — COT(W*PI/4)=Q/P
    }

    if (octant & 2) != 0 && result.msw != 0 {
        result.msw ^= 0x8000_0000; // TB X'0002'
    }
    if was_negative && result.msw != 0 {
        result.msw ^= 0x8000_0000;
    }
    result
}
