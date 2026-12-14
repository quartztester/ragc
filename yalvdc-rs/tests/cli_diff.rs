//! Increment-2 gate: CLI + loader fatal-abort parity with stock
//! `yaLVDC` (main.c + parseCommandLineArguments.c + readAssemblies.c).
//! Goldens under `tests/golden/cli/` were captured from a stock build of
//! the pinned tree (`/home/erik/workspace/agc-tools-virtualagc/yaLVDC`,
//! plain `gcc -O0` build, run from a scratch copy) by executing each
//! case in a clean cwd and recording stdout + stderr + exit code.
//!
//! Every case here is a deterministic exit-1 path: parse errors or
//! readAssemblies aborts. Success loads fall into the wall-clock REPL
//! loop (documented-skip, increment 3), so `good_cold` is only
//! differential up to the missing-`.sym` abort that stock treats as
//! fatal. No golden embeds a path: stock prints only base filenames.

use std::process::Command;

fn fixtures() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("yalvdc_cli_diff");
    std::fs::create_dir_all(&dir).unwrap();
    let hdr = "SECTOR\t0\t00\n";
    let rowf = |c: &str| {
        let mut f = format!("000\t{c}\t ");
        while f.matches('\t').count() < 16 {
            f.push_str("\t           \t ");
        }
        f + "\n"
    };
    let w = |n: &str, s: String| {
        std::fs::write(dir.join(n), s).unwrap();
    };
    w("good.tsv", hdr.to_string() + &rowf("      00000"));
    w("corrupt.tsv", hdr.to_string() + &rowf("GARBAGE!"));
    w("badlen.tsv", hdr.to_string() + &rowf("  12345"));
    w(
        "badtype.tsv",
        hdr.to_string()
            + "000\t      00001\tZ\t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \n",
    );
    w("patA.tsv", hdr.to_string() + &rowf("  12@34"));
    w("patB.tsv", hdr.to_string() + &rowf("77777777X"));
    w(
        "conflict.tsv",
        hdr.to_string()
            + "000\t      00001\tI\t      00002\tD\t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \n",
    );
    w(
        "octconf.tsv",
        hdr.to_string()
            + "000\t      00001\tI\t      00001\tI\t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \n",
    );
    w(
        "badsec.tsv",
        ("SECTOR\t0\t100\n000\t      00001\t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \n").to_string(),
    );
    dir
}

#[test]
fn cli_matrix_matches_stock() {
    let dir = fixtures();
    let cases: &[(&str, &[&str])] = &[
        ("help", &["--help"]),
        ("unknown", &["--frobnicate"]),
        ("asm_missing", &["--assembly=ghost", "--cold-start"]),
        ("asm_corrupt", &["--assembly=corrupt", "--cold-start"]),
        ("asm_badlen", &["--assembly=badlen", "--cold-start"]),
        ("asm_badtype", &["--assembly=badtype", "--cold-start"]),
        ("asm_patA", &["--assembly=patA", "--cold-start"]),
        ("asm_patB", &["--assembly=patB", "--cold-start"]),
        ("asm_conflict", &["--assembly=conflict", "--cold-start"]),
        ("asm_octconf", &["--assembly=octconf", "--cold-start"]),
        ("asm_badsec", &["--assembly=badsec", "--cold-start"]),
        (
            "too_many_asm",
            &[
                "--assembly=a",
                "--assembly=b",
                "--assembly=c",
                "--cold-start",
            ],
        ),
        ("good_cold", &["--assembly=good", "--cold-start"]),
    ];
    for (name, args) in cases {
        let out = Command::new(env!("CARGO_BIN_EXE_yalvdc-cli"))
            .args(args.iter().copied())
            .current_dir(&dir)
            .output()
            .expect("spawn yalvdc-cli");
        let read = |suf: &str| {
            std::fs::read_to_string(format!(
                "{}/tests/golden/cli/{name}.{suf}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            read("out"),
            "cli case {name:?} stdout"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            read("err"),
            "cli case {name:?} stderr"
        );
        let g_exit: i32 = read("exit").trim().parse().unwrap();
        assert_eq!(out.status.code(), Some(g_exit), "cli case {name:?} exit");
    }
}
