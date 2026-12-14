//! Minimal recursive-descent JSON parser, ported verbatim from stock
//! `yaGPC2/src/json.c` — scoped to what symbolTable/ageharness need (a
//! generic tagged-value tree), *not* a general JSON library. Deliberately
//! stock, NOT a serde-style rewrite: the quirks are the contract. Pinned
//! divergences from strict JSON (all goldens + poison-tested):
//!
//! * trailing garbage after a valid document is TOLERATED (stock comment:
//!   "only needs to successfully read well-formed linker output").
//! * a NUL byte in the input terminates the document (C string semantics).
//! * `\uXXXX` lone surrogates are re-encoded CESU-8 (3-byte UTF-8 of the
//!   surrogate value, invalid UTF-8); a high surrogate followed by
//!   `\uDCxx` composes the pair; other escapes beyond `"/\bfnrt` fail.
//! * number grammar is lax (`"1e"` → 1, `"0x10"` → the *strtod* of the
//!   remainder, so 16); whitespace is only space/tab/LF/CR.
//! * duplicate object keys are kept in insertion order; `obj_get` finds
//!   the FIRST.

use crate::strnum::strtod;

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    /// Raw decoded bytes — stock `char *strVal`; may hold CESU-8 surrogates.
    String(Vec<u8>),
    Array(Vec<JsonValue>),
    /// (key, value) in insertion order — stock JsonMember linked list.
    Object(Vec<(Vec<u8>, JsonValue)>),
}

struct Parser<'a> {
    d: &'a [u8],
    p: usize,
    ok: bool,
}

impl<'a> Parser<'a> {
    fn ch(&self) -> u8 {
        // C `*ps->p`: at/after end behaves as NUL.
        if self.p < self.d.len() { self.d[self.p] } else { 0 }
    }
    fn starts_with(&self, s: &[u8]) -> bool {
        self.d[self.p.min(self.d.len())..].starts_with(s)
    }
    fn skip_ws(&mut self) {
        while matches!(self.ch(), b' ' | b'\t' | b'\n' | b'\r') {
            self.p += 1;
        }
    }
    fn fail(&mut self) {
        self.ok = false;
    }
    fn expect_char(&mut self, c: u8) -> bool {
        if self.ch() != c {
            self.fail();
            return false;
        }
        self.p += 1;
        true
    }
}

/// Append a UTF-8 encoding of `cp` — stock append_utf8, which encodes
/// surrogates as ordinary 3-byte values (CESU-8), no validation.
fn append_utf8(buf: &mut Vec<u8>, cp: u32) {
    if cp < 0x80 {
        buf.push(cp as u8);
    } else if cp < 0x800 {
        buf.push(0xC0 | (cp >> 6) as u8);
        buf.push(0x80 | (cp as u8 & 0x3F));
    } else if cp < 0x10000 {
        buf.push(0xE0 | (cp >> 12) as u8);
        buf.push(0x80 | ((cp >> 6) as u8 & 0x3F));
        buf.push(0x80 | (cp as u8 & 0x3F));
    } else {
        buf.push(0xF0 | (cp >> 18) as u8);
        buf.push(0x80 | ((cp >> 12) as u8 & 0x3F));
        buf.push(0x80 | ((cp >> 6) as u8 & 0x3F));
        buf.push(0x80 | (cp as u8 & 0x3F));
    }
}

fn hex4(ps: &mut Parser) -> u32 {
    let mut v: u32 = 0;
    for _ in 0..4 {
        let c = ps.ch();
        let d = if c.is_ascii_digit() {
            (c - b'0') as u32
        } else if c.is_ascii_hexdigit() && c.is_ascii_lowercase() {
            10 + (c - b'a') as u32
        } else if c.is_ascii_hexdigit() {
            10 + (c - b'A') as u32
        } else {
            ps.fail();
            return 0;
        };
        v = v * 16 + d;
        ps.p += 1;
    }
    v
}

fn parse_string_raw(ps: &mut Parser) -> Option<Vec<u8>> {
    if !ps.expect_char(b'"') {
        return None;
    }
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let c = ps.ch();
        if c == 0 {
            ps.fail();
            return None;
        }
        if c == b'"' {
            ps.p += 1;
            break;
        }
        if c == b'\\' {
            ps.p += 1;
            let e = ps.ch();
            if e == b'u' {
                ps.p += 1; // past 'u' (stock `case 'u': ps->p++`)
                let mut cp = hex4(ps);
                if !ps.ok {
                    return None;
                }
                if (0xD800..=0xDBFF).contains(&cp) && ps.ch() == b'\\' && ps.d.get(ps.p + 1) == Some(&b'u') {
                    ps.p += 2;
                    let lo = hex4(ps);
                    if !ps.ok {
                        return None;
                    }
                    if (0xDC00..=0xDFFF).contains(&lo) {
                        cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                    }
                }
                append_utf8(&mut buf, cp);
                continue; // hex4 already left p past the escape
            }
            let lit = match e {
                b'"' => Some(b'"'),
                b'\\' => Some(b'\\'),
                b'/' => Some(b'/'),
                b'b' => Some(0x08),
                b'f' => Some(0x0C),
                b'n' => Some(b'\n'),
                b'r' => Some(b'\r'),
                b't' => Some(b'\t'),
                _ => {
                    ps.fail();
                    return None;
                }
            };
            append_utf8(&mut buf, lit.unwrap() as u32);
            ps.p += 1; // past the escape char (stock per-case ps->p++)
        } else {
            buf.push(c);
            ps.p += 1;
        }
    }
    Some(buf)
}

