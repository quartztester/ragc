//! Byte-golden replay: every tests/golden/*.out was produced by the
//! stock C oracle (oracle/run_goldens.sh; oracle/probe over the verbatim
//! stock sources). The port re-emits the same dumps and byte-compares.

use std::path::PathBuf;
use yashuttle_halmat_loader::*;
use yashuttle_halmat_loader::halmat::HalmatProgram;

/// stock error messages embed the path AS GIVEN, and the goldens were
/// made with crate-root-relative paths — replay from the same cwd.
fn chdir_crate() {
    use std::sync::Once;
    static ON: Once = Once::new();
    ON.call_once(|| std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap());
}

fn fx(p: &str) -> PathBuf {
    chdir_crate();
    // goldens embed the path as given, slash-separated; PathBuf::join
    // would swap in '\' on Windows and break byte-compare of messages.
    PathBuf::from(format!("tests/fixtures/{p}"))
}

fn golden(name: &str) -> Vec<u8> {
    chdir_crate();
    let path: PathBuf = PathBuf::from("tests/golden").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("golden {name}: {e} (run oracle/run_goldens.sh)"))
}

fn check(name: &str, got: &[u8]) {
    let want = golden(name);
    if want != got {
        // show the first differing line for debuggability
        let w = String::from_utf8_lossy(&want);
        let g = String::from_utf8_lossy(got);
        let first_diff = w
            .lines()
            .zip(g.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| w.lines().count().min(g.lines().count()));
        panic!(
            "{name}: golden mismatch at line {}:\n  want: {}\n  got:  {}",
            first_diff + 1,
            w.lines().nth(first_diff).unwrap_or("<eof>"),
            g.lines().nth(first_diff).unwrap_or("<eof>")
        );
    }
    assert_eq!(want.len(), got.len(), "{name}: length mismatch");
}

trait Push {
    fn push_str(&mut self, s: &str);
    fn push_bytes(&mut self, b: &[u8]);
}
impl Push for Vec<u8> {
    fn push_str(&mut self, s: &str) {
        self.extend_from_slice(s.as_bytes());
    }
    fn push_bytes(&mut self, b: &[u8]) {
        self.extend_from_slice(b);
    }
}

fn hex(p: &[u8]) -> String {
    p.iter().map(|b| format!("{b:02x}")).collect()
}

fn dump_hex(out: &mut Vec<u8>, label: &str, p: &[u8]) {
    out.push_str(&format!("{label}{} {}\n", p.len(), hex(p)));
}

// ---- dump helpers mirroring oracle/probe.c 1:1 ----

fn dump_program(out: &mut Vec<u8>, prog: &HalmatProgram) {
    let mut s = format!("count={}\n", prog.instrs.len());
    halmat_disasm_program(prog, &mut s);
    out.push_str(&s);
}

fn dump_literals(out: &mut Vec<u8>, t: &HalmatLiteralTable) {
    out.push_str(&format!("lits={}\n", t.entries.len()));
    for (i, e) in t.entries.iter().enumerate() {
        match e.kind {
            LitType::Str => dump_hex(out, &format!("lit {i} S "), &e.string),
            LitType::Fixed | LitType::Double => out.push_str(&format!(
                "lit {i} {} N {:08X} {:08X} {:016x}\n",
                if e.kind == LitType::Fixed { 'F' } else { 'D' },
                e.msw,
                e.lsw,
                e.numeric.to_bits()
            )),
            LitType::Bit => out.push_str(&format!("lit {i} B {:08X} {}\n", e.bits, e.bit_width)),
            LitType::Other => out.push_str(&format!("lit {i} O\n")),
        }
    }
}

fn dump_symtab(out: &mut Vec<u8>, t: &Symtab) {
    out.push_str(&format!("syms={}\n", t.entries.len()));
    for (i, e) in t.entries.iter().enumerate() {
        out.push_str(&format!(
            "sym {i} idx={} flags={:08X} class={:02X} shape={} rows={} cols={} \
             ndims={} dims={},{},{},{} bitw={} copies={} tpl={} first={} next={} ptr={} ",
            e.index,
            e.flags,
            e.hal_class,
            match e.shape {
                SymShape::None => 0,
                SymShape::Matrix => 1,
                SymShape::Vector => 2,
                SymShape::Array => 3,
            },
            e.rows,
            e.cols,
            e.array_dim_count,
            e.array_dims[0],
            e.array_dims[1],
            e.array_dims[2],
            e.array_dims[3],
            e.bit_width,
            e.struct_copies,
            e.struct_template_syt,
            e.struct_first_field,
            e.struct_next_field,
            e.sym_ptr
        ));
        dump_hex(out, "name=", &e.name);
    }
}

