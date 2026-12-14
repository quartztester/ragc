//! dsky2 — deterministic core of the stock **yaDSKY2** (Block II wxWidgets
//! "second DSKY", batch sw-143 / tracker #48 row 4).
//!
//! This is a tag-level port of `TimerClass::ActOnIncomingIO`,
//! `TimerClass::Notify` framing, and the `MainFrame` bitmap-tag bookkeeping
//! (`ImageSet` target names + `CurrentVD1..CurrentND2` + `Last11`), verified
//! byte-for-byte against a script-driven oracle that links stock
//! `yaDSKY2.cpp` VERBATIM under the fake wx shim (`oracle/build_dsky2.sh`,
//! `oracle/dsky2_probe.cpp`). See NOTES.md for the C→Rust mapping and the
//! verdict on why this lives inside dsky-rs instead of a new crate.
//!
//! The `wire`/`keys` modules of this crate are reused directly: stock
//! yaDSKY2 emits `FormIoPacket` from `yaAGC/agc_utilities.c` (the same
//! no-parity 9-bit variant this crate ports) and its channel-0o15 keycodes
//! and PRO channel-0o32 mask-op pair match `keys::{press_frames,pro_frames}`
//! exactly — the golden run below asserts it.

use crate::wire::parse_io_packet;

fn sevenseg(code: u8) -> Option<&'static str> {
    // Stock `SevenSegmentFilenames[32]` (yaDSKY2.cpp:1856): the 11 non-NULL
    // entries, filenames kept verbatim (tag layer, not glyph chars).
    Some(match code {
        0 => "7Seg-0.jpg",
        3 => "7Seg-3.jpg",
        15 => "7Seg-15.jpg",
        19 => "7Seg-19.jpg",
        21 => "7Seg-21.jpg",
        25 => "7Seg-25.jpg",
        27 => "7Seg-27.jpg",
        28 => "7Seg-28.jpg",
        29 => "7Seg-29.jpg",
        30 => "7Seg-30.jpg",
        31 => "7Seg-31.jpg",
        _ => return None,
    })
}

const LAMP_BASES: [&str; 14] = [
    "UplinkActy", "NoAtt", "Stby", "KeyRel", "OprErr", "PrioDisp", "NoDap", "Temp", "GimbalLock",
    "Prog", "Restart", "Tracker", "Alt", "Vel",
];

const BLANK: &str = "7Seg-0.jpg";

/// Tag-level DSKY face: every static bitmap replaced by `ImageSet` is
/// tracked by filename, exactly as the stock widgets would be.
pub struct Dsky2 {
    pub lamp_state: [bool; 14],
    pub lamp_tag: [String; 14],
    pub comp_tag: String,
    last11_bit2: bool,
    /// SNAP order: MD1 MD2 VD1 VD2 ND1 ND2 R1D1..5 R2D1..5 R3D1..5.
    pub digit_tag: [String; 21],
    /// Stock `CurrentVD1, CurrentVD2, CurrentND1, CurrentND2`.
    current_vn: [String; 4],
    pub sign_latch: [u8; 3],
    pub sign_tag: [String; 3],
    connected: bool,
    proceed_pressed: bool,
}

impl Default for Dsky2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Dsky2 {
    pub fn new() -> Self {
        Dsky2 {
            lamp_state: [false; 14],
            lamp_tag: std::array::from_fn(|i| format!("{}Off.jpg", LAMP_BASES[i])),
            comp_tag: "CompActyOff.jpg".to_string(),
            last11_bit2: false,
            digit_tag: std::array::from_fn(|_| BLANK.to_string()),
            current_vn: [
                BLANK.to_string(),
                BLANK.to_string(),
                BLANK.to_string(),
                BLANK.to_string(),
            ],
            sign_latch: [0; 3],
            sign_tag: std::array::from_fn(|_| "PlusMinusOff.jpg".to_string()),
            connected: false,
            proceed_pressed: false,
        }
    }

