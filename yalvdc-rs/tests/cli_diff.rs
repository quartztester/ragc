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
    // CRLF inputs exercise the stock trim()'s trailing-\r strip: the corrupt
    // line ends right after the 8th value's tab, so the fatal message echoes
    // buffer0 — an unstripped \r would change the compared stdout bytes.
    let crlf_line = "000\t      00000\t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t \t           \t\n";
    w("crlf_corrupt.tsv", (hdr.to_string() + crlf_line).replace('\n', "\r\n"));
    // CRLF .tsv + CRLF .sym load cleanly and reach check_sym, aborting only
    // at the missing .src: exercises the .sym parse tier (previously always
    // aborted at the missing-.sym check) plus CR-trim on both readers.
    w("crlf_sym.tsv", (hdr.to_string() + &rowf("      00000")).replace('\n', "\r\n"));
    w("crlf_sym.sym", "KZERO\t0\t00\t0\t000\t100\nFOO\t1\t2\t1\t377\n".replace('\n', "\r\n"));
    // Offset field containing digit 7: stock %o accepts it (700=448 decimal)
    // and checkAddress aborts "Location out of range: 0700"; an %o class
    // narrowed below '7' would zero-width-fail into the corrupt-line path.
    w("off700.tsv", "SECTOR\t0\t00\n".to_string() + &rowf("      00000").replacen("000\t", "700\t", 1));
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
        ("asm_crlf_corrupt", &["--assembly=crlf_corrupt", "--cold-start"]),
        ("asm_crlf_sym", &["--assembly=crlf_sym", "--cold-start"]),
        ("asm_off700", &["--assembly=off700", "--cold-start"]),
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

/// --ptc wiring gate. Stock's `--ptc` selects PTC-vs-LVDC decode semantics
/// for the whole emulation loop; the loop tier is the documented skip, so
/// the CLI exposes the engine boot through the YALVDC_CORUN=<steps> seam
/// (see yalvdc-cli.rs). Goldens `cli_corun_{lvdc,ptc}.out` were produced by
/// oracle/lvdc_probe.c (stock runOneInstruction.c, PTC arg on/off) over the
/// micro_lvdc fixture with the load-prefix + `reached-emulation-loop`
/// marker spliced in; the two runs of the SAME fixture must differ
/// (they diverge from step 2: op 001 decodes as LVDC MPY vs PTC ACC-load).
#[test]
fn cli_ptc_wiring_differs_per_mode() {
    let dir = fixtures();
    std::fs::write(
        dir.join("micro.tsv"),
        include_str!("../fixtures/micro_lvdc.tsv"),
    )
    .unwrap();
    std::fs::write(dir.join("micro.sym"), "").unwrap();
    std::fs::write(dir.join("micro.src"), "").unwrap();
    for (name, ptc) in [("cli_corun_lvdc", false), ("cli_corun_ptc", true)] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_yalvdc-cli"));
        cmd.env("YALVDC_CORUN", "32")
            .args(["--assembly=micro", "--cold-start"])
            .current_dir(&dir);
        if ptc {
            cmd.arg("--ptc");
        }
        let out = cmd.output().expect("spawn yalvdc-cli");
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
        assert_eq!(String::from_utf8_lossy(&out.stderr), read("err"), "cli case {name:?} stderr");
        let g_exit: i32 = read("exit").trim().parse().unwrap();
        assert_eq!(out.status.code(), Some(g_exit), "cli case {name:?} exit");
    }
    // the two goldens must not have converged (else --ptc proves nothing):
    assert_ne!(
        std::fs::read_to_string(format!(
            "{}/tests/golden/cli/cli_corun_lvdc.out",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
        std::fs::read_to_string(format!(
            "{}/tests/golden/cli/cli_corun_ptc.out",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    );
}
