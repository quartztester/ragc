//! Structure copy/assign/compare family TSUB, TASN, TEQU/TNEQ: stock
//! interp.c 5654-5726 (TSUB single-copy-select), 5993-6137 (TASN
//! shadow-slot whole-structure copy), 6139-6194 (TEQU/TNEQ union field
//! compare), 554-597 (current_copy_index + find_or_create_struct_field*).
//! The SRef slots these read are produced by the sibling-owned EXTN
//! (sw-155-ops2); decks pinning them are DEFERRED until that merge.

use super::*;

/// current_copy_index (interp.c 554-556).
pub(super) fn current_copy_index(it: &Interp) -> i32 {
    if it.arrayed_index >= 0 { it.arrayed_index } else { 0 }
}

/// find_or_create_struct_field_path (interp.c 571-593), index form.
pub(super) fn find_or_create_field(
    it: &mut Interp,
    base: u16,
    mid: &[u16],
    field: u16,
    copy: i32,
) -> usize {
    for (i, e) in it.h3ops.struct_fields.iter().enumerate() {
        if e.base != base || e.field != field || e.copy != copy || e.mid.len() != mid.len() {
            continue;
        }
        if !mid.is_empty() && e.mid != mid {
            continue;
        }
        return i;
    }
    it.h3ops.struct_fields.push(StructFieldSlot {
        base,
        field,
        copy,
        mid: mid.to_vec(),
        e: SytEntry::default(),
    });
    it.h3ops.struct_fields.len() - 1
}

