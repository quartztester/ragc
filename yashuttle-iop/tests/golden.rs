//! Byte-for-byte goldens: the Rust scenario driver (bin/probe) must emit
//! exactly the stock-C oracle's stdout and stderr captured in tests/golden/.

use std::process::Command;

fn check(scn: &str, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_iop_probe"))
        .arg(scn)
        .args(args)
        .output()
        .expect("probe");
    assert!(out.status.success(), "probe {scn} exited {}", out.status);
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/");
    let want_out = std::fs::read(format!("{dir}{scn}.out")).unwrap();
    let want_err = std::fs::read(format!("{dir}{scn}.err")).unwrap();
    assert_eq!(out.stdout, want_out, "{scn} stdout differs from stock oracle");
    assert_eq!(out.stderr, want_err, "{scn} stderr differs from stock oracle");
}

#[test]
fn golden_msc1() {
    check("msc1", &[]);
}
#[test]
fn golden_bce1() {
    check("bce1", &[]);
}
#[test]
fn golden_mscbce() {
    check("mscbce", &[]);
}
#[test]
fn golden_mscbce2() {
    check("mscbce2", &[]);
}
#[test]
fn golden_cpulink() {
    check("cpulink", &[]);
}
#[test]
fn golden_dmaprot() {
    check("dmaprot", &[]);
}
#[test]
fn golden_iohost() {
    check(
        "iohost",
        &[concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/iohost_input.txt"
        )],
    );
}

/// pb::make_desc reproduces pb_make_desc/msc_parse_desc field geometry.
#[test]
fn pb_field_geometry() {
    use yashuttle_iop::pb::make_desc;
    let d = make_desc("1111i010bbbbb0aaaaaaaaaaaaaaaaaa"); // @LBB
    assert_eq!(d.mask, 0xF704_0000);
    assert_eq!(d.masked_val, 0xF200_0000);
    let b = &d.field[b'b' as usize];
    assert!(b.present && b.bitlen == 5 && b.shift == 19);
    assert_eq!(b.mask, 0xF8_0000);
    let a = &d.field[b'a' as usize];
    assert!(a.present && a.bitlen == 18 && a.shift == 0);
    let i = &d.field[b'i' as usize];
    assert_eq!(i.mask, 1 << 27);
    // field read-back like pb_get_field
    let word = 0xF200_0000u32 | (18 << 19) | 0x0400;
    assert_eq!(yashuttle_iop::pb::get_field(word, b), 18);
    assert_eq!(yashuttle_iop::pb::get_field(word, a), 0x0400);
}
