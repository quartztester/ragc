//! H3ops tier: the row-15 interp-tail conversion/comparison families of
//! the yaHALMAT2 interpreter (ragc #48 row 15, batch sw-155-ops1). Source:
//! stock interp.c 9727-9806 (SUBBIT Q-cvt BTOQ/CTOQ/STOQ/ITOQ) + 1381-1464
//! (its write_destination receiver), 9961-9996 (SFAR) + 10002-10103
//! (VSHP/SSHP/ISHP/MSHP) + 2218-2234 (unravel) + 2269-2309 (result store),
//! 5654-5726 (TSUB) + 5993-6194 (TASN/TEQU/TNEQ), 6196-6241 (NASN/NEQU/
//! NNEQ), 554-556 + 571-597 (current_copy_index + struct shadow slots).
//! std-only, no unsafe.
//!
//! Hangs as a CHILD module of `interp` (wired by the BEGIN/END H3OPS
//! WIRING block in interp.rs), entered from exec_h3b's fallback arm —
//! same seam as h3c. The sibling sw-155-ops2 branch owns EXTN/IDEF/ICLS/
//! FILE/BFNC/LFNC/SFST/SFND/ERON/ERSE; this module does NOT port those.
//! Cross-family dependencies (documented, deck-pinned via DEFERRED):
//!  - shaping decks also need SFST/SFND (sw-155-ops2) to bracket SFAR;
//!  - TASN/TEQU/TNEQ read EXTN-produced `VacSlot::SRef` slots (sw-155-ops2);
//!    TSUB produces `VacSlot::CopyRef` for EXTN to consume.
//!  - SFAR/EDCL were miscounted as "landed" by the recon regex (OP_ token
//!    present but undispatched); SFAR's own arm lands here because the
//!    whole SHP family is otherwise unrunnable and no sibling owns it.

use super::*;

pub mod names;
pub mod qcvt;
pub mod shaping;
pub mod structs;

// Combined class:opcode codes for ops not already const'd in interp.rs.
const OP_TSUB: u16 = 0x01B;
const OP_MSHP: u16 = 0x040;
const OP_VSHP: u16 = 0x041;
const OP_SSHP: u16 = 0x042;
const OP_ISHP: u16 = 0x043;
const OP_TEQU: u16 = 0x04E;
const OP_TNEQ: u16 = 0x04D;
const OP_TASN: u16 = 0x04F;
const OP_NNEQ: u16 = 0x055;
const OP_NEQU: u16 = 0x056;
const OP_NASN: u16 = 0x057;
const OP_BTOQ: u16 = 0x122;
const OP_CTOQ: u16 = 0x142;
const OP_STOQ: u16 = 0x1A2;
const OP_ITOQ: u16 = 0x1C2;

/// state.h 218: HALMAT_NAME_NULL.
pub const HALMAT_NAME_NULL: u16 = 0xFFFF;

/// state.h 174: HALMAT_VAC_MAX = HALMAT_RECORD_WORDS.
pub(crate) use crate::halmat::HALMAT_MAX_OPERANDS;
pub(crate) const HALMAT_VAC_MAX: usize = crate::halmat::HALMAT_RECORD_WORDS;

/// state.h 188: shaping-result capacity (stock `halmat_scalar_t
/// result[HALMAT_CONTAINER_CAPACITY]` stack buffers).
pub const HALMAT_CONTAINER_CAPACITY: usize = 64;

/// One SFAR argument, stored raw (stock shape_pending.items[idx] +
/// has_resolved/resolved — the has_resolved side is consumed only by the
/// sibling-owned LFNC per-element-expression shape; carried for it).
#[derive(Clone, Debug)]
pub(crate) struct ShapeItem {
    pub op: HalmatOperand,
    // kept for sibling-owned LFNC has_resolved consumption (sw-155-ops2)
    #[allow(dead_code)]
    resolved: Option<Scalar>,
}

/// halmat_struct_field_t (state.h): shadow storage for one
/// (base, mid_path, field, copy) struct-field reference — field symbols
/// are shared across template instances, so field_syt alone is not a
/// storage key (interp.c 558-568).
#[derive(Clone, Debug)]
pub(crate) struct StructFieldSlot {
    pub base: u16,
    pub field: u16,
    pub copy: i32,
    pub mid: Vec<u16>,
    e: SytEntry,
}

/// This tier's state (stock shape_pending + struct_fields[] statics).
#[derive(Clone, Debug, Default)]
pub(crate) struct H3OpsState {
    shape_active: bool,
    shape_items: Vec<ShapeItem>,
    struct_fields: Vec<StructFieldSlot>,
}

