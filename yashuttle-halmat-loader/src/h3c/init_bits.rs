//! Class-8 initialize/bit-substring arms (interp.c 5727-5811, 8421-8799):
//! STRI/SLRI/ELRI/ETRI markers, BINT, MINT/VINT, NINT, TINT, the
//! xint_offset_run coalesced-literal run and tint_locate_slot.
//! H3c-owned outright (H3-PLAN SS3). H3c tier, batch sw-151.
use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_IMD, QUAL_LIT, QUAL_OFF, QUAL_SYT};

/// resolve_container rerouted (merge-queue-10, H3-PLAN SS3) onto the
/// shared H3a/H3b container engine — the Sched3c side store is deleted.
/// Returns the element Scalar list + count for a container operand.
pub(super) fn resolve_container_h3c(it: &mut Interp, _sc: &mut Sched3c, op: &HalmatOperand) -> Result<(Vec<Scalar>, usize), ()> {
    if op.qual == QUAL_SYT && op.data as usize >= HALMAT_SYT_MAX {
        fail_here(it, "MEQU/MNEQ/VEQU/VNEQ: SYT index out of range".into());
        return Err(());
    }
    if op.qual != QUAL_SYT && op.qual != QUAL_VAC {
        let ins = dummy_ins(0);
        match it.resolve_operand(op, &ins) {
            Ok(v) => Ok((vec![to_scalar(&v)], 1)),
            Err(()) => Err(()),
        }
    } else {
        let ins = dummy_ins(0);
        let (els, _rows, _cols, _is_int) = it.resolve_container(op, &ins)?;
        let n = els.len();
        Ok((els, n))
    }
}

pub(super) fn op_mint_vint(it: &mut Interp, _sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 2 {
        it.fail(ins, "MINT/VINT: expected 2 operands".into());
        return;
    }
    let a = match rv_resolve(it, ins, 1) {
        Some(v) => v,
        None => return,
    };
    if ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "MINT/VINT: OFFSET-addressed form not yet implemented".into());
        return;
    }
    let dest = ins.operands[0].data as usize;
    if dest >= HALMAT_SYT_MAX {
        it.fail(ins, "MINT/VINT: SYT index out of range".into());
        return;
    }
    // H3b-reroute: shared ensure_container materializes the syt element
    // store; the Sched3c side store is gone, so WRIT/BFNC read the fill.
    it.ensure_container(dest);
    let fill = to_scalar(&a);
    let e = &mut it.syt[dest];
    for x in e.els.iter_mut() {
        *x = fill;
    }
}

pub(super) fn op_nint(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 2 {
        it.fail(ins, "NINT: expected 2 operands".into());
        return;
    }
    if ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "NINT: OFFSET-addressed form not yet implemented".into());
        return;
    }
    // NASN-style raw-index handling: SYT target or NULL (IMD).
    let target = if ins.operands[1].qual == QUAL_SYT { ins.operands[1].data } else { 0xFFFF };
    sc.name_targets.insert(ins.operands[0].data as usize, target);
}

/// tint_locate_slot (interp.c 655): walk the template's terminal chain;
/// VECTOR terminals occupy `cols` consecutive slots.
fn tint_locate_slot(it: &Interp, template_syt: usize, slot: i32) -> Option<(u16, i32, i32)> {
    let tsym = it.sym_of(template_syt)?;
    let mut field_syt = tsym.struct_first_field;
    let mut cursor = 0i32;
    while field_syt >= 0 {
        let fsym = it.sym_of(field_syt as usize)?;
        let width = if fsym.hal_class == 4 && fsym.cols > 0 { fsym.cols } else { 1 };
        if slot < cursor + width {
            return Some((field_syt as u16, slot - cursor, width));
        }
        cursor += width;
        field_syt = fsym.struct_next_field;
    }
    None
}

