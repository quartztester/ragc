use super::AgcInst;
use crate::cpu::AgcCpu;
use crate::consts::cpu::*;

use log::{debug, error, trace};

fn s15_abs(value: u16) -> u16 {
    if value & 0o40000 == 0o40000 {
        !value & 0o77777
    } else {
        value & 0o77777
    }
}

fn convert_to_dp(upper: u16, lower: u16) -> u32 {
    let zero_list = [0o77777, 0o00000];

    // If the upper is +/-0, then the sign value is dictated by the lower
    // portion of the DP value. Whichever sign it is, we just sign-extend
    if zero_list.contains(&upper) {
        // If the sign bit is set, sign extend it with 1s
        if lower & 0o40000 == 0o40000 {
            lower as u32 | 0o17777700000
        }
        // Otherwise, we just give the current value, since sign extension
        // is just zeros
        else {
            lower as u32
        }
    }
    // If the upper is +/-0, then the sign value is dictated by the lower
    // portion of the DP value. Whichever sign it is, we just sign-extend
    else {
        match (upper & 0o40000) == (lower & 0o40000) {
            true => (upper as u32) << 14 | (lower & 0o37777) as u32,
            false => {
                let mut res = if lower & 0o40000 == 0o40000 {
                    // Subtract 1 from the upper to borrow for the lower to
                    // convert to the right singed value
                    let mut val: u32 = crate::utils::s15_add(upper, 0o77776) as u32;
                    val = val << 14;

                    // Add in the lower portion into the result value
                    val |= crate::utils::s15_add(lower, 0o40000) as u32;
                    val
                } else {
                    let mut val: u32 = crate::utils::s15_add(upper, 0o00001) as u32;
                    val = val << 14;
                    val |= crate::utils::s15_add(lower, 0o37777) as u32;
                    val
                };

                if res & 0o4000000000 == 0o4000000000 {
                    res += 1;
                }
                res & 0o3777777777
            }
        }
    }
}

#[cfg(test)]
mod convert_test {
    use std::println;

    #[test]
    fn test_convert() {
        println!("{:o}", super::convert_to_dp(0o37777, 0o40000));
        println!("{:o}", super::convert_to_dp(0o40000, 0o37777));
        println!("{:o}", super::convert_to_dp(0o60000, 0o40000)); // 3000000000

        // Positive and negative zeros. When the upper word of a DP pair is
        // +/-0, the overall sign follows the lower word (the DV convention
        // that yaAGC's SpToDecent uses, agc_engine.c:1075-1084). The result
        // here is sign-extended into the 31-bit one's complement form
        // convert_to_dp produces, so -0 reads as 0o17777777777.
        assert_eq!(super::convert_to_dp(0o77777, 0o00000), 0o00000000000);
        assert_eq!(super::convert_to_dp(0o00000, 0o00000), 0o00000000000);
        assert_eq!(super::convert_to_dp(0o77777, 0o77777), 0o17777777777);
        assert_eq!(super::convert_to_dp(0o00000, 0o77777), 0o17777777777);
    }

    #[test]
    fn test_abs() {
        println!("{:o}", super::s15_abs(0o37776));
        println!("{:o}", super::s15_abs(0o40001));
    }
}

pub trait AgcArith {
    fn ad(&mut self, inst: &AgcInst) -> u16;
    fn ads(&mut self, inst: &AgcInst) -> u16;
    fn das(&mut self, inst: &AgcInst) -> u16;
    fn aug(&mut self, inst: &AgcInst) -> u16;
    fn mp(&mut self, inst: &AgcInst) -> u16;

    fn su(&mut self, inst: &AgcInst) -> u16;
    fn msu(&mut self, inst: &AgcInst) -> u16;
    fn incr(&mut self, inst: &AgcInst) -> u16;
    fn dim(&mut self, inst: &AgcInst) -> u16;
    fn dv(&mut self, inst: &AgcInst) -> u16;
}

