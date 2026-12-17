//! H3-lite tier (ragc #48 row 15, batch sw-155): the 15 remaining deck-gate
//! opcodes H3a left loud and H3b/H3c own elsewhere — DSUB/ADLP/IDLP/DLPE
//! (subscript refs), CASN/CCAT/ITOC (CHARACTER), SSDV/SSPR (scalar
//! multiply/divide), STRI/ETRI (repeated-initialize group), and the thin
//! procedure slice FDEF/PDEF/FCAL/PCAL/RTRN plus the CALL-bracket
//! XXST/XXAR/XXND/CLOS coordination.
//!
//! Deck-path scope (halmat2-fixtures/h5, H3-REMAINDER.md §4): scalar and
//! 2-D MATRIX/ARRAY single-element + row/column-slice (`A$(r,*)`)
//! subscripts, the explicit-literal-list SINT-OFF run, plain-scalar call
//! binding with ASSIGN writeback. Everything beyond that fails loudly,
//! matching H3a's convention: general ADLP arrayed-paragraph replay is NOT
//! modeled (the deck's only ADLP is an XXAR-led row capture); struct/array
//! call arguments, inline FUNCTION (IDEF), and cross-unit EXTERNAL calls
//! are not ported.
//!
//! All state lives in `Lite` (Interp::h3l); interp.rs carries only the
//! delimited `H3LITE WIRING` hook hunks. Merge seam: sw-151-h3b/h3c
//! implement these ops inline in interp.rs — when both lanes land, keep
//! h3b/h3c's dispatch and drop this module's wiring block (see
//! yashuttle-RECON/NOTES).

use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_AST, QUAL_CSZ, QUAL_SYT, QUAL_VAC};
use std::collections::HashMap;

const OP_DSUB: u16 = 0x019;
const OP_ADLP: u16 = 0x017;
const OP_IDLP: u16 = 0x01A;
const OP_DLPE: u16 = 0x018;
const OP_CASN: u16 = 0x201;
const OP_CCAT: u16 = 0x202;
const OP_ITOC: u16 = 0x2C1;
const OP_SSPR: u16 = 0x5AD;
const OP_SSDV: u16 = 0x5AE;
const OP_FCAL: u16 = 0x01E;
const OP_PCAL: u16 = 0x01D;
const OP_FDEF: u16 = 0x02C;
const OP_PDEF: u16 = 0x02D;
const OP_RTRN: u16 = 0x032;
const OP_STRI: u16 = 0x801;
const OP_ETRI: u16 = 0x804;
const OP_CLOS: u16 = 0x030;

/// DSUB result: a scalar element ref (stock vac is_ref/ref_syt/ref_offset)
/// or a contiguous element run (stock container capture for '*' slices).
#[derive(Clone, Copy, Debug)]
pub(crate) enum DsubRef {
    El(usize, usize),
    Row { syt: usize, base: usize, count: usize },
}

/// One captured CALL-bracket argument: value (resolved eagerly at XXAR
/// time — deck has no aliased-argument hazards), ASSIGN flag, receiver.
#[derive(Clone, Debug)]
struct CallArg {
    val: Value,
    is_assign: bool,
    dest: HalmatOperand,
    /// Whole-STRUCTURE call argument (stock XXAR is_structure item,
    /// interp.c 11549-11600): bare EXTN struct-ref (field = template
    /// symbol, hal_class 0x3E). copy = TSUB-explicit index; expand =
    /// ambient/bare reference replayed over every copy of the source
    /// Q-STRUCTURE(n) (stock reaches the same result via ADLP/DLPE
    /// paragraph replay, one item per copy).
    sref: Option<StructArg>,
    /// Whole-container call argument (stock XXAR whole_vac_container,
    /// interp.c 11646: a VAC slot holding a shaped/container result —
    /// an inline SCALAR(...)/row-select — captured whole, bound by
    /// bulk element copy at PCAL; passes 2+ of an ADLP replay skip).
    cont: Option<ContArg>,
}

#[derive(Clone, Debug)]
struct ContArg {
    els: Vec<Scalar>,
    rows: i32,
    cols: i32,
    is_int: bool,
    /// BIT/CHARACTER-array storage (stock is_bit_array/is_char_array
    /// items); exactly one of bits/chars/els is non-empty.
    bits: Option<Vec<u32>>,
    chars: Option<Vec<Vec<u8>>>,
}

/// Captured whole-structure reference: (base SYT, template SYT, copy).
#[derive(Clone, Copy, Debug)]
struct StructArg {
    base: usize,
    template: usize,
    copy: i32,
    expand: bool,
}

/// halmat_io_pending_t CALL-frame subset (XXST..XXND span).
#[derive(Clone, Debug)]
struct PendingCall {
    target: usize,
    args: Vec<CallArg>,
}

/// call_return_stack entry: return pc + the FCAL's own VAC result slot.
#[derive(Clone, Copy, Debug)]
struct CallFrame {
    return_pc: usize,
    result_vac: Option<usize>,
}

/// H3-lite session state, owned by `Interp::h3l`.
pub struct Lite {
    pub(crate) els: HashMap<usize, Vec<Value>>,
    shape: HashMap<usize, (i32, i32)>, // (rows, cols) for 2-D flatten
    pub(crate) refs: HashMap<usize, DsubRef>,
    stri_target: Option<usize>,
    def_pos: Vec<usize>,  // syt -> FDEF/PDEF position
    def_clos: Vec<usize>, // FDEF/PDEF position -> after matching CLOS
    pending: Option<PendingCall>,
    suspended: Vec<Option<PendingCall>>,
    frames: Vec<CallFrame>,
    // Per-task saved (pending, suspended, frames) — stock
    // saved_io_pending[_stack]/saved_call_return_stack (interp.c 14495-14512),
    // moved with the task by swap_task_context.
    saved_call: Vec<(Option<PendingCall>, Vec<Option<PendingCall>>, Vec<CallFrame>)>,
}

impl Lite {
    /// precompute_subprograms (interp.c): def positions + CLOS targets.
    pub(crate) fn new(prog: &HalmatProgram) -> Self {
        let n = prog.instrs.len();
        let mut def_pos = vec![NO_TARGET; HALMAT_SYT_MAX];
        let mut def_clos = vec![NO_TARGET; n];
        let mut stack: Vec<usize> = Vec::new();
        for (i, ins) in prog.instrs.iter().enumerate() {
            match ins.opcode {
                OP_FDEF | OP_PDEF => {
                    if ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
                        let sym = ins.operands[0].data as usize;
                        if sym < HALMAT_SYT_MAX {
                            def_pos[sym] = i;
                        }
                        stack.push(sym);
                    }
                }
                OP_CLOS => {
                    if let Some(sym) = stack.pop() {
                        if sym < HALMAT_SYT_MAX && def_pos[sym] != NO_TARGET {
                            def_clos[def_pos[sym]] = i + 1;
                        }
                    }
                }
                _ => {}
            }
        }
        Lite {
            els: HashMap::new(),
            shape: HashMap::new(),
            refs: HashMap::new(),
            stri_target: None,
            def_pos,
            def_clos,
            pending: None,
            suspended: Vec::new(),
            frames: Vec::new(),
            saved_call: Vec::new(),
        }
    }
}

