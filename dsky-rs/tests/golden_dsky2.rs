//! sw-143 (#48 row 4) differential goldens: stock yaDSKY2 oracle (compiled
//! VERBATIM under the fake wx shim, `oracle/build_dsky2.sh`) vs the Rust
//! `dsky2::drive::run_script` driver, byte-for-byte on the same scripts.
//!
//! Regenerate goldens: `sh oracle/build_dsky2.sh && (cd oracle && \
//! ./bin/dsky2_oracle < script_dsky2.txt > golden_dsky2_run1.out && \
//! cp golden_dsky2_run1.out golden_dsky2_run2.out && \
//! ./bin/dsky2_oracle --test-uplink < script_dsky2_ul.txt > golden_dsky2_ul.out)`.

use std::path::Path;

fn oracle_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle")
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("missing {} — run oracle/build_dsky2.sh: {e}", p.display()))
}

#[test]
fn co_run_matches_stock_golden() {
    let od = oracle_dir();
    let script = read(&od.join("script_dsky2.txt"));
    let golden = read(&od.join("golden_dsky2_run1.out"));
    let got = dsky_rs::dsky2::drive::run_script(&script, false);
    if got != golden {
        let mut first = String::new();
        for (i, (a, b)) in got.lines().zip(golden.lines()).enumerate() {
            if a != b {
                first = format!("\nline {}:\n rust: {a}\nstock: {b}", i + 1);
                break;
            }
        }
        panic!(
            "dsky2 co-run differs (rust {} lines vs stock {} lines){first}",
            got.lines().count(),
            golden.lines().count()
        );
    }
}

#[test]
fn co_run_matches_stock_golden_test_uplink() {
    let od = oracle_dir();
    let script = read(&od.join("script_dsky2_ul.txt"));
    let golden = read(&od.join("golden_dsky2_ul.out"));
    let got = dsky_rs::dsky2::drive::run_script(&script, true);
    assert_eq!(got, golden, "test-uplink co-run differs");
}

#[test]
fn golden_deterministic() {
    let od = oracle_dir();
    let r1 = read(&od.join("golden_dsky2_run1.out"));
    let r2 = read(&od.join("golden_dsky2_run2.out"));
    assert_eq!(r1, r2, "stock oracle golden not reproducible");
}
