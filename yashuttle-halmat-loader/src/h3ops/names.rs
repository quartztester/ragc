//! NAME (pointer) assign/compare family NASN, NEQU/NNEQ: stock interp.c
//! 6196-6214 and 6216-6241. Pointer identity via SytEntry::name_target
//! (stock syt[].name_target, state.h 301-304).

use super::*;

/// OP_NASN (interp.c 6196-6214): both operands are plain SYT references
/// to the TARGET/RECEIVER data items (never resolved as values —
/// pointer semantics are implicit in the opcode). NULL source = any
/// non-SYT (IMD) operand per NINT.md's confirmed NULL encoding.
/// Divergence (harmless, documented in NOTES.md): stock also sets
/// syt[].type = SYT_TYPE_NAME; this port's SytKind has no Name variant
/// and nothing ported reads a NAME type tag.
pub(super) fn op_nasn(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 2 {
        it.fail(ins, "NASN: expected 2 operands".into());
        it.pc = pc0 + 1;
        return false;
    }
    if o[1].qual != QUAL_SYT {
        it.fail(ins, "NASN: receiver must be SYT".into());
        it.pc = pc0 + 1;
        return false;
    }
    let target = if o[0].qual == QUAL_SYT { o[0].data } else { HALMAT_NAME_NULL };
    let dest = o[1].data as usize;
    if dest >= HALMAT_SYT_MAX {
        it.fail(ins, "NASN: SYT index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    it.syt[dest].name_target = target;
    true
}

/// OP_NEQU/OP_NNEQ (interp.c 6216-6241): TRUE when both sides' stored
/// pointer TARGETS match (identity, not target-value equality). An unset
/// NAME keeps name_target 0 (stock zero-init quirk, 6221-6226 comment:
/// not reliably NULL-equivalent; no fixture exercises it).
pub(super) fn op_nequality(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 2 {
        it.fail(ins, "NEQU/NNEQ: expected 2 operands".into());
        it.pc = pc0 + 1;
        return false;
    }
    if o[0].qual != QUAL_SYT || o[1].qual != QUAL_SYT {
        it.fail(ins, "NEQU/NNEQ: both operands must be SYT".into());
        it.pc = pc0 + 1;
        return false;
    }
    if ins.index >= HALMAT_VAC_MAX {
        it.fail(ins, "VAC index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    let (a, b) = (o[0].data as usize, o[1].data as usize);
    if a >= HALMAT_SYT_MAX || b >= HALMAT_SYT_MAX {
        it.fail(ins, "NEQU/NNEQ: SYT index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    let equal = it.syt[a].name_target == it.syt[b].name_target;
    let result = if ins.opcode == OP_NEQU { equal } else { !equal };
    it.set_vac_bool(ins.index, result);
    true
}