pub(crate) fn handles(op: u16) -> bool {
    matches!(
        op,
        OP_DSUB | OP_ADLP | OP_IDLP | OP_DLPE | OP_CASN | OP_CCAT | OP_ITOC
            | OP_SSPR | OP_SSDV | OP_STRI | OP_ETRI | OP_FCAL | OP_PCAL
            | OP_FDEF | OP_PDEF | OP_RTRN
    )
}

// ---- container storage (ensure_container / write_container_element, deck subset) ----

/// Size the shared SYT container store (h3b's ensure_container — the
/// sw-154 merge restack: both tiers read/write ONE store) and remember
/// the (rows, cols) flatten shape for 2-D symbols locally.
fn ensure(it: &mut Interp, syt: usize) {
    it.ensure_container(syt);
    if it.h3l.shape.contains_key(&syt) {
        return;
    }
    let Some(sym) = it.sym_of(syt) else { return };
    let rc = match sym.shape {
        SymShape::Matrix if sym.rows > 0 && sym.cols > 0 => (sym.rows, sym.cols),
        SymShape::Array
            if sym.array_dim_count == 2
                && sym.array_dims[0] > 0
                && sym.array_dims[1] > 0 =>
        {
            (sym.array_dims[0], sym.array_dims[1])
        }
        _ => {
            // ARRAY(n) VECTOR(m): the symtab is 1-D, but stock
            // ensure_container's AOV arm (interp.c 1707-1739, port
            // class-4 dimc==1 branch) materializes the flat (n, m)
            // shape on the entry — register it so a DSUB `(i,*)` row
            // slice takes the row branch (interp.c 6887-6907) instead
            // of the flat "row == element i" fallback.
            let e = &it.syt[syt];
            if e.rows > 0 && e.cols > 0 {
                (e.rows, e.cols)
            } else {
                return;
            }
        }
    };
    it.h3l.shape.insert(syt, rc);
}

// ---- resolve / write hooks (interp.rs call sites) ----

/// resolve_operand QUAL_VAC hook: DSUB element refs only.
pub(crate) fn read_ref(it: &Interp, slot: usize) -> Option<Value> {
    match it.h3l.refs.get(&slot)? {
        DsubRef::El(syt, idx) => Some(it.read_container_elem(*syt, *idx)),
        // Stock is_container resolve arm (interp.c 1052-1099): a whole
        // row-slice VAC (DSUB `(i,*)` row copy, 6887-6907) reads
        // element `arrayed_index % container_count` on each
        // arrayed-paragraph replay. The port keeps the row as base/count
        // into the SYT container, so base + arrayed_index % count is the
        // identical element. Outside a replay there is no way to choose
        // an element — stock fails loudly (1084-1087); until that fail
        // lands, keep leaving it unresolved (the XXAR row-capture hook
        // remains the non-replay consumer).
        DsubRef::Row { syt, base, count } => {
            if it.arrayed_index < 0 || *count == 0 {
                return None;
            }
            let idx = *base + (it.arrayed_index as usize) % *count;
            Some(it.read_container_elem(*syt, idx))
        }
    }
}

/// true = slot is an h3lite-created DSUB ref (write_vac will take it).
/// The sw-154 merge restack: every other QUAL_VAC slot belongs to the
/// h3int inline dispatch in write_destination.
pub(crate) fn owns_ref(it: &Interp, slot: usize) -> bool {
    it.h3l.refs.contains_key(&slot)
}

/// write_destination QUAL_VAC hook: assignment into a DSUB element.
pub(crate) fn write_vac(it: &mut Interp, op: &HalmatOperand, val: &Value, ins: &HalmatInstr) -> bool {
    match it.h3l.refs.get(&(op.data as usize)) {
        Some(DsubRef::El(syt, idx)) => {
            let (syt, idx) = (*syt, *idx);
            it.write_container_element(syt, idx, val, ins);
            !it.halted
        }
        Some(DsubRef::Row { .. }) => {
            it.fail(ins, "H3lite: assignment to a whole '*' container slice not ported".into());
            false
        }
        None => {
            it.fail(ins, "H3lite: VAC destination is not a subscript reference".into());
            false
        }
    }
}

// ---- XXST/XXAR/XXND/CLOS CALL-bracket coordination ----

/// XXST hook: true = consumed. A SYT operand opens a CALL bracket (stock
/// io_pending.is_call); any other operand suspends an open CALL bracket
/// while a WRITE bracket runs (stock io_pending_stack).
pub(crate) fn xxst(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
        if it.h3l.pending.is_some() {
            // stock OP_XXST (interp.c 11305-11310): a genuinely nested
            // opener pushes the enclosing frame onto the pending stack
            // and starts a fresh one (io_pending_stack push).
            let prev = it.h3l.pending.take();
            it.h3l.suspended.push(prev);
        }
        it.h3l.pending = Some(PendingCall {
            target: ins.operands[0].data as usize,
            args: Vec::new(),
        });
        return true;
    }
    if it.h3l.pending.is_some() {
        let prev = it.h3l.pending.take();
        it.h3l.suspended.push(prev);
    }
    false
}

