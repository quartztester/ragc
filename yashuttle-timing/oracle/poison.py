#!/usr/bin/env python3
"""sw-149 poison matrix for yashuttle-timing (#48 row 13).

One mutation per run into yashuttle-timing/src/*.rs; each MUST turn at
least one cargo test red. Whole-table anchor pre-flight requires each
pattern exactly once, then restores from a byte backup. Each mutant gets
its own CARGO_TARGET_DIR in a fresh mkdtemp under SCRATCH_ROOT (was: one
shared dir across mutants AND concurrent agents). cargo runs in its own
session; a wall-timeout SIGKILLs the whole process group (killpg) — the
old retry-on-lock loop was the symptom of orphan cargo holding the shared
target's lock and is gone. Log: <crate>/logs/sw149_poison_timing.log,
`[NAME] rc=N`, terminated by DONE. Not a fleet-wide tool — this crate only.
"""
import os, shutil, signal, subprocess, sys, tempfile

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATE = os.path.join(REPO, "yashuttle-timing")
SRC = os.path.join(CRATE, "src")
SCRATCH = os.environ.get("SCRATCH_ROOT") or tempfile.gettempdir()
LOG = os.path.join(CRATE, "logs",
                   f"sw155_poison_timing.{os.getpid()}.log")  # unique default (#48 P2)
TIMEOUT_S = 600

SCHED = "schedule.rs"
TIMING = "timing.rs"

# (name, file, old, new)
MUTATIONS = [
    # --- schedule.rs dispatch core ---
    ("pri_tie_ge", SCHED,
     "if best == -1 || t.priority > self.tasks[best as usize].priority",
     "if best == -1 || t.priority >= self.tasks[best as usize].priority"),
    ("every_drifts_to_now", SCHED,
     "next = self.tasks[ri].wake_deadline_us;\n                while next <= cpu.elapsed_time_us {\n                    next += self.tasks[ri].repeat_interval_us;\n                }",
     "next = cpu.elapsed_time_us + self.tasks[ri].repeat_interval_us;"),
    ("no_fast_forward", SCHED,
     "cpu.elapsed_time_us = earliest;",
     "return;"),
    ("not_opcode_flip", SCHED,
     "if opcode == 0x1800 {",
     "if opcode == 0x1801 {"),
    ("or_chain_as_and", SCHED,
     "if !is_and && active {\n                return true;",
     "if !is_and && active {\n                return false;"),
    ("no_parent_cascade", SCHED,
     "self.notify_dependent_finished(cpu, pi); // cascade further up",
     "// poisoned: no upward cascade"),
    ("active_flag_wrong_bit", SCHED,
     "hw |= 1;\n        } else {\n            hw &= !1;",
     "hw |= 2;\n        } else {\n            hw &= !2;"),
    ("restore_bank0", SCHED,
     "cpu.psw.load(ctx.psw1, ctx.psw2);\n        let bank = cpu.psw.reg_set();",
     "cpu.psw.load(ctx.psw1, ctx.psw2);\n        let bank = 0;"),
    ("primal_fresh_dispatch", SCHED,
     "self.tasks[idx as usize].state = TASK_STATE_RUNNING;\n        self.tasks[idx as usize].has_run = true;\n        self.running_idx = idx;",
     "self.tasks[idx as usize].state = TASK_STATE_RUNNING;\n        self.tasks[idx as usize].has_run = false;\n        self.running_idx = idx;"),
    ("wdep_frees_parent", SCHED,
     "self.tasks[ri].pending_close_after_dependents = false; // resume, don't free",
     "self.tasks[ri].pending_close_after_dependents = true;"),
    ("terminate_no_cascade", SCHED,
     "for k in kids {\n            self.terminate_idx_and_dependents(cpu, k);\n        }",
     "// poisoned: no descendant terminate cascade"),
    ("until_time_strict_gt", SCHED,
     "&& cpu.elapsed_time_us >= t.until_time_us;",
     "&& cpu.elapsed_time_us > t.until_time_us;"),
    ("until_time_not_ff_candidate", SCHED,
     "if t.state == TASK_STATE_DORMANT\n                    && t.has_until_time\n                    && (earliest < 0.0",
     "if false && t.has_until_time\n                    && (earliest < 0.0"),
    ("lock_waiter_never_granted", SCHED,
     "if code_id != 0 {\n                    self.grant_code_lock(code_id, best);",
     "if code_id != 0 && false {\n                    self.grant_code_lock(code_id, best);"),
    # --- timing.rs ---
    ("floor_half_us", TIMING,
     "pub const INSTR_TIME_UNKNOWN_US: f64 = 0.25;",
     "pub const INSTR_TIME_UNKNOWN_US: f64 = 0.5;"),
    ("srr_no_mod32", TIMING,
     "if nm == \"SRR\" { return 0.65 + 0.1 * ((pre_n % 32) as f64); }",
     "if nm == \"SRR\" { return 0.65 + 0.1 * (pre_n as f64); }"),
    ("mvh_adjacent_off", TIMING,
     "src_addr.wrapping_sub(dest_addr) == 1",
     "src_addr.wrapping_sub(dest_addr) == 0"),
    ("odd_r_rows_off", TIMING,
     "if odd_r {\n        if nm == \"DR\" { return 4.675; }",
     "if odd_r && false {\n        if nm == \"DR\" { return 4.675; }"),
    ("lxa_earlyout_inverted", TIMING,
     "if dse_now != pre_n {\n            return -1.0;\n        }",
     "if dse_now == pre_n {\n            return -1.0;\n        }"),
    ("pass2_m_odd_row", TIMING,
     "if see_poo { PLAIN_TIMES[31] } else { PLAIN_TIMES[54] }",
     "if see_poo { PLAIN_TIMES[30] } else { PLAIN_TIMES[54] }"),
    ("icr_load_counter1_row", TIMING,
     "0x08 => 3.5,  // load counter 1",
     "0x08 => 3.75,  // load counter 1"),
    ("ispc_cutoff_five", TIMING,
     "if v.df_get(b'x') >= 4 {",
     "if v.df_get(b'x') >= 5 {"),
    ("me_short_form_off", TIMING,
     "} else if nm == \"ME\" && v.nia_incr == 1 {",
     "} else if nm == \"ME\" && false {"),
    ("xt_pick_no_na_fallback", TIMING,
     "if x < 0.0 {\n        t[0]\n    } else {\n        x\n    }",
     "x"),
]

