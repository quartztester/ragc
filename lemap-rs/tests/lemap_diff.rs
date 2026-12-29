//! Byte-identical differential tests: lemap-rs vs stock gcc-built
//! yaLEMAP/binLEMAP goldens captured from the pinned virtualagc tree.
//! Goldens live in tests/golden/<case>/ (stdout, stderr, exit, lst,
//! binsource, bin, symtab_body, symtab_cwd).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fresh_dir(case: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn read_opt(p: &Path) -> Option<Vec<u8>> {
    fs::read(p).ok()
}

/// Expected exit codes, from the single golden/exits.manifest
/// (`<case>\t<exit>` lines; replaces the per-case golden/<case>/exit files).
fn expected_exit(case: &str) -> i32 {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join("exits.manifest");
    let raw = fs::read_to_string(&path).unwrap();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("{}: bad manifest line {:?}", path.display(), line));
        if k == case {
            return v
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("{}: bad exit for {}: {:?}", path.display(), case, v));
        }
    }
    panic!("{}: case {:?} missing from manifest", path.display(), case);
}

fn check(label: &str, got: &[u8], want: &[u8]) {
    if got != want {
        // first differing byte, with context
        let idx = got
            .iter()
            .zip(want.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| got.len().min(want.len()));
        let ctx = |b: &[u8]| {
            let v = b[idx.saturating_sub(40)..(idx + 40).min(b.len())].to_vec();
            String::from_utf8_lossy(&v).into_owned()
        };
        panic!(
            "{label}: MISMATCH at byte {idx} (got {} bytes, want {})\n  got  ...{}...\n  want ...{}...",
            got.len(),
            want.len(),
            ctx(got),
            ctx(want)
        );
    }
}

fn cmp_optional(dir: &Path, g: &Path, gold: &str, artifact: &str, label: &str) {
    let want = read_opt(&g.join(gold));
    let got = read_opt(&dir.join(artifact));
    match (want, got) {
        (None, None) => {}
        (Some(w), Some(gb)) => check(&format!("{label}:{gold}"), &gb, &w),
        (Some(_), None) => panic!("{label}:{gold}: expected artifact, none produced"),
        (None, Some(_)) => panic!("{label}:{gold}: unexpected artifact produced"),
    }
}

