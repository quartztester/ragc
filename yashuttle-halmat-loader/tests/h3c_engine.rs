//! H3c goldens: class-7/8 + scheduler fixtures replayed byte-exact against
//! the STOCK captures in oracle/h3c/goldens/ (gen_h3c_goldens.sh runs the
//! stock yaHALMAT2 under `--time-scale 100000` twice and requires identical
//! bytes). Driven through the real crate wiring (the BEGIN/END H3C WIRING
//! mount in interp.rs) — no forked engine, no shadow includes.

use std::path::Path;
use yashuttle_halmat_loader::interp::h3c::{self, Sched3c};
use yashuttle_halmat_loader::*;

fn replay(dir: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let base = format!("oracle/h3c/fixtures/{dir}");
    let prog = halmat_load(&format!("{base}/halmat.bin")).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let litfile = format!("{base}/litfile0.bin");
    let lits = if Path::new(&litfile).exists() {
        let mem = format!("{base}/COMMON0.out.bin.gz");
        let lits = if Path::new(&mem).exists() {
            halmat_literal_load(&litfile, Some(&mem))
        } else {
            halmat_literal_load(&litfile, None)
        }
        .unwrap_or_else(|e| panic!("{dir}: litfile: {e}"));
        Some(lits)
    } else {
        None
    };
    let sympath = format!("{base}/COMMON0.out");
    let symtab = if Path::new(&sympath).exists() {
        Some(halmat_symtab_load(&sympath).unwrap_or_else(|e| panic!("{dir}: symtab: {e}")))
    } else {
        None
    };
    let mut it = Interp::new(&prog, lits.as_ref(), symtab.as_ref());
    let mut sc = Sched3c::new(&prog);
    let rc = h3c::sched3c_run(&mut it, &mut sc);
    (it.out.clone(), it.stderr_bytes.clone(), rc)
}

/// Byte-exact replay against the stock goldens.
fn check(name: &str) {
    let (out, err, rc) = replay(&format!("test_{name}"));
    let want = std::fs::read(format!("oracle/h3c/goldens/test_{name}.out"))
        .unwrap_or_else(|e| panic!("golden test_{name}.out: {e} (run oracle/h3c/gen_h3c_goldens.sh)"));
    assert_eq!(rc, 0, "{name}: nonzero exit {rc}: {}", String::from_utf8_lossy(&err));
    assert!(err.is_empty(), "{name}: interpreter error: {}", String::from_utf8_lossy(&err));
    if want != out {
        panic!(
            "{name}: golden mismatch\n  want: {:?}\n  got:  {:?}",
            String::from_utf8_lossy(&want),
            String::from_utf8_lossy(&out)
        );
    }
}

// Deck: 64 pinned fixtures; 54 replay on-branch. The rest are blocked by
// arms the sibling waves own (each names its blocker) — their stock goldens
// stay pinned in-repo for the merge-queue-7 regression. The `datetime`
// fixture is NOT pinned: it prints DATE()/CLOCKTIME() wall-clock values
// that differ every run (byte-stable goldens impossible; co-run-only per
// H3-PLAN §4).
const RUNNABLE: [&str; 58] = [
    "canc", "canc_control", "cancel_dormant", "cancel_named_list", "countup2",
    "nested_task_schedule", "prio", "sched_after", "sched_at", "sched_every",
    "sched_every_wait", "sched_high", "sched_in", "sched_low", "sched_on",
    "sched_self_on", "sched_stopping_only", "sched_until_event_between",
    "sched_while", "sched_while_reset", "self_cancel", "sgnl", "wait_dependent",
    "wait_until", "eint", "better222",
    // Poison-boundary rows added after the first H3c matrix run: cost/tick
    // boundaries and simultaneous-ready orderings the pre-captured rows
    // never put on a scheduler transition (they kill the cost/pick/prio/
    // close/schd/wait mutants that previously survived — see poison_h3c.py).
    "cost_wake_boundary", "cost_grid", "on_selfrearm", "rearm_entry", "dep_gate", "term_ghost", "wait_for_event", "realtime_wait", "repeat_after_until", "scalar_cmp", "ready_order", "until_boundary", "bare_repeat",
    "on_reentry", "dependent_parent", "staggered_in", "at_every_phase",
    "until_absolute", "clos_drift",
    // Stale-DEFERRED replay (sw-155): these now replay byte-exact against
    // the committed goldens on 0b5548e — un-deferred, each proof in NOTES.md.
    "sched_on_compound", "sched_on_compound_or", "sched_until_compound",
    "wait_for_compound", "arrinit_types", "init8", "char",
    "matrix_identity_init", "integer_wrap",
    // sw-155-ops2 (h3ops2 family): ERON/BFNC/SFST-SET/EXTN un-defers.
    "eron_event", "on_error_scope_task", "runtime", "tint_null_terminal",
];