impl<'a> AgcArith for AgcCpu<'a> {
    fn ad(&mut self, inst: &AgcInst) -> u16 {
        let a = self.read_s16(REG_A) as u16;
        let k = self.read_s16(inst.get_kaddr()) as u16;

        let mut res: u32 = a as u32 + k as u32;
        if res & 0xFFFF0000 != 0 {
            res += 1;
        }

        //debug!("A: {:x} | K: {:x} = R {:x}", a, k, res);
        self.write_s16(REG_A, (res & 0xFFFF) as u16);
        self.check_editing(inst.get_kaddr());
        2
    }

    fn ads(&mut self, inst: &AgcInst) -> u16 {
        let a = self.read_s16(REG_A) as u32;
        let k = self.read_s16(inst.get_kaddr_ram());

        let mut res: u32 = a as u32 + k as u32;
        if res & 0xFFFF0000 != 0 {
            res += 1;
        }

        let newval = (res & 0xFFFF) as u16;
        self.write_s16(REG_A, newval);
        self.write_s16(inst.get_kaddr_ram(), newval);
        2
    }

    fn das(&mut self, inst: &AgcInst) -> u16 {
        // Stock pair operands are (k-1, k). At k=0 the low operand is the
        // `Erasable[0][-1]` counter pseudo-cell and the high operand is
        // cell 0 (the A register itself) — see AgcCpu::neg1_read.
        let base = inst.get_kaddr_ram();
        let mut k = base;
        if k > 0 {
            k -= 1;
        }

        let a = self.read_s16(REG_A);
        let l = self.read_s16(REG_L);

        let word1 = if base == 0 {
            self.neg1_read()
        } else {
            self.read_s16(k)
        };
        let word2 = if base == 0 {
            self.read_s16(0)
        } else {
            self.read_s16(k + 1)
        };

        let mut res_upper = crate::utils::s16_add(a, word1);
        let mut res_lower = crate::utils::s16_add(l, word2);

        match res_lower & 0o140000 {
            0o040000 => {
                res_upper = crate::utils::s16_add(res_upper, 0o00001);
                res_lower = crate::utils::overflow_correction(res_lower);
            }
            0o100000 => {
                res_upper = crate::utils::s16_add(res_upper, 0o177776);
                res_lower = crate::utils::overflow_correction(res_lower);
            }
            _ => {}
        };

        self.write_s16(REG_L, 0);
        match res_upper & 0o140000 {
            0o040000 => {
                self.write_s16(REG_A, 0o000001);
            }
            0o100000 => {
                self.write_s16(REG_A, 0o177776);
            }
            _ => {
                self.write_s16(REG_A, 0o000000);
            }
        }

        if base == 0 {
            // c(0) := SignExtend(Lsw) overwrites the marker just written
            // to A (stock does the same: c(Address10)=c(RegA) is the SAME
            // cell), and c(-1) := Msw corrupts the counter's top bits.
            self.write_s16(0, res_lower);
            self.neg1_write(res_upper);
        } else {
            self.write_s16(k, res_upper);
            self.write_s16(k + 1, res_lower);
        }
        3
    }

    fn aug(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();

        match k {
            REG_A | REG_Q => {
                let v = self.read_s16(k as usize);
                let newv = match v & 0o100000 {
                    0o100000 => v - 1,
                    0o000000 => v + 1,
                    _ => {
                        error! {"This should be hit"};
                        0
                    }
                };
                self.write_s16(k as usize, newv);
            }
            _ => {
                let v = self.read_s15(k as usize);
                // AUG is +1 on non-negative values; a 0o37777 operand
                // positive-overflows the sum and raises a timer interrupt
                // request, same pinch-hit as INCR (agc_engine.c:1346-1360,
                // agc_engine.c:3299).
                if v == 0o37777 {
                    self.timer_incr_rupt(k as usize);
                }
                let newv = match v & 0o40000 {
                    0o40000 => v - 1,
                    0o00000 => v + 1,
                    _ => {
                        error! {"This should be hit"};
                        0
                    }
                };
                self.write_s15(k as usize, newv);
            }
        }

        2
    }

