//! SUBBIT pseudo-conversion family BTOQ/CTOQ/STOQ/ITOQ (class-1/ITOQ.md
//! XBTOQ): stock interp.c 9727-9806 (reference/assignment-context arm)
//! and 1375-1464 (write_destination's is_subbit_ref receiver case).

use super::*;

/// strtoul(s, NULL, 10): optional whitespace, optional sign, decimal
/// digits; 0 when none; saturates at u32::MAX. shortcut: stock wraps at
/// ULONG_MAX, no corpus literal comes near 2^32 — revisit only if a real
/// deck ever does.
pub(super) fn strtoul_dec(s: &[u8]) -> u32 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || s[i] == b'\t') {
        i += 1;
    }
    let neg = i < s.len() && s[i] == b'-';
    if neg || (i < s.len() && s[i] == b'+') {
        i += 1;
    }
    let mut acc: u32 = 0;
    let mut any = false;
    while i < s.len() && s[i].is_ascii_digit() {
        any = true;
        acc = acc.saturating_mul(10).saturating_add((s[i] - b'0') as u32);
        i += 1;
    }
    let _ = any;
    if neg {
        acc.wrapping_neg()
    } else {
        acc
    }
}

/// OP_BTOQ/OP_CTOQ/OP_STOQ/OP_ITOQ (interp.c 9727-9806). TAG=1 marks the
/// VAC slot as a SUBBIT assignment receiver for a following BASN; TAG=0
/// reads the operand's RAW bit pattern into the VAC (no numeric coercion
/// — the 9765-9792 comment is the fidelity rule: SCALAR reads msw, never
/// rv_to_integer, and DOUBLE SCALAR fails loudly).
pub(super) fn op_qcvt(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if ins.tag == 1 {
        if cnt != 1 || o[0].qual != QUAL_SYT {
            it.fail(ins, "SUBBIT assignment: expected a plain SYT operand".into());
            it.pc = pc0 + 1;
            return false;
        }
        if ins.index >= HALMAT_VAC_MAX {
            it.fail(ins, "VAC index out of range".into());
            it.pc = pc0 + 1;
            return false;
        }
        it.vac.insert(ins.index, VacSlot::SubRef(o[0].data as usize));
        return true;
    }
    if ins.tag != 0 {
        it.fail(
            ins,
            format!("SUBBIT: unrecognized TAG {} (expected 0=reference or 1=assignment)", ins.tag),
        );
        it.pc = pc0 + 1;
        return false;
    }
    if cnt != 1 {
        it.fail(ins, "BTOQ/CTOQ/STOQ/ITOQ: expected 1 operand".into());
        it.pc = pc0 + 1;
        return false;
    }
    let a = match it.resolve_operand(&o[0], ins) {
        Ok(v) => v,
        Err(()) => {
            it.pc = pc0 + 1;
            return false;
        }
    };
    if ins.index >= HALMAT_VAC_MAX {
        it.fail(ins, "VAC index out of range".into());
        it.pc = pc0 + 1;
        return false;
    }
    let bits: u32 = match &a {
        Value::Bits(b) => *b,
        Value::Int(i) => *i as u32,
        Value::Str(s) => strtoul_dec(s),
        Value::Sc(s) => {
            if s.double_precision {
                it.fail(ins, "SUBBIT: DOUBLE-precision SCALAR argument needs a 64-bit bit-pattern window, wider than this interpreter's BIT value representation supports".into());
                it.pc = pc0 + 1;
                return false;
            }
            s.msw
        }
    };
    it.vac.insert(ins.index, VacSlot::Bi(bits, 32));
    true
}

/// write_destination's QUAL_VAC is_subbit_ref case (interp.c 1381-1463):
/// BASN routes the raw BIT pattern into the marked target's own storage,
/// bypassing ordinary type coercion; UNKNOWN runtime type consults the
/// symtab hal_class (1=BIT, 5=SCALAR, 6=INTEGER). pc is left to the
/// BASN arm (which advances it on false, like every other
/// write_destination caller).
pub(crate) fn write_subbit_target(
    it: &mut Interp,
    target: usize,
    val: &Value,
    ins: &HalmatInstr,
) -> bool {
    if target >= HALMAT_SYT_MAX {
        it.fail(ins, "SUBBIT assignment: target SYT out of range".into());
        return false;
    }
    let bits = match val {
        Value::Bits(b) => *b,
        _ => {
            // stock: BASN checks RV_BITS before ever calling here.
            it.fail(ins, "SUBBIT assignment source is not BIT".into());
            return false;
        }
    };
    let mut kind = it.syt[target].kind;
    let mut dbl = kind == SytKind::Sc && it.syt[target].scalar.double_precision;
    if kind == SytKind::Unknown {
        if let Some(dsym) = it.sym_of(target) {
            match dsym.hal_class {
                6 => kind = SytKind::Int,
                1 => kind = SytKind::Bit,
                5 => {
                    kind = SytKind::Sc;
                    dbl = dsym.flags & HALMAT_SYM_FLAG_DOUBLE != 0;
                }
                _ => {}
            }
        }
    }
    match kind {
        SytKind::Int => {
            it.syt[target].kind = SytKind::Int;
            it.syt[target].value = bits as i32;
            true
        }
        SytKind::Bit => {
            it.syt[target].kind = SytKind::Bit;
            it.syt[target].bit_value = bits;
            true
        }
        SytKind::Sc => {
            if dbl {
                it.fail(ins, "SUBBIT assignment: DOUBLE-precision SCALAR target needs a 64-bit bit-pattern window, wider than this interpreter's BIT value representation supports".into());
                return false;
            }
            it.syt[target].kind = SytKind::Sc;
            it.syt[target].scalar = Scalar::from_ibm_words(bits, 0, false);
            true
        }
        _ => {
            it.fail(ins, "SUBBIT assignment: target type has no confirmed raw-bit-pattern mapping (only INTEGER/BIT/SINGLE-precision SCALAR are implemented)".into());
            false
        }
    }
}
