//! dskyb1-rs — Rust port of the deterministic core of `yaDSKYb1`, the
//! Block I DSKY simulator (tracker #48 row 4, batch sw-143).
//!
//! Stock baseline: `/home/erik/workspace/agc-tools-virtualagc/yaDSKYb1/`
//! (`yaDSKYb1.cpp`, `yaDSKYb1-widgetized.cpp`, `SocketAPI.cpp`,
//! `agc_utilities.cpp`).  The app is wxWidgets GUI; the wx surface is
//! document-skipped (drawing only) and the golden tier is the
//! stock-verbatim-oracle in `oracle/` (fake wx shim, scripted sockets):
//! `tests/golden_stock.rs` replays `oracle/script.txt` through this
//! crate and byte-compares the full probe stdout (SEND packets, stock
//! printfs, and tagged-widget display snapshots).
//!
//! C file -> Rust module map:
//! | stock C++                        | Rust                          |
//! |----------------------------------|-------------------------------|
//! | `agc_utilities.cpp` FormIoPacket / ParseIoPacket | `wire`       |
//! | `yaDSKYb1.cpp` button handlers + `OutputKeycode` | `keys`       |
//! | `yaDSKYb1.cpp` `TimerClass::Notify` byte assembly + flash tick, `TimerClass::ActOnIncomingIO` display state machines | `display` |
//! | `yaDSKYb1-widgetized.cpp` ctor initial face state | `display::DskyB1::new` |
//! | probe/main glue                  | `drive` (script interpreter mirroring `oracle/b1dsky_probe.cpp`) |
//! | all wx drawing/layout/pixmap code | NOT ported (document-skipped; GUI-only) |

pub mod wire {
    /// `agc_utilities.cpp::FormIoPacket` (lines 90-104), verbatim
    /// semantics: channel 0..0x1ff (u-bit + 8-bit channel), value
    /// 0..0x7fff.
    pub fn form_io_packet(channel: u16, value: u16) -> Option<[u8; 4]> {
        if channel > 0x1ff || value > 0x7fff {
            return None;
        }
        Some([
            (channel >> 3) as u8,
            (0x40 | ((channel << 3) & 0x38) as u16 | ((value >> 12) & 0x07)) as u8,
            (0x80 | ((value >> 6) & 0x3f)) as u8,
            (0xc0 | (value & 0x3f)) as u8,
        ])
    }

    /// `agc_utilities.cpp::ParseIoPacket` (lines 112-131).  Returns
    /// (channel, value, u_bit).  u_bit keeps the `0x20 & Packet[0]`
    /// truthy-int stock semantics as a bool.
    pub fn parse_io_packet(p: [u8; 4]) -> Option<(u16, u16, bool)> {
        if 0x00 != (0xc0 & p[0]) || 0x40 != (0xc0 & p[1]) || 0x80 != (0xc0 & p[2])
            || 0xc0 != (0xc0 & p[3])
        {
            return None;
        }
        let channel = (((p[0] & 0x1f) as u16) << 3) | (((p[1] >> 3) & 7) as u16);
        let value = (((p[1] as u16) << 12) & 0x7000)
            | (((p[2] as u16) << 6) & 0x0fc0)
            | ((p[3] as u16) & 0x003f);
        Some((channel, value, 0x20 & p[0] != 0))
    }
}

pub mod keys {
    use crate::wire::form_io_packet;