    ///
    /// ## MP instruction
    ///
    /// The following instruction performs arithmetic multiply between the value
    /// stored in A and in K, and the Double Precision result is stored in A/L
    ///
    /// ### Parameters
    ///  - `inst` - Agc Instruction Structure that has been disassembled
    ///
    fn mp(&mut self, inst: &AgcInst) -> u16 {
        // Fetch the A and K values in preparation to multiply. Also capture the
        // sign values of each of these so we know what the result should be.
        // Get the Sign and Magnitude Bits from A
        let a = self.read_s15(REG_A);
        let a_sign = a & 0o40000;
        let a_mag = if a_sign != 0o0 {
            (!a) & 0o37777
        } else {
            a & 0o37777
        };

        // Get the Sign and Magnitude Bits from K so we can perform basic
        // magnitude multiplication and apply the sign at the end of
        // the operation
        let k = self.read_s15(inst.get_kaddr());
        let k_sign = k & 0o40000;
        let k_mag = if k_sign != 0o0 {
            (!k) & 0o37777
        } else {
            k & 0o37777
        };

        let mut res = (a_mag as u32 * k_mag as u32) & 0o1777777777;
        if k_sign != a_sign {
            // Handle the case where we have a zero result and non-zero result.
            // With the zero result, we have more conditions to statisfy
            match res {
                // Handle the condition based on the documentation on the
                // VirtualAGC site that lists:
                //    1. The result is +0, unless
                //    2. The factor in the accumulator had been ±0 and the
                //       factor in K had been non-zero of the opposite sign,
                //       in which case the result is -0.
                0o0000000000 | 0o1777777777 => {
                    // Check to see if A is +/-0 but K != +/-0
                    // to ensure a negative zero
                    if (a_mag == 0o0 || a_mag == 0o77777) && (k_mag != 0o0 && k_mag != 0o77777) {
                        res = 0o3777777777;
                    }
                    // We have a zero result, and alternating sign, but the #2
                    // criteria did not statisfy (a == 0 && k != 0)
                    else {
                        res = 0o0000000000;
                    }
                }

                // Otherwise, follow the regular rule for signed multiplication
                // where alternating signs yield a negative result while same
                // signs yield a positive result
                _ => {
                    res = (!res) & 0o3777777777;
                }
            }
        }
        self.write_dp(REG_A, res);
        3
    }

    fn incr(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();
        let val: u32 = self.read(k) as u32;
        trace!("INCR: {:x}: {:x}", k, val);

        // yaAGC InterruptRequests() pinch-hit (agc_engine.c:1346-1360,
        // called from the INCR case at agc_engine.c:2783): a +1 whose
        // uncorrected sum is positive-overflowed (ValueOverflowed != P0,
        // agc_engine.c:1026-1037) raises a request on TIME5/TIME3/TIME4.
        // ragc timer registers hold 15-bit values without a bit-15 sign,
        // so on the increment path that condition is exactly val==0o37777.
        if val == 0o37777 {
            self.timer_incr_rupt(k);
        }

        let kval = match k {
            REG_A | REG_Q => match val {
                0o077777 => val & 0o177777,
                0o177777 => 0o000001,
                _ => (val + 1) & 0o177777,
            },
            _ => match val {
                0o37777 => 0o00000,
                0o77777 => 0o00001,
                _ => (val + 1) & 0o77777,
            },
        };

        self.write(k, (kval & 0o177777) as u16);
        2
    }

    ///
    /// ## SU instruction
    ///
    /// The following instruction performs a subtraction of value at K from
    /// the Accumulator.
    ///
    /// ### Parameters
    ///  - `inst` - Agc Instruction Structure that has been disassembled
    ///
    fn su(&mut self, inst: &AgcInst) -> u16 {
        let a = self.read_s16(REG_A);
        let kval = !self.read_s16(inst.get_kaddr_ram());
        let mut res: u32 = a as u32 + kval as u32;
        if res & 0xFFFF0000 != 0x00000000 {
            res += 1;
        }
        self.write_s16(REG_A, (res & 0xFFFF) as u16);
        self.check_editing(inst.get_kaddr_ram());
        2
    }

