//! Scheduler arms (interp.c 13519-14089) + sched machinery (14184-14535)
//! + swap/close seams. H3c tier, batch sw-151.
use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, QUAL_SYT, QUAL_VAC};

pub(super) fn sched_pick_next(sc: &mut Sched3c) -> i32 {
    let mut best = -1i32;
    for i in 0..sc.task_count {
        let t = &sc.tasks[i];
        if !t.in_use || t.task_state != TaskState::Ready {
            continue;
        }
        if best == -1 || t.priority > sc.tasks[best as usize].priority {
            best = i as i32;
        }
    }
    best
}

fn terminate_free(it: &mut Interp, sc: &mut Sched3c, i: usize) {
    // Sec. 25.1: a terminating process's ON ERROR environment dies with it
    // (error_handlers_unwind(state, task, -1), interp.c 716; sw-155-ops2).
    it.ops2.unwind_task(i as i32);
    sc.tasks[i].task_state = TaskState::Terminated;
    if sc.tasks[i].symbol < HALMAT_SYT_MAX {
        let s = sc.tasks[i].symbol;
        sc.symbol_active_task[s] = -1;
    }
}

pub(super) fn sched_wake_waiting(sc: &mut Sched3c, it: &mut Interp) {
    for i in 0..sc.task_count {
        {
            let t = &sc.tasks[i];
            if !t.in_use || t.task_state != TaskState::Waiting {
                continue;
            }
            // Between-cycles UNTIL-time cancellation (USA003087 Sec. 23.5).
            if t.awaiting_next_cycle
                && t.stop_kind == StopKind::UntilTime
                && t.stop_deadline <= t.wake_deadline
                && sc.virtual_time >= t.stop_deadline
            {
                terminate_free(it, sc, i);
                continue;
            }
        }
        if sc.tasks[i].wake_deadline <= sc.virtual_time {
            sc.tasks[i].task_state = TaskState::Ready;
            sc.tasks[i].awaiting_next_cycle = false;
        }
    }
}

