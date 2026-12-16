//! H3c tier: opcode classes 7-8 + the scheduler/pacing tier of the
//! yaHALMAT2 interpreter (ragc #48 row 15, batch sw-151). Source: stock
//! interp.c 13519-14089 (SCHD/WAIT/CANC/SGNL/TERM/PRIO), 14184-15055
//! (sched machinery + interp_step/run loop), 5181-5503 (op_cost_ticks),
//! 6441-6486 + 8397-8421 (class-7 CAND/COR/CNOT + MEQU/MNEQ/VEQU/VNEQ),
//! 5727-5811 + 8421-8799 (class-8 STRI/SLRI/ELRI/ETRI/BINT/MINT/VINT/
//! NINT/TINT, xint_offset_run, tint_locate_slot). std-only, no unsafe.
//!
//! Hangs as a CHILD module of `interp` (wired by the BEGIN/END H3C WIRING
//! block in interp.rs) so the ports read/write `Interp` state exactly like
//! the stock file-scope statics do. `run()`/`sched3c_run()` is the tier
//! entry; `Interp::run()` delegates here when the program contains SCHD.
//!
//! H3b-reroute NOTES (private copies consumed while H3b lands in src/h3b/,
//! switch to the shared H3b versions at merge-queue-7, per H3-PLAN SS3):
//!  - close_current_process (4968, cyclic-rearm/dependents branches here;
//!    call-frame fallthrough-return is H3b's)
//!  - resolve_container/ensure_container side store (Sched3c::containers)
//!    RESOLVED at sw-154 merge: h3c INITIAL arms now write Interp's real
//!    SYT container store (Interp::init_container_elem/container_scalars)
//!  - whole-STRUCTURE STRI XPT form + find_or_create_struct_field shadow
//!    slots: structures are H3b (EXTN/TSUB)
//!  - exclusive-procedure CALL blocking (PCAL/FCAL XXST check) and
//!    AUTOMATIC-locals swap_task_context: procedures are H3b
//!  - ERON/ERSE handler table + arithmetic_error_should_apply_fixup:
//!    H3a-owned; eron_event/on_error_scope_task fixtures need them
//!  - arrayed-paragraph replay (ADLP/SLRI, H3a TODO) gates the uniform-
//!    INITIAL forms of the 78-group fixtures
//!  - wall-clock pacing (monotonic_seconds/sleep_seconds/run_burst,
//!    interp.c 14650-15055): no CLI binary yet; sched3c_run runs unpaced
//!    (virtual-time-only, byte-identical; --time-scale is a pure sleep
//!    divisor and never changes goldens). Clock seam inputs are probe
//!    args (virtual_time), never wall-clock.

use super::*;
use crate::halmat::{HalmatInstr, HalmatOperand, HalmatProgram, QUAL_IMD, QUAL_LIT, QUAL_OFF, QUAL_SYT};
use crate::symtab::SymShape;
use std::collections::HashMap;

pub mod compare;
pub mod init_bits;
pub mod scheduler;
use compare::{op_container_eq, op_logical};
use init_bits::{op_bint, op_mint_vint, op_nint, op_stri, op_tint, xint_offset_run};
use scheduler::{
    close_current_process, exclusive_release_returned, op_canc, op_prio, op_schd, op_sgnl,
    op_term, op_wait, pcal_fcal_exclusive_acquire, sched_advance_to_next_wake,
    sched_cancel_dormant_on_events, sched_pick_next, sched_wake_dependents, sched_wake_on_events,
    sched_wake_exclusive, sched_wake_waiting, swap_task_context, xxst_exclusive_blocked,
};

/// fail() at the instruction the scheduler loop is currently executing
/// (stock fail() has no instruction argument either).
fn fail_here(it: &mut Interp, msg: String) {
    let ins = it.prog.instrs.get(it.pc).cloned().unwrap_or_else(|| dummy_ins(it.pc));
    it.fail(&ins, msg);
}

// Combined class:opcode codes for ops not already const'd in interp.rs.
const OP_TDEF: u16 = 0x02A;

