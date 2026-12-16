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
    ("array_of_vector", "ADLP replay + AOV container/slice landed sw-165; residual h3lite dsub AOV (rows,cols) shape map w#110 (I,*) slice + BFNC VNM sqrt lsb w#83"),
    ("bit_index", "READ BIT subscript + BITINDEX: silent — rc=0, zero stdout (BIT branch never fires)"),
    // read_array PROMOTED by sw-163: the arrayed-paragraph replay wiring
    // in sched_step (stock interp_step hook, interp.c 14602-14617) made
    // its whole-array READ element capture replay byte-exact.
    ("bit_index__b", "READ BIT subscript + BITINDEX (boundary stdin): silent — rc=0, zero stdout"),
    ("bitconcat257", "BIT CONCAT >36-bit path; now fails earlier: 'H3a: SYT index 2 is a whole ARRAY/VECTOR/MATRIX' w#6"),
    ("char_subscript", "CHAR subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit", "struct/subscript operand (qual 0): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    ("ctoi_invalid_digit__b", "struct/subscript operand (qual 0) (boundary stdin): 'H3lite: DSUB 2-subscript form not ported for SYT 2' w#21"),
    // stock baseline is a FAIL rc=1 (PMHD/PMAR/PMIN pre-compiled PROGRAM-MAP
    // pseudo-ops); pinned as a capture-only golden per H3-PLAN section 4.
    ("ext10_percent", "PMHD/PMAR/PMIN capture-only (stock baseline FAIL rc=1); engine stops at 'PROGRAM-MAP pseudo-op is not executable' w#16"),
    // matrix_col_assign sw-172 re-probe on b2d2a14: still red at w#38
    // "container operand expected (not a plain value)" — but the blocker
    // MOVED INTO the h3lite tier (old reason "residual h3lite DSUB AST
    // column slice (not interp.rs) w#38" now provably precise: the two
    // DSUB words (#30 M$(*,J) dest / #34 MM$(*,J) source) are claimed
    // unconditionally by h3lite (interp.rs:2099 claim + h3lite/mod.rs:172
    // OP_DSUB); dsub()'s AST column slice registers a snapshot-only
    // DsubRef::Row in synthetic storage (h3lite/mod.rs:612-625, key at
    // 624) with NO write-back descriptor, so self.vac stays empty and
    // resolve_container/store_container_dest never see the slice. Dest M's
    // runtime shape (MASN'd at w#25) also never lands in h3l.shape
    // (ensure() is symtab-only, h3lite/mod.rs:183-200), so #30 falls to
    // the scalar El branch (mod.rs:628). The store side needs NO port:
    // CRef scatter (interp.rs:3486) + stock-faithful column wref
    // (interp.rs:5559) already mirror stock interp.c 7831-7897/8018-8019.
    // All three fix sites are the sw-170 h3lite zone; full diagnosis +
    // minimal-fix recipe in yashuttle-RECON/H3LITEADJ-NOTES.md (sw-172
    // section). Promotion is sw-170's to take.
    ("matrix_col_assign", "MASN column assign: h3lite DSUB AST column slice emits snapshot-only DsubRef::Row (no CRef wref, no runtime h3l.shape) so the already-ported stock store side is starved; all fix sites sw-170 zone w#38 (sw-172 re-probe b2d2a14)"),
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