/// reevaluate_live_bit_operand (interp.c 14242): live re-read of an
/// EVENT symbol (PROCESS class = "active while TRUE") or a QUAL_VAC
/// BAND/BOR/BNOT chain node looked up by HALMAT word position.
fn reevaluate_live_bit_operand(it: &mut Interp, sc: &Sched3c, op: &HalmatOperand, out: &mut u32) -> bool {
    if op.qual == QUAL_SYT {
        let syt = op.data as usize;
        if syt >= HALMAT_SYT_MAX {
            fail_here(it, "event expression: SYT index out of range".into());
            return false;
        }
        if let Some(psym) = it.sym_of(syt) {
            if psym.hal_class == PROCESS_SYM_CLASS {
                *out = u32::from(sc.symbol_active_task[syt] != -1);
                return true;
            }
        }
        *out = it.syt[syt].bit_value;
        return true;
    }
    if op.qual == QUAL_VAC {
        // VAC data = raw HALMAT word position: binary search by .index
        // (monotonically non-decreasing across the stream).
        let mut lo = 0usize;
        let mut hi = it.prog.instrs.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if it.prog.instrs[mid].index < op.data as usize {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= it.prog.instrs.len() || it.prog.instrs[lo].index != op.data as usize {
            fail_here(it, format!("event expression: no instruction at word #{}", op.data));
            return false;
        }
        let node = it.prog.instrs[lo].clone();
        if node.opcode == OP_BAND || node.opcode == OP_BOR {
            if node.operand_count != 2 {
                fail_here(it, "event expression: BAND/BOR expected 2 operands".into());
                return false;
            }
            let mut l = 0u32;
            let mut r = 0u32;
            if !reevaluate_live_bit_operand(it, sc, &node.operands[0], &mut l) {
                return false;
            }
            if !reevaluate_live_bit_operand(it, sc, &node.operands[1], &mut r) {
                return false;
            }
            *out = if node.opcode == OP_BAND { l & r } else { l | r };
            return true;
        }
        if node.opcode == OP_BNOT {
            if node.operand_count != 1 {
                fail_here(it, "event expression: BNOT expected 1 operand".into());
                return false;
            }
            let mut v = 0u32;
            if !reevaluate_live_bit_operand(it, sc, &node.operands[0], &mut v) {
                return false;
            }
            *out = !v;
            return true;
        }
        fail_here(it, format!(
            "event expression: unsupported node opcode 0x{:03X} at word #{}",
            node.opcode, node.index
        ));
        return false;
    }
    fail_here(it, format!("event expression: unsupported operand qualifier {}", op.qual));
    false
}

pub(super) fn sched_wake_on_events(it: &mut Interp, sc: &mut Sched3c) {
    for i in 0..sc.task_count {
        if !sc.tasks[i].in_use || sc.tasks[i].task_state != TaskState::WaitingOn {
            continue;
        }
        let op = sc.tasks[i].on_event_op;
        let mut v = 0u32;
        if reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0 {
            sc.tasks[i].task_state = TaskState::Ready;
        }
    }
}

fn has_active_dependents(sc: &Sched3c, parent_task_idx: i32) -> bool {
    (0..sc.task_count).any(|i| {
        let t = &sc.tasks[i];
        t.in_use && t.dependent && t.parent_task == parent_task_idx && t.task_state != TaskState::Terminated
    })
}

pub(super) fn sched_wake_dependents(sc: &mut Sched3c, it: &mut Interp) {
    for i in 0..sc.task_count {
        if !sc.tasks[i].in_use || has_active_dependents(sc, i as i32) {
            continue;
        }
        match sc.tasks[i].task_state {
            TaskState::WaitingForDependents => {
                if sc.tasks[i].is_primal {
                    it.halted = true;
                    it.exit_code = 0;
                } else {
                    terminate_free(it, sc, i);
                }
            }
            TaskState::WaitingForDependentsResume => {
                sc.tasks[i].task_state = TaskState::Ready;
            }
            _ => {}
        }
    }
}

pub(super) fn sched_wake_exclusive(sc: &mut Sched3c, holders: &[i32]) {
    // blocked-at-CALL wake: xxst_exclusive_blocked parks tasks here and
    // they become READY once exclusive_release_returned frees the holder.
    for i in 0..sc.task_count {
        let t = &sc.tasks[i];
        if t.in_use
            && t.task_state == TaskState::WaitingExclusive
            && (t.exclusive_wait_sym as usize) < HALMAT_SYT_MAX
            && holders[t.exclusive_wait_sym as usize] == -1
        {
            sc.tasks[i].task_state = TaskState::Ready;
        }
    }
}

pub(super) fn sched_cancel_dormant_on_events(it: &mut Interp, sc: &mut Sched3c) {
    for i in 0..sc.task_count {
        {
            let t = &sc.tasks[i];
            if !t.in_use || t.task_state != TaskState::Waiting || !t.awaiting_next_cycle {
                continue;
            }
        }
        let op = sc.tasks[i].stop_event_op;
        let kind = sc.tasks[i].stop_kind;
        let mut v = 0u32;
        let cancel = match kind {
            StopKind::WhileBit => !reevaluate_live_bit_operand(it, sc, &op, &mut v) || v == 0,
            StopKind::UntilBit => reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0,
            _ => false,
        };
        if cancel {
            terminate_free(it, sc, i);
        }
    }
}

pub(super) fn sched_advance_to_next_wake(sc: &mut Sched3c, it: &mut Interp) {
    loop {
        let mut any_ready = false;
        let mut any_waiting = false;
        let mut earliest = 0i64;
        for i in 0..sc.task_count {
            if !sc.tasks[i].in_use {
                continue;
            }
            let t = &sc.tasks[i];
            if t.task_state == TaskState::Ready {
                any_ready = true;
                break;
            }
            if t.task_state == TaskState::Waiting {
                let mut cand = t.wake_deadline;
                if t.awaiting_next_cycle && t.stop_kind == StopKind::UntilTime && t.stop_deadline < cand {
                    cand = t.stop_deadline;
                }
                if !any_waiting || cand < earliest {
                    earliest = cand;
                }
                any_waiting = true;
            }
        }
        if any_ready || !any_waiting {
            return;
        }
        if earliest <= sc.virtual_time {
            return;
        }
        sc.virtual_time = earliest;
        sched_wake_waiting(sc, it);
    }
}

/// EXCLUSIVE reservation gate at the CALL's own XXST (interp.c
/// 11282-11299): if ANOTHER process holds the callee, park this task on
/// the instruction (pc stays; sched_wake_exclusive re-READYs it when the
/// reservation frees). Returns true when blocked (instruction NOT
/// executed — no io_pending/call-return state is set up).
pub(super) fn xxst_exclusive_blocked(
    it: &Interp,
    sc: &mut Sched3c,
    ins: &HalmatInstr,
    cur: usize,
) -> bool {
    if ins.opcode != 0x025 || ins.operand_count != 1 || ins.operands[0].qual != QUAL_SYT {
        return false;
    }
    let callee = crate::interp::h3lite::resolve_call_target(it, ins.operands[0].data as usize);
    if callee >= HALMAT_SYT_MAX
        || it
            .sym_of(callee)
            .map_or(true, |e| e.flags & crate::symtab::HALMAT_SYM_FLAG_EXCLUSIVE == 0)
    {
        return false;
    }
    let holder = sc.exclusive_holder[callee];
    if holder == -1 || holder == cur as i32 {
        return false;
    }
    sc.tasks[cur].task_state = TaskState::WaitingExclusive;
    sc.tasks[cur].exclusive_wait_sym = callee as u16;
    true
}

/// EXCLUSIVE acquire right after PCAL/FCAL pushed its return frame
/// (interp.c 12947-12952 / 13020-13024). Detected post-exec: the jump
/// into def_pos+1 whose matching h3lite frame returns to this PCAL's own
/// pc (lower-tier call_stack CALLs have no h3l frame; they never carried
/// EXCLUSIVE state before this seam either — shortcut: upgrade if a deck
/// mixes the stacks).
pub(super) fn pcal_fcal_exclusive_acquire(
    it: &Interp,
    sc: &mut Sched3c,
    ins: &HalmatInstr,
    cur: usize,
    pc0: usize,
) {
    if !matches!(ins.opcode, 0x01D | 0x01E) || it.halted || ins.operand_count != 1 {
        return;
    }
    let callee = crate::interp::h3lite::resolve_call_target(it, ins.operands[0].data as usize);
    if callee >= HALMAT_SYT_MAX
        || it
            .sym_of(callee)
            .map_or(true, |e| e.flags & crate::symtab::HALMAT_SYM_FLAG_EXCLUSIVE == 0)
    {
        return;
    }
    let jumped = matches!(sc.symbol_def_pos.get(callee), Some(&d) if d != NO_TARGET && d + 1 == it.pc);
    if !jumped || it.h3l.last_frame_return_pc() != Some(pc0) {
        return;
    }
    sc.exclusive_holder[callee] = cur as i32;
    let t = &mut sc.tasks[cur];
    if t.excl_held.len() < 64 {
        t.excl_held.push((callee as u16, it.h3l.frame_depth() as u16));
    }
}

/// exclusive_release_returned (interp.c 5529-5541, run once per executed
/// instruction at interp.c 14626): free reservations the current task
/// has returned out of (recorded depth above the current call depth); a
/// reservation is only freed when no shallower hold of the same callee
/// remains (recursive re-entry).
pub(super) fn exclusive_release_returned(sc: &mut Sched3c, cur: usize, depth: usize) {
    let cut = sc.tasks[cur].excl_held.partition_point(|&(_, d)| d as usize <= depth);
    let tail = sc.tasks[cur].excl_held.split_off(cut);
    for (sym, _) in tail {
        if !sc.tasks[cur].excl_held.iter().any(|&(s, _)| s == sym) {
            sc.exclusive_holder[sym as usize] = -1;
        }
    }
}

/// swap_task_context (interp.c 14493): pending WRITE/IO frames, the
/// h3lite CALL-bracket/call-return frames, and AUTOMATIC locals all move
/// with the task (stock saved_io_pending[_stack], saved_call_return_stack,
/// saved_auto — interp.c 14495-14528).
pub(super) fn swap_task_context(it: &mut Interp, sc: &mut Sched3c, old: usize, new: usize) {
    sc.saved_io[old] = (it.io_pending.clone(), it.io_stack.clone());
    let (p, s) = std::mem::take(&mut sc.saved_io[new]);
    it.io_pending = p;
    it.io_stack = s;
    sc.saved_io[new] = (IoFrame::default(), Vec::new());
    it.h3l.swap_call_state(old, new);
    it.swap_automatics(old, new);
}

/// close_current_process (interp.c 4968), cyclic-rearm + dependents
/// branches (call-frame fallthrough-return is H3b). Returns true when it
/// redirected pc (cyclic rearm); caller sets it.pc via `out_pc`.
pub(super) fn close_current_process(it: &mut Interp, sc: &mut Sched3c, out_pc: &mut usize) -> bool {
    let cur = sc.cur;
    if !sc.tasks[cur].is_primal {
        let mut stop = true;
        if sc.tasks[cur].repeat_kind != RepeatKind::None {
            stop = match sc.tasks[cur].stop_kind {
                StopKind::None => false,
                StopKind::UntilTime => sc.virtual_time >= sc.tasks[cur].stop_deadline,
                StopKind::WhileBit => {
                    let op = sc.tasks[cur].stop_event_op;
                    let mut v = 0u32;
                    !reevaluate_live_bit_operand(it, sc, &op, &mut v) || v == 0
                }
                StopKind::UntilBit => {
                    let op = sc.tasks[cur].stop_event_op;
                    let mut v = 0u32;
                    reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0
                }
            };
        }
        if !stop {
            // Rearm jumps this task's own pc back to its body start.
            *out_pc = sc.symbol_def_pos[sc.tasks[cur].symbol] + 1;
            match sc.tasks[cur].repeat_kind {
                RepeatKind::Bare => sc.tasks[cur].task_state = TaskState::Ready,
                RepeatKind::Every => {
                    let iv = sc.tasks[cur].repeat_interval as i64;
                    sc.tasks[cur].every_phase_ref += iv;
                    sc.tasks[cur].wake_deadline = sc.tasks[cur].every_phase_ref;
                    sc.tasks[cur].task_state = TaskState::Waiting;
                    sc.tasks[cur].awaiting_next_cycle = true;
                }
                RepeatKind::After => {
                    let iv = sc.tasks[cur].repeat_interval as i64;
                    sc.tasks[cur].wake_deadline = sc.virtual_time + iv;
                    sc.tasks[cur].task_state = TaskState::Waiting;
                    sc.tasks[cur].awaiting_next_cycle = true;
                }
                RepeatKind::On => sc.tasks[cur].task_state = TaskState::WaitingOn,
                RepeatKind::None => {}
            }
            return true;
        } else if has_active_dependents(sc, cur as i32) {
            sc.tasks[cur].task_state = TaskState::WaitingForDependents;
        } else {
            terminate_free(it, sc, cur);
        }
    } else if has_active_dependents(sc, cur as i32) {
        sc.tasks[cur].task_state = TaskState::WaitingForDependents;
    } else {
        it.halted = true;
        it.exit_code = 0;
    }
    false
}

/// schd_seconds_to_ticks (interp.c 487).
fn schd_seconds_to_ticks(it: &mut Interp, v: &Value, what: &str, want_int32: bool, out: &mut i64) -> bool {
    let seconds = match v {
        Value::Sc(s) => Scalar::to_double(*s),
        Value::Bits(b) => (*b as i32) as f64,
        Value::Int(i) => *i as f64,
        Value::Str(_) => 0.0,
    };
    let rounded = (seconds * TICKS_PER_SECOND).round();
    if !(rounded >= i64::MIN as f64 && rounded <= i64::MAX as f64) {
        fail_here(it, format!(
            "{}: {:.6} seconds overflows a 64-bit tick count at {} ticks/second",
            what, seconds, TICKS_PER_SECOND as i64
        ));
        return false;
    }
    let ticks = rounded as i64;
    if want_int32 && (ticks < i32::MIN as i64 || ticks > i32::MAX as i64) {
        fail_here(it, format!(
            "{}: {:.6} seconds ({} ticks) overflows a 32-bit tick count at {} ticks/second",
            what, seconds, ticks, TICKS_PER_SECOND as i64
        ));
        return false;
    }
    *out = ticks;
    true
}

pub(super) fn op_schd(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count < 1 || ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "SCHD: expected task symbol as first operand".into());
        return;
    }
    let task_sym = ins.operands[0].data as usize;
    if task_sym >= HALMAT_SYT_MAX || sc.symbol_def_pos[task_sym] == NO_TARGET {
        it.fail(ins, format!("SCHEDULE of undefined task (symbol {})", task_sym));
        return;
    }
    let init_kind = ins.tag & 0x3;
    let has_priority = (ins.tag & 0x4) != 0;
    let dependent = (ins.tag & 0x8) != 0;
    let repeat_bits = (ins.tag & 0x30) >> 4;
    let stop_bits = (ins.tag & 0xC0) >> 6;

    let mut at_in_value = 0i64;
    let mut on_event_op = HalmatOperand::default();
    let mut operand_idx = 1usize;
    if init_kind == 1 || init_kind == 2 {
        if operand_idx >= ins.operand_count as usize {
            it.fail(ins, "SCHD: missing AT/IN operand".into());
            return;
        }
        let a = match rv_resolve(it, ins, operand_idx) {
            Some(v) => v,
            None => return,
        };
        if !schd_seconds_to_ticks(it, &a, "SCHD: AT/IN", false, &mut at_in_value) {
            return;
        }
        operand_idx += 1;
    } else if init_kind == 3 {
        if operand_idx >= ins.operand_count as usize
            || (ins.operands[operand_idx].qual != QUAL_SYT && ins.operands[operand_idx].qual != QUAL_VAC)
        {
            it.fail(ins, "SCHD: ON expects a plain EVENT symbol or BAND/BOR/BNOT event-expression operand".into());
            return;
        }
        on_event_op = ins.operands[operand_idx];
        operand_idx += 1;
    }

    let mut priority = 50i32;
    if has_priority {
        if operand_idx >= ins.operand_count as usize {
            it.fail(ins, "SCHD: missing PRIORITY operand".into());
            return;
        }
        let a = match rv_resolve(it, ins, operand_idx) {
            Some(v) => v,
            None => return,
        };
        priority = to_int(&a);
        operand_idx += 1;
    }
    if priority <= 0 || priority >= 255 {
        it.fail(ins, format!("SCHEDULE priority {} out of range 0<P<255 (USA003087 Sec. 13.1-13.3)", priority));
        return;
    }

    let mut repeat_interval = 0i32;
    if repeat_bits == 2 || repeat_bits == 3 {
        if operand_idx >= ins.operand_count as usize {
            it.fail(ins, "SCHD: missing REPEAT EVERY/AFTER operand".into());
            return;
        }
        let a = match rv_resolve(it, ins, operand_idx) {
            Some(v) => v,
            None => return,
        };
        let mut t64 = 0i64;
        if !schd_seconds_to_ticks(it, &a, "SCHD: REPEAT EVERY/AFTER", true, &mut t64) {
            return;
        }
        repeat_interval = t64 as i32;
        operand_idx += 1;
    }

    let mut stop_deadline = 0i64;
    let mut stop_event_op = HalmatOperand::default();
    if stop_bits == 1 {
        if operand_idx >= ins.operand_count as usize {
            it.fail(ins, "SCHD: missing WHILE/UNTIL operand".into());
            return;
        }
        let a = match rv_resolve(it, ins, operand_idx) {
            Some(v) => v,
            None => return,
        };
        if !schd_seconds_to_ticks(it, &a, "SCHD: WHILE/UNTIL <time>", false, &mut stop_deadline) {
            return;
        }
        operand_idx += 1;
    } else if stop_bits == 2 || stop_bits == 3 {
        if operand_idx >= ins.operand_count as usize
            || (ins.operands[operand_idx].qual != QUAL_SYT && ins.operands[operand_idx].qual != QUAL_VAC)
        {
            it.fail(ins, "SCHD: WHILE/UNTIL <bit exp> expects a plain event symbol or BAND/BOR/BNOT event-expression operand".into());
            return;
        }
        stop_event_op = ins.operands[operand_idx];
        operand_idx += 1;
    }
    if operand_idx != ins.operand_count as usize {
        it.fail(ins, format!("SCHD: operand count {} doesn't match tag 0x{:X}'s expected clauses", ins.operand_count, ins.tag));
        return;
    }

    // Self-reschedule from within the task's own body (Sec. 13.4 reading
    // in the SCHD.md comment: rearm in place, no second queue entry).
    if sc.symbol_active_task[task_sym] == sc.cur as i32 && !sc.tasks[sc.cur].is_primal {
        let cur = sc.cur;
        let t = &mut sc.tasks[cur];
        t.priority = priority;
        t.dependent = dependent;
        if repeat_bits != 0 {
            t.repeat_kind = repeat_kind_of(repeat_bits);
            t.repeat_interval = repeat_interval;
        } else if init_kind == 3 {
            t.repeat_kind = RepeatKind::On;
            t.has_on_event = true;
            t.on_event_op = on_event_op;
        } else {
            t.repeat_kind = if init_kind == 0 { RepeatKind::Bare } else { RepeatKind::After };
            t.repeat_interval = if init_kind == 1 {
                (at_in_value - sc.virtual_time).max(0) as i32
            } else {
                at_in_value as i32
            };
        }
        if t.repeat_kind == RepeatKind::Every {
            t.every_phase_ref = sc.virtual_time;
        }
        if stop_bits != 0 {
            t.stop_kind = stop_kind_of(stop_bits);
            t.stop_deadline = stop_deadline;
            t.stop_event_op = stop_event_op;
        } else {
            t.stop_kind = StopKind::None;
        }
        return;
    }
    if sc.symbol_active_task[task_sym] != -1 {
        it.fail(ins, "SCHEDULE: task is already active -- only one process derived from a given task block may be active at any given time (USA003087 Sec. 13.4)".into());
        return;
    }
    if sc.task_count >= MAX_TASKS {
        it.fail(ins, "too many concurrent tasks".into());
        return;
    }
    let idx = sc.task_count;
    sc.task_count += 1;
    {
        let nt = &mut sc.tasks[idx];
        *nt = Task3c::default();
        nt.in_use = true;
        nt.parent_task = sc.cur as i32;
        nt.symbol = task_sym;
        nt.priority = priority;
        nt.saved_pc = sc.symbol_def_pos[task_sym] + 1;
        nt.dependent = dependent;
        nt.repeat_kind = repeat_kind_of(repeat_bits);
        nt.repeat_interval = repeat_interval;
        nt.stop_kind = stop_kind_of(stop_bits);
        nt.stop_deadline = stop_deadline;
        nt.stop_event_op = stop_event_op;
        nt.wake_deadline = sc.virtual_time;
        nt.every_phase_ref = sc.virtual_time;
        match init_kind {
            1 => {
                nt.task_state = TaskState::Waiting;
                nt.wake_deadline = at_in_value;
                nt.every_phase_ref = at_in_value;
            }
            2 => {
                nt.task_state = TaskState::Waiting;
                nt.wake_deadline = sc.virtual_time + at_in_value;
                nt.every_phase_ref = nt.wake_deadline;
            }
            3 => {
                nt.task_state = TaskState::WaitingOn;
                nt.has_on_event = true;
                nt.on_event_op = on_event_op;
            }
            _ => nt.task_state = TaskState::Ready,
        }
    }
    // WHILE <event> initial evaluation (Sec. 24.5 rule 5): an
    // immediately-initiated cyclic WHILE task with a FALSE event is
    // removed without ever executing one cycle.
    if sc.tasks[idx].task_state == TaskState::Ready
        && sc.tasks[idx].repeat_kind != RepeatKind::None
        && sc.tasks[idx].stop_kind == StopKind::WhileBit
    {
        let op = sc.tasks[idx].stop_event_op;
        let mut ev = 0u32;
        if !reevaluate_live_bit_operand(it, sc, &op, &mut ev) || ev == 0 {
            it.ops2.unwind_task(idx as i32);
            sc.tasks[idx].task_state = TaskState::Terminated;
            return;
        }
    }
    sc.symbol_active_task[task_sym] = idx as i32;
}

