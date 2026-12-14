//! dsky-rs — a Rust DSKY terminal (yaDSKY port).
//!
//! Headless core: yaAGC-protocol packet wire format, keystroke → protocol
//! frames, and the DSKY display state machine. All logic is a literal port
//! of the stock `yaDSKY/src/callbacks.c` (VirtualAGC pinned tree) — see
//! NOTES.md for the C→Rust mapping. Frontends: ASCII dump (`render`) and a
//! std-TCP terminal client (`dsky-cli`).
//!
//! Protocol reference: `FormIoPacket`/`ParseIoPacket` in
//! `yaAGC/agc_utilities.c` (stock). Note the workspace `yaagc-protocol`
//! crate masks byte0 with 0x1F and therefore cannot carry mask-op packets
//! (channel >= 0o400); this crate keeps the full 9-bit channel like stock.

pub mod cfg;
pub mod dsky2;
pub mod downlink;

pub mod wire {
    /// Stock `FormIoPacket` (agc_utilities.c:96): 4-byte packet from a
    /// 9-bit channel (ops: ch | 0o400 = mask-op) and a 15-bit value.
    /// Returns None on the same ranges stock rejects (ch > 0o777, val > 0o77777).
    pub fn form_io_packet(channel: u16, value: u16) -> Option<[u8; 4]> {
        if channel > 0x1ff || value > 0x7fff {
            return None;
        }
        Some([
            (channel >> 3) as u8,
            0x40 | (((channel << 3) & 0x38) as u8) | ((value >> 12) as u8 & 0x07),
            0x80 | ((value >> 6) as u8 & 0x3F),
            0xC0 | (value as u8 & 0x3F),
        ])
    }

    /// Stock `ParseIoPacket` (agc_utilities.c:133): returns
    /// (channel, value, u_bit). Signature check exactly like stock.
    pub fn parse_io_packet(p: [u8; 4]) -> Option<(u16, u16, u8)> {
        if p[0] & 0xc0 != 0x00
            || p[1] & 0xc0 != 0x40
            || p[2] & 0xc0 != 0x80
            || p[3] & 0xc0 != 0xc0
        {
            return None;
        }
        let channel = (((p[0] & 0x1f) as u16) << 3) | (((p[1] >> 3) & 7) as u16);
        let value = (((p[1] as u16) << 12) & 0x7000)
            | (((p[2] as u16) << 6) & 0x0fc0)
            | ((p[3] & 0x3f) as u16);
        Some((channel, value, (p[0] & 0x20) >> 5))
    }
}

pub mod keys {
    use crate::wire::form_io_packet;

    /// DSKY keys as wired in callbacks.c button handlers.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Key {
        Verb,
        Noun,
        Entr,
        Plus,
        Minus,
        KeyRel,
        /// CLR/COMP
        Comp,
        Reset,
        Digit(u8),
        Pro,
    }

    impl Key {
        /// Channel-0o15 keycode per the stock button callbacks.
        /// PRO has no keycode (it rides channel 0o32 via `pro_frames`).
        pub fn keycode(self) -> Option<u16> {
            Some(match self {
                Key::Verb => 17,
                Key::Noun => 31,
                Key::Entr => 28,
                Key::Plus => 26,
                Key::Minus => 27,
                Key::KeyRel => 25,
                Key::Comp => 30,
                Key::Reset => 18,
                Key::Digit(0) => 16,
                Key::Digit(d @ 1..=9) => d as u16,
                Key::Digit(_) => return None,
                Key::Pro => return None,
            })
        }

        /// Inverse of `keycode` (campaign keycodes -> Key).
        pub fn from_keycode(k: u16) -> Option<Key> {
            if k == 16 {
                return Some(Key::Digit(0));
            }
            if (1..=9).contains(&k) {
                return Some(Key::Digit(k as u8));
            }
            Some(match k {
                17 => Key::Verb,
                18 => Key::Reset,
                25 => Key::KeyRel,
                26 => Key::Plus,
                27 => Key::Minus,
                28 => Key::Entr,
                30 => Key::Comp,
                31 => Key::Noun,
                _ => return None,
            })
        }
    }

    /// Key press -> bytes to send yaAGC (`OutputKeycode`, callbacks.c:695).
    /// `test_uplink` mirrors --test-uplink: keycode goes to channel 0o173
    /// with the (K, K<<5 parity-complement, K<<10) repeat encoding instead
    /// of the normal channel-0o15 DSKY write.
    /// Key releases send NOTHING (stock button_release handlers are empty).
    pub fn press_frames(key: Key, test_uplink: bool) -> Vec<u8> {
        if key == Key::Pro {
            return pro_frames(false);
        }
        let kc = key.keycode().unwrap();
        let pkt = if test_uplink {
            let k = kc & 0o37;
            let v = k | ((k << 10) | ((k ^ 0o37) << 5));
            form_io_packet(0o173, v).unwrap()
        } else {
            form_io_packet(0o15, kc).unwrap()
        };
        pkt.to_vec()
    }

    /// PRO press/release -> bytes (`OutputPro`, callbacks.c:725): a
    /// mask-op packet for ch 0o32/bit 0o20000 followed by the data write.
    /// Press is low-polarity (0), release is 0o20000.
    pub fn pro_frames(release: bool) -> Vec<u8> {
        let mask = form_io_packet(0o432, 0o20000).unwrap();
        let data = form_io_packet(0o32, if release { 0o20000 } else { 0 }).unwrap();
        let mut v = mask.to_vec();
        v.extend_from_slice(&data);
        v
    }
}