    ///
    /// ## MSU instruction
    ///
    /// The following instruction performs a modular subtraction. This is
    /// performing a subtraction of two 2s-compliment values and storing the
    /// 1s compliment result into A.
    ///
    /// ### Parameters
    ///  - `inst` - Agc Instruction Structure that has been disassembled
    ///
    fn msu(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();
        match k {
            REG_A | REG_Q => {
                let kval = !self.read_s16(k);
                let aval = self.read_s16(REG_A);
                let mut res = (kval as u32 + aval as u32 + 1) & 0o177777;
                if res & 0o100000 == 0o100000 {
                    res = (res + 0o177777) & 0o177777;
                }

                trace!("MSU16: A2{:6o} - K2{:6o} = A1{:6o}", aval, kval, res);
                self.write_s16(REG_A, (res & 0o177777) as u16);
            }
            _ => {
                let kval = !self.read_s15(k) & 0o77777;
                let aval = self.read_s15(REG_A);
                let mut res = (kval + 1 + aval) & 0o77777;
                if res & 0o40000 == 0o40000 {
                    res = (res + 0o77777) & 0o77777;
                }

                trace!("MSU15: A2{:5o} - K2{:5o} = A1{:5o}", aval, kval, res);
                self.write_s15(REG_A, res);
            }
        }

        self.check_editing(k);
        2
    }

    ///
    /// ## DIM instruction
    ///
    /// The following instruction diminishes the magnitude of the value stored
    /// in K. When the value is 0(+/-), then the operation becomes a no-operation
    /// and K stays as zero.
    ///
    /// ### Parameters
    ///  - `inst` - Agc Instruction Structure that has been disassembled
    ///
    fn dim(&mut self, inst: &AgcInst) -> u16 {
        let k = inst.get_kaddr_ram();
        let kval = self.read_s16(k);
        debug!("DIM: {:x}: {:x}", k, kval);

        // Check to see what we need to do with this value. Depending on what
        // value we read, we perform different operations
        match kval {
            // If we are +/-0, then we just nop and don't alter the K value
            // From here.
            0o177777 | 0o00000 => {},

            // This means we are non-zero so we need to DIM the magnitude of
            // the value stored in K.
            _ => {
                if kval & 0o40000 == 0o40000 {
                    self.write_s16(k, kval + 1);
                } else {
                    // This is due to the rule of 1 + (-1) = -0;
                    // Because of this and since we are not doing a proper
                    // one's compliment addition, check for 0 before doing
                    // anything else
                    if kval - 1 == 0 {
                        self.write_s16(k, 0o177777);
                    } else {
                        self.write_s16(k, kval - 1);
                    }
                }
            }
        };

        2
    }

    ///
    /// ## DV instruction
    ///
    /// Verbatim port of stock yaAGC `case 0110/0111` (agc_engine.c:3090-3203),
    /// validated against the EXTEND-prefixed stock-engine truth grid in
    /// `tests/dv_stock_truth.rs` (1008/1008). The earlier hand-rolled model
    /// diverged on every path that reads L through the stock per-cycle
    /// normalization (agc_engine.c:3505) or the SpToDecent/DecentToSp
    /// normalization of the (A,L) pair (:3098-3099) — notably the L = -0
    /// class, where the gate (:3139) routes into SimulateDV.
    ///
    /// ### Parameters
    ///
    ///   - `inst` - Instruction that was assembled to DV instruction
    ///
    fn dv(&mut self, inst: &AgcInst) -> u16 {
        // Stock case 0110 reads c(RegA) raw (:2451), the normalized c(RegL)
        // image (:3097 + :3505), and the divisor cell SignExtended (:3135).
        // dv_regs carries the whole decision tree; register writes mirror
        // stock's write widths (A raw, L via the masked 15-bit cell).
        let (a_out, l_out) = dv_regs(
            self.read(REG_A),
            self.read(REG_L),
            self.read(inst.get_kaddr_ram()),
        );
        self.write(REG_A, a_out);
        if let Some(l) = l_out {
            self.write(REG_L, l);
        }
        6
    }
}

