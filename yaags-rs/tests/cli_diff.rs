//! Increment-2 gate: CLI surface parity with stock `mainAGS.c`.
//! Goldens under `tests/golden/cli/` were captured from a stock yaAGS
//! build of the pinned tree (exact gcc line in docs/yaags-rs-plan.md,
//! -DNVER='"sw132-cli"') by running each case and recording stdout +
//! exit code. The banner's first line embeds build stamps (NVER/
//! __DATE__/__TIME__ vs CARGO_PKG_VERSION/date) on both sides and is
//! normalized to a placeholder before comparison; everything after it
//! must be byte-identical, including the exact stock message
//! "Core-rope image file must size a multiple of 4." and the
//! directory-as-core ftell(-1) path.
//!
//! Only deterministic exit-1 paths are differential: on success stock
//! free-runs forever against wall-clock (untestable; see the CLI
//! header for the documented no-pacing deviation).

use std::process::Command;

fn normalize(banner: &str) -> String {
    // Replace the version/build-stamp line only.
    let mut lines = banner.lines();
    let first = lines.next().unwrap_or("");
    assert!(
        first.starts_with("LM Abort Guidance System simulation, ver. "),
        "banner drift: {first:?}"
    );
    std::iter::once("<BANNER>")
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n")
        + if banner.ends_with('\n') { "\n" } else { "" }
}

#[test]
fn cli_matrix_matches_stock() {
    let cases: &[(&str, &[&str])] = &[
        ("noargs", &[]),
        ("help", &["--help"]),
        ("slashq", &["/?"]),
        ("unknown", &["--frobnicate"]),
        ("core_missing_file", &["--core=/nonexistent.bin"]),
        ("core_badsize", &["--core=@BAD3@"]),
        ("core_toobig", &["--core=@BIG@"]),
        ("unknown_after_core", &["--core=@FINE@", "--help"]),
        ("empty_core", &["--core="]),
        ("core_dir", &["--core=/tmp"]),
        ("debug_flag_with_missing_core", &["--debug", "--core=/nonexistent.bin"]),
    ];
    // Recreate the tiny error fixtures (same bytes the goldens saw).
    let dir = std::env::temp_dir().join("yaags_cli_diff");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bad3.bin"), [0u8; 3]).unwrap();
    std::fs::write(dir.join("big.bin"), vec![0u8; 4 * 0o10001]).unwrap();
    std::fs::write(dir.join("fine.bin"), [0u8; 8]).unwrap();

    for (name, args) in cases {
        let args: Vec<String> = args
            .iter()
            .map(|a| {
                a.replace("@BAD3@", &dir.join("bad3.bin").display().to_string())
                    .replace("@BIG@", &dir.join("big.bin").display().to_string())
                    .replace("@FINE@", &dir.join("fine.bin").display().to_string())
            })
            .collect();
        let out = Command::new(env!("CARGO_BIN_EXE_yaags-cli"))
            .args(&args)
            .output()
            .expect("spawn yaags-cli");
        let g = std::fs::read_to_string(format!(
            "{}/tests/golden/cli/{name}.out",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let g_exit: u8 = std::fs::read_to_string(format!(
            "{}/tests/golden/cli/{name}.exit",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
        assert_eq!(
            normalize(&String::from_utf8_lossy(&out.stdout)),
            normalize(&g),
            "cli case {name:?} args {args:?} stdout"
        );
        assert_eq!(
            out.status.code().unwrap() as u8, g_exit,
            "cli case {name:?} exit code"
        );
        assert!(
            out.stderr.is_empty(),
            "cli case {name:?} stderr not empty"
        );
    }
}
