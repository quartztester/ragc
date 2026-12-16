#!/usr/bin/env python3
"""sw-151 H3c poison matrix: mutants for yashuttle-halmat-loader src/h3c/*
(class-7/8 + scheduler tier, ragc #48 row 15).

One mutation per run; each MUST turn `cargo test` red (rc=101) or HANG
(SIGKILL at budget — hang == killed). Every mutant runs in a FRESH scratch
copy of the crate with its own CARGO_TARGET_DIR, sequential, one process
group per mutant (start_new_session; killpg on timeout; orphans referencing
the scratch swept first). Same convention as oracle/poison.py (H1/H3a).

usage: python3 poison_h3c.py <path-to-yashuttle-halmat-loader-crate> [skip-name ...]
Check mode (pattern-uniqueness only, no runs): python3 poison_h3c.py <crate> --check
Log: ~/.hermes/cache/scratch/logs/sw151_poison_h3c.log
"""
import glob
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile

CRATE = os.path.abspath(sys.argv[1])
SKIP = set(a for a in sys.argv[2:] if not a.startswith("--"))
ONLY = set(os.environ["H3C_ONLY"].split(",")) if os.environ.get("H3C_ONLY") else None
CHECK = "--check" in sys.argv[2:]
BUDGET_S = 300
LOG = os.environ.get("H3C_LOG") or os.path.expanduser(
    "~/.hermes/cache/scratch/logs/sw151_poison_h3c.log")
os.makedirs(os.path.dirname(LOG), exist_ok=True)

