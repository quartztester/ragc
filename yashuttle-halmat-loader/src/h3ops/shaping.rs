//! List-form shaping functions VSHP/SSHP/ISHP/MSHP + their SFAR argument
//! plumbing: stock interp.c 9961-9996 (OP_SFAR), 10002-10042
//! (VSHP/SSHP/ISHP), 10044-10103 (MSHP), 2218-2234
//! (unravel_shaping_argument), 2269-2309 (store_container_result — Rust
//! Interp::store_container_result, already ported). The bracket's own
//! SFST/SFND arms belong to sw-155-ops2.

use super::*;

/// OP_SFAR (interp.c 9961-9996): one raw (unresolved) argument per
/// shaping-function call; a QUAL_VAC operand captured mid-replay is
/// additionally snapshot-resolved (the LFNC per-element-expression
/// shape's `has_resolved` side — carried in ShapeItem.resolved).
pub(super) fn op_sfar(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    if !it.h3ops.shape_active {
        it.fail(ins, "SFAR outside of an SFST...SFND block".into());
        it.pc = pc0 + 1;
        return false;
    }
    if ins.operand_count != 1 {
        it.fail(ins, "SFAR: expected 1 operand".into());
        it.pc = pc0 + 1;
        return false;
    }
    if it.h3ops.shape_items.len() >= HALMAT_MAX_OPERANDS {
        it.fail(ins, "shaping-function argument list too long".into());
        it.pc = pc0 + 1;
        return false;
    }
    let op = ins.operands[0];
    let mut resolved = None;
    if op.qual == QUAL_VAC && it.arrayed_index >= 0 {
        if let Ok(rv) = it.resolve_operand(&op, ins) {
            resolved = Some(to_scalar(&rv));
        }
    }
    it.h3ops.shape_items.push(ShapeItem { op, resolved });
    true
}

/// unravel_shaping_argument (interp.c 2218-2234): a whole
/// VECTOR/MATRIX/ARRAY argument contributes its own elements in natural
/// order, anything else exactly one scalar. None = failed (fail already
/// called); stock's 0-count sentinel maps to Err here.
fn unravel(it: &mut Interp, op: &HalmatOperand, out: &mut Vec<Scalar>, ins: &HalmatInstr) -> bool {
    let whole_syt = op.qual == QUAL_SYT && it.is_array_shaped(op.data as usize);
    let whole_vac = op.qual == QUAL_VAC
        && matches!(
            it.vac.get(&(op.data as usize)),
            Some(VacSlot::Cont { .. }) | Some(VacSlot::CRef { .. })
        );
    if whole_syt || whole_vac {
        let (els, _rows, _cols, _isint) = match it.resolve_container(op, ins) {
            Ok(v) => v,
            Err(()) => return false,
        };
        if out.len() + els.len() > HALMAT_CONTAINER_CAPACITY {
            it.fail(ins, "shaping function: result too large".into());
            return false;
        }
        out.extend(els);
        return true;
    }
    let item = match it.resolve_operand(op, ins) {
        Ok(v) => v,
        Err(()) => return false,
    };
    if out.len() + 1 > HALMAT_CONTAINER_CAPACITY {
        it.fail(ins, "shaping function: result too large".into());
        return false;
    }
    out.push(to_scalar(&item));
    true
}

/// OP_VSHP/OP_SSHP/OP_ISHP (interp.c 10002-10042): own operand = the
/// resulting flat length (IMD); every pending SFAR argument unravels into
/// one flat sequence whose length must match. Result is a flat container
/// (rows=0, cols=length) for a following VASN/masquerade assign.
pub(super) fn op_flat_shaping(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    if ins.operand_count != 1 {
        it.fail(ins, "VSHP/SSHP/ISHP: expected 1 operand".into());
        it.pc = pc0 + 1;
        return false;
    }
    let a = match it.resolve_operand(&ins.operands[0], ins) {
        Ok(v) => v,
        Err(()) => {
            it.pc = pc0 + 1;
            return false;
        }
    };
    let length = to_int(&a);
    if length < 0 || length as usize > HALMAT_CONTAINER_CAPACITY {
        it.fail(ins, "VSHP/SSHP/ISHP: result too large".into());
        it.pc = pc0 + 1;
        return false;
    }
    let items = it.h3ops.shape_items.clone();
    let mut result: Vec<Scalar> = Vec::new();
    for item in &items {
        if !unravel(it, &item.op, &mut result, ins) {
            it.pc = pc0 + 1;
            return false;
        }
    }
    if result.len() != length as usize {
        it.fail(
            ins,
            format!(
                "VSHP/SSHP/ISHP: declared length {} doesn't match {} unraveled elements",
                length,
                result.len()
            ),
        );
        it.pc = pc0 + 1;
        return false;
    }
    it.store_container_result(ins.index, result, 0, length);
    true
}

/// OP_MSHP (interp.c 10044-10103): own operand is the byte-packed
/// dimension descriptor (high byte = rows, low byte = cols; 0x0303 = the
/// "assumed 3 by 3" default, only-confirmed data point — 10064-10077
/// comment), the SFAR sequence reravels into a genuine row-major 2-D.
pub(super) fn op_mshp(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    if ins.operand_count != 1 {
        it.fail(ins, "MSHP: expected 1 operand".into());
        it.pc = pc0 + 1;
        return false;
    }
    let a = match it.resolve_operand(&ins.operands[0], ins) {
        Ok(v) => v,
        Err(()) => {
            it.pc = pc0 + 1;
            return false;
        }
    };
    let descriptor = to_int(&a) as u32;
    let rows = ((descriptor >> 8) & 0xFF) as usize;
    let cols = (descriptor & 0xFF) as usize;
    if rows == 0 || cols == 0 || rows * cols > HALMAT_CONTAINER_CAPACITY {
        it.fail(
            ins,
            format!("MSHP: unrecognized dimension descriptor {descriptor} (decoded {rows}x{cols})"),
        );
        it.pc = pc0 + 1;
        return false;
    }
    let items = it.h3ops.shape_items.clone();
    let mut result: Vec<Scalar> = Vec::new();
    for item in &items {
        if !unravel(it, &item.op, &mut result, ins) {
            it.pc = pc0 + 1;
            return false;
        }
    }
    if result.len() != rows * cols {
        it.fail(
            ins,
            format!(
                "MSHP: {}x{} result needs {} elements, got {}",
                rows,
                cols,
                rows * cols,
                result.len()
            ),
        );
        it.pc = pc0 + 1;
        return false;
    }
    it.store_container_result(ins.index, result, rows as i32, cols as i32);
    true
}
