//! Increment-4 gate: gdbInterface REPL-tier differential. A scripted
//! stdin session (`tests/golden/repl/session.txt`) is fed line-by-line
//! to this crate's `yalvdc-cli` under `YALVDC_REPL=1`, lockstep on the
//! stock prompt sentinel `\n> ` (and the RUN confirmation sentinel),
//! and the captured stdout must match byte-for-byte the golden
//! `tests/golden/repl/session_stock.txt` captured from a stock build of
//! the pinned yaLVDC tree with
//! `gcc -O0 -ftrivial-auto-var-init=zero` (the same flags as the
//! engine oracle; WITHOUT the auto-var-init flag the stock binary's
//! uninitialized `saveLOC` makes hopSaver print a garbage-but-stable
//! `0000077600`-class value — that build is NOT the oracle).
//!
//! The lockstep pump matters: stock's main loop consumes pending stdin
//! chars via kbhit() between instructions, so a bulk pipe desyncs the
//! session. Feeding one line per prompt keeps the pipe empty while
//! instructions run, which is exactly the pacing this Rust port models
//! (eager stepping, no wall-clock catch-up).
//!
//! Wall-clock free-run pacing, panel-pause, and the socket telemetry
//! tier are documented skips (see yalvdc-rs NOTES.md, increment 5).

use std::io::{Read, Write};
use std::process::{Command, Stdio};

const SENTINELS: [&str; 2] = ["\n> ", "to cancel: "];

fn pump(bin: &str, session: &str, args: &[&str]) -> (Vec<u8>, i32) {
    let mut p = Command::new(bin)
        .args(args)
        .env("YALVDC_REPL", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut data: Vec<u8> = Vec::new();
    let lines: Vec<&str> = session.lines().collect();
    let mut tail = String::new();
    let mut out = p.stdout.take().unwrap();
    let mut sin = p.stdin.take().unwrap();
    for (i, line) in lines.iter().enumerate() {
        if sin.write_all(format!("{line}\n").as_bytes()).is_err() {
            break; // binary already exited
        }
        sin.flush().unwrap();
        if i + 1 == lines.len() && *line == "QUIT" {
            break;
        }
        // read until the buffer tail matches a sentinel or EOF
        let mut eof = false;
        loop {
            let mut b = [0u8; 1];
            match out.read(&mut b) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(_) => {
                    data.extend_from_slice(&b);
                    tail.push_str(&String::from_utf8_lossy(&b));
                    if tail.len() > 4096 {
                        let cut = tail.len() - 1024;
                        tail.drain(..cut);
                    }
                    if SENTINELS.iter().any(|s| tail.ends_with(s)) {
                        break;
                    }
                }
                Err(_) => {
                    eof = true;
                    break;
                }
            }
        }
        if eof {
            break;
        }
    }
    drop(sin);
    let mut rest = Vec::new();
    let _ = out.read_to_end(&mut rest);
    data.extend(rest);
    let rc = p.wait().unwrap().code().unwrap_or(-1);
    (data, rc)
}

#[test]
fn repl_session_matches_stock_golden() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let work = std::env::temp_dir().join("yalvdc_repl_diff");
    std::fs::create_dir_all(&work).unwrap();
    for f in ["PAST.tsv", "PAST.sym", "PAST.src"] {
        std::fs::copy(
            format!("{dir}/tests/golden/repl/{f}"),
            work.join(f),
        )
        .unwrap();
    }
    let session =
        std::fs::read_to_string(format!("{dir}/tests/golden/repl/session.txt")).unwrap();
    let golden = std::fs::read(format!("{dir}/tests/golden/repl/session_stock.txt")).unwrap();

    std::env::set_current_dir(&work).unwrap();
    let bin = env!("CARGO_BIN_EXE_yalvdc-cli");
    let (got, rc) = pump(
        bin,
        &session,
        &["--assembly=PAST", "--cold-start", "--ptc"],
    );

    assert_eq!(rc, 1, "REPL QUIT must exit 1 exactly like stock yaLVDC");
    if got != golden {
        // Dump both for offline diffing rather than a 200KB panic string.
        let bad = format!("{}/repl_got.out", work.display());
        std::fs::write(&bad, &got).unwrap();
        let n = got
            .iter()
            .zip(golden.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| got.len().min(golden.len()));
        panic!(
            "REPL session diverged at byte {n} (len {} vs golden {}); \
             got dumped to {bad} for `diff` against tests/golden/repl/session_stock.txt",
            got.len(),
            golden.len()
        );
    }
}