# name, file, old, new  (str.replace, first occurrence; old must be unique)
MUTATIONS = [
    # ---- run loop / dispatch (src/h3c/mod.rs) ----
    ("h3c_run_once", "src/h3c/mod.rs", "while !sched_step(it, sc) {}", "if !sched_step(it, sc) {}"),
    ("h3c_pc_double", "src/h3c/mod.rs", "        if it.pc == pc0 {\n            it.pc = pc0 + 1;\n        }",
                       "        if it.pc != pc0 {\n            it.pc = pc0 + 1;\n        }"),
    ("h3c_cost_neg", "src/h3c/mod.rs", "sc.virtual_time += cost;", "sc.virtual_time -= cost;"),
    ("h3c_ticks_khz", "src/h3c/mod.rs", "const TICKS_PER_SECOND: f64 = 1_000_000.0;", "const TICKS_PER_SECOND: f64 = 1_000.0;"),
    ("h3c_maxtasks2", "src/h3c/mod.rs", "const MAX_TASKS: usize = 32;", "const MAX_TASKS: usize = 2;"),
    ("h3c_defskip_off", "src/h3c/mod.rs", "            } else {\n                it.pc = target;\n            }",
                         "            } else {\n                it.pc = target - 2;\n            }"),
    ("h3c_defskip_never", "src/h3c/mod.rs", "sc.def_clos_target[sc.symbol_def_pos[sym]] = i + 1;",
                           "sc.def_clos_target[sc.symbol_def_pos[sym]] = i;"),
    ("h3c_preempt", "src/h3c/mod.rs", "let next: usize = if sc.tasks[cur].in_use && sc.tasks[cur].task_state == TaskState::Ready {",
                     "let next: usize = if sc.tasks[cur].in_use && sc.tasks[cur].task_state != TaskState::Ready {"),
    ("h3c_cost_clos", "src/h3c/mod.rs", "OP_CLOS => 4,", "OP_CLOS => 0,"),
    ("h3c_cost_dfor", "src/h3c/mod.rs", "| OP_NINT | OP_TINT | OP_DFOR", "| OP_NINT | OP_TINT"),
    ("h3c_flush_or", "src/h3c/mod.rs", "if it.mech[d].started && it.mech[d].line_has_data {", "if it.mech[d].started || it.mech[d].line_has_data {"),
    # ---- task table / wake machinery (src/h3c/scheduler.rs) ----
    ("h3c_pick_lowpri", "src/h3c/scheduler.rs", "if best == -1 || t.priority > sc.tasks[best as usize].priority {",
                        "if best == -1 || t.priority < sc.tasks[best as usize].priority {"),
    ("h3c_wakewait_strict", "src/h3c/scheduler.rs", "if sc.tasks[i].wake_deadline <= sc.virtual_time {", "if sc.tasks[i].wake_deadline < sc.virtual_time {"),
    ("h3c_wakewait_stop", "src/h3c/scheduler.rs", "&& t.stop_deadline <= t.wake_deadline", "&& t.stop_deadline >= t.wake_deadline"),
    ("h3c_wakewait_until", "src/h3c/scheduler.rs", "&& sc.virtual_time >= t.stop_deadline", "&& sc.virtual_time > t.stop_deadline"),
    ("h3c_dormant_while", "src/h3c/scheduler.rs", "StopKind::WhileBit => !reevaluate_live_bit_operand(it, sc, &op, &mut v) || v == 0,",
                          "StopKind::WhileBit => reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0,"),
    ("h3c_dormant_until", "src/h3c/scheduler.rs", "StopKind::UntilBit => reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0,",
                          "StopKind::UntilBit => !reevaluate_live_bit_operand(it, sc, &op, &mut v) || v == 0,"),
    ("h3c_events_dead", "src/h3c/scheduler.rs", "if reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0 {\n            sc.tasks[i].task_state = TaskState::Ready;",
                        "if reevaluate_live_bit_operand(it, sc, &op, &mut v) && v == 0 {\n            sc.tasks[i].task_state = TaskState::Ready;"),
    ("h3c_dep_parent", "src/h3c/scheduler.rs", "t.in_use && t.dependent && t.parent_task == parent_task_idx && t.task_state != TaskState::Terminated",
                       "t.in_use && t.dependent && t.parent_task != parent_task_idx && t.task_state != TaskState::Terminated"),
    ("h3c_dep_swap", "src/h3c/scheduler.rs", "TaskState::WaitingForDependentsResume => {\n                sc.tasks[i].task_state = TaskState::Ready;",
                     "TaskState::WaitingForDependentsResume => {\n                sc.tasks[i].task_state = TaskState::Terminated;"),
    ("h3c_adv_stopmin", "src/h3c/scheduler.rs", "if t.awaiting_next_cycle && t.stop_kind == StopKind::UntilTime && t.stop_deadline < cand {",
                        "if t.awaiting_next_cycle && t.stop_kind == StopKind::UntilTime && t.stop_deadline > cand {"),
    ("h3c_adv_strict", "src/h3c/scheduler.rs", "if earliest <= sc.virtual_time {\n            return;\n        }", "if earliest < sc.virtual_time {\n            return;\n        }"),
    ("h3c_close_until", "src/h3c/scheduler.rs", "StopKind::UntilTime => sc.virtual_time >= sc.tasks[cur].stop_deadline,",
                        "StopKind::UntilTime => sc.virtual_time > sc.tasks[cur].stop_deadline,"),
    ("h3c_close_while", "src/h3c/scheduler.rs", "                    !reevaluate_live_bit_operand(it, sc, &op, &mut v) || v == 0\n                }",
                         "                    reevaluate_live_bit_operand(it, sc, &op, &mut v) && v != 0\n                }"),
    ("h3c_close_bare", "src/h3c/scheduler.rs", "RepeatKind::Bare => sc.tasks[cur].task_state = TaskState::Ready,",
                        "RepeatKind::Bare => sc.tasks[cur].task_state = TaskState::Waiting,"),
    ("h3c_close_every", "src/h3c/scheduler.rs", "sc.tasks[cur].every_phase_ref += iv;", "sc.tasks[cur].every_phase_ref += 2 * iv;"),
    ("h3c_close_after", "src/h3c/scheduler.rs", "sc.tasks[cur].wake_deadline = sc.virtual_time + iv;", "sc.tasks[cur].wake_deadline = sc.virtual_time - iv;"),
    ("h3c_close_on", "src/h3c/scheduler.rs", "RepeatKind::On => sc.tasks[cur].task_state = TaskState::WaitingOn,",
                      "RepeatKind::On => sc.tasks[cur].task_state = TaskState::Ready,"),
    ("h3c_close_rearm_pos", "src/h3c/scheduler.rs", "*out_pc = sc.symbol_def_pos[sc.tasks[cur].symbol] + 1;", "*out_pc = sc.symbol_def_pos[sc.tasks[cur].symbol] + 2;"),
    ("h3c_close_dep_rev", "src/h3c/scheduler.rs", "} else if has_active_dependents(sc, cur as i32) {\n            sc.tasks[cur].task_state = TaskState::WaitingForDependents;",
                           "} else if !has_active_dependents(sc, cur as i32) {\n            sc.tasks[cur].task_state = TaskState::WaitingForDependents;"),
    # ---- SCHD ----
    ("h3c_schd_depbit", "src/h3c/scheduler.rs", "let dependent = (ins.tag & 0x8) != 0;", "let dependent = (ins.tag & 0x10) != 0;"),
    ("h3c_schd_priobit", "src/h3c/scheduler.rs", "let has_priority = (ins.tag & 0x4) != 0;", "let has_priority = (ins.tag & 0x4) == 0;"),
    ("h3c_schd_actrev", "src/h3c/scheduler.rs", "if sc.symbol_active_task[task_sym] != -1 {", "if sc.symbol_active_task[task_sym] == -1 && task_sym != 12345 {"),
    ("h3c_schd_pc0", "src/h3c/scheduler.rs", "nt.saved_pc = sc.symbol_def_pos[task_sym] + 1;", "nt.saved_pc = sc.symbol_def_pos[task_sym];"),
    ("h3c_schd_in_neg", "src/h3c/scheduler.rs", "nt.wake_deadline = sc.virtual_time + at_in_value;", "nt.wake_deadline = sc.virtual_time - at_in_value;"),
    ("h3c_schd_at_phase", "src/h3c/scheduler.rs", "nt.every_phase_ref = at_in_value;", "nt.every_phase_ref = 0;"),
    ("h3c_schd_while_init", "src/h3c/scheduler.rs", "if !reevaluate_live_bit_operand(it, sc, &op, &mut ev) || ev == 0 {", "if reevaluate_live_bit_operand(it, sc, &op, &mut ev) && ev != 0 {"),
    ("h3c_schd_repbits", "src/h3c/scheduler.rs", "if repeat_bits == 2 || repeat_bits == 3 {", "if repeat_bits == 1 || repeat_bits == 2 {"),
    # ---- WAIT / CANC / SGNL / TERM / PRIO ----
    ("h3c_wait_dep", "src/h3c/scheduler.rs", "if ins.tag == 0 && ins.operand_count == 0 {", "if ins.tag == 1 && ins.operand_count == 0 {"),
    ("h3c_wait_until_abs", "src/h3c/scheduler.rs", "sc.tasks[cur].wake_deadline = if ins.tag == 2 { ticks } else { sc.virtual_time + ticks };",
                            "sc.tasks[cur].wake_deadline = if ins.tag == 2 { sc.virtual_time + ticks } else { ticks };"),
    ("h3c_canc_selfrev", "src/h3c/scheduler.rs", "    if ins.operand_count == 0 {\n        // Self: graceful", "    if ins.operand_count != 0 {\n        // Self: graceful"),
    ("h3c_canc_cur_rev", "src/h3c/scheduler.rs", "if idx == sc.cur {", "if idx != sc.cur {"),
    ("h3c_sgnl_pol", "src/h3c/scheduler.rs", "e.bit_value = if ins.tag == 2 { 0 } else { 1 };", "e.bit_value = if ins.tag == 2 { 1 } else { 0 };"),
    ("h3c_sgnl_kind", "src/h3c/scheduler.rs", "e.kind = SytKind::Bit;", "e.kind = SytKind::Int;"),
    ("h3c_term_self", "src/h3c/scheduler.rs", "sc.tasks[sc.cur].task_state = TaskState::Terminated;", "sc.tasks[sc.cur].task_state = TaskState::Ready;"),
    ("h3c_prio_selfrev", "src/h3c/scheduler.rs", "    if ins.operand_count == 1 {\n        sc.tasks[sc.cur].priority = new_priority;", "    if ins.operand_count == 2 {\n        sc.tasks[sc.cur].priority = new_priority;"),
    ("h3c_prio_named_wrong", "src/h3c/scheduler.rs", "sc.tasks[idx].priority = new_priority;", "sc.tasks[sc.cur].priority = new_priority;"),
    # ---- class-7/8 arms (originally a DEFERRED-fixture coverage partition;
    # see the resolved-note after the list — all killed on-branch now) ----
    ("h3c_neq_swap", "src/h3c/compare.rs", "it.set_vac_bool(ins.index, if is_neq { !all_equal } else { all_equal });",
                      "it.set_vac_bool(ins.index, if is_neq { all_equal } else { !all_equal });"),
    ("h3c_cnot_pol", "src/h3c/compare.rs", "let r = to_int(&a) == 0;", "let r = to_int(&a) != 0;"),
    ("h3c_xint_run", "src/h3c/init_bits.rs", "    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize } else { 1 };\n    for k in 0..run_count {\n        let mut lit_op = ins.operands[1];",
                         "    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize - 1 } else { 1 };\n    for k in 0..run_count {\n        let mut lit_op = ins.operands[1];"),
    ("h3c_tint_slot", "src/h3c/init_bits.rs", "if slot < cursor + width {", "if slot <= cursor + width {"),
    ("h3c_nint_null", "src/h3c/init_bits.rs", "sc.name_targets.insert(ins.operands[0].data as usize, target);", "sc.name_targets.insert(ins.operands[0].data as usize, 0);"),
    # ---- sw-154 merge integration: INITIAL write-through to the real
    # Interp SYT store + h3c CLOS call-frame return ----
    ("h3c_xint_passthru", "src/h3c/init_bits.rs", "it.init_container_elem(target, elem, &rv);",
                            "let _ = (&rv, elem, target);"),
    ("h3c_clos_pc", "src/h3c/mod.rs", "it.pc = f.return_pc + 1;", "it.pc = f.return_pc;"),
    ("h3c_clos_skip", "src/h3c/mod.rs", "if !it.call_stack.is_empty() {", "if false {"),
    # ---- sw-161 last-mile: per-task call-frame/AUTOMATIC swap +
    # EXCLUSIVE reservation gate/acquire/release (src/h3c/scheduler.rs).
    # KILLED by the exclusive_cutoff / exclusive_serialized /
    # reentrant_automatic goldens ----
    ("h3c_swap_call_off", "src/h3c/scheduler.rs",
     "it.h3l.swap_call_state(old, new);",
     "let _ = (old, new);"),
    ("h3c_swap_autos_off", "src/h3c/scheduler.rs",
     "it.swap_automatics(old, new);",
     "let _ = (old, new);"),
    ("h3c_excl_gate_off", "src/h3c/scheduler.rs",
     "if ins.opcode != 0x025 || ins.operand_count != 1 || ins.operands[0].qual != QUAL_SYT {",
     "if true {"),
    ("h3c_excl_acquire_off", "src/h3c/scheduler.rs",
     "if !matches!(ins.opcode, 0x01D | 0x01E) || it.halted || ins.operand_count != 1 {",
     "if true {"),
    ("h3c_excl_release_off", "src/h3c/scheduler.rs",
     "let cut = sc.tasks[cur].excl_held.partition_point(|&(_, d)| d as usize <= depth);",
     "let cut = sc.tasks[cur].excl_held.len();"),

    # ---- sw-163 mid-path EXTN / MATRIX-slice / AOM row-view arms ----
    ("h3c_midpath_depth", "src/h3ops2/mod.rs",
     "if (cnt - 2) as u32 > HALMAT_STRUCT_PATH_MAX {",
     "if (cnt - 2) as u32 > 0 {"),
    ("h3c_midpath_zero", "src/h3ops2/mod.rs",
     "let mid: Vec<usize> = ins.operands[1..cnt - 1].iter().map(|o| o.data as usize).collect();",
     "let mid: Vec<usize> = Vec::new();"),
    ("h3c_dsub_xpt_off", "src/h3lite/mod.rs",
     "match it.xpt_shadow(&ins.operands[0], ins) {",
     "match Option::<FieldKey>::None {"),
    ("h3c_ensure_aom1", "src/interp.rs",
     "SymShape::Array if dimc == 1 && dims[0] > 0 && rows > 0 && cols > 0 => {",
     "SymShape::Array if dimc == 2 && dims[0] > 0 && rows > 0 && cols > 0 => {"),
    ("h3c_reslice_block", "src/interp.rs",
     "if aom && array_len > 0 {\n                    let block = (rows.max(0) * cols.max(0)) as usize;",
     "if aom && array_len > 0 {\n                    let block = rows.max(1) as usize;"),
    ("h3c_bcast_aom_off", "src/interp.rs",
     "if is_zero && aom && array_len > 0 {",
     "if false && aom && array_len > 0 {"),
    # q14-fix: tag1 is u8 (loader masks 0xFF) — the sw-163 payload used
    # 999/998 and never compiled (literal out of range, build-fail SKIP).
    # 99/98 are out of the (1..=6) operand-tag gate at this site, so the
    # replay half of the guard is off exactly as intended.
    ("h3c_sytguard_noreplay", "src/interp.rs",
     "|| ((o[0].tag1 == 3 || o[0].tag1 == 4)\n",
     "|| ((o[0].tag1 == 99 || o[0].tag1 == 98)\n"),
    ("h3c_xptdst_shapeclobber", "src/interp.rs",
     "if !sh.entry.aom {",
     "if true {"),
    ("h3c_xptshape_off", "src/interp.rs",
     "&& matches!(shape, SymShape::Matrix) && rows > 0 && cols > 0 {",
     "&& matches!(shape, SymShape::Matrix) && rows > 0 && cols > 0 && false {"),
    # q14-fix: sw-163 payload (`let None::<FieldKey> = ...`) dropped the
    # k binding and never compiled (E0425, build-fail SKIP). Mutating the
    # scrutinee instead keeps the pattern/binding intact: resolution
    # always lands in the Err arm — "resolve off" with the same semantics.
    ("h3c_xptsrc_resoff", "src/interp.rs",
     "let Some(k) = self.xpt_shadow(op, ins) else {\n                return Err(());",
     "let Some(k) = Option::<FieldKey>::None else {\n                return Err(());"),
    ("h3c_para_off", "src/h3c/mod.rs",
     "if para_e != NO_TARGET {",
     "if false && para_e != NO_TARGET {"),
    ("h3c_ph_stride8", "src/h3lite/mod.rs",
     "offset = offset * 16 + (subs[i].unwrap() - 1).max(0) as usize;",
     "offset = offset * 8 + (subs[i].unwrap() - 1).max(0) as usize;"),
    ("h3c_aomrun_tag", "src/h3lite/mod.rs",
     "&& aom\n            && array_len > 0",
     "&& aom && array_len > 0 && false"),
    ("h3c_rr_start1", "src/h3lite/mod.rs",
     "let rs = (a - 1).max(0);",
     "let rs = (a - 1).max(0) + 1;"),
    ("h3c_vacguard_always", "src/interp.rs",
     "&& self.arrayed_index < 0\n",
     "&& self.arrayed_index > -999\n"),

]

