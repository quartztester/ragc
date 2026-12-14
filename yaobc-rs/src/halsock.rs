//! enet wire-protocol layer for the yaOBC peripheral bus ("enet host"
//! strings), ported from stock `yaOBC.c` (HalSock*) and used verbatim
//! format-wise by stock `yaPanel.cpp` (Send*).  Transport rides the
//! existing `enet-rs` crate (batch 114: codec/wire/packet/peer/protocol)
//! — nothing here reimplements framing; these are the message
//! grammars + the CPU-side event queue.

/// HalSockEvent_t (yaOBC.c:197-206).  `order` is the receive-thread
/// Order counter (yaOBC.c:2456), assigned in arrival order.
#[derive(Debug, Clone, Copy)]
pub struct HalSockEvent {
    pub kind: i32, // 0 = PRO, 1 = CLD
    pub yx: usize,
    pub data: u64,
    pub count: u64,
    pub order: u64,
}

pub const MAX_HALSOCK_EVENTS: usize = 2048;

/// Minimal C-sscanf emulation covering every format the stock
/// yaOBC/yaPanel message grammars use: literal chars, `%02o`, `%1o`,
/// `%d`, `%lu`, `%lf`, `%o`, `%40s` and whitespace runs.
pub struct CScanf<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> CScanf<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        CScanf { b, p: 0 }
    }
    fn eof(&self) -> bool {
        self.p >= self.b.len()
    }
    fn peek(&self) -> Option<u8> {
        if self.eof() {
            None
        } else {
            Some(self.b[self.p])
        }
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if (c as char).is_ascii_whitespace() {
                self.p += 1;
            } else {
                break;
            }
        }
    }
    /// Literal char in the format: must match exactly, else conversion
    /// fails.  (Whitespace in the format is `skip_ws`: matches zero or
    /// more whitespace, per C.)
    fn lit(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn lit_str(&mut self, s: &str) -> bool {
        for &c in s.as_bytes() {
            if !self.lit(c) {
                return false;
            }
        }
        true
    }
    /// %<width>o into int.
    fn oct(&mut self, width: usize) -> Option<i32> {
        let start = self.p;
        let mut v: u64 = 0;
        let mut n = 0;
        while n < width {
            match self.peek() {
                Some(c) if c.is_ascii_digit() && c < b'8' => {
                    v = v * 8 + (c - b'0') as u64;
                    self.p += 1;
                    n += 1;
                }
                _ => break,
            }
        }
        if n == 0 {
            self.p = start;
            None
        } else {
            Some(v as u32 as i32)
        }
    }
    /// %d into int (decimal, optional sign; glibc saturates, tests
    /// stay in range).
    fn dec(&mut self) -> Option<i32> {
        let start = self.p;
        let mut neg = false;
        match self.peek() {
            Some(b'-') => {
                neg = true;
                self.p += 1;
            }
            Some(b'+') => {
                self.p += 1;
            }
            _ => {}
        }
        let mut v: i64 = 0;
        let mut n = 0;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                v = v.saturating_mul(10).saturating_add((c - b'0') as i64);
                self.p += 1;
                n += 1;
            } else {
                break;
            }
        }
        if n == 0 {
            self.p = start;
            None
        } else {
            if neg {
                v = -v;
            }
            Some(v as i64 as i32)
        }
    }
    /// %lu into unsigned long.
    fn uldec(&mut self) -> Option<u64> {
        let start = self.p;
        if self.peek() == Some(b'+') {
            self.p += 1;
        }
        let mut v: u64 = 0;
        let mut n = 0;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                v = v.saturating_mul(10).saturating_add((c - b'0') as u64);
                self.p += 1;
                n += 1;
            } else {
                break;
            }
        }
        if n == 0 {
            self.p = start;
            None
        } else {
            Some(v)
        }
    }
    /// %lf into double.
    fn dbl(&mut self) -> Option<f64> {
        let start = self.p;
        while let Some(c) = self.peek() {
            if (c as char).is_ascii_hexdigit()
                || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E' | b'n' | b'a' | b'i' | b'N' | b'I')
            {
                self.p += 1;
            } else {
                break;
            }
        }
        if self.p == start {
            return None;
        }
        match std::str::from_utf8(&self.b[start..self.p]).ok()?.parse::<f64>() {
            Ok(v) => Some(v),
            Err(_) => {
                self.p = start;
                None
            }
        }
    }
    /// %40s
    fn str_tok(&mut self, width: usize) -> Option<String> {
        self.skip_ws();
        let start = self.p;
        let mut n = 0;
        while let Some(c) = self.peek() {
            if (c as char).is_ascii_whitespace() || n >= width {
                break;
            }
            self.p += 1;
            n += 1;
        }
        if n == 0 {
            return None;
        }
        Some(String::from_utf8_lossy(&self.b[start..self.p]).into_owned())
    }

    // ---- composite grammars used by the stock sources ----

    /// "PRO %o %o\n" / "CLD %o %o\n" (yaOBC.c:1369/1375 .io reader).
    pub fn pro_io_line(&mut self) -> Option<(i32, i32)> {
        self.scan_io_line("PRO")
    }
    pub fn cld_io_line(&mut self) -> Option<(i32, i32)> {
        self.scan_io_line("CLD")
    }
    fn scan_io_line(&mut self, tag: &str) -> Option<(i32, i32)> {
        if !self.lit_str(tag) {
            return None;
        }
        self.skip_ws();
        let k = self.oct(0x7FFFFFFF)?; // %o: unlimited width
        self.skip_ws();
        let j = self.oct(0x7FFFFFFF)?;
        // Trailing "\n" in the format string = whitespace class: eats
        // every whitespace char after the last %o (C fscanf semantics).
        self.skip_ws();
        Some((k, j))
    }
}

