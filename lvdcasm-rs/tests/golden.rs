// Golden harness: run the lvdcasm-rs binary exactly like the stock python
// oracle was run by oracle/gen_goldens.py and byte-compare rc/stdout/stderr
// and every side file in 1.tree/.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

fn cases() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden");
    let mut v: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("tests/golden missing")
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir() && p.join("1.args").exists())
        .collect();
    v.sort(); // never pin readdir order
    v
}

fn run_case(dir: &Path, rcs: &std::collections::HashMap<String, i32>) {
    let args_raw = std::fs::read_to_string(dir.join("1.args")).unwrap();
    let argv: Vec<String> = args_raw
        .trim_end_matches('\n')
        .split('\t')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    let stdin_name = std::fs::read_to_string(dir.join("1.stdin")).unwrap();
    let stdin_name = stdin_name.trim();
    // Expected rc from the suite-wide golden/rc.manifest (`<case>\t<rc>`
    // lines; replaces the per-case <case>/1.rc one-line files).
    let want_rc = *rcs.get(dir.file_name().unwrap().to_str().unwrap()).unwrap_or_else(|| {
        panic!("{} missing from golden/rc.manifest", dir.display())
    });
    let want_stdout = std::fs::read(dir.join("1.stdout")).unwrap();
    let want_stderr = std::fs::read(dir.join("1.stderr")).unwrap();

    let mut want_tree: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let tdir = dir.join("1.tree");
    if tdir.is_dir() {
        let mut names: Vec<String> = std::fs::read_dir(&tdir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for n in names {
            want_tree.insert(n.clone(), std::fs::read(tdir.join(&n)).unwrap());
        }
    }

    // fresh scratch cwd under SCRATCH_ROOT-friendly TMPDIR; PID-unique so
    // concurrent suites (workspace-wide runs) can't rewrite each other's dirs
    let scratch = std::env::temp_dir().join(format!("lvdcasm-gold-{}-{}", dir.file_name().unwrap().to_string_lossy(), std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    // stage any extra input files the case declared via argv presence of *.tsv
    for a in &argv {
        let p = Path::new(a);
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(&name);
        if fx.exists() {
            std::fs::copy(&fx, scratch.join(&name)).unwrap();
        }
    }

    let stdin_data: Vec<u8> = if stdin_name.is_empty() {
        Vec::new()
    } else {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(stdin_name),
        )
        .unwrap()
    };

    // Tool goldens declare their binary in 1.bin; assembler cases default.
    let bin_name = std::fs::read_to_string(dir.join("1.bin"))
        .unwrap_or_else(|_| "lvdcasm-rs\n".to_string())
        .trim()
        .to_string();
    let bin_path = std::env::var(format!("CARGO_BIN_EXE_{}", bin_name))
        .unwrap_or_else(|_| panic!("missing CARGO_BIN_EXE_{}", bin_name));
    let out = std::process::Command::new(&bin_path)
        .args(&argv)
        .current_dir(&scratch)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            c.stdin.take().unwrap().write_all(&stdin_data)?;
            c.wait_with_output()
        })
        .expect("binary run failed");

    let mut fail: Vec<String> = Vec::new();
    let got_rc = out.status.code().unwrap_or(-1);
    if got_rc != want_rc {
        fail.push(format!("rc: want {} got {}", want_rc, got_rc));
    }
    if out.stdout != want_stdout {
        fail.push(format!(
            "stdout: want {} bytes got {} bytes, first diff at {:?}",
            want_stdout.len(),
            out.stdout.len(),
            want_stdout.iter().zip(out.stdout.iter()).position(|(a, b)| a != b)
        ));
    }
    if out.stderr != want_stderr {
        fail.push(format!("stderr: want {} got {} bytes", want_stderr.len(), out.stderr.len()));
    }
    let mut got_names: Vec<String> = std::fs::read_dir(&scratch)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    got_names.sort();
    for n in &got_names {
        if argv.iter().any(|a| Path::new(a).file_name().map(|f| f == n.as_str()).unwrap_or(false)) {
            continue; // staged input file
        }
        let got = std::fs::read(scratch.join(n)).unwrap();
        match want_tree.get(n) {
            Some(w) => {
                if &got != w {
                    fail.push(format!("tree file {} differs ({} vs {} bytes)", n, got.len(), w.len()));
                }
            }
            None => fail.push(format!("tree: unexpected extra file {}", n)),
        }
    }
    for n in want_tree.keys() {
        if !got_names.contains(n) {
            fail.push(format!("tree: missing expected file {}", n));
        }
    }
    std::fs::remove_dir_all(&scratch).ok();
    if !fail.is_empty() {
        panic!("[{}] {}", dir.file_name().unwrap().to_string_lossy(), fail.join("\n"));
    }
}

#[test]
fn goldens() {
    let cs = cases();
    assert!(cs.len() >= 8, "expected >=8 golden cases, found {}", cs.len());
    let manifest_raw = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/rc.manifest"),
    )
    .expect("tests/golden/rc.manifest missing");
    let rcs: std::collections::HashMap<String, i32> = manifest_raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (k, v) = l.split_once('\t').expect("rc.manifest: <case>\\t<rc> line");
            (k.to_string(), v.trim().parse().expect("rc.manifest: integer rc"))
        })
        .collect();
    assert_eq!(
        rcs.len(),
        cs.len(),
        "rc.manifest covers {} cases but {} golden dirs exist",
        rcs.len(),
        cs.len()
    );
    for d in &cs {
        run_case(d, &rcs);
    }
}