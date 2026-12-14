//! Port of stock `json.c` (yaGPC2 support tier) — the same minimal
//! recursive-descent parser, quirks intact. Private to this crate until a
//! later batch unifies it with `yashuttle-support::json` (built from the
//! same stock file; byte-identical observable grammar).
//!
//! Pinned quirks (all golden-verified via the symtab/srcmap goldens):
//! - Input is C-string bytes: parsing sees only the bytes up to the first
//!   NUL (`parse` truncates there, exactly like stock callers' buffers).
//! - Trailing garbage after one complete value is ACCEPTED (stock parser
//!   never checks end-of-input).
//! - Numbers run the scanned prefix through C-lexical `strtod` (see
//!   `strnum`), so `1e` parses as 1, and a hex token like `0x10` fails
//!   the scan loop's trailing `x` before `,`/`}` — malformed document.
//! - Lone surrogates in `\u` encode to CESU-8 3-byte forms; valid pairs
//!   combine to real UTF-8; duplicate object keys kept, `obj_get` = first.

use crate::strnum::c_strtod;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    Str(Vec<u8>),
    Arr(Vec<JsonValue>),
    /// insertion order preserved, duplicates kept
    Obj(Vec<(Vec<u8>, JsonValue)>),
}

impl JsonValue {
    pub fn obj_get<'a>(&'a self, key: &[u8]) -> Option<&'a JsonValue> {
        match self {
            JsonValue::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    /// stock returns -1 for a non-array
    pub fn arr_count(&self) -> i32 {
        match self {
            JsonValue::Arr(a) => a.len() as i32,
            _ => -1,
        }
    }
    pub fn arr_get(&self, idx: usize) -> Option<&JsonValue> {
        match self {
            JsonValue::Arr(a) => a.get(idx),
            _ => None,
        }
    }
    pub fn as_number(&self, default: f64) -> f64 {
        match self {
            JsonValue::Number(v) => *v,
            _ => default,
        }
    }
    pub fn as_string<'a>(&'a self, default: &'a [u8]) -> &'a [u8] {
        match self {
            JsonValue::Str(s) => s,
            _ => default,
        }
    }
    pub fn is_null_or_missing(v: Option<&JsonValue>) -> bool {
        matches!(v, None | Some(JsonValue::Null))
    }
}

struct Ps<'a> {
    d: &'a [u8],
    p: usize,
    ok: bool,
}

impl Ps<'_> {
    fn at(&self) -> u8 {
        *self.d.get(self.p).unwrap_or(&0)
    }
    fn skip_ws(&mut self) {
        while matches!(self.at(), b' ' | b'\t' | b'\n' | b'\r') {
            self.p += 1;
        }
    }
    fn expect(&mut self, c: u8) -> bool {
        if self.at() != c {
            self.ok = false;
            return false;
        }
        self.p += 1;
        true
    }
}

fn append_cp(buf: &mut Vec<u8>, cp: u32) {
    // stock append_utf8: manual CESU-style encode — lone surrogates get
    // the 3-byte form rather than being rejected.
    if cp < 0x80 {
        buf.push(cp as u8);
    } else if cp < 0x800 {
        buf.push(0xC0 | (cp >> 6) as u8);
        buf.push(0x80 | (cp & 0x3F) as u8);
    } else if cp < 0x10000 {
        buf.push(0xE0 | (cp >> 12) as u8);
        buf.push(0x80 | ((cp >> 6) & 0x3F) as u8);
        buf.push(0x80 | (cp & 0x3F) as u8);
    } else {
        buf.push(0xF0 | (cp >> 18) as u8);
        buf.push(0x80 | ((cp >> 12) & 0x3F) as u8);
        buf.push(0x80 | ((cp >> 6) & 0x3F) as u8);
        buf.push(0x80 | (cp & 0x3F) as u8);
    }
}

fn hex4(ps: &mut Ps) -> u32 {
    let mut v = 0u32;
    for _ in 0..4 {
        let c = ps.at();
        let d = match c {
            b'0'..=b'9' => (c - b'0') as u32,
            b'a'..=b'f' => 10 + (c - b'a') as u32,
            b'A'..=b'F' => 10 + (c - b'A') as u32,
            _ => {
                ps.ok = false;
                return 0;
            }
        };
        v = v * 16 + d;
        ps.p += 1;
    }
    v
}