/// OP_TSUB (interp.c 5654-5726): single-copy-select form only; range
/// select (3 operands) fails loudly. Result slot is consumed by the
/// following EXTN (sw-155-ops2) via a QUAL_VAC reference.
pub(super) fn op_tsub(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 2 {
        it.fail(ins, "TSUB: only the single-copy-select form (2 operands) is implemented".into());
        it.pc = pc0 + 1;
        return false;
    }
    if o[0].qual != QUAL_SYT {
        it.fail(ins, "TSUB: expected a SYT structure operand".into());
        it.pc = pc0 + 1;
        return false;
    }
    if ins.index >= HALMAT_VAC_MAX {
        it.fail(ins, "VAC index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    let copy_number: i32 = match o[1].qual {
        QUAL_IMD => (o[1].data as i16) as i32,
        QUAL_SYT => match it.resolve_operand(&o[1], ins) {
            Ok(v) => to_int(&v),
            Err(()) => {
                it.pc = pc0 + 1;
                return false;
            }
        },
        QUAL_AST => {
            // asterisk copy-index (DB id 50): broadcast across copies via
            // the arrayed-paragraph replay; falls back to copy 1 outside
            // one (stock 5711, same fail-loudly-nothing convention).
            if it.arrayed_index >= 0 { it.arrayed_index + 1 } else { 1 }
        }
        _ => {
            it.fail(ins, "TSUB: only a literal, plain-SYT, or asterisk copy index is implemented".into());
            it.pc = pc0 + 1;
            return false;
        }
    };
    // HAL/S copy numbers are 1-based, the interpreter's copy_index is
    // 0-based (interp.c 5719-5723).
    it.vac.insert(ins.index, VacSlot::CopyRef { base: o[0].data, copy: copy_number - 1 });
    true
}

/// OP_TASN (interp.c 5993-6137): whole-structure assign `DST = SRC;`.
/// Both operands XPT-or-VAC slots holding EXTN struct refs (the VAC case
/// is the FCAL-result-returning-a-STRUCTURE shape, 6009-6024 comment).
/// Copies every tracked shadow field of the source (matching base/copy/
/// mid_path) to the receiver; Rust's owned SytEntry makes the stock
/// 6077-6133 manual deep-copy/double-free dance a plain clone — the
/// elements/bit_els/char_els aliasing hazard it guards cannot exist here.
pub(super) fn op_tasn(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 2 {
        it.fail(ins, "TASN: expected 2 operands".into());
        it.pc = pc0 + 1;
        return false;
    }
    for k in 0..2 {
        if o[k].qual != QUAL_XPT && o[k].qual != QUAL_VAC {
            it.fail(ins, "TASN: both operands must be XPT or VAC".into());
            it.pc = pc0 + 1;
            return false;
        }
        if o[k].data as usize >= HALMAT_VAC_MAX {
            it.fail(ins, "TASN: XPT stream position out of range".into());
            it.pc = pc0 + 1;
            return false;
        }
    }
    let mut sref: [(u16, Vec<u16>, i32); 2] = [(0, Vec::new(), 0), (0, Vec::new(), 0)];
    let mut bad = false;
    for k in 0..2 {
        match it.vac.get(&(o[k].data as usize)) {
            Some(VacSlot::SRef { base, mid, copy, .. }) => sref[k] = (*base, mid.clone(), *copy),
            _ => bad = true,
        }
    }
    if bad {
        it.fail(ins, "TASN: XPT operand does not reference an EXTN result".into());
        it.pc = pc0 + 1;
        return false;
    }
    let (src_base, src_mid, src_copy_ref) = (sref[0].0, sref[0].1.clone(), sref[0].2);
    let (dst_base, dst_mid, dst_copy_ref) = (sref[1].0, sref[1].1.clone(), sref[1].2);
    let ambient = current_copy_index(it);
    let src_copy = if src_copy_ref >= 0 { src_copy_ref } else { ambient };
    let dst_copy = if dst_copy_ref >= 0 { dst_copy_ref } else { ambient };
    // Snapshot the count first: find_or_create appends (a destination
    // field touched for the first time) while we iterate (stock 6045-48).
    let count = it.h3ops.struct_fields.len();
    for i in 0..count {
        let e = &it.h3ops.struct_fields[i];
        if e.base != src_base || e.copy != src_copy {
            continue;
        }
        if e.mid.len() != src_mid.len() || (!src_mid.is_empty() && e.mid != src_mid) {
            continue;
        }
        let field = e.field;
        let snapshot = e.e.clone();
        let di = find_or_create_field(it, dst_base, &dst_mid, field, dst_copy);
        it.h3ops.struct_fields[di].e = snapshot;
    }
    true
}

/// OP_TEQU/OP_TNEQ (interp.c 6139-6194): compare the UNION of both
/// structures' tracked fields (an untouched field on one side compares
/// against the other's implicit zero — the same vacuous-approximation
/// tradeoff TASN documents at 6141-6149), exact-value like SEQU/MEQU.
pub(super) fn op_tequality(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 2 {
        it.fail(ins, "TEQU/TNEQ: expected 2 operands".into());
        it.pc = pc0 + 1;
        return false;
    }
    if o[0].qual != QUAL_XPT || o[1].qual != QUAL_XPT {
        it.fail(ins, "TEQU/TNEQ: both operands must be XPT".into());
        it.pc = pc0 + 1;
        return false;
    }
    if o[0].data as usize >= HALMAT_VAC_MAX || o[1].data as usize >= HALMAT_VAC_MAX {
        it.fail(ins, "TEQU/TNEQ: XPT stream position out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    let mut sref: [(u16, i32); 2] = [(0, 0), (0, 0)];
    let mut bad = false;
    for k in 0..2 {
        match it.vac.get(&(o[k].data as usize)) {
            Some(VacSlot::SRef { base, copy, .. }) => sref[k] = (*base, *copy),
            _ => bad = true,
        }
    }
    if bad {
        it.fail(ins, "TEQU/TNEQ: XPT operand does not reference an EXTN result".into());
        it.pc = pc0 + 1;
        return false;
    }
    let (lhs_base, lhs_copy_ref) = sref[0];
    let (rhs_base, rhs_copy_ref) = sref[1];
    let ambient = current_copy_index(it);
    let lhs_copy = if lhs_copy_ref >= 0 { lhs_copy_ref } else { ambient };
    let rhs_copy = if rhs_copy_ref >= 0 { rhs_copy_ref } else { ambient };
    let mut all_equal = true;
    // count snapshotted: the find_or_create calls below can append
    // (stock 6170, same reasoning as TASN).
    let count = it.h3ops.struct_fields.len();
    for i in 0..count {
        if !all_equal {
            break;
        }
        let (base, copy, field) = {
            let e = &it.h3ops.struct_fields[i];
            (e.base, e.copy, e.field)
        };
        if base != lhs_base && base != rhs_base {
            continue;
        }
        let want = if base == lhs_base { lhs_copy } else { rhs_copy };
        if copy != want {
            continue;
        }
        let li = find_or_create_field(it, lhs_base, &[], field, lhs_copy);
        let ri = find_or_create_field(it, rhs_base, &[], field, rhs_copy);
        let lv = Interp::read_syt(&it.h3ops.struct_fields[li].e);
        let rv = Interp::read_syt(&it.h3ops.struct_fields[ri].e);
        all_equal = match (&lv, &rv) {
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Str(_), _) | (_, Value::Str(_)) => false,
            _ => {
                let diff = Scalar::sub(to_scalar(&rv), to_scalar(&lv));
                diff.msw == 0 && diff.lsw == 0
            }
        };
    }
    let result = if ins.opcode == OP_TEQU { all_equal } else { !all_equal };
    if ins.index >= HALMAT_VAC_MAX {
        it.fail(ins, "VAC index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    it.set_vac_bool(ins.index, result);
    true
}
