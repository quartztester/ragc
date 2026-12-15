//! Port of yaASMexpression.py (hround lives in pyfmt) plus the shared
//! insertion-ordered map and the constants-dictionary value model.

use crate::pyfmt::*;
use std::collections::HashMap;

/// Python dict with insertion-order iteration (all iteration order in the
/// ported code is dict order).
pub struct OrderMap<T> {
    keys: Vec<String>,
    idx: HashMap<String, usize>,
    vals: Vec<T>,
}

impl<T> Default for OrderMap<T> {
    fn default() -> Self {
        OrderMap { keys: Vec::new(), idx: HashMap::new(), vals: Vec::new() }
    }
}

impl<T> OrderMap<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, key: &str, val: T) {
        if let Some(&i) = self.idx.get(key) {
            self.vals[i] = val; // Python: update keeps original position
        } else {
            self.idx.insert(key.to_string(), self.vals.len());
            self.keys.push(key.to_string());
            self.vals.push(val);
        }
    }
    pub fn get(&self, key: &str) -> Option<&T> {
        self.idx.get(key).map(|&i| &self.vals[i])
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut T> {
        self.idx.get(key).map(|&i| &mut self.vals[i])
    }
    pub fn contains_key(&self, key: &str) -> bool {
        self.idx.contains_key(key)
    }
    pub fn len(&self) -> usize {
        self.vals.len()
    }
    pub fn is_empty(&self) -> bool {
        self.vals.is_empty()
    }
    pub fn keys(&self) -> &[String] {
        &self.keys
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &T)> {
        self.keys.iter().map(move |k| (k, &self.vals[self.idx[k]]))
    }
}

/// A value in the `constants` dictionary: either an EQU/REQ numeric
/// number/scale dict (with lazily compiled matcher identity `pat`) or a
/// DEQS/DEQD list ["DEQS", dm, ds, dloc(, extra)].
#[derive(Clone, Debug)]
pub enum ConstVal {
    Num(ConstNum),
    Deq(Vec<String>), // includes kind at index 0
}

#[derive(Clone, Debug)]
pub struct ConstNum {
    pub number: Num,
    pub scale: Option<i64>,
    /// Identity of lazily-compiled pat1/pat2: Python caches re.Pattern
    /// objects inside the shared dict, and mangledSymbols uses dict
    /// equality (patterns compare by identity).  Same pat id == same
    /// compiled-once object.
    pub pat: Option<u64>,
}

impl ConstNum {
    pub fn new(number: Num) -> ConstNum {
        ConstNum { number, scale: None, pat: None }
    }
    /// Python `==` on two constants{} dict values (mangledSymbols index()).
    pub fn py_eq(&self, other: &ConstNum) -> bool {
        self.scale == other.scale
            && self.pat == other.pat
            && num_eq(&self.number, &other.number)
    }
    /// str() for error messages / tables (dict repr, insertion order).
    pub fn py_repr_dict(&self) -> String {
        let mut s = format!("{{'number': {}", self.number.py_str());
        if let Some(sc) = self.scale {
            let _ = std::fmt::write(&mut s, format_args!(", 'scale': {}", sc));
        }
        s.push('}');
        s
    }
}

// ---------------------------------------------------------------- tokenizing

#[derive(Clone, Debug)]
pub struct TokNum {
    pub number: Num,
    pub scale: Option<i64>,
}

