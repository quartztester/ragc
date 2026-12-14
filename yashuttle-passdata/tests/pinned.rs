//! Byte-pinning for the three PASS-library fixtures: manifest, load+validate,
//! lookups, normalized-dump goldens.  Regenerate goldens with
//! UPDATE_GOLDENS=1 cargo test (then diff — they must only move when the
//! fixtures' provenance changes, which is forbidden without a NOTES update).

use std::path::{Path, PathBuf};

use yashuttle_passdata::{load_fixture, sha256_hex};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.dump.txt"))
}

fn check_or_update(golden: &Path, got: &str) {
    if std::env::var("UPDATE_GOLDENS").is_ok() {
        std::fs::write(golden, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(golden)
        .unwrap_or_else(|e| panic!("missing golden {}: {e} — run UPDATE_GOLDENS=1", golden.display()));
    assert_eq!(want, got, "normalized dump diverged from {}", golden.display());
}

#[test]
fn manifest_pins_fixture_bytes() {
    let dir = fixtures();
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    let lines: Vec<&str> = sums.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 3);
    for line in &lines {
        let (sha, file) = line.split_once("  ").unwrap();
        let bytes = std::fs::read(dir.join(file.trim())).unwrap();
        assert_eq!(sha256_hex(&bytes), sha, "{file} drifted from manifest");
    }
    // belt-and-braces: the pins themselves, so editing SHA256SUMS alone fails
    let mut m: Vec<(String, String)> = lines
        .iter()
        .map(|l| {
            let (h, f) = l.split_once("  ").unwrap();
            (h.trim().to_string(), f.trim().to_string())
        })
        .collect();
    m.sort(); // sorts by (sha, file); order the expected list the same way to compare
    assert_eq!(
        m,
        [
            ("1d7f669c578733570ef02198386fd3554bf3dc57673b3695f6fe448d7b9ac9ce".into(), "ERRORLIB.json".into()),
            ("4e7e2a04ee6d4455c6c22fdb13c6650a79f6ede7d76c052d38a310e94d5b8404".into(), "TEMPLIB.json".into()),
            ("ca3d163bab055381827226140568f3bef7eaac187cebd76878e0b63e9e442356".into(), "ACCESS.json".into()),
        ]
    );
}

#[test]
fn all_three_libraries_load_and_validate() {
    let dir = fixtures();
    for (name, want_entries) in [("ACCESS.json", 0usize), ("ERRORLIB.json", 697), ("TEMPLIB.json", 5)] {
        let (_bytes, lib) = load_fixture(&dir, name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(lib.len(), want_entries, "{name} entry count");
    }
}

#[test]
fn errorlib_lookups() {
    let (_, lib) = load_fixture(&fixtures(), "ERRORLIB.json").unwrap();
    let e = lib.get_code("DA9").unwrap();
    assert_eq!(e[0], "2");
    assert_eq!(e[1], "ILLEGAL ATTRIBUTE SPECIFIED FOR EVENT DATA TYPE");
    assert_eq!(lib.get_code("sq4").unwrap().len(), 3);
    // fixed-width verbatim key still resolves via exact get()
    assert!(lib.get("DA9     ").is_some());
    assert!(lib.get_code("ZZZ999").is_none());
    // a 1-line "classification" comment row parses like any other entry
    let r = lib.get("R       ").expect("classification row R must be pinned");
    assert_eq!(r.len(), 1);
    assert!(r[0].starts_with("CLASSIFICATION \"R\""));
}

#[test]
fn templib_and_access_lookups() {
    let (_, t) = load_fixture(&fixtures(), "TEMPLIB.json").unwrap();
    let s = t.get("@@SIMPLE").unwrap();
    assert_eq!(s.len(), 3);
    assert!(s[0].starts_with(" SIMPLE2: EXTERNAL PROCEDURE ;"));
    assert_eq!(t.get_code("@@cpl189").unwrap().len(), 6);
    // 80-column template padding is preserved verbatim
    assert!(s[0].ends_with(' '), "template line padding must survive parse");
    let (_, a) = load_fixture(&fixtures(), "ACCESS.json").unwrap();
    assert!(a.is_empty());
}

#[test]
fn normalized_dump_goldens() {
    let dir = fixtures();
    for name in ["ACCESS.json", "ERRORLIB.json", "TEMPLIB.json"] {
        let (bytes, lib) = load_fixture(&dir, name).unwrap();
        let dump = lib.normalized_dump(&sha256_hex(&bytes));
        check_or_update(&golden_path(name), &dump);
    }
}

#[test]
fn golden_dumps_cover_every_entry() {
    // the dump must be a total function of the library: one line per entry
    let dir = fixtures();
    for (name, want) in [("ACCESS.json", 1usize), ("ERRORLIB.json", 698), ("TEMPLIB.json", 6)] {
        let (bytes, lib) = load_fixture(&dir, name).unwrap();
        let dump = lib.normalized_dump(&sha256_hex(&bytes));
        assert_eq!(dump.lines().count(), want, "{name} dump lines (header + entries)");
        assert_eq!(dump.lines().count() - 1, lib.len(), "{name} dump rows vs entries");
    }
}
