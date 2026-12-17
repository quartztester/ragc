//! sw-155-ops2 row-15 tail: the control/file/misc opcode family
//! (ragc #48 row 15). Child module of `interp` (same seam pattern as
//! `h3c`) so the arms read/write `Interp` state like the stock file-scope
//! statics. Stock source (interp.c line citations per arm in NOTES.md):
//! EXTN 5566, ERSE 5811, ERON 5869, SFST/SFND/SFAR 9953-10000,
//! LFNC 10105, BFNC 10247, FILE 12090, IDEF/ICLS 13029/13039, plus the
//! error-handler helpers (find/register 688/742, arithmetic fixup 1910,
//! io_error_redirect_on_eof 2035) and the ERON-EOF hook in the READ arm.
//! std-only, no unsafe.
//!
//! Selection dispatch is the single arm in exec_data_op; nothing else in
//! this family executes without going through it (h3c's loop delegates to
//! Interp::exec_one for every opcode it does not own).

use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_IMD, QUAL_LIT, QUAL_SYT, QUAL_VAC};

pub const OP_EXTN: u16 = 0x001;
/// HALMAT_STRUCT_PATH_MAX (state.h:196) — mid_path hop capacity.
pub(crate) const HALMAT_STRUCT_PATH_MAX: u32 = 6;
pub const OP_FILE: u16 = 0x022;
pub const OP_ERON: u16 = 0x03C;
pub const OP_ERSE: u16 = 0x03D;
pub const OP_SFST: u16 = 0x045;
pub const OP_SFND: u16 = 0x046;
// OP_SFAR (0x047) is sibling-owned: src/h3ops/shaping.rs, reached through
// the exec_h3ops fallback below this family's dispatch arm.
pub const OP_BFNC: u16 = 0x04A;
pub const OP_LFNC: u16 = 0x04B;
pub const OP_IDEF: u16 = 0x051;
pub const OP_ICLS: u16 = 0x052;

/// HAL_S error groups/members consulted by this family (interp.c 237-290).
const GRP_ARITH: i32 = 4;
const GRP_IO: i32 = 10;
const ERR_IO_EOF: i32 = 5;
const ERR_SQRT_NEG: i32 = 5;
const ERR_EXP_OVERFLOW: i32 = 6;
const ERR_LOG_NONPOS: i32 = 7;
const ERR_SIN_COS_OVERFLOW: i32 = 8;
const ERR_SINH_COSH_OVERFLOW: i32 = 9;
const ERR_ARCSIN_ARCCOS_DOMAIN: i32 = 10;
const ERR_TAN_OVERFLOW: i32 = 11;
const ERR_TAN_SINGULARITY: i32 = 12;
const ERR_INVERSE_SINGULAR: i32 = 27;
const ERR_UNIT_NULL: i32 = 28;
const ERR_LJUST_RJUST_BAD: i32 = 18;
const ERR_ARCCOSH_DOMAIN: i32 = 59;
const ERR_ARCTANH_DOMAIN: i32 = 60;
const MAX_REPRESENTABLE: f64 = 7.2370051459731155e75;
/// HALMAT_TICKS_PER_SECOND (state.h:141) — mirrors h3c's const.
const TICKS_PER_SECOND: f64 = 1_000_000.0;
const PI: f64 = 3.14159265358979323846;

/// halmat_error_action_t (state.h:595).
pub(crate) const ERRACT_SYSTEM: u8 = 0;
pub(crate) const ERRACT_IGNORE: u8 = 1;
pub(crate) const ERRACT_GOTO: u8 = 2;

/// halmat_error_handler_t + owning-task/scope fields (Sec. 25.1 dynamic
/// scoping: scope_depth is the call-stack length at registration, our
/// substitute for stock's per-task call_depth).
#[derive(Clone, Debug)]
pub struct ErrHandler {
    group: i32,
    member: i32,
    action: u8,
    goto_pc: usize,
    has_event_action: bool,
    event_syt: usize,
    event_action: u8, // 0=SIGNAL 1=SET 2=RESET (operand tag2 sub-flag)
    task: i32,
    depth: i32,
}

/// sw-155-ops2 family state (stock state.h statics: error_handlers,
/// last_error_group/member, inline_func_stack, current_task/clock seams).
#[derive(Clone, Debug, Default)]
pub struct Ops2 {
    error_handlers: Vec<ErrHandler>,
    last_error_group: i32,
    last_error_member: i32,
    inline_stack: Vec<usize>,
    // Scheduler mirrors (maintained by h3c's sched_step / swap seam):
    // the stock state->current_task / tasks[cur].priority / virtual_time
    // at the moment the current instruction executes, incl. its own
    // tick cost (stock increments virtual_time before the dispatch switch).
    pub cur_task: i32,
    pub cur_prio: i32,
    pub rt_clock: i64,
    // stock state->fpu: the odd F-register companions leak across RTL
    // calls (hal_fpu.h); MM14's N==2 branch reads/writes f1 (id 51/72).
    pub fpu: crate::hmatrix::FpuState,
}

impl Ops2 {
    fn find(&self, group: i32, member: i32) -> Option<&ErrHandler> {
        let mut exact = None;
        let mut by_group = None;
        let mut all = None;
        for h in &self.error_handlers {
            if h.task != self.cur_task {
                continue; // Sec. 25.1: only this process's own environment
            }
            if h.group == group && h.member == member {
                if exact.map_or(true, |e: &ErrHandler| h.depth > e.depth) {
                    exact = Some(h);
                }
            } else if h.group == group && h.member == -1 {
                if by_group.map_or(true, |e: &ErrHandler| h.depth > e.depth) {
                    by_group = Some(h);
                }
            } else if h.group == -1 {
                if all.map_or(true, |e: &ErrHandler| h.depth > e.depth) {
                    all = Some(h);
                }
            }
        }
        exact.or(by_group).or(all)
    }

    fn register(
        &mut self,
        group: i32,
        member: i32,
        action: u8,
        goto_pc: usize,
        has_event_action: bool,
        event_syt: usize,
        event_action: u8,
        depth: i32,
    ) {
        for h in self.error_handlers.iter_mut() {
            if h.group == group && h.member == member && h.task == self.cur_task && h.depth == depth
            {
                // Sec. 25.2: re-registering the same spec in the same
                // block replaces it ("erasing memory of the previous
                // recovery action"); a shallower same-spec handler is
                // shadowed, not replaced (Sec. 25.1).
                h.action = action;
                h.goto_pc = goto_pc;
                h.has_event_action = has_event_action;
                h.event_syt = event_syt;
                h.event_action = event_action;
                return;
            }
        }
        self.error_handlers.push(ErrHandler {
            group,
            member,
            action,
            goto_pc,
            has_event_action,
            event_syt,
            event_action,
            task: self.cur_task,
            depth,
        });
    }

    /// error_handlers_unwind (interp.c 716) for the current task.
    pub fn unwind_scope(&mut self, keep_max_depth: i32) {
        let task = self.cur_task;
        self.error_handlers
            .retain(|h| !(h.task == task && h.depth > keep_max_depth));
    }

