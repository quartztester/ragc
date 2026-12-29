//! Byte goldens captured from the rebuilt stock yaHALMAT2 (oracle/).
//!
//! Two layers:
//!  * probe replay — main.c's statics (parse_start_time, unescape_c_string)
//!    and debug_color_by_name driven over corpus files through a probe
//!    compiled from the VERBATIM stock sources (oracle/build.sh).
//!  * CLI co-run — every scenario in oracle/scenarios.json replayed with
//!    this crate's binary under the identical argv[0] (`./yaHALMAT2`),
//!    byte-compared to tests/golden/cli_*.txt.

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::Command;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// ---------------------------------------------------------------- probe

fn probe_replay(name: &str, f: &dyn Fn(&str) -> String) {
    let corpus = fs::read_to_string(crate_dir().join("oracle/corpus").join(name)).unwrap();
    let golden_path = crate_dir()
        .join("tests/golden")
        .join(format!("probe_{}.out", name.replace(".txt", "")));
    let golden = fs::read_to_string(&golden_path).unwrap();
    let mut out = String::new();
    let mut lines: Vec<&str> = corpus.split('\n').collect();
    if corpus.ends_with('\n') {
        lines.pop(); // phantom tail after the final newline (fgets has none)
    }
    for line in &lines {
        out.push_str(&f(line));
        out.push('\n');
    }
    let n = lines.len();
    assert_eq!(out, golden, "probe replay mismatch for {name}");
    // exact input count, per the sweep convention
    let expect = match name {
        "start_time.txt" => 3510,
        "unescape.txt" => 109,
        "color.txt" => 33,
        _ => panic!("unknown corpus {name}"),
    };
    assert_eq!(n, expect, "corpus {name} input count drifted");
}

#[test]
fn probe_start_time() {
    probe_replay("start_time.txt", &|s| {
        match yashuttle_halmat_cli::start_time::parse_start_time(s, 0) {
            Some(t) => t.to_string(),
            None => "ERR".into(),
        }
    });
}

#[test]
fn probe_unescape() {
    probe_replay("unescape.txt", &|s| {
        yashuttle_halmat_cli::ces::unescape_c_string(s)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    });
}

#[test]
fn probe_color() {
    probe_replay("color.txt", &|s| {
        match yashuttle_halmat_cli::color::debug_color_by_name(s) {
            Some(c) => c.to_string(),
            None => "ERR".into(),
        }
    });
}

// ---------------------------------------------------------------- CLI

