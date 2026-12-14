//! Golden tests: yashuttle-symtab vs the stock-C symtab-tier oracle,
//! byte-exact. Goldens are `oracle/build/probe` output (stock sources
//! compiled verbatim) over tests/fixtures; here the Rust port replays
//! the same case files with the same printf grammar and line-compares.
//! Run with RUST_TEST_THREADS=1 (tests chdir to the crate root).
//!
//! reg_dump seam: the `# G` lines in the goldens carry the stock
//! register/PSW accessor values (psw_get_reg_set/nia/cc/bsr/dsr) that
//! the C reg-dump extracts from a live CPU; the Rust test feeds those
//! recorded values into `trace_format_reg_dump` and compares the six
//! `G|` lines. CPU/PSW field extraction itself belongs to the CPU tier.

use std::path::PathBuf;
use yashuttle_symtab as y;

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(manifest().join(rel)).unwrap_or_else(|_| panic!("{rel}"))
}

fn split_lines(b: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = b.split(|c| *c == b'\n').collect();
    if v.last() == Some(&&b""[..]) {
        v.pop();
    }
    v
}

fn check(name: &str, got: &[Vec<u8>]) {
    let want = read_bytes(&format!("tests/golden/{name}.out"));
    let want: Vec<&[u8]> = split_lines(&want);
    assert_eq!(got.len(), want.len(), "{name}: line count");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g.as_slice(), *w, "{name} line {}", i + 1);
    }
    assert!(!got.is_empty(), "{name}: empty output");
}

fn pu32(s: &[u8]) -> u32 {
    std::str::from_utf8(s).ok().and_then(|x| x.parse().ok()).unwrap_or(0)
}
fn pi64(s: &[u8]) -> i64 {
    std::str::from_utf8(s).ok().and_then(|x| x.parse().ok()).unwrap_or(0)
}

// ---------------- symtab ----------------

fn load_symtab(rel: &str, verbose: bool) -> (y::symtab::SymbolTable, Vec<u8>) {
    std::env::set_current_dir(manifest()).ok();
    let path = PathBuf::from(rel);
    let mut st = y::symtab::SymbolTable::new();
    let mut diag = Vec::new();
    let mut ep = None;
    st.load(&path, verbose, &mut ep, &mut |d| diag.extend_from_slice(d));
    (st, diag)
}

/// replay `probe symtab <path> <verbose> <cases>`
fn symtab_replay(path: &str, verbose: bool, cases: Option<&str>, out: &mut Vec<Vec<u8>>) {
    out.push(format!("== {path}").into_bytes());
    symtab_replay_head(path, verbose, cases, out);
}

fn symtab_replay_head(path: &str, verbose: bool, cases: Option<&str>, out: &mut Vec<Vec<u8>>) {
    let (st, diag) = load_symtab(path, verbose);
    out.extend(split_lines(&diag).iter().map(|l| l.to_vec()));
    out.push(format!("ep has={} val={}", st.has_entry_point as u8, st.entry_point).into_bytes());
    for s in &st.sections {
        let mut l = format!("S {} ", s.address).into_bytes();
        l.extend_from_slice(&s.name);
        l.extend_from_slice(format!(" {} ", s.size).as_bytes());
        l.extend_from_slice(&s.module);
        out.push(l);
    }
    for s in &st.symbols {
        let mut l = format!("Y {} ", s.address).into_bytes();
        l.extend_from_slice(&s.name);
        out.push(l);
    }
    for r in &st.relocs {
        let mut l = format!("R {} ", r.address).into_bytes();
        l.extend_from_slice(&r.symbol);
        out.push(l);
    }
    for (n, t) in &st.sym_types {
        let mut l = b"T ".to_vec();
        l.extend_from_slice(n);
        l.push(b' ');
        l.extend_from_slice(t.kind.as_deref().unwrap_or(b"(null)"));
        l.extend_from_slice(format!(" {}", t.size).as_bytes());
        out.push(l);
    }
    let Some(cases) = cases else { return };
    for line in read_bytes(cases).split(|c| *c == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut it = line.splitn(4, |c| *c == b' ');
        let tag = it.next().unwrap();
        let a = it.next().unwrap_or(b"");
        let b = it.next().unwrap_or(b"");
        let c = it.next().unwrap_or(b"");
        let addr = pu32(a);
        let mut l: Vec<u8> = Vec::new();
        match tag {
            b"L" => {
                l.extend_from_slice(b"L ");
                match st.get_label_at(addr) {
                    Some(s) => l.extend_from_slice(&s.name),
                    None => l.extend_from_slice(b"(null)"),
                }
            }
            b"S" => {
                l.extend_from_slice(b"S? ");
                l.extend_from_slice(st.get_section_at(addr).unwrap_or(b"(null)"));
            }
            b"M" => {
                l.extend_from_slice(b"M ");
                l.extend_from_slice(st.get_module_at(addr).unwrap_or(b"(null)"));
            }
            b"C" => {
                l.extend_from_slice(b"C [");
                l.extend_from_slice(&st.format_csect(addr));
                l.push(b']');
            }
            b"O" => {
                l.extend_from_slice(b"O [");
                l.extend_from_slice(&st.format_section_offset(addr));
                l.push(b']');
            }
            b"R" => {
                l.extend_from_slice(b"R? ");
                l.extend_from_slice(st.get_reloc_at(addr, pi64(b) as i32).unwrap_or(b"(null)"));
            }
            b"P" => match st.get_symtype(a) {
                Some(t) => {
                    l.extend_from_slice(b"P ");
                    l.extend_from_slice(t.kind.as_deref().unwrap_or(b"(null)"));
                    l.extend_from_slice(format!(" {}", t.size).as_bytes());
                }
                None => l.extend_from_slice(b"P (none) 0"),
            },
            b"Z" => {
                let name = if a == b"@EMPTY@" { &b""[..] } else { a };
                match st.symbols.iter().find(|s| s.name == name) {
                    None => l.extend_from_slice(b"Z nosym"),
                    Some(s) => {
                        let dt = if b == b"-" { None } else { Some(b) };
                        l.extend_from_slice(format!("Z {}", st.get_symbol_size(s, dt, pi64(c) as i32)).as_bytes());
                    }
                }
            }
            _ => continue,
        }
        out.push(l);
    }
}

