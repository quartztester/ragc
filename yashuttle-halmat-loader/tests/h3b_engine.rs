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
/// sw-162 re-probed all 25 still-red on 6e35c6f (post sw-161); sw-164
/// promoted outer164, read_skip_column, read_tab, errfix_matrix (BFNC
/// 26/40/49); sw-165 promoted matvec, vec, ext04c_products, read_structure,
/// tasn_array_terminal (container ops); sw-163 promoted read_array,
/// add154 (arrayed-paragraph replay) — 14 remain; reasons carry the exact
/// current engine error + HALMAT word # (see NOTES sw-162/163/164/165).
const DEFERRED: &[(&str, &str)] = &[
    // add154 PROMOTED by sw-163: ADLP whole-array SYT element capture
    // replays byte-exact via the paragraph hook in sched_step + stock's
    // arrayed per-element write path (interp.c 1367-1370, 14602-14617).
    // array_of_vector PROMOTED by sw-170: h3lite ensure() registers the
    // AOV (rows,cols) from the populated container entry (stock
    // ensure_container AOV arm, interp.c 1707-1739) so the (I,*) slices
    // take the row branch, and BFNC 28 ABVAL uses the vendored
    // hal_sqrt_single AP-101S port (stock case 28, interp.c 10870+).
    // bit_index PROMOTED by sw-170: h3lite dsub gained the stock
    // single-index BIT gate (interp.c 7557-7577) emitting VacSlot::BRef;
    // bitpart_raw honors the -1 scalar offset (interp.c 1016-1032).
    // read_array PROMOTED by sw-163: the arrayed-paragraph replay wiring
    // in sched_step (stock interp_step hook, interp.c 14602-14617) made
    // its whole-array READ element capture replay byte-exact.
    // bit_index__b PROMOTED by sw-170: same single fix as bit_index
    // (boundary stdin runs through the same stock-gated BRef arm).
    // bitconcat257 PROMOTED by sw-170 (sw-171 re-probe scope): the two
    // stock bitpart-ref arms landed in h3lite dsub() — DATA$(*:a TO b)/
    // (*:w AT p) array-element select (interp.c 6910-6985) and DATA$(i:j)
    // element-plus-bit-sub-index (7706-7731) — plus BCAT's bitpart_ref
    // width arm (9355-9359). The >36-bit concat chain is now validated
    // end-to-end by this golden (AVERAGE= truncation included).
    ("char_subscript", "CHAR subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit", "struct/subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit__b", "struct/subscript operand (qual 0) (boundary stdin): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    // stock baseline is a FAIL rc=1 (PMHD/PMAR/PMIN pre-compiled PROGRAM-MAP
    // pseudo-ops); pinned as a capture-only golden per H3-PLAN section 4.
    ("ext10_percent", "PMHD/PMAR/PMIN capture-only (stock baseline FAIL rc=1); engine stops at 'PROGRAM-MAP pseudo-op is not executable' w#16"),
    // matrix_col_assign PROMOTED by sw-170c (sw-172 fold recipe): dsub's
    // AST column branch now emits the writable VacSlot::CRef twin
    // (wref=(base,c,cols), stock interp.c 6886-6910/7831-7897) beside the
    // snapshot DsubRef::Row; M's MASN'd runtime shape already lands via
    // ensure()'s SytEntry fallback (sw-170a). VSPR read + strided VASN
    // scatter byte-exact; (b) of the recipe needed no new code.
    ("outer170_vecinit", "h3lite FCAL VECTOR return: VAC92 holds Sc not container w#95"),
    ("outer_struct", "READ-XPT landed sw-165; residual h3lite FCAL VECTOR return + per-copy struct READ w#45"),
    ("reformat_csz", "DSUB QUAL_CSZ character slice: 'operand qualifier 8 not yet implemented in this context' w#125 (BFNC 40 ported sw-164; was selector 40 w#96)"),
    ("unit_vcrs_fpu_leak", "MVPR 2-operand landed sw-165; deck now blocks at w#49 BFNC selector 27 (UNIT/INVERSE/TRANSPOSE)"),
    ("vsum", "assumed-size ARRAY(*) alloc landed sw-165 (ensure_container); residual h3lite FCAL bind lacks !elements size-from-argument branch (h3lite/mod.rs:745) w#80"),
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