    /// The 18 keycode-producing buttons of the Block I DSKY
    /// (`yaDSKYb1.cpp` on_*Button_pressed handlers).  The TEST ALARM
    /// button is a stock no-op (FIXME in stock source); UP TEL SWITCH
    /// toggles a local accept flag, no wire traffic (see
    /// `DskyB1::toggle_uptel`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Key {
        Verb,
        Noun,
        Plus,
        Minus,
        Zero,
        D1,
        D2,
        D3,
        D4,
        D5,
        D6,
        D7,
        D8,
        D9,
        KeyRel,
        Entr,
        Reset,
        Comp,
    }

    impl Key {
        /// Keycode per stock handlers (ch 0o4 data = 0o40 | keycode).
        pub fn keycode(self) -> u16 {
            use Key::*;
            match self {
                Verb => 0o21,
                Noun => 0o37,
                Plus => 0o32,
                Minus => 0o33,
                Zero => 0o20,
                D1 => 0o01,
                D2 => 0o02,
                D3 => 0o03,
                D4 => 0o04,
                D5 => 0o05,
                D6 => 0o06,
                D7 => 0o07,
                D8 => 0o10,
                D9 => 0o11,
                KeyRel => 0o31,
                Entr => 0o34,
                Reset => 0o22,
                Comp => 0o36,
            }
        }

        /// Stock block-1 digit-button quirk: digit `n` maps to keycode
        /// n in OCTAL (button 8 -> 0o10, button 9 -> 0o11), unlike
        /// Block II where 8/9 are 8/9 decimal.
        pub fn digit(n: u8) -> Option<Key> {
            (1..=9).contains(&n).then(|| match n {
                1 => Key::D1, 2 => Key::D2, 3 => Key::D3, 4 => Key::D4,
                5 => Key::D5, 6 => Key::D6, 7 => Key::D7, 8 => Key::D8,
                _ => Key::D9,
            })
        }
    }

    /// `OutputKeycode` (yaDSKYb1.cpp:378-403): one 8-byte frame
    /// [mask 0o404<=0o77][data ch 0o4 = 0o40|keycode], then a second
    /// 8-byte frame with data 0 (key release).  16 bytes total; the
    /// release send only happens if the press send did not report a
    /// broken socket (success path modelled).
    pub fn press_frames(key: Key) -> Vec<u8> {
        let mask = form_io_packet(0o404, 0o77).unwrap();
        let press = form_io_packet(0o4, 0o40 | key.keycode()).unwrap();
        let release = form_io_packet(0o4, 0).unwrap();
        let mut v = Vec::with_capacity(16);
        v.extend_from_slice(&mask);
        v.extend_from_slice(&press);
        v.extend_from_slice(&mask);
        v.extend_from_slice(&release);
        v
    }
}

pub mod display {
    use crate::wire::parse_io_packet;

    // Image tags = the stock pixmap filenames (identity of the bitmap
    // the oracle observes through the fake wx shim).  `--images=` gives
    // bare filenames.
    macro_rules! g {
        ($n:literal) => {
            concat!("7Seg-", $n, "-33x38.jpg")
        };
    }
    const GLYPH_BLANK: &str = g!("0");
    const SIGN_PLUS: &str = "PlusMinus-plus-28x38.jpg";
    const SIGN_MINUS: &str = "PlusMinus-minus-28x38.jpg";
    const SIGN_OFF: &str = "PlusMinus-off-28x38.jpg";