fn repeat_kind_of(b: u8) -> RepeatKind {
    match b {
        1 => RepeatKind::Bare,
        2 => RepeatKind::Every,
        3 => RepeatKind::After,
        _ => RepeatKind::None,
    }
}

fn stop_kind_of(b: u8) -> StopKind {
    match b {
        1 => StopKind::UntilTime,
        2 => StopKind::WhileBit,
        3 => StopKind::UntilBit,
        _ => StopKind::None,
    }
}

pub(super) fn op_wait(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    let cur = sc.cur;
    if ins.tag == 0 && ins.operand_count == 0 {
        sc.tasks[cur].task_state = TaskState::WaitingForDependentsResume;
        return;
    }
    if ins.tag == 3 && ins.operand_count == 1 {
        if ins.operands[0].qual != QUAL_SYT && ins.operands[0].qual != QUAL_VAC {
            it.fail(ins, "WAIT: FOR expects a plain EVENT symbol or BAND/BOR/BNOT event-expression operand".into());
            return;
        }
        // Sec. 24.6: an already-TRUE event makes the WAIT a no-op.
        let op = ins.operands[0];
        let mut ev_now = 0u32;
        if !reevaluate_live_bit_operand(it, sc, &op, &mut ev_now) {
            return;
        }
        if ev_now != 0 {
            return;
        }
        sc.tasks[cur].task_state = TaskState::WaitingOn;
        sc.tasks[cur].has_on_event = true;
        sc.tasks[cur].on_event_op = op;
        return;
    }
    if ins.operand_count != 1 || (ins.tag != 1 && ins.tag != 2) {
        it.fail(ins, "WAIT: expected 1 operand (interval, UNTIL, or FOR form) or 0 (FOR DEPENDENT)".into());
        return;
    }
    let a = match rv_resolve(it, ins, 0) {
        Some(v) => v,
        None => return,
    };
    let mut ticks = 0i64;
    if !schd_seconds_to_ticks(it, &a, "WAIT", false, &mut ticks) {
        return;
    }
    if ticks < 0 {
        ticks = 0;
    }
    sc.tasks[cur].task_state = TaskState::Waiting;
    sc.tasks[cur].wake_deadline = if ins.tag == 2 { ticks } else { sc.virtual_time + ticks };
}