/// Pure form of the stock `case 0110` decision tree (agc_engine.c:3090-3203)
/// for the harness-side step models in `agc-sw-support`: inputs are the
/// register images as the engine sees them (A raw-16, ragc's masked L cell,
/// raw divisor cell); returns (raw-16 A, masked L cell) with `None` L when
/// stock leaves L untouched (:3147-3163). See `AgcArith::dv` for the branch
/// citations; validated as one code path by tests/dv_stock_truth.rs (1008/1008
/// stock grid).
pub fn dv_regs(a_raw: u16, l_cell: u16, div_cell: u16) -> (u16, Option<u16>) {
    let l16 = sign_extend16(l_cell & 0o77777);
    let mut ap0 = overflow_correction16(a_raw); // :3096 (<= 0o77777)
    let mut ap1 = l16; // :3097

    // :3098-3099 — normalize the DP pair through the decent form.
    let decent = sp_to_decent(ap0, ap1);
    let (m2, l2) = decent_to_sp(decent);
    ap0 = m2;
    ap1 = l2;

    let abs_a = abs_sp(ap0); // :3101
    let abs_l = abs_sp(ap1); // :3102

    // Divisor from an erasable/RAM cell: Div16 = SignExtend(*mem) (:3135).
    // (Register divisors A/L/Z, :3104-3131, are unreachable through
    // ragc's get_kaddr_ram path and were already unsupported.)
    let div16 = sign_extend16(div_cell);
    let abs_k = abs_sp(overflow_correction16(div16)); // :3138

    if abs_a > abs_k || (abs_a == abs_k && abs_l != 0) {
        // :3139 — the shift/subtract array is ungated; stock simulates the
        // hardware registers bit-exactly in SimulateDV (:1758-1829).
        // The third disjunct ValueOverflowed(Div16) != AGC_P0 is vacuous:
        // SignExtend leaves bits 15/14 agreeing (:1052-1055, :1026-1037).
        let (a, l) = simulate_dv(a_raw, l16, div16);
        (a, Some(l))
    } else if abs_a == 0 && abs_l == 0 {
        // :3147-3163 — dividend +/-0, divisor not: sign rule on A, L stays.
        let operand = if (l16 & 0o40000) == (overflow_correction16(div16) & 0o40000) {
            if abs_k == 0 {
                0o037777
            } else {
                0o000000
            }
        } else if abs_k == 0 {
            0o040000
        } else {
            0o077777
        };
        (sign_extend16(operand), None) // :3162
    } else if abs_a == abs_k && abs_l == 0 {
        // :3164-3176 — |divisor| == |dividend|, L +/-0: saturate.
        let operand = if ap0 == overflow_correction16(div16) {
            0o037777
        } else {
            0o040000
        };
        // :3175 write_s16 of SignExtend(AccPair[0]) == masked ap0 (oc of an
        // already-sign-extended word is the identity), then :3176.
        (sign_extend16(operand), Some(ap0 & 0o77777))
    } else {
        // :3185-3202 — safe to actually divide. C truncating division
        // matches Rust i32 / and % exactly.
        let dividend = agc2cpu2(decent);
        let divisor = agc2cpu(overflow_correction16(div16));
        let quotient = dividend / divisor;
        let remainder = dividend % divisor;
        let a = sign_extend16(cpu2agc(quotient)); // :3192
        // :3194-3202. Stock's +/-0 remainder writes normalize through
        // write_s16 to masked 0 or 0o77777.
        let l = if remainder == 0 {
            if dividend >= 0 {
                0o000000
            } else {
                0o077777
            }
        } else {
            sign_extend16(cpu2agc(remainder)) & 0o77777 // :3202
        };
        (a, Some(l))
    }
}

