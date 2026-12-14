//! Deterministic Rust-container writer for the co-run goldens:
//!   mkcontainer <out.yhla> <label> <halmat.bin> <litfile.bin> <memimg> <symtab.txt>
//! (mirrors `oracle/probe cwrite`'s argv shape).

use yashuttle_halmat_loader::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 7 {
        eprintln!("usage: mkcontainer <out> <label> <halmat> <litfile> <memimg> <symtab>");
        std::process::exit(2);
    }
    let halmat = std::fs::read(&a[3]).unwrap();
    let litfile = std::fs::read(&a[4]).unwrap();
    let lits = halmat_literal_load(&a[4], Some(&a[5])).unwrap();
    let symtab = std::fs::read(&a[6]).unwrap();
    let unit = container::ContainerUnit {
        label: &a[2],
        halmat_bytes: &halmat,
        have_lit: true,
        litfile_bytes: &litfile,
        literals: Some(&lits),
        have_sym: true,
        symtab_bytes: &symtab,
    };
    if let Err(e) = container::halmat_container_write(&a[1], &[unit], 0) {
        eprintln!("ERR: {e}");
        std::process::exit(1);
    }
}