    /// `whatDigit` (yaDSKYb1.cpp:405-446).  Stock has NO minus glyph in
    /// this table: any other selector (incl. 26) falls through to the
    /// blank 7Seg0 image.
    pub fn glyph(sel: u8) -> &'static str {
        match sel {
            3 => g!("3"),
            15 => g!("15"),
            19 => g!("19"),
            21 => g!("21"),
            25 => g!("25"),
            27 => g!("27"),
            28 => g!("28"),
            29 => g!("29"),
            30 => g!("30"),
            31 => g!("31"),
            _ => GLYPH_BLANK,
        }
    }

    /// `setSign` (yaDSKYb1.cpp:448-458).  Block I quirk: selector 3
    /// (both bits latched) shows NEITHER sign (`else -> off`), the
    /// opposite priority of the Block II DSKY ('+' wins there).
    pub fn sign_image(sel: u8) -> &'static str {
        if sel == 2 {
            SIGN_PLUS
        } else if sel == 1 {
            SIGN_MINUS
        } else {
            SIGN_OFF
        }
    }

    /// Full observable display state.  Digit slot order matches the
    /// oracle snapshot: R1D1..R1D5, R2D1..R2D5, R3D1..R3D5, PROG L/R,
    /// NOUN L/R, VERB L/R.
    #[derive(Clone)]
    pub struct DskyB1 {
        pub digits: [String; 21],
        pub signs: [String; 3],
        pub lamps: [String; 5], // ProgAlm Comp KeyRlse TmFail CheckFail
        pub uptl: String,
        pub uptel_switch: String,
        pub official: [String; 4], // V-L V-R N-L N-R ("" until first write)
        pub flashing: bool,
        pub flash_state_lit: bool,
        pub flash_counter: i32,
        pub io_error_count: i32,
        pub up_tel_accept: bool,
        last_received: [u16; 16],
        last_out1: u16,
        sign_bits: [u8; 3],
        // TimerClass::Notify statics
        rx_packet: [u8; 4],
        rx_size: usize,
        pub connected: bool,
    }

    impl DskyB1 {
        /// Stock ctor state (`yaDSKYb1-widgetized.cpp:96-260`): every
        /// digit slot starts at the blank glyph, signs/lamps off,
        /// `flashing=false, flashStateLit=true, flashCounter=0`, and
        /// the SwitchUpTel bitmap-label never set yet (tag "").
        pub fn new() -> Self {
            DskyB1 {
                digits: std::array::from_fn(|_| GLYPH_BLANK.to_string()),
                signs: std::array::from_fn(|_| SIGN_OFF.to_string()),
                lamps: [
                    "ProgAlm-off-63x44.png".into(),
                    "Comp-off-43x37.png".into(),
                    "KeyRlse-off-63x44.png".into(),
                    "TmFail-off-63x44.png".into(),
                    "CheckFail-off-63x44.png".into(),
                ],
                uptl: "Uptl-off-43x37.png".into(),
                uptel_switch: String::new(),
                official: std::array::from_fn(|_| String::new()),
                flashing: false,
                flash_state_lit: true,
                flash_counter: 0,
                io_error_count: 0,
                up_tel_accept: false,
                last_received: [0; 16],
                last_out1: 0,
                sign_bits: [0; 3],
                rx_packet: [0; 4],
                rx_size: 0,
                connected: false,
            }
        }

        /// `on_UpTelButton_pressed` (yaDSKYb1.cpp:270-278): local
        /// toggle, no wire traffic.
        pub fn toggle_uptel(&mut self) {
            self.up_tel_accept = !self.up_tel_accept;
            self.uptel_switch = if self.up_tel_accept {
                "UpTel-accept-20x40.png".into()
            } else {
                "UpTel-block-20x40.png".into()
            };
        }

        /// `TimerClass::ActOnIncomingIO` (yaDSKYb1.cpp:460-646),
        /// verbatim semantics including the stock printf strings.
        pub fn act_on_packet(&mut self, p: [u8; 4], out: &mut String) {
            if 0x40 != (p[1] & 0xc0) || 0x80 != (p[2] & 0xc0) || 0xc0 != (p[3] & 0xc0) {
                out.push_str(&format!(
                    "yaDSKYb1:  illegal packet: {:02X} {:02X} {:02X} {:02X}\n",
                    p[0], p[1], p[2], p[3]
                ));
                self.io_error_count += 1;
                return;
            }
            let (channel, value, ubit) = match parse_io_packet(p) {
                Some(v) => v,
                None => {
                    out.push_str(&format!(
                        "yaDSKYb1:  illegal values: {:02X} {:02X} {:02X} {:02X}\n",
                        p[0], p[1], p[2], p[3]
                    ));
                    self.io_error_count += 1;
                    return;
                }
            };
            if ubit {
                return;
            }
            if channel == 0o11 && (value & 0o37) != (self.last_out1 & 0o37) {
                // OUT1: five latched alarm lamps.
                self.last_out1 = value;
                self.lamps[0] = if value & 0o1 == 0 {
                    "ProgAlm-off-63x44.png".into()
                } else {
                    "ProgAlm-on-63x44.png".into()
                };
                self.lamps[1] = if value & 0o2 == 0 {
                    "Comp-off-43x37.png".into()
                } else {
                    "Comp-on-43x37.png".into()
                };
                self.lamps[2] = if value & 0o4 == 0 {
                    "KeyRlse-off-63x44.png".into()
                } else {
                    "KeyRlse-on-63x44.png".into()
                };
                self.lamps[3] = if value & 0o10 == 0 {
                    "TmFail-off-63x44.png".into()
                } else {
                    "TmFail-on-63x44.png".into()
                };
                self.lamps[4] = if value & 0o20 == 0 {
                    "CheckFail-off-63x44.png".into()
                } else {
                    "CheckFail-on-63x44.png".into()
                };
            } else if channel == 0o10 {
                // OUT0 relay-word digit writes.
                let relayword = ((value >> 11) & 0o17) as usize;
                let received = value & 0o3777;
                let bit11 = (value >> 10) & 1;
                let bits10_6 = ((value >> 5) & 0o37) as u8;
                let bits5_1 = (value & 0o37) as u8;
                if received != self.last_received[relayword] {
                    self.last_received[relayword] = received;
                    let left = glyph(bits10_6).to_string();
                    let right = glyph(bits5_1).to_string();
                    match relayword {
                        0 => {}
                        11 => {
                            //   n/a  MD1  MD2  (program digits)
                            self.digits[15] = left;
                            self.digits[16] = right;
                        }
                        10 => {
                            // FLASH  VD1  VD2
                            self.official[0] = left.clone();
                            self.official[1] = right.clone();
                            self.digits[19] = self.official[0].clone();
                            self.digits[20] = self.official[1].clone();
                            if self.flashing && bit11 == 0 {
                                out.push_str("Turn flashing off.\n");
                                self.flashing = false;
                                self.flash_state_lit = true;
                                self.flash_counter = 0;
                            } else if !self.flashing && bit11 != 0 {
                                out.push_str("Turn flashing on.\n");
                                self.flashing = true;
                                self.flash_state_lit = false;
                                self.flash_counter = 0;
                            }
                        }
                        9 => {
                            //    n/a  ND1  ND2
                            self.official[2] = left.clone();
                            self.official[3] = right.clone();
                            self.digits[17] = self.official[2].clone();
                            self.digits[18] = self.official[3].clone();
                        }
                        8 => {
                            //  UPACT  n/a R1D1
                            self.uptl = if bit11 != 0 {
                                "Uptl-on-43x37.png".into()
                            } else {
                                "Uptl-off-43x37.png".into()
                            };
                            self.digits[0] = right;
                        }
                        7 => {
                            //   +R1S R1D2 R1D3
                            self.digits[1] = left;
                            self.digits[2] = right;
                            self.sign_bits[0] = (self.sign_bits[0] & !2) | (bit11 << 1) as u8;
                            self.signs[0] = sign_image(self.sign_bits[0]).into();
                        }
                        6 => {
                            //   -R1S R1D4 R1D5
                            self.digits[3] = left;
                            self.digits[4] = right;
                            self.sign_bits[0] = (self.sign_bits[0] & !1) | bit11 as u8;
                            self.signs[0] = sign_image(self.sign_bits[0]).into();
                        }
                        5 => {
                            //   +R2S R2D1 R2D2
                            self.digits[5] = left;
                            self.digits[6] = right;
                            self.sign_bits[1] = (self.sign_bits[1] & !2) | (bit11 << 1) as u8;
                            self.signs[1] = sign_image(self.sign_bits[1]).into();
                        }
                        4 => {
                            //   -R2S R2D3 R2D4
                            self.digits[7] = left;
                            self.digits[8] = right;
                            self.sign_bits[1] = (self.sign_bits[1] & !1) | bit11 as u8;
                            self.signs[1] = sign_image(self.sign_bits[1]).into();
                        }
                        3 => {
                            //    n/a R2D5 R3D1
                            self.digits[9] = left;
                            self.digits[10] = right;
                        }
                        2 => {
                            //   +R3S R3D2 R3D3
                            self.digits[11] = left;
                            self.digits[12] = right;
                            self.sign_bits[2] = (self.sign_bits[2] & !2) | (bit11 << 1) as u8;
                            self.signs[2] = sign_image(self.sign_bits[2]).into();
                        }
                        1 => {
                            //   -R3S R3D4 R3D5
                            self.digits[13] = left;
                            self.digits[14] = right;
                            self.sign_bits[2] = (self.sign_bits[2] & !1) | bit11 as u8;
                            self.signs[2] = sign_image(self.sign_bits[2]).into();
                        }
                        _ => {
                            let w = |v: u8| {
                                let s = format!("{:o}", v);
                                if s.len() >= 2 { s } else { format!(" {}", s) }
                            };
                            out.push_str(&format!(
                                "Unused relayword {:05o} ({:02o} {} {} {})\n",
                                received, relayword, bit11,
                                w(bits10_6), w(bits5_1)
                            ));
                        }
                    }
                }
            }
        }

        /// One `TimerClass::Notify()` call (yaDSKYb1.cpp:288-376):
        /// verb/noun flash tick (640 ms / 100 ms interval), then the
        /// connect attempt, then drain `rx` through the stock
        /// byte-assembly loop.  The packet-assembly buffer persists
        /// across calls exactly like the stock `static` locals.
        pub fn tick(&mut self, rx: &[u8], out: &mut String) {
            if self.flashing {
                self.flash_counter += 1;
                if self.flash_counter >= 640 / 100 {
                    self.flash_counter = 0;
                    self.flash_state_lit = !self.flash_state_lit;
                    if self.flash_state_lit {
                        self.digits[19] = GLYPH_BLANK.into();
                        self.digits[20] = GLYPH_BLANK.into();
                        self.digits[17] = GLYPH_BLANK.into();
                        self.digits[18] = GLYPH_BLANK.into();
                    } else {
                        self.digits[19] = self.official[0].clone();
                        self.digits[20] = self.official[1].clone();
                        self.digits[17] = self.official[2].clone();
                        self.digits[18] = self.official[3].clone();
                    }
                }
            }
            if !self.connected {
                // CallSocket -> probe fake fd (always succeeds).
                self.connected = true;
                out.push_str("yaDSKY is connected.\n");
            }
            for &c in rx {
                if 0 == (0xc0 & c) {
                    self.rx_size = 0;
                }
                if self.rx_size != 0 || (0xc0 & c) == 0 {
                    self.rx_packet[self.rx_size] = c;
                    self.rx_size += 1;
                    if self.rx_size >= 4 {
                        let p = self.rx_packet;
                        self.rx_size = 0;
                        self.act_on_packet(p, out);
                    }
                }
            }
        }

        /// Oracle-visible face dump, byte-identical to the probe's
        /// `snap()` line.
        pub fn snapshot(&self) -> String {
            let mut s = String::from("SNAP");
            for d in &self.digits {
                s.push(' ');
                s.push_str(d);
            }
            s.push_str(" |");
            for x in &self.signs {
                s.push(' ');
                s.push_str(x);
            }
            s.push_str(" |");
            for x in &self.lamps {
                s.push(' ');
                s.push_str(x);
            }
            s.push_str(&format!(
                " | {} {} | {} {} {} {} | fl={} lit={} fc={} err={}",
                self.uptl,
                self.uptel_switch,
                self.official[0],
                self.official[1],
                self.official[2],
                self.official[3],
                self.flashing as i32,
                self.flash_state_lit as i32,
                self.flash_counter,
                self.io_error_count
            ));
            s.push('\n');
            s
        }
    }

    impl Default for DskyB1 {
        fn default() -> Self {
            Self::new()
        }
    }
}

