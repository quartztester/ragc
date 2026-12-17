//! H3a interp goldens: tests/golden/interp_*.out is the STOCK yaHALMAT2
//! binary's raw stdout per class-0 fixture (oracle/hal/gen_interp_goldens.sh).
//! The Rust Interp replays each halmat.bin byte-for-byte.

use std::path::Path;
use yashuttle_halmat_loader::*;

fn replay(dir: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let base = format!("tests/fixtures/{dir}");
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
    let rc = it.run();
    (it.out.clone(), it.stderr_bytes.clone(), rc)
}

fn check(name: &str) {
    let (out, err, rc) = replay(&format!("test_{name}"));
    let want = std::fs::read(format!("tests/golden/interp_{name}.out"))
        .unwrap_or_else(|e| panic!("golden interp_{name}.out: {e} (run oracle/hal/gen_interp_goldens.sh)"));
    assert!(err.is_empty(), "{name}: interpreter error: {}", String::from_utf8_lossy(&err));
    assert_eq!(rc, 0, "{name}: nonzero exit {rc}");
    if want != out {
        panic!(
            "{name}: golden mismatch\n  want: {:?}\n  got:  {:?}",
            String::from_utf8_lossy(&want),
            String::from_utf8_lossy(&out)
        );
    }
}

#[test] fn interp_repeat() { check("repeat"); }
#[test] fn interp_case_else() { check("case_else"); }
#[test] fn interp_cfor() { check("cfor"); }
#[test] fn interp_dfor_zero() { check("dfor_zero"); }
#[test] fn interp_dfor_until_posttest() { check("dfor_until_posttest"); }
#[test] fn interp_for_list() { check("for_list"); }
#[test] fn interp_if_wrap() { check("if_wrap"); }

// sw-155 survivor-triage discriminator: non-diagonal 2-subscript DSUB
// (exec_dsub rows>0&&num==2 flatten + row-slice paths). Ported verbatim
// from sw-155-h3lite (stock-oracle golden, 2-run stable).
#[test] fn interp_dsub_flat() { check("dsub_flat"); }

/// H3b: fixtures may carry stdin.dat (READ device 5 = stock stdin).
fn replay_h3b(dir: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let base = format!("tests/fixtures/{dir}");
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
    let stdin = format!("{base}/stdin.dat");
    if Path::new(&stdin).exists() {
        it.set_stdin(std::fs::read(&stdin).unwrap());
    }
    let rc = it.run();
    (it.out.clone(), it.stderr_bytes.clone(), rc)
}

const H3B_DECKS: &[&str] = &[
    "reformat_csz", "bit", "demo_users_manual", "char_conv", "bitconcat257", "bit_conv",
    "vec", "array_of_vector", "errfix_matrix", "matvec", "vsum", "matrix_col_assign",
    "scalar_exp", "mtom", "unit_vcrs_fpu_leak", "subbit", "vtov", "stos", "int_arith2",
    "array2d", "array_of_matrix_write", "bit_array_dsub", "assign_array",
    "mismatch_array", "arr2d_ops", "proc_valname", "arr2d_wrap", "char_ops", "arrinit_types",
    "fcal_scalar_return", "read_skip_column", "readall_fixed_width", "read_vecmat",
    "read_semicolon", "h3b_matops", "h3b_readvec", "h3b_charsub", "h3b_arith", "h3b_bitops",
];

