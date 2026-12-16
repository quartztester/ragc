//! H3b golden-deck replay: every fixture under oracle/h3b/fixtures must
//! replay byte-exact (stdout+stderr+rc) against its stock-captured golden.
//!
//! Cases the H3b wave has NOT yet ported are listed in DEFERRED with a
//! machine-checkable reason: the case must still FAIL the byte-exact check
//! (drift guard both ways: an accidental behavior change AND a silent fix
//! that should promote the case are both detected). Deleting a DEFERRED
//! line is how a case gets promoted. ext10_percent is capture-only: the
//! stock baseline itself fails (PMHD/PMAR/PMIN capture, H3-PLAN section 4).
#![allow(dead_code, unused_imports)]
use std::fs;
use std::path::{Path, PathBuf};
use yashuttle_halmat_loader::interp::Interp;
use yashuttle_halmat_loader::{literal, loader, symtab};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle/h3b")
}

fn read_maybe(p: &Path) -> Vec<u8> {
    fs::read(p).unwrap_or_default()
}

/// Run fixture through the engine. Returns (stdout, stderr, rc).
fn replay(case: &str, stdin_file: &str, argv: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let base = root().join("fixtures").join(format!("test_{case}"));
    let bs = base.to_string_lossy().into_owned();
    let prog = loader::halmat_load(&format!("{bs}/halmat.bin")).unwrap_or_else(|e| panic!("{case}: {e}"));
    let litfile = format!("{bs}/litfile0.bin");
    let memfile = format!("{bs}/COMMON0.out.bin.gz");
    let lits = if Path::new(&litfile).exists() {
        Some(
            literal::halmat_literal_load(
                &litfile,
                if Path::new(&memfile).exists() { Some(&memfile) } else { None },
            )
            .unwrap_or_else(|e| panic!("{case}: litfile: {e}")),
        )
    } else {
        None
    };
    let sympath = format!("{bs}/COMMON0.out");
    let symtab = if Path::new(&sympath).exists() {
        Some(symtab::halmat_symtab_load(&sympath).unwrap_or_else(|e| panic!("{case}: symtab: {e}")))
    } else {
        None
    };
    let mut it = Interp::new(&prog, lits.as_ref(), symtab.as_ref());
    if !stdin_file.is_empty() {
        let sf = stdin_file.strip_prefix("stdin/").unwrap_or(stdin_file);
        it.set_stdin(read_maybe(&root().join("stdin").join(sf)));
    }
    // file: stock run used --raf=B,<recsize>,1,rafdata.bin (fixture-local).
    if argv.contains("rafdata.bin") {
        let rec: i32 = argv.split(',').nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
        it.set_raf(rec, &base.join("rafdata.bin"));
    }
    let rc = it.run();
    (it.out.clone(), it.stderr_bytes.clone(), rc)
}