fn dump_srcmap(out: &mut Vec<u8>, m: &Srcmap) {
    out.push_str(&format!("srcmap n={}\n", m.lines.len()));
    for l in &m.lines {
        out.push_str(&format!("stmt={}\n", l.stmt));
        out.push_bytes(&l.text);
        out.push(b'\n');
    }
}

fn dump_cread(out: &mut Vec<u8>, path_label: &str, path: &str) {
    out.push_str(&format!("sniff={}\n", u8::from(halmat_container_sniff(path))));
    let c = match halmat_container_read(path) {
        Ok(c) => c,
        Err(e) => {
            out.push_str(&format!("ERR: {e}\n"));
            return;
        }
    };
    out.push_str(&format!("units={} primary={}\n", c.units.len(), c.primary_idx));
    for (i, u) in c.units.iter().enumerate() {
        out.push_str(&format!(
            "unit {i} label={} halmat_len={}\n",
            u.label,
            u.halmat_bytes.len()
        ));
        match halmat_load_from_buffer(&u.halmat_bytes) {
            Ok(prog) => dump_program(out, &prog),
            Err(e) => out.push_str(&format!("halmat ERR: {e}\n")),
        }
        if u.have_lit {
            out.push_str(&format!(
                "litfile_len={} blob_len={}\n",
                u.litfile_bytes.len(),
                u.string_blob.len()
            ));
            match halmat_literal_load_from_buffer(&u.litfile_bytes, &u.string_blob) {
                Ok(t) => dump_literals(out, &t),
                Err(e) => out.push_str(&format!("lit ERR: {e}\n")),
            }
        }
        if u.have_sym {
            out.push_str(&format!("symtab_len={}\n", u.symtab_bytes.len()));
            let st = halmat_symtab_load_from_buffer(&u.symtab_bytes);
            dump_symtab(out, &st);
        }
    }
    let _ = path_label;
}

// ---- goldens ----

#[test]
fn g_qual() {
    let mut out: Vec<u8> = Vec::new();
    for q in 0..=11 {
        out.push_str(&format!("qual {q} {}\n", halmat_qual_name(q)));
    }
    out.push_str(&format!("qual 255 {}\n", halmat_qual_name(255)));
    check("qual.out", &out);
}

#[test]
fn g_opcodes() {
    let mut out: Vec<u8> = Vec::new();
    for d in OPCODE_TABLE.iter() {
        out.push_str(&format!(
            "op 0x{:03X} {} {} {}\n",
            d.opcode, d.hal_class, d.mnemonic, d.gloss
        ));
    }
    for p in [
        0x000u16, 0x002, 0x006, 0x009, 0x04A, 0x121, 0x362, 0x5AB, 0x7E2, 0x8E3, 0x0FF, 0x100,
        0x1FF, 0x8E4, 0xFFF,
    ] {
        out.push_str(&format!(
            "lookup 0x{:03X} {}\n",
            p,
            opcode_lookup(p).map_or("(none)", |d| d.mnemonic)
        ));
    }
    check("opcodes.out", &out);
}

#[test]
fn g_disasm() {
    for (name, file) in [("disasm_repeat.out", "test_repeat/halmat.bin"), ("disasm_optmat.out", "optmat.bin")] {
        let mut out: Vec<u8> = Vec::new();
        match halmat_load(&fx(file).to_str().unwrap()) {
            Ok(prog) => dump_program(&mut out, &prog),
            Err(e) => out.push_str(&format!("ERR: {e}\n")),
        }
        check(name, &out);
    }
}

fn words(v: &[u32], total: usize) -> Vec<u8> {
    let mut b: Vec<u8> = v.iter().flat_map(|w| w.to_be_bytes()).collect();
    while b.len() < total * 4 {
        b.extend_from_slice(&0u32.to_be_bytes());
    }
    b
}

