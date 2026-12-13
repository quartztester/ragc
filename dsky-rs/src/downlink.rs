//! Digital downlink decode — literal port of the `DecodeDigitalDownlink`
//! protocol state machines and the Sclear/Swrite screen-buffer output
//! layer from stock `yaAGC/DecodeDigitalDownlink.c` (pinned HEAD).
//!
//! Scope note: the TSV-driven field-spec layer (`dddConfigure` +
//! `PrintDownlinkList`/`PrintField` + ddd-*.tsv) is NOT ported — stock
//! yaDSKY never calls `dddConfigure`, so `numDownlists` stays 0 and every
//! completed list takes the "Unknown list type" / erasable-dump / abort
//! paths this module implements. `Early1`'s print-through-spec path is a
//! no-op here (see NOTES). Differential oracle: `oracle/ddd_oracle.c`
//! links the real stock `DecodeDigitalDownlink.c`; goldens in
//! `tests/golden_dlg/`.

pub const MAX_DOWNLINK_LIST: usize = 400;
/// Stock `DEFAULT_SHEIGHT` / `DEFAULT_SWIDTH` (agc_engine.h:301-311).
const SHEIGHT: usize = 52;
const SWIDTH: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocol {
    /// No dddConfigure: DecodeDigitalDownlink is silent (stock default).
    None,
    Early1,
    Late1,
    Early2,
    MidLate2,
}

pub struct Downlink {
    pub protocol: Protocol,
    buf: Vec<i32>,
    count: i32,
    expected: i32,
    zero: i32,
    wob: bool,
    // MidOrLate2 statics
    any: bool,
    // Late1/Early2 statics. Early2's `pending` is a zero-initialised
    // static in C; Late1/Early1 use -1 as "no pending word".
    pending: i32,
    marks: Vec<i32>,
    grid: Vec<Vec<u8>>,
    out: Vec<u8>,
}

impl Default for Downlink {
    fn default() -> Self {
        Self::new()
    }
}

impl Downlink {
    pub fn new() -> Downlink {
        Downlink {
            protocol: Protocol::None,
            buf: vec![0; MAX_DOWNLINK_LIST],
            count: 0,
            expected: 0,
            zero: -1,
            wob: false,
            any: false,
            pending: -1,
            marks: Vec::new(),
            grid: Vec::new(),
            out: Vec::new(),
        }
    }

    /// Feed one AGC output-channel write. `cm_or_lm` matches the stock
    /// third argument (unused by the default-config paths).
    pub fn decode(&mut self, channel: u16, value: u16, cm_or_lm: i32) {
        match self.protocol {
            Protocol::Early1 => self.decode_early1(channel, value, cm_or_lm),
            Protocol::Late1 => self.decode_late1(channel, value, cm_or_lm),
            Protocol::Early2 => self.decode_early2(channel, value, cm_or_lm),
            Protocol::MidLate2 => self.decode_mid_or_late2(channel, value, cm_or_lm),
            Protocol::None => {}
        }
    }

    /// Bytes a stock terminal would have shown (ANSI home + padded rows,
    /// as `SwriteDefault` puts them). Caller clears.
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    /// DownlinkListBuffer view. Stock exposes this array to
    /// `PrintDownlinkList`; with no TSV specs registered its contents
    /// beyond `buf[0]` are never printed, so buffer-state semantics
    /// (e.g. Late1 mark backfill slots) are pinned against the C source
    /// through this probe instead.
    pub fn word(&self, idx: usize) -> i32 {
        self.buf[idx]
    }

    // ---- screen buffer (Sclear/Swrite/SwriteDefault) ----

    fn sclear(&mut self) {
        self.grid = vec![vec![b' '; SWIDTH]; SHEIGHT];
    }