pub mod display {
    use crate::wire::parse_io_packet;

    /// yaDSKY indicator legend (Ind_t, callbacks.c:133). Row fields only
    /// meaningful when `latched`.
    #[derive(Clone, Copy)]
    pub struct Ind {
        pub name: &'static str,
        pub channel: u16,
        pub bitmask: u16,
        pub polarity: u16,
        pub latched: bool,
        pub row_mask: u16,
        pub row: u16,
        pub state: bool,
    }

    const fn ind(name: &'static str, channel: u16, bitmask: u16, row: bool) -> Ind {
        Ind {
            name,
            channel,
            bitmask,
            polarity: 0,
            latched: row,
            row_mask: if row { 0o74000 } else { 0 },
            row: if row { 0o60000 } else { 0 },
            state: false,
        }
    }

    /// The 14 default legends, verbatim from `Inds[14]`.
    pub fn default_inds() -> [Ind; 14] {
        [
            ind("UPLINK ACTY", 0o11, 0o4, false),
            ind("NO ATT", 0o10, 0o10, true),
            ind("STBY", 0o163, 0o400, false),
            ind("KEY REL", 0o163, 0o20, false),
            ind("OPER ERR", 0o163, 0o100, false),
            ind("PRIO", 0o10, 0o1, true),
            ind("NO DAP", 0o10, 0o2, true),
            ind("TEMP", 0o11, 0o10, false),
            ind("GIMBAL LOCK", 0o10, 0o40, true),
            ind("PROG", 0o10, 0o400, true),
            ind("RESTART", 0o163, 0o200, false),
            ind("TRACKER", 0o10, 0o200, true),
            ind("ALT", 0o10, 0o20, true),
            ind("VEL", 0o10, 0o4, true),
        ]
    }

    /// ch10 CCCCC/DDDDD codes with glyphs. Table shape from
    /// `SevenSegmentFilenames` (NULL slots are invalid codes -> IoError);
    /// glyphs from the pixmap strokes (anchors: 10101='0', 10011='7' per
    /// VirtualAGC docs). Code 0o32 is referenced by stock (minus) but its
    /// bitmap is absent from the pinned pixmaps; rendered as '-'.
    pub fn glyph(code: u8) -> Option<char> {
        Some(match code {
            0 => ' ',
            3 => '1',
            15 => '4',
            19 => '7',
            21 => '0',
            25 => '2',
            27 => '3',
            28 => '6',
            29 => '8',
            30 => '5',
            31 => '9',
            26 => '-', // valid filename in stock table; bitmap absent in pinned tree
            _ => return None,
        })
    }

    /// DSKY face state machine. Feed it every incoming (packet) from the
    /// yaAGC stream, exactly as `ActOnIncomingIO` consumes 4-byte packets.
    pub struct Dsky {
        pub inds: [Ind; 14],
        /// Row-1/2/3 sign latches (2-bit: bit1 = '+', bit0 = '-'),
        /// R1Sign..R3Sign. '+' has display priority.
        sign: [u8; 3],
        /// Digit codes, ordered d1..d5 per row, then MD1..2, VD1..2, ND1..2.
        pub r: [[u8; 5]; 3],
        pub md: [u8; 2],
        pub vd: [u8; 2],
        pub nd: [u8; 2],
        pub vn_flash: bool,
        pub comp_acty: bool,
        pub io_error_count: u32,
        /// Stock `--test-downlink` gate: route ch 013/034/035 writes to
        /// the downlink decoder (callbacks.c:522-524).
        pub test_downlink: bool,
        pub cm_or_lm: i32,
        pub downlink: crate::downlink::Downlink,
    }

