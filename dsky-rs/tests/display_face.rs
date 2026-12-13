//! Display state machine semantics, ported literally from
//! `ActOnIncomingIO` (yaDSKY/src/callbacks.c:320-528). ch10 packet values
//! are AAAA|B|CCCCC|DDDDD per the VirtualAGC spec.

use dsky_rs::display::Dsky;
use dsky_rs::render::dump;

/// ch10 value for a digit-pair row.
fn row(aa: u16, left: u16, right: u16, bsign: bool) -> u16 {
    (aa << 11) | ((bsign as u16) << 10) | (left << 5) | right
}

#[test]
fn face_dump_after_typical_digout_script() {
    let mut d = Dsky::new();
    // VERB field: '0' (21) '2' (25) on the V row (AAAA=10).
    d.act_on_io(0o10, row(10, 21, 25, false));
    // NOUN field: '3' (27) '7' (19) on the N row (AAAA=9).
    d.act_on_io(0o10, row(9, 27, 19, false));
    // Opcode field: '0' '2' (AAAA=11).
    d.act_on_io(0o10, row(11, 21, 25, false));
    // R1 = +41230:
    // AAAA=8 -> R1D1 = '4' (15) via the RIGHT field.
    d.act_on_io(0o10, 8 << 11 | 15);
    // AAAA=7 -> sign bit2 set (+), R1D2='1'(3) R1D3='2'(25).
    d.act_on_io(0o10, row(7, 3, 25, true));
    // AAAA=6 -> sign bit1 set (still +, '+' has priority), R1D4='3'(27) R1D5='0'(21).
    d.act_on_io(0o10, row(6, 27, 21, true));

    assert_eq!(
        dump(&d),
        "VERB 02  NOUN 37  OPCODE 02\n\
         R1 +41230\n\
         R2       \n\
         R3       \n\
         LAMPS\n"
    );
    assert_eq!(d.io_error_count, 0);
}

#[test]
fn sign_minus_and_priority() {
    let mut d = Dsky::new();
    d.act_on_io(0o10, row(5, 3, 3, true)); // R2 sign bit1... bit-2 slot? AAAA=5 sets bit 2 per stock
    assert_eq!(d.sign_char(1), '+'); // AAAA=5 sets the '+'-latch (bit 0x400 -> |2)
    // Clear '+' by replaying AAAA=5 with B clear, then set '-' via AAAA=4 (bit1).
    d.act_on_io(0o10, row(5, 3, 3, false));
    d.act_on_io(0o10, row(4, 3, 3, true));
    assert_eq!(d.sign_char(1), '-');
    // '+' set again wins the display.
    d.act_on_io(0o10, row(5, 3, 3, true));
    assert_eq!(d.sign_char(1), '+');
}

#[test]
fn vn_flash_blanks_verb_noun_only() {
    let mut d = Dsky::new();
    d.act_on_io(0o10, row(10, 21, 25, false));
    d.act_on_io(0o10, row(9, 27, 19, false));
    d.act_on_io(0o10, row(11, 21, 25, false));
    d.act_on_io(0o163, 0o40); // DSKY_VN_FLASH
    let f = dump(&d);
    assert!(f.starts_with("VERB     NOUN     OPCODE 02\n"), "{f}");
    d.act_on_io(0o163, 0);
    assert!(dump(&d).starts_with("VERB 02  NOUN 37  OPCODE 02\n"));
}

#[test]
fn lamps_channels_and_rows() {
    let mut d = Dsky::new();
    // ch11: UPLINK ACTY (0o4), TEMP (0o10), COMP ACTY (bit 2).
    d.act_on_io(0o11, 0o4);
    assert!(d.lit_lamps().contains(&"UPLINK ACTY"));
    assert!(!d.comp_acty);
    d.act_on_io(0o11, 0o2);
    assert!(d.comp_acty);
    // ch163: STBY/KEY REL/OPER ERR/RESTART.
    d.act_on_io(0o163, 0o100); // OPER ERR
    assert!(d.lit_lamps().contains(&"OPER ERR"));
    d.act_on_io(0o163, 0);
    assert!(!d.lit_lamps().contains(&"OPER ERR"));
    // ch10 latched lamps only react on row AAAA=12 (0o60000 of 0o74000).
    d.act_on_io(0o10, 0o60400); // AAAA=12 + PROG mask 0o400
    assert!(d.lit_lamps().contains(&"PROG"));
    d.act_on_io(0o10, row(10, 21, 25, false)); // V row carries 0 bits -> unchanged state
    assert!(d.lit_lamps().contains(&"PROG")); // state latches until next row-12 write
    d.act_on_io(0o10, 0o60000); // row 12, PROG bit clear
    assert!(!d.lit_lamps().contains(&"PROG"));
}

#[test]
fn invalid_digit_counts_error_and_leaves_cell() {
    let mut d = Dsky::new();
    d.act_on_io(0o10, row(10, 21, 25, false)); // vd = 0,2
    // Left digit code 1 is NULL in stock SevenSegmentFilenames -> IoError
    // AND stock goto Error skips the right digit too.
    d.act_on_io(0o10, row(10, 1, 27, false));
    assert_eq!(d.io_error_count, 1);
    assert_eq!(d.vd, [21, 25]); // nothing changed
    // Invalid RIGHT digit alone: left lands (stock order: left, then right).
    d.act_on_io(0o10, row(10, 31, 2, false));
    assert_eq!(d.io_error_count, 2);
    assert_eq!(d.vd, [31, 25]);
    // Unknown AAAA row -> IoError.
    d.act_on_io(0o10, 14 << 11);
    assert_eq!(d.io_error_count, 3);
}

#[test]
fn feed_splits_stream_into_packets() {
    let mut d = Dsky::new();
    // ch163 OPER ERR packet + ch10 V-row packet (valid signatures only).
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&dsky_rs::wire::form_io_packet(0o163, 0o100).unwrap());
    bytes.extend_from_slice(&dsky_rs::wire::form_io_packet(0o10, row(10, 21, 25, false)).unwrap());
    assert_eq!(d.feed(&bytes), 2);
    assert!(d.lit_lamps().contains(&"OPER ERR"));
    assert!(dump(&d).lines().next().unwrap().starts_with("VERB 02 "));
}
