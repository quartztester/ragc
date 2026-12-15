//! yashuttle-cputest — the CPU deck-replay acceptance spine for the
//! yaGPC2 (AP-101S) Rust port (ragc #48 row 13, batch sw-150).
//!
//! Replays the stock CPU functional test decks — the headless corpora the
//! stock Makefile runs (`test/test_cpu_instr_decode.c`, `test/test_cpu_ea.c`
//! fixtures, same byte contract as `make test`) — through the HELD Rust
//! seams (`yashuttle-decode::decode_line`, `yashuttle-cpuea::trace::*`).
//! Goldens in tests/golden/ are the stock C oracle probes' own stdout
//! (verbatim stock sources under oracle/; regeneration in oracle/build.sh).
//!
//! Deck statuses:
//!   replay  — driven through a held seam and byte-diffed against the
//!             stock oracle golden (10 decks — no stubs since the cpucore
//!             seam landed: cpu-instr-exec registers
//!             `yashuttle_cpucore::trace::run_fixture` here, #48 row 13;
//!             tostr registers `yashuttle_decode::to_str`, sw-153).
//!   stub    — stock corpus exists but no held crate exposes the seam
//!             yet; replay returns Err with the seam name.  None today.
#![forbid(unsafe_code)]

pub use yashuttle_cpuea::trace;

/// One functional deck: deck input file under tests/fixtures/, stock
/// golden under tests/golden/.
pub struct Deck {
    pub name: &'static str,
    pub input: &'static str,
    pub golden: &'static str,
    /// None = replayable through a held seam; Some(msg) = documented stub.
    pub stub: Option<&'static str>,
}

/// Ledger order = stock Makefile unit-test order for the CPU tier.
pub const DECKS: &[Deck] = &[
    Deck { name: "decode", input: "decode_pairs.txt", golden: "decode.golden", stub: None },
    Deck { name: "ea", input: "ea.in", golden: "ea.golden", stub: None },
    Deck { name: "ea16", input: "ea16.in", golden: "ea16.golden", stub: None },
    Deck { name: "expand", input: "expand.in", golden: "expand.golden", stub: None },
    Deck { name: "expanddse", input: "expanddse.in", golden: "expanddse.golden", stub: None },
    Deck { name: "shift", input: "shift.in", golden: "shift.golden", stub: None },
    Deck { name: "ccarith", input: "ccarith.in", golden: "ccarith.golden", stub: None },
    Deck { name: "cclogical", input: "cclogical.in", golden: "cclogical.golden", stub: None },
    Deck {
        name: "cpu-instr-exec",
        input: "instr_stream.txt",
        golden: "instr_stream.golden",
        stub: None,
    },
    // toStr corpus is Makefile-later than the exec test (test_instr_tostr),
    // and stock `make test` runs it in that position; ledger keeps it last.
    Deck { name: "tostr", input: "tostr_pairs.txt", golden: "tostr.golden", stub: None },
];

/// One line-level golden mismatch.
#[derive(Debug, PartialEq, Eq)]
pub struct LineDiff {
    pub line: usize,
    pub got: String,
    pub want: String,
}

/// Parse one "hw1 hw2" deck line (decimal, as harvested from the stock
/// fixture table).  Same input grammar the stock probe's decode-pairs
/// stdin reads.
pub fn parse_pair(line: &str) -> (u32, u32) {
    let mut it = line.split_whitespace();
    let hw1 = it.next().unwrap_or_default().parse::<u32>().expect("hw1");
    let hw2 = it.next().unwrap_or_default().parse::<u32>().expect("hw2");
    (hw1, hw2)
}

