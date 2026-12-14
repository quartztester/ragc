//! Co-run goldens: the Rust engine must reproduce the stock C++ oracle's
//! per-cycle trace byte-for-byte (oracle/probe.cpp + oracle/build.sh).
use pultorak_rs::runner::{run_trace, Event, Images, Kind};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

struct Files {
    cpm: [Vec<u8>; 7],
    h: Vec<u8>,
    l: Vec<u8>,
}

fn load() -> Files {
    let f = fixtures();
    let names = [
        "CPM1_8.hex",
        "CPM9_16.hex",
        "CPM17_24.hex",
        "CPM25_32.hex",
        "CPM33_40.hex",
        "CPM41_48.hex",
        "CPM49_56.hex",
    ];
    Files {
        cpm: std::array::from_fn(|i| std::fs::read(f.join(&names[i])).unwrap()),
        h: std::fs::read(f.join("agc_H.hex")).unwrap(),
        l: std::fs::read(f.join("agc_L.hex")).unwrap(),
    }
}

fn images<'a>(f: &'a Files) -> Images<'a> {
    Images { cpm: std::array::from_fn(|i| &f.cpm[i][..]), agc_h: &f.h, agc_l: &f.l }
}

fn golden(name: &str, trace: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(&path, trace).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).expect("golden missing; run UPDATE_GOLDEN=1");
    if want != trace {
        // report the first differing line for debuggability
        let a = want.lines();
        let b = trace.lines();
        for (i, (x, y)) in a.zip(b).enumerate() {
            if x != y {
                panic!("golden {} differs at line {}:\n oracle: {}\n   rust: {}", name, i + 1, x, y);
            }
        }
        panic!(
            "golden {} differs in length: oracle {} lines, rust {} lines",
            name,
            want.lines().count(),
            trace.lines().count()
        );
    }
}

/// Boot (PURST low at 5), RUN at 20: the stock agc test deck runs TC/CCS/
/// INDEX/XCH/TS/AD/MASK plus scaler-driven TIME counter activity.
#[test]
fn co_run_boot_run() {
    let f = load();
    let trace = run_trace(
        &images(&f),
        4000,
        &[Event { cyc: 5, kind: Kind::Purst0, code: 0 }, Event { cyc: 20, kind: Kind::Run1, code: 0 }],
    );
    golden("boot_run_s4000.out", &trace);
}

/// KEYRUPT injection mid-run exercises the INT/RUPT path end to end.
#[test]
fn co_run_keyrupt() {
    let f = load();
    let trace = run_trace(
        &images(&f),
        1500,
        &[
            Event { cyc: 5, kind: Kind::Purst0, code: 0 },
            Event { cyc: 20, kind: Kind::Run1, code: 0 },
            Event { cyc: 900, kind: Kind::Key, code: 0o34 }, // ENTER
        ],
    );
    golden("keyrupt_s1500.out", &trace);
}

/// Boot WITHOUT RUN: after the first instruction completes at TP12 with
/// SNI=1 and RUN=0 the TPG goes TP12->SRLSE->WAIT; STEP then single-steps
/// the machine through TP1.. (stock single-step front-panel path).
#[test]
fn co_run_step_wait() {
    let f = load();
    let trace = run_trace(
        &images(&f),
        500,
        &[
            Event { cyc: 5, kind: Kind::Purst0, code: 0 },
            Event { cyc: 400, kind: Kind::Step1, code: 0 },
        ],
    );
    golden("step_wait_s500.out", &trace);
}

/// Single-step mode: STEP switch set at 600 drives TPG through TP12->SRLSE
/// ->WAIT and back on each STEP pulse.
#[test]
fn co_run_step() {
    let f = load();
    let trace = run_trace(
        &images(&f),
        700,
        &[
            Event { cyc: 5, kind: Kind::Purst0, code: 0 },
            Event { cyc: 20, kind: Kind::Run1, code: 0 },
            Event { cyc: 600, kind: Kind::Step1, code: 0 },
        ],
    );
    golden("step_s700.out", &trace);
}
