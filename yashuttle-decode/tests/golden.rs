//! Golden tests: Rust decode vs stock-C oracle dumps (oracle/build.sh).
//! The two 65536-line full sweeps are the anti-transcription guarantee:
//! one wrong entry in the generated table shows up as a byte diff.
use std::fs;

fn golden(name: &str) -> String {
    let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/golden");
    p.push(name);
    fs::read_to_string(p).expect(name)
}

fn assert_same(name: &str, got: String) {
    let want = golden(name);
    let mut w = want.lines();
    let mut g = got.lines();
    for i in 1.. {
        match (w.next(), g.next()) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => panic!("{name} line {i}:\n want: {a}\n  got: {b}"),
            (None, None) => return,
            _ => panic!("{name}: line count mismatch (want {}, got {})",
                want.lines().count(), got.lines().count()),
        }
    }
    unreachable!()
}

#[test]
fn golden_full_table_all_65536_hw1() {
    let mut s = String::with_capacity(1 << 21);
    for hw in 0..=0xffffu32 {
        let nm = yashuttle_decode::instr_decode(hw, 0)
            .map(|d| d.nm)
            .unwrap_or("UNDEFINED");
        s.push_str(&format!("{hw:04x} {nm}\n"));
    }
    assert_same("table.txt", s);
}

#[test]
fn golden_full_decode_sweep_hw2_0000() {
    let mut s = String::with_capacity(1 << 23);
    for hw in 0..=0xffffu32 {
        s.push_str(&yashuttle_decode::decode_line(hw, 0x0000));
        s.push('\n');
    }
    assert_same("decode_hw2_0000.txt", s);
}

#[test]
fn golden_full_decode_sweep_hw2_ffff() {
    let mut s = String::with_capacity(1 << 23);
    for hw in 0..=0xffffu32 {
        s.push_str(&yashuttle_decode::decode_line(hw, 0xffff));
        s.push('\n');
    }
    assert_same("decode_hw2_ffff.txt", s);
}

#[test]
fn golden_fixture_replay() {
    let pairs = read_fixture("decode_pairs.txt");
    let want = golden("fixtures.out");
    let mut w = want.lines();
    for line in pairs.lines() {
        let mut it = line.split_whitespace().map(|x| x.parse::<u32>().unwrap());
        let (h1, h2) = (it.next().unwrap(), it.next().unwrap());
        let got = yashuttle_decode::decode_line(h1, h2);
        let exp = w.next().expect("fixtures.out short");
        assert_eq!(got, exp, "fixture {h1} {h2}");
    }
    assert!(w.next().is_none(), "fixtures.out long");
}

#[test]
fn fixtures_semantic_vs_js_reference() {
    // decode_fixtures.tsv: harvested expectations from the stock test
    // header, which were generated against the reference gpc JS — this
    // pins Rust+oracle against BOTH agreeing with the JS reference.
    for (n, line) in read_fixture("decode_fixtures.tsv").lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        let (h1, h2): (u32, u32) = (f[0].parse().unwrap(), f[1].parse().unwrap());
        let matched = f[2] == "true";
        let d = yashuttle_decode::instr_decode(h1, h2);
        assert_eq!(d.is_some(), matched, "fixture {n} match flag");
        if !matched {
            continue;
        }
        let d = d.unwrap();
        assert_eq!(d.nm, f[3], "fixture {n} nm ({h1},{h2})");
        assert_eq!(d.nia_incr.to_string(), f[4], "fixture {n} len");
        assert_eq!(d.extended, f[5] == "true", "fixture {n} ext");
        assert_eq!((d.has_ia, d.ia), (f[6] == "true", f[7].parse().unwrap()), "fixture {n} ia");
        assert_eq!((d.has_ii, d.ii), (f[8] == "true", f[9].parse().unwrap()), "fixture {n} ii");
        assert_eq!(d.addr_width.to_string(), f[10], "fixture {n} addrWidth");
        assert_eq!(d.op_type.to_string(), f[11], "fixture {n} opType");
        let mut got: Vec<String> = Vec::new();
        for c in 0..yashuttle_decode::FIELD_TABLE_SIZE {
            if d.present[c] {
                got.push(format!("{}={}", c as u8 as char, d.field[c]));
            }
        }
        // fixture field order is JS insertion order; compare as sets
        let mut exp: Vec<&str> = f[12].split(',').collect();
        got.sort();
        exp.sort();
        assert_eq!(got, exp, "fixture {n} fields");
    }
}

fn read_fixture(name: &str) -> String {
    let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/fixtures");
    p.push(name);
    fs::read_to_string(p).expect(name)
}