#[test]
fn g_errors_load() {
    let mut out: Vec<u8> = Vec::new();
    let cases: Vec<(&str, Result<HalmatProgram, String>)> = vec![
        ("case empty", halmat_load_from_buffer(&[])),
        ("case operand-first", halmat_load_from_buffer(&words(&[0x0000_0001], 1800))),
        ("case numop-cap", halmat_load_from_buffer(&words(&[0x2020_0000], 1800))),
        ("case operand-expected", halmat_load_from_buffer(&words(&[0x0001_0000], 1800))),
        (
            "case unknown-opcode",
            halmat_load_from_buffer(&words(&[0x0000_0FF0, 0x0000_0020], 1800)),
        ),
        (
            "case operand-qual-f",
            halmat_load_from_buffer(&words(&[0x0001_0000, 0xABCD_21F9, 0x0000_0020], 1800)),
        ),
        {
            let mut v = vec![0u32; 1800];
            v[1799] = 0x0003_0000;
            ("case record-overrun", halmat_load_from_buffer(&words(&v, 1800)))
        },
        {
            let v: Vec<u32> = std::iter::once(0x0000_0020u32).chain(std::iter::repeat(0xFFFF_FFFF).take(1799)).collect();
            ("case xrec-gap", halmat_load_from_buffer(&words(&v, 1800)))
        },
        (
            "case not-multiple-of-record",
            halmat_load(fx("bad_record.bin").to_str().unwrap()),
        ),
        (
            "case buffer-marker-file",
            halmat_load(fx("bad_numop.bin").to_str().unwrap()),
        ),
        (
            "case missing-file",
            halmat_load(fx("no_such_file.bin").to_str().unwrap()),
        ),
    ];
    for (label, r) in cases {
        out.push_str(&format!("{label}\n"));
        match r {
            Ok(prog) => dump_program(&mut out, &prog),
            Err(e) => out.push_str(&format!("ERR: {e}\n")),
        }
    }
    check("errors_load.out", &out);
}

#[test]
fn g_literals() {
    let mut out: Vec<u8> = Vec::new();
    let ff = |s: &str| fx(s).to_str().unwrap().to_string();
    let cases: Vec<(&str, &str, Option<&str>)> = vec![
        ("", "test_repeat/litfile0.bin", None),
        ("", "test_bfnc_char/litfile0.bin", None),
        ("", "test_bfnc_char/litfile0.bin", Some("test_bfnc_char/COMMON0.out.bin.gz".into())),
        ("", "litfile2.bin", Some("COMMON2.out.bin.gz")),
    ];
    for (_, lit, mem) in cases {
        match halmat_literal_load(&ff(lit), mem.map(|m| ff(m)).as_deref()) {
            Ok(t) => dump_literals(&mut out, &t),
            Err(e) => out.push_str(&format!("ERR: {e}\n")),
        }
    }
    out.push_str("case arrinit-plain\n");
    match halmat_literal_load(&ff("test_arrinit_types/litfile0.bin"), None) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case examplen180-plain\n");
    match halmat_literal_load(&ff("test_examplen180/litfile0.bin"), None) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case litfit\n");
    match halmat_literal_load(&ff("litfit.litfile.bin"), Some(&ff("litfit.mem"))) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case litnul\n");
    match halmat_literal_load(&ff("litnul.litfile.bin"), Some(&ff("litnul.mem"))) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case litfile-not-multiple\n");
    match halmat_literal_load(&ff("bad_record.bin"), None) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case missing-memory-image\n");
    match halmat_literal_load(&ff("test_repeat/litfile0.bin"), Some(&ff("no_such.bin"))) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    check("literals.out", &out);
}

