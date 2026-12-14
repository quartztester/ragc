//! Byte-identical golden comparisons: xcom-rs tokenizer output vs the
//! stock-python `xtokenize()` oracle goldens (oracle/run_goldens.sh).
//! Every assert is a hard 0-diff requirement.
use std::process::Command;

fn bin() -> String {
    // cargo sets CARGO_BIN_EXE_<name> for integration tests of this crate.
    env!("CARGO_BIN_EXE_xcom_tokenize").to_string()
}

fn run(args: &[&str]) -> Vec<u8> {
    let out = Command::new(bin()).args(args).output().expect("run xcom_tokenize");
    assert!(out.status.success(), "xcom_tokenize {:?} exit {:?}", args, out.status);
    out.stdout
}

fn golden(name: &str) -> Vec<u8> {
    let p = format!("{}/tests/golden/{}", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("missing golden {}: {}", p, e))
}

#[test]
fn goldens_match_tokenizer() {
    let dir = format!("{}/tests/golden", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".golden"))
        .collect();
    names.sort();
    assert!(names.len() >= 40, "expected the full corpus, got {}", names.len());
    let stock = std::env::var("STOCK").unwrap_or_else(|_| {
        "/home/erik/workspace/agc-tools-virtualagc/XCOM-I".to_string()
    });
    let fx = format!("{}/tests/fixtures/edges.xpl", env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0usize;
    let mut skipped = 0usize;
    for name in &names {
        // Reverse of run_goldens.sh naming: fixture goldens reference the
        // repo fixture, stock goldens the pinned stock tree.
        let (mode, file) = if name.starts_with("edges.") || name.starts_with("mode-edges.") {
            let (m, f) = if name == "edges.xpl.golden" {
                (Vec::new(), fx.clone())
            } else if name == "edges.xpl-mode.golden" || name == "mode-edges.xpl-mode.golden" {
                (vec!["--xpl"], fx.clone())
            } else {
                (vec!["--declared=STRING,PARM_FIELD,DATE"], fx.clone())
            };
            (m, f)
        } else {
            let stem = name.trim_end_matches(".golden");
            let rel = if let Some(s) = stem.strip_suffix(".xpl-mode") {
                s.replace("__", "/") + ".xpl"
            } else if let Some(s) = stem.strip_suffix(".xpl") {
                s.replace("__", "/") + ".xpl"
            } else {
                unreachable!("{}", name)
            };
            let mode = if name.contains(".xpl-mode.") {
                vec!["--xpl"]
            } else {
                Vec::new()
            };
            (mode, format!("{}/{}", stock, rel))
        };
        if !std::path::Path::new(&file).exists() {
            // Same graceful skip as yayul-rs cli_differential: env-dependent
            // case, not a failure. Fixture-backed edges.* cases still run.
            println!("SKIP stock XCOM-I tree not present: {}", name);
            skipped += 1;
            continue;
        }
        let mut args: Vec<&str> = mode.iter().map(|s| s.as_ref()).collect();
        args.push(file.as_str());
        let got = run(&args);
        let want = golden(name);
        assert_eq!(
            got.len(),
            want.len(),
            "len mismatch {} (got {} want {})",
            name,
            got.len(),
            want.len()
        );
        if got != want {
            // Point at the first differing line for debuggability.
            let gl = String::from_utf8_lossy(&got);
            let wl = String::from_utf8_lossy(&want);
            for (i, (a, b)) in gl.lines().zip(wl.lines()).enumerate() {
                assert_eq!(a, b, "{} line {}", name, i + 1);
            }
            panic!("{}: line count differs", name);
        }
        checked += 1;
    }
    assert_eq!(checked + skipped, names.len());
    eprintln!("{} goldens byte-identical, {} skipped", checked, skipped);
}
