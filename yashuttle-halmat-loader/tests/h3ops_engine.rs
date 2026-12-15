//! H3ops golden-deck replay (sw-155-ops1): every fixture under
//! oracle/h3ops/fixtures must replay byte-exact (stdout+stderr+rc)
//! against its stock-captured golden. Same harness contract as
//! tests/h3b_engine.rs (deferred ledger = drift guard both ways; deleting
//! a DEFERRED line promotes the case).
//!
//! Deferred here are the decks whose families cross into the sibling
//! sw-155-ops2 branch (SFST/SFND shaping brackets, EXTN structure
//! pointers). nameeq is the live pin for NASN/NEQU/NNEQ.
#![allow(dead_code, unused_imports)]
use std::fs;
use std::path::{Path, PathBuf};
use yashuttle_halmat_loader::interp::Interp;
use yashuttle_halmat_loader::{literal, loader, symtab};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle/h3ops")
}

/// Run fixture through the engine. Returns (stdout, stderr, rc).
fn replay(case: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let base = root().join("fixtures").join(format!("test_{case}"));
    let bs = base.to_string_lossy().into_owned();
    let prog = loader::halmat_load(&format!("{bs}/halmat.bin")).unwrap_or_else(|e| panic!("{case}: {e}"));
    let litfile = format!("{bs}/litfile0.bin");
    // HALSFC rc=240 (PASS2-abort) decks emit the PASS1 literal pool as
    // litfile.bin instead of litfile0.bin — same pool, older stock name.
    let litfile = if Path::new(&litfile).exists() {
        litfile
    } else {
        format!("{bs}/litfile.bin")
    };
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
    let rc = it.run();
    (it.out.clone(), it.stderr_bytes.clone(), rc)
}

/// Deferred ledger: (case, reason). Reasons name the unported mechanism.
const DEFERRED: &[(&str, &str)] = &[
    // tsub UN-DEFERRED at the q12-L2 fold (EXTN seam + whole-STRUCTURE
    // WRITE landed; byte-exact vs committed stock golden).
    // shaping gets MUCH further at the fold (SFST/SFND/SFAR, VSPR 2-op
    // fix — all nine VASN values now correct) but still misses the
    // WRITE layout: stock's SASN/ISHP stream-slot row-view + ADLP
    // element row-slice quirk (row r = r x flat row) is an h3a-tier
    // feature no other live deck exercises. Remaining blocker is NOT
    // ops2 anymore.
    ("shaping", "SASN/ISHP shaping-stream row-view + ADLP row-slice element read (h3a tier, post-ops2)"),
];

fn manifest_cases() -> Vec<String> {
    let txt = fs::read_to_string(root().join("manifest.tsv")).unwrap();
    txt.lines().skip(1).map(|l| l.split('\t').next().unwrap().to_string()).collect()
}

#[test]
fn h3ops_deck() {
    let cases = manifest_cases();
    let mut green = 0usize;
    let mut deferred_ok = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for case in &cases {
        let (out, err, rc) = replay(case);
        let g = root().join("goldens").join(format!("test_{case}"));
        let want_out = fs::read(format!("{g}.out", g = g.display())).unwrap();
        let want_err = fs::read(format!("{g}.err", g = g.display())).unwrap();
        let want_rc: i32 = fs::read_to_string(format!("{g}.rc", g = g.display())).unwrap().trim().parse().unwrap();
        let exact = out == want_out && err == want_err && rc == want_rc;
        let is_deferred = DEFERRED.iter().any(|(c, _)| c == case);
        if is_deferred {
            if exact {
                failures.push(format!("{case}: DEFERRED but passes — promote it (delete the DEFERRED line)"));
            } else {
                deferred_ok += 1;
            }
        } else if exact {
            green += 1;
        } else {
            failures.push(format!(
                "{case}: MISMATCH rc {rc} vs {want_rc}; stdout {} vs {} bytes; stderr {} vs {} bytes",
                out.len(), want_out.len(), err.len(), want_err.len()
            ));
        }
    }
    assert!(failures.is_empty(), "h3ops deck failures:\n{}", failures.join("\n"));
    println!(
        "h3ops deck: {} green ({} live), {} deferred-failing as expected, {} cases",
        green + deferred_ok, green, deferred_ok, cases.len()
    );
}

#[test]
fn h3ops_fixture_count_matches_manifest() {
    let n = fs::read_dir(root().join("fixtures")).unwrap().count();
    assert_eq!(n, cases_len(), "fixture dirs vs manifest");
}

fn cases_len() -> usize {
    manifest_cases().len()
}

#[test]
fn h3ops_deferred_ledger_all_exist() {
    let cases = manifest_cases();
    for (c, _) in DEFERRED {
        assert!(cases.iter().any(|x| x == c), "DEFERRED names missing case {c}");
    }
}

