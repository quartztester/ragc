//! Shared primitives for the ragc-tools port of VirtualAGC `Tools/`.
//!
//! These emulate the exact C library behaviors the stock tools rely on
//! (glibc `sscanf` item semantics on bytes, `printf` octal formatting of
//! `int` arguments as unsigned, C-locale `isspace`, AGC 1's-complement
//! checksum arithmetic). Fidelity here is the differential contract: the
//! stock binaries under `Tools/` are the oracle.
//!
//! Batch 101 (branch sw-128-tools), tracker ragc#47.

// ---------------------------------------------------------------- AGC math

/// Convert an AGC-format 15-bit 1's-complement signed integer to native
/// format (`utils.c:convertAgcToNative`).
pub fn convert_agc_to_native(n: u16) -> i32 {
    let mut i = n as i32;
    if (n & 0o40000) != 0 {
        i = -(0o77777 & !i);
    }
    i
}

/// 1's-complement AGC checksum add (`utils.c:addAgc`).
pub fn add_agc(n1: u16, n2: u16) -> u16 {
    let i1 = convert_agc_to_native(n1);
    let i2 = convert_agc_to_native(n2);
    let mut sum = i1 + i2;
    if sum > 16383 {
        sum -= 16384;
        sum += 1;
    } else if sum < -16383 {
        sum += 16384;
        sum -= 1;
    }
    if sum >= 0 {
        sum as u16
    } else {
        (0o77777 & !(-sum)) as u16
    }
}

/// `utils.h` block-1 offset rule for mapping a word index to a bank number
/// (`utils.c:getBank`). `block1` mirrors the C global `Block1`.
pub fn get_bank(count: i32, block1: bool) -> i32 {
    let mut retval = count / 1024;
    if block1 {
        retval += 1;
    } else if retval < 2 {
        retval += 2;
    } else if retval < 4 {
        retval -= 2;
    }
    retval
}

// ------------------------------------------------------------- C formatting

/// C `printf` `%o` of an `int`/`uint16_t` argument: the bit pattern is
/// reinterpreted as unsigned before formatting.
pub fn co(v: i32) -> String {
    format!("{:o}", v as u32)
}

/// `%05o`-style zero-padded octal of an i32 seen as u32.
pub fn o_w(v: i32, w: usize) -> String {
    let s = format!("{:o}", v as u32);
    if s.len() >= w {
        s
    } else {
        format!("{}{}", "0".repeat(w - s.len()), s)
    }
}

// ------------------------------------------------------- scanf on raw bytes

/// C-locale `isspace`.
pub fn c_isspace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// Cursor over a byte buffer with glibc-`sscanf`-style directives.
pub struct Sscan<'a> {
    pub b: &'a [u8],
    pub p: usize,
}

