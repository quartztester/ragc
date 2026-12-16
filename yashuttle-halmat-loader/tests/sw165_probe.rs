//! sw-165 lane probe (temporary; DELETE before push).
//! SW165_CASES="vec,matvec,..." cargo test -p yashuttle-halmat-loader --test sw165_probe -- --nocapture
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
#[test]
fn probe() {
    let cases: Vec<String> = std::env::var("SW165_CASES")
        .unwrap_or_else(|_| "ext04c_products,matvec,unit_vcrs_fpu_leak,vec,matrix_col_assign,outer170_vecinit,outer_struct,read_structure,tasn_array_terminal,vsum,array_of_vector".into())
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();
    let man = fs::read_to_string(root().join("manifest.tsv")).expect("manifest");
    for case in &cases {
        let line = man.lines().find(|l| l.starts_with(&format!("{case}\t")));
        let cols: Vec<&str> = line.map(|l| l.split('\t').collect()).unwrap_or_default();
        let stdin_file = cols.get(3).copied().unwrap_or("");
        let argv = cols.get(4).copied().unwrap_or("-");
        let argv = if argv == "-" { "" } else { argv };
        let base = root().join("fixtures").join(format!("test_{case}"));
        let bs = base.to_string_lossy().into_owned();
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let prog = loader::halmat_load(&format!("{bs}/halmat.bin")).unwrap();
            let litfile = format!("{bs}/litfile0.bin");
            let memfile = format!("{bs}/COMMON0.out.bin.gz");
            let lits = if Path::new(&litfile).exists() {
                Some(literal::halmat_literal_load(&litfile, if Path::new(&memfile).exists() { Some(&memfile) } else { None }).unwrap())
            } else { None };
            let sympath = format!("{bs}/COMMON0.out");
            let symtab = if Path::new(&sympath).exists() {
                Some(symtab::halmat_symtab_load(&sympath).unwrap())
            } else { None };
            let mut it = Interp::new(&prog, lits.as_ref(), symtab.as_ref());
            if !stdin_file.is_empty() {
                let sf = stdin_file.strip_prefix("stdin/").unwrap_or(stdin_file);
                it.set_stdin(read_maybe(&root().join("stdin").join(sf)));
            }
            if argv.contains("rafdata.bin") {
                let rec: i32 = argv.split(',').nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
                it.set_raf(rec, &base.join("rafdata.bin"));
            }
            let rc = it.run();
            (it.out.clone(), it.stderr_bytes.clone(), rc)
        }));
        match ran {
            Ok((out, err, rc)) => {
                let gd = root().join("goldens");
                let want_out = read_maybe(&gd.join(format!("test_{case}.out")));
                let want_rc = read_maybe(&gd.join(format!("test_{case}.rc"))).first().map(|b| (b - b'0') as i32).unwrap_or(0);
                println!("[{case}] rc={rc} (want {want_rc}) match={} err={:?}", out == want_out, String::from_utf8_lossy(&err));
            }
            Err(_) => println!("[{case}] PANIC"),
        }
    }
}