// ---- yaOBC inbound grammar (HalSockThreadFunction, yaOBC.c:2436-2451) ----

/// "R %lf" — speed-up request.
pub fn parse_r_speedup(s: &str) -> Option<f64> {
    let mut f = CScanf::new(s.as_bytes());
    if !f.lit(b'R') {
        return None;
    }
    f.skip_ws();
    f.dbl()
}

/// "D%02o%1o %lu" with yx <= 077 && b <= 1.
pub fn parse_inbound_d(s: &str) -> Option<(usize, u64, u64)> {
    let mut f = CScanf::new(s.as_bytes());
    if !f.lit(b'D') {
        return None;
    }
    let yx = f.oct(2)?;
    let b = f.oct(1)?;
    if !(yx <= 0o77 && b <= 1) {
        return None;
    }
    f.skip_ws();
    let c = f.uldec()?;
    Some((yx as usize, b as u64, c))
}

/// "P%02o %lu %lu" with yx <= 077 && d <= 0o377777777.
pub fn parse_inbound_p(s: &str) -> Option<(usize, u64, u64)> {
    let mut f = CScanf::new(s.as_bytes());
    if !f.lit(b'P') {
        return None;
    }
    let yx = f.oct(2)?;
    f.skip_ws();
    let d = f.uldec()?;
    if !(yx <= 0o77 && d <= 0o377_777_777) {
        return None;
    }
    f.skip_ws();
    let c = f.uldec()?;
    Some((yx as usize, d, c))
}

// ---- yaPanel inbound grammar (TimerEvent, yaPanel.cpp:733-742) ----

pub fn panel_parse_r(s: &str) -> Option<f64> {
    parse_r_speedup(s)
}

pub fn panel_parse_s(s: &str) -> Option<u64> {
    let mut f = CScanf::new(s.as_bytes());
    if !f.lit(b'S') {
        return None;
    }
    f.skip_ws();
    f.uldec()
}

/// "P%02o %d %lu" — note the *decimal* %d for a value the host emits
/// as `%09o`: the panel decodes octal-printed digits as decimal.
/// Stock quirk, preserved verbatim (yaPanel.cpp:741-742).
pub fn panel_parse_p(s: &str) -> Option<(usize, i32, u64)> {
    let mut f = CScanf::new(s.as_bytes());
    if !f.lit(b'P') {
        return None;
    }
    let yx = f.oct(2)?;
    f.skip_ws();
    let d = f.dec()?;
    f.skip_ws();
    let c = f.uldec()?;
    Some((yx as usize, d, c))
}

impl<'a> CScanf<'a> {
    /// Public helpers for the yaPanel coordinates parser.
    pub fn skip_ws_pub(&mut self) {
        self.skip_ws();
    }
    pub fn scan_dec_pub(&mut self) -> Option<i32> {
        self.dec()
    }
    /// %40s (stock NAME_FIELD_WIDTH).
    pub fn scan_name40(&mut self) -> Option<String> {
        self.str_tok(40)
    }
}
