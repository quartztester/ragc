//! Byte-goldens: the Rust codec must reproduce, file for file, what the
//! stock-C oracle probe emitted (see oracle/gen_goldens.sh). Committed gold
//! -ens make `cargo test` gcc-free.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use yashuttle_age::machine::Machine;
use yashuttle_age::regs::{diff_regs, set_entry_point, snapshot_regs};
use yashuttle_age::{dump_state, load_state, scenario};

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

/// Unique scratch per case + pid (poison sweeps run sequentially but must
/// never collide with a parallel tree; mkdtemp-style).
fn scratch(tag: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "yage-golden-{}-{}-{}",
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

fn assert_bytes(golden_name: &str, produced: &Path) {
    let want = fs::read(golden(golden_name)).expect("golden missing — run oracle/gen_goldens.sh");
    let got = fs::read(produced).expect("probe produced no file");
    assert_eq!(want, got, "{golden_name} differs");
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/fixtures")
        .join(name)
}

#[test]
fn golden_dump_fresh() {
    let s = scratch("fresh");
    let out = s.join("fresh.json");
    assert!(dump_state(&Machine::default(), out.to_str().unwrap()));
    assert_bytes("fresh.json", &out);
    assert_bytes("fresh.json.protect.bin", &s.join("fresh.json.protect.bin"));
}

#[test]
fn golden_dump_rich() {
    let s = scratch("rich");
    let out = s.join("rich.json");
    assert!(dump_state(&scenario::rich(), out.to_str().unwrap()));
    assert_bytes("rich.json", &out);
    assert_bytes("rich.json.protect.bin", &s.join("rich.json.protect.bin"));
}

#[test]
fn golden_load_roundtrip() {
    let s = scratch("roundtrip");
    // stage like gen_goldens: state.json beside rich.json.protect.bin
    fs::copy(golden("rich.json"), s.join("state.json")).unwrap();
    fs::copy(
        golden("rich.json.protect.bin"),
        s.join("rich.json.protect.bin"),
    )
    .unwrap();
    let mut m = Machine::default();
    let state = s.join("state.json");
    assert!(load_state(&mut m, state.to_str().unwrap(), false));
    let out = s.join("roundtrip.json");
    assert!(dump_state(&m, out.to_str().unwrap()));
    assert_bytes("roundtrip.json", &out);
    assert_bytes("roundtrip.json.protect.bin", &s.join("roundtrip.json.protect.bin"));
}

#[test]
fn golden_load_legacy() {
    let s = scratch("legacy");
    let mut m = Machine::default();
    let state = fixture("legacy_state.json");
    assert!(load_state(&mut m, state.to_str().unwrap(), false));
    let out = s.join("legacy.json");
    assert!(dump_state(&m, out.to_str().unwrap()));
    assert_bytes("legacy.json", &out);
    assert_bytes("legacy.json.protect.bin", &s.join("legacy.json.protect.bin"));
}

#[test]
fn golden_diff_snap() {
    let mut m = Machine::default();
    m.reg_files[1][0] = 0x0000_0042;
    m.reg_files[1][3] = 0xCAFED00D;
    m.reg_files[2][3] = 0x3F80_0000;
    m.psw2 = 0x0008_0000;
    let a = snapshot_regs(&m);
    set_entry_point(&mut m, 0x12345);
    m.reg_files[1][1] = 0x0000_0001;
    m.psw1 = 0x9AAA_B111;
    m.reg_files[2][3] = 0x4000_0000;
    let b = snapshot_regs(&m);
    let mut text = String::new();
    let ch = diff_regs(&a, &b);
    text.push_str(&format!("{}\n", ch.len()));
    for c in &ch {
        text.push_str(&format!("{} {:08x} {:08x}\n", c.name, c.old_val, c.new_val));
    }
    let want = fs::read_to_string(golden("diff.txt")).unwrap();
    assert_eq!(want, text);
}

#[test]
fn golden_error_paths() {
    // Run the bin so the exit(1) arm is real; cwd = scratch so stderr is
    // relative-path stable, exactly like gen_goldens.sh.
    let s = scratch("errors");
    fs::copy(fixture("broken.txt"), s.join("broken.txt")).unwrap();
    fs::copy(fixture("protect_ref.json"), s.join("protect_ref.json")).unwrap();
    let probe = env!("CARGO_BIN_EXE_probe");
    let mut text = String::new();
    for (case, state, out) in [
        ("badjson", "broken.txt", "out-bad.json"),
        ("missing-state-file", "nonexistent.json", "out-missing.json"),
        ("protect-missing", "protect_ref.json", "out-protect.json"),
    ] {
        text.push_str(&format!("== {case}\n"));
        let o = Command::new(probe)
            .current_dir(&s)
            .args(["load-apply", state, "unused.fcm", out])
            .output()
            .unwrap();
        text.push_str(&String::from_utf8_lossy(&o.stderr));
        text.push_str(&format!("rc={}\n", o.status.code().unwrap()));
    }
    let want = fs::read_to_string(golden("errors.txt")).unwrap();
    assert_eq!(want, text);
    // a failed load left the machine untouched (gen asserts this on the C
    // side; assert it on the Rust side against the same reference, modulo
    // the per-dump protect-FILENAME line)
    let strip = |b: Vec<u8>| {
        String::from_utf8_lossy(&b)
            .lines()
            .filter(|l| !l.contains("\"protect\":"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let fresh = fs::read(golden("fresh.json")).unwrap();
    assert_eq!(strip(fresh.clone()), strip(fs::read(s.join("out-bad.json")).unwrap()));
    assert_eq!(strip(fresh), strip(fs::read(s.join("out-missing.json")).unwrap()));
    assert_eq!(
        fs::read(golden("fresh.json.protect.bin")).unwrap(),
        fs::read(s.join("out-bad.json.protect.bin")).unwrap()
    );
    assert!(!s.join("out-protect.json").exists());
}
