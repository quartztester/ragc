//! Byte-identical golden comparisons against the stock-C oracle
//! (oracle/stock/halucp.c compiled VERBATIM; oracle/probe.c drives it
//! with the same command stream this crate's stream::run_script replays).
//! Every assert is a hard 0-diff requirement.

use std::fs;

fn fixture(name: &str) -> String {
    fs::read_to_string(format!(
        "{}/tests/fixtures/{}.stream",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .expect("missing fixture")
}

fn golden(name: &str) -> Vec<u8> {
    let p = format!("{}/tests/golden/{}.out", env!("CARGO_MANIFEST_DIR"), name);
    fs::read(&p).unwrap_or_else(|e| panic!("missing golden {}: {}", p, e))
}

fn check(name: &str) {
    let script = fixture(name);
    let actual = yashuttle_halucp::stream::run_script(&script);
    let expected = golden(name);
    if actual != expected {
        let a = String::from_utf8_lossy(&actual);
        let e = String::from_utf8_lossy(&expected);
        let al: Vec<&str> = a.lines().collect();
        let el: Vec<&str> = e.lines().collect();
        for i in 0..al.len().max(el.len()) {
            let la = al.get(i).unwrap_or(&"<eof>");
            let le = el.get(i).unwrap_or(&"<eof>");
            assert_eq!(la, le, "{}: line {}", name, i + 1);
        }
        panic!("{}: equal lines but different bytes", name);
    }
    assert!(!expected.is_empty());
}

#[test]
fn golden_write_basic() {
    check("write_basic");
}
#[test]
fn golden_write_paging() {
    check("write_paging");
}
#[test]
fn golden_read_delim() {
    check("read_delim");
}
#[test]
fn golden_read_positioning() {
    check("read_positioning");
}
#[test]
fn golden_svc_errors() {
    check("svc_errors");
}
#[test]
fn golden_onerror_dispatch() {
    check("onerror_dispatch");
}
#[test]
fn golden_modes_validation() {
    check("modes_validation");
}

// gpcops.c ported core — non-stream unit pins (mirrored by the STATUS
// probe command inside svc_errors/onerror_dispatch goldens above).
#[test]
fn gpcops_default_io() {
    use yashuttle_halucp::gpcops::*;
    assert!(default_output_accepts(6));
    assert!(!default_output_accepts(5));
    assert!(!default_output_accepts(0));
    assert_eq!(default_input_line(Some(b"abc\r\n")).unwrap(), b"abc");
    assert_eq!(default_input_line(Some(b"abc\n")).unwrap(), b"abc");
    assert_eq!(default_input_line(Some(b"abc\r")).unwrap(), b"abc\r"); // C only strips CR after LF
    assert_eq!(default_input_line(Some(b"")).unwrap(), b"");
    assert_eq!(default_input_line(None), None);
}

#[test]
fn gpcops_engine_status_priority() {
    use yashuttle_halucp::gpcops::*;
    let mut h = yashuttle_halucp::HalUcp::new(64);
    assert_eq!(engine_status(&mut h), GpcEngineStatus::Running);
    // SEND ERROR one-shot wins over wait-state and is consumed
    h.send_error_pending = true;
    h.last_err_num = 6;
    h.cpu.psw.set_wait_state(true);
    h.svc_trapped = true;
    assert_eq!(engine_status(&mut h), GpcEngineStatus::HalSError(6));
    assert_eq!(engine_status(&mut h), GpcEngineStatus::HaltedNormal);
    h.halted_on_unhandled_eof = true;
    assert_eq!(engine_status(&mut h), GpcEngineStatus::HaltedUnhandledEof);
    h.cpu.psw.set_wait_state(false);
    assert_eq!(engine_status(&mut h), GpcEngineStatus::ErrorUnhandledTrap);
    h.svc_trapped = false;
    assert_eq!(engine_status(&mut h), GpcEngineStatus::Running);
    assert_eq!(GpcEngineStatus::HaltedStarved.code(), -3);
    assert_eq!(GpcEngineStatus::ErrorInvalidOpcode.code(), -4);
}

#[test]
fn error_tables_stock() {
    use yashuttle_halucp::halucp::*;
    assert_eq!(svc_error_group_name(4), "RUNTIME");
    assert_eq!(svc_error_group_name(6), "GROUP 6");
    assert_eq!(svc_error_message(4, 5), "SQRT HAS ARGUMENT < 0 ");
    assert_eq!(svc_error_message(4, 62), "ARCTAN2 ARGUMENTS ARE ZERO");
    assert_eq!(svc_error_message(4, 99), "ERROR 99");
    // USER-DEFINED: group 6:6 must NOT borrow group 4's exp text
    assert_eq!(svc_error_message(6, 6), "USER-DEFINED ERROR");
    // pi byte: stock "\xCE\xA0" must come back as those raw bytes
    assert_eq!(
        svc_error_message(4, 8).as_bytes(),
        b"TSIN OR COS FUNCTION HAS |ARGUMENT| > ~2**18\xCE\xA0 (823,296)"
    );
}
