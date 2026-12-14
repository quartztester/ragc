//! Increment-1 gate: byte-diff of the yalvdc-rs co-run stream against the
//! stock-engine golden trace (oracle/lvdc_probe.c over PAST, PTC mode).

use std::io::Write;
use yalvdc_rs::{loader, State, Lvdc};

fn run(steps: u32) -> Vec<u8> {
    let mut st = State::default();
    st.prs_parity_delay_count = 100; // stock main(), wiped by loader memset
    let tsv = include_str!("../fixtures/PAST.tsv");
    let mut full = Vec::new();
    loader::load_tsv(&mut full, &mut st, "PAST", tsv, &mut loader::AsmMeta::default()).unwrap();
    // load preamble (Reading/conflict prints) excluded from golden contract:
    let stream_start = full.windows(8).position(|wd| wd == b"S 00001 ").unwrap_or(0);
    let mut out: Vec<u8> = Vec::new();
    let mut lv = Lvdc::boot(st, true);
    lv.co_run(&mut out, steps);
    let _ = Write::write_all(&mut full, &out);
    let _ = stream_start;
    out
}

#[test]
fn co_run_matches_stock_golden_92_steps() {
    let golden = include_bytes!("../tests/golden/past_ptc_s92.txt");
    let got = run(5000);
    if got != &golden[..] {
        std::fs::write("/tmp/rust_stream.txt", &got).unwrap();
        // find first differing line for a readable failure
        let gl: Vec<&[u8]> = golden.split(|&c| c == b'\n').collect();
        let tl: Vec<&[u8]> = got.split(|&c| c == b'\n').collect();
        for (i, (a, b)) in gl.iter().zip(tl.iter()).enumerate() {
            assert_eq!(a, b, "first diff at line {} (golden {} lines, got {})", i + 1, gl.len(), tl.len());
        }
        panic!("line count differs: golden {} got {}", gl.len(), tl.len());
    }
}