    impl Default for Dsky {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Dsky {
        pub fn new() -> Self {
            Dsky {
                inds: default_inds(),
                sign: [0; 3],
                r: [[0; 5]; 3],
                md: [0; 2],
                vd: [0; 2],
                nd: [0; 2],
                vn_flash: false,
                comp_acty: false,
                io_error_count: 0,
                test_downlink: false,
                cm_or_lm: 0,
                downlink: crate::downlink::Downlink::new(),
            }
        }

        /// Apply a parsed .ini lamp configuration (`--cfg CM.ini` etc).
        /// Stock writes Channel/Bitmask/Polarity/Latched/RowMask/Row
        /// straight into `Inds[]`; names (render labels) are kept.
        pub fn apply_cfg(&mut self, cfg: &crate::cfg::Cfg) {
            for (i, ind) in self.inds.iter_mut().enumerate() {
                let c = &cfg.inds[i];
                ind.channel = c.channel as u16;
                ind.bitmask = c.bitmask as u16;
                ind.polarity = c.polarity as u16;
                ind.latched = c.latched;
                ind.row_mask = c.row_mask as u16;
                ind.row = c.row as u16;
            }
            self.cm_or_lm = cfg.cm_or_lm;
        }

        /// Consume raw stream bytes; applies every signature-valid packet
        /// (stock Pulse() resyncs on 00-prefixed bytes; our framing assumes
        /// aligned 4-byte packets, which the stock DSKY also requires to
        /// render). Returns number of packets applied.
        pub fn feed(&mut self, bytes: &[u8]) -> usize {
            let mut n = 0;
            for chunk in bytes.chunks_exact(4) {
                if let Some((ch, val, _u)) = parse_io_packet(chunk.try_into().unwrap()) {
                    self.act_on_io(ch, val);
                    n += 1;
                }
            }
            n
        }

        /// Literal port of `ActOnIncomingIO` (callbacks.c:320).
        pub fn act_on_io(&mut self, channel: u16, value: u16) {
            // Indicator lights first (callbacks.c:338-360).
            for i in self.inds.iter_mut() {
                if i.channel == channel
                    && (!i.latched || (value & i.row_mask) == i.row)
                {
                    let new = ((value ^ i.polarity) & i.bitmask) != 0;
                    // stock: State = Bitmask & (Value ^ Polarity); compare
                    // happens before assignment.
                    if i.state != new {
                        i.state = new;
                    }
                }
            }

            if channel == 0o10 {
                // 7-segment dispatch on AAAA (callbacks.c:369).
                let mut err = false;
                match value & 0x7800 {
                    0x5800 => self.set_pair2(value, Target::Md, &mut err),
                    0x5000 => self.set_pair2(value, Target::Vd, &mut err),
                    0x4800 => self.set_pair2(value, Target::Nd, &mut err),
                    0x4000 => {
                        // AAAA=8: R1 digit1 only (right field).
                        let c = (value & 0x1f) as u8;
                        if glyph(c).is_none() {
                            err = true;
                        } else {
                            self.r[0][0] = c;
                        }
                    }
                    0x3800 => self.row_pair(0, value, 2, 1, 2, &mut err),
                    0x3000 => self.row_pair(0, value, 1, 3, 4, &mut err),
                    0x2800 => self.row_pair(1, value, 2, 0, 1, &mut err),
                    0x2000 => self.row_pair(1, value, 1, 2, 3, &mut err),
                    0x1800 => {
                        // R2 digit5 / R3 digit1, no sign.
                        self.set_l53_1(value, &mut err);
                    }
                    0x1000 => self.row_pair(2, value, 2, 1, 2, &mut err),
                    0x0800 => self.row_pair(2, value, 1, 3, 4, &mut err),
                    _ => err = true,
                }
                if err {
                    self.io_error_count += 1;
                }
            } else if channel == 0o11 {
                // COMP ACTY = bit 2 (callbacks.c:495-503).
                self.comp_acty = (value & 2) != 0;
            } else if channel == 0o163 {
                // VN flash latch (callbacks.c:505-521): flash blanks V/N
                // digits without touching the stored values.
                self.vn_flash = (value & 0o40) != 0;
            }
            // --test-downlink hook (callbacks.c:522-524), at the very
            // end of ActOnIncomingIO like stock.
            if self.test_downlink && matches!(channel, 0o13 | 0o34 | 0o35) {
                let cm = self.cm_or_lm;
                self.downlink.decode(channel, value, cm);
            }
        }