// Stale-DEFERRED replay vs committed goldens at 0b5548e (sw-155): the 10
// below are still red — per-case reason (probe: full-file replay, one test
// per case, 9 passed / 10 failed):
//   eron_event: rc=1 — opcode 0x03C (ERON) not ported (HALMAT word #24).
//   on_error_scope_task: rc=1 — opcode 0x03C (ERON) not ported (word #21).
//   runtime: rc=1 — opcode 0x04A (BFNC) not ported (word #9).
//   exclusive_cutoff: rc=0 but stdout diff — port re-enters P while stock
//     blocks the second call ("IN P" printed twice vs golden once).
//   exclusive_serialized: rc=0 but stdout diff — port interleaves B's
//     ENTER/LEAVE P where stock serializes (missing B TRY/LEAVE ordering).
//   reentrant_automatic: rc=0 but stdout diff — RA=1.0E+01/RB=2.0E+01 vs
//     golden RA=2.0E+01/RB=0.0 (AUTOMATIC frame swap not applied).
//   bit_array_dsub: rc=1 — opcode 0x045 (SFST) not ported (word #210).
//   tint_null_terminal: rc=1 — opcode 0x001 (EXTN) not ported (word #8).
//   demo_users_manual: rc=1 — opcode 0x01B (TSUB) not ported
//     (word #109).
//   examplen180: rc=1 — opcode 0x01B (TSUB) not ported (word #26).
// sw-155-ops2 un-defers eron_event/on_error_scope_task (ERON 0x03C),
// runtime (BFNC 0x04A RUNTIME) and tint_null_terminal (EXTN 0x001 + XPT):
// byte-exact against the committed goldens, per-opcode notes in NOTES.md
// (h3ops2 section). bit_array_dsub got past SFST/SFND/SFAR (0x045-0x047,
// now ported) but is still blocked on the sibling branch's VSHP (0x042).
// sw-160 re-probe on e59f9b1 (row-15 closed, post ops2): all 6 still red,
// replayed byte-for-byte through sched3c_run against the committed goldens;
// exact live blocker in each tuple below.
const DEFERRED: [(&str, &str); 6] = [
    ("bit_array_dsub", "sw-160 remeasure @e59f9b1: rc=1 'container operand in scalar context' (HALMAT word #222) — row-slice/row-view of the VSHP-shaped container still unmodeled (h3a SASN-stream row quirk family); VSHP/SFST/SFND/EXTN themselves all run now"),
    ("exclusive_cutoff", "sw-160 remeasure @e59f9b1: rc=1 'H3lite: nested CALL brackets not ported' (word #54) — EXCLUSIVE body P contains a nested CALL; deck now dies there (old 'port re-enters P' stdout diff unreachable: only 3 of 5 golden lines emitted)"),
    ("exclusive_serialized", "sw-160 remeasure @e59f9b1: rc=1 'H3lite: nested CALL brackets not ported' (word #54) — same nested-CALL wall as exclusive_cutoff; golden needs 8+ lines of serialized ENTER/LEAVE trace, port stops at line 3"),
    ("reentrant_automatic", "sw-160 remeasure @e59f9b1: rc=1 'H3lite: nested CALL brackets not ported' (word #67) — AUTOMATIC frame-swap path now blocked earlier than the old RA/RB value diff: deck dies before printing anything"),
    ("demo_users_manual", "sw-160 remeasure @e59f9b1: rc=1 unchanged — 'EXTN: mid-path (multi-hop) qualified references not ported' (word #112); the ONE corpus deck with a real mid-path qualified chain; single-hop EXTN/TSUB/struct-WRITE all run"),
    ("examplen180", "sw-160 remeasure @e59f9b1: rc=1 unchanged — 'BEQU/BNEQ: both operands must be BIT' (word #129); TSUB path from the old reason runs"),
];

macro_rules! h3c_golden {
    ($name:ident) => {
        #[test]
        fn $name() {
            check(stringify!($name));
        }
    };
}

h3c_golden!(canc);
h3c_golden!(canc_control);
h3c_golden!(cancel_dormant);
h3c_golden!(cancel_named_list);
h3c_golden!(countup2);
h3c_golden!(nested_task_schedule);
h3c_golden!(prio);
h3c_golden!(sched_after);
h3c_golden!(sched_at);
h3c_golden!(sched_every);
h3c_golden!(sched_every_wait);
h3c_golden!(sched_high);
h3c_golden!(sched_in);
h3c_golden!(sched_low);
h3c_golden!(sched_on);
h3c_golden!(sched_self_on);
h3c_golden!(sched_stopping_only);
h3c_golden!(sched_until_event_between);
h3c_golden!(sched_while);
h3c_golden!(sched_while_reset);
h3c_golden!(self_cancel);
h3c_golden!(sgnl);
h3c_golden!(wait_dependent);
h3c_golden!(wait_until);
h3c_golden!(eint);
h3c_golden!(better222);
h3c_golden!(cost_wake_boundary);
h3c_golden!(cost_grid);
h3c_golden!(on_selfrearm);
h3c_golden!(rearm_entry);
h3c_golden!(term_ghost);
h3c_golden!(wait_for_event);
h3c_golden!(realtime_wait);
h3c_golden!(repeat_after_until);
h3c_golden!(scalar_cmp);