    fn put(&mut self, row: usize, col: usize, s: &str) {
        // sprintf into Sbuffer[row][col]; rows are pre-blanked, writes
        // beyond SWIDTH are C buffer overflow — clip (ponytail: clip
        // rather than UB; stock max col touched by live paths is 40).
        let r = &mut self.grid[row];
        for (i, b) in s.bytes().enumerate() {
            if col + i < SWIDTH {
                r[col + i] = b;
            }
        }
    }

    fn swrite(&mut self) {
        // Swrite: NUL->space already (grid pre-blanked), truncate at
        // Swidth, then SwriteDefault: ANSI home + puts each row.
        self.out.extend_from_slice(b"\x1b[0;0H");
        for row in &self.grid {
            self.out.extend_from_slice(row);
            self.out.push(b'\n');
        }
    }

    fn unknown_list(&mut self, id: i32) {
        self.sclear();
        self.put(0, 0, &format!("Unknown list type ({:05o}) downlinked.", id));
        self.swrite();
    }

    // ---- DecodeMidOrLate2 ----

    fn decode_mid_or_late2(&mut self, channel: u16, value: u16, _cm_or_lm: i32) {
        match channel {
            0o13 => {
                self.wob = (value & 0o100) != 0;
                return;
            }
            0o34 => {
                if self.count & 1 != 0 {
                    return self.abort_list();
                }
                if self.count == 0 {
                    if self.wob {
                        return self.abort_list();
                    }
                    self.interpret_id(value);
                } else if !self.wob && self.count != self.zero {
                    // Stock: `count = 0; goto Retry;` — discard the
                    // stale list and reinterpret Value as the ID.
                    self.count = 0;
                    self.interpret_id(value);
                }
            }
            0o35 => {
                if self.count & 1 == 0 {
                    return self.abort_list();
                }
                if self.count == 1 {
                    if value != 0o77340 && value != 0o437 {
                        return self.abort_list();
                    }
                    if self.wob {
                        return self.abort_list();
                    }
                } else if !self.wob && self.count != self.zero + 1 {
                    return self.abort_list();
                }
            }
            _ => return,
        }
        if (self.count as usize) < MAX_DOWNLINK_LIST {
            self.buf[self.count as usize] = value as i32;
            self.count += 1;
        }
        if self.count >= self.expected {
            match self.buf[0] {
                0o1776 => self.decode_erasable_dump("LM erasable dump downlinked."),
                0o1777 => self.decode_erasable_dump("CM erasable dump downlinked."),
                id => self.unknown_list(id),
            }
            self.any = true;
            self.count = 0;
        }
    }

    /// Stock "Retry:" ID interpretation for a ch-034 list-start word.
    fn interpret_id(&mut self, value: u16) {
        self.zero = 100;
        if value == 0o1776 || value == 0o1777 {
            // LM / CM erasable dump.
            self.expected = 260;
            self.zero = -1;
        } else {
            self.expected = 200;
        }
    }

    fn abort_list(&mut self) {
        if self.any && self.count != 0 {
            self.sclear();
            self.put(
                0,
                0,
                &format!(
                    "Downlink list of type 0{:o} aborted at word-count {}",
                    self.buf[0], self.count
                ),
            );
            self.swrite();
            self.any = false;
        }
        self.count = 0;
    }

    // ---- DecodeErasableDump ----

    fn decode_erasable_dump(&mut self, title: &str) {
        let b = self.buf.clone();
        self.sclear();
        self.grid[0][..title.len()].copy_from_slice(title.as_bytes());
        let line2 = format!(
            "ID={:05o}  SYNC={:05o}  PASS={:o}  EBANK={:o}  TIME1={:05o}",
            b[0],
            b[1],
            (b[2] >> 11) & 1,
            (b[2] >> 8) & 7,
            b[3]
        );
        let (mut row, mut col) = (2usize, 0usize);
        let mut j = 0usize;
        for i in 1..=128usize {
            if i & 3 == 1 {
                self.put(row, col, &format!("{:03o}:", j));
                col += 4;
            }
            self.put(
                row,
                col,
                &format!(" {:05o} {:05o}", b[j + 4], b[j + 5]),
            );
            col += 12;
            if i & 3 == 0 {
                row += 1;
                col = 0;
            }
            j += 2;
        }
        self.grid[1].copy_from_slice(&pad(&line2, SWIDTH));
        self.swrite();
    }