/// One yaLEMAP case. `args` excludes the binary; fixture `in.aea` (and
/// `binLEMAP.bin` compare target, if a golden fixture exists) are staged
/// into a fresh cwd.
fn asm_case(name: &str, args: &[&str]) {
    let g = golden(name);
    let dir = fresh_dir(name);
    let f = fixtures();
    if f.join(format!("{name}.aea")).exists() {
        fs::copy(f.join(format!("{name}.aea")), dir.join("in.aea")).unwrap();
    }
    if f.join("cmp_target.bin").exists() {
        fs::copy(f.join("cmp_target.bin"), dir.join("binLEMAP.bin")).unwrap();
    }
    let bin = env!("CARGO_BIN_EXE_lemap");
    let out = Command::new(bin)
        .args(args)
        .current_dir(&dir)
        .output()
        .unwrap();
    check(&format!("{name}:stdout"), &out.stdout, &fs::read(g.join("stdout")).unwrap());
    check(&format!("{name}:stderr"), &out.stderr, &fs::read(g.join("stderr")).unwrap());
    let want_exit = expected_exit(name);
    assert_eq!(
        out.status.code(),
        Some(want_exit),
        "{name}: exit code (stderr was: {})",
        String::from_utf8_lossy(&out.stderr)
    );
    for (gold, artifact) in [
        ("lst", "yaLEMAP.lst"),
        ("binsource", "yaLEMAP.binsource"),
        ("bin", "yaLEMAP.bin"),
    ] {
        cmp_optional(&dir, &g, gold, artifact, name);
    }
    let want_body = read_opt(&g.join("symtab_body"));
    let got_sym = read_opt(&dir.join("yaLEMAP.symtab"));
    match (want_body, got_sym) {
        (None, None) => {}
        (Some(wb), Some(gs)) => {
            assert!(gs.len() > 1024, "{name}: symtab too short");
            check(&format!("{name}:symtab_body"), &gs[1024..], &wb);
            let mut cwd_field: Vec<u8> = gs[..1024]
                .iter()
                .copied()
                .filter(|b| *b != 0)
                .collect();
            let want_cwd = fs::read(g.join("symtab_cwd")).unwrap();
            // cwd differs between capture machine and test tmpdir; assert ours
            // is the real test dir, and that the body (the machine-dependent
            // part) already matched byte-for-byte above.
            cwd_field.extend_from_slice(b"");
            let real = fs::canonicalize(&dir).unwrap();
            let real = real.to_string_lossy();
            // Windows canonicalize() prepends the \\?\ namespace prefix the
            // engine never stores; strip it so the comparison is the plain path.
            let real = real.trim_start_matches(r"\\?\");
            assert_eq!(
                String::from_utf8_lossy(&cwd_field),
                real,
                "{name}: symtab SourcePath field (golden recorded {})",
                String::from_utf8_lossy(&want_cwd)
            );
        }
        (Some(_), None) => panic!("{name}: symtab expected, none produced"),
        (None, Some(_)) => panic!("{name}: unexpected symtab produced"),
    }
}

/// One binLEMAP case: stdin fixture + args.
fn bin_case(name: &str, stdin_fixture: Option<&str>, args: &[&str]) {
    let g = golden(&format!("bin_{name}"));
    let dir = fresh_dir(&format!("bin_{name}"));
    let stdin_data = match stdin_fixture {
        Some(fx) => fs::read(fixtures().join(fx)).unwrap(),
        None => Vec::new(),
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_binlemap"))
        .args(args)
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child.stdin.as_mut().unwrap().write_all(&stdin_data).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    check(&format!("bin_{name}:stdout"), &out.stdout, &fs::read(g.join("stdout")).unwrap());
    check(&format!("bin_{name}:stderr"), &out.stderr, &fs::read(g.join("stderr")).unwrap());
    let want_exit = expected_exit(&format!("bin_{name}"));
    assert_eq!(out.status.code(), Some(want_exit), "bin_{name}: exit code");
    cmp_optional(&dir, &g, "bin", "binLEMAP.bin", &format!("bin_{name}"));
}

// ------------------------------------------------------------ yaLEMAP cases

#[test]
fn lemap_sample() {
    asm_case("sample", &["--compare=binLEMAP.bin", "in.aea"]);
}
#[test]
fn lemap_fp8() {
    asm_case("fp8", &["in.aea"]);
}
#[test]
fn lemap_fp8_unpound() {
    asm_case("fp8u", &["--unpound-page", "in.aea"]);
}
#[test]
fn lemap_fp6() {
    asm_case("fp6", &["in.aea"]);
}
#[test]
fn lemap_fp6_unpound() {
    asm_case("fp6u", &["--unpound-page", "in.aea"]);
}
#[test]
fn lemap_t_err() {
    asm_case("t_err", &["in.aea"]);
}
#[test]
fn lemap_t_err_unpound() {
    asm_case("t_erru", &["--unpound-page", "in.aea"]);
}
#[test]
fn lemap_t_html() {
    asm_case("t_html", &["in.aea"]);
}
#[test]
fn lemap_t_html_unpound() {
    asm_case("t_htmlu", &["--unpound-page", "in.aea"]);
}
#[test]
fn lemap_help() {
    asm_case("help", &["--help"]);
}
#[test]
fn lemap_nofile() {
    asm_case("nofile", &[]);
}
#[test]
fn lemap_missing() {
    asm_case("missing", &["nope.aea"]);
}
#[test]
fn lemap_bogus() {
    asm_case("bogus", &["--bogus", "in.aea"]);
}

// ------------------------------------------------------------ binLEMAP cases

#[test]
fn binlemap_sample() {
    bin_case("sample", Some("SampleCodeAGS.binsource"), &[]);
}
#[test]
fn binlemap_err() {
    bin_case("err", Some("bin_err.binsource"), &[]);
}
#[test]
fn binlemap_feat() {
    bin_case("feat", Some("bin_feat.binsource"), &[]);
}
#[test]
fn binlemap_usage() {
    bin_case("usage", None, &["arg1"]);
}
