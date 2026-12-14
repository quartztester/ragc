//! Increment-2 gate: hand-assembled micro-program fixtures wake the decode
//! arms PAST never exercises (MPY/MPH/DIV/RSU/XOR-LVDC/SHF-LVDC×5/CDS-LVDC/
//! EXM/PIO-LVDC/PRS-chain/PTC interrupt entry). Each golden was produced by
//! oracle/lvdc_probe.c against the pinned stock C tree; the Rust co-run
//! stream must match byte-for-byte, and each test must fail when the
//! corresponding arm's arithmetic is mutated (kills verified manually).

use std::io::Write;
use yalvdc_rs::{loader, Lvdc, State};

fn run(base: &str, ptc: bool, dump_pr: bool, steps: u32) -> Vec<u8> {
    let mut st = State::default();
    st.prs_parity_delay_count = 100; // stock main(), wiped by loader memset
    let tsv = match base {
        "micro_lvdc" => include_str!("../fixtures/micro_lvdc.tsv"),
        "micro_exm" => include_str!("../fixtures/micro_exm.tsv"),
        "micro_ptc" => include_str!("../fixtures/micro_ptc.tsv"),
        "micro_ptc2" => include_str!("../fixtures/micro_ptc2.tsv"),
        "micro_ptc3" => include_str!("../fixtures/micro_ptc3.tsv"),
        _ => unreachable!(),
    };
    let mut sink = Vec::new();
    loader::load_tsv(&mut sink, &mut st, base, tsv, &mut loader::AsmMeta::default()).unwrap();
    let mut out: Vec<u8> = Vec::new();
    let mut lv = Lvdc::boot(st, ptc);
    lv.dump_pr = dump_pr;
    lv.co_run(&mut out, steps);
    // strip load preamble like golden_sample: window starts at first S line
    let start = out.windows(8).position(|wd| wd == b"S 00001 ").unwrap_or(0);
    out[start..].to_vec()
}

#[test]
fn micro_lvdc_matches_stock_golden() {
    let golden = include_bytes!("../tests/golden/g_micro_lvdc.txt");
    let got = run("micro_lvdc", false, false, 32);
    assert_eq!(
        String::from_utf8_lossy(&golden[..]).trim_end(),
        String::from_utf8_lossy(&got[..]).trim_end(),
        "micro_lvdc stream differs"
    );
}

#[test]
fn micro_exm_matches_stock_golden() {
    let golden = include_bytes!("../tests/golden/g_micro_exm.txt");
    let got = run("micro_exm", false, false, 30);
    assert_eq!(
        String::from_utf8_lossy(&golden[..]).trim_end(),
        String::from_utf8_lossy(&got[..]).trim_end(),
        "micro_exm stream differs"
    );
}

#[test]
fn micro_ptc_swap_arms_match_stock_golden() {
    // Increment-3 census goldens: PTC-mode arms that the LVDC/PTC swap table
    // relocates: op003=RSU, op015=XOR, op016+a8=1=CDS(ptc), op016+a8=0=SHF(ptc)
    // (sign-fill asr4 then <<3), PRS acc-variant 0375, op011 = fallthrough
    // "Implementation error" halt (no such op in PTC).
    let golden = include_bytes!("../tests/golden/g_micro_ptc2.txt");
    let got = run("micro_ptc2", true, true, 12);
    assert_eq!(
        String::from_utf8_lossy(&golden[..]).trim_end(),
        String::from_utf8_lossy(&got[..]).trim_end(),
        "micro_ptc2 stream differs"
    );
}

#[test]
fn micro_ptc_illegal_shf_matches_stock_golden() {
    // PTC SHF left-code table rejects operand 003 mid-run: stock prints
    // "Illegal SHF instruction" and returns 1 (no runStepN clear).
    let golden = include_bytes!("../tests/golden/g_micro_ptc3.txt");
    let got = run("micro_ptc3", true, false, 6);
    assert_eq!(
        String::from_utf8_lossy(&golden[..]).trim_end(),
        String::from_utf8_lossy(&got[..]).trim_end(),
        "micro_ptc3 stream differs"
    );
}

#[test]
fn micro_ptc_prs_interrupt_matches_stock_golden() {
    let golden = include_bytes!("../tests/golden/g_micro_ptc.txt");
    let got = run("micro_ptc", true, true, 30);
    assert_eq!(
        String::from_utf8_lossy(&golden[..]).trim_end(),
        String::from_utf8_lossy(&got[..]).trim_end(),
        "micro_ptc stream differs"
    );
    // sanity: the PR fold column must actually move (PRS stores pinned)
    let s = String::from_utf8(got).unwrap();
    let prs: Vec<&str> = s
        .lines()
        .filter_map(|l| l.strip_suffix("").and_then(|l| l.rsplit("PR=").next()))
        .collect();
    assert!(prs.windows(2).any(|w| w[0] != w[1]), "PR fold never changed");
}
