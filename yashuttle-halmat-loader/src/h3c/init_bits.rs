//! Class-8 initialize/bit-substring arms (interp.c 5727-5811, 8421-8799):
//! STRI/SLRI/ELRI/ETRI markers, BINT, MINT/VINT, NINT, TINT, the
//! xint_offset_run coalesced-literal run and tint_locate_slot.
//! H3c-owned outright (H3-PLAN SS3). H3c tier, batch sw-151.
use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_IMD, QUAL_LIT, QUAL_OFF, QUAL_SYT, QUAL_XPT};
use crate::symtab::HALMAT_SYM_FLAG_DOUBLE;

/// resolve_container (H3b pending, INTEGRATION 7): returns the element
/// Scalar list + count for a SYT container (H3c side store) or a plain
/// numeric operand (count 1).
pub(super) fn resolve_container_h3c(it: &mut Interp, sc: &mut Sched3c, op: &HalmatOperand) -> Result<(Vec<Scalar>, usize), ()> {
    if op.qual == QUAL_SYT {
        let syt = op.data as usize;
        if syt >= HALMAT_SYT_MAX {
            fail_here(it, "MEQU/MNEQ/VEQU/VNEQ: SYT index out of range".into());
            return Err(());
        }
        if it.is_array_shaped(syt) {
            ensure_container_h3c(it, sc, syt)?;
            let scalars = it.container_scalars(syt);
            let n = scalars.len();
            Ok((scalars, n))
        } else {
            let v = Interp::read_syt(&it.syt[syt]);
            Ok((vec![to_scalar(&v)], 1))
        }
    } else {
        let ins = dummy_ins(0);
        match it.resolve_operand(op, &ins) {
            Ok(v) => Ok((vec![to_scalar(&v)], 1)),
            Err(()) => Err(()),
        }
    }
}

/// xint_offset_run (interp.c 1629): coalesced literal-run INITIAL into
/// consecutive QUAL_OFF target elements of the STRI-named array.
pub fn xint_offset_run(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    let mut want_double = false;
    if sc.stri_target_syt >= 0 && (sc.stri_target_syt as usize) < HALMAT_SYT_MAX {
        if let Some(dsym) = it.sym_of(sc.stri_target_syt as usize) {
            if dsym.flags & HALMAT_SYM_FLAG_DOUBLE != 0 {
                want_double = true;
            }
        }
    }
    let target = sc.stri_target_syt as usize;
    if target >= HALMAT_SYT_MAX {
        it.fail(ins, "xint OFFSET run without an in-range STRI target".into());
        return;
    }
    if let Err(()) = ensure_container_h3c(it, sc, target) {
        return;
    }
    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize } else { 1 };
    for k in 0..run_count {
        let mut lit_op = ins.operands[1];
        lit_op.data = (lit_op.data as usize + k) as u16;
        let mut rv = match it.resolve_operand(&lit_op, ins) {
            Ok(v) => v,
            Err(()) => return,
        };
        // id 68 literal widening: re-derive the full msw/lsw from the
        // litfile when a single-precision literal lands in a DOUBLE array.
        if want_double && matches!(rv, Value::Sc(_)) && !to_scalar(&rv).double_precision {
            if let Some(lits) = it.lits {
                if let Some(lit) = lits.entries.get(lit_op.data as usize) {
                    rv = Value::Sc(Scalar::from_ibm_words(lit.msw, lit.lsw, true));
                }
            }
        }
        let elem = (ins.operands[0].data as usize + k) as usize;
        it.init_container_elem(target, elem, &rv);
    }
}

/// ensure_container sizing: merged tree — the real Interp SYT store is
/// the single container store; this only validates the symbol exists.
fn ensure_container_h3c(it: &mut Interp, _sc: &mut Sched3c, syt: usize) -> Result<(), ()> {
    if syt >= HALMAT_SYT_MAX || it.sym_of(syt).is_none() {
        fail_here(it, format!("container SYT {syt} has no symbol-table entry"));
        return Err(());
    }
    it.ensure_container(syt);
    Ok(())
}

pub(super) fn op_stri(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    sc.stri_target_template_syt = -1;
    if ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
        sc.stri_target_syt = ins.operands[0].data as i32;
    } else if ins.operand_count == 1 && ins.operands[0].qual == QUAL_XPT {
        // whole-structure INITIAL (stock 5727+): the XPT operand points at
        // an EXTN slot; base -> stri_target_syt, the TEMPLATE symbol (the
        // EXTN's bare field operand) -> stri_target_template_syt.
        match h3ops2::xpt_slot(it, &ins.operands[0]) {
            Some((base, field, _, _)) => {
                sc.stri_target_syt = base as i32;
                sc.stri_target_template_syt = field as i32;
            }
            None => it.fail(ins, "H3c: whole-STRUCTURE STRI (XPT form) not ported (structures: H3b)".into()),
        }
    }
}

pub(super) fn op_bint(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 2 {
        it.fail(ins, "BINT: expected 2 operands".into());
        return;
    }
    if ins.operands[0].qual == QUAL_OFF && ins.operands[1].qual == QUAL_LIT {
        xint_offset_run(it, sc, ins);
        return;
    }
    let a = match rv_resolve(it, ins, 1) {
        Some(v) => v,
        None => return,
    };
    if ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "BINT: unsupported destination qualifier".into());
        return;
    }
    if !matches!(a, Value::Bits(_)) {
        it.fail(ins, "BINT: initializer is not BIT".into());
        return;
    }
    if !it.write_destination(&ins.operands[0], &a, ins) {
        return;
    }
}

pub(super) fn op_mint_vint(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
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
    if let Err(()) = ensure_container_h3c(it, sc, dest) {
        return;
    }
    let fill = to_scalar(&a);
    let n = it.container_scalars(dest).len();
    for i in 0..n {
        it.init_container_elem(dest, i, &Value::Sc(fill));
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
        let f = it.struct_fields.entry(crate::interp::field_key(base_syt, field_syt32, copy_idx)).or_default();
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
            write_field(it, base_syt, field_syt32, this_copy, &rv);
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
            let f = it.struct_fields.entry(crate::interp::field_key(base_syt, field_syt as usize, copy_idx)).or_default();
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
        write_field(it, base_syt, field_syt as usize, copy_idx, &rv);
    }
}

/// write_syt_entry into a TINT shadow slot (stock writes the shadow
/// halmat_syt_entry_t; the destination SYT is not the storage).
fn write_field(it: &mut Interp, base: usize, field_syt: usize, copy: i32, val: &Value) {
    let key = crate::interp::field_key(base, field_syt, copy);
    it.struct_fields.entry(key.clone()).or_default();
    let mut e = it.struct_fields[&key].entry.clone();
    if !it.write_syt_entry(field_syt, &mut e, val) {
        fail_here(it, "cannot assign value of the wrong kind to this destination".into());
    } else {
        it.struct_fields.get_mut(&key).unwrap().entry = e;
    }
}
