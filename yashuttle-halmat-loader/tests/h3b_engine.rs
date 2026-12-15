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
const DEFERRED: &[(&str, &str)] = &[
    ("add154", "ADLP whole-array SYT element capture"),
    ("array_of_vector", "arrayed element write into AOV container"),
    ("bit_index", "READ BIT subscript + BITINDEX"),
    ("bit_index__b", "READ BIT subscript + BITINDEX (boundary stdin)"),
    ("bitconcat257", "BIT CONCAT > 36-bit path"),
    ("char_subscript", "CHAR subscript operand (qual 0)"),
    ("ctoi_invalid_digit", "struct/subscript operand (qual 0)"),
    ("ctoi_invalid_digit__b", "struct/subscript operand (qual 0) (boundary stdin)"),
    ("errfix_matrix", "ERON/fixup subsystem + ERSE"),
    ("ext04c_products", "matrix product precision fixups"),
    ("ext06_subbit", "STOQ/ITOQ SUBBIT pseudo-conversions"),
    // stock baseline is a FAIL rc=1 (PMHD/PMAR/PMIN pre-compiled PROGRAM-MAP
    // pseudo-ops); pinned as a capture-only golden per H3-PLAN section 4.
    ("ext10_percent", "PMHD/PMAR/PMIN capture-only (stock baseline FAIL rc=1)"),
    ("file", "FILE RAF channel semantics"),
    ("idef", "IDEF/ICLS inline-function frames"),
    ("matrix_col_assign", "MASN column-destination qualifier 0"),
    ("matvec", "xADD VAC result + matrix/vector mixed shapes"),
    ("outer164", "BFNC built-in selector dispatch"),
    ("outer170_vecinit", "EXTN/structure external ops"),
    ("outer_struct", "EXTN/structure external ops"),
    ("read_array", "ADLP whole-array READ element capture"),
    ("read_comma", "READ separator/fan-out semantics"),
    ("read_eof_onerror", "ERON io_error redirect on EOF"),
    ("read_leading_comma", "READ separator/fan-out semantics"),
    ("read_semicolon", "READ separator/fan-out semantics"),
    ("read_semicolon_loop", "READ separator/fan-out semantics"),
    ("read_skip_column", "BFNC built-in selector dispatch"),
    ("read_structure", "EXTN/structure external ops"),
    ("read_tab", "BFNC built-in selector dispatch"),
    ("read_vecmat", "READ vecmat fan-out + ADLP replay"),
    ("read_vecmat_edge", "READ vecmat fan-out + ADLP replay"),
    ("read_write", "READ separator/fan-out semantics"),
    ("reformat_csz", "BFNC built-in selector dispatch"),
    ("return_on_error", "ERON/ERSE + RTRN error unwind"),
    ("subbit", "STOQ/ITOQ SUBBIT pseudo-conversions"),
    ("subbit_assign", "STOQ/ITOQ SUBBIT pseudo-conversions"),
    ("subbit_scalar", "STOQ/ITOQ SUBBIT pseudo-conversions"),
    ("tasn_array_terminal", "EXTN/structure external ops"),
    ("unit_vcrs_fpu_leak", "VCRS single-precision FPU rounding path"),
    ("vec", "VCRS 2-op VAC result"),
    ("vsum", "container element indexing for vector sums"),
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