# q14-fix: dual-hook mutants. The arrayed-paragraph replay exists at TWO
# hook sites post-q14-merge (sched_step's tier-correct replay_paragraph
# hook in src/h3c/mod.rs + sw-165's legacy exec_one hook in src/interp.rs,
# mutually suppressed by in_para_replay). Disabling only one leaves the
# other to take the replay with byte-identical verdicts — a mutant that
# kills one redundant hook is proven-equivalent at best (q14 triage).
# Re-pin: h3c_para_off disables BOTH simultaneously (decks depend on
# replay, so this must KILL). Applied after the main edit; anchors are
# pattern-count-checked by --check like MUTATIONS.
EXTRA_EDITS = {
    "h3c_para_off": [
        ("src/interp.rs",
         "        if !self.in_para_replay {",
         "        if false {"),
    ],
}

# Originally these six had detection input only in DEFERRED fixtures:
#   h3c_neq_swap    — MEQU/MNEQ/VEQU/VNEQ: scalar_cmp + ext03 pins (deferred: BAND/H3b)
#   h3c_cnot_pol    — CAND/CNOT: scalar_cmp pin (deferred: BAND/H3b)
#   h3c_xint_run    — BINT/SINT OFFSET runs: arrinit_types/wait_for_event/repeat_after_until pins (deferred: IDLP replay/H3a)
#   h3c_tint_slot   — TINT slot walk: tint_null_terminal pin (deferred: EXTN/TSUB/H3b)
#   h3c_nint_null   — NINT name targets: consumed only by NAME refs (EXTN, H3b)
#   h3c_term_self   — TERM op: executed only by ext08_term (ext-corpus co-run pair)
# As of this batch the poison-boundary RUNNABLE fixtures (cost_wake_boundary,
# ready_order, until_boundary, bare_repeat, on_reentry, dependent_parent,
# staggered_in, at_every_phase, until_absolute, clos_drift) reach all six
# paths on-branch: matrix is 52/52 killed, no survivors, so the allowlist
# is EMPTY on purpose — any future rc=0 mutant is a real survivor.
# Proven-equivalent survivors on the q10 folded tree (sw-154-h3int @ 870cbd7
# merge): identical to the sw-151-h3c @ 91f802d verification-pass register,
# minus h3c_flush_or and h3c_xint_run — both were FLIPPED to KILLED on the
# folded tree (h3int's init_container_elem/XXAR rework + strict per-deck
# verdicts made their decks reach the mutated boundary; the 91f802d
# instrumented-0-hits proof held only for the pre-h3int engine).
#
# sw-170 expected-set conversion (q14 tree @ 0b41959 + 7bebf98 re-pins):
# every table entry must land in exactly one expected bucket; the sweep
# exits 0 only when KILLED+PROVEN+RETIRED == table size and UNEXPLAINED=0
# (same gate as oracle/h3b/poison_h3b.py). Each PROVEN cites its
# instrumented/byte-identical proof in PROOFS below; each RETIRED cites its
# supersession/mount artifact in RETIRED_SUPERSEDED. The sweep line itself
# carries tests=<N> (full-suite sweep, decks are stock-oracle goldens).
# Drift resolutions baked into this register:
#   - old-gate "12 vs 4" survivors: the 13:10 gate log (KILLED=61/73) had
#     12 rc=0 lines; 8 were register members (adv_strict, close_until,
#     close_bare, close_rearm_pos, close_dep_rev, sgnl_kind, neq_swap,
#     nint_null) annotated "expected deferred-coverage survivor", only 4
#     (clos_pc, clos_skip, para_off, vacguard_always) hit the SURVIVORS:
#     summary. Full-log grep, not the tail, is the receipt.
#   - h3c_tint_slot: register member since sw-151 but rc=101 KILLED on the
#     q14 folded tree (q14-gate-poison-h3c.log + the 7bebf98-tree re-sweep)
#     — sw-163 mid-path/EXTN work made op_tint live. Removed from PROVEN.
#   - h3c_para_off: rc=0 on the pre-fix tree (single-hook payload) vs
#     rc=101 on q14 (7bebf98 dual-hook re-pin): different mutant, both
#     receipts are tree-local (oracle/q14-fix-triage-sw163.log base=0b41959
#     shows KILLED); no cross-tree equivalence claimed.
EXPECTED_SURVIVORS = {
    "h3c_adv_strict", "h3c_close_until", "h3c_close_bare",
    "h3c_close_rearm_pos", "h3c_close_dep_rev", "h3c_sgnl_kind",
    "h3c_neq_swap", "h3c_nint_null",
    # q14-fix (sw-167): sw-163-batch survivors kept PROVEN with this
    # tree's own reach-probes (sw-166 method), see PROOFS below.
    "h3c_vacguard_always",
}

