//! CLI parity differential: yayul-rs binary vs the stock yaYUL oracle.
//!
//! Compares exit code, stdout, stderr and the produced `.bin` for a matrix
//! of invocations (flag parsing, banner, usage, diagnostics, summary,
//! bugger words, checksum variants).
//!
//! Documented out-of-scope regions are filtered from BOTH sides' stdout
//! before comparison (see yayul-rs/NOTES.md ".lst decision"):
//!   - per-source-line listing echo `%06d,%06d: ...` (Pass.c listing)
//!   - `Removing the duplicated lines...` (SortLines)
//!   - `Symbol-table file written.` (+ the unported `.symtab` file itself)
//!   - the stdout symbol-table dump between `Symbol Table` and
//!     `Unresolved symbols:`
//!   - blank lines (their count differs only via the stripped regions)
//!
//! Skips when the stock oracle binary is absent (CI without the pinned
//! VirtualAGC tree).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn oracle() -> Option<PathBuf> {
    let root = std::env::var("VIRTUALAGC")
        .unwrap_or_else(|_| "/home/erik/workspace/agc-tools-virtualagc".to_string());
    let p = Path::new(&root).join("yaYUL").join("yaYUL");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// One case: run `bin` with `args` inside a fresh temp dir seeded with the
/// fixture (if any), return (exit code, filtered stdout, stderr, bin bytes).
fn run_case(bin: &Path, args: &[&str], fix: Option<&str>) -> (i32, String, String, Option<Vec<u8>>) {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "yayul_cli_{}_{}_{}",
        std::process::id(),
        bin.file_name().unwrap().to_string_lossy(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let input_name;
    if let Some(f) = fix {
        let dst = dir.join(f);
        fs::copy(fixture(f), &dst).unwrap();
        input_name = Some(f.to_string());
    } else {
        input_name = None;
    }
    let out = Command::new(bin)
        .args(args)
        .current_dir(&dir)
        .output()
        .expect("failed to run binary");
    let rc = out.status.code().unwrap_or(-1);
    let stdout = filter_stdout(&String::from_utf8_lossy(&out.stdout));
    let stderr = String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let binbytes = input_name
        .as_ref()
        .map(|f| fs::read(dir.join(format!("{}.bin", f))).ok())
        .flatten();
    // Clean up everything we created (stock also leaves a .symtab).
    let _ = fs::remove_dir_all(&dir);
    (rc, stdout, stderr, binbytes)
}

fn is_listing(l: &str) -> bool {
    let b = l.as_bytes();
    b.len() > 13
        && b[..6].iter().all(|c| c.is_ascii_digit())
        && b[6] == b','
        && b[7..13].iter().all(|c| c.is_ascii_digit())
        && &l[13..15] == ": "
}

fn filter_stdout(s: &str) -> String {
    let mut out = Vec::new();
    let mut in_symtab = false;
    for l in s.lines() {
        if l.trim().is_empty() {
            continue;
        }
        if in_symtab {
            if l.starts_with("Unresolved symbols:") {
                in_symtab = false;
            } else {
                continue;
            }
        }
        if l.starts_with("Symbol Table") {
            in_symtab = true;
            continue;
        }
        if is_listing(l) || l.starts_with("Removing the duplicated lines") {
            continue;
        }
        if l == "Symbol-table file written." {
            continue;
        }
        out.push(l);
    }
    out.join("\n")
}

fn check(name: &str, args: &[&str], fix: Option<&str>, expect_bin: Option<bool>) {
    let oracle = match oracle() {
        Some(p) => p,
        None => {
            println!("SKIP {}: stock yaYUL oracle not present", name);
            return;
        }
    };
    let ours = PathBuf::from(env!("CARGO_BIN_EXE_yayul-rs"));
    let (rc_a, out_a, err_a, bin_a) = run_case(&oracle, args, fix);
    let (rc_b, out_b, err_b, bin_b) = run_case(&ours, args, fix);
    assert_eq!(rc_a, rc_b, "{name}: exit code differs (stock {rc_a}, ours {rc_b})\nstdout diff:\nSTOCK<<<\n{out_a}\n>>>\nOURS<<<\n{out_b}>>>");
    assert_eq!(out_a, out_b, "{name}: stdout differs\nSTOCK<<<\n{out_a}\n>>>\nOURS<<<\n{out_b}>>>");
    assert_eq!(err_a, err_b, "{name}: stderr differs\nSTOCK<<<\n{err_a}\n>>>\nOURS<<<\n{err_b}>>>");
    match expect_bin {
        Some(true) => {
            assert!(bin_a.is_some() && bin_b.is_some(), "{name}: expected .bin from both");
            assert_eq!(bin_a.unwrap(), bin_b.unwrap(), "{name}: .bin bytes differ");
        }
        Some(false) => {
            assert!(bin_a.is_none() && bin_b.is_none(), "{name}: expected no .bin (stock {:?}, ours {:?})", bin_a.is_some(), bin_b.is_some());
        }
        None => assert_eq!(bin_a.is_some(), bin_b.is_some(), "{name}: .bin presence differs"),
    }
}

#[test]
fn cli_usage_matrix() {
    check("help", &["--help"], None, Some(false));
    check("help_slash", &["/?"], None, Some(false));
    check("noargs", &[], None, None);
    check("unknown_switch", &["--frobnicate"], None, Some(false));
    // Stock quirk: --flip is documented in the help text but never parsed.
    check("flip_quirk", &["--flip=7"], None, Some(false));
    // Stock quirk: any argument starting with '/' is a switch.
    check("slash_path", &["/nothere/x.agc"], None, Some(false));
    check("missing_file", &["nothere.agc"], None, Some(false));
    check("two_inputs", &["cli_ok.agc", "cli_ok.agc"], Some("cli_ok.agc"), Some(false));
    // Help after a valid input: stock creates then removes Input.bin.
    check("input_then_help", &["cli_ok.agc", "--help"], Some("cli_ok.agc"), Some(false));
    // --max-passes=n changes the usage banner's default-passes number.
    check("maxpasses_usage", &["--max-passes=3", "--help"], None, None);
    // --format / --to-yul: rc-0 stubs; stock's reformatted-source / .yul
    // card output is out of scope (NOTES.md), so only exit code is checked.
    for (name, a) in [
        ("format_stub", "--format"),
        ("to_yul_stub", "--to-yul=5,SEC"),
    ] {
        let oracle = match oracle() {
            Some(p) => p,
            None => {
                println!("SKIP {}: stock yaYUL oracle not present", name);
                continue;
            }
        };
        let ours = PathBuf::from(env!("CARGO_BIN_EXE_yayul-rs"));
        let (rc_a, ..) = run_case(&oracle, &[a, "cli_ok.agc"], Some("cli_ok.agc"));
        let (rc_b, ..) = run_case(&ours, &[a, "cli_ok.agc"], Some("cli_ok.agc"));
        assert_eq!(rc_a, rc_b, "stub exit code differs for {a}");
    }
    // Malformed --to-yul is a full parity case (usage path only).
    check("to_yul_bad", &["--to-yul=x,SEC", "cli_ok.agc"], Some("cli_ok.agc"), Some(false));
}

#[test]
fn cli_assemble_matrix() {
    check("clean", &["cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("undef", &["cli_undef.agc"], Some("cli_undef.agc"), Some(false));
    check("badop", &["cli_badop.agc"], Some("cli_badop.agc"), Some(false));
    check("undef_force", &["--force", "cli_undef.agc"], Some("cli_undef.agc"), Some(true));
    check("no_checksums", &["--no-checksums", "cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("pos_checksums", &["--pos-checksums", "cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("blk2", &["--blk2", "cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("parity", &["--parity", "cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("hardware", &["--hardware", "cli_ok.agc"], Some("cli_ok.agc"), Some(true));
    check("syntax", &["--syntax", "cli_ok.agc"], Some("cli_ok.agc"), None);
}

/// Checksum-flag wiring must actually alter the image: run the real L116
/// rope (fixed banks populated, unlike the tiny erasable fixtures) with
/// --parity / --hardware / --no-checksums against the stock oracle.
#[test]
fn rope_checksum_matrix() {
    let root = match oracle() {
        Some(p) => p.parent().unwrap().parent().unwrap().to_path_buf(),
        None => {
            println!("SKIP rope_checksum_matrix: no VirtualAGC tree");
            return;
        }
    };
    let srcdirs = ["Luminary116", "Comanche055", "Luminary099"];
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = |srcdir: &Path, bin: &Path, extra: &[&str]| -> (i32, String, Option<Vec<u8>>) {
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("yayul_cli_rope_{}_{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for e in fs::read_dir(srcdir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().map(|x| x == "agc").unwrap_or(false) {
                fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
            }
        }
        let out = Command::new(bin)
            .args(extra)
            .arg("MAIN.agc")
            .current_dir(&dir)
            .output()
            .expect("run failed");
        let rc = out.status.code().unwrap_or(-1);
        let stdout = filter_stdout(&String::from_utf8_lossy(&out.stdout));
        let binb = fs::read(dir.join("MAIN.agc.bin")).ok();
        let _ = fs::remove_dir_all(&dir);
        (rc, stdout, binb)
    };
    let o = oracle().unwrap();
    let ours = PathBuf::from(env!("CARGO_BIN_EXE_yayul-rs"));
    for sub in srcdirs {
        let srcdir = root.join(sub);
        if !srcdir.join("MAIN.agc").exists() {
            println!("SKIP rope_checksum_matrix: no {sub}/MAIN.agc");
            continue;
        }
        let mut imgs = Vec::new();
        for flag in ["", "--parity", "--hardware", "--no-checksums"] {
            let args: Vec<&str> = if flag.is_empty() { vec![] } else { vec![flag] };
            let (ra, oa, ba) = run(&srcdir, &o, &args);
            let (rb, ob, bb) = run(&srcdir, &ours, &args);
            let label = if flag.is_empty() { "default".to_string() } else { flag.to_string() };
            assert_eq!(ra, rb, "{sub} {label}: exit differs");
            assert_eq!(oa, ob, "{sub} {label}: filtered stdout differs\nSTOCK<<<\n{oa}\n>>>\nOURS<<<\n{ob}>>>");
            assert!(ba.is_some() && bb.is_some(), "{sub} {label}: .bin missing");
            let (ba, bb) = (ba.unwrap(), bb.unwrap());
            assert_eq!(ba, bb, "{sub} {label}: .bin bytes differ");
            if !flag.is_empty() {
                imgs.push(bb);
            }
        }
        // Wiring sanity: the three variants must differ from each other.
        assert_ne!(imgs[0], imgs[1], "{sub}: --parity vs --hardware images must differ");
        assert_ne!(imgs[0], imgs[2], "{sub}: --parity vs --no-checksums images must differ");
        assert_ne!(imgs[1], imgs[2], "{sub}: --hardware vs --no-checksums images must differ");
    }
}