#[test]
fn golden_symtab() {
    let i = "tests/fixtures/inputs";
    let mut out = Vec::new();
    symtab_replay("tests/fixtures/countup-lnk101.json", false, Some(&format!("{i}/symtab_cases_countup-lnk101.json")), &mut out);
    symtab_replay("tests/fixtures/176-P-lnk101.json", false, Some(&format!("{i}/symtab_cases_176-P-lnk101.json")), &mut out);
    symtab_replay("tests/fixtures/hello-lnk101.json", false, Some(&format!("{i}/symtab_cases_hello-lnk101.json")), &mut out);
    symtab_replay("tests/fixtures/roll-lnk101.json", false, Some(&format!("{i}/symtab_cases_roll-lnk101.json")), &mut out);
    symtab_replay("tests/fixtures/tiny.sym.json", false, Some(&format!("{i}/symtab_cases_tiny.sym.txt")), &mut out);
    symtab_replay("tests/fixtures/tiny.sym.json", true, None, &mut out);
    symtab_replay("tests/fixtures/orphan.sym.json", false, None, &mut out);
    symtab_replay("tests/fixtures/bad.json", false, None, &mut out);
    symtab_replay("tests/fixtures/missing.sym.json", false, None, &mut out);
    symtab_replay("tests/fixtures/stringep.json", false, None, &mut out);
    symtab_replay("tests/fixtures/nulafter.json", false, None, &mut out);
    symtab_replay("tests/fixtures/nulmid.json", false, None, &mut out);
    out.push(b"== tests/fixtures/selfpollute.json (non-.sym.json path: symtypes from own top level)".to_vec());
    symtab_replay_head("tests/fixtures/selfpollute.json", true, None, &mut out);
    check("symtab", &out);
}

// ---------------- srcmap ----------------

fn srcmap_replay(path: &str, cases: Option<&str>, out: &mut Vec<Vec<u8>>) {
    out.push(format!("== {path}").into_bytes());
    std::env::set_current_dir(manifest()).ok();
    let mut diag = Vec::new();
    let sm = y::sourcemap::SourceMap::load(&PathBuf::from(path), &mut |d| diag.extend_from_slice(d));
    out.extend(split_lines(&diag).iter().map(|l| l.to_vec()));
    let Some(sm) = sm else {
        out.push(b"load=NULL".to_vec());
        return;
    };
    out.push(b"load=ok".to_vec());
    let Some(cases) = cases else { return };
    for line in read_bytes(cases).split(|c| *c == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut it = line.splitn(3, |c| *c == b' ');
        if it.next() != Some(&b"K"[..]) {
            continue;
        }
        let module = it.next().unwrap_or(b"");
        let module = if module == b"@EMPTY@" { &b""[..] } else { module };
        let addr = pu32(it.next().unwrap_or(b""));
        let l = sm.lookup(module, addr);
        let (rc, stmt, hc) = match &l {
            Some(r) => (r.line_count, r.stmt, r.halmat_count),
            None => (0, 0, 0),
        };
        let mut o = format!("K rc={rc} stmt={stmt} hc={hc}").into_bytes();
        if let Some(r) = &l {
            for h in r.halmat.iter().take(if hc < 0 { 0 } else { hc as usize }) {
                o.extend_from_slice(format!(" {h}").as_bytes());
            }
        }
        out.push(o);
        if let Some(r) = &l {
            for (i, line) in r.lines.iter().enumerate() {
                if i >= rc.max(0) as usize || i >= 64 {
                    break;
                }
                let mut lo = b"  > ".to_vec();
                lo.extend_from_slice(line);
                out.push(lo);
            }
        }
    }
}