// Decks whose mechanism is not yet ported (ledger mirrors
// tests/h3b_engine.rs DEFERRED: each must STILL fail; delete a line to
// promote once the mechanism lands). Reasons in oracle/h3b NOTES ledger.
const H3B_DEFERRED: &[&str] = &[
    // assign_array PROMOTED by sw-165 (exec_one interp_step hook +
    // ARRAY(n) VECTOR(m) container; sw-162 re-probe had it red at
    // 'H3a: SYT index 5 is a whole ARRAY/VECTOR/MATRIX' w#18); sw-163's
    // tier-correct sched_step arrayed-paragraph replay lands the same
    // "#48 H3a row" mechanism — single promotion, both lanes credited.
    // mismatch_array PROMOTED by sw-170: h3lite read_ref resolves a
    // DsubRef::Row slice to base + arrayed_index % count per stock's
    // is_container arm (interp.c 1052-1099), so the ADLP-replayed SNEQ
    // reads real row elements instead of falling through to the phantom
    // None=>Int(0) zero (all 4x4 comparison pairs byte-exact).
    // array_of_matrix_write PROMOTED by sw-163: the tier-correct
    // sched_step paragraph replay + stock-faithful replay_container_row
    // XXAR guard (aom||aov per interp.c 11703-11712) make the AOM
    // whole-array write byte-exact.
    // array_of_vector PROMOTED by sw-170 (see h3b_engine.rs): AOV shape
    // map in h3lite ensure() + ABVAL sel 28 on the vendored
    // hal_sqrt_single — byte-exact on both harnesses.
    // bitconcat257 PROMOTED by sw-170 (see h3b_engine.rs): the three
    // stock-cited bitpart arms (interp.c 6910-6985, 7706-7731, 9355-9359).
    // demo_users_manual PROMOTED by sw-163: the four seams (mid-path
    // EXTN keying, MATRIX slice ranges, AOM row views, INITIAL
    // materialization) + tier-correct sched_step paragraph replay close
    // it byte-exact; the h3b run() path reaches it through the same
    // sched3c loop.
    // h3b_charsub PROMOTED by sw-166: DSUB CHARACTER ctp + C$(n).
    // reformat_csz PROMOTED by sw-168: DSUB LIT-base to-partition
    // (h3lite) + BFNC 31/32 (LJUST/RJUST) close it byte-exact on both
    // harnesses (CSZ bounds sw-166, BFNC 40 sw-164).
    // unit_vcrs_fpu_leak PROMOTED by sw-168: hal_sqrt_single UNIT closes
    // it on both harnesses (h3b deck + sched3c replay).
    // vsum PROMOTED by sw-168: AOV row-slice container + RTRN container
    // store close it on both harnesses.
];

#[test]
fn interp_h3b_all() {
    let mut failed: Vec<String> = Vec::new();
    for name in H3B_DECKS {
        let deferred = H3B_DEFERRED.contains(name);
        // per-deck verdicts only: mixing earlier decks' failures into this
        // deck's is_red let mutants kill green decks unnoticed and blunted
        // the deferred promote-assert (found by the sw-154 poison matrix)
        let mut issues: Vec<String> = Vec::new();
        let (out, err, rc) = replay_h3b(&format!("test_{name}"));
        let want = match std::fs::read(format!("tests/golden/interp_h3b_{name}.out")) {
            Ok(w) => w,
            Err(e) => panic!("golden interp_h3b_{name}.out: {e} (run oracle/hal/gen_interp_goldens_h3b.sh)"),
        };
        if !err.is_empty() {
            issues.push(format!("{name}: interpreter error: {}", String::from_utf8_lossy(&err)));
        } else if rc != 0 {
            issues.push(format!("{name}: nonzero exit {rc}"));
        } else if want != out {
            let w = String::from_utf8_lossy(&want).to_string();
            let g = String::from_utf8_lossy(&out).to_string();
            let wd: Vec<&str> = w.lines().collect();
            let gd: Vec<&str> = g.lines().collect();
            let mut diff = String::new();
            for i in 0..wd.len().max(gd.len()) {
                let wl = wd.get(i).copied().unwrap_or("<none>");
                let gl = gd.get(i).copied().unwrap_or("<none>");
                if wl != gl {
                    diff.push_str(&format!("  line {i}: want [{wl}] got [{gl}]\n"));
                    if diff.lines().count() > 6 {
                        break;
                    }
                }
            }
            issues.push(format!("{name}: golden mismatch\n{diff}"));
        }
        let is_red = !issues.is_empty();
        if deferred {
            assert!(is_red, "deferred deck {name} now passes — promote: delete from H3B_DEFERRED");
            continue;
        }
        failed.extend(issues);
    }
    assert!(failed.is_empty(), "h3b goldens failed:\n{}", failed.join("\n"));
}