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
