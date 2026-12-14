//! Minimal C `sscanf` emulation for exactly the format strings yaLEMAP and
//! binLEMAP use. Byte-oriented, glibc-flavored semantics:
//!
//! * literal directives must match exactly at the current position (no
//!   whitespace skipping), a mismatch stops the whole scan;
//! * a whitespace directive in the format matches *zero or more*
//!   `isspace` characters and never fails;
//! * `%o` / `%d` / `%llo` skip leading whitespace, then an optional sign,
//!   then digits of that base (`%o` is greedy on `[0-7]`, `%d` on `[0-9]`);
//!   on overflow the value saturates (glibc is UB there; no pinned input
//!   reaches this);
//! * `%s` skips whitespace then consumes non-whitespace;
//! * the return value is the number of assigned conversions; `-1` only if
//!   the input hit EOF before the first conversion assigned anything
//!   (including EOF reached inside a literal match).

pub struct Scanner<'a> {
    s: &'a [u8],
    pos: usize,
    assigned: usize,
    pub ints: Vec<i64>,
    pub strs: Vec<Vec<u8>>,
}

pub fn is_c_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

impl<'a> Scanner<'a> {
    pub fn new(s: &'a [u8]) -> Self {
        Scanner { s, pos: 0, assigned: 0, ints: Vec::new(), strs: Vec::new() }
    }

    pub fn count(&self) -> i32 {
        self.assigned as i32
    }

    /// glibc EOF return: -1 only when the input ran out (true EOF, pos at
    /// end — NOT a literal mismatch, which leaves input) before any
    /// conversion assigned. Otherwise the assigned count.
    pub fn count_eof(&self) -> i32 {
        if self.assigned == 0 && self.pos == self.s.len() { -1 } else { self.assigned as i32 }
    }

    /// One literal character (C literal directive). Returns false on
    /// mismatch/EOF (caller must stop scanning).
    pub fn lit(&mut self, c: u8) -> bool {
        if self.pos < self.s.len() && self.s[self.pos] == c {
            self.pos += 1;
            true
        } else {
            self.pos = self.s.len() + 1; // poison: further conversions see "EOF"
            false
        }
    }

    /// Literal string; every char must match.
    pub fn lit_str(&mut self, t: &[u8]) -> bool {
        for &c in t {
            if !self.lit(c) {
                return false;
            }
        }
        true
    }

    /// Whitespace directive: match zero or more spaces, never fails.
    pub fn ws(&mut self) {
        while self.pos < self.s.len() && is_c_space(self.s[self.pos]) {
            self.pos += 1;
        }
    }

    /// EOF reached (or scan stopped by a literal mismatch).
    pub fn at_end(&self) -> bool {
        self.pos >= self.s.len()
    }

    fn skip_ws_then(&mut self) -> bool {
        // %o/%d/%s first consume optional whitespace; hitting EOF there is
        // an input failure for this conversion.
        self.ws();
        !self.at_end()
    }

    /// `%o` / `%d` / `%llo`: optional sign + digits of `base` (8 or 10).
    /// Saturates into i32 range on overflow (glibc UB; documented).
    pub fn num(&mut self, base: u32, wide: bool) -> bool {
        if !self.skip_ws_then() {
            return false;
        }
        let neg = match self.s[self.pos] {
            b'+' => {
                self.pos += 1;
                false
            }
            b'-' => {
                self.pos += 1;
                true
            }
            _ => false,
        };
        let start = self.pos;
        let mut acc: i64 = 0;
        let limit: i64 = if wide { i64::MAX } else { i32::MAX as i64 };
        let mut overflow = false;
        while self.pos < self.s.len() {
            let c = self.s[self.pos];
            let d = (c as char).to_digit(base);
            match d {
                Some(d) => {
                    match acc.checked_mul(base as i64).and_then(|v| v.checked_add(d as i64)) {
                        Some(v) if v <= limit => acc = v,
                        _ => overflow = true,
                    }
                    self.pos += 1;
                }
                None => break,
            }
        }
        if self.pos == start {
            return false; // no digits of this base
        }
        let v = if overflow { limit } else { acc };
        self.ints.push(if neg { -v } else { v });
        self.assigned += 1;
        true
    }

    /// `%s`
    pub fn word(&mut self) -> bool {
        if !self.skip_ws_then() {
            return false;
        }
        let start = self.pos;
        while self.pos < self.s.len() && !is_c_space(self.s[self.pos]) {
            self.pos += 1;
        }
        if self.pos == start {
            return false;
        }
        self.strs.push(self.s[start..self.pos].to_vec());
        self.assigned += 1;
        true
    }
}