def run_tests(target_dir, cwd):
    env = dict(os.environ, CARGO_TARGET_DIR=target_dir, RUST_TEST_THREADS="1")
    p = subprocess.Popen(["cargo", "test", "-j2", "-p", "yashuttle-timing", "--offline"],
                         cwd=cwd, env=env, stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        return p.wait(timeout=TIMEOUT_S)
    except subprocess.TimeoutExpired:
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)  # hang == killed; no orphan lock
        p.wait()
        return "TIMEOUT(hang)"

def main():
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    # RAGC #48 P0: mutate a scratch COPY of the crate (the old
    # rmtree(SRC)+copytree(backup) over the live src/ corrupted the
    # checkout under concurrency or a mid-window kill).
    filt = sys.argv[1] if len(sys.argv) > 1 else ""
    sel = [m for m in MUTATIONS if not filt or filt in m[0]]
    if not sel:
        print(f"filter '{filt}' selected 0 mutants"); return 2
    sc = tempfile.mkdtemp(prefix="timing-poison.", dir=SCRATCH)
    dst = os.path.join(sc, "yashuttle-timing")
    tgt = os.path.join(sc, "target")  # one warm target dir, rebuilt per mutant
    results = []
    try:
        shutil.copytree(CRATE, dst,
                        ignore=shutil.ignore_patterns("target", ".git", "logs"))
        ssrc = os.path.join(dst, "src")
        # whole-table anchor pre-flight on the scratch bytes actually built
        for name, f, old, new in sel:
            c = open(os.path.join(ssrc, f)).read().count(old)
            assert c == 1, f"{name}: anchor found {c}x in {f}"
        # baseline gate: unmutated scratch copy must be green or kills are meaningless
        rc = run_tests(tgt, dst)
        print(f"[baseline] rc={rc}", flush=True)
        if rc != 0:
            print("baseline red; sweep aborted"); return 2
        for name, f, old, new in sel:
            path = os.path.join(ssrc, f)
            s = open(path).read()
            try:
                open(path, "w").write(s.replace(old, new, 1))
                rc = run_tests(tgt, dst)
            finally:
                open(path, "w").write(s)  # belt-and-braces (scratch-local)
            results.append((name, rc))
    finally:
        shutil.rmtree(sc, ignore_errors=True)
    with open(LOG, "w") as fh:
        bad = 0
        for name, rc in results:
            line = f"[{name}] rc={rc}"
            if rc == 0:
                line += "  SURVIVED-VISIBLE"
                bad += 1
            print(line); fh.write(line + "\n")
        fh.write("DONE\n")
        print(f"{len(results) - bad}/{len(results)} killed")
        return 1 if bad else 0

sys.exit(main())
