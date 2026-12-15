//! Committed-golden tier of the halmat2 fixture decks (ragc #48, sw-153):
//! recomputes sha256 of every committed artifact and asserts it equals the
//! manifest.tsv / provenance.tsv columns — no HALSFC oracle needed. The
//! full compile+run decks (h5/scripts/run.sh, readstdin/scripts/run_one.sh)
//! stay fleet-local: HALSFC needs the XPL toolchain + stock tree, which CI
//! cannot rebuild. Deck dirs are globbed, so the readstdin deck is picked
//! up automatically when queue9 lands it. Ports h5/scripts/check_provenance.py
//! and check_all.py; runs in ms (std-only hashing via yashuttle-passdata).
use std::fs;
use std::path::{Path, PathBuf};
use yashuttle_passdata::sha256_hex;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("halmat2-fixtures")
}

/// (header, rows) of a TSV.
fn tsv(path: &Path) -> (Vec<String>, Vec<Vec<String>>) {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut lines = text.lines()
        .map(|l| l.split('\t').map(String::from).collect::<Vec<_>>());
    let hdr = lines.next().unwrap_or_default();
    (hdr, lines.filter(|r| r.len() > 1).collect())
}

fn col(hdr: &[String], name: &str) -> usize {
    hdr.iter().position(|h| h == name).unwrap_or_else(|| panic!("no {name} column in {hdr:?}"))
}

fn decks() -> Vec<PathBuf> {
    let mut d: Vec<PathBuf> = fs::read_dir(fixtures()).unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("manifest.tsv").is_file())
        .collect();
    d.sort();
    assert!(!d.is_empty(), "no deck manifest.tsv found under halmat2-fixtures/");
    d
}

#[test]
fn deck_golden_hashes_match_manifest() {
    let mut checked = 0;
    let mut bad = Vec::new();
    for deck in decks() {
        let name = deck.file_name().unwrap().to_string_lossy().into_owned();
        let (hdr, rows) = tsv(&deck.join("manifest.tsv"));
        let (io, ie) = (col(&hdr, "stdout_sha256"), col(&hdr, "stderr_sha256"));
        for r in rows {
            for (ext, idx) in [("stdout", io), ("stderr", ie)] {
                let p = deck.join("goldens").join(format!("{}.{}", r[0], ext));
                let got = sha256_hex(&fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())));
                checked += 1;
                if got != r[idx] {
                    bad.push(format!("{name}/{}.{ext}: manifest {}, file {got}", r[0], r[idx]));
                }
            }
        }
    }
    println!("deck_golden_hashes: {checked} golden files OK");
    assert!(bad.is_empty(), "golden hash drift:\n{}", bad.join("\n"));
}

#[test]
fn deck_stdout_matches_expected_stdout() {
    // Port of h5/scripts/check_all.py: golden bytes vs the human-readable
    // manifest column, newline-tolerant ($() semantics), "(silent)" = "".
    let mut checked = 0;
    let mut bad = Vec::new();
    for deck in decks() {
        let name = deck.file_name().unwrap().to_string_lossy().into_owned();
        let (hdr, rows) = tsv(&deck.join("manifest.tsv"));
        let Some(ie) = hdr.iter().position(|h| h == "expected_stdout") else { continue }; // readstdin/extension have no such column
        for r in rows {
            let exp = if r[ie] == "(silent)" { String::new() } else { r[ie].replace("\\n", "\n") };
            let act = fs::read_to_string(deck.join("goldens").join(format!("{}.stdout", r[0])))
                .unwrap_or_else(|e| panic!("{name}/{}.stdout: {e}", r[0]));
            checked += 1;
            if act.trim_end_matches('\n') != exp.trim_end_matches('\n') {
                bad.push(format!("{name}/{}: expected {exp:?}, golden {act:?}", r[0]));
            }
        }
    }
    println!("expected_stdout: {checked} goldens OK");
    assert!(bad.is_empty(), "expected_stdout divergence:\n{}", bad.join("\n"));
}

#[test]
fn no_orphan_goldens() {
    // Back direction of the manifest checks: every file under a deck's
    // goldens/ must be named by some manifest row (<case>.stdout/.stderr),
    // else a silently-swapable golden hides. Whitelist entries are
    // deck-relative paths for files legitimately not named by the deck
    // convention — EMPTY as checked today on both the sw-153 tree (h5,
    // extension) and the grafted queue9 layout (adds readstdin); if a deck
    // ever needs an entry, add it here explicitly with a why, never a glob.
    const WHITELIST: [&str; 0] = [];
    let mut orphans = Vec::new();
    let mut checked = 0;
    for deck in decks() {
        let name = deck.file_name().unwrap().to_string_lossy().into_owned();
        let (_, rows) = tsv(&deck.join("manifest.tsv"));
        let named: Vec<String> = rows.iter()
            .flat_map(|r| [format!("{}.stdout", r[0]), format!("{}.stderr", r[0])])
            .collect();
        let goldens = deck.join("goldens");
        for f in fs::read_dir(&goldens).unwrap_or_else(|e| panic!("{}: {e}", goldens.display())) {
            let file = f.unwrap().path();
            if !file.is_file() { continue }
            checked += 1;
            let rel = format!("{name}/goldens/{}", file.file_name().unwrap().to_string_lossy());
            if !named.iter().any(|n| file.ends_with(n)) && !WHITELIST.contains(&rel.as_str()) {
                orphans.push(rel);
            }
        }
    }
    println!("no_orphan_goldens: {checked} golden files, {} orphan(s)", orphans.len());
    assert!(orphans.is_empty(), "goldens not referenced by any manifest row:\n{}", orphans.join("\n"));
}

#[test]
fn h5_corpus_provenance() {
    // Port of h5/scripts/check_provenance.py: vendored .hal sha256+size.
    let here = fixtures().join("h5");
    let (hdr, rows) = tsv(&here.join("provenance.tsv"));
    let (ih, ib) = (col(&hdr, "sha256"), col(&hdr, "bytes"));
    let mut bad = Vec::new();
    for r in rows {
        let data = fs::read(here.join(&r[0])).unwrap_or_else(|e| panic!("{}: {e}", r[0]));
        let got = sha256_hex(&data);
        if got != r[ih] || data.len() != r[ib].parse::<usize>().unwrap() {
            bad.push(format!("{}: provenance {} {}b, file {got} {}b", r[0], r[ih], r[ib], data.len()));
        }
    }
    assert!(bad.is_empty(), "provenance drift:\n{}", bad.join("\n"));
}
