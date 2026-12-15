//! Port of yaASMerrors.py (verbatim semantics).

use std::collections::HashMap;

pub struct Errors {
    /// errors[n] = Vec<(nn, msg)>; the Python membership test
    /// `if msg not in errors[n]` compares tuples (nn, msg), but every call
    /// site passes the default nn or a same-line nn — stock compares the
    /// full tuple; replicated as a list scan over (nn, msg) pairs.
    pub list: Vec<Vec<(i64, String)>>,
}

impl Errors {
    pub fn new() -> Errors {
        Errors { list: Vec::new() }
    }
}

#[derive(Default)]
pub struct Counts {
    pub map: HashMap<String, i64>,
}

impl Counts {
    pub fn new() -> Counts {
        let mut map = HashMap::new();
        for k in [
            "infos",
            "warnings",
            "errors",
            "rounding",
            "mismatches",
            "implementation",
            "others",
        ] {
            map.insert(k.to_string(), 0);
        }
        Counts { map }
    }
    pub fn bump(&mut self, key: &str) {
        *self.map.get_mut(key).unwrap() += 1;
    }
    pub fn get(&self, key: &str) -> i64 {
        *self.map.get(key).unwrap()
    }
}

/// addError(): classify by prefix, dedup per line by exact message
/// membership... stock dedups by full tuple (nn, msg): `msg not in
/// errors[n]` — NOTE the membership test is against a list of (nn,msg)
/// tuples while `msg` is a str, so it is ALWAYS true in CPython: every
/// addError appends.  Replicated exactly (no dedup at append time; the
/// assembly loop's errorsPrinted dedups at print time).
pub fn add_error(
    errors: &mut Errors,
    counts: &mut Counts,
    n: usize,
    msg: &str,
    nn: i64,
    n_lines: usize,
) -> Option<()> {
    if n >= errors.list.len() {
        eprintln!(
            "Implementation error: {} >= {} = len(errors), {} = len(lines)",
            n,
            errors.list.len(),
            n_lines
        );
        eprintln!("Message = {}", msg);
        return None; // caller must sys.exit(1)
    }
    let m = msg.to_string();
    if m.starts_with("Info:") {
        counts.bump("infos");
    } else if m.starts_with("Warning:") {
        counts.bump("warnings");
    } else if m.starts_with("Error:") {
        counts.bump("errors");
    } else if m.starts_with("Mismatch:") {
        counts.bump("mismatches");
    } else if m.starts_with("Implementation:") {
        counts.bump("implementation");
    } else if m.starts_with("Rounding:") {
        counts.bump("rounding");
    } else {
        counts.bump("others");
    }
    errors.list[n].push((nn, m));
    Some(())
}
