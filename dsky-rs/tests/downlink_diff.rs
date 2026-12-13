//! Differential test: dsky-rs downlink decoder vs the stock decoder.
//! Goldens in tests/golden_dlg/*.out were produced by
//! dsky-rs/oracle/ddd_oracle.c, which LINKS the real stock
//! yaAGC/DecodeDigitalDownlink.c from the pinned tree. Each *.in file is
//! a protocol name followed by "channel value" lines in octal; the
//! golden is the stock terminal byte stream (ANSI home + padded rows).

use dsky_rs::downlink::{Downlink, Protocol};
use std::fs;

fn run_golden(name: &str) {
    let dir = format!("{}/tests/golden_dlg", env!("CARGO_MANIFEST_DIR"));
    let input = fs::read_to_string(format!("{}/{}.in", dir, name)).unwrap();
    let golden = fs::read(format!("{}/{}.out", dir, name)).unwrap();
    let mut lines = input.lines();
    let proto = match lines.next().unwrap() {
        "none" => Protocol::None,
        "early1" => Protocol::Early1,
        "late1" => Protocol::Late1,
        "early2" => Protocol::Early2,
        "mid2" | "late2" => Protocol::MidLate2,
        p => panic!("bad proto {}", p),
    };
    let mut dl = Downlink::new();
    dl.protocol = proto;
    for line in lines {
        let mut it = line.split_whitespace();
        let ch = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        let val = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        dl.decode(ch, val, 0);
    }
    assert_eq!(dl.take_output(), golden, "downlink diff for {}", name);
}

#[test]
fn dlg_mid2_unknown_lists() {
    run_golden("mid2_unknown");
}
#[test]
fn dlg_mid2_erasable_dumps() {
    run_golden("mid2_dumps");
}
#[test]
fn dlg_mid2_abort() {
    run_golden("mid2_abort");
}
#[test]
fn dlg_mid2_retry_then_abort() {
    run_golden("mid2_retry");
}
#[test]
fn dlg_early2_flush_on_word_order_bit() {
    run_golden("early2_basic");
}
#[test]
fn dlg_late1_marks_backfill() {
    run_golden("late1_marks");
}
#[test]
fn dlg_none_protocol_is_silent() {
    run_golden("none_silent");
}

#[test]
fn dlg_wire_level_via_dsky_feed() {
    // The same early2 stream, fed as yaAGC protocol BYTES through
    // Dsky::feed with --test-downlink on: exercises the callbacks.c
    // 013/034/035 routing hook end-to-end.
    let dir = format!("{}/tests/golden_dlg", env!("CARGO_MANIFEST_DIR"));
    let input = fs::read_to_string(format!("{}/early2_basic.in", dir)).unwrap();
    let golden = fs::read(format!("{}/early2_basic.out", dir)).unwrap();
    let mut d = dsky_rs::display::Dsky::new();
    d.test_downlink = true;
    d.downlink.protocol = Protocol::Early2;
    let mut bytes = Vec::new();
    for line in input.lines().skip(1) {
        let mut it = line.split_whitespace();
        let ch = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        let val = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        bytes.extend_from_slice(&dsky_rs::wire::form_io_packet(ch, val).unwrap());
    }
    let n = d.feed(&bytes);
    assert_eq!(n, 11, "all 11 packets applied");
    assert_eq!(d.downlink.take_output(), golden);
}

#[test]
fn dlg_hook_off_means_silent() {
    // Stock: DecodeDigitalDownlink is only fed under --test-downlink.
    let mut d = dsky_rs::display::Dsky::new();
    d.downlink.protocol = Protocol::MidLate2;
    d.act_on_io(0o13, 0);
    d.act_on_io(0o34, 1);
    assert_eq!(d.downlink.take_output().len(), 0);
}

#[test]
fn dlg_late1_marks_land_in_slots_48_49() {
    // Stock DecodeLate1: while numMarks && count in {48,49,50,97,98,99},
    // pop marks into consecutive buffer slots before the pending word.
    // With the late1_marks fixture stream both marks must occupy 48/49.
    let dir = format!("{}/tests/golden_dlg", env!("CARGO_MANIFEST_DIR"));
    let input = fs::read_to_string(format!("{}/late1_marks.in", dir)).unwrap();
    let mut dl = Downlink::new();
    dl.protocol = Protocol::Late1;
    for line in input.lines().skip(1) {
        let mut it = line.split_whitespace();
        let ch = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        let val = u16::from_str_radix(it.next().unwrap(), 8).unwrap();
        dl.decode(ch, val, 0);
    }
    assert_eq!(dl.word(48), 0o74001, "mark 1 backfilled at slot 48");
    assert_eq!(dl.word(49), 0o74002, "mark 2 backfilled at slot 49");
    assert_eq!(dl.word(50), 0o700, "pending data word follows marks");
}
