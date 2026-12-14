//! Explicit opcode count + the sw-148-class transcription traps this tier
//! must never repeat (a prior attempt transcribed ISPB as LPS).
use yashuttle_decode::{instr_decode, opcode_count};

#[test]
fn exactly_135_opcodes() {
    assert_eq!(opcode_count(), 135);
    // ...and the stock oracle's full sweep agrees: 135 distinct mnemonics.
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/table.txt");
    let tbl = std::fs::read_to_string(p).unwrap();
    let names: std::collections::BTreeSet<&str> = tbl
        .lines()
        .map(|l| l.split_whitespace().nth(1).unwrap())
        .filter(|n| *n != "UNDEFINED")
        .collect();
    assert_eq!(names.len(), 135);
    for n in ["ISPB", "LPS", "LM", "STM", "LFXI", "IAL"] {
        assert!(names.contains(n), "{n} missing from oracle table");
    }
}

#[test]
fn ispb_is_not_lps() {
    // The prior-attempt trap: ISPB ("11101xxx11111abb/X", base e8f8)
    // mislabeled as LPS ("1100110111111abb/X", base cdf8).
    assert_eq!(instr_decode(0xE8F8, 0).unwrap().nm, "ISPB");
    assert_eq!(instr_decode(0xCDF8, 0).unwrap().nm, "LPS");
}

#[test]
fn index_alignment_exemptions() {
    // POO 14.1 halfword-index exemptions: LM/STM/LPS only; ISPB is exempt
    // in the POO but its operand is already halfword-addressed (addrWidth
    // 1), so stock does NOT special it — indexWidth == addrWidth.
    for (hw, nm, aw, iw) in [
        (0xCCF8u32, "LM", 2, 1),
        (0xC8F8, "STM", 2, 1),
        (0xCDF8, "LPS", 2, 1),
        (0xE8F8, "ISPB", 1, 1),
        (0x47F8, "LXA", 2, 2),
    ] {
        let d = instr_decode(hw, 0).unwrap();
        assert_eq!((d.nm, d.addr_width, d.index_width), (nm, aw, iw));
    }
}

#[test]
fn busword_cmd_sync_bit() {
    assert_eq!(yashuttle_decode::YAGPC_BUSWORD_CMD_SYNC, 0x8000_0000);
}
