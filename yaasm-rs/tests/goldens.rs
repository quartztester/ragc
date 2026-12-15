//! Byte-goldens: the Rust assembler must reproduce, deck for deck, what
//! the stock-C oracle emitted (oracle/gen_goldens.py). Committed goldens
//! make `cargo test` gcc-free. The single nondeterministic line — the
//! ctime() timestamp in the listing header — is normalized to
//! `processed <CTIME>` in both golden and produced bytes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn decks() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/decks")
}

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::var("SCRATCH_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let p = root.join(format!(
        "yaasm-golden-{}-{}-{}",
        std::process::id(),
        tag,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

/// Replace the ctime payload on the "Source file ... processed <ts>" line.
fn norm_ctime(b: &[u8]) -> Vec<u8> {
    let mut out = b.to_vec();
    let pat = b" processed ";
    if let Some(i) = out
        .windows(pat.len())
        .position(|w| w == pat)
        .map(|p| p + pat.len())
    {
        if let Some(rel) = out[i..].iter().position(|&c| c == b'\n') {
            let end = i + rel;
            out.splice(i..end, b"<CTIME>".iter().copied());
        }
    }
    out
}

fn stage(s: &Path) {
    for f in fs::read_dir(decks()).unwrap() {
        let f = f.unwrap().path();
        fs::copy(&f, s.join(f.file_name().unwrap())).unwrap();
    }
}

fn run_rust(s: &Path, args: &[&str]) -> (Vec<u8>, Vec<u8>, i32, Option<Vec<u8>>) {
    let probe = env!("CARGO_BIN_EXE_yaasm");
    let o = Command::new(probe).current_dir(s).args(args).output().unwrap();
    let binfile = s.join("yaASM.bin");
    let bin = binfile.exists().then(|| fs::read(&binfile).unwrap());
    (norm_ctime(&o.stdout), o.stderr, o.status.code().unwrap(), bin)
}

#[test]
fn golden_decks() {
    let mut n = 0;
    for deck in fs::read_dir(decks()).unwrap() {
        let deck = deck.unwrap().path();
        let name = deck.file_name().unwrap().to_str().unwrap().to_string();
        if !name.ends_with(".obc") || name == "edge-incsub.obc" {
            continue; // sub-file is exercised via edge-include.obc
        }
        n += 1;
        let s = scratch(&name);
        stage(&s);
        let (lst, err, rc, bin) = run_rust(&s, &[&format!("--input={name}")]);
        let want_lst = fs::read(golden(&format!("{name}.lst")))
            .expect("golden missing — run oracle/gen_goldens.py");
        assert_eq!(want_lst, lst, "{name}: listing differs");
        let want_err = fs::read(golden(&format!("{name}.err"))).unwrap();
        assert_eq!(want_err, err, "{name}: stderr differs");
        let want_rc: i32 = fs::read_to_string(golden(&format!("{name}.rc")))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(want_rc, rc, "{name}: exit code differs");
        let want_bin = golden(&format!("{name}.bin"));
        if want_bin.exists() {
            assert_eq!(fs::read(&want_bin).unwrap(), bin.clone().unwrap_or_default(),
                "{name}: yaASM.bin tape differs");
        } else {
            assert!(bin.is_none(), "{name}: bin written but golden has none");
        }
        fs::remove_dir_all(&s).ok();
    }
    assert_eq!(n, 14, "deck golden count changed");
}

const INVOCATIONS: &[(&str, &[&str])] = &[
    ("help", &["--help"]),
    ("hwm", &["--hwm", "--input=Test.obc"]),
    ("bogus", &["--bogus"]),
    ("code-mrange", &["--code=9-0-0-0", "--input=Test.obc"]),
    ("code-srange", &["--code=0-20-3-0", "--input=Test.obc"]),
    ("missing-input", &["--input=nope.obc"]),
    ("no-args", &[]),
    ("code-start", &["--code=0-17-2-000", "--input=Test2.obc"]),
    ("hwm-code2", &["--hwm", "--code=0-00-2-000", "--input=edge-syn.obc"]),
];

#[test]
fn golden_invocations() {
    for (name, argv) in INVOCATIONS {
        let s = scratch(&format!("inv-{name}"));
        stage(&s);
        let (lst, err, rc, _) = run_rust(&s, argv);
        let mut txt = format!("rc={rc}\n--stderr--\n").into_bytes();
        txt.extend_from_slice(&err);
        txt.extend_from_slice(b"--stdout--\n");
        txt.extend_from_slice(&lst);
        let want = fs::read(golden(&format!("inv-{name}.txt"))).unwrap();
        assert_eq!(want, txt, "invocation {name} differs");
        fs::remove_dir_all(&s).ok();
    }
}