/// XXAR hook: true = consumed (CALL argument capture, or the container
/// row-slice flush for an XXAR-led ADLP/DLPE I/O argument — stock replays
/// the paragraph once per element; capturing the run emits the identical
/// fields in one pass, which is what the h5 deck observes).
pub(crate) fn xxar(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if ins.operand_count != 1 {
        return false;
    }
    let op = &ins.operands[0];
    if it.h3l.pending.is_some() {
        // stock OP_XXAR (interp.c 11549-11600): TAG1=10/MAJ_STRUC XPT
        // operand whose EXTN field slot is the template symbol itself
        // (hal_class 0x3E) is a whole-structure argument, not a scalar.
        let mut sref = None;
        if op.tag1 == 0x0A && op.qual == QUAL_XPT {
            if it.arrayed_index > 0 {
                // stock net-effect: the ADLP replay re-executes this
                // XXAR once per copy (interp.c 2628-2651 +
                // item_is_struct_replay_continuation folds passes 2+
                // back into ONE positional slot); this tier captures
                // ALL copies in the pass-0 arg via `expand` below, so
                // replay passes 2+ append nothing (same net binding).
                return true;
            }
            if let Some((base, field, copy, _)) = super::h3ops2::xpt_slot(it, op) {
                if it.sym_of(field).map_or(false, |e| e.hal_class == 0x3E) {
                    let expand = matches!(
                        it.vac.get(&(op.data as usize)),
                        Some(VacSlot::StructRef { copy: c, .. }) if *c < 0
                    );
                    sref = Some(StructArg { base, template: field, copy, expand });
                }
            }
        }
        // stock whole_vac_container (interp.c 11646-11727): a VAC slot
        // holding a container is a whole-container argument; ADLP replay
        // passes 2+ must not append a duplicate item.
        if let Some((els, rows, cols, is_int)) = vac_container(it, op) {
            if it.arrayed_index <= 0 {
                if let Some(p) = it.h3l.pending.as_mut() {
                    p.args.push(CallArg {
                        val: Value::Int(0),
                        is_assign: op.tag2 != 0,
                        dest: *op,
                        sref: None,
                        cont: Some(ContArg { els, rows, cols, is_int, bits: None, chars: None }),
                    });
                }
            }
            return true;
        }
        if op.qual == QUAL_SYT && (1..=6).contains(&op.tag1) && it.is_array_shaped(op.data as usize) {
            // stock call_array_replay capture (interp.c 11658-11701 +
            // h3a's own is_call arm): whole ARRAY/VECTOR/MATRIX CALL
            // argument, captured once; replay passes 2+ skip.
            if it.arrayed_index > 0 {
                return true;
            }
            let syt = op.data as usize;
            it.ensure_container(syt);
            let (b, c, els, rows, cols) = {
                let e = &it.syt[syt];
                (e.bit_els.clone(), e.char_els.clone(), e.els.clone(), e.rows, e.cols)
            };
            if let Some(p) = it.h3l.pending.as_mut() {
                p.args.push(CallArg {
                    val: Value::Int(0),
                    is_assign: op.tag2 != 0,
                    dest: *op,
                    sref: None,
                    cont: Some(ContArg {
                        els,
                        rows,
                        cols,
                        is_int: op.tag1 == 6,
                        bits: (!b.is_empty()).then_some(b),
                        chars: (!c.is_empty()).then_some(c),
                    }),
                });
            }
            return true;
        }
        let val = if sref.is_some() {
            Value::Int(0) // structure args bind by field copy, no scalar
        } else {
            match it.resolve_operand(op, ins) {
                Ok(v) => v,
                Err(()) => return true, // fail already recorded
            }
        };
        if let Some(p) = it.h3l.pending.as_mut() {
            p.args.push(CallArg { val, is_assign: op.tag2 != 0, dest: *op, sref, cont: None });
        }
        return true;
    }
    if op.qual == QUAL_VAC {
        let row = match it.h3l.refs.get(&(op.data as usize)) {
            Some(DsubRef::Row { syt, base, count }) => (*syt, *base, *count),
            _ => return false,
        };
        // stock's idempotence skip (interp.c 11646-11649): a container-
        // result VAC arg captured on replay pass 0 is skipped on passes
        // 2+ so the paragraph flushes it exactly once.
        if it.arrayed_index > 0 {
            return true;
        }
        let (syt, base, count) = row;
        let mut items = Vec::with_capacity(count);
        for i in 0..count {
            let el = if syt < HALMAT_SYT_MAX {
                it.read_container_elem(syt, base + i)
            } else {
                match it.h3l.els.get(&syt).and_then(|e| e.get(base + i)) {
                    Some(v) => v.clone(),
                    None => return false,
                }
            };
            items.push(match el {
                Value::Sc(s) => IoItem::Sc(s),
                Value::Int(i) => IoItem::Int(i),
                Value::Str(s) => IoItem::St(s),
                Value::Bits(b) => IoItem::Bi(b, 32),
            });
        }
        it.io_pending.items.extend(items);
        return true;
    }
    false
}

/// XXND hook: true = consumed. Closes a CALL bracket: ASSIGN-parameter
/// writeback (stock OP_XXND is_call branch), then clears the bracket.
pub(crate) fn xxnd(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if it.h3l.pending.is_some() {
        let p = it.h3l.pending.take().unwrap();
        // stock OP_XXND (interp.c 12707): params resolve against the
        // IND-alias-resolved call target, not the raw XXST SYT operand.
        let target = resolve_call_target(it, p.target);
        for (i, arg) in p.args.iter().enumerate() {
            if !arg.is_assign {
                continue;
            }
            let param = resolve_param_syt(it, target, i);
            if param >= HALMAT_SYT_MAX {
                it.fail(ins, "ASSIGN: parameter SYT out of range".into());
                return true;
            }
            if let Some(sr) = arg.sref {
                // stock OP_XXND whole-STRUCTURE ASSIGN branch (interp.c
                // 12736-12787): callee's single-copy param shadow deep-
                // copies into the caller's receiver copy (per-copy for a
                // bare Q-STRUCTURE(n) receiver, ADLP-replay equivalent).
                let n = if sr.expand {
                    it.sym_of(sr.base).map_or(1, |e| e.struct_copies.max(1))
                } else {
                    1
                };
                for k in 0..n {
                    let dst_copy = if sr.expand { k } else { sr.copy.max(0) };
                    copy_struct_fields(it, sr.template, param, 0, sr.base, dst_copy);
                }
                continue;
            }
            if arg.dest.qual == QUAL_SYT
                && it.is_array_shaped(arg.dest.data as usize)
                && it.is_array_shaped(param)
            {
                // stock OP_XXND whole-ARRAY ASSIGN branch (interp.c
                // 12791-12840): bulk element-storage copy, per storage
                // kind (numeric / BIT / CHARACTER).
                let dest_syt = arg.dest.data as usize;
                it.ensure_container(dest_syt);
                it.ensure_container(param);
                let (b, c, e) = {
                    let p = &it.syt[param];
                    (p.bit_els.clone(), p.char_els.clone(), p.els.clone())
                };
                let pe = &mut it.syt[dest_syt];
                if !b.is_empty() || !c.is_empty() {
                    pe.bit_els = b;
                    pe.char_els = c;
                } else {
                    pe.els = e;
                }
                continue;
            }
            let v = Interp::read_syt(&it.syt[param]).clone();
            if !it.write_destination(&arg.dest, &v, ins) {
                return true;
            }
        }
        // stock OP_XXND (interp.c 12843-12847): closing a nested frame
        // restores the enclosing one from the pending stack.
        if let Some(prev) = it.h3l.suspended.pop() {
            it.h3l.pending = prev;
        }
        return true;
    }
    if let Some(prev) = it.h3l.suspended.pop() {
        it.h3l.pending = prev;
    }
    false
}

/// CLOS guard for the exec_one hook: an in-call CLOS returns instead of
/// closing the primal unit (stock call_return_stack pop in OP_CLOS).
impl Lite {
    pub(crate) fn in_call(&self) -> bool {
        !self.frames.is_empty()
    }

    /// stock frame depth (call_return_sp) for EXCLUSIVE held-depth records.
    pub(crate) fn frame_depth(&self) -> usize {
        self.frames.len()
    }

    /// return_pc of the top call frame (EXCLUSIVE acquire confirmation).
    pub(crate) fn last_frame_return_pc(&self) -> Option<usize> {
        self.frames.last().map(|f| f.return_pc)
    }

    /// swap_task_context (interp.c 14493-14508): the CALL-bracket frames
    /// and call-return stack move with the task, so two tasks suspended
    /// mid-CALL each keep their own call stack (REENTRANT concurrency,
    /// USA003087 Sec. 27.3). A never-suspended task's saved slot is empty
    /// — a fresh context, exactly like the stock zeroed save.
    pub(crate) fn swap_call_state(&mut self, old: usize, new: usize) {
        let n = old.max(new) + 1;
        if self.saved_call.len() < n {
            self.saved_call.resize(n, Default::default());
        }
        self.saved_call[old] = (
            self.pending.take(),
            std::mem::take(&mut self.suspended),
            std::mem::take(&mut self.frames),
        );
        let (p, s, f) = std::mem::take(&mut self.saved_call[new]);
        self.pending = p;
        self.suspended = s;
        self.frames = f;
    }
}

