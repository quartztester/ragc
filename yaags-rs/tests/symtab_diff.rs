//! Symtab-tier differential: full `symtab_probe` driver replayed against
//! `src/symtab.rs`, compared byte-identically against the golden captured
//! from the stock-linking oracle (`oracle/symtab_probe.c`, see
//! `oracle/build_symtab.sh`): golden file `tests/golden/symtab_syn.txt`.

use yaags_rs::symtab::{Symtab, MAX_LIST_LENGTH};

#[test]
fn symtab_stream_matches_stock_oracle() {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::env::set_current_dir(dir).unwrap();
    let mut out: Vec<u8> = Vec::new();
    let mut st = Symtab::new();

    // Layout() pins — values printed by the stock probe; a stock-header
    // change that moves these fields breaks this assert and the diff.
    out.extend_from_slice(
        b"SIZEOF sf=1032 sym=292 line=272 addr=12\n\
          OFFSYM ns=0 name=1 val=12 type=24 fn=28 ln=288\n\
          OFFLINE addr=0 fn=12 ln=268\n",
    );

    let missing = "fixtures/syn/__nope__.symtab";
    let r = st.read(missing, &mut out);
    out.extend_from_slice(format!("OPENMISS={}\n", r).as_bytes());
    let r = st.read("fixtures/syn/syn.symtab", &mut out);
    out.extend_from_slice(format!("READ={}\n", r).as_bytes());
    out.extend_from_slice(
        format!(
            "SIZES ns={} nl={} nf={}\n",
            st.symbols.len(),
            st.lines.len(),
            st.source_files.len()
        )
        .as_bytes(),
    );
    for (i, f) in st.source_files.iter().enumerate() {
        out.extend_from_slice(
            format!("FILE[{}]={}\n", i, String::from_utf8_lossy(f)).as_bytes(),
        );
    }

    let names = ["START", "BUF", "ONE", "ZERO", "BADONE", "LOOP", "ZZZ", "SUM", "BUF2"];
    for n in names {
        st.what_is_symbol(n, &mut out);
    }
    for n in names {
        let s = st.resolve_symbol(n, 2); // SYMBOL_LABEL
        out.extend_from_slice(format!("RESLBL {} {}\n", n, s.map_or("(nil)".into(), |s| String::from_utf8_lossy(&s.name).into_owned())).as_bytes());
        let s = st.resolve_symbol(n, 4 | 1); // VARIABLE|REGISTER
        out.extend_from_slice(format!("RESVAR {} {}\n", n, s.map_or("(nil)".into(), |s| String::from_utf8_lossy(&s.name).into_owned())).as_bytes());
    }
    for p in ["S", "^B", "e$", "ONE", ".*", "[", "^(ONE|ZERO)$"] {
        st.dump_symbols(p, &mut out);
    }
    for p in ["MAIN", "s$", ".*", "["] {
        st.dump_files(p, &mut out);
    }
    for a in [0o0005, 0o2000, 0o0007, 0o1777, 0o4000] {
        match st.resolve_line_ags(a) {
            Some(l) => out.extend_from_slice(
                format!("RESLINE {:04o} {} {}\n", a, String::from_utf8_lossy(&l.file_name), l.line_number as i32).as_bytes(),
            ),
            None => out.extend_from_slice(format!("RESLINE {:04o} (nil) -1\n", a).as_bytes()),
        }
    }
    out.extend_from_slice(b"--LS1--\n"); st.list_source(Some("main.s"), MAX_LIST_LENGTH - 4, &mut out);
    out.extend_from_slice(b"--LS2--\n"); st.list_source(None, -1, &mut out);
    out.extend_from_slice(b"--LS3--\n"); st.list_source(None, 3, &mut out);
    out.extend_from_slice(b"--LS4--\n"); st.list_backup_source(&mut out);
    out.extend_from_slice(b"--LS5--\n"); st.list_source_range(1, 2, &mut out);
    out.extend_from_slice(b"--LS6--\n"); st.list_source(Some("nope.s"), 1, &mut out);
    out.extend_from_slice(b"--LS7--\n"); st.list_source_range(5, 2, &mut out);
    out.extend_from_slice(b"--LS8--\n"); let rc = st.list_source_line("util.s", 2, "[0042]  ", &mut out);
    out.extend_from_slice(format!("{}\n", rc).as_bytes());
    out.extend_from_slice(b"--LS9--\n"); let rc = st.list_source_line("util.s", 1, "[0043]  ", &mut out);
    out.extend_from_slice(format!("{}\n", rc).as_bytes());
    out.extend_from_slice(b"--LS10--\n"); let rc = st.list_source_line("gone.s", 1, "[0044]  ", &mut out);
    out.extend_from_slice(format!("{}\n", rc).as_bytes());
    out.extend_from_slice(b"--LS11--\n");
    // stock ternary calls ResolveLineNumber twice; both print their message
    // stock ternary: second call happens only on the found path
    match st.resolve_line_number(6, &mut out) {
        Some(l) => out.extend_from_slice(format!("RLN={}\n", String::from_utf8_lossy(&l.file_name)).as_bytes()),
        None => out.extend_from_slice(b"RLN=(nil)\n"),
    }
    out.extend_from_slice(b"--LS12--\n"); st.list_source(None, 100, &mut out);
    out.extend_from_slice(b"END\n");

    let golden = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/symtab_syn.txt")).unwrap();
    if golden != out {
        let g = String::from_utf8_lossy(&golden);
        let r = String::from_utf8_lossy(&out);
        let mut bad = None;
        for (i, (a, b)) in g.lines().zip(r.lines()).enumerate() {
            if a != b {
                bad = Some(format!("line {}: stock={:?} rust={:?}", i + 1, a, b));
                break;
            }
        }
        panic!(
            "symtab stream differs: {:?}\n(stock {} B, rust {} B)",
            bad.unwrap_or("length".into()),
            golden.len(),
            out.len()
        );
    }
}