/// Minimal JSON reader for scenarios.json's exact shape:
/// [{"id":..,"setup":[[..]],"steps":[[..]]}, ...]
fn parse_scenarios(text: &str) -> Vec<Scenario> {
    let b: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    fn skip(b: &[char], i: &mut usize) {
        while *i < b.len() && b[*i].is_whitespace() {
            *i += 1;
        }
    }
    fn string(b: &[char], i: &mut usize) -> String {
        skip(b, i);
        assert_eq!(b[*i], '"');
        *i += 1;
        let mut s = String::new();
        loop {
            match b[*i] {
                '"' => {
                    *i += 1;
                    return s;
                }
                '\\' => {
                    *i += 1;
                    s.push(match b[*i] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                    *i += 1;
                }
                c => {
                    s.push(c);
                    *i += 1;
                }
            }
        }
    }
    fn array(b: &[char], i: &mut usize) -> Vec<String> {
        skip(b, i);
        assert_eq!(b[*i], '[');
        *i += 1;
        let mut v = Vec::new();
        skip(b, i);
        if b[*i] == ']' {
            *i += 1;
            return v;
        }
        loop {
            v.push(string(b, i));
            skip(b, i);
            match b[*i] {
                ',' => *i += 1,
                ']' => {
                    *i += 1;
                    return v;
                }
                c => panic!("bad array char {c}"),
            }
        }
    }
    let mut out = Vec::new();
    skip(&b, &mut i);
    assert_eq!(b[i], '[');
    i += 1;
    loop {
        skip(&b, &mut i);
        if b[i] == ',' {
            i += 1; // separator between scenario objects
            skip(&b, &mut i);
        }
        if b[i] == ']' {
            return out;
        }
        assert_eq!(b[i], '{');
        i += 1;
        let mut id = String::new();
        let mut setup = Vec::new();
        let mut steps = Vec::new();
        loop {
            let key = string(&b, &mut i);
            skip(&b, &mut i);
            assert_eq!(b[i], ':');
            i += 1;
            skip(&b, &mut i);
            match b[i] {
                '"' => {
                    let v = string(&b, &mut i);
                    if key == "id" {
                        id = v;
                    }
                }
                't' | 'f' => {
                    // bare literal (exec flag): parsed, no longer needed
                    while b[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                }
                '[' => {
                    // setup = array of arrays; steps = array of arrays
                    let mut outer = Vec::new();
                    i += 1;
                    skip(&b, &mut i);
                    if b[i] == ']' {
                        i += 1;
                    } else {
                        loop {
                            outer.push(array(&b, &mut i));
                            skip(&b, &mut i);
                            match b[i] {
                                ',' => i += 1,
                                ']' => {
                                    i += 1;
                                    break;
                                }
                                c => panic!("bad outer char {c}"),
                            }
                        }
                    }
                    if key == "setup" {
                        setup = outer;
                    } else {
                        steps = outer;
                    }
                }
                c => panic!("bad value char {c}"),
            }
            skip(&b, &mut i);
            match b[i] {
                ',' => i += 1,
                '}' => {
                    i += 1;
                    break;
                }
                c => panic!("bad object char {c}"),
            }
        }
        out.push(Scenario { id, setup, steps });
    }
}

struct Scenario {
    id: String,
    setup: Vec<Vec<String>>,
    steps: Vec<Vec<String>>,
}


fn render_step(k: usize, argv: &[String], out: &[u8], err: &[u8], rc: i32) -> String {
    let a = if argv.is_empty() {
        "(no args)".to_string()
    } else {
        argv.join(" ")
    };
    format!(
        "=== step {k} argv: {a}\n--- stdout ---\n{}--- stderr ---\n{}--- rc ---\n{rc}\n",
        String::from_utf8_lossy(out),
        String::from_utf8_lossy(err)
    )
}

/// Spawn the copied binary with the argv[0] the stock captures used.
#[cfg(unix)]
fn run_step(root: &Path, argv: &[String]) -> std::process::Output {
    Command::new(root.join("yaHALMAT2"))
        .arg0("./yaHALMAT2")
        .args(argv)
        .current_dir(root)
        .env("TZ", "UTC")
        .output()
        .unwrap()
}

/// Windows: std cannot set argv[0], and relative program paths resolve
/// against the parent cwd — run the absolute copy and erase the
/// path+`.exe` argv[0] delta at the call site.
#[cfg(not(unix))]
fn run_step(root: &Path, argv: &[String]) -> std::process::Output {
    Command::new(root.join("yaHALMAT2.exe"))
        .args(argv)
        .current_dir(root)
        .env("TZ", "UTC")
        .output()
        .unwrap()
}

#[test]
fn cli_corun_goldens() {
    let scenarios = parse_scenarios(
        &fs::read_to_string(crate_dir().join("oracle/scenarios.json")).unwrap(),
    );
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_yaHALMAT2"));
    let root_base = std::env::temp_dir().join(format!("h4cli-replay-{}", std::process::id()));
    fs::remove_dir_all(&root_base).ok();
    let mut done = 0;
    for sc in &scenarios {
        let root = root_base.join(&sc.id);
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        let exe = if cfg!(unix) { "yaHALMAT2" } else { "yaHALMAT2.exe" };
        fs::copy(&bin, root.join(exe)).unwrap();
        for op in &sc.setup {
            match op[0].as_str() {
                "mkdir" => fs::create_dir_all(root.join(&op[1])).unwrap(),
                "copy" => {
                    let dst = root.join(&op[2]);
                    fs::create_dir_all(dst.parent().unwrap()).unwrap();
                    fs::copy(crate_dir().join("tests/fixtures").join(&op[1]), &dst).unwrap();
                }
                "write" => fs::write(root.join(&op[1]), &op[2]).unwrap(),
                o => panic!("bad op {o}"),
            }
        }
        let mut golden = String::new();
        for (k, argv) in sc.steps.iter().enumerate() {
            let p = run_step(&root, argv);
            let mut step = render_step(k, argv, &p.stdout, &p.stderr, p.status.code().unwrap());
            if !cfg!(unix) {
                // Windows has no CommandExt::arg0: diagnostics carry the
                // absolute temp-copy path where stock printed `./yaHALMAT2`.
                step = step.replace(
                    &format!(
                        "{}{}yaHALMAT2.exe",
                        root.display(),
                        std::path::MAIN_SEPARATOR_STR
                    ),
                    "./yaHALMAT2",
                );
            }
            golden += &step;
        }
        let gp = crate_dir()
            .join("tests/golden")
            .join(format!("cli_{}.txt", sc.id));
        // Every scenario (including the two that reach the H3 executor) is
        // byte-compared against the stock capture — the exec tier landed.
        assert_eq!(golden, fs::read_to_string(&gp).unwrap(), "cli golden {id}", id = sc.id);
        done += 1;
    }
    assert_eq!(done, 61, "scenario count drifted");
    fs::remove_dir_all(&root_base).ok();
}