#[derive(Clone, Debug)]
pub enum Tok {
    Num(TokNum),
    /// binary/unary operator: "*", "/", "B+", "B-", "U+", "U-" or "**"
    Op(&'static str),
    Open,
    Close,
    /// {"token": ")", "scale": n}
    CloseScale(i64),
    /// {"scale": n} (RPN-only)
    ScaleOnly(i64),
    Sym(String),
}

impl Tok {
    fn py_repr(&self) -> String {
        match self {
            Tok::Num(n) => toknum_repr(n),
            Tok::Op(s) => format!("'{}'", s),
            Tok::Open => "'('".into(),
            Tok::Close => "')'".into(),
            Tok::CloseScale(s) => format!("{{'token': ')', 'scale': {}}}", s),
            Tok::ScaleOnly(s) => format!("{{'scale': {}}}", s),
            Tok::Sym(s) => format!("'{}'", s),
        }
    }
    pub fn list_repr(tokens: &[Tok]) -> String {
        let parts: Vec<String> = tokens.iter().map(|t| t.py_repr()).collect();
        format!("[{}]", parts.join(", "))
    }
}

fn toknum_repr(n: &TokNum) -> String {
    let mut s = format!("{{'number': {}", n.number.py_str());
    if let Some(sc) = n.scale {
        let _ = std::fmt::write(&mut s, format_args!(", 'scale': {}", sc));
    }
    s.push('}');
    s
}

fn is_dig(c: Option<char>) -> bool {
    matches!(c, Some(c) if c.is_ascii_digit())
}

/// pullNumber(): leading substring is a numeric literal (with optional
/// E/B suffixes).  Returns (number, bexp, rest, error).
pub fn pull_number(string: &str) -> (Num, Option<i64>, String, String) {
    let ch: Vec<char> = string.chars().collect();
    let mut i = 0usize;
    let mut number = String::new();
    if matches!(ch.first(), Some('-') | Some('+')) {
        number.push(ch[0]);
        i = 1;
    }
    let mut bexp = String::new();
    let mut pre = false;
    let mut post = false;
    let mut b = true;
    let mut e = true;
    let mut error = String::new();
    while is_dig(ch.get(i).copied()) {
        number.push(ch[i]);
        i += 1;
        pre = true;
    }
    if matches!(ch.get(i), Some('.')) {
        number.push('.');
        i += 1;
    }
    while is_dig(ch.get(i).copied()) {
        number.push(ch[i]);
        i += 1;
        post = true;
    }
    if matches!(ch.get(i), Some('B')) {
        bexp.push('B');
        b = false;
        i += 1;
        if matches!(ch.get(i), Some('-') | Some('+')) {
            bexp.push(ch[i]);
            i += 1;
        }
        while is_dig(ch.get(i).copied()) {
            bexp.push(ch[i]);
            i += 1;
            b = true;
        }
    }
    if matches!(ch.get(i), Some('E')) {
        number.push('E');
        e = false;
        i += 1;
        if matches!(ch.get(i), Some('-') | Some('+')) {
            number.push(ch[i]);
            i += 1;
        }
        while is_dig(ch.get(i).copied()) {
            number.push(ch[i]);
            i += 1;
            e = true;
        }
    }
    if bexp.is_empty() && matches!(ch.get(i), Some('B')) {
        bexp.push('B');
        b = false;
        i += 1;
        if matches!(ch.get(i), Some('-') | Some('+')) {
            bexp.push(ch[i]);
            i += 1;
        }
        while is_dig(ch.get(i).copied()) {
            bexp.push(ch[i]);
            i += 1;
            b = true;
        }
    }
    let rest: String = ch[i..].iter().collect();
    if !pre && !post {
        error = "No digits in number".into();
    } else if !b {
        error = "No digits in scale".into();
    } else if !e {
        error = "No digits in exponent".into();
    } else {
        match py_float(&number) {
            Some(f) => {
                // number = float(number); if number.is_integer(): int(...)
                if f.fract() == 0.0 && f.is_finite() {
                    return (Num::I(f as i128), None, rest, String::new())
                        .into_ret(bexp, error);
                }
                return (Num::F(f), None, rest, String::new()).into_ret(bexp, error);
            }
            None => error = "Not a number".into(),
        }
    }
    (Num::I(0), None, rest, error)
}

// Tiny helper to keep the bexp post-processing single-sited.
trait IntoRet {
    fn into_ret(self, bexp: String, error: String) -> (Num, Option<i64>, String, String);
}
impl IntoRet for (Num, Option<i64>, String, String) {
    fn into_ret(self, bexp: String, error: String) -> (Num, Option<i64>, String, String) {
        let (number, _, rest, _) = self;
        let bexpv = if !bexp.is_empty() && error.is_empty() {
            match py_int(&bexp[1..], 10) {
                Some(v) => Some(v as i64),
                None => return (Num::I(0), None, rest, "Not a number".into()),
            }
        } else {
            None
        };
        (number, bexpv, rest, error)
    }
}

/// yaTokenize(): stock semantics token for token.
pub fn ya_tokenize(string: &str) -> (Vec<Tok>, String) {
    let raw_string = string.to_string();
    let _ = raw_string; // (stock only uses it in the rawscale NameError bug)
    let mut tokens: Vec<Tok> = Vec::new();
    let mut error = String::new();
    let mut s: Vec<char> = string.chars().collect();
    while !s.is_empty() {
        if matches!(s[0], ' ' | '\t' | '\n' | '\r') {
            s.remove(0);
        } else if s.starts2('*', '*') {
            tokens.push(Tok::Op("**"));
            s.drain(0..2);
        } else if matches!(s[0], '*' | '/' | '(' | ')') {
            tokens.push(match s[0] {
                '(' => Tok::Open,
                ')' => Tok::Close,
                '*' => Tok::Op("*"),
                _ => Tok::Op("/"),
            });
            s.remove(0);
        } else if is_dig(s.get(0).copied()) || s[0] == '.' {
            let ss: String = s.iter().collect();
            let (number, bexp, rest, err) = pull_number(&ss);
            if !err.is_empty() {
                error = err;
                break;
            }
            tokens.push(Tok::Num(TokNum { number, scale: bexp }));
            s = rest.chars().collect();
        } else if matches!(s[0], '-' | '+') {
            let prev_binary_ok = match tokens.last() {
                None => false,
                Some(Tok::Op(o)) => !matches!(*o, "*" | "/" | "B+" | "B-"),
                Some(Tok::Open) => false,
                Some(_) => true, // Num / Close / CloseScale / Sym
            };
            // stock: tokens[-1] not in ["", "*", "/", "(", "B+", "B-"]
            //  -> binary; Sym counts as "not in" -> binary.
            if prev_binary_ok {
                tokens.push(Tok::Op(if s[0] == '-' { "B-" } else { "B+" }));
                s.remove(0);
            } else if is_dig(s.get(1).copied()) || s.get(1) == Some(&'.') {
                let ss: String = s.iter().collect();
                let (number, bexp, rest, err) = pull_number(&ss);
                if !err.is_empty() {
                    error = err;
                    break;
                }
                tokens.push(Tok::Num(TokNum { number, scale: bexp }));
                s = rest.chars().collect();
            } else {
                tokens.push(Tok::Op(if s[0] == '-' { "U-" } else { "U+" }));
                s.remove(0);
            }
        } else if s[0] == 'B'
            && !s.starts2('B', '(')
            && matches!(tokens.last(), Some(Tok::Close) | Some(Tok::CloseScale(_)))
        {
            // stock checks tokens[-1] == ")" only; a CloseScale dict is
            // != ")" so it takes the symbol path... replicate exactly:
            if !matches!(tokens.last(), Some(Tok::Close)) {
                // dict != ")" -> falls through to the alpha branch below
                let mut token = s[0].to_string();
                s.remove(0);
                while matches!(s.first(), Some('.') | Some('#')) || is_dig(s.first().copied()) || matches!(s.first(), Some(c) if c.is_ascii_alphanumeric()) {
                    token.push(s[0]);
                    s.remove(0);
                }
                tokens.push(Tok::Sym(token));
                continue;
            }
            let mut bexp = String::from("B");
            s.remove(0);
            if matches!(s.first(), Some('-') | Some('+')) {
                bexp.push(s[0]);
                s.remove(0);
            }
            while is_dig(s.first().copied()) {
                bexp.push(s[0]);
                s.remove(0);
            }
            match py_int(&bexp[1..], 10) {
                Some(v) => {
                    let top = tokens.len() - 1;
                    tokens[top] = Tok::CloseScale(v as i64);
                }
                None => {
                    // Stock reaches an uncaught NameError here (undefined
                    // `rawscale`) -> whole assembler exits 1.
                    eprintln!("Traceback (most recent call last):");
                    eprintln!("NameError: name 'rawscale' is not defined");
                    std::process::exit(1);
                }
            }
        } else if s[0].is_ascii_alphabetic() {
            let mut token = s[0].to_string();
            s.remove(0);
            while matches!(s.first(), Some('.') | Some('#'))
                || is_dig(s.first().copied())
                || matches!(s.first(), Some(c) if c.is_ascii_alphabetic())
            {
                token.push(s[0]);
                s.remove(0);
            }
            tokens.push(Tok::Sym(token));
        } else {
            let ss: String = s.iter().collect();
            error = format!("Unknown token: '{}'", ss);
            break;
        }
    }
    (tokens, error)
}

trait Starts2 {
    fn starts2(&self, a: char, b: char) -> bool;
}
impl Starts2 for [char] {
    fn starts2(&self, a: char, b: char) -> bool {
        self.len() >= 2 && self[0] == a && self[1] == b
    }
}

const PRECEDENCE: [&str; 7] = ["**", "U-", "U+", "/", "*", "B+", "B-"];

/// yaShuntingYard(): RPN conversion.
pub fn ya_shunting_yard(tokens: &[Tok]) -> (Vec<Tok>, String) {
    let mut queue: Vec<Tok> = Vec::new();
    let mut stack: Vec<Tok> = Vec::new();
    let mut error = String::new();
    let mut done = false;
    for token in tokens.iter() {
        if let Tok::Num(_) = token {
            queue.push(token.clone());
            continue;
        }
        let op = match token {
            Tok::Op(o) => Some(*o),
            _ => None,
        };
        if let Some(o) = op {
            let pi = PRECEDENCE.iter().position(|p| *p == o).unwrap();
            loop {
                let li = match stack.last() {
                    Some(Tok::Op(l)) => PRECEDENCE.iter().position(|p| p == l),
                    _ => None,
                };
                if let Some(l) = li {
                    if pi >= l {
                        queue.push(stack.pop().unwrap());
                        continue;
                    }
                }
                break;
            }
            stack.push(token.clone());
            continue;
        }
        if matches!(token, Tok::Open) {
            stack.push(token.clone());
            continue;
        }
        let close_scale = match token {
            Tok::Close => Some(None),
            Tok::CloseScale(s) => Some(Some(*s)),
            _ => None,
        };
        if let Some(sc) = close_scale {
            while !stack.is_empty() && !matches!(stack.last(), Some(Tok::Open)) {
                let t = stack.pop().unwrap();
                queue.push(t);
            }
            if stack.last().map(|t| !matches!(t, Tok::Open)).unwrap_or(true) {
                return (queue, "Parentheses do not match".into());
            }
            stack.pop();
            if let Some(s) = sc {
                queue.push(Tok::ScaleOnly(s));
            }
            continue;
        }
        // Sym (constant lookup should have replaced it) -> error string.
        // stock: "Error.. = " + str(token): str() of a str token drops the
        // quotes that repr/list-printing would add.
        error = format!(
            "Expression token = {}, tokens = {}",
            match token {
                Tok::Sym(s) => s.clone(),
                other => other.py_repr(),
            },
            Tok::list_repr(tokens)
        );
        done = true;
        break;
    }
    if !done {
        while let Some(token) = stack.pop() {
            if matches!(token, Tok::Open) {
                error = "Parentheses do not match".into();
                break;
            }
            queue.push(token);
        }
    }
    (queue, error)
}

/// yaEvaluate(): stock top-level entry.  Ok(ConstNum) on success; Err(msg)
/// carries stock's message *including* its "Error: " prefixes.
pub fn ya_evaluate(string: &str, constants: &OrderMap<ConstVal>) -> Result<ConstNum, String> {
    let mut work = string.to_string();
    let mut overall_scaler = 0i64;
    // ...B(expression) split (2023 change).  Stock splits on every "B("
    // but uses fields[1] for the scaler and re-joins fields[:-1].
    if work.contains("B(") {
        let fields: Vec<&str> = work.split("B(").collect();
        if fields.len() > 1 {
            let variable_scaler = format!("({}", fields[1]);
            work = fields[..fields.len() - 1].join("B(");
            let os = ya_evaluate(&variable_scaler, constants)?;
            if os.scale.is_some() && os.scale != Some(0) {
                return Err(format!(
                    "Error: Improper scaler expression: {}",
                    variable_scaler
                ));
            }
            overall_scaler = os.number.as_i().unwrap_or(0) as i64;
        }
    }

    let (mut tokens, err) = ya_tokenize(&work);
    if !err.is_empty() {
        return Err(format!("Error: {}", err));
    }
    // Replace constant symbols with their values (a DEQS list crashes here
    // in stock via list["number"] TypeError -> replicate the exit).
    for t in tokens.iter_mut() {
        if let Tok::Sym(name) = t {
            if let Some(c) = constants.get(name) {
                match c {
                    ConstVal::Num(cn) => {
                        *t = Tok::Num(TokNum {
                            number: cn.number.clone(),
                            scale: cn.scale,
                        });
                    }
                    ConstVal::Deq(_) => {
                        eprintln!("Traceback (most recent call last):");
                        eprintln!("TypeError: list indices must be integers or slices, not str");
                        std::process::exit(1);
                    }
                }
            }
        }
    }
    let (queue, err) = ya_shunting_yard(&tokens);
    if !err.is_empty() {
        return Err(format!("Error: {}", err));
    }
    let mut rpn: Vec<TokNum> = Vec::new();
    let mut error = String::new();
    for token in queue.iter() {
        match token {
            Tok::Num(n) => rpn.push(n.clone()),
            Tok::Op("U+") => {}
            Tok::Op("U-") => {
                let last = rpn.len();
                if last == 0 {
                    stock_index_error();
                }
                rpn[last - 1].number = num_neg(&rpn[last - 1].number);
            }
            Tok::Op("B+") | Tok::Op("B-") => {
                let last = rpn.len();
                if last < 2 {
                    stock_index_error();
                }
                if let (Some(s2), Some(s1)) = (rpn[last - 2].scale, rpn[last - 1].scale) {
                    if s2 != s1 {
                        error = "Error: Scale of terms doesn't match".into();
                    }
                }
                let a = rpn[last - 2].number.clone();
                let b = rpn[last - 1].number.clone();
                rpn[last - 2].number = if matches!(token, Tok::Op("B+")) {
                    num_add(&a, &b)
                } else {
                    num_sub(&a, &b)
                };
                rpn.pop();
            }
            Tok::Op("*") | Tok::Op("/") => {
                let last = rpn.len();
                if last < 2 {
                    stock_index_error();
                }
                let a = rpn[last - 2].number.clone();
                let b = rpn[last - 1].number.clone();
                rpn[last - 2].number = if matches!(token, Tok::Op("*")) {
                    num_mul(&a, &b)
                } else {
                    num_div(&a, &b)
                };
                if let (Some(s2), Some(s1)) = (rpn[last - 2].scale, rpn[last - 1].scale) {
                    if matches!(token, Tok::Op("*")) {
                        rpn[last - 2].scale = Some(s2 + s1);
                    } else {
                        rpn[last - 2].scale = Some(s2 - s1);
                    }
                }
                rpn.pop();
            }
            Tok::Op("**") => {
                let last = rpn.len();
                if last < 2 {
                    stock_index_error();
                }
                let a = rpn[last - 2].number.clone();
                let b = rpn[last - 1].number.clone();
                rpn[last - 2].number = num_pow(&a, &b);
                rpn.pop();
            }
            Tok::ScaleOnly(sc) => {
                let last = rpn.len();
                if last == 0 {
                    stock_index_error();
                }
                rpn[last - 1].scale = Some(rpn[last - 1].scale.unwrap_or(0) + sc);
            }
            _ => {}
        }
    }
    let mut value = if rpn.len() != 1 {
        return Err("Error: Could not evaluate expression".into())
            .map_err(|e| {
                let _ = &error;
                e
            });
    } else {
        let t = rpn.remove(0);
        ConstNum { number: t.number, scale: t.scale, pat: None }
    };
    if error.is_empty() {
        if overall_scaler != 0 {
            value.scale = Some(value.scale.unwrap_or(0) + overall_scaler);
        } else if num_eq(&value.number, &Num::F(-0.99999999)) && value.scale.is_none() {
            // ad-hoc: "(-.99999999)" means float -1
            value.scale = Some(0);
        }
        Ok(value)
    } else {
        Err(error)
    }
}

fn stock_index_error() -> ! {
    eprintln!("Traceback (most recent call last):");
    eprintln!("IndexError: list index out of range");
    std::process::exit(1);
}

#[cfg(test)]
mod selfcheck {
    use super::*;

