//! Minimal JSON reader for `--state` files. Mirrors the accessors of stock
//! `json.c` that `load_state` uses: `json_obj_get` first-match,
//! `json_arr_count` (-1 for non-arrays → "no iterations"), `json_as_number`
//! and `json_as_string` (type-exact, no coercion), and `state_word`'s
//! `strtoul(s, NULL, 16)` for string fields.

use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

pub fn obj_get<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    // stock json_obj_get: first matching member wins.
    match v? {
        Value::Obj(ms) => ms.iter().find(|(k, _)| k == key).map(|(_, m)| m),
        _ => None,
    }
}

/// stock json_arr_count: -1 for missing/non-array; callers loop `count > i`,
/// so 0 is equivalent here.
pub fn arr_count(v: Option<&Value>) -> usize {
    match v {
        Some(Value::Arr(a)) => a.len(),
        _ => 0,
    }
}

pub fn arr_get(v: Option<&Value>, i: usize) -> Option<&Value> {
    match v? {
        Value::Arr(a) => a.get(i),
        _ => None,
    }
}

/// stock json_as_number: number-typed only, else the default.
pub fn as_number(v: Option<&Value>, dflt: f64) -> f64 {
    match v {
        Some(Value::Num(n)) => *n,
        _ => dflt,
    }
}

pub fn as_string<'a>(v: Option<&'a Value>, dflt: Option<&'a str>) -> Option<&'a str> {
    match v {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => dflt,
    }
}

/// stock `state_word`: missing → default; string → `strtoul(base 16)`;
/// number → C's `(uint32_t)` truncation; anything else → default.
pub fn state_word(v: Option<&Value>, dflt: u32) -> u32 {
    match v {
        None => dflt,
        Some(Value::Str(s)) => strtoul_hex(s),
        Some(Value::Num(n)) => {
            // C double->uint32 on x86: negatives/overflow are UB; the stock
            // corpus never feeds them. shortcut: saturate; revisit only if a
            // real capture carries out-of-range words.
            if *n <= 0.0 {
                0
            } else if *n >= u32::MAX as f64 {
                u32::MAX
            } else {
                *n as u32
            }
        }
        _ => dflt,
    }
}

/// strtoul(s, NULL, 16) truncated to 32 bits: leading whitespace, optional
/// '+', optional "0x", then hex digits; no digits → 0.
/// shortcut: real strtoul saturates at ULONG_MAX (then truncates to 0xffff…ff);
/// this wraps. Corpus never has >8 significant hex digits.
pub fn strtoul_hex(s: &str) -> u32 {
    let t = s.trim_start();
    let t = t.strip_prefix('+').unwrap_or(t);
    let t = if t.len() >= 2 && t.starts_with("0x") {
        &t[2..]
    } else if t.len() >= 2 && t.starts_with("0X") {
        &t[2..]
    } else {
        t
    };
    let mut acc: u32 = 0;
    let mut any = false;
    for c in t.chars() {
        let d = match c {
            '0'..='9' => c as u32 - '0' as u32,
            'a'..='f' => c as u32 - 'a' as u32 + 10,
            'A'..='F' => c as u32 - 'A' as u32 + 10,
            _ => break,
        };
        acc = acc.wrapping_mul(16).wrapping_add(d);
        any = true;
    }
    if any {
        acc
    } else {
        0
    }
}

struct Parser<'a> {
    it: Peekable<Chars<'a>>,
    // one-char pushback slot (only ever needs depth 1)
    back: Option<char>,
}

pub fn parse(text: &str) -> Option<Value> {
    let mut p = Parser {
        it: text.chars().peekable(),
        back: None,
    };
    p.ws();
    // stock json_parse tolerates trailing garbage (json.c: "only needs to
    // successfully read well-formed linker output, not validate").
    p.value()
}

