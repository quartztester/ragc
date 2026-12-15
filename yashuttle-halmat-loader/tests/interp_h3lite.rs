//! H3-lite goldens (sw-155-h3lite, #48 row 15): the 7 h5 deck fixtures the
//! H3a interpreter failed (halmat2-fixtures/h5, H3-REMAINDER.md §4). Goldens
//! are the stock yaHALMAT2 oracle's raw stdout, 2-run stable
//! (oracle/h3lite/gen_goldens.sh); the Rust Interp replays each halmat.bin
//! byte-for-byte.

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
        .unwrap_or_else(|e| panic!("golden interp_{name}.out: {e} (run oracle/h3lite/gen_goldens.sh)"));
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

#[test] fn interp_array() { check("array"); }
#[test] fn interp_matrix() { check("matrix"); }
#[test] fn interp_arith_edge() { check("arith_edge"); }
#[test] fn interp_char_ops() { check("char_ops"); }
#[test] fn interp_proc() { check("proc"); }
#[test] fn interp_proc_valname() { check("proc_valname"); }
#[test] fn interp_arr2d_ops() { check("arr2d_ops"); }
#[test] fn interp_arr2d_nonsq() { check("arr2d_nonsq"); }
#[test] fn interp_negwrap() { check("negwrap"); }
#[test] fn interp_negwrap1d() { check("negwrap1d"); }