    /// error_handlers_unwind(state, task, -1) at task termination.
    pub fn unwind_task(&mut self, task: i32) {
        self.error_handlers.retain(|h| h.task != task);
    }
}

/// shape_pending (state.h / interp.c SFST/SFAR/SFND 9953-10000): the raw
/// SFAR operand list between SFST...SFND lives in the h3ops-owned store
/// (Interp::h3ops.shape_items); this tier's SFST/SFND bracket it and LFNC
/// consumes it via the helpers below.

/// arithmetic_error_should_apply_fixup (interp.c 1910). true = apply the
/// standard fixup; false = a GOTO handler redirected (pc/branched set).
pub(crate) fn arithmetic_fixup(it: &mut Interp, member: i32) -> bool {
    it.ops2.last_error_group = GRP_ARITH;
    it.ops2.last_error_member = member;
    let h = it.ops2.find(GRP_ARITH, member).cloned();
    if let Some(h) = h {
        if h.has_event_action && h.event_syt < HALMAT_SYT_MAX {
            let e = &mut it.syt[h.event_syt];
            e.kind = SytKind::Bit;
            e.bit_value = if h.event_action == 2 { 0 } else { 1 };
        }
        // Error 27 (INVERSE singular) never reaches a GOTO handler on
        // real hardware (id 46: the OS never dispatches; the compiler's
        // emitted re-check exists for SQRT/UNIT/MDIV/ZEROPOW only).
        if h.action == ERRACT_GOTO && member != ERR_INVERSE_SINGULAR {
            it.pc = h.goto_pc;
            it.branched = true;
            return false;
        }
    }
    true
}

/// io_error_redirect_on_eof (interp.c 2035). true = redirected to a GOTO
/// handler (READ statement abandoned, pc/branched set).
pub(crate) fn io_error_redirect_on_eof(it: &mut Interp) -> bool {
    let h = it.ops2.find(GRP_IO, ERR_IO_EOF).cloned();
    match h {
        Some(h) if h.action == ERRACT_GOTO => {
            it.pc = h.goto_pc;
            it.branched = true;
            true
        }
        _ => false,
    }
}

/// exec_data_op dispatch arm entry for the whole family. Contract mirrors
/// exec_data_op: leave pc untouched for fall-through, set pc + branched
/// to redirect, or fail + advance pc + return false.
pub fn exec(it: &mut Interp, ins: &HalmatInstr) -> bool {
    match ins.opcode {
        OP_EXTN => op_extn(it, ins),
        OP_IDEF => op_idef(it, ins),
        OP_ICLS => op_icls(it, ins),
        OP_FILE => op_file(it, ins),
        OP_ERON => op_eron(it, ins),
        OP_ERSE => op_erse(it, ins),
        OP_SFST => op_sfst(it, ins),
        OP_SFND => op_sfnd(it, ins),
        OP_LFNC => op_lfnc(it, ins),
        OP_BFNC => op_bfnc(it, ins),
        _ => true,
    }
}

fn need(it: &mut Interp, ins: &HalmatInstr, msg: String) -> bool {
    it.fail(ins, msg);
    it.pc = it.pc + 1;
    false
}

// ---- EXTN (interp.c 5566) ------------------------------------------------

fn op_extn(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let cnt = ins.operand_count as usize;
    if cnt < 2 {
        return need(it, ins, "EXTN: expected at least 2 operands".into());
    }
    // More than 2 operands = multi-hop mid-path reference (`STATE2.STATE.
    // ACCEL.V` compiles to EXTN(4) = [STATE2, STATE, ACCEL, V], interp.c
    // 5583-5650): every operand strictly between the base and the final
    // field/template is recorded as a struct_mid_path hop (stock 5646-5650)
    // — field_syt alone cannot disambiguate sibling paths sharing one
    // field symbol (5595-5605). Zero mid hops (2-operand case) is the
    // unchanged pre-sw-163 path: mid empty, identical key/behavior.
    // state.h:196 — stock fails "reference nested too deep" when
    // mid_len (= cnt-2) exceeds the fixed struct_mid_path[] capacity.
    if (cnt - 2) as u32 > HALMAT_STRUCT_PATH_MAX {
        return need(it, ins, "EXTN: reference nested too deep".into());
    }
    for i in 1..cnt {
        if ins.operands[i].qual != QUAL_SYT {
            return need(it, ins, "EXTN: expected a SYT field operand".into());
        }
    }
    let mid: Vec<usize> = ins.operands[1..cnt - 1].iter().map(|o| o.data as usize).collect();
    let base = match ins.operands[0].qual {
        QUAL_SYT => ins.operands[0].data as usize,
        QUAL_VAC => {
            // QUAL_VAC base = a TSUB copy-select result (stock 5634-5642:
            // the explicit copy index overrides the ambient one).
            match it.vac.get(&(ins.operands[0].data as usize)) {
                Some(VacSlot::CopyRef { base, copy }) => {
                    let slot = VacSlot::StructRef {
                        base: *base as usize,
                        field: ins.operands[cnt - 1].data as usize,
                        copy: *copy,
                        mid,
                    };
                    it.vac.insert(ins.index, slot);
                    return true;
                }
                _ => {
                    return need(
                        it,
                        ins,
                        "EXTN: VAC base operand does not reference a TSUB result".into(),
                    );
                }
            }
        }
        _ => {
            return need(it, ins, "EXTN: unsupported base operand qualifier".into());
        }
    };
    let slot = VacSlot::StructRef {
        base,
        field: ins.operands[cnt - 1].data as usize,
        copy: -1, // ambient copy: current_copy_index(); port has copy 0
        mid,
    };
    it.vac.insert(ins.index, slot);
    true
}

/// resolve_xpt_field / STRI-side lookup of an EXTN result's shadow slot.
/// Returns (base, field, copy, mid_path); mid is empty for the ordinary
/// single-hop EXTN(2) form (stock struct_mid_path_len=0, interp.c 5604).
pub(crate) fn xpt_slot(it: &Interp, op: &HalmatOperand) -> Option<(usize, usize, i32, Vec<usize>)> {
    match it.vac.get(&(op.data as usize)) {
        Some(VacSlot::StructRef { base, field, copy, mid }) => {
            Some((*base, *field, if *copy < 0 { 0 } else { *copy }, mid.clone()))
        }
        _ => None,
    }
}

// ---- IDEF / ICLS (interp.c 13029 / 13039) --------------------------------

fn op_idef(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if it.ops2.inline_stack.len() >= 16 {
        it.fail(ins, "inline FUNCTION nesting too deep".into());
        it.pc = it.pc + 1;
        it.exit_code = 1;
        return false;
    }
    it.ops2.inline_stack.push(it.pc);
    true
}

fn op_icls(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if it.ops2.inline_stack.is_empty() {
        return need(it, ins, "ICLS with no active inline FUNCTION".into());
    }
    it.ops2.inline_stack.pop();
    true
}

