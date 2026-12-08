#[cfg(test)]
mod arith_tests {
    use crate::cpu;
    use crate::instr::tests::{init_agc, validate_cpu_state};
    use std::println;

    // =========================================================================
    // MP instruction tests
    //
    // Vectors below marked "yaAGC-verified" were cross-checked against the
    // yaAGC binary by running one probe ROM per vector (INHINT / CA const /
    // EXTEND / MP rom-cell / park), reading A and L after MP retired, and
    // against a verbatim port of the MP case in yaAGC's agc_engine.c
    // (case 0170, lines 3420-3470). A ragc-vs-yaAGC exhaustive sweep over
    // all 2^16 accumulator patterns x 2^15 memory operands matched on every
    // input, so ragc's MP is equivalent to yaAGC's MP. yaAGC's MP has no
    // rounding step and cannot overflow (a 14-bit magnitude times a 14-bit
    // magnitude is at most 28 bits, which the 29-bit DP result field holds),
    // so there is no OV flag or TC trap associated with MP in yaAGC.
    //
    // Convention: yaAGC keeps L 16-bit sign-mirrored (e.g. 0o177776); ragc
    // stores L 15-bit (0o77776). Probe L values map to ragc L by dropping
    // bit 15. A is 16-bit sign-mirrored in both.
    // =========================================================================
    #[test]
    fn arith_mp_tests() {
        let mut cpu = init_agc();
        let srcs = [
            // Normal Multiplication (A, K, Kval, ExpA, ExpL)
            (0o00002, 0o200, 0o00002, 0o000000, 0o00004),
            (0o77775, 0o200, 0o77775, 0o000000, 0o00004),
            (0o00002, 0o200, 0o77775, 0o177777, 0o77773),
            (0o77775, 0o200, 0o00002, 0o177777, 0o77773),
            // Test Zero Case where it depends on which operand is what sign
            // to determine + or - 0
            (0o00000, 0o200, 0o00000, 0o000000, 0o00000), // Normal Positive Zero
            (0o77777, 0o200, 0o77777, 0o000000, 0o00000), // Positive Zero because
            // they are both zero
            (0o00000, 0o200, 0o77776, 0o177777, 0o77777), // Negative Zero because
            // A has the zero
            (0o00000, 0o200, 0o77777, 0o000000, 0o00000), // Positive Zero because
            // they are both zero
            (0o77777, 0o200, 0o00000, 0o000000, 0o00000), // Positive Zero because
            // they are both zero
            (0o77777, 0o200, 0o00001, 0o177777, 0o77777), // Negative Zero because
            // A has the zero
            (0o00001, 0o200, 0o77777, 0o000000, 0o00000), // Positive Zero because
            // A is not the zero
            (0o77776, 0o200, 0o00000, 0o000000, 0o00000), // Positive Zero because
                                                          // A is not the zero
            // yaAGC-verified vectors (see header comment). Octal triples:
            // A x K = (A_result, L_result).
            // -16382 * +3 = -49146: upper -2, lower overflowed +5 pair
            (0o40001, 0o200, 0o00003, 0o177775, 0o040005),
            // +3 * -16382: same product, opposite operand order
            (0o00003, 0o200, 0o40001, 0o177775, 0o040005),
            // +16383 * -16383: sign flip with an overflowed operand
            (0o37777, 0o200, 0o40000, 0o140001, 0o077776),
            // -16382 * +0: K is +/-0 => +0 result regardless of A's sign
            (0o40001, 0o200, 0o00000, 0o000000, 0o000000),
            // +3 * -0: same +/-0 rule from the other side
            (0o00003, 0o200, 0o77777, 0o000000, 0o000000),
            // -0 * -1: both operands negative signs, zero product => +0
            (0o77777, 0o200, 0o77776, 0o000000, 0o000000),
            // +16383 * +16383 = 0o1777600001: largest positive product
            // (fills all 28 product bits, no overflow possible)
            (0o37777, 0o200, 0o37777, 0o037776, 0o000001),
            // -16383 * -16382: both overflowed-value operands, positive result
            (0o40000, 0o200, 0o40001, 0o037775, 0o000002),
            // -16383 * +2 = -32766: negative, lower carries overflowed pair
            (0o40000, 0o200, 0o00002, 0o177776, 0o040001),
            // -16383 * -16383: same as +16383^2 via negative signs
            (0o40000, 0o200, 0o40000, 0o037776, 0o000001),
        ];

        for (aval, k, kval, exp_aval, exp_lval) in srcs.iter() {
            let inst_data: u16 = 0o70000 + (*k as u16);
            println!(
                "Testing MP: {:o} {:o} {:o} {:o}",
                aval, kval, exp_aval, exp_lval
            );

            // The fork's ROM is immutable (AgcRom::write always ignores), so
            // run the instruction pair out of writable erasable RAM instead
            // of the old 0x800 ROM scratch area that never actually landed.
            cpu.write(0o100, 0o00006);
            cpu.write(0o101, inst_data);

            cpu.reset();
            cpu.update_pc(0o100);
            cpu.write_s15(cpu::REG_A, *aval);
            cpu.write_s15(*k, *kval);

            cpu.step();
            validate_cpu_state(&mut cpu, 0o101);
            cpu.step();
            validate_cpu_state(&mut cpu, 0o102);

            assert_eq!(cpu.read(cpu::REG_A), *exp_aval);
            assert_eq!(cpu.read(cpu::REG_L), *exp_lval);
        }
    }
}