const OP_FDEF: u16 = 0x02C;

const OP_PDEF: u16 = 0x02D;

const OP_CAND: u16 = 0x7E2;

const OP_COR: u16 = 0x7E3;

const OP_CNOT: u16 = 0x7E4;

const OP_MNEQ: u16 = 0x765;

const OP_MEQU: u16 = 0x766;

const OP_VNEQ: u16 = 0x785;

const OP_VEQU: u16 = 0x786;

const OP_STRI: u16 = 0x801;

const OP_SLRI: u16 = 0x802;

const OP_ELRI: u16 = 0x803;

const OP_ETRI: u16 = 0x804;

const OP_BINT: u16 = 0x821;

const OP_MINT: u16 = 0x861;

const OP_VINT: u16 = 0x881;

const OP_NINT: u16 = 0x8E1;

const OP_TINT: u16 = 0x8E2;

pub const OP_SCHD: u16 = 0x039;

const OP_WAIT: u16 = 0x034;

const OP_CANC: u16 = 0x036;

const OP_SGNL: u16 = 0x035;

const OP_TERM: u16 = 0x037;

const OP_PRIO: u16 = 0x038;

const OP_BAND: u16 = 0x102;

const OP_BOR: u16 = 0x103;

const OP_BNOT: u16 = 0x104;

/// HALMAT_TICKS_PER_SECOND (state.h:141).
const TICKS_PER_SECOND: f64 = 1_000_000.0;

const MAX_TASKS: usize = 32;

const PROCESS_SYM_CLASS: u8 = 0x48;