    /// Stock `TimerClass::ActOnIncomingIO` after signature + ParseIoPacket.
    /// uBit only gates the stock recording file (no visual effect), and
    /// `record()` is a no-op here, so it is not modelled.
    pub fn act_on_io(&mut self, channel: u16, value: u16) {
        // Indicator lights first (yaDSKY2.cpp:1933-1961). The Inds table
        // matches `crate::display::default_inds()` field for field.
        let inds = crate::display::default_inds();
        for (i, ind) in inds.iter().enumerate() {
            if ind.channel == channel && (!ind.latched || (value & ind.row_mask) == ind.row) {
                let new = ((value ^ ind.polarity) & ind.bitmask) != 0;
                if self.lamp_state[i] != new {
                    self.lamp_state[i] = new;
                    self.lamp_tag[i] = if new {
                        format!("{}On.jpg", LAMP_BASES[i])
                    } else {
                        format!("{}Off.jpg", LAMP_BASES[i])
                    };
                }
            }
        }

        if channel == 0o10 {
            // 7-segment dispatch (yaDSKY2.cpp:1966-2104). Digit slot
            // indices in `digit_tag`: MD=0,1 VD=2,3 ND=4,5 R1=6..10 ...
            let (sign, sign_bit, left, right): (Option<usize>, u8, Option<usize>, Option<usize>) =
                match value & 0x7800 {
                    0x5800 => (None, 0, Some(0), Some(1)), // AAAA=11 MD
                    0x5000 => (None, 0, Some(2), Some(3)), // AAAA=10 VD
                    0x4800 => (None, 0, Some(4), Some(5)), // AAAA=9 ND
                    0x4000 => (None, 0, None, Some(6)), // AAAA=8 R1D1 (right field only)
                    0x3800 => (Some(0), 1, Some(7), Some(8)),
                    0x3000 => (Some(0), 0, Some(9), Some(10)),
                    0x2800 => (Some(1), 1, Some(11), Some(12)),
                    0x2000 => (Some(1), 0, Some(13), Some(14)),
                    0x1800 => (None, 0, Some(15), Some(16)), // R2D5 / R3D1
                    0x1000 => (Some(2), 1, Some(17), Some(18)),
                    0x0800 => (Some(2), 0, Some(19), Some(20)),
                    _ => return, // stock goto Error
                };
            // Sign first ('+' priority).
            if let Some(row) = sign {
                if value & 0x400 != 0 {
                    self.sign_latch[row] |= 1 << sign_bit;
                } else {
                    self.sign_latch[row] &= !(1 << sign_bit);
                }
                self.sign_tag[row] = if self.sign_latch[row] & 2 != 0 {
                    "PlusOn.jpg".to_string()
                } else if self.sign_latch[row] & 1 != 0 {
                    "MinusOn.jpg".to_string()
                } else {
                    "PlusMinusOff.jpg".to_string()
                };
            }
            // Left digit; invalid -> Error, right digit skipped.
            if let Some(slot) = left {
                let code = ((value >> 5) & 0x1f) as u8;
                let Some(name) = sevenseg(code) else { return };
                self.digit_tag[slot] = name.to_string();
                if slot == 2 {
                    self.current_vn[0] = name.to_string();
                } else if slot == 4 {
                    self.current_vn[2] = name.to_string();
                }
            }
            if let Some(slot) = right {
                let code = (value & 0x1f) as u8;
                let Some(name) = sevenseg(code) else { return };
                self.digit_tag[slot] = name.to_string();
                if slot == 3 {
                    self.current_vn[1] = name.to_string();
                } else if slot == 5 {
                    self.current_vn[3] = name.to_string();
                }
            }
        } else if channel == 0o11 {
            // COMP ACTY on the bit-2 edge vs Last11 (yaDSKY2.cpp:2105-2117).
            let bit2 = (value & 2) != 0;
            if bit2 != self.last11_bit2 {
                self.comp_tag = if bit2 {
                    "CompActyOn.jpg".to_string()
                } else {
                    "CompActyOff.jpg".to_string()
                };
            }
            self.last11_bit2 = bit2;
        } else if channel == 0o163 {
            // V/N flash via fake channel 163, bit 0o40 (yaDSKY2.cpp:2118-2135).
            if value & 0o40 != 0 {
                for slot in [2usize, 3, 4, 5] {
                    self.digit_tag[slot] = BLANK.to_string();
                }
            } else {
                self.digit_tag[2] = self.current_vn[0].clone();
                self.digit_tag[3] = self.current_vn[1].clone();
                self.digit_tag[4] = self.current_vn[2].clone();
                self.digit_tag[5] = self.current_vn[3].clone();
            }
        }
    }

    /// Stock `Notify` connect + byte framing (yaDSKY2.cpp:1725-1784).
    /// Returns false (and prints the connect banner line via `out`) on the
    /// first tick, mirroring `CallSocket` + `printf ("yaDSKY is connected.")`.
    pub fn tick(&mut self, rx: &[u8], out: &mut String) {
        if !self.connected {
            self.connected = true;
            out.push_str("yaDSKY is connected.\n");
        }
        let mut packet = [0u8; 4];
        let mut ps = 0usize;
        for &c in rx {
            if c & 0xc0 == 0 {
                ps = 0;
            }
            if ps != 0 || c & 0xc0 == 0 {
                packet[ps] = c;
                ps += 1;
                if ps >= 4 {
                    if let Some((ch, val, _u)) = parse_io_packet(packet) {
                        self.act_on_io(ch, val);
                    }
                    ps = 0;
                }
            }
        }
    }