# Dead/superseded sites: they survive rc=0 not by equivalence-at-live-site
# but because the mutated branch no longer executes on any deck — each
# entry cites the supersession or the mount artifact (0-hit instrumented
# probe) that retires it. Counted in their own bucket, never as PROVEN.
RETIRED_SUPERSEDED = {
    "h3c_clos_pc": "superseded: mutated legacy call_stack frame return is "
        "shadowed by the h3lite exec_one hook (interp.rs:2099); instrumented "
        "0 CS_PUSH / 0 CS_RET suite-wide (oracle/q14-fix-reachprobe.log); "
        "behavior carried by the h3lite twin h3l_hook_clos_off rc=101 "
        "(oracle/q14-gate-poison-h3lite.log) + clos_drift goldens",
    "h3c_clos_skip": "superseded: same legacy call_stack branch as "
        "h3c_clos_pc (disabling a never-executed branch changes nothing); "
        "0 CS_PUSH / 0 CS_RET instrumented suite-wide "
        "(oracle/q14-fix-reachprobe.log); carried by the h3lite twin",
    "h3c_xptsrc_resoff": "mount artifact: payload rewritten to compile at "
        "7bebf98, then the resolve_container QUAL_XPT arm it mutates "
        "(interp.rs:3374-3384, stock 2172-2190) instrumented 0 executions "
        "suite-wide (oracle/q14-fix-reachprobe.log); kill-owner fixtures "
        "read_structure/outer_struct remain h3b DEFERRED (#45 blocker)",
}



