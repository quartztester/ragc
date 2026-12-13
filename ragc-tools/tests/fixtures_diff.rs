//! Gate A: byte-exact fixture matrix for the Tools ports other than oct2bin
//! (bdiffhead, listing2binsource, checkdec, split-interp). Expected bytes were
//! captured from the stock gcc-built binaries (b101-ort oracle). REPL tools
//! spin forever after EOF in C, so their fixtures compare a bounded prefix.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sha256_inc.rs"));

fn fix(tool: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/tools")
        .join(tool)
        .join(name)
}

fn workdir(tool: &str, name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("{tool}-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn bdiffhead_fixtures() {
    for (name, argv) in [
        ("plain", vec!["a.bin", "b.bin"]),
        ("noz", vec!["a.bin", "b.bin", "--no-zero"]),
        ("onlysuper", vec!["a.bin", "b.bin", "--only-super"]),
        ("usage", vec![]),
        ("nofile", vec!["nope.bin", "b.bin"]),
    ] {
        let fdir = fix("bdiffhead", name);
        let wd = workdir("bdiffhead", name);
        for e in fs::read_dir(&fdir).unwrap() {
            let p = e.unwrap().path();
            let fname = p.file_name().unwrap().to_string_lossy().to_string();
            if let Some(inp) = fname.strip_prefix("input_") {
                fs::copy(&p, wd.join(inp)).unwrap();
            }
        }
        let o = Command::new(env!("CARGO_BIN_EXE_bdiffhead"))
            .args(&argv)
            .current_dir(&wd)
            .output()
            .unwrap();
        assert_eq!(fs::read(fdir.join("stdout")).unwrap(), o.stdout, "{name} stdout");
        assert_eq!(fs::read(fdir.join("stderr")).unwrap(), o.stderr, "{name} stderr");
        let rc_want = fs::read_to_string(fdir.join("rc")).unwrap().trim().parse::<i32>().unwrap();
        assert_eq!(rc_want, o.status.code().unwrap(), "{name} rc");
        let _ = fs::remove_dir_all(&wd);
    }
}

#[test]
fn listing2binsource_fixtures() {
    for (name, argv) in [
        ("ok_bank2", vec!["in.in", "out.binsource"]),
        ("ok_bank2_v", vec!["-v", "in.in", "out.binsource"]),
        ("ok_banked_form", vec!["in.in", "out.binsource"]),
        ("ok_banked_form_v", vec!["-v", "in.in", "out.binsource"]),
        ("ok_parity", vec!["in.in", "out.binsource"]),
        ("ok_parity_v", vec!["-v", "in.in", "out.binsource"]),
        ("bad_dup", vec!["in.in", "out.binsource"]),
        ("bad_dup_v", vec!["-v", "in.in", "out.binsource"]),
        ("ok_gap", vec!["in.in", "out.binsource"]),
        ("ok_gap_v", vec!["-v", "in.in", "out.binsource"]),
    ] {
        let fdir = fix("listing2binsource", name);
        let wd = workdir("listing2binsource", name);
        for e in fs::read_dir(&fdir).unwrap() {
            let p = e.unwrap().path();
            let fname = p.file_name().unwrap().to_string_lossy().to_string();
            if let Some(inp) = fname.strip_prefix("input_") {
                fs::copy(&p, wd.join(inp)).unwrap();
            }
        }
        let o = Command::new(env!("CARGO_BIN_EXE_listing2binsource"))
            .args(&argv)
            .current_dir(&wd)
            .output()
            .unwrap();
        assert_eq!(fs::read(fdir.join("stdout")).unwrap(), o.stdout, "{name} stdout");
        assert_eq!(fs::read(fdir.join("stderr")).unwrap(), o.stderr, "{name} stderr");
        let rc_want = fs::read_to_string(fdir.join("rc")).unwrap().trim().parse::<i32>().unwrap();
        assert_eq!(rc_want, o.status.code().unwrap(), "{name} rc");
        if fdir.join("expected_dump_sha256").exists() {
            let want = fs::read_to_string(fdir.join("expected_dump_sha256")).unwrap();
            let want = want.trim();
            let produced = wd.join("out.binsource");
            let got = sha256_hex(&fs::read(&produced).unwrap());
            assert_eq!(want, got.as_str(), "{name} dump");
        }
        let _ = fs::remove_dir_all(&wd);
    }
}

#[test]
fn repl_prefix_fixtures() {
    // checkdec/split-interp: bounded-prefix fixtures (C spins after EOF).
    let cases: [(&str, &str, &[&str]); 3] = [
        ("checkdec", "corpus", &[]),
        ("split-interp", "corpus", &[]),
        ("split-interp", "rev", &["--reverse"]),
    ];
    for (tool, name, argv) in cases {
        let fdir = fix(tool, name);
        let want = fs::read(fdir.join("stdout")).unwrap();
        let exe = if tool == "checkdec" {
            env!("CARGO_BIN_EXE_checkdec").to_string()
        } else {
            // hyphenated bin name: cargo sets no underscored env var; the
            // artifact lives next to the other bins.
            Path::new(env!("CARGO_BIN_EXE_oct2bin"))
                .parent()
                .unwrap()
                .join("split-interp")
                .to_string_lossy()
                .into_owned()
        };
        let mut child = Command::new(exe)
            .args(argv)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&fs::read(fdir.join("stdin")).unwrap()).unwrap();
        let mut got = vec![0u8; want.len()];
        child.stdout.take().unwrap().read_exact(&mut got).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(want, got, "{tool}/{name} prefix");
    }
}