// ---- DSUB (deck subset of the stock inline subscript engine) ----

/// DSUB container bases (stock interp.c 6754-6777): a plain SYT or a
/// qualified-structure-field shadow terminal reached through EXTN.
enum DsubBase {
    Syt(usize),
    Shadow(FieldKey),
}

fn base_els(it: &Interp, base: &DsubBase, st: usize, en: usize) -> Vec<Scalar> {
    match base {
        DsubBase::Syt(s) => it.syt[*s].els[st..en].to_vec(),
        DsubBase::Shadow(k) => it.struct_fields[k].elements[st..en].to_vec(),
    }
}

/// stock resolve_to_partition_bound (interp.c 1993-2014): one DSUB
/// to-partition bound; CSZ-qualified bounds consume their subsidiary
/// operand too (`#` = DATA 0, `#+k` = 1, `#-k` = 2 against the base's
/// current working length `len`). Advances *oi past what it consumed.
fn to_partition_bound(
    it: &mut Interp,
    ins: &HalmatInstr,
    oi: &mut usize,
    len: i32,
) -> Result<i32, ()> {
    let op = &ins.operands[*oi];
    if op.qual == QUAL_CSZ {
        let data = op.data;
        *oi += 1;
        if data == 0 {
            return Ok(len);
        }
        if *oi >= ins.operand_count as usize {
            it.fail(ins, "DSUB: CSZ missing subsidiary operand".into());
            return Err(());
        }
        let adj = to_int(&it.resolve_operand(&ins.operands[*oi], ins)?);
        *oi += 1;
        return match data {
            1 => Ok(len + adj),
            2 => Ok(len - adj),
            _ => {
                it.fail(ins, format!("DSUB: CSZ unsupported DATA={data}"));
                Err(())
            }
        };
    }
    let v = it.resolve_operand(op, ins)?;
    *oi += 1;
    Ok(to_int(&v))
}

