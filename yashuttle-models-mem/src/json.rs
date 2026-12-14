//! Minimal JSON reader/writer for the capture files this crate dumps and
//! reloads (mmu<N>.json, mtu.json).  Stock uses json.c; only the shapes
//! these dumps produce are parsed — objects of numbers, nested arrays,
//! integers and %.3f/decimal floats.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
    Bool(bool),
    Null,
}

pub fn obj_get<'a>(v: &'a Json, key: &str) -> Option<&'a Json> {
    if let Json::Obj(items) = v {
        items.iter().find(|(k, _)| k == key).map(|(_, x)| x)
    } else {
        None
    }
}

pub fn as_num(v: Option<&Json>, d: f64) -> f64 {
    match v {
        Some(Json::Num(n)) => *n,
        Some(Json::Bool(b)) => *b as i32 as f64,
        _ => d,
    }
}

pub fn arr_get(v: Option<&Json>, i: usize) -> Option<&Json> {
    if let Some(Json::Arr(a)) = v {
        a.get(i)
    } else {
        None
    }
}
pub fn arr_count(v: Option<&Json>) -> i32 {
    if let Some(Json::Arr(a)) = v {
        a.len() as i32
    } else {
        -1
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<Json> {
        self.ws();
        match self.b.get(self.i)? {
            b'{' => self.obj(),
            b'[' => self.arr(),
            b'"' => self.string().map(Json::Str),
            b't' => self.lit("true").map(|_| Json::Bool(true)),
            b'f' => self.lit("false").map(|_| Json::Bool(false)),
            b'n' => self.lit("null").map(|_| Json::Null),
            _ => self.num(),
        }
    }
    fn lit(&mut self, s: &str) -> Option<()> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Some(())
        } else {
            None
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i)? != &b'"' {
            return None;
        }
        self.i += 1;
        let start = self.i;
        while self.i < self.b.len() && self.b[self.i] != b'"' {
            if self.b[self.i] == b'\\' {
                self.i += 1;
            }
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?.to_string();
        self.i += 1;
        Some(s)
    }
    fn num(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len()
            && (self.b[self.i] as char).is_ascii()
            && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        s.parse::<f64>().ok().map(Json::Num)
    }
    fn arr(&mut self) -> Option<Json> {
        self.i += 1; // [
        let mut a = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(Json::Arr(a));
        }
        loop {
            a.push(self.value()?);
            self.ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(Json::Arr(a));
                }
                _ => return None,
            }
        }
    }
    fn obj(&mut self) -> Option<Json> {
        self.i += 1; // {
        let mut o = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(Json::Obj(o));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            if self.b.get(self.i)? != &b':' {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            o.push((k, v));
            self.ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(Json::Obj(o));
                }
                _ => return None,
            }
        }
    }
}

pub fn parse(text: &str) -> Option<Json> {
    let mut p = P {
        b: text.as_bytes(),
        i: 0,
    };
    p.value()
}