    // ---- DecodeEarly2 ----

    fn decode_early2(&mut self, channel: u16, value: u16, _cm_or_lm: i32) {
        if channel == 0o34 || channel == 0o35 {
            if (self.count as usize) < MAX_DOWNLINK_LIST {
                self.buf[self.count as usize] = value as i32;
            }
            self.count += 1;
        } else if channel == 0o13 {
            self.wob = (value & 0o100) != 0;
            if !self.wob {
                if self.count == 0 {
                    return;
                }
                self.count -= 1;
                self.pending = self.buf[self.count as usize];
                let id = self.buf[0];
                self.unknown_list(id);
                self.buf[0] = self.pending;
                self.count = 1;
            }
        }
    }

    // ---- DecodeLate1 ----

    fn decode_late1(&mut self, channel: u16, value: u16, _cm_or_lm: i32) {
        if channel == 0o11 {
            if self.pending == -1 {
                return;
            }
            let word_order = (value & 0o400) != 0;
            let pending = self.pending;
            if word_order
                && pending != 0o74000
                && (pending & 0o74000) == 0o74000
            {
                self.marks.push(pending);
                self.pending = -1;
                return;
            }
            while !self.marks.is_empty()
                && matches!(self.count, 48 | 49 | 50 | 97 | 98 | 99)
            {
                let m = self.marks.remove(0);
                if (self.count as usize) < MAX_DOWNLINK_LIST {
                    self.buf[self.count as usize] = m;
                }
                self.count += 1;
            }
            if !word_order || pending == 0o74000 {
                if (self.count as usize) < MAX_DOWNLINK_LIST {
                    self.buf[self.count as usize] = pending;
                }
                self.count += 1;
            } else {
                let id = self.buf[0];
                self.unknown_list(id);
                self.buf[0] = pending;
                self.count = 1;
                self.marks.clear();
            }
            self.pending = -1;
        } else if channel == 0o14 {
            self.pending = value as i32;
        }
    }

    // ---- DecodeEarly1 ----
    // State machine ported; the list-print at end-of-list goes through
    // the unported zero-spec PrintDownlinkList in stock (blank title +
    // one "None"/octal field). Kept silent here — see NOTES.

    fn decode_early1(&mut self, channel: u16, value: u16, _cm_or_lm: i32) {
        if channel == 0o11 && self.pending != -1 {
            let pending = self.pending;
            let word_order = (value & 0o400) != 0;
            if word_order {
                self.push(pending);
            } else if (pending & 0o74000) != 0 {
                if self.marks.len() < 31 {
                    self.marks.push(pending); // relay word
                }
            } else if (pending & 0o76000) == 0o2000 {
                if self.marks.len() < 31 {
                    self.marks.push(pending); // character-indicator word
                }
            } else {
                self.push(pending); // index word
                if pending == 0 {
                    // End of downlist: reverse buffer, append marks.
                    let mut i = 0usize;
                    let mut j = (self.count - 1) as usize;
                    while i < j {
                        self.buf.swap(i, j);
                        i += 1;
                        j -= 1;
                    }
                    let marks = std::mem::take(&mut self.marks);
                    for m in marks {
                        self.push(m);
                    }
                    // Stock prints via the zero spec; no-op in this port.
                    for slot in self.buf.iter_mut() {
                        *slot = -1;
                    }
                    self.count = 0;
                }
            }
            self.pending = -1;
        } else if channel == 0o14 {
            self.pending = value as i32;
        }
    }

    fn push(&mut self, v: i32) {
        if (self.count as usize) < MAX_DOWNLINK_LIST {
            self.buf[self.count as usize] = v;
        }
        self.count += 1;
    }
}

fn pad(s: &str, width: usize) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.resize(width, b' ');
    v
}