/// IDEF's result VAC slot for the inline RTRN (RTRN arm in interp.rs
/// consults this; stock prog->instrs[idef_pos].index).
pub(crate) fn inline_return_vac(it: &Interp) -> Option<usize> {
    it.ops2
        .inline_stack
        .last()
        .map(|p| it.prog.instrs[*p].index)
}

/// Inline FUNCTION RTRN (stock 4614): with no active call frame, an RTRN
/// inside an IDEF...ICLS body stores the result into the IDEF's VAC slot
/// and falls through (the inline body just ends, no pc jump). None =
/// not an inline return — caller keeps its own frame semantics. Shared
/// by the exec_data_op RTRN arm and h3lite's exec_one catch-all (which
/// routes every RTRN, so it must yield this shape to the ops2 tier).
pub(crate) fn inline_rtrn(it: &mut Interp, ins: &HalmatInstr) -> Option<bool> {
    let vac_index = inline_return_vac(it)?;
    let pc0 = it.pc;
    let cnt = ins.operand_count as usize;
    let o = &ins.operands;
    if cnt != 1 {
        it.fail(ins, "RTRN: inline FUNCTION requires a return value".into());
        it.pc = pc0 + 1;
        return Some(false);
    }
    let whole = (o[0].qual == QUAL_SYT
        && it.sym_of(o[0].data as usize)
            .map(|s| (s.hal_class == 3 || s.hal_class == 4) && s.shape != SymShape::None)
            .unwrap_or(false))
        || (o[0].qual == QUAL_VAC
            && matches!(
                it.vac.get(&(o[0].data as usize)),
                Some(VacSlot::Cont { .. }) | Some(VacSlot::CRef { .. })
            ));
    if whole {
        let (els, rows, cols, _) = match it.resolve_container(&o[0], ins) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return Some(false);
            }
        };
        it.store_container_result(vac_index, els, rows, cols);
    } else {
        let v = match it.resolve_operand(&o[0], ins) {
            Ok(v) => v,
            Err(()) => {
                it.pc = pc0 + 1;
                return Some(false);
            }
        };
        it.set_vac(vac_index, v);
    }
    Some(true)
}

// ---- FILE (interp.c 12090) -----------------------------------------------

fn op_file(it: &mut Interp, ins: &HalmatInstr) -> bool {
    use std::io::{Read, Seek, SeekFrom, Write};
    if ins.operand_count != 2 {
        return need(it, ins, "FILE: expected 2 operands".into());
    }
    if ins.operands[0].qual != QUAL_LIT {
        return need(it, ins, "FILE: expected a LIT address operand".into());
    }
    if ins.operands[1].qual != QUAL_SYT {
        return need(it, ins, "FILE: only a plain SYT transferred-variable operand is implemented".into());
    }
    let channel = ins.tag as i32;
    let (record_size, path) = match &it.raf {
        Some(r) => (r.0, r.1.clone()),
        None => {
            return need(it, ins, format!("FILE({channel}): channel not mapped (use --raf)"));
        }
    };
    // shortcut: the port attaches ONE --raf file (h3b's set_raf seam),
    // stock keeps a per-channel raf_devices[] table; upgrade when a
    // multi-channel fixture lands.
    let a = match it.resolve_operand(&ins.operands[0], ins) {
        Ok(v) => v,
        Err(()) => {
            it.pc = it.pc + 1;
            return false;
        }
    };
    let record_num = to_int(&a);
    let position = (record_size as i64) * (record_num as i64);
    let var_syt = ins.operands[1].data as usize;
    if var_syt >= HALMAT_SYT_MAX {
        return need(it, ins, "FILE: SYT index out of range".into());
    }
    let is_write = ins.operands[1].tag2 != 0;
    let mut fp = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&path)
    {
        Ok(f) => f,
        Err(_) => {
            return need(
                it,
                ins,
                format!("FILE({channel}): seek to record {record_num} failed"),
            )
        }
    };
    if fp.seek(SeekFrom::Start(position as u64)).is_err() {
        return need(
            it,
            ins,
            format!("FILE({channel}): seek to record {record_num} failed"),
        );
    }
    if is_write {
        let e = &it.syt[var_syt];
        let mut buf = [0u8; 8];
        let nbytes: usize;
        if e.kind == SytKind::Sc {
            nbytes = if e.scalar.double_precision { 8 } else { 4 };
            buf[0..4].copy_from_slice(&e.scalar.msw.to_be_bytes());
            if e.scalar.double_precision {
                buf[4..8].copy_from_slice(&e.scalar.lsw.to_be_bytes());
            }
        } else {
            // Stock: INTEGER writes e->value, every other kind writes 0.
            let v = if e.kind == SytKind::Int { e.value } else { 0 };
            nbytes = 4;
            buf[0..4].copy_from_slice(&v.to_be_bytes());
        }
        if nbytes > record_size as usize {
            return need(it, ins, format!(
                "FILE({channel}): value needs {nbytes} bytes, --raf record size is only {record_size}"
            ));
        }
        if fp.write_all(&buf[..nbytes]).is_err() {
            return need(
                it,
                ins,
                format!("FILE({channel}): write to record {record_num} failed"),
            );
        }
        let _ = fp.flush(); // stock fflush after every FILE write
    } else {
        let e = &it.syt[var_syt];
        let mut as_scalar = e.kind == SytKind::Sc;
        if e.kind == SytKind::Unknown {
            if let Some(vsym) = it.sym_of(var_syt) {
                if vsym.hal_class == 5 {
                    as_scalar = true;
                }
            }
        }
        let want_double = as_scalar && e.scalar.double_precision;
        let nbytes = if as_scalar { if want_double { 8 } else { 4 } } else { 4 };
        if nbytes > record_size as usize {
            return need(it, ins, format!(
                "FILE({channel}): value needs {nbytes} bytes, --raf record size is only {record_size}"
            ));
        }
        let mut buf = [0u8; 8];
        if fp.read_exact(&mut buf[..nbytes]).is_err() {
            return need(it, ins, format!(
                "FILE({channel}): read from record {record_num} failed (short or missing record)"
            ));
        }
        if as_scalar {
            let msw = u32::from_be_bytes(buf[0..4].try_into().unwrap());
            let lsw = if want_double { u32::from_be_bytes(buf[4..8].try_into().unwrap()) } else { 0 };
            let e = &mut it.syt[var_syt];
            e.kind = SytKind::Sc;
            e.scalar = Scalar::from_ibm_words(msw, lsw, want_double);
        } else {
            let v = i32::from_be_bytes(buf[0..4].try_into().unwrap());
            let e = &mut it.syt[var_syt];
            e.kind = SytKind::Int;
            e.value = v;
        }
    }
    true
}

// ---- ERON (interp.c 5869) / ERSE (interp.c 5811) --------------------------

