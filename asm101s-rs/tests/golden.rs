//! Byte-identical goldens: asm101s-rs binaries vs the stock python3
//! oracle (ibmHex.py CLI, ibmHex function probe, asciiToEbcdic.py CLI).
//! Every assert is a hard 0-diff requirement on stdout bytes and rc; a2e
//! additionally diffs the whole resulting cwd tree byte-for-byte.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(bin: &str, args: &[String], cwd: Option<&Path>) -> (Vec<u8>, i32) {
    let exe = match bin {
        "ibmhex" => env!("CARGO_BIN_EXE_ibmhex"),
        "ibmprobe" => env!("CARGO_BIN_EXE_ibmprobe"),
        "a2e" => env!("CARGO_BIN_EXE_a2e"),
        _ => unreachable!(),
    };
    let mut cmd = Command::new(exe);
    cmd.args(args);
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let out = cmd.output().expect("run binary");
    (out.stdout, out.status.code().unwrap_or(-1))
}

fn read(p: &Path) -> Vec<u8> {
    fs::read(p).unwrap_or_else(|e| panic!("read {}: {}", p.display(), e))
}

fn cases(dir: &Path) -> Vec<usize> {
    let mut ids: Vec<usize> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("golden dir {}: {}", dir.display(), e))
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_suffix(".args").map(|s| s.parse::<usize>().ok()).flatten()
        })
        .collect();
    ids.sort();
    ids
}

fn argv_of(golden_dir: &Path, id: usize) -> Vec<String> {
    let raw = String::from_utf8_lossy(&read(&golden_dir.join(format!("{}.args", id)))).to_string();
    if raw.is_empty() {
        Vec::new()
    } else {
        raw.split('\t').map(|s| s.to_string()).collect()
    }
}

/// Exit codes for a suite, from its single `<id>\t<rc>` rc.manifest file
/// (replaces the old per-case `<id>.rc` one-line files, same codes).
fn rc_manifest(dir: &Path) -> std::collections::HashMap<usize, i32> {
    let path = dir.join("rc.manifest");
    let bytes = read(&path);
    let raw = String::from_utf8_lossy(&bytes);
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (k, v) = l
                .split_once('\t')
                .unwrap_or_else(|| panic!("{}: bad manifest line {:?}", path.display(), l));
            let id: usize = k.trim().parse().unwrap_or_else(|_| panic!("{}: bad id {:?}", path.display(), k));
            let rc: i32 = v.trim().parse().unwrap_or_else(|_| panic!("{}: bad rc {:?}", path.display(), v));
            (id, rc)
        })
        .collect()
}

fn check_dir(bin: &str, sub: &str) -> usize {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(sub);
    let manifest = rc_manifest(&dir);
    let ids = cases(&dir);
    assert_eq!(
        manifest.len(),
        ids.len(),
        "{}: rc.manifest covers {} cases but {} .args exist",
        sub,
        manifest.len(),
        ids.len()
    );
    let mut n = 0;
    for id in ids {
        let args = argv_of(&dir, id);
        let (got, rc) = run(bin, &args, None);
        let want = read(&dir.join(format!("{}.stdout", id)));
        let want_rc = *manifest
            .get(&id)
            .unwrap_or_else(|| panic!("{} case {} missing from rc.manifest", sub, id));
        assert_eq!(rc, want_rc, "{} case {} rc (args {:?})", sub, id, args);
        if got != want {
            let g = String::from_utf8_lossy(&got);
            let w = String::from_utf8_lossy(&want);
            for (i, (a, b)) in g.lines().zip(w.lines()).enumerate() {
                if a != b {
                    panic!("{} case {} (args {:?}) line {}:\n got: {}\nwant: {}", sub, id, args, i + 1, a, b);
                }
            }
            panic!("{} case {} (args {:?}) line count {} vs {}", sub, id, args, g.lines().count(), w.lines().count());
        }
        n += 1;
    }
    n
}

#[test]
fn ibmhex_cli_goldens() {
    let n = check_dir("ibmhex", "ibmhex");
    assert!(n >= 90, "expected 90+ ibmhex cases, got {}", n);
    eprintln!("ibmhex: {} cases byte-identical", n);
}

#[test]
fn fn_surface_goldens() {
    let n = check_dir("ibmprobe", "fn");
    assert!(n >= 15, "expected 15+ fn cases, got {}", n);
    eprintln!("fn: {} cases byte-identical", n);
}