/// Deferred ledger: (case, reason). Reasons name the unported mechanism.
/// All 25 re-probed still-red on 6e35c6f (post sw-161) by sw-162; reasons
/// carry the exact current engine error + HALMAT word # (see NOTES sw-162).
const DEFERRED: &[(&str, &str)] = &[
    ("add154", "ADLP whole-array SYT capture: 'H3a: SYT index 3 is a whole ARRAY/VECTOR/MATRIX' w#11"),
    ("array_of_vector", "AOV container element write: 'cannot assign container of wrong shape' w#72"),
    ("bit_index", "READ BIT subscript + BITINDEX: silent — rc=0, zero stdout (BIT branch never fires)"),
    ("read_array", "ADLP whole-array READ element capture: 'H3a: SYT index 3 is a whole ARRAY/VECTOR/MATRIX' w#11"),
    ("bit_index__b", "READ BIT subscript + BITINDEX (boundary stdin): silent — rc=0, zero stdout"),
    ("bitconcat257", "BIT CONCAT >36-bit path; now fails earlier: 'H3a: SYT index 2 is a whole ARRAY/VECTOR/MATRIX' w#6"),
    ("char_subscript", "CHAR subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit", "struct/subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit__b", "struct/subscript operand (qual 0) (boundary stdin): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("errfix_matrix", "ERON/fixup subsystem + ERSE: 'BFNC: selector 49 (UNIT/INVERSE/TRANSPOSE) not ported' w#33"),
    ("ext04c_products", "matrix product precision fixups: 'MTRA: expected 2 operands' w#59"),
    // stock baseline is a FAIL rc=1 (PMHD/PMAR/PMIN pre-compiled PROGRAM-MAP
    // pseudo-ops); pinned as a capture-only golden per H3-PLAN section 4.
    ("ext10_percent", "PMHD/PMAR/PMIN capture-only (stock baseline FAIL rc=1); engine stops at 'PROGRAM-MAP pseudo-op is not executable' w#16"),
    ("matrix_col_assign", "MASN column-destination qualifier 0: 'container operand expected (not a plain value)' w#38"),
    ("matvec", "xADD VAC result + matrix/vector mixed shapes: 'MMPR: expected 3 operands' w#167"),
    ("outer164", "BFNC built-in selector dispatch: 'BFNC: selector 26 not ported' w#46"),
    ("outer170_vecinit", "EXTN/structure external ops: 'container operand expected (not a plain value)' w#95"),
    ("outer_struct", "EXTN/structure external ops: 'READ: XPT operand does not reference an EXTN result' w#45"),
    ("read_skip_column", "BFNC built-in selector dispatch: 'BFNC: selector 26 not ported' w#30"),
    ("read_structure", "EXTN/structure external ops: 'READ: XPT operand does not reference an EXTN result' w#16"),
    ("read_tab", "BFNC built-in selector dispatch: 'BFNC: selector 26 not ported' w#42"),
    ("reformat_csz", "BFNC built-in selector dispatch: 'BFNC: selector 40 not ported' w#96"),
    ("tasn_array_terminal", "EXTN/structure external ops: 'READ: XPT operand does not reference an EXTN result' w#18"),
    ("unit_vcrs_fpu_leak", "VCRS single-precision FPU rounding path: 'MVPR: expected 3 operands' w#41"),
    ("vec", "VCRS 2-op VAC result: 'VCRS: expected 3 operands' w#80"),
    ("vsum", "container element indexing for vector sums: 'call: argument shape does not match parameter 4' w#80"),
];

fn is_deferred(case: &str) -> Option<&'static str> {
    DEFERRED.iter().find(|(c, _)| *c == case).map(|(_, r)| *r)
}

fn fixture_count() -> usize {
    fs::read_dir(root().join("fixtures"))
        .expect("fixtures dir")
        .filter(|e| e.as_ref().map(|e| e.path().is_dir()).unwrap_or(false))
        .count()
}

#[test]
fn h3b_deck_all() {
    let man = fs::read_to_string(root().join("manifest.tsv")).expect("manifest.tsv");
    let mut checked = 0usize;
    let mut deferred_red = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();

    for line in man.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 {
            continue;
        }
        let (case, stdin_file, argv) = (cols[0], cols[3], cols[4]);
        let argv = if argv == "-" { "" } else { argv };
        seen.push(case);
        // Deferred cases may legitimately panic inside unported paths;
        // catch so one red case does not abort the deck.
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            replay(case, stdin_file, argv)
        }));
        let (out, err, rc) = match ran {
            Ok(v) => v,
            Err(_) => (Vec::new(), Vec::from(b"engine panic".as_slice()), -1),
        };
        let gd = root().join("goldens");
        let want_out = read_maybe(&gd.join(format!("test_{case}.out")));
        let want_err = read_maybe(&gd.join(format!("test_{case}.err")));
        let want_rc = read_maybe(&gd.join(format!("test_{case}.rc")))
            .first()
            .map(|b| (b - b'0') as i32)
            .unwrap_or(0);
        let matches = out == want_out && err == want_err && rc == want_rc;
        if let Some(reason) = is_deferred(case) {
            assert!(
                !matches,
                "deferred case {case} ({reason}) now matches the golden — \
                 promote it: delete its DEFERRED line"
            );
            deferred_red += 1;
            continue;
        }
        if !matches {
            let d = out.len().min(want_out.len());
            let p = (0..d).find(|&i| out[i] != want_out[i]).unwrap_or(d);
            failures.push(format!(
                "{case}:\n  stdout {:?} vs {:?} (first diff @ {p})\n  stderr {:?} vs {:?}\n  rc {rc} vs {want_rc}",
                String::from_utf8_lossy(&out),
                String::from_utf8_lossy(&want_out),
                String::from_utf8_lossy(&err),
                String::from_utf8_lossy(&want_err),
            ));
        }
        checked += 1;
    }
    assert_eq!(seen.len(), fixture_count(), "manifest/fixtures dir disagree");
    if !failures.is_empty() {
        panic!(
            "{} of {} deck cases fail\n\n{}",
            failures.len(),
            checked + failures.len(),
            failures.join("\n\n")
        );
    }
    assert!(checked >= 15, "green deck too small: {checked}");
    eprintln!("h3b deck: {checked} green byte-exact, {deferred_red} deferred (known-red)");
}


