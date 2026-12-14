//! Golden co-run: replay `oracle/script.txt` through the Rust port and
//! byte-compare the FULL oracle stdout golden (SEND wire packets, stock
//! printfs, tagged-widget display snapshots).  Oracle: stock yaDSKYb1
//! TUs compiled VERBATIM under the fake wx shim (oracle/build.sh);
//! golden captured twice, `cmp`-clean (deterministic: no wall clock,
//! no real sockets).

#[test]
fn co_run_matches_stock_golden() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/oracle");
    let script = std::fs::read_to_string(format!("{}/script.txt", dir)).unwrap();
    let golden =
        std::fs::read_to_string(format!("{}/golden_run1.out", dir)).unwrap();
    let mine = dskyb1_rs::drive::run_script(&script);
    if mine != golden {
        let g: Vec<&str> = golden.lines().collect();
        let m: Vec<&str> = mine.lines().collect();
        for i in 0..g.len().max(m.len()) {
            let a = g.get(i).copied().unwrap_or("<eof>");
            let b = m.get(i).copied().unwrap_or("<eof>");
            assert_eq!(a, b, "line {}", i + 1);
        }
        panic!("golden longer/shorter than mine: {} vs {}", g.len(), m.len());
    }
    // Golden self-determinism guard (run1 == run2 committed together).
    let run2 = std::fs::read_to_string(format!("{}/golden_run2.out", dir));
    if let Ok(r2) = run2 {
        assert_eq!(golden, r2, "probe runs 1 and 2 disagree");
    }
}

#[test]
fn wire_packet_vectors() {
    use dskyb1_rs::wire::{form_io_packet, parse_io_packet};
    // Mask + ENTER press exactly as the stock OutputKeycode sends.
    assert_eq!(form_io_packet(0o404, 0o77), Some([0x20, 0x60, 0x80, 0xff]));
    assert_eq!(form_io_packet(0o4, 0o40 | 0o34), Some([0x00, 0x60, 0x80, 0xfc]));
    assert_eq!(form_io_packet(0o4, 0), Some([0x00, 0x60, 0x80, 0xc0]));
    assert_eq!(parse_io_packet([0x20, 0x60, 0x80, 0xff]), Some((0o4, 0o77, true)));
    assert_eq!(parse_io_packet([0x01, 0x48, 0x80, 0xd3]), Some((0o11, 0o23, false)));
    // Stock range guard: 0o777 = 511 fits the 9-bit (u-bit + 8-bit)
    // field; only > 0o777 is rejected.
    assert_eq!(form_io_packet(0o1000, 0), None);
    assert_eq!(parse_io_packet([0x40, 0x40, 0x80, 0xc0]), None);
}