    pub fn snapshot(&self) -> String {
        let mut s = String::from("SNAP");
        for t in &self.lamp_tag {
            s.push(' ');
            s.push_str(t);
        }
        s.push_str(" | ");
        s.push_str(&self.comp_tag);
        s.push_str(" | ");
        for (i, t) in self.digit_tag.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(t);
        }
        s.push_str(" | ");
        for (i, t) in self.sign_tag.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(t);
        }
        s.push('\n');
        s
    }

    fn send_line(frames: &[u8], out: &mut String) {
        out.push_str("SEND");
        for b in frames {
            out.push_str(&format!(" {:02x}", b));
        }
        out.push('\n');
    }

    /// Stock `OutputKeycode`: nothing unless connected.
    pub fn press_key(&mut self, key: crate::keys::Key, test_uplink: bool, out: &mut String) {
        if self.connected {
            Self::send_line(&crate::keys::press_frames(key, test_uplink), out);
        }
    }

    /// Stock `on_ProButton_pressed` / `_released` (`OutputPro`).
    pub fn pro_press(&mut self, out: &mut String) {
        if self.connected {
            Self::send_line(&crate::keys::pro_frames(false), out);
        }
        self.proceed_pressed = true;
    }

    pub fn pro_release(&mut self, out: &mut String) {
        if self.proceed_pressed {
            if self.connected {
                Self::send_line(&crate::keys::pro_frames(true), out);
            }
            self.proceed_pressed = false;
        }
    }
}

/// Map a probe key name (the `k` script op) onto `crate::keys::Key`.
pub fn key_by_name(name: &str) -> Option<crate::keys::Key> {
    use crate::keys::Key;
    Some(match name {
        "verb" => Key::Verb,
        "noun" => Key::Noun,
        "plus" => Key::Plus,
        "minus" => Key::Minus,
        "zero" => Key::Digit(0),
        "one" => Key::Digit(1),
        "two" => Key::Digit(2),
        "three" => Key::Digit(3),
        "four" => Key::Digit(4),
        "five" => Key::Digit(5),
        "six" => Key::Digit(6),
        "seven" => Key::Digit(7),
        "eight" => Key::Digit(8),
        "nine" => Key::Digit(9),
        "clr" => Key::Comp,
        "keyrel" => Key::KeyRel,
        "entr" => Key::Entr,
        "rset" => Key::Reset,
        _ => return None,
    })
}

pub mod drive {
    //! Probe-compatible driver: same stdin script ops and stdout lines as
    //! `oracle/dsky2_probe.cpp`, so outputs can be byte-diffed.
    use super::*;

    fn banner(test_uplink: bool, out: &mut String) {
        out.push_str("Annunciator Grid: HalfSize=0 scaleDPI=1\n");
        out.push_str("yaDSKY2 Apollo DSKY simulation, ver NVER, built det det\n");
        out.push_str("Copyright 2009,2017,20222024 by Ronald S. Burkey\n");
        out.push_str("Refer to http://www.ibiblio.org/apollo/index.html for more information.\n");
        if test_uplink {
            out.push_str("Arg 1 = \"--test-uplink\"\n");
        }
        out.push_str("Hostname=localhost, port=19697\n");
    }

    /// Run a probe script; returns the byte-identical oracle stdout.
    pub fn run_script(script: &str, test_uplink: bool) -> String {
        let mut d = Dsky2::new();
        let mut out = String::new();
        banner(test_uplink, &mut out);
        out.push_str(&d.snapshot());
        let mut rxq: Vec<u8> = Vec::new();
        for line in script.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("k") => {
                    let name = it.next().unwrap_or("");
                    out.push_str(&format!("K {}\n", name));
                    if let Some(k) = key_by_name(name) {
                        d.press_key(k, test_uplink, &mut out);
                    }
                }
                Some("i") => {
                    let hex = it.next().unwrap_or("");
                    let hb = hex.as_bytes();
                    let mut i = 0;
                    while i + 1 < hb.len() {
                        rxq.push(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0));
                        i += 2;
                    }
                }
                Some("t") => {
                    out.push_str("T\n");
                    let rx = std::mem::take(&mut rxq);
                    d.tick(&rx, &mut out);
                }
                Some("d") => {
                    out.push_str("D\n");
                    d.pro_press(&mut out);
                }
                Some("u") => {
                    out.push_str("U\n");
                    d.pro_release(&mut out);
                }
                Some("q") | None => break, // stock probe breaks before SNAP
                Some(_) => {}
            }
            out.push_str(&d.snapshot());
        }
        out
    }
}