/// `sscanf(s, "%o%d", &i, &j)` — used by EvaluateExpression's octal branch.
pub fn oct_then_dec(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    let ok1 = sc.num(8, false);
    if ok1 {
        sc.num(10, false);
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "%o", &i)` — EvaluateOctal.
pub fn oct_only(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    sc.num(8, false);
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "%d", &i)` — EvaluateExpression decimal branch.
pub fn dec_only(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    sc.num(10, false);
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "%s%s%s%s", ...)` style token scans. Returns token count
/// (assignments) plus tokens; fills at most `n`.
pub fn words(s: &[u8], n: usize) -> (i32, Vec<Vec<u8>>) {
    let mut sc = Scanner::new(s);
    for _ in 0..n {
        if !sc.word() {
            break;
        }
    }
    (sc.count(), sc.strs.clone())
}

/// `sscanf(s, "## Page%d", &i)` — literal '#' '#' + ws directive + "Page"
/// + `%d`. (Whitespace directives match zero-or-more spaces.)
pub fn pound_page(s: &[u8]) -> i32 {
    let mut sc = Scanner::new(s);
    if !sc.lit(b'#') {
        return sc.count_eof();
    }
    if !sc.lit(b'#') {
        return sc.count_eof();
    }
    sc.ws();
    if !sc.lit_str(b"Page") {
        return sc.count_eof();
    }
    if !sc.num(10, false) && sc.assigned == 0 {
        return sc.count_eof();
    }
    sc.count()
}

/// `sscanf(sd, "%o-%o", &i, &j)` — CHECKSUM RANGE operand.
pub fn oct_dash_oct(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.num(8, false) {
        sc.lit(b'-');
        sc.num(8, false);
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "B%dE%d", &Bn, &En)` (returns 0/1/2 as C does).
pub fn b_d_e(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.lit(b'B') {
        sc.num(10, false);
        if sc.ints.len() == 1 {
            sc.lit(b'E');
            sc.num(10, false);
        }
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "E%dB%d", &En, &Bn)`.
pub fn e_d_b(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.lit(b'E') {
        sc.num(10, false);
        if sc.ints.len() == 1 {
            sc.lit(b'B');
            sc.num(10, false);
        }
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "ORG%o%s", &i, sd)` — binLEMAP. Literal "ORG" then `%o` then
/// `%s` (count 1 means ORG + exactly the octal, nothing trailing).
pub fn org_o_s(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.lit_str(b"ORG") {
        sc.num(8, false);
        sc.word();
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "CKSM %o-%o%s", &i1, &i2, sd)` — binLEMAP. Format: literal
/// "CKSM" + ws directive (matches 0+) + %o + '-' + %o + %s.
pub fn cksm_o_o_s(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.lit_str(b"CKSM") {
        sc.ws();
        if sc.num(8, false) {
            sc.lit(b'-');
            sc.num(8, false);
            sc.word();
        }
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "TOTAL %llo%s", &l1, sd)` — binLEMAP.
pub fn total_llo_s(s: &[u8]) -> (i32, Vec<i64>) {
    let mut sc = Scanner::new(s);
    if sc.lit_str(b"TOTAL") {
        sc.ws();
        if sc.num(8, true) {
            sc.word();
        }
    }
    (sc.count(), sc.ints.clone())
}

/// `sscanf(s, "%o%o%o%s", &i1, &i2, &i3, sd)` — binLEMAP data lines.
pub fn o_o_o_s(s: &[u8]) -> (i32, Vec<i64>, usize) {
    let mut sc = Scanner::new(s);
    let mut n = 0;
    for _ in 0..3 {
        if sc.num(8, false) {
            n += 1;
        } else {
            break;
        }
    }
    if n == 3 {
        sc.word();
    }
    (sc.count(), sc.ints.clone(), n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oct_then_dec_matches_glibc_probe() {
        // values captured from a live glibc probe binary
        assert_eq!(oct_then_dec(b"2000").0, 1);
        assert_eq!(oct_then_dec(b"1777").0, 1);
        let (n, v) = oct_then_dec(b"2080");
        assert_eq!((n, &v[..]), (2, &[0o20i64, 80i64][..]));
        assert_eq!(oct_then_dec(b"7").0, 1);
        assert_eq!(oct_then_dec(b"9").0, 0);
        // '%o' stops at ',', %d then sees no digit
        assert_eq!(oct_then_dec(b"17,77").0, 1);
        assert_eq!(oct_dash_oct(b"4000-7776").0, 2);
        assert_eq!(pound_page(b"## Page 1"), 1);
        assert_eq!(pound_page(b"##Page14"), 1);
        assert_eq!(pound_page(b"## stuff"), 0);
        assert_eq!(b_d_e(b"B3").0, 1);
        assert_eq!(b_d_e(b"B3E2").0, 2);
        assert_eq!(b_d_e(b".5B3").0, 0);
        assert_eq!(e_d_b(b"E2B3").0, 2);
        assert_eq!(org_o_s(b"ORG 1777").0, 1);
        assert_eq!(org_o_s(b"ORG 1777 X").0, 2);
        assert_eq!(cksm_o_o_s(b"CKSM 207-1004").0, 2);
        assert_eq!(cksm_o_o_s(b"CKSM 1-2 X").0, 3);
        assert_eq!(total_llo_s(b"TOTAL 1234").0, 1);
        let (n, v, _) = o_o_o_s(b"3600 0 1234");
        assert_eq!((n, v[0]), (3, 0o3600i64));
        assert_eq!(words(b"a b c d e", 4).0, 4);
        assert_eq!(words(b"  ", 3).0, 0);
        assert_eq!(words(b"X EQU 2000", 4).0, 3);
    }
}