const STATEMENT_LABEL_CLASS: u8 = 0x42;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TaskState {
    Ready,
    Waiting,
    WaitingOn,
    WaitingForDependents,
    WaitingForDependentsResume,
    WaitingExclusive,
    Terminated,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RepeatKind {
    None,
    Bare,
    Every,
    After,
    On,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StopKind {
    None,
    UntilTime,
    WhileBit,
    UntilBit,
}

/// halmat_task_t (state.h:712). call_depth/excl_held exist for the H3b
/// procedure seam; nothing in this tier's scope mutates call_depth.
#[derive(Clone, Debug)]
pub struct Task3c {
    in_use: bool,
    is_primal: bool,
    symbol: usize,
    parent_task: i32,
    priority: i32,
    task_state: TaskState,
    saved_pc: usize,
    wake_deadline: i64,
    every_phase_ref: i64,
    dependent: bool,
    has_on_event: bool,
    on_event_op: HalmatOperand,
    exclusive_wait_sym: u16,
    // EXCLUSIVE reservations held by this task: (callee SYT, call depth
    // at acquire) — stock halmat_task_t.excl_held (USA003087 Sec. 27.2).
    excl_held: Vec<(u16, u16)>,
    #[allow(dead_code)] // H3b procedure seam, as excl_held
    call_depth: i32,
    awaiting_next_cycle: bool,
    repeat_kind: RepeatKind,
    repeat_interval: i32,
    stop_kind: StopKind,
    stop_deadline: i64,
    stop_event_op: HalmatOperand,
}

impl Default for Task3c {
    fn default() -> Self {
        Task3c {
            in_use: false,
            is_primal: false,
            symbol: 0,
            parent_task: -1,
            priority: 50,
            task_state: TaskState::Ready,
            saved_pc: 0,
            wake_deadline: 0,
            every_phase_ref: 0,
            dependent: false,
            has_on_event: false,
            on_event_op: HalmatOperand::default(),
            exclusive_wait_sym: 0,
            excl_held: Vec::new(),
            call_depth: 0,
            awaiting_next_cycle: false,
            repeat_kind: RepeatKind::None,
            repeat_interval: 0,
            stop_kind: StopKind::None,
            stop_deadline: 0,
            stop_event_op: HalmatOperand::default(),
        }
    }
}

/// Scheduler + class-8 side state: the fields H3c would add to `Interp`
/// at merge (see INTEGRATION item 6). Container storage is a side store
/// pending the H3b container engine (INTEGRATION item 7).
pub struct Sched3c {
    tasks: Vec<Task3c>,
    pub cur: usize,
    task_count: usize,
    symbol_active_task: Vec<i32>,
    symbol_def_pos: Vec<usize>,
    def_clos_target: Vec<usize>,
    pub virtual_time: i64,
    stri_target_syt: i32,
    stri_target_template_syt: i32,
    exclusive_holder: Vec<i32>,
    name_targets: HashMap<usize, u16>,
    // struct_fields relocated to Interp::struct_fields (sw-155-ops2).
    saved_io: Vec<(IoFrame, Vec<IoFrame>)>,
}

impl Sched3c {
    /// interp_init's task table + precompute_subprograms (FDEF/TDEF/PDEF
    /// -> symbol_def_pos; def_clos_target omitted: call frames are H3b).
    pub fn new(prog: &HalmatProgram) -> Self {
        let n = prog.instrs.len();
        let mut sc = Sched3c {
            tasks: (0..MAX_TASKS).map(|_| Task3c::default()).collect(),
            cur: 0,
            task_count: 1,
            symbol_active_task: vec![-1; HALMAT_SYT_MAX],
            symbol_def_pos: vec![NO_TARGET; HALMAT_SYT_MAX],
            def_clos_target: vec![NO_TARGET; prog.instrs.len()],
            virtual_time: 0,
            stri_target_syt: -1,
            stri_target_template_syt: -1,
            exclusive_holder: vec![-1; HALMAT_SYT_MAX],
            name_targets: HashMap::new(),

            saved_io: (0..MAX_TASKS).map(|_| (IoFrame::default(), Vec::new())).collect(),
        };
        // tasks[0] = primal (interp_init): READY, priority 50, pc 0.
        let p = &mut sc.tasks[0];
        p.in_use = true;
        p.is_primal = true;
        p.priority = 50;
        p.task_state = TaskState::Ready;
        // precompute_subprograms (stock 3311): definitions map to the
        // instruction after their symbol-matched CLOS; TDEF/FDEF/PDEF skip
        // their whole body on fall-through (bodies entered only via SCHD's
        // def_pos+1 jump / H3b CALL).
        for i in 0..n {
            let ins = &prog.instrs[i];
            if (ins.opcode == OP_FDEF || ins.opcode == OP_TDEF || ins.opcode == OP_PDEF)
                && ins.operand_count == 1
            {
                let sym = ins.operands[0].data as usize;
                if sym < HALMAT_SYT_MAX {
                    sc.symbol_def_pos[sym] = i;
                }
            } else if ins.opcode == OP_CLOS && ins.operand_count == 1 {
                let sym = ins.operands[0].data as usize;
                if sym < HALMAT_SYT_MAX && sc.symbol_def_pos[sym] != NO_TARGET {
                    sc.def_clos_target[sc.symbol_def_pos[sym]] = i + 1;
                }
            }
        }
        sc
        }
}

fn op_cost_h3c(it: &Interp, ins: &HalmatInstr) -> i64 {
    #[allow(clippy::unnecessary_lazy_evaluations)]
    match ins.opcode {
        OP_SMRK | OP_PXRC | OP_NOP | OP_XREC | OP_WRIT | OP_XXND | 0x019 /*DSUB*/
        | OP_EDCL | OP_SINT | OP_IINT | OP_IMRK | OP_IFHD | OP_LBL | OP_ECAS | OP_CLBL
        | OP_DSMP | OP_ESMP | 0x01B /*TSUB*/ | 0x001 /*EXTN*/ | OP_DTST | 0x01F /*READ*/
        | 0x020 /*RDAL*/ | 0x01A /*IDLP*/ | 0x051 /*IDEF*/ | 0x052 /*ICLS*/
        | 0x059 /*PMHD*/ | 0x05A /*PMAR*/ | 0x05B /*PMIN*/ | 0x045 /*SFST*/ | 0x046 /*SFND*/
        | 0x047 /*SFAR*/ | OP_STRI | OP_SLRI | OP_ELRI | OP_ETRI | OP_BINT | OP_CINT
        | OP_MINT | OP_VINT | OP_NINT | OP_TINT | OP_DFOR => return 0,
        _ => {}
    }
    match ins.opcode {
        OP_EFOR => 1,
        OP_CLOS => 4,
        0x501 /*SASN*/ => 9,
        OP_IASN => 5,
        0x101 /*BASN*/ => 2,
        0x201 /*CASN*/ => 13,
        0x401 /*VASN*/ => 7,
        0x301 /*MASN*/ => 29,
        OP_SADD => 1,
        OP_IADD => 1,
        0x01E /*FCAL*/ => 6,
        0x04B /*LFNC*/ => 3,
        0x01D /*PCAL*/ => 5,
        0x032 /*RTRN*/ => 2,
        OP_CTST => 2,
        OP_XXST => {
            if ins.operand_count >= 1 && ins.operands[0].qual == QUAL_IMD {
                if (ins.operands[0].data as i16) == 2 {
                    40
                } else {
                    0
                }
            } else {
                60
            }
        }
        OP_XXAR => {
            // io_pending.is_call never true here: call brackets fail loudly
            // before this can be reached with a CALL frame (H3a scope).
            let cnt = ins.operand_count >= 1;
            if cnt && it.io_pending.kind == 2 {
                match ins.operands[0].tag1 {
                    1 => 73,
                    2 => 115,
                    5 => 64,
                    6 => 62,
                    3 => {
                        if let Some(sym) = sym_of_op(it, &ins.operands[0]) {
                            if sym.shape == SymShape::Matrix && sym.rows > 0 && sym.cols > 0 {
                                return 285 + 64 * sym.rows as i64 * sym.cols as i64;
                            }
                        }
                        60
                    }
                    4 => 336,
                    10 => 564,
                    _ => 60,
                }
            } else if cnt && it.io_pending.kind != 2 {
                match ins.operands[0].tag1 {
                    2 => 114,
                    3 => 340,
                    4 => 279,
                    5 => 72,
                    6 => 83,
                    10 => 519,
                    _ => 60,
                }
            } else {
                60
            }
        }
        0x04A /*BFNC*/ => match ins.tag {
            42 => 72,
            51 => 513,
            24 => 94,
            35 => 80,
            22 => 177,
            34 => 48, // TRACE (stock 5474: same calibration run, real cost)
            // DET/INVERSE/TRANSPOSE size-correlated arms (stock 5390+) fall
            // to the generic 13: no flipped deck runs those selectors.
            _ => 13,
        },
        _ => 60,
    }
}

fn sym_of_op<'s>(it: &'s Interp<'_>, op: &HalmatOperand) -> Option<&'s crate::symtab::SymtabEntry> {
    if op.qual == QUAL_SYT {
        it.sym_of(op.data as usize)
    } else {
        None
    }
}

/// One scheduler step. Returns true when nothing is left to run.
fn sched_step(it: &mut Interp, sc: &mut Sched3c) -> bool {
    if it.halted {
        return true;
    }
    sched_wake_waiting(sc, it);
    sched_wake_on_events(it, sc);
    sched_cancel_dormant_on_events(it, sc);
    sched_wake_dependents(sc, it);
    sched_wake_exclusive(sc, &sc.exclusive_holder.clone());
    if it.halted {
        return true;
    }
    // Non-preemptive dispatch (stock interp_step comment: a bare SCHEDULE
    // never switches away from the running process).
    let cur = sc.cur;
    let next: usize = if sc.tasks[cur].in_use && sc.tasks[cur].task_state == TaskState::Ready {
        cur
    } else {
        sched_advance_to_next_wake(sc, it);
        sched_wake_dependents(sc, it);
        if it.halted {
            return true;
        }
        match sched_pick_next(sc) {
            -1 => return true,
            n => n as usize,
        }
    };
    if next != cur {
        swap_task_context(it, sc, cur, next);
    }
    sc.cur = next;
    it.pc = sc.tasks[next].saved_pc;
    if it.pc >= it.prog.instrs.len() {
        let idx = it.prog.instrs.len().saturating_sub(1);
        let mut ins = dummy_ins(idx);
        ins.index = it.prog.instrs.get(idx).map(|i| i.index).unwrap_or(idx);
        it.fail(&ins, "instruction stream ended without a CLOS".into());
        return true;
    }
    // Arrayed-paragraph replay hook (stock interp_step, interp.c
    // 14602-14617 + run_arrayed_paragraph): a registered ADLP-trailed /
    // SLRI-led paragraph at pc replays count times. Tier-correct: each
    // pass steps through exec_one_h3c (NOT the legacy Interp::exec_one —
    // class-8/init_bits arms read Sched3c-side state like
    // stri_target_syt that the legacy arms never see) and charges
    // op_cost per instruction, per stock's exec_one-side tick charge
    // (interp.c 5550-5560: "moved here from interp_step so an
    // arrayed-paragraph replay correctly accumulates per ACTUAL
    // instruction executed").
    let para_e = it.para_end.get(it.pc).copied().unwrap_or(NO_TARGET);
    if para_e != NO_TARGET {
        let start = it.pc;
        let (count, unit) = (it.para_count[start], it.para_unit[start]);
        let completed = replay_paragraph(it, sc, next, start, para_e, count, unit, 0);
        it.arrayed_index = -1;
        if !it.halted {
            if completed {
                it.pc = para_e;
            }
            sc.tasks[next].saved_pc = it.pc;
        }
        return false;
    }
    let ins = it.prog.instrs[it.pc].clone();
    step_instr(it, sc, next, &ins);
    false
}

/// One instruction's full sched_step context for task `next`: charge
/// op_cost BEFORE dispatch (stock exec_one side, interp.c 5561), set the
/// ops2 task view, gate a blocked XXST, execute through the tier's own
/// dispatch, and write saved_pc back. Shared by the ordinary single-step
/// path and every arrayed-paragraph replay pass.
fn step_instr(it: &mut Interp, sc: &mut Sched3c, next: usize, ins: &HalmatInstr) {
    let cost = op_cost_h3c(it, ins);
    // sw-155-ops2: stock exec_one charges op_cost_ticks BEFORE the
    // dispatch switch (interp.c 5561, "moved here from interp_step"), so
    // WAIT/SCHD-AT deadline reads at execution time include the current
    // instruction's own cost, and BFNC RUNTIME (ops2.rt_clock) reads the
    // same value. (Was applied post-exec here before sw-155-ops2; the
    // un-deferred runtime fixture pinned the difference.)
    sc.virtual_time += cost;
    it.ops2.cur_task = next as i32;
    it.ops2.cur_prio = sc.tasks[next].priority;
    it.ops2.rt_clock = sc.virtual_time;
    let pc0 = it.pc;
    if xxst_exclusive_blocked(it, sc, ins, next) {
        // gated (stock OP_XXST 11294): pc stays on this XXST; the task
        // re-runs it once sched_wake_exclusive frees the reservation.
    } else {
        exec_one_h3c(it, sc, ins);
        pcal_fcal_exclusive_acquire(it, sc, ins, next, pc0);
    }
    exclusive_release_returned(sc, next, it.h3l.frame_depth());
    sc.tasks[next].saved_pc = it.pc;
}

/// run_arrayed_paragraph (interp.c)'s tier-correct twin: replay
/// [start,end) `count` times through step_instr, recursing on nested
/// registrations exactly like stock (the pc==start self-exclusion is
/// stock's own segfault guard). Returns false only when a step made no
/// pc progress (a gated XXST): the caller must then leave saved_pc on
/// that instruction and let the scheduler retry it, instead of skipping
/// to the paragraph end.
fn replay_paragraph(
    it: &mut Interp,
    sc: &mut Sched3c,
    next: usize,
    start: usize,
    end: usize,
    count: i32,
    unit_size: i32,
    outer_base: i32,
) -> bool {
    // q14 merge: the legacy Interp::exec_one still carries sw-165's
    // arrayed-paragraph hook (fired via exec_one_h3c); this tier-correct
    // replay supersedes it, so mark the pass in_para_replay or the inner
    // exec_one re-triggers the paragraph (double replay). 165's hook +
    // run_arrayed_paragraph stay for the non-scheduler legacy path.
    let saved_flag = it.in_para_replay;
    it.in_para_replay = true;
    let done = replay_paragraph_inner(it, sc, next, start, end, count, unit_size, outer_base);
    it.in_para_replay = saved_flag;
    done
}

fn replay_paragraph_inner(
    it: &mut Interp,
    sc: &mut Sched3c,
    next: usize,
    start: usize,
    end: usize,
    count: i32,
    unit_size: i32,
    outer_base: i32,
) -> bool {
    for idx in 0..count.max(0) {
        if it.halted {
            break;
        }
        let level_base = if unit_size > 0 { outer_base + idx * unit_size } else { idx };
        it.arrayed_index = level_base;
        it.pc = start;
        while it.pc < end && !it.halted {
            let nested_end = if it.pc == start {
                NO_TARGET
            } else {
                it.para_end.get(it.pc).copied().unwrap_or(NO_TARGET)
            };
            if nested_end != NO_TARGET && nested_end <= end {
                let (nc, nu) = (it.para_count[it.pc], it.para_unit[it.pc]);
                let p = it.pc;
                if !replay_paragraph(it, sc, next, p, nested_end, nc, nu, level_base) {
                    return false;
                }
                it.pc = nested_end;
                it.arrayed_index = level_base; // restore: nested left its own pass index
            } else {
                let pc_before = it.pc;
                let ins = it.prog.instrs[it.pc].clone();
                step_instr(it, sc, next, &ins);
                if it.pc == pc_before && !it.halted {
                    return false; // gated step: hand control back to the scheduler
                }
            }
        }
    }
    true
}

fn dummy_ins(idx: usize) -> HalmatInstr {
    HalmatInstr {
        index: idx,
        tag: 0,
        numop: 0,
        opcode: 0,
        copt: 0,
        operand_count: 0,
        operands: Default::default(),
    }
}

/// Stock interp_run: scheduler loop to halt, then interp_cleanup's
/// still-buffered-line flush. Bit-identical to Interp::run() for
/// scheduler-free programs.
pub fn sched3c_run(it: &mut Interp, sc: &mut Sched3c) -> i32 {
    while !sched_step(it, sc) {}
    for d in 0..HALMAT_DEVICE_MAX {
        if it.mech[d].started && it.mech[d].line_has_data {
            Interp::emit_line(&mut it.out, &mut it.mech[d]);
        }
    }
    it.exit_code
}

/// exec_one for this tier: H3c's own arms + CLOS/TERM multi-task paths;
/// everything else delegates verbatim to H3a's exec_one. Arms that do
/// not redirect pc leave it at the current instruction; we advance here
/// (stock branched=false), exactly as the INTEGRATION-2 dispatch hook in
/// the pre-wiring design did (`if !branched { pc = pc0 + 1 }`).
fn exec_one_h3c(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) {
    let pc0 = it.pc;
    if exec_h3c(it, sc, ins) {
        if it.pc == pc0 {
            it.pc = pc0 + 1;
        }
        return;
    }
    it.exec_one(ins);
}

/// H3c dispatch entry (INTEGRATION 2). Returns true when handled
/// (pc advancement by caller unless CLOS-rearm redirects pc, which the
/// exec_h3c arms signal through `redirect` on the Interp copy-back — see
/// OP_CLOS arm).
pub fn exec_h3c(it: &mut Interp, sc: &mut Sched3c, ins: &HalmatInstr) -> bool {
    let pc0 = it.pc;
    match ins.opcode {
        // Definition markers: ordinary fall-through skips the whole body
        // (stock 12853-12865); bodies are entered only via SCHD's jump to
        // def_pos+1 (or H3b CALL).
        OP_TDEF | OP_FDEF | OP_PDEF => {
            let target = sc.def_clos_target.get(pc0).copied().unwrap_or(NO_TARGET);
            if target == NO_TARGET {
                it.fail(ins, "FDEF/TDEF/PDEF has no matching CLOS".into());
            } else {
                it.pc = target;
            }
            true
        }
        OP_SCHD => {
            op_schd(it, sc, ins);
            true
        }
        OP_WAIT => {
            op_wait(it, sc, ins);
            true
        }
        OP_CANC => {
            op_canc(it, sc, ins);
            true
        }
        OP_SGNL => {
            op_sgnl(it, sc, ins);
            true
        }
        OP_TERM => {
            op_term(it, sc, ins);
            true
        }
        OP_PRIO => {
            op_prio(it, sc, ins);
            true
        }
        OP_CAND | OP_COR | OP_CNOT => {
            op_logical(it, ins);
            true
        }
        OP_MEQU | OP_MNEQ | OP_VEQU | OP_VNEQ => {
            op_container_eq(it, sc, ins);
            true
        }
        OP_STRI => {
            op_stri(it, sc, ins);
            true
        }
        OP_SLRI | OP_ELRI | OP_ETRI => true, // pure markers (interp.c 5744)
        OP_BINT => {
            op_bint(it, sc, ins);
            true
        }
        OP_MINT | OP_VINT => {
            op_mint_vint(it, sc, ins);
            true
        }
        OP_NINT => {
            op_nint(it, sc, ins);
            true
        }
        OP_TINT => {
            op_tint(it, sc, ins);
            true
        }
        OP_SINT | OP_CINT => {
            // OFFSET+LIT = arrayed INITIAL run (xint_offset_run);
            // plain forms stay with H3a's arms.
            if ins.operand_count == 2
                && ins.operands[0].qual == QUAL_OFF
                && ins.operands[1].qual == QUAL_LIT
            {
                xint_offset_run(it, sc, ins);
                true
            } else {
                false
            }
        }
        OP_CLOS => {
            // UPDATE-block marker CLOS: pure marker (H3a's own check).
            if ins.operand_count == 1 && ins.operands[0].qual == QUAL_SYT {
                if let Some(csym) = it.sym_of(ins.operands[0].data as usize) {
                    if csym.hal_class == STATEMENT_LABEL_CLASS {
                        return true;
                    }
                }
            }
            // BEGIN H3LITE WIRING (sw-155-h3lite v2 restack): an in-call CLOS
            // for an h3lite call frame returns via exec_one's catch-all —
            // mirror of the call_stack yield below (h3lite owns h3l.frames).
            if it.h3l.in_call() {
                return false;
            }
            // END H3LITE WIRING
            if !it.call_stack.is_empty() {
                // Call body ends at this CLOS (stock task_return_unwind):
                // return to the caller's XXND, exactly as H3b's CLOS arm —
                // the h3c task-close below must not swallow the return.
                let f = it.call_stack.pop().unwrap();
                it.pc = f.return_pc + 1;
                return true; // pc final; caller must not re-advance
            }
            let mut out_pc = pc0 + 1;
            let branched = close_current_process(it, sc, &mut out_pc);
            it.pc = out_pc;
            // pc already final; caller must not re-advance.
            let _ = branched;
            true
        }
        _ => false,
    }
}

#[allow(clippy::needless_range_loop)]
fn rv_resolve(it: &mut Interp, ins: &HalmatInstr, i: usize) -> Option<Value> {
    it.resolve_operand(&ins.operands[i], ins).ok()
}


/// Tier entry: build the scheduler state and run to halt.
pub fn run(it: &mut Interp) -> i32 {
    let mut sc = Sched3c::new(&it.prog);
    sched3c_run(it, &mut sc)
}