#[test]
fn golden_srcmap() {
    let i = "tests/fixtures/inputs";
    let mut out = Vec::new();
    srcmap_replay("tests/fixtures/hello.srcmap.json", Some(&format!("{i}/srcmap_cases_hello.srcmap.json")), &mut out);
    srcmap_replay("tests/fixtures/176-P.srcmap.json", Some(&format!("{i}/srcmap_cases_176-P.srcmap.json")), &mut out);
    srcmap_replay("tests/fixtures/srcmap_edge.json", Some(&format!("{i}/srcmap_cases_srcmap_edge.json")), &mut out);
    srcmap_replay("tests/fixtures/nounits.srcmap.json", None, &mut out);
    srcmap_replay("tests/fixtures/trunc.srcmap.json", None, &mut out);
    srcmap_replay("tests/fixtures/missing.srcmap.json", None, &mut out);
    check("srcmap", &out);
}

// ---------------- trace / dbg ----------------

fn parse_changes(spec: &[u8]) -> Vec<y::trace::RegChange> {
    if spec == b"-" {
        return Vec::new();
    }
    spec.split(|c| *c == b';')
        .filter_map(|tok| {
            let mut p = tok.splitn(3, |c| *c == b':');
            let name = p.next()?.to_vec();
            let old = pu32(p.next()?);
            let new = pu32(p.next()?);
            Some(y::trace::RegChange { name, old_val: old, new_val: new })
        })
        .collect()
}

fn split_arbitrary(line: &[u8]) -> (&[u8], &[u8]) {
    match line.windows(5).position(|w| w == b" ||| ") {
        Some(i) => (&line[..i], &line[i + 5..]),
        None => (line, &[][..]),
    }
}

fn deplaceholder(s: &[u8]) -> &[u8] {
    if s == b"@EMPTY@" {
        &[]
    } else {
        s
    }
}

/// replay trace cases; G-cases emit a b"G-SKIP" marker consumed by the
/// line-walking comparator in `trace_golden` against recorded `# G`
/// accessor inputs.
fn trace_replay(sym_path: Option<&str>, cases: &str, out: &mut Vec<Vec<u8>>) {
    std::env::set_current_dir(manifest()).ok();
    let sym = sym_path.map(|p| load_symtab(p, false).0);
    for raw in read_bytes(cases).split(|c| *c == b'\n') {
        if raw.is_empty() {
            continue;
        }
        let (head, disasm_raw) = split_arbitrary(raw);
        let disasm = deplaceholder(disasm_raw);
        let mut it = head.split(|c| *c == b' ');
        let t = it.next().unwrap();
        let mut next = || it.next().unwrap_or(b"-");
            
        match t {
            b"V" => {
                let name = deplaceholder(next());
                let val = pu32(next());
                let mut l = b"V ".to_vec();
                l.extend_from_slice(name);
                l.extend_from_slice(format!(" [").as_bytes());
                l.extend_from_slice(&y::trace::trace_format_reg_val(name, val));
                l.push(b']');
                out.push(l);
            }
            b"W" => {
                let lw = pi64(next()) as i32;
                let prefix = deplaceholder(next());
                let ch = parse_changes(next());
                let r = y::trace::trace_format_changes_wrapped(lw, prefix, &ch, 4096);
                for line in split_lines(&r) {
                    let mut o = b"W|".to_vec();
                    o.extend_from_slice(line);
                    out.push(o);
                }
            }
            b"L" => {
                let step = pi64(next()) as i32;
                let nia = pu32(next());
                let hw1 = pu32(next());
                let hw2 = pu32(next());
                let len = pi64(next()) as i32;
                let color = pi64(next());
                let sw = pi64(next()) as i32;
                let nw = pi64(next()) as i32;
                let ets = next().to_vec();
                let usesym = pi64(next());
                let ch = parse_changes(next());
                let el: Option<f64> = if ets == b"-" { None } else { std::str::from_utf8(&ets).ok().and_then(|s| s.parse().ok()) };
                let opts = y::trace::TraceLineOpts {
                    color: if color != 0 { Some(&y::trace::TRACE_COLOR_ANSI) } else { None },
                    sym: if usesym != 0 { sym.as_ref() } else { None },
                    step_width: sw,
                    nia_width: nw,
                    elapsed_time_us: el,
                };
                let r = y::trace::trace_format_line(step, nia, hw1, hw2, disasm, len, &ch, &opts, 4096);
                for line in split_lines(&r) {
                    let mut o = b"L|".to_vec();
                    o.extend_from_slice(line);
                    out.push(o);
                }
            }
            b"D" => {
                let step = pi64(next());
                let nia = pu32(next());
                let hw1 = pu32(next());
                let hw2 = pu32(next());
                let len = pi64(next()) as i32;
                let usesym = pi64(next());
                let ets = next().to_vec();
                let lw = pi64(next()) as i32;
                let ch = parse_changes(next());
                let el: Option<f64> = if ets == b"-" { None } else { std::str::from_utf8(&ets).ok().and_then(|s| s.parse().ok()) };
                let r = y::trace::trace_format_debug_line(
                    step, nia, hw1, hw2, disasm, len, &ch,
                    if usesym != 0 { sym.as_ref() } else { None },
                    el, lw, 4096,
                );
                for line in split_lines(&r) {
                    let mut o = b"D|".to_vec();
                    o.extend_from_slice(line);
                    out.push(o);
                }
            }
            b"G" => out.push(b"G-SKIP".to_vec()),
            _ => {}
        }
    }
}