/// Error-path golden: P closes with an active DEPENDENT and stays gated,
/// so main's re-SCHEDULE of P at 0.3 hits stock Sec. 13.4 "already
/// active" (rc=1). The close_dep_rev mutant terminates P early, so the
/// reschedule succeeds and this pin goes green->red.
#[test]
fn dep_gate() {
    let (out, err, rc) = replay("test_dep_gate");
    assert_eq!(rc, 1, "dep_gate: expected stock already-active failure, rc={rc} err={}", String::from_utf8_lossy(&err));
    assert_eq!(String::from_utf8_lossy(&out), "P1\n", "dep_gate stdout");
    assert!(String::from_utf8_lossy(&err).contains("already active"), "dep_gate stderr: {}", String::from_utf8_lossy(&err));
}
h3c_golden!(ready_order);
h3c_golden!(until_boundary);
h3c_golden!(bare_repeat);
h3c_golden!(on_reentry);
h3c_golden!(dependent_parent);
h3c_golden!(staggered_in);
h3c_golden!(at_every_phase);
h3c_golden!(until_absolute);
h3c_golden!(clos_drift);
h3c_golden!(sched_on_compound);
h3c_golden!(sched_on_compound_or);
h3c_golden!(sched_until_compound);
h3c_golden!(wait_for_compound);
h3c_golden!(arrinit_types);
h3c_golden!(init8);
h3c_golden!(char);
h3c_golden!(matrix_identity_init);
h3c_golden!(integer_wrap);
h3c_golden!(eron_event);
h3c_golden!(on_error_scope_task);
h3c_golden!(runtime);
h3c_golden!(tint_null_terminal);

/// Every pinned golden (deferred fixtures included: the pins gate the
/// parent merge regression even while the on-branch engine cannot execute
/// their H3b/H3a-blocked ops yet) must exist on disk, and deck.txt must
/// list exactly RUNNABLE + DEFERRED.
#[test]
fn goldens_complete() {
    let deck: Vec<String> = std::fs::read_to_string("oracle/h3c/deck.txt")
        .unwrap()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let listed: Vec<&str> = RUNNABLE.iter().copied().chain(DEFERRED.iter().map(|(n, _)| *n)).collect();
    assert_eq!(deck.len(), listed.len(), "deck.txt vs RUNNABLE+DEFERRED size");
    for n in &listed {
        assert!(deck.iter().any(|d| d == n), "{n} missing from deck.txt");
        for ext in ["out", "err"] {
            let p = format!("oracle/h3c/goldens/test_{n}.{ext}");
            assert!(Path::new(&p).exists(), "missing golden {p}");
        }
    }
}

/// Regression: the H3a class-0 golden set must replay bit-identically
/// through sched3c_run (multi-task loop degenerated to single primal) —
/// this is what makes the run() delegation in interp.rs safe.
#[test]
fn h3a_regression_under_scheduler() {
    for name in ["repeat", "case_else", "cfor", "dfor_zero", "dfor_until_posttest", "for_list", "if_wrap"] {
        let base = format!("tests/fixtures/test_{name}");
        let prog = halmat_load(&format!("{base}/halmat.bin")).unwrap_or_else(|e| panic!("{name}: {e}"));
        let litfile = format!("{base}/litfile0.bin");
        let lits = if Path::new(&litfile).exists() {
            let mem = format!("{base}/COMMON0.out.bin.gz");
            let l = if Path::new(&mem).exists() {
                halmat_literal_load(&litfile, Some(&mem))
            } else {
                halmat_literal_load(&litfile, None)
            }
            .unwrap_or_else(|e| panic!("{name}: litfile: {e}"));
            Some(l)
        } else {
            None
        };
        let sympath = format!("{base}/COMMON0.out");
        let symtab = if Path::new(&sympath).exists() {
            Some(halmat_symtab_load(&sympath).unwrap())
        } else {
            None
        };
        let mut it = Interp::new(&prog, lits.as_ref(), symtab.as_ref());
        let mut sc = Sched3c::new(&prog);
        let rc = h3c::sched3c_run(&mut it, &mut sc);
        let want = std::fs::read(format!("tests/golden/interp_{name}.out")).unwrap();
        assert!(it.stderr_bytes.is_empty(), "{name}: {}", String::from_utf8_lossy(&it.stderr_bytes));
        assert_eq!(rc, 0, "{name}: rc={rc}");
        assert_eq!(want, it.out, "{name}: H3a golden changed under sched3c_run");
    }
}