PROOFS = {
    "h3c_flush_or": "dead guard: line_has_data implies started (interp.rs:762 "
        "set only on the write path after flush_write set started at :852, "
        "never reset); started==false for every device at every cleanup scan "
        "of all 64 deck replays (instrumented 0 hits), so neither && nor || "
        "fires; stock cleanup flush (interp.c interp_cleanup) mirrored at "
        "mod.rs:453-461 with the same guard.",
    "h3c_adv_strict": "unreachable boundary: sched_wake_waiting runs at every "
        "sched_step top BEFORE advance_to_next_wake and consumes every "
        "wake_deadline<=vt, so at the strict test all Waiting tasks have "
        "wd>vt and UNTIL clamps cand>vt (vt>=stop is handled by the "
        "terminate branch, scheduler.rs:35-42); instrumented 0/86 sites hit "
        "the <=/< boundary across the deck.",
    "h3c_close_until": "same-tick convergence: at vt==stop the mutant re-arms "
        "(wd=vt+iv>stop) and the next step-top wake_waiting between-cycles "
        "UNTIL branch (scheduler.rs:35-42: awaiting && stop<=wake && vt>=stop) "
        "calls the SAME terminate_free at the SAME virtual tick - no dispatch "
        "or output can interleave; deck instrumented 0/15 equality hits.",
    "h3c_close_bare": "same-tick convergence: Bare re-arm leaves "
        "wake_deadline<=vt (vt advanced past it structurally), so next "
        "step-top sched_wake_waiting flips it to Ready before any dispatch "
        "observes the Waiting state; deck hits 2/2 with wd<vt and "
        "byte-identical output.",
    "h3c_close_rearm_pos": "skipped word is inert prologue: the word at "
        "symbol_def_pos+1 is always the OP_SMRK task prologue (instrumented "
        "at every re-arm of every REPEAT deck); SMRK costs 0 and marks string "
        "storage idempotently (stock zero-effect group, interp.c:5184), so "
        "entering the body at def+2 is unobservable.",
    "h3c_close_dep_rev": "mis-armed WaitingForDependents is finalized by the "
        "wake_dependents pass at the next step top (stock finalized-next-tick "
        "behavior mirrored in sched_wake_dependents) BEFORE any dispatch "
        "observes the difference; dep_gate pins a real dependent-gated "
        "reschedule whose rc/stdout/stderr are byte-identical clean vs mutant.",
    "h3c_sgnl_kind": "write-only field at runtime: SIGNAL sets e.kind only; "
        "kind is consumed solely by the declare-binding guard (interp.rs:468) "
        "which runs at program load, strictly before any SIGNAL executes, and "
        "the wake path reads bit_value directly (stock sched_wake_on_events "
        "has no kind switch); observation re-enables with a BFNC/NAME-read case.",
    "h3c_neq_swap": "site never dispatches: op_container_eq (MEQU/MNEQ/VEQU/"
        "VNEQ arms, mod.rs:526) fired 0 times across all 64 deck replays "
        "(instrumented); XCOM emits these only for container EQ found in "
        "ext03 co-run pins (deferred: container reads, H3b wave).",
    "h3c_xint_run_a": "OFFSET+LIT arrayed-INITIAL runs (BINT.md: OFFSET form "
        "exists only inside a STRI repeat loop / IDLP paragraph) replay 0 "
        "times in RUNNABLE (instrumented XXINT hits=0); the "
        "arrinit_types/wait_for_event/repeat_after_until IDLP-replay pins are "
        "deferred (H3a arrayed-paragraph).",
    "h3c_tint_slot": "tint_locate_slot executes only under op_tint, which is "
        "unreached in RUNNABLE (see the op_tint note above); tint_null_terminal "
        "(deferred, EXTN/TSUB H3b) is the designated future case.",
    "h3c_nint_null": "name_targets are consumed only by NAME-reference reads "
        "(EXTN, deferred H3b); no RUNNABLE deck dereferences a NINT target, "
        "so target vs 0 is unobservable until ext03/tint_null_terminal land.",
    # ---- q14-fix (sw-167) dispositions, probed on THIS tree (file-append
    # counters on the exact mutated sites + full serial cargo test, sw-166
    # method; receipts oracle/q14-fix-*.log) ----
    "h3c_clos_pc": "q14-fix DEAD (sw-163 remount): the call_stack frame "
        "return it mutates (src/h3c/mod.rs CLOS arm, return_pc+1) executed "
        "0 times suite-wide (instrumented; its only push site, the legacy "
        "OP_PCAL/OP_FCAL arm interp.rs ~4992, is shadowed by the h3lite "
        "exec_one hook at interp.rs:2099 — handles() routes every PCAL/FCAL "
        "through h3l.frames, so the legacy stack never grows and the branch "
        "is unreachable for any program, deferred decks included; 0 "
        "CS_PUSH / 0 CS_RET across all suites incl. partial deferred "
        "replays). The CLOS-returns-from-call-frame behavior is carried by "
        "the live twin in h3lite (same return_pc+1, pinned by h3lite-table "
        "h3l_hook_clos_off rc=101 KILLED, oracle/q14-gate-poison-h3lite.log "
        "+ clos_drift goldens).",
    "h3c_clos_skip": "q14-fix DEAD, same site as h3c_clos_pc (disabling the "
        "unreachable call_stack branch changes nothing because it never "
        "runs): 0 CS_PUSH / 0 CS_RET instrumented suite-wide; legacy PCAL/"
        "FCAL push arm shadowed by the h3lite hook (interp.rs:2099); "
        "behavior carried by the h3lite frame return (see h3c_clos_pc).",
    "h3c_vacguard_always": "guard boundary never fires (q14-fix, sw-167 "
        "reach-probe): the mutant weakens the whole-VAC-container READ-dest "
        "guard (src/interp.rs, `arrayed_index < 0` -> `> -999`), which "
        "differs from stock only when a QUAL_SYT tag1-3/4 READ destination "
        "is resolved DURING an arrayed replay (arrayed_index >= 0). "
        "Instrumented all 315 guard evaluations suite-wide: the 7 cls-3/4/"
        "QUAL_SYT evaluations all run at arrayed_index = -1 (both predicates "
        "agree — 7 RdDest branch hits, byte-identical output), 0 "
        "evaluations at cls-3/4 with arrayed_index >= 0. Stock agrees by "
        "construction: during replay the container row is consumed by "
        "replay_container_row/resolve_container (interp.c 11703-11712, "
        "11871) before the READ-dest arm sees it. Observation re-enables "
        "with any deck that READs a class-3/4 SYT inside an ADLP-replayed "
        "paragraph — none in the corpus (green or partially-executed "
        "deferred) reaches it.",
    "h3c_xptsrc_resoff": "site never dispatches (q14-fix, sw-167): payload "
        "rewritten to compile (sw-163's `let None::<FieldKey> = ...` lost "
        "the k binding — E0425 build-fail SKIP; new payload mutates the "
        "scrutinee instead, same always-Err semantics), then reach-probed: "
        "the resolve_container QUAL_XPT arm it targets (interp.rs:3374-3384, "
        "stock 2172-2190) executed 0 times suite-wide (instrumented, all "
        "suites incl. partial deferred replays). The struct-XPT READ family "
        "that would own the kill (read_structure, outer_struct — h3b_engine "
        "DEFERRED) stalls earlier on the READ-dest EXTN validation "
        "(interp.rs:2620; outer_struct's documented #45 blocker, sw-166 "
        "NOTES), and the WRITE/bind twin (interp.rs:3516, exercised by "
        "demo_users_manual) is a distinct site pinned by the killed "
        "h3c_xptdst_shapeclobber / h3c_xptshape_off. Observation re-enables "
        "when a deck passes a QUAL_XPT container operand through "
        "resolve_container.",
}


