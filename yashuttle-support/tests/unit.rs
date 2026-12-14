//! Property/edge tests beyond the goldens (all deterministic, std-only).

use yashuttle_support as sup;

#[test]
fn sleep_nonpositive_is_noop() {
    let t0 = std::time::Instant::now();
    sup::compat::yagpc_sleep_seconds(-1.0);
    sup::compat::yagpc_sleep_seconds(0.0);
    sup::compat::yagpc_sleep_seconds(f64::NAN);
    sup::compat::yagpc_sleep_seconds(f64::NEG_INFINITY);
    assert!(t0.elapsed().as_millis() < 50, "sleep(<=0|NaN) must not sleep");
}

#[test]
fn monotonic_never_goes_backwards() {
    let a = sup::compat::yagpc_monotonic_seconds();
    let b = sup::compat::yagpc_monotonic_seconds();
    assert!(b >= a && a >= 0.0);
}

#[test]
fn json_obj_get_first_duplicate_wins() {
    let v = sup::json::json_parse(br#"{"k":1,"k":2}"#).unwrap();
    assert_eq!(v.obj_get(b"k").unwrap().as_number(-1.0), 1.0);
}

#[test]
fn json_nul_terminates_like_a_c_string() {
    // stock json_parse(char*) cannot see past a NUL byte
    let v = sup::json::json_parse(b"{\"a\":1}\0{\"b\":2}").unwrap();
    assert_eq!(v.arr_count(), None);
    assert!(v.obj_get(b"b").is_none());
    assert_eq!(v.obj_get(b"a").unwrap().as_number(-1.0), 1.0);
}

#[test]
fn strfmt_inputs_truncate_at_nul() {
    // C strlen semantics: "ab\0cd" pads as "ab"
    let out = sup::strfmt::str_lpad(256, b"ab\0cd", b".", 4);
    assert_eq!(out, b"..ab");
}

#[test]
fn pb_absent_field_reads_zero() {
    let d = sup::pb::pb_make_desc(b"0011Illlllllllll"); // MSC uppercase-I pattern
    assert_eq!(d.len, 1); // no '/': single halfword
    assert_eq!(d.ptype, sup::pb::PbType::RR); // no 'd' field
    assert_eq!(d.masked_val, 0b0011 << 12);
    let absent = d.field(b'9');
    assert!(!absent.present);
    assert_eq!(sup::pb::pb_get_field(0xFFFF, &absent), 0);
    // the load-bearing uppercase field letter still masks into the word
    assert!(d.field(b'I').present);
}

#[test]
fn opts_help_writes_to_out_not_err() {
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let argv = vec!["p".to_string(), "--help".to_string()];
    match sup::opts::opts_parse(&argv, &mut out, &mut err) {
        sup::opts::OptsOutcome::Exit { code: 0 } => {}
        other => panic!("expected exit 0, got code {:?}", match other {
            sup::opts::OptsOutcome::Exit { code } => code, _ => -999 }),
    }
    assert_eq!(String::from_utf8(out).unwrap(), sup::opts::HELP_TEXT);
    assert!(err.is_empty());
}

#[test]
fn strnum_prefixes_saturate() {
    assert_eq!(sup::opts::parse_hex_opt("0x1f"), 31);
    assert_eq!(sup::opts::parse_hex_opt("zz"), 0);
    assert_eq!(sup::opts::parse_hex_opt("7fffffffffffffff"), i64::MAX);
}