/// exec_h3b fallback hook: Some(result) when this tier owns the opcode,
/// None otherwise (the caller's verbatim "not ported" fail stays put —
/// SFST/SFND/EXTN et al. keep failing loudly until sw-155-ops2 lands).
pub fn exec_h3ops(it: &mut Interp, ins: &HalmatInstr) -> Option<bool> {
    let handled = match ins.opcode {
        OP_BTOQ | OP_CTOQ | OP_STOQ | OP_ITOQ => qcvt::op_qcvt(it, ins),
        OP_SFAR => shaping::op_sfar(it, ins),
        OP_VSHP | OP_SSHP | OP_ISHP => shaping::op_flat_shaping(it, ins),
        OP_MSHP => shaping::op_mshp(it, ins),
        OP_TSUB => structs::op_tsub(it, ins),
        OP_TASN => structs::op_tasn(it, ins),
        OP_TEQU | OP_TNEQ => structs::op_tequality(it, ins),
        OP_NASN => names::op_nasn(it, ins),
        OP_NEQU | OP_NNEQ => names::op_nequality(it, ins),
        _ => return None,
    };
    Some(handled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(n: usize) -> HalmatProgram {
        HalmatProgram {
            instrs: (0..n)
                .map(|i| HalmatInstr {
                    index: i,
                    tag: 0,
                    numop: 0,
                    opcode: OP_NOP,
                    copt: 0,
                    operand_count: 0,
                    operands: Default::default(),
                })
                .collect(),
        }
    }

    pub(super) fn ins(opcode: u16, tag: u8, ops: &[(u8, u16)]) -> HalmatInstr {
        let mut i = HalmatInstr {
            index: 0,
            tag,
            numop: ops.len() as u8,
            opcode,
            copt: 0,
            operand_count: ops.len() as u8,
            operands: Default::default(),
        };
        for (k, (qual, data)) in ops.iter().enumerate() {
            i.operands[k] = HalmatOperand { qual: *qual, tag1: 0, tag2: 0, data: *data };
        }
        i
    }

    pub(super) fn fresh() -> Interp<'static> {
        // Safety of 'static: Interp::new only borrows the program during
        // the call, but the struct keeps the reference; leak one per test.
        let p: &'static HalmatProgram = Box::leak(Box::new(prog(4)));
        Interp::new(p, None, None)
    }

    #[test]
    fn qcvt_tag0_raw_bits() {
        let mut it = fresh();
        let i = ins(OP_ITOQ, 0, &[(QUAL_IMD, 42)]);
        assert!(qcvt::op_qcvt(&mut it, &i));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Bi(42, 32))));
        // STR passthrough: strtoul decimal prefix ('HELLO' -> 0).
        let s = ins(OP_CTOQ, 0, &[(QUAL_VAC, 0)]); // Bits 42 is not Str; check direct helper instead
        assert!(qcvt::op_qcvt(&mut it, &s));
        assert_eq!(qcvt::strtoul_dec(b"HELLO"), 0);
        assert_eq!(qcvt::strtoul_dec(b"  -12abc"), 12u32.wrapping_neg());
        assert_eq!(qcvt::strtoul_dec(b"18446744073709551617"), u32::MAX); // saturating, shortcut: stock ULONG_MAX wrap unreached by corpus
    }

    #[test]
    fn qcvt_tag1_then_basn_write() {
        let mut it = fresh();
        // SUBBIT(I1) = BIN'F0F0'; receiver form marks the slot...
        let r = ins(OP_ITOQ, 1, &[(QUAL_SYT, 9)]);
        assert!(qcvt::op_qcvt(&mut it, &r));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::SubRef(9))));
        // ...write_destination routes BITS to the target raw (stock 1442-45).
        it.syt[9].kind = SytKind::Int; // symtab-less runtime inference path is deck-tested
        let ok = qcvt::write_subbit_target(&mut it, 9, &Value::Bits(0xF0F0), &r);
        assert!(ok);
        assert_eq!(it.syt[9].kind, SytKind::Int);
        assert_eq!(it.syt[9].value, 0xF0F0u32 as i32);
        // UNKNOWN type with no symtab fails loudly (stock 1462).
        assert!(!qcvt::write_subbit_target(&mut it, 12, &Value::Bits(1), &r));
        // DOUBLE SCALAR target fails loudly (stock 1452-1457).
        it.syt[10].kind = SytKind::Sc;
        it.syt[10].scalar = Scalar::zero(true);
        assert!(!qcvt::write_subbit_target(&mut it, 10, &Value::Bits(1), &r));
    }

    #[test]
    fn mshp_decodes_byte_packed_dims() {
        let mut it = fresh();
        it.h3ops.shape_active = true;
        for v in 1..=9u16 {
            it.vac.insert(10 + v as usize, VacSlot::Sc(Scalar::from_integer(v as i32, false)));
            let op = ins(OP_SFAR, 0, &[(QUAL_VAC, 10 + v)]);
            assert!(shaping::op_sfar(&mut it, &op));
        }
        let m = ins(OP_MSHP, 0, &[(QUAL_IMD, 0x0303)]);
        it.pc = 1;
        assert!(shaping::op_mshp(&mut it, &m));
        match it.vac.get(&0) {
            Some(VacSlot::Cont { els, rows, cols, .. }) => {
                assert_eq!(els.len(), 9);
                assert_eq!((*rows, *cols), (3, 3));
            }
            other => panic!("expected Cont, got {other:?}"),
        }
        // flat VSHP: declared length mismatch fails (stock 10036-38).
        it.h3ops.shape_active = true;
        it.h3ops.shape_items.clear();
        let op = ins(OP_SFAR, 0, &[(QUAL_IMD, 7)]);
        it.pc = 2;
        assert!(shaping::op_sfar(&mut it, &op));
        let v = ins(OP_VSHP, 0, &[(QUAL_IMD, 5)]);
        assert!(!shaping::op_flat_shaping(&mut it, &v));
    }

    #[test]
    fn tsub_forms() {
        let mut it = fresh();
        let a = ins(OP_TSUB, 0, &[(QUAL_SYT, 7), (QUAL_IMD, 2)]);
        assert!(structs::op_tsub(&mut it, &a));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::CopyRef { base: 7, copy: 1 })));
        // SYT copy index resolves like any INTEGER read.
        it.syt[8].kind = SytKind::Int;
        it.syt[8].value = 3;
        let b = ins(OP_TSUB, 0, &[(QUAL_SYT, 7), (QUAL_SYT, 8)]);
        assert!(structs::op_tsub(&mut it, &b));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::CopyRef { copy: 2, .. })));
        // asterisk outside replay falls back to copy 1 (stock 5711).
        let c = ins(OP_TSUB, 0, &[(QUAL_SYT, 7), (QUAL_AST, 0)]);
        assert!(structs::op_tsub(&mut it, &c));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::CopyRef { copy: 0, .. })));
        // range-select (3 operands) fails loudly (stock 5678).
        let d = ins(OP_TSUB, 0, &[(QUAL_SYT, 7), (QUAL_IMD, 2), (QUAL_IMD, 3)]);
        assert!(!structs::op_tsub(&mut it, &d));
    }

    #[test]
    fn tasn_deep_copies_src_fields() {
        let mut it = fresh();
        it.h3ops.struct_fields.push(StructFieldSlot {
            base: 10,
            field: 20,
            copy: 0,
            mid: vec![],
            e: SytEntry { kind: SytKind::Int, value: 7, ..Default::default() },
        });
        let mut srcvec = SytEntry::default();
        srcvec.els = vec![Scalar::from_integer(1, false), Scalar::from_integer(2, false)];
        srcvec.el_count = 2;
        it.h3ops.struct_fields.push(StructFieldSlot {
            base: 10,
            field: 21,
            copy: 0,
            mid: vec![],
            e: srcvec,
        });
        it.vac.insert(
            2,
            VacSlot::SRef { base: 10, field: 0, mid: vec![], copy: 0 },
        );
        it.vac.insert(
            3,
            VacSlot::SRef { base: 11, field: 0, mid: vec![], copy: 0 },
        );
        let t = ins(OP_TASN, 0, &[(QUAL_XPT, 2), (QUAL_XPT, 3)]);
        assert!(structs::op_tasn(&mut it, &t));
        let d1 = it.h3ops.struct_fields.iter().find(|f| f.base == 11 && f.field == 20).unwrap();
        assert_eq!(d1.e.value, 7);
        let d2 = it.h3ops.struct_fields.iter().find(|f| f.base == 11 && f.field == 21).unwrap();
        assert_eq!(d2.e.els.len(), 2); // deep copy, no aliasing possible in Rust
    }

    #[test]
    fn tequ_tneq_polarity_and_union() {
        let mut it = fresh();
        // base 10 {A=1}, base 11 {A=1} plus rhs-only field B: union comparison.
        it.h3ops.struct_fields.push(StructFieldSlot {
            base: 10, field: 20, copy: 0, mid: vec![],
            e: SytEntry { kind: SytKind::Int, value: 1, ..Default::default() },
        });
        it.h3ops.struct_fields.push(StructFieldSlot {
            base: 11, field: 20, copy: 0, mid: vec![],
            e: SytEntry { kind: SytKind::Int, value: 1, ..Default::default() },
        });
        it.h3ops.struct_fields.push(StructFieldSlot {
            base: 11, field: 22, copy: 0, mid: vec![],
            e: SytEntry { kind: SytKind::Int, value: 5, ..Default::default() },
        });
        it.vac.insert(2, VacSlot::SRef { base: 10, field: 0, mid: vec![], copy: 0 });
        it.vac.insert(3, VacSlot::SRef { base: 11, field: 0, mid: vec![], copy: 0 });
        let e = ins(OP_TEQU, 0, &[(QUAL_XPT, 2), (QUAL_XPT, 3)]);
        assert!(structs::op_tequality(&mut it, &e));
        // field 22 exists only on rhs: 5 vs implicit-zero -> unequal.
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(0))));
        let n = ins(OP_TNEQ, 0, &[(QUAL_XPT, 2), (QUAL_XPT, 3)]);
        assert!(structs::op_tequality(&mut it, &n));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(1))));
        // non-XPT operand fails (stock 6151: XPT only, unlike TASN's VAC case).
        let bad = ins(OP_TEQU, 0, &[(QUAL_VAC, 2), (QUAL_XPT, 3)]);
        assert!(!structs::op_tequality(&mut it, &bad));
    }

    #[test]
    fn nasn_nequ_nneq() {
        let mut it = fresh();
        let a = ins(OP_NASN, 0, &[(QUAL_SYT, 3), (QUAL_SYT, 4)]);
        assert!(names::op_nasn(&mut it, &a));
        assert_eq!(it.syt[4].name_target, 3);
        // NULL source (IMD) stores HALMAT_NAME_NULL (stock 6208).
        let null = ins(OP_NASN, 0, &[(QUAL_IMD, 0), (QUAL_SYT, 5)]);
        assert!(names::op_nasn(&mut it, &null));
        assert_eq!(it.syt[5].name_target, HALMAT_NAME_NULL);
        let eq = ins(OP_NEQU, 0, &[(QUAL_SYT, 4), (QUAL_SYT, 4)]);
        assert!(names::op_nequality(&mut it, &eq));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(1))));
        let ne = ins(OP_NNEQ, 0, &[(QUAL_SYT, 4), (QUAL_SYT, 5)]);
        assert!(names::op_nequality(&mut it, &ne));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(1))));
        let bad = ins(OP_NEQU, 0, &[(QUAL_VAC, 4), (QUAL_SYT, 5)]);
        assert!(!names::op_nequality(&mut it, &bad));
    }

    #[test]
    fn sfar_outside_bracket_fails() {
        let mut it = fresh();
        let op = ins(OP_SFAR, 0, &[(QUAL_IMD, 1)]);
        assert!(!shaping::op_sfar(&mut it, &op)); // stock 9970 "SFAR outside..."
        assert!(String::from_utf8_lossy(&it.stderr_bytes).contains("SFAR outside"));
    }

    #[test]
    fn dispatch_table_covers_every_arm() {
        // exec_h3ops must OWN every ported arm: routing an arm out of the
        // match kills this pin even when that arm's deck is DEFERRED
        // (shaping/tsub brackets need ops2's SFST/SFND/EXTN to replay).
        // Handlers may fail on these synthetic operands; Some(_) is the pin.
        let mut it = fresh();
        it.h3ops.shape_active = true;
        for op in [
            OP_BTOQ, OP_CTOQ, OP_STOQ, OP_ITOQ, OP_SFAR, OP_VSHP, OP_SSHP, OP_ISHP,
            OP_MSHP, OP_TSUB, OP_TASN, OP_TEQU, OP_TNEQ, OP_NASN, OP_NEQU, OP_NNEQ,
        ] {
            it.pc = 0;
            let i = ins(op, 0, &[(QUAL_SYT, 3), (QUAL_SYT, 4), (QUAL_IMD, 1)]);
            assert!(exec_h3ops(&mut it, &i).is_some(), "opcode {op:#05X} fell through h3ops dispatch");
        }
    }
}