fn op_eron(it: &mut Interp, ins: &HalmatInstr) -> bool {
    if ins.operand_count < 1 {
        return need(it, ins, "ERON: expected at least 1 operand".into());
    }
    let group = if ins.operands[0].data == 255 { -1 } else { ins.operands[0].data as i32 };
    let member = if ins.operands[0].tag1 == 63 { -1 } else { ins.operands[0].tag1 as i32 };
    let depth = it.call_stack.len() as i32; // scope proxy for tasks[cur].call_depth
    match ins.tag {
        0 => {
            // User-statement (GOTO) form: register at pc+1 (the inline
            // handler body's own start) and perform the unconditional
            // skip of that body via the bookkeeping label — stock 5946.
            if ins.operand_count != 2 {
                return need(it, ins, "ERON: expected 2 operands for the user-statement form".into());
            }
            let label = ins.operands[1].data as usize;
            if label >= HALMAT_LABEL_MAX || it.label_pos[label] == NO_TARGET {
                return need(it, ins, format!("ERON: undefined bookkeeping label {}", ins.operands[1].data));
            }
            it.ops2.register(group, member, ERRACT_GOTO, it.pc + 1, false, 0, 0, depth);
            it.pc = it.label_pos[label];
            it.branched = true;
            true
        }
        1 | 2 => {
            // SYSTEM / IGNORE with the optional AND SET/RESET/SIGNAL
            // EVENT operand (tag2 sub-flag 0=SIGNAL 1=SET 2=RESET).
            let mut has_event = false;
            let mut event_syt = 0usize;
            let mut event_action = 0u8;
            if ins.operand_count == 2 {
                if ins.operands[1].qual != QUAL_SYT {
                    return need(it, ins, "ERON: AND SET/RESET/SIGNAL expects a plain EVENT symbol operand".into());
                }
                has_event = true;
                event_syt = ins.operands[1].data as usize;
                event_action = ins.operands[1].tag2;
            }
            let action = if ins.tag == 1 { ERRACT_SYSTEM } else { ERRACT_IGNORE };
            it.ops2.register(group, member, action, 0, has_event, event_syt, event_action, depth);
            true
        }
        3 => {
            // OFF ERROR (Sec. 25.2): register SYSTEM at current scope.
            it.ops2.register(group, member, ERRACT_SYSTEM, 0, false, 0, 0, depth);
            true
        }
        t => need(it, ins, format!("ERON: unrecognized opcode-line tag {t}")),
    }
}

fn op_erse(it: &mut Interp, ins: &HalmatInstr) -> bool {
    // SEND ERROR (Sec. 25.3): dispatch exactly as a real detected error
    // would go through find_error_handler, minus the fixup value.
    // state->send_error_pending has no Rust counterpart (GpcEngineStatus
    // WARNING edge) — deliberately not modeled.
    if ins.operand_count != 1 {
        return need(it, ins, "ERSE: expected 1 operand".into());
    }
    let group = ins.operands[0].data as i32;
    let member = ins.operands[0].tag1 as i32;
    it.ops2.last_error_group = group;
    it.ops2.last_error_member = member;
    let h = it.ops2.find(group, member).cloned();
    if let Some(h) = h {
        if h.has_event_action && h.event_syt < HALMAT_SYT_MAX {
            let e = &mut it.syt[h.event_syt];
            e.kind = SytKind::Bit;
            e.bit_value = if h.event_action == 2 { 0 } else { 1 };
        }
        if h.action == ERRACT_GOTO {
            it.pc = h.goto_pc;
            it.branched = true;
        }
    }
    true
}

// ---- SFST / SFND (interp.c 9953-9960/9998-10000) -------------------------
// The bracket arms drive the h3ops-owned shape_pending store (the SFAR
// arm itself stays sibling-owned in src/h3ops/shaping.rs — single store
// after the ops1/ops2 fold).

fn op_sfst(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let _ = ins; // own operand (nesting level/flow number) is compiler-internal
    it.h3ops.shape_active = true;
    it.h3ops.shape_items.clear();
    true
}

fn op_sfnd(it: &mut Interp, _ins: &HalmatInstr) -> bool {
    it.h3ops.shape_active = false;
    true
}

/// Shared SFST...SFND argument access for the shaping-result opcodes
/// (this tier's LFNC + the sibling SHP family's consumers). Returns the
/// eagerly-resolved per-element buffer when the whole list resolved
/// mid-replay (the LFNC.md per-element-expression shape), else None.
pub(crate) fn shape_single_arg<'a>(it: &'a Interp<'_>) -> Option<&'a HalmatOperand> {
    if it.h3ops.shape_active && it.h3ops.shape_items.len() == 1 {
        Some(&it.h3ops.shape_items[0].op)
    } else {
        None
    }
}

pub(crate) fn shape_replayed(it: &Interp) -> Option<Vec<Scalar>> {
    let items = &it.h3ops.shape_items;
    if items.len() > 1 && items.iter().all(|i| i.resolved.is_some()) {
        Some(items.iter().map(|i| i.resolved.unwrap()).collect())
    } else {
        None
    }
}

// ---- LFNC (interp.c 10105) -------------------------------------------------

fn op_lfnc(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let replayed = shape_replayed(it);
    let els: Vec<Scalar>;
    let rows: i32;
    let cols: i32;
    if let Some(buf) = replayed {
        els = buf;
        rows = 0;
        cols = 0;
    } else {
        if ins.operand_count != 1 || ins.operands[0].qual != QUAL_IMD {
            return need(it, ins, "LFNC: expected 1 IMD operand".into());
        }
        let arg = match shape_single_arg(it) {
            Some(a) => *a,
            None => {
                return need(it, ins, "LFNC: expected exactly one SFAR-captured array argument".into());
            }
        };
        let (e, r, c, _is_int) = match it.resolve_container(&arg, ins) {
            Ok(v) => v,
            Err(()) => {
                it.pc = it.pc + 1;
                return false;
            }
        };
        els = e;
        rows = r;
        cols = c;
    }
    let selector = ins.operands[0].data;
    if selector == 23 {
        // SIZE: array length, not flat element count (array-of-VECTOR).
        let size = if rows > 0 && cols > 0 { rows } else { els.len() as i32 };
        it.vac.insert(ins.index, VacSlot::Int(size));
        return true;
    }
    if els.is_empty() {
        return need(it, ins, "LFNC: empty array argument".into());
    }
    if !(selector == 7 || selector == 8 || selector == 14 || selector == 20) {
        return need(it, ins, format!(
            "LFNC: unknown selector {selector} (expected 7=MAX, 8=MIN, 14=SUM, 20=PROD, or 23=SIZE)"
        ));
    }
    let mut result = if selector == 14 {
        Scalar::zero(false)
    } else if selector == 20 {
        Scalar::from_double(1.0, false)
    } else {
        els[0]
    };
    for e in &els {
        if selector == 14 {
            result = Scalar::add(result, *e);
            continue;
        }
        if selector == 20 {
            result = Scalar::multiply(result, *e);
            continue;
        }
        // MAX/MIN via the sign of ca[i]-result, like stock and the
        // class-7 comparison arms.
        let diff = Scalar::sub(*e, result);
        let is_zero = diff.msw == 0 && diff.lsw == 0;
        let is_negative = (diff.msw >> 31) & 1 != 0;
        if (selector == 7 && !is_zero && !is_negative) || (selector == 8 && !is_zero && is_negative) {
            result = *e;
        }
    }
    it.vac.insert(ins.index, VacSlot::Sc(result));
    true
}