fn dsub(it: &mut Interp, ins: &HalmatInstr) {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    if cnt < 2 {
        it.fail(ins, "H3lite: DSUB expects a base with >= 1 subscript".into());
        it.pc = pc0 + 1;
        return;
    }
    // LIT/CONSTANT-base CHARACTER to-partition (stock interp.c 6703-6741,
    // `ZEROS(1 TO DECIMALS-LENGTH(C))` in 160-REFORMAT.hal): a
    // compile-time CONSTANT never gets SYT storage, so the base operand
    // is QUAL_LIT (a literal-table string ref). Stock scopes it to
    // exactly this shape — tag==2 result, >= 3 operands, TAG1==2
    // to-partition marker on the first bound — anything else on a
    // literal base fails loudly; bounds are the same
    // resolve_to_partition_bound family (plain or CSZ `#`-relative).
    if ins.operands[0].qual == QUAL_LIT {
        if ins.tag != 2 || cnt < 3 || ins.operands[1].tag1 != 2 {
            it.fail(ins, "DSUB: unsupported subscript shape on a literal/CONSTANT base".into());
            it.pc = pc0 + 1;
            return;
        }
        let basev = match it.resolve_operand(&ins.operands[0], ins) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        };
        let src = match &basev {
            Value::Str(s) => s.clone(),
            _ => {
                it.fail(ins, "DSUB: literal base is not a CHARACTER constant".into());
                it.pc = pc0 + 1;
                return;
            }
        };
        let len = src.len() as i32;
        let mut oi = 1usize;
        let start = match to_partition_bound(it, ins, &mut oi, len) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        };
        let end = match to_partition_bound(it, ins, &mut oi, len) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        };
        let start = start.max(1);
        let end = end.min(len);
        let width = (end - start + 1).max(0) as usize;
        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();
        it.vac.insert(ins.index, VacSlot::St(sub));
        it.pc = pc0 + 1;
        return;
    }
    // CHARACTER to-partition `C$(a TO b)` incl. the `#`-relative CSZ
    // bounds (stock interp.c 7616-7640 + resolve_to_partition_bound
    // 1993-2014): slices the base's current working char_value into a
    // VAC string. Gates mirror stock exactly: result class tag==2, >= 3
    // operands, start bound's TAG1==2 to-partition marker. Must run
    // before the generic subscript loop: a CSZ operand has no scalar
    // resolve_operand arm (w#125 "operand qualifier 8"). SYT base only:
    // LIT bases take the CONSTANT branch below, XPT bases the generic
    // container path (stock 6703 vs 6754 gate order).
    if ins.operands[0].qual == QUAL_SYT && ins.tag == 2 && cnt >= 3 && ins.operands[1].tag1 == 2 {
        let cbase = ins.operands[0].data as usize;
        ensure(it, cbase);
        let src = it.syt[cbase].char_value.clone();
        let len = src.len() as i32;
        let mut oi = 1usize;
        let start = match to_partition_bound(it, ins, &mut oi, len) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        };
        let end = match to_partition_bound(it, ins, &mut oi, len) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        };
        let start = start.max(1);
        let end = end.min(len);
        let width = (end - start + 1).max(0) as usize;
        let sub = src.get((start - 1) as usize..(start - 1) as usize + width).unwrap_or(&[]).to_vec();
        it.vac.insert(ins.index, VacSlot::St(sub));
        it.pc = pc0 + 1;
        return;
    }
    // CHARACTER single-index `C$(n)`, one 1-character extraction on a
    // plain CHARACTER base, empty string outside the working length
    // (stock interp.c 7642-7666, tag==2 + TAG1==1 index marker).
    if ins.operands[0].qual == QUAL_SYT && cnt == 2 && ins.tag == 2 && ins.operands[1].tag1 == 1 {
        let cbase = ins.operands[0].data as usize;
        ensure(it, cbase);
        match it.resolve_operand(&ins.operands[1], ins) {
            Ok(v) => {
                let idx = to_int(&v);
                let src = &it.syt[cbase].char_value;
                let sub = if idx >= 1 && (idx as usize) <= src.len() {
                    vec![src[idx as usize - 1]]
                } else {
                    Vec::new()
                };
                it.vac.insert(ins.index, VacSlot::St(sub));
            }
            Err(()) => {}
        }
        it.pc = pc0 + 1;
        return;
    }
    let num = cnt - 1;
    let mut ast_axis: Option<usize> = None;
    for i in 0..num {
        if ins.operands[1 + i].qual == QUAL_AST {
            ast_axis = Some(i);
            break; // stock 6796: the FIRST asterisk fixes ast_axis
        }
    }
    let base = if ins.operands[0].qual == QUAL_XPT {
        match it.xpt_shadow(&ins.operands[0], ins) {
            Some(k) => DsubBase::Shadow(k),
            None => {
                it.pc = pc0 + 1;
                return; // fail already recorded by xpt_shadow
            }
        }
    } else if ins.operands[0].qual == QUAL_SYT && (ins.operands[0].data as usize) < HALMAT_SYT_MAX {
        let s = ins.operands[0].data as usize;
        ensure(it, s);
        DsubBase::Syt(s)
    } else {
        it.fail(ins, "DSUB: reference must be SYT or XPT".into());
        it.pc = pc0 + 1;
        return;
    };

    // Resolve subscripts first (borrow-safe: results are owned Values).
    let mut subs: [Option<i32>; 4] = [None, None, None, None];
    for i in 0..num {
        let op = &ins.operands[1 + i];
        if op.qual == QUAL_AST {
            continue;
        }
        match it.resolve_operand(op, ins) {
            Ok(v) => {
                if i < 4 {
                    subs[i] = Some(to_int(&v));
                }
            }
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        }
    }
    let base_syt = match &base {
        DsubBase::Syt(s) => *s,
        DsubBase::Shadow(_) => usize::MAX,
    };
    let (aom, array_len, srows, scols, count) = match &base {
        DsubBase::Syt(s) => {
            let e = &it.syt[*s];
            (e.aom, e.array_len, e.rows, e.cols, e.el_count)
        }
        DsubBase::Shadow(k) => {
            let sh = &it.struct_fields[k];
            (
                sh.entry.aom,
                sh.entry.array_len,
                sh.entry.rows,
                sh.entry.cols,
                sh.entry.el_count,
            )
        }
    };
    let rc = if base_syt != usize::MAX {
        match it.h3l.shape.get(&base_syt).copied() {
            Some(sh) => sh,
            None => {
                // AOV row/col (sw-168, `V N:` on ARRAY(n) VECTOR(m)):
                // symtab dims are [n] + separate vector length, so the
                // shape map misses it; the SYT container rows/cols carry
                // it (source resolve_container's aov mid-replay uses,
                // interp.c 2122-2138).
                let e = &it.syt[base_syt];
                if !e.aom && e.rows > 0 && e.cols > 1 {
                    (e.rows, e.cols)
                } else {
                    (0, 0)
                }
            }
        }
    } else {
        (0, 0)
    };

    if let Some(axis) = ast_axis {
        let fixed = if num == 2 { subs[1 - axis] } else { None };        if num == 1 && base_syt != usize::MAX {
            it.h3l.refs.insert(ins.index, DsubRef::Row { syt: base_syt, base: 0, count });
        } else if num == 2 && base_syt != usize::MAX && rc.0 > 0 && rc.1 > 0 && fixed.is_some() {
            let n = fixed.unwrap();
            if axis == 1 {
                // fixed row index: contiguous slice row*cols..row*cols+cols
                let r = (n - 1).clamp(0, rc.0 - 1) as usize;
                it.h3l.refs.insert(
                    ins.index,
                    DsubRef::Row { syt: base_syt, base: r * rc.1 as usize, count: rc.1 as usize },
                );
            } else {
                // fixed column index: strided — materialize the column.
                let c = (n - 1).clamp(0, rc.1 - 1);
                let col: Vec<Value> = (0..rc.0)
                    .map(|i| it.read_container_elem(base_syt, c as usize + i as usize * rc.1 as usize))
                    .collect();
                // synthetic storage key: refs/els keys above HALMAT_SYT_MAX
                // are only reachable through refs this module created.
                let key = HALMAT_SYT_MAX + ins.index + 1;
                // live writable-ref twin (sw-172 fold recipe): VSPR reads
                // and MASN/VASN strided scatters consult self.vac only —
                // the column must carry wref (base, c, cols) exactly like
                // stock's is_container_ref (interp.c 6886-6910, 7831-7897).
                it.vac.insert(
                    ins.index,
                    VacSlot::CRef { els: col.iter().map(to_scalar).collect(), rows: rc.0, cols: 1, is_int: false, wref: (base_syt, c as usize, rc.1 as usize) },
                );
                it.h3l.els.insert(key, col);
                it.h3l.refs.insert(ins.index, DsubRef::Row { syt: key, base: 0, count: rc.0 as usize });
            }
        } else if num == 2 && base_syt != usize::MAX && rc.1 <= 1 && fixed.is_some() {
            // stock M$(i,*) on a 1-D ARRAY base treats it as (rows x 1)
            // (interp.c 6890-6898: cols=1), i.e. the row IS element i
            // (r = n % rows, n clamped at 0).
            let n = fixed.unwrap().max(1) - 1;
            let idx = (n as i64).rem_euclid(count.max(1) as i64) as usize;
            it.h3l.refs.insert(ins.index, DsubRef::El(base_syt, idx));
        } else if num == 3 && axis == 0 && base_syt != usize::MAX
            && !it.syt[base_syt].bit_els.is_empty()
            && ((ins.operands[2].tag1 == 2 && ins.operands[3].tag1 == 2)
                || (ins.operands[2].tag1 == 3 && ins.operands[3].tag1 == 3))
            && subs[1].is_some()
            && subs[2].is_some()
        {
            // stock DATA$(*:1 TO 5) / DATA$(*:5 AT 6) (interp.c 6910-6985,
            // 257-TEST4.hal SUM-products, DATA an ARRAY BIT(16)): the
            // asterisk is an ARRAY-ELEMENT select — whichever element the
            // arrayed-paragraph replay is on (arrayed_index % element_count,
            // stock 6972-6973) — with a BIT range applied to that element.
            // Deferred BRef {syt, position, width, array_offset}, resolved
            // by the QUAL_VAC bitpart read/write (interp.c 1002-1045).
            let (position, width) = if ins.operands[2].tag1 == 3 {
                (subs[2].unwrap(), subs[1].unwrap())
            } else {
                (subs[1].unwrap(), subs[2].unwrap() - subs[1].unwrap() + 1)
            };
            let decl = it.sym_of(base_syt).map(|s| s.bit_width).unwrap_or(0);
            let decl = if decl > 0 { decl } else { 32 };
            if width < 0 || width > 32 || position < 1 || position + width - 1 > decl {
                it.fail(ins, "DSUB: BIT array element to-partition subscript out of range".into());
                it.pc = pc0 + 1;
                return;
            }
            let count = it.syt[base_syt].el_count.max(1);
            let elem = if it.arrayed_index >= 0 { it.arrayed_index as usize } else { 0 };
            let elem = elem % count;
            it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, width, elem as i32));
        } else if num == 4
            && axis == 2
            && subs[0].is_some()
            && subs[1].is_some()
            && aom
            && array_len > 0
            && ins.operands[1].tag1 == 6
            && ins.operands[2].tag1 == 6
        {
            // `K$(2 TO 5:)` / `EE$(2;2 TO 4:)` (interp.c 6987-7045): an
            // ARRAY-dimension to-partition (alpha=6/6) with full component
            // wildcards on both matrix axes selects a contiguous run of
            // whole MATRIX elements — array_of_matrix storage makes that
            // one flat run, presented as (sel_len*rows) x cols.
            let (a, b) = (subs[0].unwrap(), subs[1].unwrap());
            let mut start = a - 1;
            let mut end = b - 1;
            if start < 0 {
                start = 0;
            }
            if end >= array_len {
                end = array_len - 1;
            }
            if end < start {
                it.fail(ins, "DSUB: array to-partition range is empty/reversed".into());
                it.pc = pc0 + 1;
                return;
            }
            let per = (srows.max(0) * scols.max(0)) as usize;
            let st = start as usize * per;
            let en = (end as usize + 1) * per;
            let els = base_els(it, &base, st, en);
            let sel = (end - start + 1) * srows;
            it.vac.insert(ins.index, VacSlot::Cont { els, rows: sel, cols: scols, is_int: false });
        } else if num == 3
            && axis == 2
            && subs[0].is_some()
            && subs[1].is_some()
            && srows > 0
            && scols > 0
            && !aom
            && ins.operands[1].tag1 == 2
            && ins.operands[2].tag1 == 2
        {
            // `CC$(3;1 TO 3,*)` (interp.c 7179-7211): MATRIX-axis
            // to-partition on rows (alpha=2/2) + full column wildcard —
            // a contiguous row-run, sel_rows x cols.
            let (a, b) = (subs[0].unwrap(), subs[1].unwrap());
            let rs = (a - 1).max(0);
            let mut re = (b - 1).max(0);
            if re >= srows {
                re = srows - 1;
            }
            if re < rs {
                it.fail(ins, "DSUB: component to-partition range is empty/reversed".into());
                it.pc = pc0 + 1;
                return;
            }
            let sel = (re - rs + 1) as usize;
            let els = base_els(it, &base, rs as usize * scols as usize, (rs as usize + sel) * scols as usize);
            it.vac.insert(ins.index, VacSlot::Cont { els, rows: sel as i32, cols: scols, is_int: false });
        } else {
            it.fail(ins, "H3lite: DSUB '*' subscript form not ported".into());
        }
    } else if num == 1 && ins.tag == 1 && ins.operands[1].tag1 == 1
        && base_syt != usize::MAX
        && subs[0].is_some()
    {
        // stock single-index BIT subscript gate (interp.c 7557-7577,
        // 254-TEST2.hal `IF B$(1)/B$(#) THEN`): a width-1 bitpart ref
        // {target SYT, position, width=1, array offset=-1}, read lazily
        // by the consumer with the MSB-first shift+mask over the target's
        // CURRENT raw value (interp.c 1002-1045); an out-of-range
        // subscript fails loudly (7566-7568), never wraps into elements.
        let position = subs[0].unwrap();
        let decl = it.sym_of(base_syt).map(|s| s.bit_width).unwrap_or(0);
        let decl = if decl > 0 { decl } else { 32 };
        if position < 1 || position > decl {
            it.fail(ins, "DSUB: BIT index subscript out of range".into());
            it.pc = pc0 + 1;
            return;
        }
        it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 1, -1));
    } else if num == 1 && base_syt != usize::MAX && subs[0].is_some() {
        // stock (interp.c 7796-7797, 7802) clamps a below-extent subscript
        // to 0 BEFORE the flat offset; only the flat offset wraps (MOD
        // element-count. rem_euclid on the raw value wrapped below-extent.
        // Golden-pinned by test_negwrap1d (variable subscript 0/-1/5).
        let lin = (subs[0].unwrap() - 1).max(0) as i64;
        let idx = if count > 0 { lin.rem_euclid(count as i64) as usize } else { 0 };
        it.h3l.refs.insert(ins.index, DsubRef::El(base_syt, idx));
    } else if num == 2 && ins.tag == 1 && ins.operands[2].tag1 == 1
        && base_syt != usize::MAX
        && it.syt[base_syt].rows == 0
        && subs[0].is_some()
        && subs[1].is_some()
    {
        // stock ARRAY(n) BIT(w) element-index-plus-bit-sub-index
        // (interp.c 7706-7731, 253-TEST0.hal `INFO(WORD+1):BITNUM+1`,
        // same shape as this deck's `DATA$(I:16)`): ONE DSUB selects the
        // element (clamped low, MOD element_count) AND a 1-based MSB-first
        // bit position within it; deferred BRef with array_offset=elem.
        let count = it.syt[base_syt].el_count.max(1);
        let elem = (subs[0].unwrap() - 1).max(0) as usize % count;
        let position = subs[1].unwrap();
        let decl = it.sym_of(base_syt).map(|s| s.bit_width).unwrap_or(0);
        let decl = if decl > 0 { decl } else { 32 };
        if position < 1 || position > decl {
            it.fail(ins, "DSUB: BIT array element sub-index out of range".into());
            it.pc = pc0 + 1;
            return;
        }
        it.vac.insert(ins.index, VacSlot::BRef(base_syt, position, 1, elem as i32));
    } else if num == 2 && base_syt != usize::MAX && rc.0 > 0 && rc.1 > 0 && subs[0].is_some() && subs[1].is_some() {
        // stock (interp.c 7787-7790) clamps EACH dim below-extent to 0 before
        // the row-major r*cols+c flatten; the flat offset then alone wraps via
        // MOD element-count (7802: test_arr2d_wrap above-extent, test_negwrap
        // below-extent clamp).
        let r = (subs[0].unwrap() - 1).max(0);
        let c = (subs[1].unwrap() - 1).max(0);
        let lin = r as i64 * rc.1 as i64 + c as i64;
        let idx = if count > 0 { lin.rem_euclid(count as i64) as usize } else { 0 };
        it.h3l.refs.insert(ins.index, DsubRef::El(base_syt, idx));
    } else if num >= 3 && subs[..num].iter().all(|s| s.is_some()) {
        // stock generic multi-index placeholder-stride loop (interp.c
        // 7792-7802): offset = offset*16 + (idx-1) per dimension (HAL/S
        // 1-indexed), then one MOD element_count wrap — `K$(C:2,3)` on an
        // ARRAY(5) MATRIX(3,4) resolves to ((C-1)*16+1)*16+2 mod 60, the
        // exact walk the live stock binary reproduces.
        let mut offset: usize = 0;
        for i in 0..num {
            offset = offset * 16 + (subs[i].unwrap() - 1).max(0) as usize;
        }
        let idx = if count > 0 { offset % count } else { 0 };
        it.h3l.refs.insert(ins.index, DsubRef::El(base_syt, idx));
    } else {
        it.fail(ins, format!("H3lite: DSUB {num}-subscript form not ported for SYT {base_syt}"));
    }
    it.pc = pc0 + 1;
}