fn parse_object(ps: &mut Parser) -> JsonValue {
    let mut members: Vec<(Vec<u8>, JsonValue)> = Vec::new();
    ps.p += 1; // '{'
    ps.skip_ws();
    if ps.ch() == b'}' {
        ps.p += 1;
        return JsonValue::Object(members);
    }
    loop {
        ps.skip_ws();
        let key = match parse_string_raw(ps) {
            Some(k) => k,
            None => return JsonValue::Object(members),
        };
        ps.skip_ws();
        if !ps.expect_char(b':') {
            return JsonValue::Object(members);
        }
        ps.skip_ws();
        let val = parse_value(ps);
        if !ps.ok {
            return JsonValue::Object(members);
        }
        members.push((key, val));
        ps.skip_ws();
        if ps.ch() == b',' {
            ps.p += 1;
            continue;
        }
        if ps.ch() == b'}' {
            ps.p += 1;
            break;
        }
        ps.fail();
        break;
    }
    JsonValue::Object(members)
}

fn parse_array(ps: &mut Parser) -> JsonValue {
    let mut items: Vec<JsonValue> = Vec::new();
    ps.p += 1; // '['
    ps.skip_ws();
    if ps.ch() == b']' {
        ps.p += 1;
        return JsonValue::Array(items);
    }
    loop {
        ps.skip_ws();
        let item = parse_value(ps);
        if !ps.ok {
            return JsonValue::Array(items);
        }
        items.push(item);
        ps.skip_ws();
        if ps.ch() == b',' {
            ps.p += 1;
            continue;
        }
        if ps.ch() == b']' {
            ps.p += 1;
            break;
        }
        ps.fail();
        break;
    }
    JsonValue::Array(items)
}

fn parse_number(ps: &mut Parser) -> Option<f64> {
    let start = ps.p;
    if ps.ch() == b'-' {
        ps.p += 1;
    }
    while ps.ch().is_ascii_digit() {
        ps.p += 1;
    }
    if ps.ch() == b'.' {
        ps.p += 1;
        while ps.ch().is_ascii_digit() {
            ps.p += 1;
        }
    }
    if ps.ch() == b'e' || ps.ch() == b'E' {
        ps.p += 1;
        if ps.ch() == b'+' || ps.ch() == b'-' {
            ps.p += 1;
        }
        while ps.ch().is_ascii_digit() {
            ps.p += 1;
        }
    }
    if ps.p == start {
        ps.fail();
        return None;
    }
    // strtod over the REST of the buffer, exactly like stock strtod(start).
    Some(strtod(&ps.d[start..]))
}

fn parse_value(ps: &mut Parser) -> JsonValue {
    ps.skip_ws();
    let c = ps.ch();
    if c == b'{' {
        return parse_object(ps);
    }
    if c == b'[' {
        return parse_array(ps);
    }
    if c == b'"' {
        return match parse_string_raw(ps) {
            Some(s) => JsonValue::String(s),
            None => JsonValue::Null,
        };
    }
    if ps.starts_with(b"true") {
        ps.p += 4;
        return JsonValue::Bool(true);
    }
    if ps.starts_with(b"false") {
        ps.p += 5;
        return JsonValue::Bool(false);
    }
    if ps.starts_with(b"null") {
        ps.p += 4;
        return JsonValue::Null;
    }
    if c == b'-' || c.is_ascii_digit() {
        return match parse_number(ps) {
            Some(v) => JsonValue::Number(v),
            None => JsonValue::Null,
        };
    }
    ps.fail();
    JsonValue::Null
}

/// Parse `text` (C string semantics: a NUL byte truncates). Returns None
/// on a malformed document; trailing garbage is tolerated by design.
pub fn json_parse(text: &[u8]) -> Option<JsonValue> {
    let text = match text.iter().position(|&b| b == 0) {
        Some(i) => &text[..i],
        None => text,
    };
    let mut ps = Parser { d: text, p: 0, ok: true };
    let v = parse_value(&mut ps);
    if !ps.ok {
        return None;
    }
    Some(v)
}

/// C-string view of a decoded string value: bytes up to the first NUL
/// (what stock `strlen(strVal)` sees in the golden dump; a `\u0000`
/// truncates the printed view, the value keeps the full bytes).
pub fn cstr_view(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(i) => &s[..i],
        None => s,
    }
}

impl JsonValue {
    /// Stock json_obj_get: first member with this key, None if not an
    /// object / missing.
    pub fn obj_get(&self, key: &[u8]) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    /// Stock json_arr_count: -1 when not an array (Rust: None).
    pub fn arr_count(&self) -> Option<i32> {
        match self {
            JsonValue::Array(a) => Some(a.len() as i32),
            _ => None,
        }
    }
    pub fn arr_get(&self, idx: usize) -> Option<&JsonValue> {
        match self {
            JsonValue::Array(a) => a.get(idx),
            _ => None,
        }
    }
    pub fn as_number(&self, default: f64) -> f64 {
        match self {
            JsonValue::Number(n) => *n,
            _ => default,
        }
    }
    pub fn as_string<'a>(&'a self, default: &'a [u8]) -> &'a [u8] {
        match self {
            JsonValue::String(s) => s,
            _ => default,
        }
    }
    pub fn is_null_or_missing(&self) -> bool {
        matches!(self, JsonValue::Null)
    }
}
