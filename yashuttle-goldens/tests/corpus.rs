//! Co-run corpus harness (ragc #48 row 13, batch sw-150).
//!
//! Builds the STOCK yaGPC2 headlessly via oracle/build.sh from the
//! read-only checkout ($YAGPC2_SRC, default
//! ~/workspace/virtualagc/yaShuttle/yaGPC2), runs every `ready` deck in
//! manifest.tsv with the pinned co-run recipe, and asserts byte-0 against
//! the committed goldens/ files (and against the live stock fixtures, to
//! catch stock-side drift of the oracle itself). `blocked` decks are not
//! run: they need a not-yet-ported tier (named in the manifest) and the
//! test asserts the manifest totals sum to the stock golden count (59).
//!
//! Pinned recipe (recon-sw149, verified 0-diff on gcc 13 / Ubuntu):
//!   yaGPC2 --interactive --no-trace --no-verbose [--symbols <deck>-lnk101.json]
//!          --line-width 240 --max-steps <N, default 200000>
//!          --time-scale 1000000 --pacing burst <deck>.fcm
//! Per-deck overrides live in manifest.tsv (dartboard needs 500000 steps,
//! ioreadfixes needs a stdin fixture file, datetimefn pins the halUCP
//! clock with the stock binary's own --date-time-epoch flag).
//!
//! shortcut: decks are bounded by --max-steps/--pacing burst (whole sweep
//! ~30 s); no per-run timeout wrapper. Add one if a deck ever hangs.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TOTAL_GOLDENS: usize = 59;
const EXPECTED_BLOCKED: usize = 6;

fn stock_fixtures() -> Option<PathBuf> {
    let stock = std::env::var("YAGPC2_SRC").unwrap_or_else(|_| {
        // HOME is a unix-ism; Windows only sets USERPROFILE. Without any
        // home the stock checkout simply isn't found (Option::None path).
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .expect("HOME or USERPROFILE");
        format!("{home}/workspace/virtualagc/yaShuttle/yaGPC2")
    });
    let dir = PathBuf::from(stock).join("test/fixtures");
    dir.is_dir().then_some(dir)
}

fn stock_binary() -> PathBuf {
    if let Ok(bin) = std::env::var("YAGPC2_BIN") {
        let p = PathBuf::from(bin);
        assert!(p.is_file(), "YAGPC2_BIN={} is not a file", p.display());
        return p;
    }
    // One fresh stock build per test-binary run (TMPDIR is unique per
    // integration test binary; this suite has one test).
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("oracle");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("oracle/build.sh");
    if !out.join("stage/yaGPC2/yaGPC2").is_file() {
        let o = Command::new("sh")
            .arg(&script)
            .arg(&out)
            .output()
            .expect("run oracle/build.sh");
        assert!(
            o.status.success(),
            "stock build failed:\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let bin = out.join("stage/yaGPC2/yaGPC2");
    assert!(bin.is_file(), "stock binary missing at {}", bin.display());
    bin
}

struct Row {
    golden: String,
    deck: String,
    stream: String,
    status: String,
    missing_tier: String,
    stdin: String,
    max_steps: String,
    clock_pin: String,
}

fn read_manifest() -> Vec<Row> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("manifest.tsv");
    let text = fs::read_to_string(&path).expect("manifest.tsv committed?");
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 8, "manifest row has 8 columns: {l}");
            Row {
                golden: f[0].into(),
                deck: f[1].into(),
                stream: f[2].into(),
                status: f[3].into(),
                missing_tier: f[4].into(),
                stdin: f[5].into(),
                max_steps: f[6].into(),
                clock_pin: f[7].into(),
            }
        })
        .collect()
}