// ---- BFNC (interp.c 10247) -------------------------------------------------

fn op_bfnc(it: &mut Interp, ins: &HalmatInstr) -> bool {
    let sel = ins.tag;
    // Niladic selectors first (no operand, no 1-operand check).
    match sel {
        19 => {
            // PRIO: current task priority, INTEGER.
            it.vac.insert(ins.index, VacSlot::Int(it.ops2.cur_prio));
            return true;
        }
        52 => {
            // RUNTIME: simulated virtual clock in seconds (Sec. 8.2
            // rule 18, double SCALAR). rt_clock mirrors stock's
            // virtual_time INCLUDING the current instruction's own cost
            // (stock adds op_cost_ticks before the dispatch switch).
            let seconds = it.ops2.rt_clock as f64 / TICKS_PER_SECOND;
            it.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double(seconds, true)));
            return true;
        }
        38 | 39 => {
            let v = if sel == 38 { it.ops2.last_error_group } else { it.ops2.last_error_member };
            it.vac.insert(ins.index, VacSlot::Int(v));
            return true;
        }
        18 | 54 => {
            return need(it, ins, format!(
                "BFNC: DATE/CLOCKTIME (selector {sel}) not ported — wall-clock anchor is an integrator seam with no in-crate golden (stock interp.c 10346)"
            ));
        }
        42 | 51 => {
            return need(it, ins, format!(
                "BFNC: RANDOM/RANDOMG (selector {sel}) not ported — needs the bit-exact AP-101S RUNASM/RANDOM.asm generator port"
            ));
        }
        _ => {}
    }
    if ins.operand_count < 1 {
        return need(it, ins, format!("BFNC: expected at least 1 operand (selector {sel})"));
    }
    // Whole-VECTOR/MATRIX selectors resolve their argument themselves.
    let a = if matches!(sel, 3 | 27 | 28 | 49 | 56 | 34) {
        Value::Int(0)
    } else {
        match it.resolve_operand(&ins.operands[0], ins) {
            Ok(v) => v,
            Err(()) => {
                it.pc = it.pc + 1;
                return false;
            }
        }
    };
    let xs = to_scalar(&a);
    let x = Scalar::to_double(xs);
    let dbl = xs.double_precision;
    // Plain-SCALAR arithmetic family: stock computes these "through
    // double via libm" too (interp.c 10474), so the double round-trip
    // matches bit-for-bit; the domain guards + fixups follow USA003090
    // App. C via arithmetic_fixup.
    macro_rules! fixup_or_redirect {
        ($member:expr) => {
            if !arithmetic_fixup(it, $member) {
                return true; // GOTO handler redirected; no result written
            }
        };
    }
    macro_rules! put_sc {
        ($r:expr) => {{
            it.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double($r, dbl)));
            return true;
        }};
    }
    match sel {
        1 => put_sc!(x.abs()),
        2 | 13 => {
            let v = if sel == 2 { x.cos() } else { x.sin() };
            if x.abs() > 823296.0 {
                fixup_or_redirect!(ERR_SIN_COS_OVERFLOW);
                put_sc!(0.70710678118654752);
            }
            put_sc!(v);
        }
        21 | 43 => put_sc!(if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }),
        33 => put_sc!(x.round()),
        29 => put_sc!(x.floor()),
        48 => put_sc!(x.ceil()),
        53 => put_sc!(x.trunc()),
        35 => {
            // ARCCOS (error 10)
            if x > 1.0 {
                fixup_or_redirect!(ERR_ARCSIN_ARCCOS_DOMAIN);
                put_sc!(0.0);
            } else if x < -1.0 {
                fixup_or_redirect!(ERR_ARCSIN_ARCCOS_DOMAIN);
                put_sc!(PI);
            }
            put_sc!(x.acos());
        }
        36 => {
            // ARCSIN (error 10)
            if x > 1.0 {
                fixup_or_redirect!(ERR_ARCSIN_ARCCOS_DOMAIN);
                put_sc!(PI / 2.0);
            } else if x < -1.0 {
                fixup_or_redirect!(ERR_ARCSIN_ARCCOS_DOMAIN);
                put_sc!(-PI / 2.0);
            }
            put_sc!(x.asin());
        }
        37 => put_sc!(x.atan()),
        5 => {
            // EXP: domain guard per stock; in-domain path is a libm
            // shortcut (stock uses the authentic hal_exp_single AP-101S
            // port — last-digit divergence possible; no deck prints it).
            if x > 174.673 {
                fixup_or_redirect!(ERR_EXP_OVERFLOW);
                put_sc!(MAX_REPRESENTABLE);
            }
            if x < -180.218 {
                put_sc!(0.0); // underflow to hex-float zero per EXP.asm
            }
            put_sc!(x.exp());
        }
        6 => {
            // LOG (error 7): stock's fixups are LOG.asm's authentic ones
            // (X'FFFFFFFF' for ARG=0; real algorithm on |ARG| for ARG<0).
            if x <= 0.0 {
                fixup_or_redirect!(ERR_LOG_NONPOS);
                if x == 0.0 {
                    // LOG.asm's own INFINITY constant, single precision.
                    it.vac.insert(ins.index, VacSlot::Sc(Scalar::from_ibm_words(0xFFFF_FFFF, 0, false)));
                    return true;
                }
                let mut absx = xs;
                absx.msw &= 0x7FFF_FFFF;
                let r = Scalar::to_double(absx).ln();
                it.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double(r, dbl)));
                return true;
            }
            put_sc!(x.ln());
        }
        15 => {
            // TAN (errors 11/12): bounds from TAN.asm/DTAN.asm's MAX.
            let sp_limit = 823549.625;
            let dp_limit = 3.537e15;
            if x.abs() > if dbl { dp_limit } else { sp_limit } {
                fixup_or_redirect!(ERR_TAN_OVERFLOW);
                put_sc!(1.0);
            }
            // shortcut: singularity detection via libm (stock computes
            // it genuinely in the AP-101S port); upgrade with a deck
            // case that hits an exact tan() pole.
            let v = x.tan();
            if !v.is_finite() {
                fixup_or_redirect!(ERR_TAN_SINGULARITY);
                put_sc!(MAX_REPRESENTABLE);
            }
            put_sc!(v);
        }
        24 => {
            // SQRT (error 5): ARG<0 fixup re-runs the algorithm on |X|
            // (SQRT.asm's LECR retry). shortcut: libm sqrt instead of
            // the authentic hal_sqrt_single/hal_sqrt_double AP-101S port
            // (single-precision last-digit divergence possible; no
            // flipped deck prints a SQRT result).
            let result: f64;
            if x < 0.0 {
                fixup_or_redirect!(ERR_SQRT_NEG);
                result = x.abs().sqrt();
            } else if x == 0.0 {
                result = 0.0;
            } else {
                result = x.sqrt();
            }
            put_sc!(result);
        }
        17 | 22 => {
            // COSH/SINH (error 9), |x|>175.366 (SINH.asm MAX).
            if x.abs() > 175.366 {
                fixup_or_redirect!(ERR_SINH_COSH_OVERFLOW);
                if sel == 22 {
                    put_sc!(if x < 0.0 { -MAX_REPRESENTABLE } else { MAX_REPRESENTABLE });
                }
                put_sc!(MAX_REPRESENTABLE);
            }
            put_sc!(if sel == 17 { x.cosh() } else { x.sinh() });
        }
        25 => put_sc!(x.tanh()),
        44 => {
            // ARCCOSH (error 59)
            if x < 1.0 {
                fixup_or_redirect!(ERR_ARCCOSH_DOMAIN);
                put_sc!(0.0);
            }
            put_sc!(x.acosh());
        }
        45 => put_sc!(x.asinh()),
        46 => {
            // ARCTANH (error 60): guard is |x|>=1 (stock, per its own note).
            if x.abs() >= 1.0 {
                fixup_or_redirect!(ERR_ARCTANH_DOMAIN);
                put_sc!(0.0);
            }
            put_sc!(x.atanh());
        }
        28 => {
            // ABVAL: inlined dot product + the hal_sqrt_single AP-101S
            // port (vendored hmatrix.rs; stock case 28 interp.c 10870+
            // — "must not shortcut through libm sqrt", id 67 lsb reds;
            // fpu companions leak per id 71). Exact-zero sum bypasses
            // the call: stock 10918-10924 — SQRT.asm's assumed domain.
            let (els, _rows, _cols, _is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            let mut sum = Scalar::zero(false);
            for e in &els {
                sum = Scalar::add(sum, Scalar::multiply(*e, *e));
            }
            let mag = if Scalar::to_double(sum) == 0.0 {
                sum
            } else {
                crate::hmatrix::sqrt_single(sum, &mut it.ops2.fpu)
            };
            it.vac.insert(ins.index, VacSlot::Sc(mag));
            true
        }
        3 => {
            // DET: closed-form 2x2/3x3 + general Gaussian elimination.
            let (els, rows, cols, _is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            if rows <= 0 || cols <= 0 || rows != cols {
                return need(it, ins, "DET: operand is not a square MATRIX".into());
            }
            let dbl_out = els.iter().any(|s| s.double_precision);
            let mut m: Vec<f64> = els.iter().map(|s| Scalar::to_double(*s)).collect();
            let n = rows as usize;
            let mut det = 1.0f64;
            for c in 0..n {
                let mut piv = c;
                for r in c + 1..n {
                    if m[r * n + c].abs() > m[piv * n + c].abs() {
                        piv = r;
                    }
                }
                if m[piv * n + c] == 0.0 {
                    det = 0.0;
                    break;
                }
                if piv != c {
                    for k in 0..n {
                        m.swap(c * n + k, piv * n + k);
                    }
                    det = -det;
                }
                det *= m[c * n + c];
                for r in c + 1..n {
                    let f = m[r * n + c] / m[c * n + c];
                    for k in c..n {
                        let v = m[c * n + k] * f;
                        m[r * n + k] -= v;
                    }
                }
            }
            it.vac.insert(ins.index, VacSlot::Sc(Scalar::from_double(det, dbl_out)));
            true
        }
        34 => {
            // TRACE: diagonal sum.
            let (els, rows, cols, _is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            if rows <= 0 || cols <= 0 || rows != cols {
                return need(it, ins, "TRACE: operand is not a square MATRIX".into());
            }
            let dbl_out = els.iter().any(|s| s.double_precision);
            let mut sum = Scalar::zero(dbl_out);
            for i in 0..rows as usize {
                sum = Scalar::add(sum, els[i * rows as usize + i]);
            }
            it.vac.insert(ins.index, VacSlot::Sc(sum));
            true
        }
        40 => {
            // LENGTH: CHARACTER length -> INTEGER (stock interp.c 10979:
            // strlen of the RV_STRING, stored in the VAC integer slot).
            let Value::Str(s) = &a else {
                return need(it, ins, "LENGTH: operand is not CHARACTER".into());
            };
            it.vac.insert(ins.index, VacSlot::Int(s.len() as i32));
            true
        }
        26 => {
            // TRIM: strip trailing blanks -> CHARACTER (stock interp.c
            // 10985: strlen scan back over b' ', malloc+memcpy prefix).
            let Value::Str(s) = &a else {
                return need(it, ins, "TRIM: operand is not CHARACTER".into());
            };
            let mut len = s.len();
            while len > 0 && s[len - 1] == b' ' {
                len -= 1;
            }
            it.vac.insert(ins.index, VacSlot::St(s[..len].to_vec()));
            true
        }
        31 | 32 => {
            // LJUST/RJUST(α,β): pad/truncate CHARACTER α to length β ->
            // CHARACTER (stock interp.c 11215-11243). β < strlen(α) is
            // App. C error 18: the standard fixup still truncates
            // (LJUST drops the right, RJUST the left).
            if ins.operand_count != 2 {
                return need(it, ins, "LJUST/RJUST: expected 2 operands".into());
            }
            let Value::Str(s) = &a else {
                return need(it, ins, "LJUST/RJUST: first operand must be CHARACTER".into());
            };
            let b2 = match it.resolve_operand(&ins.operands[1], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            let want = to_int(&b2).max(0) as usize;
            if want < s.len() && !arithmetic_fixup(it, ERR_LJUST_RJUST_BAD) {
                return true; // GOTO handler redirected; no result written
            }
            let keep = want.min(s.len());
            let mut out = vec![b' '; want];
            if sel == 31 {
                out[..keep].copy_from_slice(&s[..keep]);
            } else {
                let pad = want - keep;
                out[pad..].copy_from_slice(&s[s.len() - keep..]);
            }
            it.vac.insert(ins.index, VacSlot::St(out));
            true
        }
        27 => {
            // UNIT: normalize -> VECTOR (stock interp.c 10936-10985).
            // Dot sum + the genuine hal_sqrt_single AP-101S port
            // (hmatrix.rs vendored, interp.c 10957-10959 passes
            // &state->fpu — id 71's companion leak); the exact-zero sum
            // bypasses sqrt per stock 10956 (a null-vector sum is OUT of
            // SQRT.asm's assumed domain, would return garbage).
            // Error 28 (null vector): fixup is the input passed through
            // (every component already zero), not an abort.
            let (els, rows, cols, _is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            let mut sum = Scalar::zero(false);
            for e in &els {
                sum = Scalar::add(sum, Scalar::multiply(*e, *e));
            }
            let mag = if Scalar::to_double(sum) == 0.0 {
                0.0
            } else {
                Scalar::to_double(crate::hmatrix::sqrt_single(sum, &mut it.ops2.fpu))
            };
            let mut out = vec![els[0]; els.len()];
            if mag == 0.0 {
                if !arithmetic_fixup(it, ERR_UNIT_NULL) {
                    return true; // GOTO handler redirected; no result
                }
                out.copy_from_slice(&els);
            } else {
                for (o, e) in out.iter_mut().zip(&els) {
                    *o = Scalar::from_double(Scalar::to_double(*e) / mag, false);
                }
            }
            it.vac.insert(ins.index, VacSlot::Cont { els: out, rows, cols, is_int: false });
            true
        }
        49 => {
            // INVERSE: matrix inverse, same algorithm as MINV's M**(-1)
            // (stock interp.c 10998: matrix_invert = vendored
            // RUNASM/MM14SN/S3/DN/D3 port, hmatrix.rs). Singular matrix:
            // App. C error 27 — standard fixup is the IDENTITY matrix
            // (fill_identity_matrix), execution continues unless a GOTO
            // handler is registered (and per id 46 error 27 never GOTOs).
            let (els, rows, cols, _is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            if rows <= 0 || cols <= 0 || rows != cols {
                return need(it, ins, "INVERSE: operand is not a square MATRIX".into());
            }
            let n = rows as usize;
            let out = match crate::hmatrix::matrix_invert(&els, n, &mut it.ops2.fpu) {
                Some(v) => v,
                None => {
                    if !arithmetic_fixup(it, ERR_INVERSE_SINGULAR) {
                        return true;
                    }
                    crate::hmatrix::fill_identity(&els, n)
                }
            };
            it.vac.insert(ins.index, VacSlot::Cont { els: out, rows, cols, is_int: false });
            true
        }
        56 => {
            // TRANSPOSE: matrix transpose -> MATRIX (stock interp.c
            // 11017: result[c*rows + r] = ca[r*cols + c], stored as
            // (cols x rows)).
            let (els, rows, cols, is_int) = match it.resolve_container(&ins.operands[0], ins) {
                Ok(v) => v,
                Err(()) => {
                    it.pc = it.pc + 1;
                    return false;
                }
            };
            if rows <= 0 || cols <= 0 {
                return need(it, ins, "TRANSPOSE: operand is not a MATRIX".into());
            }
            let mut out = vec![els[0]; (rows * cols) as usize];
            for r in 0..rows as usize {
                for c in 0..cols as usize {
                    out[c * rows as usize + r] = els[r * cols as usize + c];
                }
            }
            it.vac.insert(ins.index, VacSlot::Cont { els: out, rows: cols, cols: rows, is_int });
            true
        }
        t => need(it, ins, format!("BFNC: selector {t} not ported (class-0/BFNC.md selector table; sw-155-ops2 covers the scalar/niladic families)")),
    }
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

    fn ins(opcode: u16, tag: u8, ops: &[(u8, u16)]) -> HalmatInstr {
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

    fn fresh() -> Interp<'static> {
        // Safety of 'static: Interp::new only borrows the program during
        // the call, but the struct keeps the reference; leak one per test.
        let p: &'static HalmatProgram = Box::leak(Box::new(prog(4)));
        Interp::new(p, None, None)
    }

    #[test]
    fn dispatch_owns_every_arm() {
        // Every family arm must be OWNED by h3ops2::exec: deleting a match
        // arm drops the opcode into `_ => true` (silent no-op), which each
        // observable-effect pin below kills even while some decks stay
        // DEFERRED (mirrors h3ops::tests::dispatch_table_covers_every_arm).
        let mut it = fresh();
        it.pc = 0;
        assert!(exec(&mut it, &ins(OP_SFST, 0, &[])), "SFST arm missing");
        assert!(it.h3ops.shape_active, "SFST arm inert");
        // Stock re-entry clears a stale shape_pending (SFST inside SFST);
        // killing this with a leftover item only shows on bracket re-entry.
        it.h3ops.shape_items
            .push(crate::interp::h3ops::ShapeItem { op: ins(OP_NOP, 0, &[(0, 0)]).operands[0], resolved: None });
        assert!(exec(&mut it, &ins(OP_SFST, 0, &[])), "SFST re-entry");
        assert!(it.h3ops.shape_items.is_empty(), "SFST re-entry must clear shape_items");
        assert!(exec(&mut it, &ins(OP_SFND, 0, &[])), "SFND arm missing");
        assert!(!it.h3ops.shape_active, "SFND arm inert");
        assert!(exec(&mut it, &ins(OP_IDEF, 0, &[])), "IDEF arm missing");
        assert_eq!(it.ops2.inline_stack.len(), 1, "IDEF arm inert");
        assert!(exec(&mut it, &ins(OP_ICLS, 0, &[])), "ICLS arm missing");
        assert!(it.ops2.inline_stack.is_empty(), "ICLS arm inert");
        // EXTN: garbage fails loudly, 2-operand SYT form stores StructRef.
        assert!(!exec(&mut it, &ins(OP_EXTN, 0, &[])), "EXTN arm missing/silent");
        assert!(exec(&mut it, &ins(OP_EXTN, 0, &[(QUAL_SYT, 5), (QUAL_SYT, 6)])), "EXTN");
        assert!(matches!(it.vac.get(&0), Some(VacSlot::StructRef { base: 5, field: 6, copy: -1, mid: _ })));
        // Fail-loudly arms: a silent `_ => true` fallback trips these.
        for (op, ops) in [
            (OP_ERON, vec![]),
            (OP_ERSE, vec![]),
            (OP_FILE, vec![]),
        ] {
            it.stderr_bytes.clear();
            assert!(!exec(&mut it, &ins(op, 0, &ops)), "{op:#05X} must fail loudly");
        }
        it.stderr_bytes.clear();
        assert!(!exec(&mut it, &ins(OP_LFNC, 0, &[(QUAL_IMD, 23)])), "LFNC must fail without bracket");
        assert!(!exec(&mut it, &ins(OP_BFNC, 200, &[(QUAL_IMD, 0)])), "BFNC selector 200 must fail loudly");
    }

    #[test]
    fn extn_consumes_tsub_copyref() {
        // ops1/ops2 seam: TSUB's CopyRef base becomes a StructRef with
        // the EXPLICIT copy index (stock 5634-5642).
        let mut it = fresh();
        it.vac.insert(3, VacSlot::CopyRef { base: 7, copy: 1 });
        assert!(exec(&mut it, &ins(OP_EXTN, 0, &[(QUAL_VAC, 3), (QUAL_SYT, 6)])));
        assert!(
            matches!(it.vac.get(&0), Some(VacSlot::StructRef { base: 7, field: 6, copy: 1, mid: _ })),
            "copy-ref base must carry the explicit copy, got {:?}",
            it.vac.get(&0)
        );
        // Non-copy-ref VAC base fails loudly (stock 5638).
        let mut it2 = fresh();
        it2.vac.insert(3, VacSlot::Int(5));
        assert!(!exec(&mut it2, &ins(OP_EXTN, 0, &[(QUAL_VAC, 3), (QUAL_SYT, 6)])));
    }

    #[test]
    fn bfnc_trim_and_length() {
        // BFNC 26=TRIM / 40=LENGTH (class-0/BFNC.md; stock interp.c
        // 10979/10985). Deck kill is reformat_csz's job only once the
        // DSUB-QUAL_CSZ wall lands; this pin keeps both arms live today
        // (and kills the h_o2_trim_* / h_o2_len_* mutants regardless).
        let mut it = fresh();
        it.vac.insert(3, VacSlot::St(b"PHI    ".to_vec()));
        assert!(exec(&mut it, &ins(OP_BFNC, 40, &[(QUAL_VAC, 3)])), "LENGTH arm");
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(7))),
                "LENGTH must be strlen, got {:?}", it.vac.get(&0));
        assert!(exec(&mut it, &ins(OP_BFNC, 26, &[(QUAL_VAC, 3)])), "TRIM arm");
        assert!(matches!(it.vac.get(&0), Some(VacSlot::St(s)) if s == b"PHI"),
                "TRIM must strip trailing blanks, got {:?}", it.vac.get(&0));
        it.vac.insert(3, VacSlot::St(b"   ".to_vec()));
        assert!(exec(&mut it, &ins(OP_BFNC, 26, &[(QUAL_VAC, 3)])));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::St(s)) if s.is_empty()),
                "all-blank TRIM must be empty, got {:?}", it.vac.get(&0));
        // Non-CHARACTER operand fails loudly (stock fail(), interp.c 10980/10986).
        let mut it2 = fresh();
        it2.vac.insert(3, VacSlot::Int(5));
        assert!(!exec(&mut it2, &ins(OP_BFNC, 26, &[(QUAL_VAC, 3)])), "TRIM non-CHAR");
        it2.stderr_bytes.clear();
        assert!(!exec(&mut it2, &ins(OP_BFNC, 40, &[(QUAL_VAC, 3)])), "LENGTH non-CHAR");
    }

    #[test]
    fn inline_rtrn_stores_into_idef_vac() {
        // IDEF at instr 0 (index 0): the inline RTRN result lands in VAC 0
        // and pc does NOT move (falls through, stock 4614).
        let mut it = fresh();
        assert!(exec(&mut it, &ins(OP_IDEF, 0, &[])));
        it.syt[2].kind = SytKind::Int;
        it.syt[2].value = 12;
        let pc0 = it.pc;
        assert_eq!(inline_rtrn(&mut it, &ins(0x032, 0, &[(QUAL_SYT, 2)])), Some(true));
        assert!(matches!(it.vac.get(&0), Some(VacSlot::Int(12))), "{:?}", it.vac.get(&0));
        assert_eq!(it.pc, pc0, "inline return must fall through");
        // Outside an inline body it is not our RTRN (caller keeps its own).
        let mut it2 = fresh();
        assert_eq!(inline_rtrn(&mut it2, &ins(0x032, 0, &[(QUAL_SYT, 2)])), None);
    }

    #[test]
    fn interp_union_routes_every_arm() {
        // The INTERP-level union must route ALL 10 family arms here; a
        // dropped union line sends the opcode to the exec_h3ops fallback
        // and the verbatim "H3b: opcode ... not ported" fail (no live
        // deck replays SFST/SFND/ERSE byte-green yet, so decks cannot
        // catch that routing hole — this pin does). FRESH Interp per arm:
        // a loud-fail arm halts, and a halted interp would mask every
        // later arm (that masking is exactly how union_erse first
        // survived the sweep).
        for (op, ops) in [
            (OP_SFST, vec![]),
            (OP_SFND, vec![]),
            (OP_IDEF, vec![]),
            (OP_ICLS, vec![]),
            (OP_EXTN, vec![]),
            (OP_ERON, vec![]),
            (OP_ERSE, vec![]),
            (OP_FILE, vec![]),
            (OP_LFNC, vec![(QUAL_IMD, 23)]),
            (OP_BFNC, vec![(QUAL_IMD, 0)]),
        ] {
            let mut it = fresh();
            it.stderr_bytes.clear();
            it.exec_h3b(&ins(op, 0, &ops));
            let err = String::from_utf8_lossy(&it.stderr_bytes).into_owned();
            assert!(!err.contains("H3b: opcode"), "op {op:#05X} fell through the INTERP union: {err}");
        }
    }
    #[test]
    fn find_respects_task_scope() {
        // Sec. 25.1: another process's error environment must not answer.
        let mut it = fresh();
        it.ops2.cur_task = 1;
        it.ops2.register(4, -1, 1, 0, false, 0, 0, 0);
        it.ops2.cur_task = 0;
        assert!(it.ops2.find(4, -1).is_none(), "find must filter by cur_task");
        it.ops2.cur_task = 1;
        assert!(it.ops2.find(4, -1).is_some(), "own-task handler must resolve");
    }

    #[test]
    fn eron_goto_body_starts_at_next_instruction() {
        // The GOTO form registers the handler body at pc+1 (stock 5946)
        // and then skips it via the bookkeeping label.
        let mut it = fresh();
        it.pc = 0;
        it.label_pos[3] = 60;
        assert!(exec(
            &mut it,
            &ins(OP_ERON, 0, &[(QUAL_IMD, 4), (QUAL_IMD, 3)])
        ));
        assert_eq!(it.pc, 60, "ERON GOTO must branch via the label");
        assert!(it.branched);
        let h = it.ops2.error_handlers.last().expect("handler registered");
        assert_eq!(h.goto_pc, 1, "GOTO body must start at pc+1");
        assert_eq!(h.action, ERRACT_GOTO);
    }

    #[test]