// ---- STRI / SINT-OFF repeated-initialize group ----

// ---- control-family dispatch (exec_one catch-all hook) ----

/// Dispatches the handled opcodes; always finalizes pc.
pub(crate) fn exec(it: &mut Interp, ins: &HalmatInstr) {
    let pc0 = it.pc;
    let op = ins.opcode;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    macro_rules! rv {
        ($i:expr) => {
            match it.resolve_operand(&o[$i], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = pc0 + 1;
                    return;
                }
            }
        };
    }
    match op {
        // Defensive-fallback markers, exactly as in stock exec_one;
        // shortcut: general arrayed-paragraph replay is not modeled (the
        // h5 deck's only ADLP is an XXAR-led row capture).
        OP_ADLP | OP_IDLP | OP_DLPE | OP_ETRI => {}
        OP_STRI => {
            if cnt == 1 && o[0].qual == QUAL_SYT {
                it.h3l.stri_target = Some(o[0].data as usize);
            } else {
                it.fail(ins, "H3lite: STRI form not ported".into());
            }
        }
        OP_CASN => {
            if cnt != 2 {
                it.fail(ins, "CASN: expected 2 operands".into());
            } else {
                let a = rv!(0);
                if !matches!(a, Value::Str(_)) {
                    it.fail(ins, "CASN: source is not CHARACTER".into());
                } else {
                    it.write_destination(&o[1], &a, ins);
                }
            }
        }
        OP_CCAT => {
            if cnt != 2 {
                it.fail(ins, "CCAT: expected 2 operands".into());
            } else {
                let a = rv!(0);
                let b = rv!(1);
                match (&a, &b) {
                    (Value::Str(x), Value::Str(y)) => {
                        let mut r = x.clone();
                        r.extend_from_slice(y);
                        it.vac.insert(ins.index, VacSlot::St(r));
                    }
                    _ => it.fail(ins, "CCAT: both operands must be CHARACTER".into()),
                }
            }
        }
        OP_ITOC => {
            if cnt != 1 {
                it.fail(ins, "ITOC: expected 1 operand".into());
            } else {
                let a = rv!(0);
                it.vac.insert(ins.index, VacSlot::St(format!("{}", to_int(&a)).into_bytes()));
            }
        }
        OP_SSPR | OP_SSDV => {
            let name = if op == OP_SSPR { "SSPR" } else { "SSDV" };
            if cnt != 2 {
                it.fail(ins, format!("{name}: expected 2 operands"));
            } else {
                let a = rv!(0);
                let b = rv!(1);
                let r = if op == OP_SSPR {
                    Scalar::multiply(to_scalar(&a), to_scalar(&b))
                } else {
                    match Scalar::divide(to_scalar(&a), to_scalar(&b)) {
                        Some(d) => d,
                        None => {
                            it.fail(ins, "SSDV: division by zero".into());
                            it.pc = pc0 + 1;
                            return;
                        }
                    }
                };
                it.vac.insert(ins.index, VacSlot::Sc(r));
            }
        }
        OP_DSUB => {
            dsub(it, ins);
            return;
        }
        OP_FDEF | OP_PDEF => {
            let t = it.h3l.def_clos[pc0];
            if t == NO_TARGET {
                it.fail(ins, "FDEF/PDEF has no matching CLOS".into());
                it.pc = pc0 + 1;
            } else {
                it.pc = t;
            }
            return;
        }
        OP_FCAL | OP_PCAL => {
            let name = if op == OP_FCAL { "FCAL" } else { "PCAL" };
            let callee_op_ok = cnt == 1 && o[0].qual == QUAL_SYT;
            let Some(p) = it.h3l.pending.take() else {
                it.fail(ins, format!("{name}: outside of an XXST...XXND call block"));
                it.pc = pc0 + 1;
                return;
            };
            if !callee_op_ok {
                it.fail(ins, format!("{name}: expected 1 SYT operand"));
                it.h3l.pending = Some(p);
                it.pc = pc0 + 1;
                return;
            }
            let callee = resolve_call_target(it, o[0].data as usize);
            if callee >= HALMAT_SYT_MAX || it.h3l.def_pos[callee] == NO_TARGET {
                it.fail(ins, format!("call to undefined {name} target (symbol {callee})"));
                it.h3l.pending = Some(p);
                it.pc = pc0 + 1;
                return;
            }
            // Positional by-value binding (stock FCAL.md convention);
            // ASSIGN-only params bind at the XXND writeback instead.
            let mut bad = false;
            for (i, arg) in p.args.iter().enumerate() {
                if arg.is_assign {
                    continue;
                }
                let param = resolve_param_syt(it, callee, i);
                if param >= HALMAT_SYT_MAX {
                    it.fail(ins, "too many call arguments".into());
                    bad = true;
                    break;
                }
                if let Some(ca) = &arg.cont {
                    // stock bind_call_argument's is_container branch
                    // (interp.c 2440-2473): shape-conformance check (the
                    // parameter's declared size), then a bulk copy into
                    // the parameter's own container storage.
                    ensure(it, param);
                    let n = ca
                        .bits
                        .as_ref()
                        .map_or_else(|| ca.chars.as_ref().map_or(ca.els.len(), |v| v.len()), |v| v.len());
                    let pc = it.syt[param].el_count;
                    // stock's `!pe->elements` arm (interp.c 2435-2455):
                    // an unallocated entry or an ARRAY(*) assumed-size
                    // parameter (negative-dim sentinel, vsum's V) has no
                    // declared shape — it is SIZED FROM THE ARGUMENT, no
                    // conformance check. The `assumed` disjunct stands in
                    // for el_count==0 on trees whose ensure_container
                    // still prod_count's the sentinel to 1 (fixed in the
                    // h3b lane's ensure_container, interp.c 1819-1835).
                    let assumed = it.sym_of(param).map_or(false, |s| {
                        s.shape == SymShape::Array
                            && s.array_dim_count >= 1
                            && s.array_dims[0] < 0
                    });
                    if pc != n && pc != 0 && !assumed {
                        it.fail(ins, format!(
                            "procedure/function call: MATRIX/VECTOR/ARRAY argument shape does not match parameter {param}"));
                        bad = true;
                        break;
                    }
                    let pe = &mut it.syt[param];
                    match (&ca.bits, &ca.chars) {
                        (Some(b), _) => {
                            pe.bit_els = b.clone();
                            pe.kind = SytKind::Bit;
                        }
                        (_, Some(c)) => {
                            pe.char_els = c.clone();
                            pe.kind = SytKind::Chr;
                        }
                        _ => {
                            pe.els = ca.els.clone();
                            pe.kind = if ca.is_int { SytKind::Int } else { SytKind::Sc };
                        }
                    }
                    pe.rows = ca.rows;
                    pe.cols = ca.cols;
                    if pc == 0 || assumed {
                        pe.el_count = n; // stock sized-from-argument arm
                    }
                    continue;
                }
                if let Some(sr) = arg.sref {
                    // stock bind_call_argument's is_structure case
                    // (interp.c 2360-2428): per-copy, per-terminal deep
                    // copy src copy k -> parameter copy k.
                    let n = if sr.expand {
                        it.sym_of(sr.base).map_or(1, |e| e.struct_copies.max(1))
                    } else {
                        1
                    };
                    for k in 0..n {
                        let src_copy = if sr.expand { k } else { sr.copy.max(0) };
                        copy_struct_fields(it, sr.template, sr.base, src_copy, param, src_copy);
                    }
                    continue;
                }
                let dest = HalmatOperand { data: param as u16, tag1: 0, qual: QUAL_SYT, tag2: 0 };
                if !it.write_destination(&dest, &arg.val, ins) {
                    bad = true;
                    break;
                }
            }
            if bad || it.h3l.frames.len() >= 64 {
                if !bad {
                    it.fail(ins, "call nesting too deep".into());
                }
                it.h3l.pending = Some(p);
                it.pc = pc0 + 1;
                return;
            }
            it.h3l.pending = Some(p); // XXND closes the bracket after return
            it.h3l.frames.push(CallFrame {
                return_pc: pc0,
                result_vac: if op == OP_FCAL { Some(ins.index) } else { None },
            });
            let target = it.h3l.def_pos[callee] + 1;
            it.pc = target;
            return;
        }
        OP_RTRN => {
            if cnt > 1 {
                it.fail(ins, "RTRN: expected 0 or 1 operands".into());
                it.pc = pc0 + 1;
                return;
            }
            let Some(fr) = it.h3l.frames.pop() else {
                it.fail(ins, "H3lite: RTRN with no active call frame".into());
                it.pc = pc0 + 1;
                return;
            };
            if cnt == 1 {
                if let Some(slot) = fr.result_vac {
                    // VECTOR/MATRIX-valued RETURN (stock RTRN stores the
                    // container into the caller's result VAC, same shape
                    // gate as h3ops2::inline_rtrn 364-372 — outer_struct
                    // `RETURN X.V`, vsum's vector return): SYT class 3/4
                    // with declared shape, or a container-holding VAC.
                    let whole = (o[0].qual == QUAL_SYT
                        && it.sym_of(o[0].data as usize)
                            .map(|s| (s.hal_class == 3 || s.hal_class == 4) && s.shape != SymShape::None)
                            .unwrap_or(false))
                        || (o[0].qual == QUAL_VAC
                            && matches!(
                                it.vac.get(&(o[0].data as usize)),
                                Some(VacSlot::Cont { .. }) | Some(VacSlot::CRef { .. })
                            ))
                        // stock ret_whole_xpt (interp.c 13274-13292,
                        // 172-OUTER.hal `RETURN X.V;`): a QUAL_XPT operand
                        // whose EXTN slot is a struct-ref to a class-4
                        // cols>0 field resolves through the active-copy
                        // per-copy struct_fields shadow (xpt_slot copy<0 =
                        // ambient copy 0, matching current_copy_index
                        // outside any ADLP replay), never the field's
                        // template SYT slot.
                        || (o[0].qual == QUAL_XPT
                            && super::h3ops2::xpt_slot(it, &o[0]).map_or(false, |(_, f, _, _)| {
                                it.sym_of(f).map_or(false, |s| s.hal_class == 4 && s.cols > 0)
                            }));
                    if whole {
                        match it.resolve_container(&o[0], ins) {
                            Ok((els, rows, cols, _)) => {
                                it.store_container_result(slot, els, rows, cols)
                            }
                            Err(()) => {
                                it.pc = pc0 + 1;
                                return;
                            }
                        }
                    } else {
                        let a = rv!(0);
                        it.set_vac(slot, a);
                    }
                }
            }
            it.pc = fr.return_pc + 1;
            return;
        }
        OP_CLOS => {
            // Only reached in-call (exec_one hook guard). $UPDATE marker
            // check duplicated from the exec_data_op CLOS arm because this
            // hook fires before it.
            if cnt == 1
                && o[0].qual == QUAL_SYT
                && it.sym_of(o[0].data as usize).map(|s| s.hal_class) == Some(0x42)
            {
                it.pc = pc0 + 1;
                return;
            }
            let Some(fr) = it.h3l.frames.pop() else {
                it.pc = pc0 + 1;
                return;
            };
            if fr.result_vac.is_some() {
                // USA003090 App. C error #14: fall out of a FUNCTION.
                it.fail(ins, "H3lite: NO RETURN STATEMENT IN FUNCTION".into());
            }
            it.pc = fr.return_pc + 1;
            return;
        }
        _ => {
            it.fail(ins, format!("H3a: opcode 0x{op:03X} not ported"));
        }
    }
    it.pc = pc0 + 1;
}