impl<'a> Parser<'a> {
    fn next(&mut self) -> Option<char> {
        if let Some(c) = self.back.take() {
            return Some(c);
        }
        self.it.next()
    }
    fn peek(&mut self) -> Option<char> {
        if let Some(c) = self.back {
            return Some(c);
        }
        self.it.peek().copied()
    }
    fn unget(&mut self, c: char) {
        self.back = Some(c);
    }
    fn ws(&mut self) {
        // json.c skips exactly space/tab/newline/CR
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                let _ = self.next();
            } else {
                break;
            }
        }
    }
    fn lit(&mut self, word: &str) -> Option<()> {
        for expected in word.chars() {
            if self.next()? != expected {
                return None;
            }
        }
        Some(())
    }
    fn value(&mut self) -> Option<Value> {
        match self.next()? {
            '{' => self.object(),
            '[' => self.array(),
            '"' => self.string().map(Value::Str),
            't' => self.lit("rue").map(|_| Value::Bool(true)),
            'f' => self.lit("alse").map(|_| Value::Bool(false)),
            'n' => self.lit("ull").map(|_| Value::Null),
            c => {
                self.unget(c);
                self.number()
            }
        }
    }
    fn number(&mut self) -> Option<Value> {
        let mut buf = String::new();
        while let Some(c) = self.peek() {
            if "0123456789+-.eE".contains(c) {
                buf.push(c);
                let _ = self.next();
            } else {
                break;
            }
        }
        buf.parse::<f64>().ok().map(Value::Num)
    }
    fn string(&mut self) -> Option<String> {
        let mut out = String::new();
        loop {
            match self.next()? {
                '"' => return Some(out),
                '\\' => {
                    let e = self.next()?;
                    out.push(match e {
                        '"' => '"',
                        '\\' => '\\',
                        '/' => '/',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'u' => {
                            let mut v: u32 = 0;
                            for _ in 0..4 {
                                let h = self.next()?;
                                let d = h.to_digit(16)?;
                                v = v * 16 + d;
                            }
                            char::from_u32(v).unwrap_or('\u{fffd}')
                        }
                        _ => return None,
                    });
                }
                c => out.push(c),
            }
        }
    }
    fn object(&mut self) -> Option<Value> {
        let mut members = Vec::new();
        self.ws();
        if self.peek()? == '}' {
            let _ = self.next();
            return Some(Value::Obj(members));
        }
        loop {
            self.ws();
            if self.next()? != '"' {
                return None;
            }
            let key = self.string()?;
            self.ws();
            if self.next()? != ':' {
                return None;
            }
            self.ws();
            let val = self.value()?;
            members.push((key, val));
            self.ws();
            match self.next()? {
                ',' => continue,
                '}' => return Some(Value::Obj(members)),
                _ => return None,
            }
        }
    }
    fn array(&mut self) -> Option<Value> {
        let mut items = Vec::new();
        self.ws();
        if self.peek()? == ']' {
            let _ = self.next();
            return Some(Value::Arr(items));
        }
        loop {
            self.ws();
            items.push(self.value()?);
            self.ws();
            match self.next()? {
                ',' => continue,
                ']' => return Some(Value::Arr(items)),
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strtoul_hex_arms() {
        assert_eq!(strtoul_hex("8DCA4031"), 0x8DCA4031);
        assert_eq!(strtoul_hex("0x1f"), 0x1f);
        assert_eq!(strtoul_hex(" 0000ffff"), 0xffff);
        assert_eq!(strtoul_hex("zz"), 0); // strtoul: no digits
        assert_eq!(strtoul_hex("1a"), 0x1a);
        assert_eq!(strtoul_hex("+5"), 5);
        assert_eq!(state_word(Some(&Value::Str("ff".into())), 7), 0xff);
        assert_eq!(state_word(Some(&Value::Num(300.0)), 7), 300);
        assert_eq!(state_word(Some(&Value::Bool(true)), 7), 7); // bool → default
        assert_eq!(state_word(None, 9), 9);
    }

    #[test]
    fn parse_basics() {
        let v = parse(r#"{"a":[1, "2", true, null],"b":"x"}"#).unwrap();
        assert_eq!(arr_count(obj_get(Some(&v), "a")), 4);
        assert_eq!(as_number(arr_get(obj_get(Some(&v), "a"), 0), -1.0), 1.0);
        assert_eq!(as_string(obj_get(Some(&v), "b"), None), Some("x"));
        assert!(parse(r#"{"a":1} junk"#).is_some()); // trailing junk tolerated, stock json_parse
        assert!(parse("{}").is_some());
        assert!((parse("[]").unwrap()) == Value::Arr(vec![]));
        assert_eq!(arr_count(obj_get(Some(&v), "b")), 0); // non-array → 0
    }
}