fn parse_string_raw(ps: &mut Ps) -> Option<Vec<u8>> {
    if !ps.expect(b'"') {
        return None;
    }
    let mut buf: Vec<u8> = Vec::new();
    loop {
        // NUL ends the loop as "unterminated" — but NUL can only be the
        // truncation point, since `parse` cut the input there already.
        let c = ps.at();
        if c == 0 {
            ps.ok = false;
            return None;
        }
        if c == b'"' {
            ps.p += 1;
            break;
        }
        if c == b'\\' {
            ps.p += 1;
            let e = ps.at();
            match e {
                b'"' => {
                    buf.push(b'"');
                    ps.p += 1;
                }
                b'\\' => {
                    buf.push(b'\\');
                    ps.p += 1;
                }
                b'/' => {
                    buf.push(b'/');
                    ps.p += 1;
                }
                b'b' => {
                    buf.push(0x08);
                    ps.p += 1;
                }
                b'f' => {
                    buf.push(0x0C);
                    ps.p += 1;
                }
                b'n' => {
                    buf.push(b'\n');
                    ps.p += 1;
                }
                b'r' => {
                    buf.push(b'\r');
                    ps.p += 1;
                }
                b't' => {
                    buf.push(b'\t');
                    ps.p += 1;
                }
                b'u' => {
                    ps.p += 1;
                    let mut cp = hex4(ps);
                    if !ps.ok {
                        return None;
                    }
                    if (0xD800..=0xDBFF).contains(&cp)
                        && ps.d.get(ps.p) == Some(&b'\\')
                        && ps.d.get(ps.p + 1) == Some(&b'u')
                    {
                        ps.p += 2;
                        let lo = hex4(ps);
                        if !ps.ok {
                            return None;
                        }
                        if (0xDC00..=0xDFFF).contains(&lo) {
                            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                        }
                    }
                    append_cp(&mut buf, cp);
                }
                _ => {
                    ps.ok = false;
                    return None;
                }
            }
        } else {
            buf.push(c);
            ps.p += 1;
        }
    }
    Some(buf)
}

fn parse_value(ps: &mut Ps) -> Option<JsonValue> {
    ps.skip_ws();
    let c = ps.at();
    if c == b'{' {
        return parse_object(ps);
    }
    if c == b'[' {
        return parse_array(ps);
    }
    if c == b'"' {
        let s = parse_string_raw(ps)?;
        return Some(JsonValue::Str(s));
    }
    if ps.d[ps.p..].starts_with(b"true") {
        ps.p += 4;
        return Some(JsonValue::Bool(true));
    }
    if ps.d[ps.p..].starts_with(b"false") {
        ps.p += 5;
        return Some(JsonValue::Bool(false));
    }
    if ps.d[ps.p..].starts_with(b"null") {
        ps.p += 4;
        return Some(JsonValue::Null);
    }
    if c == b'-' || c.is_ascii_digit() {
        return parse_number(ps);
    }
    ps.ok = false;
    None
}

fn parse_object(ps: &mut Ps) -> Option<JsonValue> {
    let mut members = Vec::new();
    ps.p += 1; // '{'
    ps.skip_ws();
    if ps.at() == b'}' {
        ps.p += 1;
        return Some(JsonValue::Obj(members));
    }
    loop {
        ps.skip_ws();
        let key = match parse_string_raw(ps) {
            Some(k) => k,
            None => return Some(JsonValue::Obj(members)),
        };
        ps.skip_ws();
        if !ps.expect(b':') {
            return Some(JsonValue::Obj(members));
        }
        ps.skip_ws();
        let val = match parse_value(ps) {
            Some(v) => v,
            None => return Some(JsonValue::Obj(members)),
        };
        members.push((key, val));
        ps.skip_ws();
        if ps.at() == b',' {
            ps.p += 1;
            continue;
        }
        if ps.at() == b'}' {
            ps.p += 1;
            break;
        }
        ps.ok = false;
        break;
    }
    Some(JsonValue::Obj(members))
}

fn parse_array(ps: &mut Ps) -> Option<JsonValue> {
    let mut items = Vec::new();
    ps.p += 1; // '['
    ps.skip_ws();
    if ps.at() == b']' {
        ps.p += 1;
        return Some(JsonValue::Arr(items));
    }
    loop {
        ps.skip_ws();
        let item = match parse_value(ps) {
            Some(v) => v,
            None => return Some(JsonValue::Arr(items)),
        };
        items.push(item);
        ps.skip_ws();
        if ps.at() == b',' {
            ps.p += 1;
            continue;
        }
        if ps.at() == b']' {
            ps.p += 1;
            break;
        }
        ps.ok = false;
        break;
    }
    Some(JsonValue::Arr(items))
}

fn parse_number(ps: &mut Ps) -> Option<JsonValue> {
    let start = ps.p;
    if ps.at() == b'-' {
        ps.p += 1;
    }
    while ps.at().is_ascii_digit() {
        ps.p += 1;
    }
    if ps.at() == b'.' {
        ps.p += 1;
        while ps.at().is_ascii_digit() {
            ps.p += 1;
        }
    }
    if matches!(ps.at(), b'e' | b'E') {
        ps.p += 1;
        if matches!(ps.at(), b'+' | b'-') {
            ps.p += 1;
        }
        while ps.at().is_ascii_digit() {
            ps.p += 1;
        }
    }
    if ps.p == start {
        ps.ok = false;
        return None;
    }
    // stock strtod(start, NULL): sees the buffer from `start` onward, so
    // it can read past the scanned token (e.g. into trailing garbage).
    Some(JsonValue::Number(c_strtod(&ps.d[start..])))
}

/// Stock `json_parse`: NULL on a malformed document; trailing garbage
/// after the first complete value is tolerated. Input is treated as a C
/// string — bytes from the first NUL on are invisible.
pub fn json_parse(text: &[u8]) -> Option<JsonValue> {
    let cut = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let mut ps = Ps {
        d: &text[..cut],
        p: 0,
        ok: true,
    };
    let v = parse_value(&mut ps);
    if !ps.ok {
        return None;
    }
    v
}
