//! q12 L4 (ragc #48) guard: GeminiCatchUp `.obc` fixture/evidence manifest.
//!
//! oracle/gen_gemini_obc.py swept EVERY program source in the stock
//! GeminiCatchUpandRendezvousProgram through the real gcc-built stock yaASM
//! (verbatim yaASM.c). None assembles (1965 IBM 7090/7094 ground-sim
//! source — see NOTES.md "GeminiCatchUp .obc fixtures" section), so the
//! committed manifest is pure per-program evidence-skip: 34 rows, zero
//! silent holes. This test needs NO oracle and NO stock tree (manifest is
//! the committed evidence, goldens-free like yaasm-rs/tests/goldens.rs).
//!
//! If a future regeneration produces a `fixture` row, its tape must be
//! committed as tests/fixtures/gemini_<src>.bin with sha256 recomputed
//! here, and gemini_fixture_roundtrip re-assembles it through the stock
//! oracle ($YAASM_ORACLE + $GEMINI_SRC; skipped per-case when absent —
//! never hard-asserted). The yaobc-decode leg of the round-trip stays
//! document-skipped: `Obc` has no program-deck loader (NOTES Verdicts).
use std::fs;
use std::path::{Path, PathBuf};
use yashuttle_passdata::sha256_hex;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
}

fn manifest_rows() -> (Vec<String>, Vec<Vec<String>>) {
    let p = fixtures_dir().join("gemini_obc_manifest.tsv");
    let text = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut lines = text.lines().filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').map(String::from).collect::<Vec<_>>());
    let hdr = lines.next().unwrap_or_default();
    (hdr, lines.filter(|r| r.len() > 1).collect())
}

fn col(hdr: &[String], name: &str) -> usize {
    hdr.iter().position(|h| h == name).unwrap_or_else(|| panic!("no {name} column"))
}

#[test]
fn gemini_manifest_no_silent_holes() {
    let (hdr, rows) = manifest_rows();
    let (s, rc, bin, err) = (col(&hdr, "status"), col(&hdr, "rc"),
                             col(&hdr, "bin_produced"), col(&hdr, "first_error"));
    // 34 program sources at pinned f5e749f (35 files minus Makefile);
    // count guard turns a silently-shrunk manifest into a failure.
    assert_eq!(rows.len(), 34, "GeminiCatchUp program-source row count");
    for r in &rows {
        match r[s].as_str() {
            "evidence-skip" => {
                assert_ne!(r[rc], "0", "{}: evidence-skip but rc=0", r[0]);
                assert_eq!(r[bin], "none", "{}: evidence-skip but bin produced", r[0]);
                assert!(!r[err].is_empty(), "{}: evidence-skip without verbatim error", r[0]);
                assert!(r[err].starts_with(&r[0]), "{}: error not from this file", r[0]);
            }
            "fixture" => {
                let f = fixtures_dir().join(format!("gemini_{}.bin", r[0]));
                let tape = fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                assert_eq!(sha256_hex(&tape), r[bin], "{}: tape sha256 pin", r[0]);
            }
            other => panic!("{}: unknown status {other:?}", r[0]),
        }
    }
}

#[test]
fn gemini_fixture_roundtrip() {
    let (hdr, rows) = manifest_rows();
    let s = col(&hdr, "status");
    let fixtures: Vec<&Vec<String>> = rows.iter().filter(|r| r[s] == "fixture").collect();
    if fixtures.is_empty() {
        // 0 fixtures is the swept verdict; the loop below is the live
        // round-trip if regeneration ever produces one.
        return;
    }
    let (probe, src) = (std::env::var("YAASM_ORACLE"), std::env::var("GEMINI_SRC"));
    let (Ok(probe), Ok(src)) = (probe, src) else {
        eprintln!("SKIP roundtrip: YAASM_ORACLE/GEMINI_SRC unset ({} fixtures)", fixtures.len());
        return;
    };
    for r in &fixtures {
        // std-only scratch dir (no tempfile crate; reuse-ladder rung 3)
        let work = std::env::temp_dir().join(format!("yaobc-rt-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::copy(Path::new(&src).join(&r[0]), work.join(&r[0])).unwrap();
        let out = std::process::Command::new(&probe)
            .arg(format!("--input={}", r[0])).current_dir(&work).output().unwrap();
        assert!(out.status.success(), "{}: oracle rc != 0", r[0]);
        let tape = fs::read(work.join("yaASM.bin")).unwrap();
        std::fs::remove_dir_all(&work).ok();
        assert_eq!(sha256_hex(&tape), r[col(&hdr, "bin_produced")], "{}: reassembly", r[0]);
    }
}