/// stock whole_vac_container discriminator (interp.c 11646): QUAL_VAC
/// operand whose slot holds a container result.
fn vac_container(it: &Interp, op: &HalmatOperand) -> Option<(Vec<Scalar>, i32, i32, bool)> {
    if op.qual != QUAL_VAC {
        return None;
    }
    match it.vac.get(&(op.data as usize)) {
        Some(VacSlot::Cont { els, rows, cols, is_int })
        | Some(VacSlot::CRef { els, rows, cols, is_int, .. }) => {
            Some((els.clone(), *rows, *cols, *is_int))
        }
        _ => None,
    }
}

// ---- whole-structure call arguments ----

/// Per-terminal whole-structure field copy shared by PCAL binding and
/// XXND ASSIGN writeback (stock bind_call_argument / OP_XXND loops):
/// destination kind is stamped from the field symbol's hal_class
/// (4 VECTOR elements, 6 INTEGER, 1 BOOLEAN/BIT, 5 SCALAR); every other
/// terminal is silently skipped, exactly as in stock.
fn copy_struct_fields(
    it: &mut Interp,
    template: usize,
    src_base: usize,
    src_copy: i32,
    dst_base: usize,
    dst_copy: i32,
) {
    let mut field = it.sym_of(template).map(|t| t.struct_first_field).unwrap_or(-1);
    while field >= 0 {
        let f = field as usize;
        let Some(fsym) = it.sym_of(f).cloned() else { break };
        let src = it
            .struct_fields
            .get(&(src_base, f, src_copy, Vec::new()))
            .cloned()
            .unwrap_or_default();
        let dst = it
            .struct_fields
            .entry((dst_base, f, dst_copy, Vec::new()))
            .or_default();
        match fsym.hal_class {
            4 if fsym.cols > 0 => {
                let c = fsym.cols as usize;
                if dst.elements.len() < c {
                    dst.elements.resize(c, Scalar::zero(false));
                    dst.cols = fsym.cols;
                }
                for (d, s) in dst.elements.iter_mut().zip(src.elements.iter()) {
                    *d = *s;
                }
            }
            6 => {
                dst.entry.kind = SytKind::Int;
                dst.entry.value = src.entry.value;
            }
            1 => {
                dst.entry.kind = SytKind::Bit;
                dst.entry.bit_value = src.entry.bit_value;
            }
            5 => {
                dst.entry.kind = SytKind::Sc;
                dst.entry.scalar = src.entry.scalar;
            }
            _ => {}
        }
        field = fsym.struct_next_field;
    }
}

// ---- stock helpers ----

/// Stock resolve_call_target: an IND CALL LABEL (hal_class 0x45) aliases
/// through sym_ptr to the real procedure symbol.
pub(crate) fn resolve_call_target(it: &Interp, sym: usize) -> usize {
    if let Some(e) = it.sym_of(sym) {
        if e.hal_class == 0x45 && e.sym_ptr > 0 && (e.sym_ptr as usize) < HALMAT_SYT_MAX {
            return e.sym_ptr as usize;
        }
    }
    sym
}

/// Stock resolve_param_syt: formals start at the callee's sym_ptr (or
/// callee+1) and run positionally.
fn resolve_param_syt(it: &Interp, callee_syt: usize, i: usize) -> usize {
    if let Some(e) = it.sym_of(callee_syt) {
        if e.sym_ptr > 0 && (e.sym_ptr as usize) < HALMAT_SYT_MAX {
            return e.sym_ptr as usize + i;
        }
    }
    callee_syt + 1 + i
}