fn file_seek_is_record_num_times_record_size() {
        // stock FILE: position = record_size * record_num (no off-by-one).
        let dir = std::env::temp_dir().join(format!("h3ops2-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("raf.bin");
        let _ = std::fs::remove_file(&path);
        let lits: &'static crate::literal::HalmatLiteralTable = Box::leak(Box::new(
            crate::literal::HalmatLiteralTable {
                entries: vec![crate::literal::HalmatLiteral {
                    kind: crate::literal::LitType::Bit,
                    bits: 2, // -> record 2
                    ..Default::default()
                }],
            },
        ));
        let p: &'static HalmatProgram = Box::leak(Box::new(prog(4)));
        let mut it = Interp::new(p, Some(lits), None);
        it.pc = 0;
        it.set_raf(4, &path);
        let mut fi = ins(OP_FILE, 0, &[(QUAL_LIT, 0), (QUAL_SYT, 1)]);
        fi.operands[1].tag2 = 1; // write form
        assert!(exec(&mut it, &fi), "stderr={}", String::from_utf8_lossy(&it.stderr_bytes));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4 * 2 + 4, "record 2 @ recsize 4 must land at byte 8");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phantom_vac_read_fails_loud() {
        // resolve_operand's QUAL_VAC None arm is a lost-store guard
        // (sw-170), not a silent zero: stock's is_container arm calls the
        // silent-zero fallback the bug class ("silently reading whatever
        // stale ... integer happened to hold ... no error at all",
        // interp.c 1072-1083). Kill owner of mutant h3l_hook_phantom_silent.
        let mut it = fresh();
        let op = HalmatOperand { qual: QUAL_VAC, tag1: 0, tag2: 0, data: 9 };
        let r = it.resolve_operand(&op, &ins(OP_NOP, 0, &[]));
        assert!(r.is_err(), "phantom VAC read must fail, not guess 0");
        assert!(!it.stderr_bytes.is_empty(), "phantom VAC fail must be recorded");
    }
}
