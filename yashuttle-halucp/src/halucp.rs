//! Rust port of halucp.c's deterministic UCP trap core. Translated
//! line-by-line from oracle/stock/halucp.c; every stock quirk (and the
//! comments justifying it) is documented in NOTES.md. Callbacks become
//! an event Vec (Out/Err/InReq) drained by the caller — same call order
//! as the C callbacks fire.
//!
//! Excluded by design (scheduler/timer/symboltier — see NOTES.md):
//! halucp_init_from_symbols, the SCHEDULE/WAIT/CANCEL/TERMINATE/
//! RESERVE/RELEASE SVC dispatch family, RUNTIME-family CLOCKTIME/DATE
//! (wall clock), PRIO. Those SVC codes fall through to the same
//! "unrecognized, passing to real interrupt" false return the stock
//! code reaches for any unmatched code; the goldens never exercise them.

use crate::cpu::MiniCpu;
use crate::ebcdic::{ASCII_TO_EBCDIC, EBCDIC_TO_ASCII};
use crate::floatibm::FloatIbm;

pub const MAX_CHANNEL: usize = 256;

/// halucp.c's three caller-supplied callbacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HalEvent {
    /// outputCallback(ctx, text, channel)
    Out { ch: i32, text: Vec<u8> },
    /// inputCallback(ctx, channel, iocode)
    InReq { ch: i32, iocode: i32 },
    /// errorCallback / hal_report_error(ctx, msg)
    Err { msg: Vec<u8> },
}

#[derive(Debug, Clone, Copy, Default)]
struct DeferredPos {
    present: bool,
    down_lines: i32,
    to_col: i32,
}

/// halucp.c's IgnoreEventAction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IgnoreEventAction {
    None,
    Signal,
    Set,
    Reset,
}

#[derive(Debug)]
pub struct HalUcp {
    pub cpu: MiniCpu,

    pub has_trap_addrs: bool,
    pub outrap: u32,
    pub intrap: u32,
    pub cntrap: u32,
    pub iocode_addr: u32,
    pub iobuf_addr: u32,

    pub waiting_for_input: bool,
    pub has_pending_iocode: bool,
    pub pending_iocode: i32,

    pub events: Vec<HalEvent>,

    pub trap_svc_error: bool,
    pub svc_enabled: bool,
    pub svc_trapped: bool,
    pub active: bool,
    pub skip_trap: bool,
    pub halted_on_unhandled_eof: bool,

    pub last_err_group: i32,
    pub last_err_num: i32,
    pub send_error_pending: bool,

    pub iobuf_ascii: bool,
    pub channel: i32,

    pub channel_mode: [u8; MAX_CHANNEL],

    input_buffer: Vec<u8>,
    input_column: usize,
    pub read_terminated: bool,

    in_read_ioinit: bool,
    read_skip_pending: i32,
    read_column_pending: i32,
    read_positioning_applied: bool,
    read_skip_applied: bool,
    read_all_statement: bool,

    pub format_num_blanks: i32,
    pub verbose: bool,

    pub line_width: i32,
    pub lines_per_page: i32,

    has_written_before: [bool; MAX_CHANNEL],
    ever_emitted_field: [bool; MAX_CHANNEL],
    first_field: [bool; MAX_CHANNEL],
    pub column: [i32; MAX_CHANNEL],
    pub line_number: [i32; MAX_CHANNEL],
    deferred: [DeferredPos; MAX_CHANNEL],
    suppress_next_sep: [bool; MAX_CHANNEL],
    suppress_next_advance: [bool; MAX_CHANNEL],

    line_buf: Vec<Vec<u8>>,
    positioned: [bool; MAX_CHANNEL],
}

/// halucp.c's svc_error_group_name (HAL_S_LIBRARY_ERROR_GROUP = 4).
pub fn svc_error_group_name(err_group: i32) -> String {
    if err_group == 4 {
        "RUNTIME".to_string()
    } else {
        format!("GROUP {}", err_group)
    }
}

/// halucp.c's svc_error_message — group-4 table verbatim (entry 22's
/// text was already fixed upstream; see NOTES.md), non-4 groups get the
/// "USER-DEFINED ERROR" text, unknown numbers "ERROR %d".
pub fn svc_error_message(err_group: i32, err_num: i32) -> String {
    if err_group != 4 {
        return "USER-DEFINED ERROR".to_string();
    }
    match err_num {
        4 => "EXPONENTIATION OF ZERO TO POWER < = 0",
        5 => "SQRT HAS ARGUMENT < 0 ",
        6 => "EXP FUNCTION HAS ARGUMENT > 174.673",
        7 => "LOG FUNCTION (NATURAL LOG) HAS ARGUMENT < = 0",
        8 => "TSIN OR COS FUNCTION HAS |ARGUMENT| > ~2**18\u{3a0} (823,296)",
        9 => "SINH OR COSH FUNCTION HAS ARGUMENT > 175,366",
        10 => "ARCSIN OR ARCCOS FUNCTION HAS \u{2f90}ARGUMENT\u{2f90} > 1",
        11 => "TAN FUNCTION HAS |ARGUMENT| > ~2**18\u{3a0} (823,549.625) (SP) OR ~2**50\u{3a0} (3.537 X 10**15) (DP)",
        12 => "TAN FUNCTION TOO CLOSE TO SINGULARITY",
        14 => "NO RETURN STATEMENT IN FUNCTION",
        15 => "SCALAR TOO LARGE FOR INTEGER CONVERSION",
        16 => "DIVISION BY ZERO IN REMAINDER",
        17 => "ILLEGAL CHARACTER SUBSCRIPT",
        18 => "BAD LENGTH IN LJUST OR RJUST",
        19 => "MOD DOMAIN ERROR ",
        20 => "CHARACTER TO SCALAR CONVERSION",
        22 => "CHARACTER TO INTEGER CONVERSION",
        24 => "NEGATIVE BASE IN EXPONENTIATION",
        25 => "VECTOR/MATRIX DIVISION BY ZERO",
        27 => "ARGUMENT OF INVERSE IS A SINGULAR MATRIX",
        28 => "ARGUMENT OF UNIT FUNCTION IS NULL VECTOR",
        29 => "ILLEGAL BIT STRING ",
        30 => "ILLEGAL SUBBIT SUBSCRIPT ",
        31 => "BIT@OCT - INVALID CHARACTER",
        32 => "BIT@HEX - INVALID CHARACTER",
        33 => "MOD RELATIVE MAGNITUDE ERROR",
        50 => "ERROR IN HAL/S SOURCE ",
        59 => "ARCCOSH FUNCTION HAS ARGUMENT <1",
        60 => "ARCTANH FUNCTION HAS \u{2f90}ARGUMENT\u{2f90} >= 1",
        62 => "ARCTAN2 ARGUMENTS ARE ZERO",
        _ => return format!("ERROR {}", err_num),
    }
    .to_string()
}

