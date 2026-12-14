//! Small unit tests for primitives whose edge inputs the goldens don't
//! reach (C-strtod shapes, strfmt windows, json escapes).

use yashuttle_symtab::json::json_parse;
use yashuttle_symtab::strfmt::{as_hex, str_lpad, str_rpad};
use yashuttle_symtab::strnum::c_strtod;
use yashuttle_symtab::{dbg, trace};

#[test]
fn strtod_shapes() {
    assert_eq!(c_strtod(b"1e"), 1.0); // C: exponent without digits is dropped
    assert_eq!(c_strtod(b"1e3abc"), 1000.0);
    assert_eq!(c_strtod(b"1E3"), 1000.0); // uppercase exponent marker
    assert_eq!(c_strtod(b"-.5"), -0.5);
    assert_eq!(c_strtod(b"0x10"), 16.0); // C99 hex float
    assert_eq!(c_strtod(b"0x1.8p2"), 6.0);
    assert_eq!(c_strtod(b"12abc"), 12.0);
    assert_eq!(c_strtod(b"abc"), 0.0);
    assert_eq!(c_strtod(b"-0x10p-4"), -1.0);
}

#[test]
fn strfmt_windows() {
    assert_eq!(str_lpad(b"7", b" ", 5, 32), b"    7".to_vec());
    // multi-char pad repeats whole (JS lpad semantics)
    assert_eq!(str_lpad(b"x", b"ab", 5, 32), b"ababx".to_vec());
    // rpad multi-char OVERSHOOTS length: loop runs length-slen times, each
    // appending the FULL pad (C has no JS slice cap)
    assert_eq!(str_rpad(b"ab", b"xy", 6, 32), b"abxyxyxyxy".to_vec());
    // as_hex truncates to last l digits and honors negative
    assert_eq!(as_hex(0x1_2345, 4, 32), b"2345".to_vec());
    // negative pads BEFORE the sign: padded = "00000000"+hex, tail-slice
    assert_eq!(as_hex(-255, 8, 32), b"00000-ff".to_vec());
    // out_size truncation like snprintf
    assert_eq!(as_hex(0xdeadbeef, 8, 5).as_slice(), b"dead");
}

#[test]
fn json_quirks() {
    // trailing garbage accepted
    assert!(json_parse(br#"{"a": 1} garbage"#).is_some());
    // NUL truncates like a C string
    assert!(json_parse(&[b'{' as u8, b'}', 0, b'x']).is_some());
    // lone surrogate -> CESU-8 3-byte form
    let v = json_parse(br#"{"\ud800": 1}"#).unwrap();
    if let yashuttle_symtab::json::JsonValue::Obj(m) = &v {
        assert_eq!(m[0].0, vec![0xED, 0xA0, 0x80]);
    } else {
        panic!("obj");
    }
    // valid pair -> real UTF-8
    let v = json_parse(br#""\ud83d\ude00""#).unwrap();
    assert_eq!(v.as_string(&[]), "😀".as_bytes());
    // 2-byte CESU range (0x80..=0x7FF) exercises the >>6 shift
    let v = json_parse(br#""caf\u00e9""#).unwrap();
    assert_eq!(v.as_string(&[]), "café".as_bytes());
    // uppercase hex escapes
    let v = json_parse(br#""\u00AB""#).unwrap();
    assert_eq!(v.as_string(&[]), "«".as_bytes());
    // NUL truncates mid-string -> unterminated document fails
    let mut doc = br#"{"a"#.to_vec();
    doc.push(0);
    doc.extend_from_slice(br#"b": 1}"#);
    assert!(json_parse(&doc).is_none());
}

#[test]
fn dbg_tokenizer_edges() {
    assert_eq!(dbg::tokenize(b"  a\tb  "), vec![b"a".to_vec(), b"b".to_vec()]);
    assert_eq!(dbg::split_digit_suffix(&[b"x32".to_vec()]), vec![b"x32".to_vec()]);
    assert_eq!(
        dbg::split_digit_suffix(&[b"step".to_vec(), b"5".to_vec(), b"9".to_vec()]),
        vec![b"step".to_vec(), b"5".to_vec(), b"9".to_vec()]
    );
}

#[test]
fn reg_val_names() {
    assert_eq!(trace::trace_format_reg_val(b"NIA", 4660), b"4660".to_vec());
    assert_eq!(trace::trace_format_reg_val(b"R00", 4660), b"00001234".to_vec());
}
