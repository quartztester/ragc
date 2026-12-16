//! Structure copy/assign/compare family TSUB, TASN, TEQU/TNEQ: stock
//! interp.c 5654-5726 (TSUB single-copy-select), 5993-6137 (TASN
//! shadow-slot whole-structure copy), 6139-6194 (TEQU/TNEQ union field
//! compare), 554-597 (current_copy_index + find_or_create_struct_field*).
//! The StructRef slots these read are produced by the folded-in EXTN
//! (src/h3ops2); the shadow slots are the shared Interp::struct_fields.

use super::*;

/// current_copy_index (interp.c 554-556).
pub(crate) fn current_copy_index(it: &Interp) -> i32 {
    if it.arrayed_index >= 0 { it.arrayed_index } else { 0 }
}

/// find_or_create_struct_field (interp.c 559-597) on the shared
/// Interp::struct_fields store (single stock state->struct_fields since
/// the ops1/ops2 fold; key (base, field, copy, mid) per stock
/// find_or_create_struct_field_path — mid is empty here because the
/// T-family reaches fields only through the direct (mid-less) EXTN(2)
/// form; mid-path slots are keyed with their hops by EXTN/XPT itself).
fn field_slot(it: &mut Interp, base: usize, field: usize, copy: i32) {
    it.struct_fields
        .entry(crate::interp::field_key(base, field, copy))
        .or_default();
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
/// Copies every tracked shadow field of the source (matching base/copy)
/// to the receiver; Rust's owned SytEntry makes the stock 6077-6133
/// manual deep-copy/double-free dance a plain clone — the elements/
/// bit_els/char_els aliasing hazard it guards cannot exist here.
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
    let mut sref: [(usize, i32); 2] = [(0, 0), (0, 0)];
    let mut bad = false;
    for k in 0..2 {
        match it.vac.get(&(o[k].data as usize)) {
            Some(VacSlot::StructRef { base, copy, .. }) => sref[k] = (*base, *copy),
            _ => bad = true,
        }
    }
    if bad {
        it.fail(ins, "TASN: XPT operand does not reference an EXTN result".into());
        it.pc = pc0 + 1;
        return false;
    }
    let (src_base, src_copy_ref) = sref[0];
    let (dst_base, dst_copy_ref) = sref[1];
    let ambient = current_copy_index(it);
    let src_copy = if src_copy_ref >= 0 { src_copy_ref } else { ambient };
    let dst_copy = if dst_copy_ref >= 0 { dst_copy_ref } else { ambient };
    // Snapshot the matched src fields first: inserting new dest slots
    // while we iterate would invalidate a live scan (stock 6045-48).
    let src_fields: Vec<(usize, SytEntry, Vec<Scalar>, i32)> = it
        .struct_fields
        .iter()
        .filter(|((b, _, c, _), _)| *b == src_base && *c == src_copy)
        .map(|((_, f, _, _), v)| (*f, v.entry.clone(), v.elements.clone(), v.cols))
        .collect();
    for (field, entry, elements, cols) in src_fields {
        field_slot(it, dst_base, field, dst_copy);
        let d = it
            .struct_fields
            .get_mut(&crate::interp::field_key(dst_base, field, dst_copy))
            .unwrap();
        d.entry = entry;
        d.elements = elements;
        d.cols = cols;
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
    let mut sref: [(usize, i32); 2] = [(0, 0), (0, 0)];
    let mut bad = false;
    for k in 0..2 {
        match it.vac.get(&(o[k].data as usize)) {
            Some(VacSlot::StructRef { base, copy, .. }) => sref[k] = (*base, *copy),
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
    // keys snapshotted: the field_slot calls below can insert (stock 6170,
    // same reasoning as TASN); the AND over the field union is
    // order-independent, so map order cannot change the verdict.
    let keys: Vec<(usize, usize, i32)> = it
        .struct_fields
        .keys()
        .filter(|(_, _, _, mid)| mid.is_empty()) // T-family compares direct terminals only
        .map(|(b, f, c, _)| (*b, *f, *c))
        .collect();
    for (base, field, copy) in keys {
        if !all_equal {
            break;
        }
        if base != lhs_base && base != rhs_base {
            continue;
        }
        let want = if base == lhs_base { lhs_copy } else { rhs_copy };
        if copy != want {
            continue;
        }
        field_slot(it, lhs_base, field, lhs_copy);
        field_slot(it, rhs_base, field, rhs_copy);
        let lv = Interp::read_syt(&it.struct_fields[&(lhs_base, field, lhs_copy, Vec::new())].entry);
        let rv = Interp::read_syt(&it.struct_fields[&(rhs_base, field, rhs_copy, Vec::new())].entry);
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