#[test]
fn g_literals_blob() {
    let mut out: Vec<u8> = Vec::new();
    let lit = std::fs::read(fx("container_c.litfile.bin")).unwrap();
    let blob = std::fs::read(fx("container_c.blob.bin")).unwrap();
    match halmat_literal_load_from_buffer(&lit, &blob) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case blob-exhausted\n");
    match halmat_literal_load_from_buffer(&lit, &blob[..0]) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case blob-truncated\n");
    match halmat_literal_load_from_buffer(&lit, &blob[..blob.len() - 1]) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case litbuf-not-multiple\n");
    let bad = std::fs::read(fx("bad_record.bin")).unwrap();
    match halmat_literal_load_from_buffer(&bad, &blob) {
        Ok(t) => dump_literals(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    check("literals_blob.out", &out);
}

#[test]
fn g_container_write_sniff() {
    // golden container_write.out records the stock writer's own report
    // line for the container_c.yhla fixture; the Rust replay asserts the
    // same sniff result over the committed fixture.
    let want = String::from_utf8(golden("container_write.out")).unwrap();
    assert!(want.starts_with("wrote=tests/fixtures/container_c.yhla sniff=1"), "{want}");
    assert!(halmat_container_sniff(fx("container_c.yhla").to_str().unwrap()));
}

#[test]
fn g_container_c_cread() {
    let mut out: Vec<u8> = Vec::new();
    dump_cread(&mut out, "c", fx("container_c.yhla").to_str().unwrap());
    check("container_c_cread.out", &out);
}

#[test]
fn g_container_r_cread() {
    // stock oracle's dump of ITS reader run over the Rust-written
    // container; replayed through the Rust reader over the same fixture.
    let mut out: Vec<u8> = Vec::new();
    dump_cread(&mut out, "r", fx("container_r.yhla").to_str().unwrap());
    check("container_r_cread.out", &out);
}

#[test]
fn g_container_ql_cread() {
    // Rust-written container with a 100-byte label; golden pins the
    // STOCK reader's dump (label cap 127 must NOT truncate it)
    let mut out = Vec::new();
    dump_cread(&mut out, "ql", fx("container_ql.yhla").to_str().unwrap());
    check("container_ql_cread.out", &out);
}

#[test]
fn g_errors_container() {
    let mut out: Vec<u8> = Vec::new();
    for c in ["c_badmagic", "c_badver", "c_short", "c_badulen", "c_trunc", "c_corrupt", "c_primary", "c_missing"] {
        out.push_str(&format!("case {c}\n"));
        dump_cread(&mut out, c, fx(&format!("{c}.yhla")).to_str().unwrap());
    }
    check("errors_container.out", &out);
}

#[test]
fn g_symtab() {
    let mut out: Vec<u8> = Vec::new();
    let ff = |s: &str| fx(s).to_str().unwrap().to_string();
    let t = halmat_symtab_load(&ff("test_repeat/COMMON0.out")).unwrap();
    dump_symtab(&mut out, &t);
    let t = halmat_symtab_load(&ff("test_arrinit_types/COMMON0.out")).unwrap();
    dump_symtab(&mut out, &t);
    // find C / findidx 4 (as the oracle probe ran them on this file)
    match t.find(b"C") {
        Some(e) => {
            out.push_str("find C -> hit\n");
            out.push_str(&format!("find.idx={}\n", e.index));
        }
        None => out.push_str("find C -> NULL\n"),
    }
    match t.find_by_index(4) {
        Some(e) => {
            out.push_str("findidx 4 -> hit\n");
            dump_hex(&mut out, "findidx.name=", &e.name);
        }
        None => out.push_str("findidx 4 -> NULL\n"),
    }
    let t = halmat_symtab_load(&ff("test_examplen180/COMMON0.out")).unwrap();
    dump_symtab(&mut out, &t);
    match t.find(b"VEL") {
        Some(e) => {
            out.push_str("find VEL -> hit\n");
            out.push_str(&format!("find.idx={}\n", e.index));
        }
        None => out.push_str("find VEL -> NULL\n"),
    }
    match t.find_by_index(3) {
        Some(e) => {
            out.push_str("findidx 3 -> hit\n");
            dump_hex(&mut out, "findidx.name=", &e.name);
        }
        None => out.push_str("findidx 3 -> NULL\n"),
    }
    out.push_str("case crafted\n");
    match halmat_symtab_load(&ff("symtab_crafted.out")) {
        Ok(t) => dump_symtab(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case missing-symtab\n");
    match halmat_symtab_load(&ff("no_such.out")) {
        Ok(t) => dump_symtab(&mut out, &t),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    check("symtab.out", &out);
}

#[test]
fn g_srcmap() {
    let mut out: Vec<u8> = Vec::new();
    let ff = |s: &str| fx(s).to_str().unwrap().to_string();
    let m = halmat_srcmap_load(&ff("test_repeat/pass1.rpt")).unwrap();
    dump_srcmap(&mut out, &m);
    if let Some((lines, n)) = m.find(2) {
        out.push_str(&format!("srcfind 2 -> {n}\n"));
        for l in lines {
            out.push_bytes(&l.text);
            out.push(b'\n');
        }
    }
    let m = halmat_srcmap_load(&ff("test_examplen180/pass1.rpt")).unwrap();
    dump_srcmap(&mut out, &m);
    if let Some((lines, n)) = m.find(7) {
        out.push_str(&format!("srcfind 7 -> {n}\n"));
        for l in lines {
            out.push_bytes(&l.text);
            out.push(b'\n');
        }
    }
    let m = halmat_srcmap_load(&ff("test_repeat_srn.pass1.rpt")).unwrap();
    dump_srcmap(&mut out, &m);
    if let Some((lines, n)) = m.find(2) {
        out.push_str(&format!("srcfind 2 -> {n}\n"));
        for l in lines {
            out.push_bytes(&l.text);
            out.push(b'\n');
        }
    }
    out.push_str("case crafted\n");
    match halmat_srcmap_load(&ff("pass1_crafted.rpt")) {
        Ok(m) => {
            dump_srcmap(&mut out, &m);
            if let Some((lines, n)) = m.find(1234) {
                out.push_str(&format!("srcfind 1234 -> {n}\n"));
                for l in lines {
                    out.push_bytes(&l.text);
                    out.push(b'\n');
                }
            }
        }
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    out.push_str("case missing-srcmap\n");
    match halmat_srcmap_load(&ff("no_such.rpt")) {
        Ok(m) => dump_srcmap(&mut out, &m),
        Err(e) => out.push_str(&format!("ERR: {e}\n")),
    }
    check("srcmap.out", &out);
}