/// Replay one deck through its held seam, returning the Rust-side lines.
/// Err for stub decks (documented seam gap) and unknown names.
pub fn replay(name: &str, fixtures_dir: &std::path::Path) -> Result<Vec<String>, String> {
    let deck = DECKS.iter().find(|d| d.name == name).ok_or_else(|| format!("unknown deck {name}"))?;
    if let Some(msg) = deck.stub {
        return Err(format!("{name}: STUB — {msg}"));
    }
    let lines = trace::read_lines(&fixtures_dir.join(deck.input));
    let out = match name {
        "decode" => lines
            .iter()
            .map(|l| {
                let (hw1, hw2) = parse_pair(l);
                yashuttle_decode::decode_line(hw1, hw2)
            })
            .collect(),
        "ea" => split(trace::trace_ea(&baseline(fixtures_dir), &lines)),
        "ea16" => split(trace::trace_ea16(&baseline(fixtures_dir), &lines)),
        "expand" => split(trace::trace_expand(&baseline(fixtures_dir), &lines)),
        "expanddse" => split(trace::trace_expanddse(&baseline(fixtures_dir), &lines)),
        "shift" => split(trace::trace_shift(&baseline(fixtures_dir), &lines)),
        "ccarith" => split(trace::trace_ccarith(&baseline(fixtures_dir), &lines)),
        "cclogical" => split(trace::trace_cclogical(&baseline(fixtures_dir), &lines)),
        // cpucore seam, registered verbatim per DECK-PLAN: transcript in,
        // golden T-state-lines out (golden committed pre-filtered).
        "cpu-instr-exec" => yashuttle_cpucore::trace::run_fixture(&lines)
            .into_iter()
            .filter(|l| l.starts_with("T "))
            .collect(),
        // to_str seam (yashuttle-decode, sw-153): deck is the stock
        // toStr fixture pairs, golden the stock instr_to_str stdout.
        "tostr" => lines
            .iter()
            .map(|l| {
                let (hw1, hw2) = parse_pair(l);
                yashuttle_decode::to_str(hw1 as u16, hw2 as u16)
            })
            .collect(),
        other => return Err(format!("deck {other} has no replay arm")),
    };
    Ok(out)
}

fn baseline(fixtures_dir: &std::path::Path) -> trace::Baseline {
    trace::parse_baseline(&fixtures_dir.join("baseline.txt"))
}

fn split(s: String) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

/// Load a golden file as lines (trailing newline dropped, as everywhere
/// in this fleet's golden contract).
pub fn golden_lines(golden_dir: &std::path::Path, file: &str) -> Vec<String> {
    let raw = std::fs::read_to_string(golden_dir.join(file))
        .unwrap_or_else(|e| panic!("golden {file}: {e}"));
    raw.lines().map(str::to_string).collect()
}

/// Line-by-line golden comparison: length first, then per-index.
pub fn diff_lines(got: &[String], want: &[String]) -> Vec<LineDiff> {
    let mut diffs = Vec::new();
    if got.len() != want.len() {
        diffs.push(LineDiff {
            line: got.len().min(want.len()),
            got: format!("<len {}>", got.len()),
            want: format!("<len {}>", want.len()),
        });
    }
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        if g != w {
            diffs.push(LineDiff { line: i, got: g.clone(), want: w.clone() });
        }
    }
    diffs
}

/// Replay every deck, diff every golden, return the harness report.
pub fn run_all(fixtures_dir: &std::path::Path, golden_dir: &std::path::Path) -> String {
    let mut report = String::new();
    let mut passed = 0usize;
    let mut stubs = 0usize;
    for deck in DECKS {
        match replay(deck.name, fixtures_dir) {
            Err(msg) => {
                stubs += 1;
                report.push_str(&format!("{:<12} STUB  {msg}\n", deck.name));
            }
            Ok(got) => {
                let diffs = diff_lines(&got, &golden_lines(golden_dir, deck.golden));
                if diffs.is_empty() {
                    passed += 1;
                    report.push_str(&format!("{:<12} PASS  {} lines byte-identical\n", deck.name, got.len()));
                } else {
                    let first = &diffs[0];
                    report.push_str(&format!(
                        "{:<12} FAIL  {} diffs, first line {}: got `{}` want `{}`\n",
                        deck.name,
                        diffs.len(),
                        first.line,
                        first.got,
                        first.want
                    ));
                }
            }
        }
    }
    let total = DECKS.len();
    report.push_str(&format!(
        "decks: {passed}/{} replayed byte-identical, {stubs} stub, {} failed\n",
        total - stubs,
        (total - stubs) - passed
    ));
    report
}
