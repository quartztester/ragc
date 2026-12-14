//! Co-run tests: universe-rs vs stock-C u_probe goldens (byte-exact stdout
//! after the 3-line banner). Goldens live in tests/golden/, regenerated
//! from the oracle via oracle/run.sh.

use std::path::{Path, PathBuf};
use universe_rs::{parse_args, run};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn co_run(name: &str, argv: &[&str]) {
    let args = parse_args(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .expect("args parse");
    let mut out = String::new();
    let rc = run(&args, &fixtures(), &mut out);
    assert_eq!(rc, 0, "{name}: nonzero exit");
    let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.out"));
    let want = std::fs::read_to_string(&golden).expect("golden exists (oracle/run.sh)");
    if out != want {
        // First divergence with line numbers, then panic.
        let mut shown = 0;
        for (i, (a, b)) in out.lines().zip(want.lines()).enumerate() {
            if a != b {
                eprintln!("line {}:\n rust: {a}\n  got: {b}", i + 1);
                shown += 1;
                if shown == 3 {
                    break;
                }
            }
        }
        panic!(
            "{name}: rust {} lines vs golden {} lines",
            out.lines().count(),
            want.lines().count()
        );
    }
}

#[test]
fn co_run_ephread() {
    co_run("ephread", &["--ephem-read"]);
}

#[test]
fn co_run_int_rk4() {
    co_run("int_rk4", &["--ephem-int"]);
}

#[test]
fn co_run_int_rk2() {
    co_run("int_rk2", &["--ephem-int", "--runge-kutta=2"]);
}

#[test]
fn co_run_int_ts7200() {
    co_run("int_ts7200", &["--ephem-int", "--timestep=7200"]);
}

#[test]
fn co_run_int_p3() {
    co_run("int_p3", &["--ephem-int", "--planets=3"]);
}

#[test]
fn co_run_int_p11() {
    // planets=11 exercises the Europa continuation-line break and the
    // Ganymede/Io/Europa-Callisto-Titan slots.
    co_run("int_p11", &["--ephem-int", "--planets=11"]);
}

#[test]
fn mission_flag_is_dead_in_test_paths() {
    // Stock forces Apollo8 whenever --ephem-read/--ephem-int is present.
    let args =
        parse_args(&["--mission=Test".into(), "--ephem-read".into()]).expect("ok");
    assert_eq!(args.mission, "Apollo8");
}

#[test]
fn co_run_int_ts1800() {
    // timestep < EPH_STEP: two RK steps per printed hour.
    co_run("int_ts1800", &["--ephem-int", "--timestep=1800"]);
}

#[test]
fn co_run_int_p15() {
    // planets=15: all bodies, both Europa and Tethys continuation breaks.
    co_run("int_p15", &["--ephem-int", "--planets=15"]);
}
