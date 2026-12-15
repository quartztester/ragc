//! to_str seam tests (sw-153, #48 row 13): the 20,000 stock toStr
//! fixtures (instr_tostr_fixtures.h — stock test_instr_tostr passes
//! 20000/20000 against them) replayed against BOTH the harvested
//! expectations and the live stock oracle's own stdout
//! (oracle/probe.c `tostr-pairs`), plus two exhaustive 65536-entry hw1
//! sweeps (hw2=0 and 0xffff) pinning every mnemonic/pattern in the
//! grammar, and direct spot pins of the grammar's branch markers.
use std::fs;
use yashuttle_decode::to_str;

fn path(dir: &str, name: &str) -> std::path::PathBuf {
    let mut p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push(dir);
    p.push(name);
    p
}
fn read(dir: &str, name: &str) -> String {
    fs::read_to_string(path(dir, name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn stock_fixture_expectations_20000() {
    // tostr_fixtures.tsv: {hw1,hw2,str} harvested verbatim from the
    // stock fixture header (the corpus stock test_instr_tostr checks
    // instr_to_str against, generated from the live CoffeeScript toStr).
    let n = read("tests/fixtures", "tostr_fixtures.tsv")
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let f: Vec<&str> = line.splitn(3, '\t').collect();
            let (h1, h2): (u16, u16) = (f[0].parse().unwrap(), f[1].parse().unwrap());
            assert_eq!(to_str(h1, h2), f[2], "fixture {i} ({h1},{h2})");
        })
        .count();
    assert_eq!(n, 20000, "fixture corpus must be complete");
}

#[test]
fn golden_stock_oracle_fixture_replay() {
    // Live stock oracle: probe tostr-pairs over the same 20k pairs.
    let got = read("tests/fixtures", "tostr_pairs.txt");
    let want = read("tests/golden", "tostr_fixtures.out");
    let mut w = want.lines();
    for line in got.lines() {
        let mut it = line.split_whitespace().map(|x| x.parse::<u16>().unwrap());
        let exp = w.next().expect("tostr_fixtures.out short");
        assert_eq!(to_str(it.next().unwrap(), it.next().unwrap()), exp, "pair {line}");
    }
    assert!(w.next().is_none(), "tostr_fixtures.out long");
}

#[test]
fn golden_full_tostr_sweep_hw2_0000() {
    let want = read("tests/golden", "tostr_hw2_0000.txt");
    let mut w = want.lines();
    for hw in 0..=0xffffu16 {
        assert_eq!(to_str(hw, 0x0000), w.next().expect("sweep short"), "hw1 {hw:04x}");
    }
    assert!(w.next().is_none(), "sweep long");
}

#[test]
fn golden_full_tostr_sweep_hw2_ffff() {
    let want = read("tests/golden", "tostr_hw2_ffff.txt");
    let mut w = want.lines();
    for hw in 0..=0xffffu16 {
        assert_eq!(to_str(hw, 0xffff), w.next().expect("sweep short"), "hw1 {hw:04x}");
    }
    assert!(w.next().is_none(), "sweep long");
}

#[test]
fn grammar_anchors() {
    // Branch-marker spot pins, each line hand-checked against the stock
    // fixture corpus (first occurrence) — kills grammar-branch mutants
    // even if a golden file were swapped: mnemonic rpad to 5, X'' hex
    // from as_hex(4), signed decimal fields, (i,b) operand parens.
    assert_eq!(to_str(39393, 29379), "LH   1,X'0038'(1)");
    assert_eq!(to_str(55867, 43891), "BCTB 2,X'000e'");
    assert_eq!(to_str(48872, 20119), "LFXI 6,6");
    assert_eq!(to_str(54875, 3356), "UNDEFINED");
    // UNDEFINED is hw1-only (54875=0xd6bb matches no pattern); 0x0000
    // DOES match ("A") — both directions pinned here.
    assert_eq!(to_str(0xd6bb, 0x0000), "UNDEFINED");
    assert_eq!(to_str(0x0000, 0x0000), "A    0,X'0000'(0)");
}