fn trace_golden(sym_path: Option<&str>, cases: &str, name: &str) {
    let mut replay = Vec::new();
    trace_replay(sym_path, cases, &mut replay);
    let want = read_bytes(&format!("tests/golden/{name}.out"));
    let want: Vec<&[u8]> = split_lines(&want);
    let mut wi = 0;
    for l in replay {
        if l == b"G-SKIP" {
            assert!(want[wi].starts_with(b"# G "), "{name} line {}: expected # G input line", wi + 1);
            let v: Vec<u32> = want[wi][4..].split(|c| *c == b' ').map(pu32).collect();
            wi += 1;
            let inp = y::trace::RegDumpIn {
                bank: v[0],
                nia: v[1],
                cc: v[2],
                bsr: v[3],
                dsr: v[4],
                psw1: v[5],
                psw2: v[6],
                r: v[7..15].try_into().unwrap(),
                fp: v[15..23].try_into().unwrap(),
            };
            let dump = y::trace::trace_format_reg_dump(12345, Some(&y::trace::TRACE_COLOR_PLAIN), &inp);
            assert_eq!(dump.len(), y::trace::TRACE_REGDUMP_LINES);
            for d in dump {
                let mut o = b"G|".to_vec();
                o.extend_from_slice(&d);
                assert_eq!(want[wi], o.as_slice(), "{name} line {}", wi + 1);
                wi += 1;
            }
        } else {
            assert_eq!(want[wi], l.as_slice(), "{name} line {}", wi + 1);
            wi += 1;
        }
    }
    assert_eq!(wi, want.len(), "{name}: line count");
}

#[test]
fn golden_trace() {
    trace_golden(Some("tests/fixtures/countup-lnk101.json"), "tests/fixtures/inputs/trace_cases.txt", "trace");
}

#[test]
fn golden_trace_nosym() {
    trace_golden(None, "tests/fixtures/inputs/trace_cases.txt", "trace_nosym");
}

#[test]
fn golden_dbg() {
    std::env::set_current_dir(manifest()).ok();
    let (st, _diag) = load_symtab("tests/fixtures/countup-lnk101.json", false);
    let mut out = Vec::new();
    for raw in read_bytes("tests/fixtures/inputs/dbg_cases.txt").split(|c| *c == b'\n') {
        if raw.len() < 2 {
            continue;
        }
        let arg = deplaceholder(&raw[2..]);
        let mut l: Vec<u8> = Vec::new();
        if raw.starts_with(b"A0 ") {
            l.extend_from_slice(b"A0 ");
            l.extend_from_slice(&y::dbg::format_addr_plain(pu32(deplaceholder(&raw[3..]))));
        } else if raw[0] == b'A' {
            l.extend_from_slice(b"A ");
            l.extend_from_slice(&y::dbg::format_addr(&st, pu32(arg)));
        } else if raw[0] == b'E' {
            match y::dbg::resolve_addr(&st, arg) {
                Some(v) => l = format!("E ok=1 val={v}").into_bytes(),
                None => l = b"E ok=0 val=0".to_vec(),
            }
        } else if raw[0] == b'K' {
            let toks = y::dbg::tokenize(arg);
            let n0 = toks.len();
            let toks2 = y::dbg::split_digit_suffix(&toks);
            let mut o = format!("K t={n0} s={}", toks2.len()).into_bytes();
            for t in &toks2 {
                o.extend_from_slice(b" [");
                o.extend_from_slice(t);
                o.push(b']');
            }
            l = o;
        } else {
            continue;
        }
        out.push(l);
    }
    check("dbg", &out);
}