impl Default for HalUcp {
    fn default() -> Self {
        Self::new(4096)
    }
}

impl HalUcp {
    /// halucp_init (word_count mirrors the oracle probe's 4096-word MCM).
    pub fn new(word_count: usize) -> Self {
        HalUcp {
            cpu: MiniCpu::new(word_count),
            has_trap_addrs: false,
            outrap: 0,
            intrap: 0,
            cntrap: 0,
            iocode_addr: 0,
            iobuf_addr: 0,
            waiting_for_input: false,
            has_pending_iocode: false,
            pending_iocode: 0,
            events: Vec::new(),
            trap_svc_error: true,
            svc_enabled: true,
            svc_trapped: false,
            active: false,
            skip_trap: false,
            halted_on_unhandled_eof: false,
            last_err_group: 0,
            last_err_num: 0,
            send_error_pending: false,
            iobuf_ascii: false,
            channel: 0,
            channel_mode: [0; MAX_CHANNEL],
            input_buffer: Vec::new(),
            input_column: 1,
            read_terminated: false,
            in_read_ioinit: false,
            read_skip_pending: -1,
            read_column_pending: -1,
            read_positioning_applied: false,
            read_skip_applied: false,
            read_all_statement: false,
            format_num_blanks: 5,
            verbose: false,
            line_width: -1,
            lines_per_page: 66,
            has_written_before: [false; MAX_CHANNEL],
            ever_emitted_field: [false; MAX_CHANNEL],
            first_field: [false; MAX_CHANNEL],
            column: [1; MAX_CHANNEL],
            line_number: [1; MAX_CHANNEL],
            deferred: [DeferredPos::default(); MAX_CHANNEL],
            suppress_next_sep: [false; MAX_CHANNEL],
            suppress_next_advance: [false; MAX_CHANNEL],
            line_buf: vec![Vec::new(); MAX_CHANNEL],
            positioned: [false; MAX_CHANNEL],
        }
    }

    // ---- callback shims (hal_report_error / halucp_* callbacks) ----

    fn report_error(&mut self, msg: Vec<u8>) {
        // Stock falls back to fprintf(stderr) with no errorCallback;
        // this port's "callback" is always wired (probe/Rust both).
        self.events.push(HalEvent::Err { msg });
    }

    fn emit_out(&mut self, ch: i32, text: Vec<u8>) {
        self.events.push(HalEvent::Out { ch, text });
    }

    // ---- trap-address gating (halucp_is_trap_addr) ----

    pub fn is_trap_addr(&mut self, nia: u32) -> bool {
        if !self.has_trap_addrs {
            return false;
        }
        if self.skip_trap {
            self.skip_trap = false;
            return false;
        }
        nia == self.outrap || nia == self.intrap || nia == self.cntrap
    }

    // ---- channel mode ----