    fn ev(s: &str) -> ConstNum {
        ya_evaluate(s, &OrderMap::new()).unwrap()
    }

    #[test]
    fn basic_arith() {
        assert_eq!(ev("1+2").number.py_str(), "3");
        assert_eq!(ev("2*3+1").number.py_str(), "7");
        assert_eq!(ev("1+2*3").number.py_str(), "7");
        assert_eq!(ev("(1+2)*3").number.py_str(), "9");
        assert_eq!(ev("7/2").number.py_str(), "3.5");
        assert_eq!(ev("-3+10").number.py_str(), "7");
        assert_eq!(ev("2**8").number.py_str(), "256");
        assert_eq!(ev("12B5/3B2").number.py_str(), "4.0"); // Python: / is float
        assert_eq!(ev("12B5/3B2").scale, Some(3));
        assert_eq!(ev("3B(1+1)").scale, Some(2));
    }

    #[test]
    fn scale_and_errors() {
        // "1+" crashes in stock (IndexError on rpn[-2]) -> golden, not unit
        assert!(ya_evaluate("(1+2", &OrderMap::new()).is_err());
        assert!(ya_evaluate("1B2+2B3", &OrderMap::new()).is_err());
        assert!(ya_evaluate("1)", &OrderMap::new()).is_err());
        assert_eq!(ev("(-.99999999)").number.py_str(), "-0.99999999");
        assert_eq!(ev("(-.99999999)").scale, Some(0));
    }

    #[test]
    fn float_type_rules() {
        // stock pullNumber: float("1.0").is_integer() -> int(1), so the
        // whole expression stays int and prints "3"
        assert_eq!(ev("1.0+2").number.py_str(), "3");
        assert_eq!(ev("0.5*2").number.py_str(), "1.0");
    }

    #[test]
    fn ordermap_keeps_position_on_update() {
        let mut m = OrderMap::new();
        m.insert("a", 1);
        m.insert("b", 2);
        m.insert("a", 9);
        assert_eq!(m.keys(), ["a", "b"]);
        assert_eq!(*m.get("a").unwrap(), 9);
    }
}
