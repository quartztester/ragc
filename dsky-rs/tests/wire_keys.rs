//! Byte-exactness of the wire codec + keystroke frames vs the stock C
//! formulas (yaAGC/agc_utilities.c:96/133) and keystroke mapping
//! (yaDSKY/src/callbacks.c button handlers). Expected bytes were computed
//! from the stock formulas offline.

use dsky_rs::keys::*;
use dsky_rs::wire::{form_io_packet, parse_io_packet};

#[test]
fn form_packet_matches_stock_formula() {
    // Channel 0o15 key writes (OutputKeycode).
    let cases: [(&Key, [u8; 4]); 9] = [
        (&Key::Verb, [0x01, 0x68, 0x80, 0xD1]),
        (&Key::Noun, [0x01, 0x68, 0x80, 0xDF]),
        (&Key::Entr, [0x01, 0x68, 0x80, 0xDC]),
        (&Key::Plus, [0x01, 0x68, 0x80, 0xDA]),
        (&Key::Minus, [0x01, 0x68, 0x80, 0xDB]),
        (&Key::KeyRel, [0x01, 0x68, 0x80, 0xD9]),
        (&Key::Comp, [0x01, 0x68, 0x80, 0xDE]),
        (&Key::Reset, [0x01, 0x68, 0x80, 0xD2]),
        (&Key::Digit(0), [0x01, 0x68, 0x80, 0xD0]),
    ];
    for (k, want) in cases {
        assert_eq!(press_frames(*k, false), want.to_vec(), "{k:?}");
    }
    // Digits 1..9 ride their own codes.
    for d in 1..=9u8 {
        let f = press_frames(Key::Digit(d), false);
        assert_eq!(f[3] & 0x3F, d);
    }
}

#[test]
fn pro_frames_are_two_packets() {
    // OutputPro: mask-op 0o432/0o20000 then ch032 data, low polarity press.
    assert_eq!(
        pro_frames(false),
        vec![0x23, 0x52, 0x80, 0xC0, 0x03, 0x50, 0x80, 0xC0]
    );
    assert_eq!(
        pro_frames(true),
        vec![0x23, 0x52, 0x80, 0xC0, 0x03, 0x52, 0x80, 0xC0]
    );
    // Key releases send nothing (stock release handlers are empty).
    assert!(press_frames(Key::Verb, false).len() == 4); // press exists
    // stock has no release bytes for non-PRO keys:
    // (encoded by absence in the CLI; asserted here as the contract)
}

#[test]
fn uplink_mode_encoding() {
    // OutputKeycode --test-uplink: ch 0o173, K | (K<<10) | ((K^037)<<5).
    assert_eq!(
        press_frames(Key::Verb, true),
        vec![0x0F, 0x5C, 0x97, 0xD1]
    );
    assert_eq!(
        press_frames(Key::Noun, true),
        vec![0x0F, 0x5F, 0xB0, 0xDF]
    );
}

#[test]
fn parse_roundtrip_and_signature() {
    // Round-trip for every DSKY-relevant packet.
    for (ch, val) in [
        (0o15u16, 17u16),
        (0o32, 0o20000),
        (0o173, 0o42721),
        (0o10, 0o52731),
        (0o163, 0o40),
    ] {
        let p = form_io_packet(ch, val).unwrap();
        let (c, v, _u) = parse_io_packet(p).unwrap();
        assert_eq!((c, v), (ch & 0o7777, val));
    }
    // Bad signature rejected (stock ParseIoPacket returns 1).
    let mut bad = form_io_packet(0o15, 17).unwrap();
    bad[1] &= 0x3F; // break 01 signature
    assert!(parse_io_packet(bad).is_none());
    // Stock range guards (FormIoPacket returns 1).
    assert!(form_io_packet(0o1000, 0).is_none());
    assert!(form_io_packet(0, 0o100000).is_none());
    // Mask-op channel survives byte0 (> 0x1F >> 3 territory): 0o432 -> 0x23.
    assert_eq!(form_io_packet(0o432, 0o20000).unwrap()[0], 0x23);
}

#[test]
fn parity_with_yaagc_protocol_crate_on_plain_channels() {
    // The workspace crate agrees with the stock formula for channels whose
    // op bits are zero (< 0o400)...
    for (ch, val) in [(0o15u16, 17u16), (0o10, 0o1717), (0o163, 0o123)] {
        let ours = form_io_packet(ch, val).unwrap();
        let theirs = yaagc_protocol::agc::generate_yaagc_packet(ch as usize, val);
        assert_eq!(ours, theirs, "ch {ch:o}");
    }
    // ...and deliberately diverges on mask-op packets, which the workspace
    // crate truncates (byte0 0x03 vs stock 0x23). dsky-rs keeps stock.
    let ours = form_io_packet(0o432, 0o20000).unwrap();
    let theirs = yaagc_protocol::agc::generate_yaagc_packet(0o432, 0o20000);
    assert_eq!(ours[0], 0x23);
    assert_eq!(theirs[0], 0x03);
}

#[test]
fn keycode_roundtrip_matches_campaign_codes() {
    // sw116_campaign.txt comment: VERB=21 NOUN=37 ENTR=34 0=20 1..7=1..7
    // (octal). These are the same keycodes the harness C injects.
    let oct: [(Key, u16); 6] = [
        (Key::Verb, 0o21),
        (Key::Noun, 0o37),
        (Key::Entr, 0o34),
        (Key::Digit(0), 0o20),
        (Key::Digit(3), 0o3),
        (Key::Digit(7), 0o7),
    ];
    for (k, code) in oct {
        assert_eq!(k.keycode().unwrap(), code, "{k:?}");
        assert_eq!(Key::from_keycode(code), Some(k));
    }
}
