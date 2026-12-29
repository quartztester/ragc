//! `control-pulse-sim` differential gates (batch 119, ragc#48 rows 7-8).
//!
//! Gate A (always in CI): run the Rust binary on fixture inputs captured
//! from the stock `ControlPulseSim/ControlPulseSim` binary (pinned
//! read-only tree `/home/erik/workspace/agc-tools-virtualagc`, built
//! out-of-tree with plain `gcc -o ControlPulseSim ControlPulseSim.c`) and
//! require byte-identical stdout plus exit code. The six shipped opcode
//! pulse tables (BZF/CA/CS/DCA/DCS/DXCH .txt) run both as direct stdin
//! and through the `FILE` command; the tempdir is seeded with the table
//! copies so relative `FILE` paths resolve identically.
//!
//! Gate B (local; skipped without a stock build): rerun the whole corpus
//! against the live stock binary and byte-diff. Point `STOCK_CPS_BIN` at
//! the stock executable (or leave it set to the scratch oracle build).
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_control-pulse-sim");

fn fx() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cps")
}

fn seed_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ragc-cps-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    // file_quirks depends on a case-sensitive filesystem (`FILE BZF.TXT`
    // must fail to open when only `BZF.txt` exists). NTFS defaults to
    // case-insensitive; the per-directory Win32 flag matches Linux here.
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("fsutil.exe")
            .args(["file", "setCaseSensitiveInfo", &p.to_string_lossy(), "enable"])
            .stdout(std::process::Stdio::null())
            .status();
    }
    for t in ["BZF", "CA", "CS", "DCA", "DCS", "DXCH"] {
        fs::copy(fx().join("tables").join(format!("{t}.txt")), p.join(format!("{t}.txt")))
            .unwrap();
    }
    p
}

fn run(bin: &str, cwd: &Path, input: &[u8]) -> (Vec<u8>, i32) {
    let mut child = Command::new(bin)
        .current_dir(cwd)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.stdout, out.status.code().unwrap_or(-1))
}

const CASES: &[&str] = &[
    "blank_quit",
    "cond_gate",
    "cond_reuse",
    "crlf",
    "endaround",
    "eof",
    "file_chain",
    "file_nested",
    "file_quirks",
    "help",
    "long_line",
    "mem_errs",
    "new_quirks",
    "quirks",
    "rsc_ws",
    "sign_paths",
    "tsgn_tpgz",
    "wg_bank",
];

/// stdin source for each case: the .in file, plus each opcode table fed
/// directly (exercises the real pulse sequences end to end).
fn corpus() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = CASES
        .iter()
        .map(|n| {
            (
                n.to_string(),
                fs::read(fx().join(format!("{n}.in"))).unwrap(),
            )
        })
        .collect();
    for t in ["BZF", "CA", "CS", "DCA", "DCS", "DXCH"] {
        v.push((
            format!("table_{t}"),
            fs::read(fx().join("tables").join(format!("{t}.txt"))).unwrap(),
        ));
    }
    v
}

#[test]
fn gate_a_golden_fixtures() {
    for (name, input) in corpus() {
        let stdout_file = match fx().join(format!("{name}.stdout")).exists().then_some(()) {
            Some(_) => fx().join(format!("{name}.stdout")),
            None => {
                // tables double as their own golden under table_* names
                assert!(name.starts_with("table_"), "{name}: no golden");
                continue;
            }
        };
        let want_out = fs::read(&stdout_file).unwrap();
        let want_ec: i32 = String::from_utf8(fs::read(fx().join(format!("{name}.ec"))).unwrap())
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let dir = seed_dir(&name);
        let (got_out, got_ec) = run(BIN, &dir, &input);
        assert_eq!(got_out, want_out, "{name}: stdout differs");
        assert_eq!(got_ec, want_ec, "{name}: exit code differs");
        let _ = fs::remove_dir_all(&dir);
    }
    // Opcode tables captured by the oracle: goldens stored under table_*.
    for t in ["BZF", "CA", "CS", "DCA", "DCS", "DXCH"] {
        let name = format!("table_{t}");
        let want_out = fs::read(fx().join(format!("{name}.stdout"))).unwrap();
        let want_ec: i32 = String::from_utf8(fs::read(fx().join(format!("{name}.ec"))).unwrap())
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let dir = seed_dir(&name);
        let (got_out, got_ec) = run(BIN, &dir, &fs::read(fx().join("tables").join(format!("{t}.txt"))).unwrap());
        assert_eq!(got_out, want_out, "{name}: stdout differs");
        assert_eq!(got_ec, want_ec, "{name}: exit code differs");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn gate_b_live_stock_oracle() {
    let stock = match std::env::var("STOCK_CPS_BIN") {
        Ok(s) if Path::new(&s).exists() => s,
        _ => {
            eprintln!("SKIP: stock ControlPulseSim not built (set STOCK_CPS_BIN)");
            return;
        }
    };
    for (name, input) in corpus() {
        let d1 = seed_dir("s");
        let d2 = seed_dir("r");
        let (so, sec) = run(&stock, &d1, &input);
        let (ro, rec) = run(BIN, &d2, &input);
        assert_eq!(so, ro, "{name}: stock vs rust stdout differs");
        assert_eq!(sec, rec, "{name}: exit code differs");
        let _ = fs::remove_dir_all(&d1);
        let _ = fs::remove_dir_all(&d2);
    }
}