// ---------------------------------------------------------------------------
// Stock-yaAGC arithmetic helpers, verbatim ports (agc_engine.c line cites).
// All operate on the engine's 16-bit sign-duplicated word form.
// ---------------------------------------------------------------------------

/// yaAGC `OverflowCorrected` (agc_engine.c:1043-1047): move bit 15 down onto
/// bit 14. (ragc's utils::overflow_correction saturates instead; DV needs the
/// stock bit-move semantics on raw-16 inputs.)
fn overflow_correction16(value: u16) -> u16 {
    (value & 0o37777) | ((value >> 1) & 0o40000)
}

/// yaAGC `SignExtend` (agc_engine.c:1052-1055): duplicate bit 14 into bit 15.
fn sign_extend16(word: u16) -> u16 {
    (word & 0o77777) | ((word << 1) & 0o100000)
}

/// yaAGC `AbsSP` (agc_engine.c:1157-1162): absolute value of an SP word
/// (bit-14 sign; note AbsSP(0o40000, i.e. a sign-overflowed -0 image, is
/// 0o37777, not 0 — the trap the old gate tripped on).
fn abs_sp(value: u16) -> u16 {
    if value & 0o40000 != 0 {
        (!value) & 0o77777
    } else {
        value
    }
}

/// yaAGC `SpToDecent` (agc_engine.c:1069-1127): pack an (Msb, Lsb) SP pair
/// into the 30-bit sign-extended "decent" one's-complement form.
fn sp_to_decent(msb: u16, lsb: u16) -> i32 {
    let mut msb = msb & 0o177777;
    let mut lsb = lsb & 0o177777;
    if msb == 0o000000 || msb == 0o77777 {
        // Msb is zero: overall sign follows Lsb (the DV convention, :1074-1083).
        let mut value = sign_extend16(lsb) as i32;
        if value & 0o100000 != 0 {
            value |= !0o177777; // int sign-extension in stock
        }
        return 0o777_7777_777 & value;
    }
    if (0o40000 & lsb) != (0o40000 & msb) {
        if lsb == 0o000000 || lsb == 0o77777 {
            // Adjust the sign of Lsb to match Msb (:1090-1095).
            lsb = if 0 == (0o40000 & msb) { 0o000000 } else { 0o77777 };
        } else {
            // Msb nonzero positive, Lsb nonzero negative (after complement):
            // borrow 2**14 from Msb into Lsb (:1096-1117).
            let complement = 0o40000 & msb;
            if complement != 0 {
                msb = 0o77777 & !msb;
                lsb = 0o77777 & !lsb;
            }
            msb -= 1;
            lsb = (lsb + 0o40000 + 1) & 0o77777;
            if complement != 0 {
                msb = 0o77777 & !msb;
                lsb = 0o77777 & !lsb;
            }
        }
    }
    let mut value = (0o377_7740_000 & ((msb as i32) << 14)) | (0o37777 & lsb as i32);
    if 0o20_0000_0000 & value != 0 {
        value |= 0o40_0000_0000;
    }
    value
}

/// yaAGC `DecentToSp` (agc_engine.c:1130-1139): split a decent value back
/// into an overflow-corrected (Msb, Lsb) SP pair.
fn decent_to_sp(decent: i32) -> (u16, u16) {
    let sign = decent & 0o40_0000_0000;
    let mut lsb = (0o37777 & decent) as u16;
    if sign != 0 {
        lsb |= 0o40000;
    }
    let msb = overflow_correction16(((0o177777 & (decent >> 14)) as u16) & 0o177777);
    (msb, lsb)
}

/// yaAGC `AddSP16` (agc_engine.c:1142-1150): one's-complement addition with
/// end-around carry on the 16-bit field.
fn add_sp16(addend1: u16, addend2: u16) -> u16 {
    let mut sum = addend1 as u32 + addend2 as u32;
    if sum & 0o200000 != 0 {
        sum += 1;
        sum &= 0o177777;
    }
    sum as u16
}