pub(super) fn op_canc(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count == 0 {
        // Self: graceful — suppress re-arm, finish the current cycle.
        let cur = sc.cur;
        sc.tasks[cur].repeat_kind = RepeatKind::None;
        sc.tasks[cur].stop_kind = StopKind::None;
        sc.tasks[cur].has_on_event = false;
    } else {
        for i in 0..ins.operand_count as usize {
            if ins.operands[i].qual != QUAL_SYT {
                it.fail(ins, "CANC: expected SYT operand".into());
                break;
            }
            let sym = ins.operands[i].data as usize;
            if sym < HALMAT_SYT_MAX && sc.symbol_active_task[sym] != -1 {
                let idx = sc.symbol_active_task[sym] as usize;
                if idx == sc.cur {
                    sc.tasks[idx].repeat_kind = RepeatKind::None;
                    sc.tasks[idx].stop_kind = StopKind::None;
                    sc.tasks[idx].has_on_event = false;
                } else {
                    sc.tasks[idx].repeat_kind = RepeatKind::None;
                    sc.tasks[idx].stop_kind = StopKind::None;
                    sc.tasks[idx].has_on_event = false;
                    it.ops2.unwind_task(idx as i32);
                    sc.tasks[idx].task_state = TaskState::Terminated;
                    sc.symbol_active_task[sym] = -1;
                }
            }
        }
    }
}