fn snapshot_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<PathBuf> = Vec::new();
    fn walk(d: &Path, acc: &mut Vec<PathBuf>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, acc);
            } else {
                acc.push(p);
            }
        }
    }
    walk(dir, &mut files);
    let mut out: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|p| {
            // Windows separators would otherwise leave `in\\x` where the
            // goldens store `in__x` (posix rel paths flattened with `__`).
            let rel = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace(['/', '\\'], "__");
            (rel, fs::read(p).unwrap())
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a2e_goldens() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/a2e");
    let inputs_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/a2e_in");
    let inputs: Vec<String> = fs::read_dir(&inputs_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    // Per-PID scratch dir: a fixed name let two concurrent `cargo test`
    // invocations delete each other's tree (issue #60).
    let scratch = std::env::temp_dir().join(format!("asm101s-rs-a2e-test-{}", std::process::id()));
    let manifest = rc_manifest(&dir);
    let a2e_ids = cases(&dir);
    assert_eq!(
        manifest.len(),
        a2e_ids.len(),
        "a2e: rc.manifest covers {} cases but {} .args exist",
        manifest.len(),
        a2e_ids.len()
    );
    let mut n = 0;
    for id in a2e_ids {
        let args = argv_of(&dir, id);
        let run_root = scratch.join(id.to_string());
        let _ = fs::remove_dir_all(&run_root);
        fs::create_dir_all(run_root.join("in")).unwrap();
        let run_dir = run_root.join("in");
        for name in &inputs {
            fs::copy(inputs_dir.join(name), run_dir.join(name)).unwrap();
        }
        let (got, rc) = run("a2e", &args, Some(&run_dir));
        let want = read(&dir.join(format!("{}.stdout", id)));
        let want_rc = *manifest
            .get(&id)
            .unwrap_or_else(|| panic!("a2e case {} missing from rc.manifest", id));
        assert_eq!(rc, want_rc, "a2e case {} rc (args {:?})", id, args);
        assert_eq!(got, want, "a2e case {} stdout (args {:?})", id, args);
        // Golden tree holds flat names ('/' -> '__'); rebuild nested for
        // the comparison snapshot.  `in__<fixture>` entries are pristine
        // copies of the staged inputs: tests/fixtures/a2e_in/ IS their
        // golden (the per-tree in__ copies that used to sit here were
        // byte-identical duplicates), so every case expects the full
        // fixture set under in__/ without a committed copy per case.
        // Generated outputs that happen to live under in__/ (the
        // `--file=` crash paths' `in__<name>.ebcdic`) are NOT fixture
        // names and stay committed in the tree.  Trees that held nothing
        // but input echoes no longer need a directory at all.
        let gtree = dir.join(format!("{}.tree", id));
        let input_names: std::collections::HashSet<&str> =
            inputs.iter().map(|s| s.as_str()).collect();
        let mut want_files: Vec<(String, Vec<u8>)> = inputs
            .iter()
            .map(|name| {
                (
                    format!("in__{}", name),
                    fs::read(inputs_dir.join(name))
                        .unwrap_or_else(|er| panic!("read fixture {}: {}", name, er)),
                )
            })
            .collect();
        if gtree.is_dir() {
            for e in fs::read_dir(&gtree).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                assert!(
                    !matches!(name.strip_prefix("in__"), Some(src) if input_names.contains(src)),
                    "a2e case {}: stale in__ duplicate {} re-added to golden tree",
                    id,
                    name
                );
                want_files.push((name, fs::read(e.path()).unwrap()));
            }
        }
        want_files.sort();
        let got_files = snapshot_tree(&run_root);
        assert_eq!(
            got_files.len(),
            want_files.len(),
            "a2e case {} file count: got {:?} want {:?}",
            id,
            got_files.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            want_files.iter().map(|(n, _)| n).collect::<Vec<_>>()
        );
        for ((gn, gb), (wn, wb)) in got_files.iter().zip(want_files.iter()) {
            assert_eq!(gn, wn, "a2e case {} file name", id);
            assert_eq!(gb, wb, "a2e case {} file {} bytes", id, gn);
        }
        n += 1;
    }
    assert!(n >= 15, "expected 15+ a2e cases, got {}", n);
    eprintln!("a2e: {} cases byte-identical (stdout+rc+tree)", n);
}