#[test]
fn corpus_byte_goldens() {
    let manifest = read_manifest();

    // Ledger invariants — in-repo, run everywhere (CI included).
    assert_eq!(manifest.len(), TOTAL_GOLDENS, "manifest rows vs stock golden count");
    let blocked: Vec<&Row> = manifest.iter().filter(|r| r.status == "blocked").collect();
    let ready: Vec<&Row> = manifest.iter().filter(|r| r.status == "ready").collect();
    assert_eq!(blocked.len() + ready.len(), TOTAL_GOLDENS);
    assert_eq!(blocked.len(), EXPECTED_BLOCKED, "blocked set changed — update NOTES");

    // Committed-golden self-consistency — in-repo, run everywhere: goldens/
    // is 1:1 with manifest.tsv, no committed golden is empty, every blocked
    // row names its missing tier.
    let goldens_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens");
    let on_disk: BTreeMap<String, ()> = fs::read_dir(&goldens_dir)
        .expect("goldens/ committed?")
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .map(|n| (n, ()))
        .collect();
    let named: BTreeMap<String, ()> = manifest.iter().map(|r| (r.golden.clone(), ())).collect();
    assert_eq!(on_disk, named, "goldens/ files vs manifest.tsv rows");
    for row in &manifest {
        let cb = fs::read(goldens_dir.join(&row.golden)).expect("committed golden readable");
        assert!(!cb.is_empty(), "committed golden {} is empty", row.golden);
        if row.status == "blocked" {
            assert_ne!(row.missing_tier, "-", "blocked row {} must name its missing tier", row.golden);
        }
    }

    // Everything below re-derives from the stock tree: local/fleet check
    // only (export YAGPC2_SRC; see NOTES.md). Committed goldens above are
    // the CI-asserted artifact.
    let fixtures = match stock_fixtures() {
        Some(d) => d,
        None => {
            println!("SKIP corpus_byte_goldens: stock yaGPC2 tree not present (local-fleet check; committed goldens remain asserted elsewhere)");
            return;
        }
    };
    let stock_goldens: BTreeMap<String, ()> = fs::read_dir(&fixtures)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with("_golden.txt"))
        .map(|n| (n, ()))
        .collect();
    let mut failures: Vec<String> = Vec::new();
    for row in &manifest {
        // committed golden exists and equals the live stock fixture golden
        let cb = fs::read(goldens_dir.join(&row.golden)).expect("committed golden readable");
        let sb = fs::read(fixtures.join(&row.golden))
            .unwrap_or_else(|e| panic!("stock {}: {e}", row.golden));
        if cb != sb {
            failures.push(format!("{}: vendored golden drifted from stock fixture", row.golden));
        }
        assert!(stock_goldens.contains_key(&row.golden), "manifest names a golden stock no longer has: {}", row.golden);
        if row.status == "blocked" {
            continue;
        }
        // ready: co-run the deck against stock with the pinned recipe
        let deck = fixtures.join(&row.deck);
        assert!(deck.is_file(), "deck {} missing in stock fixtures", row.deck);
        let mut cmd = Command::new(stock_binary());
        cmd.args(["--interactive", "--no-trace", "--no-verbose"]);
        let sym = fixtures.join(format!("{}-lnk101.json", row.deck.trim_end_matches(".fcm")));
        if row.deck.ends_with(".fcm") && sym.is_file() {
            cmd.arg("--symbols").arg(&sym);
        }
        cmd.args(["--line-width", "240", "--max-steps"])
            .arg(if row.max_steps == "-" { "200000" } else { &row.max_steps })
            .args(["--time-scale", "1000000", "--pacing", "burst"]);
        if row.clock_pin != "-" {
            // clock pin: stock's own halUCP clock injection (same epoch as
            // stock test_scheduler.sh's datetimefn arm) — freezes the
            // CLOCKTIME/DATE anchor so output is byte-stable across runs.
            cmd.args(["--date-time-epoch", &row.clock_pin]);
        }
        cmd.arg(&deck);
        if row.stdin != "-" {
            // real file redirection, not a pipe: stock stdin handling on the
            // io-read decks differs between the two
            let f = fs::File::open(fixtures.join(&row.stdin)).expect("stdin fixture");
            cmd.stdin(Stdio::from(f));
            let out = cmd.output().expect("run stock yaGPC2");
            check_stream(row, &out, &cb, &mut failures);
        } else {
            cmd.stdin(Stdio::null());
            let out = cmd.output().expect("run stock yaGPC2");
            check_stream(row, &out, &cb, &mut failures);
        }
    }
    assert!(failures.is_empty(), "corpus failures:\n{}", failures.join("\n"));
}

fn check_stream(row: &Row, out: &std::process::Output, golden: &[u8], failures: &mut Vec<String>) {
    let stream: &[u8] = if row.stream == "stderr" { &out.stderr } else { &out.stdout };
    if stream != golden {
        let off = stream.iter().zip(golden).position(|(a, b)| a != b).unwrap_or(stream.len().min(golden.len()));
        failures.push(format!(
            "{}: {} differs from golden at byte {off} ({} vs {} bytes, exit {:?})",
            row.golden, row.stream, stream.len(), golden.len(), out.status.code()
        ));
    }
}