    pub fn get_channel_mode(&self, ch: i32) -> &'static str {
        if ch < 0 || ch as usize >= MAX_CHANNEL {
            return "paged";
        }
        if self.channel_mode[ch as usize] == 2 {
            "unpaged"
        } else {
            "paged"
        }
    }

    pub fn set_channel_mode(&mut self, ch: i32, mode: &str) {
        if ch < 0 || ch as usize >= MAX_CHANNEL {
            return;
        }
        self.channel_mode[ch as usize] = if mode == "unpaged" { 2 } else { 1 };
    }

    pub fn is_paged(&self, ch: i32) -> bool {
        self.get_channel_mode(ch) == "paged"
    }

    fn effective_line_width(&self, ch: i32) -> i32 {
        if self.line_width >= 0 {
            self.line_width
        } else if self.is_paged(ch) {
            132
        } else {
            80
        }
    }

    // ---- field formatting (format_integer / format_scalar) ----

    fn format_integer(val: i64) -> Vec<u8> {
        let digits = format!("{}", val);
        if digits.len() < 11 {
            let mut out = vec![b' '; 11 - digits.len()];
            out.extend_from_slice(digits.as_bytes());
            out
        } else {
            digits.into_bytes()
        }
    }

    /// C printf "%.*f" — glibc and Rust both round the exact binary
    /// value to nearest; goldens pin the shared fixtures.
    fn fixed_f(v: f64, digits: usize) -> String {
        format!("{:.*}", digits, v)
    }

    fn format_scalar(ibm: &FloatIbm, frac_digits: usize, total_width: usize) -> Vec<u8> {
        let v = ibm.to_float();
        if v == 0.0 {
            return format!("{:<width$}", " 0.0", width = total_width).into_bytes();
        }
        let sign: u8 = if v < 0.0 { b'-' } else { b' ' };
        let av = v.abs();
        let mut exp = av.log10().floor() as i32;
        let mut mantissa = av / 10f64.powi(exp);
        if mantissa >= 10.0 {
            mantissa /= 10.0;
            exp += 1;
        } else if mantissa < 1.0 && mantissa > 0.0 {
            mantissa *= 10.0;
            exp -= 1;
        }
        let mut mantissa_str = Self::fixed_f(mantissa, frac_digits);
        let dot = mantissa_str.find('.');
        let ok = matches!(dot, Some(d) if d == 1);
        if !ok {
            mantissa /= 10.0;
            exp += 1;
            mantissa_str = Self::fixed_f(mantissa, frac_digits);
        }
        let exp_sign = if exp >= 0 { b'+' } else { b'-' };
        let abs_exp = exp.abs();
        let mut out = Vec::new();
        out.push(sign);
        out.extend_from_slice(mantissa_str.as_bytes());
        out.push(b'E');
        out.push(exp_sign);
        out.extend_from_slice(format!("{:02}", abs_exp).as_bytes());
        out
    }

    // ---- output positioning (hal_newline / buf_write_at / emit_field) ----

    /// hal_newline: flush lineBuf through outputCallback + "\n", page
    /// turn for paged channels past linesPerPage.
    fn hal_newline(&mut self, ch: usize) {
        if self.line_buf[ch].len() > 0 {
            let text = std::mem::take(&mut self.line_buf[ch]);
            self.emit_out(ch as i32, text);
        }
        self.emit_out(ch as i32, vec![b'\n']);
        self.line_buf[ch].clear();
        self.line_number[ch] += 1;
        self.column[ch] = 1;
        if self.is_paged(ch as i32) && self.line_number[ch] > self.lines_per_page {
            self.emit_out(ch as i32, vec![0x0cu8]);
            self.line_number[ch] = 1;
        }
    }

    /// halucp_flush_channel — external callers move a channel to a
    /// fresh line (flushes any buffered partial line first).
    pub fn flush_channel(&mut self, ch: i32) {
        if ch < 0 || ch as usize >= MAX_CHANNEL {
            return;
        }
        let ch = ch as usize;
        self.hal_newline(ch);
    }

    /// halucp_flush_all_pending — every channel with unflushed content.
    pub fn flush_all_pending(&mut self) {
        for ch in 0..MAX_CHANNEL {
            if !self.line_buf[ch].is_empty() {
                self.hal_newline(ch);
            }
        }
    }

    /// halucp_notify_interactive_input
    pub fn notify_interactive_input(&mut self, ch: i32) {
        if ch < 0 || ch as usize >= MAX_CHANNEL {
            return;
        }
        self.column[ch as usize] = 1;
        self.suppress_next_advance[ch as usize] = true;
    }

    /// buf_write_at: write into lineBuf at 1-based col, space-padding
    /// gaps, overstrike-not-replace beyond (see stock comment).
    fn buf_write_at(&mut self, ch: usize, col: i32, text: &[u8]) {
        let start = (col - 1) as usize;
        let need = start + text.len();
        let lb = &mut self.line_buf[ch];
        if start > lb.len() {
            lb.resize(start, b' ');
        }
        if !text.is_empty() {
            if lb.len() < need {
                lb.resize(need, b' ');
            }
            lb[start..start + text.len()].copy_from_slice(text);
        }
        if lb.len() < need {
            lb.resize(need, b' ');
        }
    }

    fn flush_positioning(&mut self, ch: usize) {
        if !self.deferred[ch].present {
            return;
        }
        let pos = self.deferred[ch];
        self.deferred[ch].present = false;
        for _ in 0..pos.down_lines {
            self.hal_newline(ch);
        }
        self.ever_emitted_field[ch] = true;
        self.column[ch] = pos.to_col;
    }

    fn emit_field(&mut self, field_text: &[u8], is_char: bool) {
        // shortcut: fixtures keep device numbers < 256 like real HAL/S;
        // stock C indexes [256] arrays directly (UB outside that).
        let ch = (self.channel as usize) % MAX_CHANNEL;
        self.flush_positioning(ch);
        let line_width = self.effective_line_width(ch as i32);

        let need_sep = !self.first_field[ch] && !self.suppress_next_sep[ch];
        self.suppress_next_sep[ch] = false;
        let sep_len = if need_sep { self.format_num_blanks } else { 0 };
        let field_len = field_text.len() as i32;

        if !is_char {
            if self.column[ch] + sep_len + field_len - 1 > line_width {
                self.hal_newline(ch);
                self.buf_write_at(ch, self.column[ch], field_text);
                self.column[ch] += field_len;
            } else {
                let col = self.column[ch] + sep_len;
                self.buf_write_at(ch, col, field_text);
                self.column[ch] = col + field_len;
            }
        } else {
            if sep_len > 0 {
                if self.column[ch] + sep_len > line_width + 1 {
                    self.hal_newline(ch);
                } else {
                    self.column[ch] += sep_len;
                }
            }
            let mut pos = 0usize;
            while (pos as i32) < field_len {
                if self.column[ch] > line_width {
                    self.hal_newline(ch);
                }
                let remaining = line_width - self.column[ch] + 1;
                let take = if remaining < field_len - pos as i32 {
                    remaining
                } else {
                    field_len - pos as i32
                };
                let mut take = take;
                if take <= 0 {
                    take = field_len - pos as i32; // defensive: stock's anti-infinite-loop guard
                }
                let chunk = field_text[pos..pos + take as usize].to_vec();
                let col = self.column[ch];
                self.buf_write_at(ch, col, &chunk);
                self.column[ch] += take;
                pos += take as usize;
            }
        }
        self.first_field[ch] = false;
    }

    // ---- character-string IOBUF encode/decode ----

    fn read_char_string(&self, out_size: usize) -> Vec<u8> {
        let descriptor = self.cpu.mem.get16(self.iobuf_addr);
        let len = (descriptor & 0xFF) as i32;
        let mut out: Vec<u8> = Vec::new();
        for i in 0..len {
            if (out.len() + 1) >= out_size {
                break;
            }
            let hw_offset = i / 2;
            let hw = self.cpu.mem.get16(self.iobuf_addr + 1 + hw_offset as u32);
            let byte = if i % 2 == 0 { (hw >> 8) & 0xFF } else { hw & 0xFF };
            let c: u8 = if self.iobuf_ascii {
                if byte == 0x00 {
                    b'"'
                } else if byte == 0x16 {
                    b'_'
                } else if byte >= 0x20 && byte < 0x7F {
                    byte as u8
                } else {
                    b'.'
                }
            } else {
                let mapped = EBCDIC_TO_ASCII[byte as usize];
                if mapped >= 0 {
                    mapped as u8
                } else {
                    b'?'
                }
            };
            out.push(c);
        }
        out
    }

    fn write_char_string(&mut self, text: &[u8]) {
        let descriptor = self.cpu.mem.get16(self.iobuf_addr);
        let max_len = (descriptor >> 8) & 0xFF;
        let text_len = text.len();
        let len = if max_len > 0 {
            if text_len < max_len as usize {
                text_len
            } else {
                max_len as usize
            }
        } else {
            text_len
        };
        self.cpu
            .mem
            .set16(self.iobuf_addr, (max_len << 8) | (len as u32 & 0xFF));
        let mut i = 0usize;
        while i < len {
            let map = |c: u8| -> u32 {
                if self.iobuf_ascii {
                    if c == b'"' {
                        0x00
                    } else if c == b'_' {
                        0x16
                    } else {
                        c as u32
                    }
                } else {
                    let m = ASCII_TO_EBCDIC[c as usize];
                    if m >= 0 {
                        m as u32
                    } else {
                        0x40
                    }
                }
            };
            let hi_byte = map(text[i]);
            let lo_byte = if i + 1 >= len {
                if self.iobuf_ascii {
                    0x20
                } else {
                    0x40
                }
            } else {
                map(text[i + 1])
            };
            self.cpu
                .mem
                .set16(self.iobuf_addr + 1 + (i / 2) as u32, (hi_byte << 8) | lo_byte);
            i += 2;
        }
    }

    // ---- handleOutput / handleControl ----

    fn handle_output(&mut self) {
        let iocode = self.cpu.mem.get16(self.iocode_addr) as i32;
        let mut text: Vec<u8>;
        let mut is_char = false;

        match iocode {
            8 => {
                // BOUT — bit string
                let len = self.cpu.mem.get16(self.iobuf_addr) as i32;
                let bits = self.cpu.mem.get32(self.iobuf_addr + 2);
                let mut bit_str = [0u8; 32];
                for i in 0..32 {
                    bit_str[i] = if (bits >> (31 - i)) & 1 == 1 { b'1' } else { b'0' };
                }
                let mut start = 32 - len;
                if start < 0 {
                    start = 0;
                }
                if start > 32 {
                    start = 32;
                }
                let sub = &bit_str[start as usize..32];
                let mut spaced: Vec<u8> = Vec::new();
                let mut j = 0usize;
                while j < sub.len() {
                    if j > 0 {
                        spaced.push(b' ');
                    }
                    let take = if sub.len() - j < 4 { sub.len() - j } else { 4 };
                    spaced.extend_from_slice(&sub[j..j + take]);
                    j += 4;
                }
                if self.is_paged(self.channel) {
                    text = spaced;
                } else {
                    let mut q = vec![b'\''];
                    q.extend_from_slice(&spaced);
                    q.push(b'\'');
                    text = q;
                }
            }
            9 => {
                // IOUT — int32
                let raw = self.cpu.mem.get32(self.iobuf_addr);
                let val = if raw & 0x8000_0000 != 0 {
                    raw as i64 - 0x1_0000_0000i64
                } else {
                    raw as i64
                };
                text = Self::format_integer(val);
            }
            10 => {
                // HOUT — int16
                let raw = self.cpu.mem.get16(self.iobuf_addr);
                let val = if raw & 0x8000 != 0 {
                    raw as i64 - 0x1_0000i64
                } else {
                    raw as i64
                };
                text = Self::format_integer(val);
            }
            11 => {
                // EOUT — float SP
                let w = self.cpu.mem.get32(self.iobuf_addr);
                let f = FloatIbm::from32(w);
                text = Self::format_scalar(&f, 7, 14);
            }
            12 => {
                // DOUT — float DP
                let w1 = self.cpu.mem.get32(self.iobuf_addr);
                let w2 = self.cpu.mem.get32(self.iobuf_addr + 2);
                let f = FloatIbm::from64(w1, w2);
                text = Self::format_scalar(&f, 16, 23);
            }
            13 => {
                // COUT — character string
                is_char = true;
                let raw = self.read_char_string(1024);
                if !self.is_paged(self.channel) {
                    // UNPAGED: enclose in apostrophes, double internal ones
                    let mut quoted: Vec<u8> = vec![b'\''];
                    for &b in &raw {
                        if b == b'\'' {
                            quoted.push(b'\'');
                        }
                        quoted.push(b);
                    }
                    quoted.push(b'\'');
                    text = quoted;
                } else {
                    text = raw;
                }
            }
            _ => {
                text = format!("[IOCODE={}?]", iocode).into_bytes();
            }
        }

        self.emit_field(&text, is_char);
    }

    fn handle_control(&mut self) {
        let iocode = self.cpu.mem.get16(self.iocode_addr) as i32;
        let mut param = self.cpu.mem.get16(self.iobuf_addr) as i32;
        if iocode == 6 && (param & 0x8000) != 0 {
            param -= 0x1_0000;
        }

        // shortcut: stock indexes [256] arrays by raw channel numbers.
        let ch = (self.channel as usize) % MAX_CHANNEL;

        match iocode {
            0 | 1 | 2 | 3 => {
                // IOINIT
                let ch = param;
                self.channel = ch;
                if iocode <= 1 {
                    self.read_terminated = false;
                    self.in_read_ioinit = true;
                    self.read_skip_pending = -1;
                    self.read_column_pending = -1;
                    self.read_positioning_applied = false;
                    self.read_skip_applied = false;
                    self.read_all_statement = iocode == 1;
                } else {
                    let ch = (ch as usize) % MAX_CHANNEL;
                    self.in_read_ioinit = false;
                    if self.deferred[ch].present {
                        self.flush_positioning(ch);
                    }
                    if !self.has_written_before[ch] {
                        self.has_written_before[ch] = true;
                        self.suppress_next_advance[ch] = false;
                        self.deferred[ch].present = true;
                        self.deferred[ch].down_lines = 0;
                        self.deferred[ch].to_col = self.column[ch];
                    } else if self.suppress_next_advance[ch] {
                        self.suppress_next_advance[ch] = false;
                        self.deferred[ch].present = true;
                        self.deferred[ch].down_lines = 0;
                        self.deferred[ch].to_col = self.column[ch];
                    } else {
                        self.deferred[ch].present = true;
                        self.deferred[ch].down_lines = 1;
                        self.deferred[ch].to_col = 1;
                    }
                    self.first_field[ch] = true;
                    self.suppress_next_sep[ch] = false;
                    self.positioned[ch] = false;
                }
            }
            4 => {
                // LINE
                let cur_line = self.line_number[ch];
                let mut delta;
                if self.is_paged(self.channel) {
                    if param >= cur_line {
                        delta = param - cur_line;
                    } else {
                        delta = (self.lines_per_page - cur_line) + param;
                    }
                } else {
                    delta = param - cur_line;
                    if delta < 0 {
                        delta = 0; // stock logs "cannot move upward" via hal_log (verbose-only)
                    }
                }
                if self.deferred[ch].present {
                    self.deferred[ch].down_lines = delta;
                } else {
                    for _ in 0..delta {
                        self.hal_newline(ch);
                    }
                }
                self.positioned[ch] = true;
            }
            5 => {
                // COLUMN — absolute, forward or backward (Fig. 12-5)
                if param < 1 {
                    // stock hal_log only (verbose-only)
                } else if self.in_read_ioinit {
                    self.read_column_pending = param;
                } else if self.deferred[ch].present {
                    self.deferred[ch].to_col = param;
                } else {
                    self.column[ch] = param;
                }
                if !self.in_read_ioinit {
                    self.positioned[ch] = true;
                    self.suppress_next_sep[ch] = true;
                }
            }
            6 => {
                // TAB — relative; leading TAB relative to pre-statement column
                if self.in_read_ioinit {
                    let base = if self.read_column_pending >= 1 {
                        self.read_column_pending
                    } else {
                        self.input_column as i32
                    };
                    let mut new_col = base + param;
                    if new_col < 1 {
                        new_col = 1;
                    }
                    self.read_column_pending = new_col;
                } else if self.deferred[ch].present {
                    let base = if self.positioned[ch] {
                        self.deferred[ch].to_col
                    } else {
                        self.column[ch]
                    };
                    let mut new_col = base + param;
                    if new_col < 1 {
                        new_col = 1;
                    }
                    self.deferred[ch].to_col = new_col;
                    self.positioned[ch] = true;
                    self.suppress_next_sep[ch] = true;
                } else {
                    let mut target = self.column[ch] + param;
                    if target < 1 {
                        target = 1;
                    }
                    self.column[ch] = target;
                    self.positioned[ch] = true;
                    self.suppress_next_sep[ch] = true;
                }
            }
            7 => {
                // PAGE
                if param > 0 {
                    let down_lines = param * self.lines_per_page;
                    if self.deferred[ch].present {
                        self.deferred[ch].down_lines = down_lines;
                    } else {
                        for _ in 0..down_lines {
                            self.hal_newline(ch);
                        }
                    }
                    self.positioned[ch] = true;
                }
            }
            8 => {
                // SKIP
                if param < 0 {
                    // stock hal_log only (verbose-only)
                } else if self.in_read_ioinit {
                    self.read_skip_pending = param;
                } else if self.deferred[ch].present {
                    if self.ever_emitted_field[ch] {
                        self.deferred[ch].down_lines = param;
                    }
                } else {
                    for _ in 0..param {
                        self.hal_newline(ch);
                    }
                }
                if !self.in_read_ioinit {
                    self.positioned[ch] = true;
                }
            }
            _ => {
                // "Unknown control IOCODE" — hal_log only (verbose-only)
            }
        }
    }

    /// halucp_check_trap — returns "continue" (true) / "block" (false).
    pub fn check_trap(&mut self, nia: u32) -> bool {
        if !self.has_trap_addrs {
            return true;
        }
        if nia == self.outrap {
            self.handle_output();
            true
        } else if nia == self.cntrap {
            self.handle_control();
            true
        } else if nia == self.intrap {
            self.handle_input()
        } else {
            true
        }
    }

    // ---- input buffer helpers ----

    fn ib_reset(&mut self) {
        self.input_buffer.clear();
        self.input_column = 1;
    }

    fn ib_append(&mut self, s: &[u8]) {
        self.input_buffer.extend_from_slice(s);
    }

    /// ib_consume_prefix: drop first n bytes, tracking inputColumn
    /// (1-indexed column of the next unconsumed byte since last '\n').
    fn ib_consume_prefix(&mut self, n_in: usize) {
        let mut n = n_in;
        if n > self.input_buffer.len() {
            n = self.input_buffer.len();
        }
        let mut last_nl: isize = -1;
        for i in 0..n {
            if self.input_buffer[i] == b'\n' {
                last_nl = i as isize;
            }
        }
        if last_nl != -1 {
            self.input_column = n - last_nl as usize;
        } else {
            self.input_column += n;
        }
        self.input_buffer.drain(0..n);
    }

    // ---- input field extraction ----

    fn consume_trailing_separator(&mut self) {
        let len = self.input_buffer.len();
        let mut i = 0usize;
        while i < len && (self.input_buffer[i] == b' ' || self.input_buffer[i] == b'\t') {
            i += 1;
        }
        if i < len && self.input_buffer[i] == b',' {
            i += 1;
        }
        self.ib_consume_prefix(i);
    }

    fn extract_next_field(&mut self, iocode: i32) -> ExtractedField {
        let buf = &self.input_buffer;
        let len = buf.len();
        let mut i = 0usize;
        while i < len
            && (buf[i] == b' '
                || buf[i] == b'\t'
                || buf[i] == b'\n'
                || buf[i] == b'\r')
        {
            i += 1;
        }
        // borrow dance: mirror the C's straight-line mutation
        let c = if i < len { buf[i] } else { 0 };
        let i_buf = &self.input_buffer;
        if i >= i_buf.len() {
            self.ib_reset();
            return ExtractedField::none();
        }
        if c == b';' {
            self.ib_consume_prefix(i + 1);
            return ExtractedField {
                kind: FieldKind::Terminated,
                value: Vec::new(),
            };
        }
        if c == b',' {
            self.ib_consume_prefix(i + 1);
            return ExtractedField {
                kind: FieldKind::NullField,
                value: Vec::new(),
            };
        }
        if c == b'\'' && (iocode == 13 || iocode == 8) {
            let len = self.input_buffer.len();
            let mut pos = i + 1;
            let mut value: Vec<u8> = Vec::new();
            while pos < len {
                if self.input_buffer[pos] == b'\'' {
                    if pos + 1 < len && self.input_buffer[pos + 1] == b'\'' {
                        value.push(b'\'');
                        pos += 2;
                    } else {
                        pos += 1;
                        break;
                    }
                } else {
                    value.push(self.input_buffer[pos]);
                    pos += 1;
                }
            }
            self.ib_consume_prefix(pos);
            self.consume_trailing_separator();
            return ExtractedField {
                kind: FieldKind::Value,
                value,
            };
        }
        let len = self.input_buffer.len();
        let mut j = i;
        while j < len
            && self.input_buffer[j] != b','
            && self.input_buffer[j] != b';'
            && self.input_buffer[j] != b'\n'
            && self.input_buffer[j] != b'\r'
            && self.input_buffer[j] != b' '
            && self.input_buffer[j] != b'\t'
        {
            j += 1;
        }
        let field = self.input_buffer[i..j].to_vec();
        self.ib_consume_prefix(j);
        self.consume_trailing_separator();
        ExtractedField {
            kind: FieldKind::Value,
            value: field,
        }
    }

    /// extract_readall_field — raw column range (USA003087 10.1.2).
    fn extract_readall_field(&mut self) -> ExtractedField {
        if self.input_buffer.is_empty() {
            self.ib_reset();
            return ExtractedField::none();
        }
        let mut line_len = 0usize;
        while line_len < self.input_buffer.len()
            && self.input_buffer[line_len] != b'\n'
            && self.input_buffer[line_len] != b'\r'
        {
            line_len += 1;
        }
        let descriptor = self.cpu.mem.get16(self.iobuf_addr);
        let max_len = (descriptor >> 8) & 0xFF;
        let take = if max_len > 0 && (max_len as usize) < line_len {
            max_len as usize
        } else {
            line_len
        };
        let value = self.input_buffer[..take].to_vec();
        self.ib_consume_prefix(take);
        ExtractedField {
            kind: FieldKind::Value,
            value,
        }
    }

    fn extract_field_for_read(&mut self, iocode: i32) -> ExtractedField {
        if self.read_all_statement && iocode == 13 {
            self.extract_readall_field()
        } else {
            self.extract_next_field(iocode)
        }
    }

    // ---- JS parseInt/parseFloat-compatible parsing ----

    /// `parseInt(str, 10) or 0`
    fn js_parse_int10_or0(s: &[u8]) -> i64 {
        let ws = [b' ', b'\t', b'\n', b'\r', 0x0b, 0x0c];
        let mut i = 0usize;
        while i < s.len() && ws.contains(&s[i]) {
            i += 1;
        }
        let mut neg = false;
        if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
            neg = s[i] == b'-';
            i += 1;
        }
        let mut any = false;
        let mut val: i64 = 0;
        while i < s.len() && s[i].is_ascii_digit() {
            any = true;
            val = val
                .wrapping_mul(10)
                .wrapping_add((s[i] - b'0') as i64); // C long long overflow is UB; fixtures stay small
            i += 1;
        }
        if !any {
            return 0;
        }
        if neg {
            -val
        } else {
            val
        }
    }

    /// `parseInt(str, 2) or 0` on an already [01]-only string
    fn js_parse_int_binary_or0(s: &[u8]) -> u32 {
        let mut any = false;
        let mut val: u32 = 0;
        let mut i = 0usize;
        while i < s.len() && (s[i] == b'0' || s[i] == b'1') {
            any = true;
            val = val.wrapping_mul(2).wrapping_add((s[i] - b'0') as u32);
            i += 1;
        }
        if any {
            val
        } else {
            0
        }
    }

    /// `parseFloat(str) or 0.0` — strtod's longest-valid-prefix scan.
    /// shortcut: trims from the right until the remainder parses; C
    /// strtod also eats hex floats ("0x1p3") which Rust's parse rejects
    /// — no HAL/S fixture uses those; upgrade if one ever does.
    fn js_parse_float_or0(s: &[u8]) -> f64 {
        match Self::strtod_prefix(s) {
            Some(v) => v,
            None => 0.0,
        }
    }

    /// strtod: longest parseable prefix (None == no conversion).
    fn strtod_prefix(s: &[u8]) -> Option<f64> {
        let t = String::from_utf8_lossy(s).into_owned();
        let chars: Vec<char> = t.chars().collect();
        for end in (0..=chars.len()).rev() {
            let cand: String = chars[..end].iter().collect();
            let cand = cand.trim_start();
            if cand.is_empty() {
                continue;
            }
            if let Ok(v) = cand.parse::<f64>() {
                return Some(v);
            }
        }
        None
    }

    fn hal_set32(&mut self, addr: u32, val: u32) {
        self.cpu.mem.set32(addr, val);
    }

    fn write_input_value(&mut self, text: &[u8]) {
        match self.pending_iocode {
            8 => {
                // BIN — illegal characters => report + value 0 (CF. CTOB, 4:29)
                let illegal = text.iter().any(|&c| c != b'0' && c != b'1' && c != b' ');
                if illegal {
                    let mut msg = b"HalUCP: ILLEGAL BIT STRING \"".to_vec();
                    msg.extend_from_slice(text);
                    msg.extend_from_slice(
                        b"\" for BIT input (only 0, 1 and blank accepted -- cf. CTOB, error 4:29); value set to 0",
                    );
                    self.report_error(msg);
                    let addr = self.iobuf_addr;
                    self.hal_set32(addr, 0);
                    return;
                }
                let stripped: Vec<u8> = text
                    .iter()
                    .cloned()
                    .filter(|c| *c == b'0' || *c == b'1')
                    .collect();
                let bits = Self::js_parse_int_binary_or0(&stripped);
                let addr = self.iobuf_addr;
                self.hal_set32(addr, bits);
            }
            9 => {
                let mut val = Self::js_parse_int10_or0(text);
                if val < 0 {
                    val += 0x1_0000_0000i64;
                }
                let addr = self.iobuf_addr;
                self.hal_set32(addr, val as u32);
            }
            10 => {
                let mut val = Self::js_parse_int10_or0(text);
                if val < 0 {
                    val += 0x1_0000i64;
                }
                let addr = self.iobuf_addr;
                self.cpu.mem.set16(addr, val as u32 & 0xFFFF);
            }
            11 => {
                let fval = Self::js_parse_float_or0(text);
                let f = FloatIbm::from_float(fval);
                let addr = self.iobuf_addr;
                let v = f.to32();
                self.hal_set32(addr, v);
            }
            12 => {
                let fval = Self::js_parse_float_or0(text);
                let f = FloatIbm::from_float(fval);
                let addr = self.iobuf_addr;
                let vx = f.to64x();
                let vy = f.to64y();
                self.hal_set32(addr, vx);
                self.hal_set32(addr + 2, vy);
            }
            13 => {
                self.write_char_string(text);
            }
            _ => {
                // "Unknown input IOCODE" — hal_log only (verbose-only)
            }
        }
    }

    // ---- applyReadPositioning / handleInput / provideInput / provideEof ----

    fn apply_read_positioning(&mut self) {
        if self.read_positioning_applied {
            return;
        }
        if !self.read_skip_applied {
            self.read_skip_applied = true;
            if self.read_skip_pending != 0 {
                self.ib_reset();
            }
        }
        if self.read_column_pending >= 1 {
            let target = self.read_column_pending as usize;
            if target > self.input_column {
                let advance = target - self.input_column;
                if advance > self.input_buffer.len() {
                    return; // not buffered yet — retry after provide_input
                }
                self.ib_consume_prefix(advance);
            }
            // target < input_column: stock hal_log "rewind unsupported" only
        }
        self.read_positioning_applied = true;
    }

    fn handle_input(&mut self) -> bool {
        let iocode = self.cpu.mem.get16(self.iocode_addr) as i32;
        // channels used for input default to UNPAGED
        let ch = (self.channel as usize) % MAX_CHANNEL;
        if self.channel_mode[ch] == 0 {
            self.channel_mode[ch] = 2;
        }
        self.apply_read_positioning();

        if self.read_terminated {
            self.skip_trap = true;
            return true;
        }

        let field = self.extract_field_for_read(iocode);
        if field.kind != FieldKind::None {
            if field.kind == FieldKind::Terminated {
                self.read_terminated = true;
                self.ib_reset();
                self.skip_trap = true;
                return true;
            }
            if field.kind == FieldKind::NullField {
                self.skip_trap = true;
                return true;
            }
            self.pending_iocode = iocode;
            self.has_pending_iocode = true;
            self.write_input_value(&field.value);
            self.has_pending_iocode = false;
            self.skip_trap = true;
            return true;
        }

        self.waiting_for_input = true;
        self.pending_iocode = iocode;
        self.has_pending_iocode = true;
        self.events.push(HalEvent::InReq {
            ch: self.channel,
            iocode,
        });
        false
    }

    /// halucp_provide_input
    pub fn provide_input(&mut self, text: &[u8]) {
        if !self.waiting_for_input {
            return;
        }
        self.ib_append(text);
        let iocode = self.pending_iocode;
        self.apply_read_positioning();
        let field = self.extract_field_for_read(iocode);
        if field.kind == FieldKind::None {
            // stock: "still no field after appending" (verbose-only log)
            return;
        }
        self.waiting_for_input = false;
        match field.kind {
            FieldKind::Terminated => {
                self.read_terminated = true;
                self.ib_reset();
            }
            FieldKind::NullField => {}
            _ => {
                self.write_input_value(&field.value);
            }
        }
        self.has_pending_iocode = false;
        self.skip_trap = true;
    }

    /// halucp_provide_eof
    pub fn provide_eof(&mut self) {
        if !self.waiting_for_input {
            return;
        }
        // IO = 10, EOF = 5.
        if self.try_on_error_dispatch(10, 5) {
            self.waiting_for_input = false;
            self.has_pending_iocode = false;
            self.skip_trap = true;
            return;
        }
        self.flush_all_pending();
        let msg = format!(
            "HalUCP: READ exhausted input on channel {} with no ON ERROR handler installed",
            self.channel
        )
        .into_bytes();
        self.report_error(msg);
        self.cpu.psw.set_wait_state(true);
        self.svc_trapped = true;
        self.halted_on_unhandled_eof = true;
        self.waiting_for_input = false;
        self.has_pending_iocode = false;
        self.skip_trap = true;
    }

    // ---- ON ERROR dispatch ----

    fn match_error_handler(fixv: u32, err_group: i32, err_num: i32) -> bool {
        if fixv == 0 {
            return false;
        }
        if fixv == 63 {
            return true; // bare ON ERROR catch-all
        }
        let tag = (fixv >> 12) & 0x0F;
        if tag != 0 {
            return false; // only user DO-block (TAG=0) handled
        }
        let num_field = (fixv >> 6) & 0x3F;
        let grp_field = fixv & 0x3F;
        let group_ok = grp_field == 0x3F || grp_field as i32 == err_group;
        let num_ok = num_field == 0x3F || num_field as i32 == err_num;
        group_ok && num_ok
    }

    fn ignore_event_action_for_tag(tag: u32) -> IgnoreEventAction {
        match tag {
            0xF => IgnoreEventAction::Signal,
            0x7 => IgnoreEventAction::Set,
            0xB => IgnoreEventAction::Reset,
            _ => IgnoreEventAction::None,
        }
    }

    fn match_ignore_event_handler(
        fixv: u32,
        err_group: i32,
        err_num: i32,
    ) -> Option<IgnoreEventAction> {
        if fixv == 0 {
            return None;
        }
        let action = Self::ignore_event_action_for_tag((fixv >> 12) & 0x0F);
        if action == IgnoreEventAction::None {
            return None;
        }
        let num_field = (fixv >> 6) & 0x3F;
        let grp_field = fixv & 0x3F;
        let group_ok = grp_field == 0x3F || grp_field as i32 == err_group;
        let num_ok = num_field == 0x3F || num_field as i32 == err_num;
        if !group_ok || !num_ok {
            return None;
        }
        Some(action)
    }

    /// EVENT bit: bit 0 of the halfword at the event's own address.
    fn apply_ignore_event_action(&mut self, event_addr: u32, action: IgnoreEventAction) {
        let word = self.cpu.mem.get16(event_addr);
        let new_word = if action == IgnoreEventAction::Reset {
            word & !1
        } else {
            word | 1
        };
        self.cpu.mem.set16(event_addr, new_word);
    }

    fn dispatch_to_handler(&mut self, handler_addr16: u32, err_group: i32, err_num: i32) {
        let handler19 = if handler_addr16 & 0x8000 != 0 {
            (self.cpu.psw.bsr() << 15) | (handler_addr16 & 0x7FFF)
        } else {
            handler_addr16
        };
        self.cpu.psw.set_nia(handler19);
        let _ = (err_group, err_num); // stock dispatch message is verbose-only
    }

    const ON_ERROR_DIRECT_SLOT_BASE: u32 = 18;
    const ON_ERROR_DIRECT_SLOT_COUNT: i32 = 16;

    fn try_on_error_dispatch(&mut self, err_group: i32, err_num: i32) -> bool {
        // group 4 / num 27 (singular matrix): FPMSDERR quirk — compiler
        // emits no call-site re-check, so this pair NEVER dispatches.
        if err_group == 4 && err_num == 27 {
            return false;
        }

        let sa = (self.cpu.r[0] >> 16) & 0xffff;

        let mut walk_sa = sa;
        let mut walk_r0 = self.cpu.r[0];
        for level in 0..8 {
            for slot in 0..Self::ON_ERROR_DIRECT_SLOT_COUNT {
                let off = Self::ON_ERROR_DIRECT_SLOT_BASE + (slot * 2) as u32;
                let direct_fixv = self.cpu.mem.get16(walk_sa + off);

                if let Some(ignore_action) =
                    Self::match_ignore_event_handler(direct_fixv, err_group, err_num)
                {
                    let event_addr = self.cpu.mem.get16(walk_sa + off + 1);
                    self.apply_ignore_event_action(event_addr, ignore_action);
                    return true;
                }

                if !Self::match_error_handler(direct_fixv, err_group, err_num) {
                    continue;
                }

                if level > 0 {
                    self.cpu.r[0] = walk_r0;
                }
                self.cpu.r[1] = self.cpu.mem.get16(walk_sa + 5) << 16;
                self.cpu.r[3] = self.cpu.mem.get16(walk_sa + 9) << 16;
                let handler = self.cpu.mem.get16(walk_sa + off + 1);
                self.dispatch_to_handler(handler, err_group, err_num);
                return true;
            }
            let caller_hi = self.cpu.mem.get16(walk_sa + 2);
            let caller_lo = self.cpu.mem.get16(walk_sa + 3);
            if caller_hi == 0 || caller_hi == walk_sa {
                break;
            }
            walk_r0 = (caller_hi << 16) | caller_lo;
            walk_sa = caller_hi;
        }

        // SCAL-frame-unwind fallback: ON ERROR cells at callerR0Hi + 18.
        let caller_r0_hi = self.cpu.mem.get16(sa + 2);
        let err_cell = (caller_r0_hi + Self::ON_ERROR_DIRECT_SLOT_BASE) & 0xffff;
        let fixv = self.cpu.mem.get16(err_cell);
        let handler_addr16 = self.cpu.mem.get16(err_cell + 1);

        if !Self::match_error_handler(fixv, err_group, err_num) {
            return false;
        }

        let psw1hi = self.cpu.mem.get16(sa);
        let psw1lo = self.cpu.mem.get16(sa + 1);
        let new_psw1 = (psw1hi << 16) | psw1lo;
        for i in 0..=7 {
            let hi = self.cpu.mem.get16(sa + 2 + (i * 2) as u32);
            let lo = self.cpu.mem.get16(sa + 2 + (i * 2) as u32 + 1);
            self.cpu.r[i] = (hi << 16) | lo;
        }
        self.cpu.psw.psw1 = new_psw1;

        self.dispatch_to_handler(handler_addr16, err_group, err_num);
        true
    }

    // ---- SVC handling (deterministic, scheduler-free subset) ----

    /// halucp_handle_svc — true = intercepted (skip the PSW swap).
    pub fn handle_svc(&mut self, ea: u32, r1: u32) -> bool {
        if !self.svc_enabled {
            return false;
        }
        let hw0 = self.cpu.mem.get16(ea);
        let _ = (r1, self.cpu.mem.get16(ea + 1)); // stock's verbose SVC DEBUG line

        let svc_code = hw0;

        if svc_code == 0x0015 {
            // sched_handle_task_close: false here — the probe's scheduler
            // is never engaged (runningIdx = -1, no tasks), the exact
            // stock fall-through condition for primal-program CLOSEs.
            if self.input_buffer.len() > 0 {
                let mut msg = b"HalUCP: WARNING: unconsumed buffered input: ".to_vec();
                msg.extend_from_slice(&self.input_buffer.clone());
                self.report_error(msg);
                self.input_buffer.clear();
            }
            self.flush_all_pending();
            if self.verbose {
                self.report_error(b"HAL/S PROGRAM HALT (SVC 0)".to_vec());
            }
            self.cpu.psw.set_wait_state(true);
            self.svc_trapped = true;
            return true;
        }

        if svc_code == 0x0014 {
            if !self.trap_svc_error {
                return false;
            }
            let err_desc = self.cpu.mem.get16(ea + 1);
            let err_group = ((err_desc >> 8) & 0xff) as i32;
            let err_num = (err_desc & 0xff) as i32;
            self.last_err_group = err_group;
            self.last_err_num = err_num;
            self.send_error_pending = true;
            let group_name = svc_error_group_name(err_group);
            let err_msg = svc_error_message(err_group, err_num);
            // cpu_dump_nia_ring: no-op without an instruction ring (see
            // oracle/stubs.c).
            let msg = format!(
                "HAL/S SEND ERROR: {}: #{} {}",
                group_name, err_num, err_msg
            )
            .into_bytes();
            self.report_error(msg);
            self.try_on_error_dispatch(err_group, err_num);
            return true;
        }

        if svc_code == 0x0117 {
            self.cpu.r[5] = (self.last_err_group as u32) << 16;
            return true;
        }
        if svc_code == 0x0217 {
            self.cpu.r[5] = (self.last_err_num as u32) << 16;
            return true;
        }

        let svc_low22 = svc_code & 0xff;
        let date_time_type = (svc_code >> 8) & 0xff;
        if svc_low22 == 0x16 && date_time_type == 0 {
            // RUNTIME — elapsed virtual time in seconds, IBM-HFP DP in FP0/1
            let rt = FloatIbm::from_float(self.cpu.elapsed_time_us / 1e6);
            let (x, y) = (rt.to64x(), rt.to64y());
            self.cpu.f[0] = x;
            self.cpu.f[1] = y;
            return true;
        }

        if svc_code == 0x000C || svc_code == 0x000D || svc_code == 0x000E {
            let event_addr = self.cpu.mem.get16(ea + 1);
            let action = if svc_code == 0x000E {
                IgnoreEventAction::Reset
            } else if svc_code == 0x000D {
                IgnoreEventAction::Set
            } else {
                IgnoreEventAction::Signal
            };
            self.apply_ignore_event_action(event_addr, action);
            return true;
        }

        // Unmatched — stock "passing to real interrupt" fall-through.
        // (Scheduler/time-of-day SVC codes excluded from this port tier;
        // see module header.)
        false
    }

    // ---- interactive front-end helpers ----

    pub fn iocode_type_name(iocode: i32) -> String {
        match iocode {
            8 => "BIT".to_string(),
            9 => "INTEGER".to_string(),
            10 => "SHORT INTEGER".to_string(),
            11 => "SCALAR".to_string(),
            12 => "DOUBLE SCALAR".to_string(),
            13 => "CHARACTER".to_string(),
            _ => format!("UNKNOWN({})", iocode),
        }
    }

    /// halucp_validate_input — None == NULL == valid.
    pub fn validate_input(text: &[u8], iocode: i32) -> Option<String> {
        let is_ws = |c: u8| c == b' ' || c == b'\t' || c == b'\n' || c == b'\r';
        match iocode {
            8 => {
                for &c in text {
                    if c == b'0' || c == b'1' {
                        return None;
                    }
                }
                Some("expected binary string (0s and 1s)".to_string())
            }
            9 | 10 => {
                let mut p = 0usize;
                while p < text.len() && is_ws(text[p]) {
                    p += 1;
                }
                let mut s = p;
                if s < text.len() && text[s] == b'-' {
                    s += 1;
                }
                let digits_start = s;
                while s < text.len() && text[s].is_ascii_digit() {
                    s += 1;
                }
                let mut end = s;
                while end < text.len() && is_ws(text[end]) {
                    end += 1;
                }
                if s == digits_start || end != text.len() {
                    return Some("expected integer".to_string());
                }
                // atoll prefix semantics on the digit run we just validated
                let digits = String::from_utf8_lossy(&text[p..s]);
                let val: i64 = digits.parse().unwrap_or(i64::MAX);
                if iocode == 9 {
                    if val < -2_147_483_648 || val > 2_147_483_647 {
                        return Some("integer out of 32-bit range".to_string());
                    }
                } else if val < -32768 || val > 32767 {
                    return Some("integer out of 16-bit range".to_string());
                }
                None
            }
            11 | 12 => {
                let mut p = 0usize;
                while p < text.len() && is_ws(text[p]) {
                    p += 1;
                }
                let mut trimmed: Vec<u8> = text[p..].to_vec();
                while !trimmed.is_empty() && is_ws(*trimmed.last().unwrap()) {
                    trimmed.pop();
                }
                let v = Self::js_parse_float_prefix_strict(&trimmed);
                match v {
                    Some(v) if v.is_finite() => None,
                    _ => Some("expected number".to_string()),
                }
            }
            13 => None,
            _ => Some(format!("unknown iocode {}", iocode)),
        }
    }

    /// strtod returning "no conversion" when the prefix is empty
    /// (distinct from js_parse_float_or0's 0.0 collapse).
    fn js_parse_float_prefix_strict(s: &[u8]) -> Option<f64> {
        Self::strtod_prefix(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FieldKind {
    None,
    Value,
    NullField,
    Terminated,
}

#[derive(Debug, Clone)]
struct ExtractedField {
    kind: FieldKind,
    value: Vec<u8>,
}

impl ExtractedField {
    fn none() -> Self {
        ExtractedField {
            kind: FieldKind::None,
            value: Vec::new(),
        }
    }
}
