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
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_AST, QUAL_SYT, QUAL_VAC};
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
enum DsubRef {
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
    els: HashMap<usize, Vec<Value>>,
    shape: HashMap<usize, (i32, i32)>, // (rows, cols) for 2-D flatten
    refs: HashMap<usize, DsubRef>,
    stri_target: Option<usize>,
    def_pos: Vec<usize>,  // syt -> FDEF/PDEF position
    def_clos: Vec<usize>, // FDEF/PDEF position -> after matching CLOS
    pending: Option<PendingCall>,
    suspended: Vec<Option<PendingCall>>,
    frames: Vec<CallFrame>,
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
        _ => return,
    };
    it.h3l.shape.insert(syt, rc);
}

// ---- resolve / write hooks (interp.rs call sites) ----

/// resolve_operand QUAL_VAC hook: DSUB element refs only.
pub(crate) fn read_ref(it: &Interp, slot: usize) -> Option<Value> {
    match it.h3l.refs.get(&slot)? {
        DsubRef::El(syt, idx) => Some(it.read_container_elem(*syt, *idx)),
        DsubRef::Row { .. } => None, // consumed by the xxar row-capture hook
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
            it.fail(ins, "H3lite: nested CALL brackets not ported".into());
            return true;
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
        let val = match it.resolve_operand(op, ins) {
            Ok(v) => v,
            Err(()) => return true, // fail already recorded
        };
        if let Some(p) = it.h3l.pending.as_mut() {
            p.args.push(CallArg { val, is_assign: op.tag2 != 0, dest: *op });
        }
        return true;
    }
    if op.qual == QUAL_VAC {
        let row = match it.h3l.refs.get(&(op.data as usize)) {
            Some(DsubRef::Row { syt, base, count }) => (*syt, *base, *count),
            _ => return false,
        };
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
        for (i, arg) in p.args.iter().enumerate() {
            if !arg.is_assign {
                continue;
            }
            let param = resolve_param_syt(it, p.target, i);
            if param >= HALMAT_SYT_MAX {
                it.fail(ins, "ASSIGN: parameter SYT out of range".into());
                return true;
            }
            let v = Interp::read_syt(&it.syt[param]).clone();
            if !it.write_destination(&arg.dest, &v, ins) {
                return true;
            }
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
}

// ---- DSUB (deck subset of the stock inline subscript engine) ----

fn dsub(it: &mut Interp, ins: &HalmatInstr) {
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    if cnt < 2 || ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "H3lite: DSUB expects an SYT base with >= 1 subscript".into());
        it.pc = pc0 + 1;
        return;
    }
    // Resolve subscripts first (borrow-safe: results are owned Values).
    let mut subs: [Option<i32>; 2] = [None, None];
    let mut ast_axis = None;
    for i in 0..cnt - 1 {
        let op = &ins.operands[1 + i];
        if op.qual == QUAL_AST {
            ast_axis = Some(i);
            continue;
        }
        match it.resolve_operand(op, ins) {
            Ok(v) => {
                if i < 2 {
                    subs[i] = Some(to_int(&v));
                }
            }
            Err(()) => {
                it.pc = pc0 + 1;
                return;
            }
        }
    }
    let base_syt = ins.operands[0].data as usize;
    ensure(it, base_syt);
    let count = it.syt[base_syt].el_count;
    let rc = it.h3l.shape.get(&base_syt).copied().unwrap_or((0, 0));
    let num = cnt - 1;

    if let Some(axis) = ast_axis {
        // shortcut: '*' partitions are limited to whole-array (num==1) and
        // one-fixed-index slices of a declared 2-D shape; other asterisk
        // forms are unported (loud fail below).
        let fixed = if num == 2 { subs[1 - axis] } else { None };
        if num == 1 {
            it.h3l.refs.insert(ins.index, DsubRef::Row { syt: base_syt, base: 0, count });
        } else if num == 2 && rc.0 > 0 && rc.1 > 0 && fixed.is_some() {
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
                it.h3l.els.insert(key, col);
                it.h3l.refs.insert(ins.index, DsubRef::Row { syt: key, base: 0, count: rc.0 as usize });
            }
        } else {
            it.fail(ins, "H3lite: DSUB '*' subscript form not ported".into());
        }
    } else if num == 1 && subs[0].is_some() {
        // stock (interp.c 7796-7797, 7802) clamps a below-extent subscript
        // to 0 BEFORE the flat offset; only the flat offset wraps (MOD
        // element-count. rem_euclid on the raw value wrapped below-extent.
        // Golden-pinned by test_negwrap1d (variable subscript 0/-1/5).
        let lin = (subs[0].unwrap() - 1).max(0) as i64;
        let idx = if count > 0 { lin.rem_euclid(count as i64) as usize } else { 0 };
        it.h3l.refs.insert(ins.index, DsubRef::El(base_syt, idx));
    } else if num == 2 && rc.0 > 0 && rc.1 > 0 && subs[0].is_some() && subs[1].is_some() {
        // stock (interp.c 7787-7790) clamps EACH dim below-extent to 0 before
        // the row-major r*cols+c flatten; the flat offset then alone wraps via
        // MOD element-count (7802: test_arr2d_wrap above-extent, test_negwrap
        // below-extent clamp).
        let r = (subs[0].unwrap() - 1).max(0);
        let c = (subs[1].unwrap() - 1).max(0);
        let lin = r as i64 * rc.1 as i64 + c as i64;
        let idx = if count > 0 { lin.rem_euclid(count as i64) as usize } else { 0 };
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
                let a = rv!(0);
                if let Some(slot) = fr.result_vac {
                    it.set_vac(slot, a);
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

// ---- stock helpers ----

/// Stock resolve_call_target: an IND CALL LABEL (hal_class 0x45) aliases
/// through sym_ptr to the real procedure symbol.
fn resolve_call_target(it: &Interp, sym: usize) -> usize {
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