def sweep_orphans(scratch):
    """SIGKILL cargo/test orphans referencing this scratch dir (lock hazard)."""
    me, parent = os.getpid(), os.getppid()
    for d in glob.glob("/proc/[0-9]*/cmdline"):
        pid = int(d.split("/")[2])
        if pid in (me, parent):
            continue
        try:
            cmd = open(d, "rb").read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            continue
        if scratch in cmd:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass


def run_mutant(name, rel, old, new, logf):
    scratch = tempfile.mkdtemp(prefix=f"sw151_poison_h3c_{name}_")
    crate = os.path.join(scratch, "crate")
    shutil.copytree(CRATE, crate, ignore=shutil.ignore_patterns("target"))
    path = os.path.join(crate, rel)
    src = open(path).read()
    if src.count(old) != 1:
        line = f"[{name}] SKIP (pattern count={src.count(old)})"
        print(line); logf.write(line + "\n"); logf.flush()
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    open(path, "w").write(src.replace(old, new, 1))
    for erel, eold, enew in EXTRA_EDITS.get(name, []):
        epath = os.path.join(crate, erel)
        esrc = open(epath).read()
        if esrc.count(eold) != 1:
            line = f"[{name}] SKIP (extra-pattern {erel} count={esrc.count(eold)})"
            print(line); logf.write(line + "\n"); logf.flush()
            shutil.rmtree(scratch, ignore_errors=True)
            return None
        open(epath, "w").write(esrc.replace(eold, enew, 1))
    # Shared target dir (opt-in, serial matrices only; adopted from
    # oracle/h3b/poison_h3b.py): the crate has zero deps, so per-mutant
    # rebuild is one crate — cold scratch targets made the 75-table 4h+.
    # NEVER share across CONCURRENT lanes.
    shared = os.environ.get("Q10_SHARED_TARGET")
    env = dict(os.environ,
               CARGO_TARGET_DIR=shared or os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    sweep_orphans(scratch)
    # build gate: a compile failure is NOT a kill (rc 101 covers build
    # errors too) -- build the test targets first; failure means SKIP.
    # shortcut: build timeout is treated as build-fail SKIP; upgrade if a
    # mutant ever legitimately needs >BUDGET_S to compile.
    try:
        with open(os.path.join(scratch, "build.err"), "wb") as berr:
            bgate = subprocess.run(
                ["cargo", "build", "--tests", "-j2"], cwd=crate, env=env,
                stdout=subprocess.DEVNULL, stderr=berr,
                start_new_session=True, timeout=BUDGET_S)
        brc = bgate.returncode
    except subprocess.TimeoutExpired:
        brc = -9
        sweep_orphans(scratch)
    if brc != 0:
        line = f"[{name}] SKIP (build-fail rc={brc}; mutant does not compile)"
        print(line); logf.write(line + "\n"); logf.flush()
        sweep_orphans(scratch)
        shutil.rmtree(scratch, ignore_errors=True)
        return "SKIP"
    out_path = os.path.join(scratch, "cargo-test.out")
    with open(out_path, "wb") as outf:
        proc = subprocess.Popen(
            ["cargo", "test", "-j2", "--", "--test-threads=1"],
            cwd=crate, env=env, stdout=outf, stderr=subprocess.STDOUT,
            start_new_session=True)
        kind = "test"
        try:
            rc = proc.wait(timeout=BUDGET_S)
        except subprocess.TimeoutExpired:
            kind = "timeout"
            try:
                os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
            except OSError:
                pass
            proc.wait()
            rc = -9
    # Non-vacuity gate (q10): a verdict from zero executed tests is not a
    # verdict. tests=<N> is also the sweep count attached to every verdict
    # line (full serial suite over the stock-oracle-goldened deck corpus).
    try:
        tout = open(out_path, errors="replace").read()
    except OSError:
        tout = ""
    n_tests = sum(int(m_) for m_ in re.findall(r"test result: \w+\. (\d+) passed", tout)) \
        + sum(int(m_) for m_ in re.findall(r"(\d+) failed", tout))
    if n_tests == 0 and rc == 0:
        kind = "VACUOUS-zero-tests"
    sweep_orphans(scratch)
    shutil.rmtree(scratch, ignore_errors=True)
    line = f"[{name}] rc={rc} ({kind}) tests={n_tests}"
    print(line); logf.write(line + "\n"); logf.flush()
    return rc


def main():
    killed = proven = retired = skipped = 0
    if CHECK:
        bad = 0
        names = set()
        for name, rel, old, new in MUTATIONS:
            names.add(name)
            src = open(os.path.join(CRATE, rel)).read()
            n = src.count(old)
            if n != 1:
                print(f"[{name}] pattern count={n}"); bad += 1
        for name, edits in EXTRA_EDITS.items():
            for erel, eold, _ in edits:
                n = open(os.path.join(CRATE, erel)).read().count(eold)
                if n != 1:
                    print(f"[{name}] extra-pattern {erel} count={n}"); bad += 1
        # expected-set integrity: buckets partition table names, every
        # PROVEN carries a PROOFS citation, every RETIRED a citation.
        for nm in EXPECTED_SURVIVORS | set(RETIRED_SUPERSEDED):
            if nm not in names:
                print(f"[{nm}] register entry not in table"); bad += 1
        if EXPECTED_SURVIVORS & set(RETIRED_SUPERSEDED):
            print("bucket overlap:",
                  EXPECTED_SURVIVORS & set(RETIRED_SUPERSEDED)); bad += 1
        for nm in EXPECTED_SURVIVORS:
            if nm not in PROOFS:
                print(f"[{nm}] PROVEN without PROOFS citation"); bad += 1
        print(f"CHECK {len(MUTATIONS)} mutants, {bad} bad")
        sys.exit(1 if bad else 0)

    table = [m for m in MUTATIONS
             if (not ONLY or m[0] in ONLY) and not (m[0] in SKIP)]
    with open(LOG, "w") as logf:
        survivors = []
        drift = []
        for name, rel, old, new in table:
            rc = run_mutant(name, rel, old, new, logf)
            if rc == "SKIP":
                skipped += 1
                logf.write(f"[{name}] not counted (build-fail SKIP)\n")
                continue
            if rc is None:
                continue
            if rc != 0:
                killed += 1
                if name in EXPECTED_SURVIVORS or name in RETIRED_SUPERSEDED:
                    drift.append(name)
                    logf.write(f"[{name}] WARN expected-survivor KILLED: "
                               f"register drift (site went live on this "
                               f"tree?) -> counted as kill\n")
            elif name in RETIRED_SUPERSEDED:
                retired += 1
                logf.write(f"[{name}] retired-superseded: "
                           f"{RETIRED_SUPERSEDED[name]}\n")
            elif name in EXPECTED_SURVIVORS:
                proven += 1
                logf.write(f"[{name}] proven-equivalent: {PROOFS[name]}\n")
            else:
                survivors.append(name)
        # expected-set gate: exit 0 only when every table mutant landed in
        # its expected bucket: KILLED+PROVEN+RETIRED == table size,
        # UNEXPLAINED (unexpected survivors) == 0, no build-fail SKIPs and
        # no expected-survivor-turned-killed drift (stale register).
        ok = (not survivors and not skipped and not drift
              and killed + proven + retired == len(table))
        final = (f"FINAL KILLED={killed}/{len(table)} PROVEN={proven} "
                 f"RETIRED={retired} SKIP={skipped} DRIFT={len(drift)} "
                 f"UNEXPLAINED={len(survivors)} EXIT={0 if ok else 1}")
        logf.write(final + "\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(final)
    if drift:
        print("DRIFT (expected-survivor killed):", " ".join(drift))
    if survivors:
        print("SURVIVORS:", " ".join(survivors))
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