pub(super) fn op_sgnl(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count != 1 || ins.operands[0].qual != QUAL_SYT {
        it.fail(ins, "SGNL: expected one SYT operand".into());
        return;
    }
    let sym = ins.operands[0].data as usize;
    if sym >= HALMAT_SYT_MAX {
        it.fail(ins, "SGNL: SYT index out of range".into());
        return;
    }
    let _ = sc;
    // tag 0=SIGNAL/1=SET -> TRUE, 2=RESET -> FALSE (direct BIT write).
    let e = &mut it.syt[sym];
    e.kind = SytKind::Bit;
    e.bit_value = if ins.tag == 2 { 0 } else { 1 };
}

pub(super) fn op_term(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count == 0 {
        it.ops2.unwind_task(sc.cur as i32);
        sc.tasks[sc.cur].task_state = TaskState::Terminated;
        let sym = sc.tasks[sc.cur].symbol;
        if sym < HALMAT_SYT_MAX {
            sc.symbol_active_task[sym] = -1;
        }
    } else {
        for i in 0..ins.operand_count as usize {
            if ins.operands[i].qual != QUAL_SYT {
                it.fail(ins, "TERM: expected SYT operand".into());
                break;
            }
            let sym = ins.operands[i].data as usize;
            if sym < HALMAT_SYT_MAX && sc.symbol_active_task[sym] != -1 {
                let idx = sc.symbol_active_task[sym] as usize;
                it.ops2.unwind_task(idx as i32);
                sc.tasks[idx].task_state = TaskState::Terminated;
                sc.symbol_active_task[sym] = -1;
            }
        }
    }
}

pub(super) fn op_prio(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    if ins.operand_count < 1 || ins.operand_count > 2 {
        it.fail(ins, "PRIO: expected 1 (self) or 2 (named) operands".into());
        return;
    }
    let a = match rv_resolve(it, ins, 0) {
        Some(v) => v,
        None => return,
    };
    let new_priority = to_int(&a);
    if ins.operand_count == 1 {
        sc.tasks[sc.cur].priority = new_priority;
    } else {
        if ins.operands[1].qual != QUAL_SYT {
            it.fail(ins, "PRIO: expected SYT process operand".into());
            return;
        }
        let sym = ins.operands[1].data as usize;
        if sym < HALMAT_SYT_MAX && sc.symbol_active_task[sym] != -1 {
            let idx = sc.symbol_active_task[sym] as usize;
            sc.tasks[idx].priority = new_priority;
        }
    }
}

