//! Golden replay: run every fixture through the ported machine and
//! byte-compare its emitted trace with the stock oracle transcript.

use yashuttle_cpucore::trace::{read_lines, run_fixture};

fn check(name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let fixture = read_lines(&dir.join("fixtures").join(format!("{name}.txt")));
    let golden = read_lines(&dir.join("golden").join(format!("{name}.golden")));
    let got: Vec<String> = run_fixture(&fixture)
        .into_iter()
        .filter(|l| l.starts_with("T "))
        .collect();
    let want: Vec<String> = golden
        .iter()
        .filter(|l| l.starts_with("T "))
        .cloned()
        .collect();
    assert!(!want.is_empty(), "{name}: empty golden");
    let mut bad = 0usize;
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        if g != w {
            if bad < 6 {
                println!("MISMATCH {name} line {i}\n  rust:  {g}\n  stock: {w}");
            }
            bad += 1;
        }
    }
    assert_eq!(
        got.len(),
        want.len(),
        "{name}: emitted {} lines, golden has {}",
        got.len(),
        want.len()
    );
    assert_eq!(bad, 0, "{name}: {bad} mismatched golden lines");
}

#[test]
fn golden_all() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            e.unwrap()
                .path()
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    names.sort();
    assert!(names.len() >= 15, "expected 15 scenarios, found {names:?}");
    for n in &names {
        check(n);
    }
}