        fn set_digit(cell: &mut u8, value: u16, right: bool) -> bool {
            let c = if right {
                (value & 0x1f) as u8
            } else {
                ((value >> 5) & 0x1f) as u8
            };
            if glyph(c).is_none() {
                false
            } else {
                *cell = c;
                true
            }
        }

        /// rows (0,1,2): sign latch bit + digit indices left/right.
        fn row_pair(&mut self, row: usize, value: u16, bit: u8, li: usize, ri: usize, err: &mut bool) {
            if (value & 0x400) != 0 {
                self.sign[row] |= 1 << (bit - 1);
            } else {
                self.sign[row] &= !(1 << (bit - 1));
            }
            if !Self::set_digit(&mut self.r[row][li], value, false) {
                *err = true;
                return; // stock goto Error skips the right digit
            }
            if !Self::set_digit(&mut self.r[row][ri], value, true) {
                *err = true;
            }
        }

        fn set_l53_1(&mut self, value: u16, err: &mut bool) {
            if !Self::set_digit(&mut self.r[1][4], value, false) {
                *err = true;
                return;
            }
            if !Self::set_digit(&mut self.r[2][0], value, true) {
                *err = true;
            }
        }

        fn set_pair2(&mut self, value: u16, t: Target, err: &mut bool) {
            // Stock order: left digit applied first; an invalid left skips
            // the right one (goto Error).
            let l = ((value >> 5) & 0x1f) as u8;
            let r = (value & 0x1f) as u8;
            let l_ok = glyph(l).is_some();
            let r_ok = glyph(r).is_some();
            let a: &mut [u8; 2] = match t {
                Target::Md => &mut self.md,
                Target::Vd => &mut self.vd,
                Target::Nd => &mut self.nd,
            };
            if !l_ok {
                *err = true;
                return;
            }
            a[0] = l;
            if !r_ok {
                *err = true;
            } else {
                a[1] = r;
            }
        }

        pub fn sign_char(&self, row: usize) -> char {
            if self.sign[row] & 2 != 0 {
                '+'
            } else if self.sign[row] & 1 != 0 {
                '-'
            } else {
                ' '
            }
        }

        pub fn lit_lamps(&self) -> Vec<&'static str> {
            self.inds
                .iter()
                .filter(|i| i.state)
                .map(|i| i.name)
                .collect()
        }
    }

    enum Target {
        Md,
        Vd,
        Nd,
    }
}

pub mod render {
    //! ASCII dump of the DSKY face — the testable headless renderer.
    use crate::display::{glyph, Dsky};

    fn digits(row: &[u8; 5]) -> String {
        row.iter().map(|c| glyph(*c).unwrap_or(' ')).collect()
    }

    /// Fixed-shape dump: VERB/NOUN/OPCODE line, three register rows, lamps.
    /// V/N blanked while ch163 flash bit set (stock VN-flash behavior).
    pub fn dump(d: &Dsky) -> String {
        let mut s = String::new();
        let (v, n) = if d.vn_flash {
            ("  ".to_string(), "  ".to_string())
        } else {
            // single digit pair, right-aligned to 2 chars
            (
                format!("{: >2}", d.vd.iter().map(|c| glyph(*c).unwrap_or(' ')).collect::<String>()),
                format!("{: >2}", d.nd.iter().map(|c| glyph(*c).unwrap_or(' ')).collect::<String>()),
            )
        };
        let op = d.md.iter().map(|c| glyph(*c).unwrap_or(' ')).collect::<String>();
        s.push_str(&format!("VERB {v}  NOUN {n}  OPCODE {op}\n"));
        for r in 0..3 {
            s.push_str(&format!("R{} {}{}\n", r + 1, d.sign_char(r), digits(&d.r[r])));
        }
        s.push_str("LAMPS");
        if d.comp_acty {
            s.push_str(" COMPACTY");
        }
        for l in d.lit_lamps() {
            s.push(' ');
            s.push_str(l);
        }
        s.push('\n');
        s
    }
}