pub(super) fn op_tint(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 2 {
        it.fail(ins, "TINT: expected 2 operands".into());
        return;
    }
    if ins.operands[0].qual != QUAL_OFF {
        it.fail(ins, "TINT: expected an OFFSET first operand".into());
        return;
    }
    if sc.stri_target_syt < 0 || sc.stri_target_template_syt < 0 {
        it.fail(ins, "TINT used without a preceding whole-structure STRI".into());
        return;
    }
    let base_syt = sc.stri_target_syt as usize;
    let template_syt = sc.stri_target_template_syt as usize;
    // Copy index: arrayed-paragraph replay (H3a TODO) is not running, so
    // the current copy is always 0.
    let copy_idx = 0i32;
    if ins.operands[1].qual == QUAL_IMD {
        // NULL initializer for a single NAME-typed terminal: always a
        // standalone one-terminal TINT.
        let field_syt32 = template_syt + 1 + ins.operands[0].data as usize;
        if field_syt32 >= HALMAT_SYT_MAX {
            it.fail(ins, "TINT: computed field SYT out of range".into());
            return;
        }
        let f = sc.struct_fields.entry((base_syt, field_syt32, copy_idx)).or_default();
        f.entry.kind = SytKind::Unknown; // SYT_TYPE_NAME has no H3a kind; NAME-consumers are H3b
        sc.name_targets.insert(field_syt32, 0xFFFF);
        return;
    }
    if ins.operands[1].qual != QUAL_LIT {
        it.fail(ins, "TINT: expected a LIT second operand".into());
        return;
    }
    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize } else { 1 };
    let struct_copies = it.sym_of(base_syt).map(|s| s.struct_copies).unwrap_or(0);
    let spans_copies = struct_copies > 1;
    for k in 0..run_count {
        let mut lit_op = HalmatOperand::default();
        lit_op.qual = QUAL_LIT;
        lit_op.data = (ins.operands[1].data as usize + k) as u16;
        let mut rv = match it.resolve_operand(&lit_op, ins) {
            Ok(v) => v,
            Err(()) => return,
        };
        if spans_copies {
            let field_syt32 = template_syt + 1 + ins.operands[0].data as usize;
            if field_syt32 >= HALMAT_SYT_MAX {
                it.fail(ins, "TINT: computed field SYT out of range".into());
                return;
            }
            let this_copy = copy_idx + k as i32;
            if let Some(fsym) = it.sym_of(field_syt32) {
                if fsym.hal_class == 6 && matches!(rv, Value::Sc(_)) {
                    rv = Value::Int(to_int(&rv));
                }
            }
            write_field(it, sc, base_syt, field_syt32, this_copy, &rv);
            continue;
        }
        let (field_syt, elem_idx, width) = match tint_locate_slot(it, template_syt, ins.operands[0].data as i32 + k as i32) {
            Some(t) => t,
            None => {
                it.fail(ins, "TINT: OFFSET slot does not map to a structure terminal".into());
                return;
            }
        };
        if width > 1 {
            // VECTOR terminal: its shadow slot owns `width` components.
            let f = sc.struct_fields.entry((base_syt, field_syt as usize, copy_idx)).or_default();
            if f.elements.is_empty() {
                f.elements = vec![Scalar::zero(false); width as usize];
                f.cols = width;
            }
            f.elements[elem_idx as usize] = to_scalar(&rv);
            continue;
        }
        if let Some(fsym) = it.sym_of(field_syt as usize) {
            if fsym.hal_class == 6 && matches!(rv, Value::Sc(_)) {
                rv = Value::Int(to_int(&rv));
            }
        }
        write_field(it, sc, base_syt, field_syt as usize, copy_idx, &rv);
    }
}

/// write_syt_entry into a TINT shadow slot (stock writes the shadow
/// halmat_syt_entry_t; the destination SYT is not the storage).
fn write_field(it: &mut Interp, sc: &mut Sched3c, base: usize, field_syt: usize, copy: i32, val: &Value) {
    let f = sc.struct_fields.entry((base, field_syt, copy)).or_default();
    let mut e = f.entry.clone();
    if !it.write_syt_entry(field_syt, &mut e, val) {
        fail_here(it, "cannot assign value of the wrong kind to this destination".into());
    }
    f.entry = e;
}
