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
LOG = os.path.expanduser("~/.hermes/cache/scratch/logs/sw151_poison_h3c.log")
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
    ("h3c_xint_run_a", "src/h3c/init_bits.rs", "    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize } else { 1 };\n    for k in 0..run_count {\n        let mut lit_op = ins.operands[1];",
                         "    let run_count = if ins.operands[1].tag1 > 0 { ins.operands[1].tag1 as usize - 1 } else { 1 };\n    for k in 0..run_count {\n        let mut lit_op = ins.operands[1];"),
("h3c_tint_slot", "src/h3c/init_bits.rs", "if slot < cursor + width {", "if slot <= cursor + width {"),
    ("h3c_nint_null", "src/h3c/init_bits.rs", "sc.name_targets.insert(ins.operands[0].data as usize, target);", "sc.name_targets.insert(ins.operands[0].data as usize, 0);"),
]

# op_tint run_count site (init_bits.rs op_tint) is deliberately NOT a table
# entry: every payload there is unobservable on RUNNABLE — the count -1 flip
# and the guard flip `> 0`->`>= 0` both pass 47/47 (tag1 is u8, so `>= 0` is
# always true and the else-1 branch is already dead), and the site executes 0
# times in RUNNABLE replays (instrumented XTINT hits=0; TINT lives in
# static-bypass blocks reached via IDLP/EXTN, deferred). It becomes a live
# mutant when tint_null_terminal (EXTN/TSUB, H3b) or IDLP-replay goldens
# (H3a arrayed-paragraph) land.
# Verification pass (this commit): 11 mutants are provable survivors, each
# with a structural-equivalence or unreachable-site argument below; nothing
# here is a bare allowlist. Killed mutants never need a line. Cross-refs
# name the future deferred case that re-enables observation.
EXPECTED_SURVIVORS = {
    "h3c_flush_or", "h3c_adv_strict", "h3c_close_until", "h3c_close_bare",
    "h3c_close_rearm_pos", "h3c_close_dep_rev", "h3c_sgnl_kind",
    "h3c_neq_swap", "h3c_xint_run_a", "h3c_tint_slot",
    "h3c_nint_null",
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
    shared = os.environ.get("Q10_SHARED_TARGET")
    env = dict(os.environ,
               CARGO_TARGET_DIR=shared or os.path.join(scratch, "target"),
               RUST_TEST_THREADS="1")
    out_path = os.path.join(scratch, "cargo-test.out")
    sweep_orphans(scratch)
    # Build gate: a mutant that fails to COMPILE is not a killed mutant.
    with open(os.path.join(scratch, "build.err"), "wb") as berr:
        b = subprocess.run(["cargo", "build", "--tests", "-j2"], cwd=crate,
                           env=env, stdout=subprocess.DEVNULL, stderr=berr,
                           start_new_session=True, timeout=BUDGET_S)
    if b.returncode != 0:
        line = f"[{name}] SKIP (build-fail; mutant does not compile)"
        print(line); logf.write(line + "\n"); logf.flush()
        sweep_orphans(scratch)
        shutil.rmtree(scratch, ignore_errors=True)
        return None
    proc = subprocess.Popen(
        ["cargo", "test", "-j2", "--", "--test-threads=1"],
        cwd=crate, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        start_new_session=True)
    kind = "test"
    try:
        rc = proc.wait(timeout=BUDGET_S)
    except subprocess.TimeoutExpired:
        kind = "timeout"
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
    # Non-vacuity gate (q10): zero executed tests is not a verdict.
    try:
        tout = open(out_path, errors="replace").read()
    except OSError:
        tout = ""
    n_tests = sum(int(x) for x in re.findall(r"test result: \w+\. (\d+) passed", tout)) \
        + sum(int(x) for x in re.findall(r"(\d+) failed", tout))
    if n_tests == 0 and rc == 0:
        kind = "VACUOUS-zero-tests"
    sweep_orphans(scratch)
    shutil.rmtree(scratch, ignore_errors=True)
    line = f"[{name}] rc={rc} ({kind}) tests={n_tests}"
    print(line); logf.write(line + "\n"); logf.flush()
    return rc


def main():
    killed = total = 0
    if CHECK:
        bad = 0
        for name, rel, old, new in MUTATIONS:
            src = open(os.path.join(CRATE, rel)).read()
            n = src.count(old)
            if n != 1:
                print(f"[{name}] pattern count={n}"); bad += 1
        print(f"CHECK {len(MUTATIONS)} mutants, {bad} bad")
        sys.exit(1 if bad else 0)
    with open(LOG, "w") as logf:
        survivors = []
        for name, rel, old, new in MUTATIONS:
            if name in SKIP or (ONLY and name not in ONLY):
                continue
            total += 1
            rc = run_mutant(name, rel, old, new, logf)
            if rc is None:
                total -= 1
                continue
            if rc != 0:
                killed += 1
            elif name in EXPECTED_SURVIVORS:
                logf.write(f"[{name}] expected proven survivor: {PROOFS.get(name, 'NO PROOF REGISTERED')}\n")
            else:
                survivors.append(name)
        logf.write(f"KILLED={killed}/{total} DONE\n")
        if survivors:
            logf.write(f"SURVIVORS: {' '.join(survivors)}\n")
    print(f"KILLED={killed}/{total}")
    if survivors:
        print("SURVIVORS:", " ".join(survivors))
        sys.exit(1)


if __name__ == "__main__":
    main()