/// yaAGC `agc2cpu` (agc_engine.c:932-940).
fn agc2cpu(input: u16) -> i32 {
    if 0 != (0o40000 & input) {
        -((0o37777 & !(input as i32)) as i32)
    } else {
        (0o37777 & input) as i32
    }
}

/// yaAGC `agc2cpu2` (agc_engine.c:957-963).
fn agc2cpu2(input: i32) -> i32 {
    if 0 != (0o20_0000_0000 & input) {
        -(0o17_7777_7777 & !input)
    } else {
        0o17_7777_7777 & input
    }
}

/// yaAGC `cpu2agc` (agc_engine.c:945-952).
fn cpu2agc(input: i32) -> u16 {
    if input < 0 {
        (0o77777 & !(-input)) as u16
    } else {
        (0o77777 & input) as u16
    }
}

/// yaAGC `SimulateDV` (agc_engine.c:1758-1829), verbatim port of the
/// ungated hardware DV shift/subtract array. Used whenever |A,L| exceeds
/// |divisor| (including divisor 0), where the result is "total nonsense"
/// that still must match the real AGC bit-for-bit. Inputs are the RAW
/// register images: a = c(RegA) raw (:1767), l = the normalized L image
/// (:1768 + :3505).
fn simulate_dv(a_raw: u16, l_norm16: u16, divisor: u16) -> (u16, u16) {
    let mut a = a_raw & 0o177777;
    let mut l = l_norm16 & 0o177777;
    let mut divisor = divisor & 0o177777;

    // Assume A contains the sign of the dividend.
    let mut dividend_sign = a & 0o100000;
    if dividend_sign == 0 {
        a = 0o177777 & !a;
    }
    // If A is now -0, take the dividend sign from L.
    if a == 0o177777 {
        dividend_sign = l & 0o100000;
    }
    // Negate L if the dividend is negative.
    if dividend_sign != 0 {
        l = 0o177777 & !l;
    }

    l = add_sp16(l, 0o40000);
    // If this did not cause positive overflow, add one to A.
    // ValueOverflowed(l) == AGC_P1 iff (l & 0140000) == 0040000
    // (agc_engine.c:1026-1037).
    if l & 0o140000 != 0o040000 {
        a = add_sp16(a, 1);
    }
    let mut remainder = a;

    // Record the sign of the divisor, and then take its absolute value.
    let divisor_sign = divisor & 0o100000;
    if divisor_sign != 0 {
        divisor = 0o177777 & !divisor;
    }
    // Initialize the quotient via a WYD on L.
    let quotient_sign = l & 0o100000;
    let mut quotient = quotient_sign | ((l & 0o37777) << 1) | (quotient_sign >> 15);

    for _ in 0..14 {
        quotient = (quotient << 1) & 0o177777;
        // Perform a WYD on the remainder.
        let remainder_sign = remainder & 0o100000;
        remainder = remainder_sign | ((remainder & 0o37777) << 1);
        // The sign is only placed in bit 1 if the quotient's new
        // bit 16 is 1.
        if quotient & 0o100000 == 0 {
            remainder |= remainder_sign >> 15;
        }
        // Add the divisor to the remainder.
        let sum = add_sp16(remainder, divisor);
        if sum & 0o100000 != 0 {
            quotient |= 1;
            remainder = sum;
        }
    }

    // Restore the proper quotient sign.
    let a_out = quotient_sign | (quotient & 0o77777);
    let l_out = if dividend_sign != 0 {
        remainder
    } else {
        0o177777 & !remainder
    };
    (
        if dividend_sign != divisor_sign {
            0o177777 & !a_out
        } else {
            a_out
        },
        // Stock: c(RegL) = SignExtend(l_out) (:1828), then the cycle-end
        // normalization se(oc()) at :3505; ragc's masked L cell holds that
        // normalized image, i.e. stock OverflowCorrected(l_out) masked.
        overflow_correction16(l_out) & 0o77777,
    )
}