impl<'a> Sscan<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Sscan { b, p: 0 }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.p).copied()
    }
    pub fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c_isspace(c) {
                self.p += 1;
            } else {
                break;
            }
        }
    }
    /// Literal match; no whitespace skipping (matches C scanf literal).
    pub fn literal(&mut self, lit: &[u8]) -> bool {
        if self.b[self.p..].starts_with(lit) {
            self.p += lit.len();
            true
        } else {
            false
        }
    }
    /// `%o`: skip ws, optional sign, one-or-more `[0-7]`. Value wraps like
    /// glibc's accumulation into `int`. `None` = matching failure (input
    /// position left where scanf leaves it, i.e. unmodified on failure).
    pub fn oct(&mut self) -> Option<i32> {
        let save = self.p;
        self.skip_ws();
        let mut neg = false;
        match self.peek() {
            Some(b'+') => self.p += 1,
            Some(b'-') => {
                neg = true;
                self.p += 1;
            }
            _ => {}
        }
        let start = self.p;
        let mut acc: u32 = 0;
        while matches!(self.peek(), Some(b'0'..=b'7')) {
            acc = acc
                .wrapping_mul(8)
                .wrapping_add((self.peek().unwrap() - b'0') as u32);
            self.p += 1;
        }
        if self.p == start {
            self.p = save;
            return None;
        }
        Some(if neg { (acc as i32).wrapping_neg() } else { acc as i32 })
    }
    /// `%d`: skip ws, optional sign, one-or-more `[0-9]`.
    pub fn dec(&mut self) -> Option<i32> {
        let save = self.p;
        self.skip_ws();
        let mut neg = false;
        match self.peek() {
            Some(b'+') => self.p += 1,
            Some(b'-') => {
                neg = true;
                self.p += 1;
            }
            _ => {}
        }
        let start = self.p;
        let mut acc: u32 = 0;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            acc = acc
                .wrapping_mul(10)
                .wrapping_add((self.peek().unwrap() - b'0') as u32);
            self.p += 1;
        }
        if self.p == start {
            self.p = save;
            return None;
        }
        Some(if neg { (acc as i32).wrapping_neg() } else { acc as i32 })
    }
    /// `%s`: skip ws, then a run of non-ws bytes. `None` on no input.
    pub fn str(&mut self) -> Option<&'a [u8]> {
        self.skip_ws();
        let start = self.p;
        while let Some(c) = self.peek() {
            if c_isspace(c) {
                break;
            }
            self.p += 1;
        }
        if self.p == start {
            None
        } else {
            Some(&self.b[start..self.p])
        }
    }
    /// `%c`: consume exactly one byte.
    pub fn chr(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.p += 1;
        Some(c)
    }
    pub fn at_end(&self) -> bool {
        self.p >= self.b.len()
    }
}

/// Emulates `sscanf(s, "KEY=%o", &d) == 1` for the oct2bin keyword lines:
/// literal must match at byte 0, then `%o`.
pub fn kw_oct(s: &[u8], key: &[u8]) -> Option<i32> {
    let mut sc = Sscan::new(s);
    if !sc.literal(key) {
        return None;
    }
    sc.oct()
}

/// Emulates `sscanf(s, "%d", &d) == 1`.
pub fn lead_dec(s: &[u8]) -> Option<i32> {
    Sscan::new(s).dec()
}

/// Emulates `sscanf(s, "%o%o%o%o%o%o%o%o", ...)` — stops at the first
/// non-matching item.
pub fn oct8(s: &[u8]) -> Vec<i32> {
    let mut sc = Sscan::new(s);
    let mut out = Vec::with_capacity(8);
    for _ in 0..8 {
        match sc.oct() {
            Some(v) => out.push(v),
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn add_agc_carry() {
        // 077777 is ones'-complement "-0" → native 0.
        assert_eq!(add_agc(0o77777, 0o000001), 0o000001);
        assert_eq!(add_agc(0o00010, 0o00002), 0o00012);
        // end-around carry: 037777 + 1 = 1
        assert_eq!(add_agc(0o37777, 0o00001), 0o00001);
        // 3 + (-3) == 0
        assert_eq!(add_agc(0o00003, 0o77774), 0);
    }
    #[test]
    fn scanf_semantics() {
        assert_eq!(kw_oct(b"BANK=040", b"BANK="), Some(0o40));
        assert_eq!(kw_oct(b"BANKX040", b"BANK="), None);
        assert_eq!(kw_oct(b"BANK=8", b"BANK="), None);
        assert_eq!(lead_dec(b"9abc"), Some(9));
        assert_eq!(lead_dec(b"abc"), None);
        // %o stops at the first invalid item, later items unreached
        assert_eq!(oct8(b"1 8 2"), vec![1]);
        assert_eq!(oct8(b"1,2 3"), vec![1]); // ',' not octal/ws
        assert_eq!(oct8(b"1 -2 3"), vec![1, -2, 3]);
        assert_eq!(o_w(-1, 5), "37777777777");
    }
    #[test]
    fn bank_map() {
        assert_eq!(get_bank(0, false), 2);
        assert_eq!(get_bank(1024, false), 3);
        assert_eq!(get_bank(2048, false), 0);
        assert_eq!(get_bank(3072, false), 1);
        assert_eq!(get_bank(4096, false), 4);
        assert_eq!(get_bank(0, true), 1);
    }
}
