//! Class-7 compare/branch FREE arms: CAND/COR/CNOT (interp.c 6441-6486)
//! and MEQU/MNEQ/VEQU/VNEQ (8397-8421). H3c tier, batch sw-151.
use super::*;
use crate::halmat::HalmatInstr;
use super::init_bits::resolve_container_h3c;

pub(super) fn op_logical(it: &mut Interp, ins: &HalmatInstr) {
    if ins.opcode == OP_CNOT {
        if ins.operand_count != 1 {
            it.fail(ins, "logical NOT: expected 1 operand".into());
            return;
        }
        let a = match rv_resolve(it, ins, 0) {
            Some(v) => v,
            None => return,
        };
        let r = to_int(&a) == 0;
        it.set_vac_bool(ins.index, r);
        return;
    }
    if ins.operand_count != 2 {
        it.fail(ins, "logical AND/OR: expected 2 operands".into());
        return;
    }
    let a = match rv_resolve(it, ins, 0) {
        Some(v) => v,
        None => return,
    };
    let b = match rv_resolve(it, ins, 1) {
        Some(v) => v,
        None => return,
    };
    let ab = to_int(&a) != 0;
    let bb = to_int(&b) != 0;
    let r = if ins.opcode == OP_CAND { ab && bb } else { ab || bb };
    it.set_vac_bool(ins.index, r);
}

pub(super) fn op_container_eq(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 2 {
        it.fail(ins, "MEQU/MNEQ/VEQU/VNEQ: expected 2 operands".into());
        return;
    }
    let (ea, ca) = match resolve_container_h3c(it, sc, &ins.operands[0]) {
        Ok(v) => v,
        Err(()) => return,
    };
    let (eb, cb) = match resolve_container_h3c(it, sc, &ins.operands[1]) {
        Ok(v) => v,
        Err(()) => return,
    };
    let mut all_equal = ca == cb;
    if all_equal {
        for i in 0..ca {
            let diff = Scalar::sub(ea[i], eb[i]);
            if !(diff.msw == 0 && diff.lsw == 0) {
                all_equal = false;
                break;
            }
        }
    }
    let is_neq = ins.opcode == OP_MNEQ || ins.opcode == OP_VNEQ;
    it.set_vac_bool(ins.index, if is_neq { !all_equal } else { all_equal });
}