/// Script interpreter mirroring `oracle/b1dsky_probe.cpp` op-for-op, so
/// the golden file can be replayed without recompiling the oracle.
/// Ops: `t`, `i HHHHHHHH`, `k NAME` (18 key buttons + `uptel`), `q`.
pub mod drive {
    use crate::display::DskyB1;
    use crate::keys::{press_frames, Key};

    pub fn key_by_name(name: &str) -> Option<Key> {
        Some(match name {
            "verb" => Key::Verb,
            "noun" => Key::Noun,
            "plus" => Key::Plus,
            "minus" => Key::Minus,
            "zero" => Key::Zero,
            "one" => Key::D1,
            "two" => Key::D2,
            "three" => Key::D3,
            "four" => Key::D4,
            "five" => Key::D5,
            "six" => Key::D6,
            "seven" => Key::D7,
            "eight" => Key::D8,
            "nine" => Key::D9,
            "keyrlse" => Key::KeyRel,
            "enter" => Key::Entr,
            "errreset" => Key::Reset,
            "clear" => Key::Comp,
            _ => return None,
        })
    }

    pub fn run_script(script: &str) -> String {
        let mut d = DskyB1::new();
        let mut out = d.snapshot();
        let mut rxq: Vec<u8> = Vec::new();
        for line in script.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("k") => {
                    let name = it.next().unwrap_or("");
                    out.push_str(&format!("K {}\n", name));
                    if name == "uptel" {
                        d.toggle_uptel();
                    } else if let Some(k) = key_by_name(name) {
                        let f = press_frames(k);
                        for chunk in f.chunks(8) {
                            out.push_str("SEND");
                            for b in chunk {
                                out.push_str(&format!(" {:02x}", b));
                            }
                            out.push('\n');
                        }
                    }
                }
                Some("i") => {
                    let hex = it.next().unwrap_or("");
                    let hb = hex.as_bytes();
                    let mut i = 0;
                    while i + 1 < hb.len() {
                        let v = u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
                        rxq.push(v);
                        i += 2;
                    }
                }
                Some("t") => {
                    out.push_str("T\n");
                    let rx = std::mem::take(&mut rxq);
                    d.tick(&rx, &mut out);
                }
                Some("q") | None => {}
                Some(_) => {}
            }
            if line.starts_with('q') {
                break;
            }
            out.push_str(&d.snapshot());
        }
        out
    }
}
