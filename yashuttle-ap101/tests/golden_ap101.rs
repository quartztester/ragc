//! Byte-golden gate: the Rust port's scenario transcripts must equal the
//! stock C oracle's (oracle/probe.c over verbatim stock ap101.c) byte for
//! byte. Regenerate with `sh oracle/regen.sh`.

use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn goldens_match_stock_oracle() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixtures = crate_dir.join("tests/fixtures");
    let goldens = crate_dir.join("tests/golden");

    // scenario output files (snapshots/traces/patches) land in CWD — give
    // every scenario the same kind of empty scratch dir regen.sh uses.
    let scratch = std::env::temp_dir().join(format!(
        "yashuttle-ap101-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).expect("scratch dir");
    std::env::set_current_dir(&scratch).expect("chdir scratch");

    let mut names: Vec<String> = fs::read_dir(&fixtures)
        .expect("fixtures dir")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".in"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 21, "fixture count drifted");

    let mut fails: Vec<String> = Vec::new();
    for name in names {
        let stem = name.strip_suffix(".in").unwrap();
        let expected = fs::read_to_string(goldens.join(format!("{}.golden", stem)))
            .unwrap_or_else(|_| panic!("missing golden {}.golden", stem));
        let mut got = String::new();
        yashuttle_ap101::scenario::run(&fixtures.join(&name), &mut got);
        if got != expected {
            // first differing line for the failure message
            let d = got
                .lines()
                .zip(expected.lines())
                .position(|(g, e)| g != e)
                .unwrap_or_else(|| got.lines().count().min(expected.lines().count()));
            fails.push(format!(
                "{}: first diff at line {}:\n  rust: {:?}\n  gold: {:?}",
                name,
                d + 1,
                got.lines().nth(d).unwrap_or("<eof>"),
                expected.lines().nth(d).unwrap_or("<eof>")
            ));
        }
        clean_scratch(&scratch);
    }
    let _ = fs::remove_dir_all(&scratch);
    assert!(fails.is_empty(), "golden mismatches:\n{}", fails.join("\n"));
}

fn clean_scratch(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(p);
            } else {
                let _ = fs::remove_file(p);
            }
        }
    }
}
