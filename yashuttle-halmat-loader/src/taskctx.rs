//! H3b wave additions (ragc #48 row 15, batch sw-151): the standalone
//! opcode-keyed `op_cost_ticks` port (interp.c's virtual-time calibration
//! table, flattened to a direct opcode match per the H3-OWNERSHIP merge
//! guidance) and the `TaskCtx` field stub H3c appends to.
//!
//! Costs are stock's measured ticks (unpriced opcodes keep the outer
//! default 60; XXST/XXAR follow io_pending context exactly as in
//! interp.c). Virtual time is H3c contract currency: never observable on
//! stdout, never checked by the H3b goldens.

use crate::halmat::{HalmatInstr, QUAL_IMD, QUAL_SYT};
use crate::symtab::SymShape;

/// TaskCtx: single-task stub of `halmat_task_t` (H3c appends scheduling
/// fields — wake_deadline, awaiting_next_cycle, dormancy state — here).
#[derive(Clone, Debug)]
pub struct TaskCtx {
    pub virtual_time: i64,
    pub instr_count: u64,
    pub call_depth: u32,
}

impl Default for TaskCtx {
    fn default() -> Self {
        TaskCtx { virtual_time: 0, instr_count: 0, call_depth: 0 }
    }
}

/// op_cost_ticks (interp.c). `write_kind` mirrors the state the stock
/// lookup reads from `state->io_pending` (2 = WRITE frame, other = READ,
/// -1 = none/call); `callee_call` marks a QUAL_SYT XXST opener.
pub fn op_cost_ticks(
    ins: &HalmatInstr,
    io_kind: i32,
    io_is_call: bool,
    matrix_rows: i32,
    matrix_cols: i32,
) -> i64 {
    match ins.opcode {
        // Bookkeeping: free. 0x01B TSUB, 0x045/0x046 SFST/SFND, 0x047
        // SFAR join the stock free-list (interp.c op_cost_ticks, the
        // OP_TSUB/OP_EXTN and OP_SFST...OP_SFAR case lines).
        0x000 | 0x003 | 0x004 | 0x005 | 0x002 | 0x007 | 0x008 | 0x00D | 0x00E | 0x013 | 0x014
        | 0x01F | 0x020 | 0x021 | 0x026 | 0x019 | 0x031 | 0x051 | 0x052 | 0x059 | 0x05A
        | 0x05B | 0x001 | 0x01B | 0x045 | 0x046 | 0x047 | 0x801 | 0x802 | 0x803 | 0x804
        | 0x841 | 0x8A1 | 0x8C1 | 0x901 | 0x941 | 0x981 | 0x9C1 => 0,
        0x011 => 1, // EFOR
        0x010 => 0, // DFOR
        0x030 => 4, // CLOS
        0x501 => 9, // SASN
        0x601 => 5, // IASN
        0x101 => 2, // BASN
        0x201 => 13, // CASN
        0x401 => 7, // VASN
        0x301 => 29, // MASN
        0x5AB | 0x6CB => 1, // SADD/IADD
        0x01E => 6, // FCAL
        0x01D => 5, // PCAL
        0x032 => 2, // RTRN
        0x00B => 2, // CTST
        0x025 => {
            // XXST: WRITE opener base 40; READ opener 0; CALL default.
            if ins.operand_count >= 1 && ins.operands[0].qual == QUAL_IMD {
                if (ins.operands[0].data as i16) == 2 {
                    return 40;
                }
                return 0;
            }
            if ins.operand_count >= 1 && ins.operands[0].qual == QUAL_SYT {
                return 60;
            }
            if io_is_call {
                60
            } else {
                0
            }
        }
        0x027 => {
            // XXAR: per-argument weights (stock io_pending context).
            if !io_is_call && io_kind == 2 && ins.operand_count >= 1 {
                return match ins.operands[0].tag1 {
                    1 => 73,
                    2 => 115,
                    5 => 64,
                    6 => 62,
                    3 => {
                        if matrix_rows > 0 && matrix_cols > 0 {
                            285 + 64 * matrix_rows as i64 * matrix_cols as i64
                        } else {
                            60
                        }
                    }
                    4 => 336,
                    10 => 564,
                    _ => 60,
                };
            }
            if !io_is_call && io_kind != 2 && io_kind != -1 && ins.operand_count >= 1 {
                return match ins.operands[0].tag1 {
                    2 => 114,
                    3 => 340,
                    4 => 279,
                    5 => 72,
                    6 => 83,
                    10 => 519,
                    _ => 60,
                };
            }
            60
        }
        _ => 60,
    }
}

/// Shape of an XXAR MATRIX argument for the cost table.
pub fn matrix_arg_shape(shape: SymShape, rows: i32, cols: i32) -> (i32, i32) {
    if shape == SymShape::Matrix {
        (rows, cols)
    } else {
        (0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::halmat::HalmatOperand;

    fn ins(opcode: u16, tag1: u8, qual: u8, data: u16) -> HalmatInstr {
        let mut op = HalmatOperand { qual, tag1, tag2: 0, data: 0 };
        let mut i = HalmatInstr {
            index: 0,
            tag: 0,
            numop: 0,
            opcode,
            copt: 0,
            operand_count: 1,
            operands: Default::default(),
        };
        op.data = data;
        i.operands[0] = op;
        i
    }

    #[test]
    fn cost_table_basics() {
        assert_eq!(op_cost_ticks(&ins(0x501, 5, 1, 0), -1, false, 0, 0), 9); // SASN
        assert_eq!(op_cost_ticks(&ins(0x030, 0, 0, 0), -1, false, 0, 0), 4); // CLOS
        assert_eq!(op_cost_ticks(&ins(0x999, 0, 0, 0), -1, false, 0, 0), 60); // default
        // WRITE XXST base
        assert_eq!(op_cost_ticks(&ins(0x025, 0, QUAL_IMD, 2), 2, false, 0, 0), 40);
        // WRITE XXAR CHARACTER
        assert_eq!(op_cost_ticks(&ins(0x027, 2, 1, 0), 2, false, 0, 0), 115);
        // matrix WRITE arg scales with size
        assert_eq!(op_cost_ticks(&ins(0x027, 3, 1, 0), 2, false, 2, 2), 285 + 64 * 4);
        // sw-155-ops1: stock free-list additions; Q-cvt/SHP/compare family
        // has no stock arm and rides the 60 default (asserted above).
        assert_eq!(op_cost_ticks(&ins(0x01B, 0, 0, 0), -1, false, 0, 0), 0); // TSUB
        assert_eq!(op_cost_ticks(&ins(0x047, 0, 0, 0), -1, false, 0, 0), 0); // SFAR
        assert_eq!(op_cost_ticks(&ins(0x1C2, 0, 0, 0), -1, false, 0, 0), 60); // ITOQ
        assert_eq!(op_cost_ticks(&ins(0x057, 0, 0, 0), -1, false, 0, 0), 60); // NASN
    }
}
