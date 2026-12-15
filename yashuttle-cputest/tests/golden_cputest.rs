//! Deck-replay goldens (ragc #48 row 13, batch sw-150): every replayable
//! stock CPU functional deck runs through its held Rust seam and must
//! byte-match the stock oracle probe's committed golden; the harness
//! report itself is pinned against tests/golden/report.golden.

use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}
fn goldens() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn check_deck(name: &str) {
    let got = yashuttle_cputest::replay(name, &fixtures()).expect("replay");
    let deck = yashuttle_cputest::DECKS.iter().find(|d| d.name == name).unwrap();
    let want = yashuttle_cputest::golden_lines(&goldens(), deck.golden);
    let diffs = yashuttle_cputest::diff_lines(&got, &want);
    assert!(diffs.is_empty(), "{name}: {} diffs, first {:?}", diffs.len(), diffs.first());
    assert!(!want.is_empty(), "{name}: empty golden");
}

#[test]
fn golden_decode() {
    check_deck("decode");
}
#[test]
fn golden_ea() {
    check_deck("ea");
}
#[test]
fn golden_ea16() {
    check_deck("ea16");
}
#[test]
fn golden_expand() {
    check_deck("expand");
}
#[test]
fn golden_expanddse() {
    check_deck("expanddse");
}
#[test]
fn golden_shift() {
    check_deck("shift");
}
#[test]
fn golden_ccarith() {
    check_deck("ccarith");
}
#[test]
fn golden_cclogical() {
    check_deck("cclogical");
}
#[test]
fn golden_cpu_instr_exec() {
    check_deck("cpu-instr-exec");
}

#[test]
fn golden_tostr() {
    check_deck("tostr");
}

/// The harness's own stdout is a committed golden too: report format and
/// deck order are part of the acceptance contract.
#[test]
fn golden_report() {
    let got = yashuttle_cputest::run_all(&fixtures(), &goldens());
    let want = std::fs::read_to_string(goldens().join("report.golden")).expect("report.golden");
    assert_eq!(got, want, "harness report drifted from golden:\n{got}");
}

/// Comparator must be able to fail: a one-character tamper and a dropped
/// line must each be reported (kills always-empty diff mutants).
#[test]
fn comparator_detects_tampering() {
    let want = yashuttle_cputest::golden_lines(&goldens(), "decode.golden");
    let mut tampered = want.clone();
    let mid = tampered.len() / 2;
    tampered[mid].push('!');
    let d = yashuttle_cputest::diff_lines(&tampered, &want);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].line, mid);

    let mut dropped = want.clone();
    dropped.remove(mid);
    let d = yashuttle_cputest::diff_lines(&dropped, &want);
    assert!(!d.is_empty(), "dropped line went undetected");
    assert!(d.iter().any(|x| x.got.starts_with("<len ")), "no length diff for short deck");
}

/// The exec deck went from STUB to replayable when the cpucore seam landed
/// (#48 row 13): it must be a live deck, never silently skipped.
#[test]
fn exec_deck_is_registered() {
    let deck = yashuttle_cputest::DECKS.iter()
        .find(|d| d.name == "cpu-instr-exec").unwrap();
    assert!(deck.stub.is_none(), "cpu-instr-exec reverted to stub");
    assert!(!deck.input.is_empty() && !deck.golden.is_empty());
    yashuttle_cputest::replay("cpu-instr-exec", &fixtures()).expect("exec replay");
}
