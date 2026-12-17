//! Port of yaASMflowchart2.py (standalone tool, wave 4): the maintained
//! successor of yaASMflowchart.py — reads marked-up LVDC source on stdin,
//! emits one graphviz .dot file per J..H flowchart.  Deterministic .dot text
//! only; the graphviz/dot/ps2png rendering pipeline stays EVIDENCE-SKIPped.
//!
//! Stock quirks pinned by the fc2* goldens, do NOT "fix":
//! - `lhs[:0] == "("` (upstream typo for [:1]) disables FLOW fake-label
//!   uniquification permanently; lhsFakeCount never increments.
//! - a FLOW line is still appended to lines[] and consumes a line number.
//! - `if fields[0] == "": fields[0] = " "` is dead (already replaced by None).
//! - a chart title of "" produces a file literally named ".dot".
//! - `prior = nodes[1]` IndexErrors (rc=1, traceback pinned empty) when a
//!   chart has fewer than two accumulated nodes.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::rc::Rc;

const WS: &[char] = &[' ', '\t', '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{1f}'];
fn rstrip(s: &str) -> String { s.trim_end_matches(|c| WS.contains(&c)).to_string() }
fn lstrip(s: &str) -> String { s.trim_start_matches(|c| WS.contains(&c)).to_string() }
fn strip(s: &str) -> String { lstrip(&rstrip(s)) }
fn is_ws_char(c: char) -> bool { WS.contains(&c) }

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if c == quote => { out.push('\\'); out.push(c); }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum XK { Key, Yes, No, Way3, Index, Invisible, Hang }
impl XK {
    fn name(self) -> &'static str {
        match self { XK::Key => "key", XK::Yes => "yes", XK::No => "no", XK::Way3 => "3way",
            XK::Index => "index", XK::Invisible => "invisible", XK::Hang => "hang" }
    }
}

/// One entry of the stock lines[]/nodes[] dicts.  Field order in
/// keys_ordered() == python dict insertion order of defaultEntry; extras are
/// appended in `extra_order` (first-set order), matching python semantics.
/// `next` is always None at clone time in this port (stock splits at most
/// once per node), so Entry::clone == stock copy.deepcopy here.
#[derive(Clone)]
struct Entry {
    ignore: bool,
    line_number: i128,
    raw: String,
    col71: String,
    full_comment: bool,
    comment: String,
    lhs: String,
    opcode: String,
    operand: String,
    full_comment_front: String,
    comment_prefix: String,
    comment_middle: String,
    next: Option<Rc<RefCell<Entry>>>,
    targeted: i128,
    fallthrough: i128,
    // extras
    key: Option<String>,
    yes: Option<bool>,
    no: Option<bool>,
    way3: Option<bool>,
    index: Option<usize>,
    invisible: bool,
    hang: bool,
    extra_order: Vec<XK>,
}

impl Entry {
    fn new() -> Entry {
        Entry { ignore: false, line_number: 0, raw: String::new(), col71: " ".into(),
            full_comment: false, comment: String::new(), lhs: String::new(), opcode: String::new(),
            operand: String::new(), full_comment_front: String::new(), comment_prefix: String::new(),
            comment_middle: String::new(), next: None, targeted: 0, fallthrough: 0,
            key: None, yes: None, no: None, way3: None, index: None,
            invisible: false, hang: false, extra_order: Vec::new() }
    }
    fn note(&mut self, k: XK) {
        if !self.extra_order.contains(&k) { self.extra_order.push(k); }
    }
    /// (key, repr, str) triples in insertion order
    fn keys_ordered(e: &RefCell<Entry>) -> Vec<(&'static str, String, String)> {
        let e = e.borrow();
        let mut v: Vec<(&str, String, String)> = Vec::new();
        macro_rules! push { ($k:expr, $r:expr, $s:expr) => { v.push(($k, $r, $s)) } }
        push!("ignore", pv_bool(e.ignore), pv_bool(e.ignore));
        push!("lineNumber", e.line_number.to_string(), e.line_number.to_string());
        push!("raw", py_repr_str(&e.raw), e.raw.clone());
        push!("col71", py_repr_str(&e.col71), e.col71.clone());
        push!("fullComment", pv_bool(e.full_comment), pv_bool(e.full_comment));
        push!("comment", py_repr_str(&e.comment), e.comment.clone());
        push!("lhs", py_repr_str(&e.lhs), e.lhs.clone());
        push!("opcode", py_repr_str(&e.opcode), e.opcode.clone());
        push!("operand", py_repr_str(&e.operand), e.operand.clone());
        push!("fullCommentFront", py_repr_str(&e.full_comment_front), e.full_comment_front.clone());
        push!("commentPrefix", py_repr_str(&e.comment_prefix), e.comment_prefix.clone());
        push!("commentMiddle", py_repr_str(&e.comment_middle), e.comment_middle.clone());
        match &e.next {
            Some(n) => { let r = repr(n); push!("next", r.clone(), r); }
            None => push!("next", "None".into(), "None".into()),
        }
        push!("targeted", e.targeted.to_string(), e.targeted.to_string());
        push!("fallthrough", e.fallthrough.to_string(), e.fallthrough.to_string());
        for k in e.extra_order.iter() {
            match *k {
                XK::Key => if let Some(s) = &e.key { push!("key", py_repr_str(s), s.clone()) },
                XK::Yes => if let Some(b) = e.yes { push!("yes", pv_bool(b), pv_bool(b)) },
                XK::No => if let Some(b) = e.no { push!("no", pv_bool(b), pv_bool(b)) },
                XK::Way3 => if let Some(b) = e.way3 { push!("3way", pv_bool(b), pv_bool(b)) },
                XK::Index => if let Some(i) = e.index {
                    push!("index", i.to_string(), i.to_string()) },
                XK::Invisible => push!("invisible", "True".into(), "True".into()),
                XK::Hang => push!("hang", "True".into(), "True".into()),
            }
        }
        v
    }
}

fn pv_bool(b: bool) -> String { if b { "True".into() } else { "False".into() } }

/// python dict repr of an entry (insertion order)
fn repr(e: &Rc<RefCell<Entry>>) -> String {
    let parts: Vec<String> = Entry::keys_ordered(e)
        .iter().map(|(k, r, _)| format!("{}: {}", py_repr_str(k), r)).collect();
    format!("{{{}}}", parts.join(", "))
}

fn split_lines(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s.split('\n').map(str::to_string).collect();
    if v.last().map(|x| x.is_empty()).unwrap_or(false) { v.pop(); }
    v
}

/// stock lhsPattern ^[A-Z][.A-Z0-9]*\b with backtracking
fn lhs_match(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    match chars.first() {
        Some(c) if c.is_ascii_uppercase() => {}
        _ => return None,
    }
    let mut end = 1usize;
    while end < chars.len()
        && (chars[end] == '.' || chars[end].is_ascii_uppercase() || chars[end].is_ascii_digit())
    { end += 1; }
    let bad = |k: usize| matches!(chars.get(k), Some(&c) if c.is_ascii_alphanumeric() || c == '_');
    loop {
        if !bad(end) { return Some(chars[..end].iter().collect()); }
        if end == 1 { return None; }
        end -= 1;
    }
}

/// re.sub("\s\s+", " ", comment) — runs of >=2 whitespace -> one space
fn collapse_multispace(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if is_ws_char(chars[i]) {
            let st = i;
            while i < chars.len() && is_ws_char(chars[i]) { i += 1; }
            out.push(if i - st >= 2 { ' ' } else { chars[st] });
        } else { out.push(chars[i]); i += 1; }
    }
    out
}

/// stock dissectComment
fn dissect_comment(comment: &str) -> (String, String, String) {
    let mut comment = collapse_multispace(comment);
    let mut full_comment_front = String::new();
    let mut comment_prefix = String::new();
    let mut comment_middle;
    // ^\*[^ ]*
    if comment.starts_with('*') {
        let chars: Vec<char> = comment.chars().collect();
        let mut j = 1usize;
        while j < chars.len() && chars[j] != ' ' { j += 1; }
        full_comment_front = chars[..j].iter().collect();
        if full_comment_front == "*" { full_comment_front = String::new(); }
        if comment.ends_with('*') {
            comment.pop();
            comment = rstrip(&comment);
        }
        comment = lstrip(&comment.chars().skip(j).collect::<String>());
    }
    // ^\([^ )]+\)
    let chars: Vec<char> = comment.chars().collect();
    if chars.first() == Some(&'(') {
        let mut j = 1usize;
        while j < chars.len() && chars[j] != ' ' && chars[j] != ')' { j += 1; }
        if j < chars.len() && chars[j] == ')' {
            comment_prefix = format!("({})", chars[1..j].iter().collect::<String>());
            comment = lstrip(&chars[j + 1..].iter().collect::<String>());
        }
    }
    comment_middle = comment;
    (full_comment_front, comment_prefix, comment_middle)
}

#[derive(Clone, Default)]
struct Flow {
    col71: Option<String>,
    lhs: Option<String>,
    opcode: Option<String>,
    operand: Option<String>,
    fcf: Option<String>,
    cp: Option<String>,
    cm: Option<String>,
}

struct App {
    simplified: bool,
    print_nodes_flag: bool,
    lines: Vec<Rc<RefCell<Entry>>>,
    debugs: HashMap<i128, String>,
    line_number: i128,
    col71: String,
    last_destination: Option<Rc<RefCell<Entry>>>,
    start_shape: &'static str,
    call_shape: &'static str,
    decision_shape0: &'static str,
    decision_shape: &'static str,
    decision_shape2: &'static str,
    io_shape: &'static str,
    connector_shape: &'static str,
}

impl App {
    fn error(&self, msg: &str) {
        eprintln!("Line {}: {}", self.line_number, msg);
    }
    fn error71(&self) {
        let c = self.col71.clone();
        self.error(&format!("Cannot interpret {} notation", c));
    }

    fn star_occupier(op: &str) -> bool {
        [
            "HOP", "HOP*", "MPY", "PRS", "SUB", "DIV", "TNZ", "TNZ*", "MPH", "CIO",
            "AND", "ADD", "TRA", "TRA*", "XOR", "PIO", "STO", "TMI", "TMI*", "RSU",
            "CDS", "CDSD", "CDSS", "SHF", "EXM", "CLA", "SHR", "SHL",
            "DEC", "OCT", "HPC", "HPCDD", "DFW", "SYN", "CALL", "NOOP", "TELM",
        ].contains(&op)
    }

    fn process_flowchart(&mut self, start_line: i128, after_line: i128) {
        let start = (start_line - 1) as usize;
        let after = (after_line - 1) as usize;
        // ---- star-operand pass ----
        for i in start..after {
            let entry = self.lines[i].clone();
            let (opcode, operand) = {
                let e = entry.borrow();
                (e.opcode.clone(), e.operand.clone())
            };
            if ["TRA", "TRA*", "TMI", "TMI*", "TNZ", "TNZ*"].contains(&opcode.as_str()) {
                let two: String = operand.chars().take(2).collect();
                if two == "*+" || two == "*-" || operand.starts_with('*') {
                    let direction: i128 = if operand == "*" { 0 }
                        else if operand.chars().nth(1) == Some('+') { 1 } else { -1 };
                    let mut j = i as i128;
                    let mut destination = self.lines[i].clone();
                    let mut bail = false;
                    if direction != 0 {
                        match operand[2.min(operand.len())..].parse::<i128>() {
                            Ok(n) => {
                                let mut k = 0;
                                while k < n {
                                    j += direction;
                                    let nxt = if j < 0 { None } else { self.lines.get(j as usize).cloned() };
                                    match nxt {
                                        None => { bail = true; break; } // IndexError
                                        Some(d) => {
                                            destination = d;
                                            let oc = destination.borrow().opcode.clone();
                                            if !Self::star_occupier(&oc) && !oc.contains('.') { continue; }
                                            k += 1;
                                        }
                                    }
                                }
                                if !bail && opcode.starts_with("TRA") {
                                    destination.borrow_mut().targeted += 1;
                                }
                            }
                            Err(_) => bail = true, // ValueError
                        }
                    }
                    if bail {
                        // stock bare `except: continue` — skips the STAR debug too
                        continue;
                    }
                    self.last_destination = Some(destination.clone());
                    let mut lhs_destination = destination.borrow().lhs.clone();
                    if lhs_destination.is_empty() {
                        let dl = destination.borrow().line_number;
                        lhs_destination = format!("Line {}", dl);
                        let mut d = destination.borrow_mut();
                        d.lhs = lhs_destination.clone();
                        if d.col71 == " " { d.col71 = "-".into(); }
                    }
                    entry.borrow_mut().operand = lhs_destination;
                }
            }
            if self.debugs.get(&(i as i128 + 1)).map(|d| d == "STAR").unwrap_or(false) {
                match &self.last_destination {
                    // stock prints the loop-local `destination`; unbound would
                    // be a NameError (rc=1, traceback pinned empty)
                    None => std::process::exit(1),
                    Some(d) => { let r = repr(d); eprintln!("DEBUG (STAR): {}", r); }
                }
            }
        }
        // ---- auto-mark unmarked TMI/TNZ ----
        for i in start..after {
            let e = &self.lines[i];
            if e.borrow().col71 != " " { continue; }
            let opcode = e.borrow().opcode.clone();
            if ["TMI", "TMI*", "TNZ", "TNZ*", "U.TPL"].contains(&opcode.as_str()) {
                let cm = e.borrow().comment_middle.clone();
                let mut e = e.borrow_mut();
                e.col71 = if cm == "YES" { "Y".into() } else if cm == "NO" { "N".into() } else { "?".into() };
            }
        }
        // ---- node accumulation ----
        let mut nodes: Vec<Rc<RefCell<Entry>>> = Vec::new();
        let mut arrows: Vec<(usize, usize, String)> = Vec::new();
        let mut lhs_dict: HashMap<String, (usize, &'static str)> = HashMap::new();
        for i in start..after {
            let entry = self.lines[i].clone();
            let (mut col71, opcode, mut operand, mut comment_middle, mut lhs) = {
                let e = entry.borrow();
                (e.col71.clone(), e.opcode.clone(), e.operand.clone(),
                 e.comment_middle.clone(), e.lhs.clone())
            };
            let comment_prefix = entry.borrow().comment_prefix.clone();
            let full_comment_front = entry.borrow().full_comment_front.clone();
            if ["HOP", "TRA", "TMI", "TNZ"].contains(&opcode.as_str())
                && operand.starts_with('*') && !comment_prefix.is_empty()
            {
                operand = comment_prefix.trim_start_matches('(').trim_end_matches(')').to_string();
                entry.borrow_mut().operand = operand.clone();
            }
            if [" ", "C", "-"].contains(&col71.as_str()) && opcode == "HOP"
                && (operand.starts_with("77") || comment_middle == "RETURN")
            {
                // stock: "Pure ad-hoc'ery here! I hope it doesn't come back to bite me."
                col71 = "X".into();
                entry.borrow_mut().col71 = col71.clone();
                if comment_middle.is_empty() && operand == "777" {
                    comment_middle = "RETURN".into();
                    entry.borrow_mut().comment_middle = comment_middle.clone();
                }
            }
            if col71 == " " && opcode.starts_with("TRA") && !operand.starts_with('*') {
                col71 = "G".into();
                entry.borrow_mut().col71 = col71.clone();
            }
            // stock col71=="*" xlabel branch is dead: full comments get col71
            // " " in the read loop, so col71 "*" never reaches here.
            if [" ", "$", "*", "H", "C", "E"].contains(&col71.as_str()) { continue; }
            if entry.borrow().full_comment && entry.borrow().comment == "*" { continue; }
            if col71 == "G" && !(opcode.starts_with("TRA") || opcode.starts_with("HOP")) { continue; }
            let key = format!("n{:06}", entry.borrow().line_number);
            {
                let mut e = entry.borrow_mut();
                if e.key.is_none() { e.note(XK::Key); }
                e.key = Some(key);
                e.yes = Some(false); e.note(XK::Yes);
                e.no = Some(false); e.note(XK::No);
                e.way3 = Some(false); e.note(XK::Way3);
                e.index = Some(nodes.len()); e.note(XK::Index);
            }
            // lhsDict priority lhs > commentPrefix > fullCommentFront; stock
            // `lhs[:0] == "("` is provably False (typo), so FLOW labels are
            // never uniquified and lhsFakeCount stays 0.
            if !lhs.is_empty() {
                lhs_dict.insert(lhs, (nodes.len(), "lhs"));
            } else if !comment_prefix.is_empty() {
                let l = comment_prefix.trim_start_matches('(').trim_end_matches(')');
                if (!lhs_dict.contains_key(l) || lhs_dict[l].1 == "fullCommentFront")
                    && !l.contains(' ')
                {
                    lhs_dict.insert(l.to_string(), (nodes.len(), "commentPrefix"));
                }
            } else if !full_comment_front.is_empty() {
                let l = full_comment_front
                    .trim_start_matches(|c| c == '(' || c == '*')
                    .trim_end_matches(')');
                if !lhs_dict.contains_key(l) && !l.contains(' ') {
                    lhs_dict.insert(l.to_string(), (nodes.len(), "fullCommentFront"));
                }
            }
            nodes.push(entry);
        }

        // ---- Y/N/Q arrows (skipped when --simplified) ----
        if !self.simplified {
            #[derive(Clone)]
            struct FreePrior { col71: String, index: i128, yes: bool, no: bool, way3: bool }
            enum Prior { Free(FreePrior), Node(Rc<RefCell<Entry>>) }
            let no_prior = FreePrior { col71: "?".into(), index: -1, yes: false, no: false, way3: false };
            let mut prior = Prior::Free(no_prior.clone());
            let p71 = |p: &Prior| -> String { match p {
                Prior::Free(f) => f.col71.clone(), Prior::Node(n) => n.borrow().col71.clone() } };
            let pidx = |p: &Prior| -> i128 { match p {
                Prior::Free(f) => f.index, Prior::Node(n) => n.borrow().index.unwrap() as i128 } };
            macro_rules! pget { ($p:expr, $f:ident) => { match &$p {
                Prior::Free(f) => f.$f, Prior::Node(n) => n.borrow().$f.unwrap() } } }
            macro_rules! pset { ($p:expr, $f:ident, $v:expr) => { match &mut $p {
                Prior::Free(f) => f.$f = $v, Prior::Node(n) => n.borrow_mut().$f = Some($v) } } }
            for i in 0..nodes.len() {
                let node = nodes[i].clone();
                let (col71, opcode, operand) = {
                    let n = node.borrow();
                    (n.col71.clone(), n.opcode.clone(), n.operand.clone())
                };
                let (full_comment_front, comment_prefix) = {
                    let n = node.borrow();
                    (n.full_comment_front.clone(), n.comment_prefix.clone())
                };
                let index = node.borrow().index.unwrap();
                let is_tmi_tnz = opcode.starts_with("TMI") || opcode.starts_with("TNZ");
                let prior71 = p71(&prior);
                let mut prior_index = pidx(&prior);
                if col71 == "N" {
                    if prior71 != "Q" || pget!(prior, no) {
                        {
                            let mut n = node.borrow_mut();
                            n.col71 = "Q".into();
                            if n.comment_middle == "YES" || n.comment_middle == "NO" {
                                n.comment_middle = String::new();
                            }
                        }
                        prior = Prior::Node(node.clone());
                        prior_index = pidx(&prior);
                    }
                    pset!(prior, no, true);
                    if pget!(prior, yes) && is_tmi_tnz { pset!(prior, way3, true); }
                    node.borrow_mut().targeted += 1;
                    if let Some((ti, _)) = lhs_dict.get(&operand).cloned() {
                        nodes[ti].borrow_mut().targeted += 1;
                        let di = nodes[ti].borrow().index.unwrap();
                        arrows.push((prior_index as usize, di, "NO".into()));
                    }
                } else if col71 == "Y" {
                    if prior71 != "Q" || pget!(prior, yes) {
                        {
                            let mut n = node.borrow_mut();
                            n.col71 = "Q".into();
                            if n.comment_middle == "YES" || n.comment_middle == "NO" {
                                n.comment_middle = String::new();
                            }
                        }
                        prior = Prior::Node(node.clone());
                        prior_index = pidx(&prior);
                    }
                    pset!(prior, yes, true);
                    if pget!(prior, no) && is_tmi_tnz { pset!(prior, way3, true); }
                    node.borrow_mut().targeted += 1;
                    if let Some((ti, _)) = lhs_dict.get(&operand).cloned() {
                        nodes[ti].borrow_mut().targeted += 1;
                        let di = nodes[ti].borrow().index.unwrap();
                        arrows.push((prior_index as usize, di, "YES".into()));
                    }
                } else if col71 == "?" {
                    prior = Prior::Node(node.clone());
                    prior_index = pidx(&prior);
                    if let Some((ti, _)) = lhs_dict.get(&operand).cloned() {
                        nodes[ti].borrow_mut().targeted += 1;
                        let di = nodes[ti].borrow().index.unwrap();
                        arrows.push((prior_index as usize, di, String::new()));
                    }
                } else if col71 == "G" {
                    let target = if opcode.starts_with("TRA") || opcode.starts_with("HOP") {
                        operand.clone()
                    } else if !comment_prefix.is_empty() {
                        comment_prefix.trim_start_matches('(').trim_end_matches(')').to_string()
                    } else if !full_comment_front.is_empty() {
                        full_comment_front
                            .trim_start_matches(|c| c == '(' || c == '*')
                            .trim_end_matches(')').to_string()
                    } else { String::new() };
                    if let Some((ti, _)) = lhs_dict.get(&target).cloned() {
                        nodes[ti].borrow_mut().targeted += 1;
                        let di = nodes[ti].borrow().index.unwrap();
                        arrows.push((index, di, String::new()));
                    }
                }
                let reset = col71 == "G"
                    || (pget!(prior, yes) && pget!(prior, no) && !pget!(prior, way3));
                if reset {
                    prior = Prior::Free(no_prior.clone());
                } else if !["N", "Y", "E", "-"].contains(&col71.as_str()) {
                    prior = Prior::Node(node.clone());
                }
            }
        }

        // ---- default fallthrough arrows ----
        if nodes.len() < 2 {
            // stock `prior = nodes[1]` IndexError traceback (rc=1; pinned
            // empty); nothing printed yet for this chart
            std::process::exit(1);
        }
        let mut prior = nodes[1].clone();
        {
            let (p71, ptargeted) = {
                let p = prior.borrow();
                (p.col71.clone(), p.targeted)
            };
            if p71 != "S" && p71 != "-" && ptargeted == 0 {
                let next = Rc::new(RefCell::new(prior.borrow().clone()));
                let idx = prior.borrow().index.unwrap();
                let oldkey = prior.borrow().key.clone().unwrap();
                prior.borrow_mut().key = Some(format!("{}A", oldkey));
                prior.borrow_mut().next = Some(next);
                prior.borrow_mut().col71 = "S".into();
                arrows.push((idx, idx, String::new()));
            }
        }
        for i in 2..nodes.len() {
            let node = nodes[i].clone();
            let mut caption = String::new();
            let mut fallthrough = !prior.borrow().hang;
            let col71 = node.borrow().col71.clone();
            if col71 == "Y" || col71 == "N" { continue; }
            let prior71 = prior.borrow().col71.clone();
            let prior_opcode = prior.borrow().opcode.clone();
            let prior_next = prior.borrow().next.clone();
            let prior_next71 = match &prior_next {
                Some(n) => n.borrow().col71.clone(), None => " ".into() };
            if prior71 == "X" {
                fallthrough = false;
            } else if prior71 == "G"
                && (prior_opcode.starts_with("TRA") || prior_opcode.starts_with("HOP"))
            {
                fallthrough = false;
            } else if prior71 == "Q" || prior_next71 == "Q" {
                let p = if prior71 == "Q" { prior.clone() } else { prior_next.clone().unwrap() };
                let (y, n, w) = { let p = p.borrow(); (p.yes.unwrap(), p.no.unwrap(), p.way3.unwrap()) };
                if y && !n {
                    caption = "NO".into();
                    p.borrow_mut().no = Some(true);
                } else if n && !y {
                    caption = "YES".into();
                    p.borrow_mut().yes = Some(true);
                } else if y && n && !w {
                    fallthrough = false;
                }
            }
            let node_index = node.borrow().index.unwrap();
            if fallthrough {
                node.borrow_mut().fallthrough = 1;
                arrows.push((prior.borrow().index.unwrap(), node_index, caption));
            } else if col71 != "S" && col71 != "-" && node.borrow().targeted == 0 {
                // marked node with no way to reach it: split entry box + rest
                let next = Rc::new(RefCell::new(node.borrow().clone()));
                let oldkey = node.borrow().key.clone().unwrap();
                next.borrow_mut().key = Some(format!("{}A", oldkey));
                node.borrow_mut().next = Some(next);
                node.borrow_mut().col71 = "S".into();
                arrows.push((node_index, node_index, String::new()));
            }
            let hang_now = {
                let n = node.borrow();
                n.opcode == "TRA" && n.lhs == n.operand
            };
            if hang_now {
                node.borrow_mut().hang = true;
                node.borrow_mut().note(XK::Hang);
                let arrow = (node_index, node_index, String::new());
                if arrows.last().map(|a| *a != arrow).unwrap_or(true) {
                    arrows.push(arrow);
                }
            }
            prior = node;
        }

        // ---- debug node dump ----
        if self.print_nodes_flag {
            for node in &nodes {
                let mut out = String::from("\n");
                let mut ks = Entry::keys_ordered(node);
                ks.sort_by(|a, b| a.0.cmp(b.0));
                for (k, _, s) in ks {
                    out.push_str(&format!("{} : {}\n", k, s));
                }
                print!("{}", out);
            }
        }
        self.print_flowchart(&nodes, &arrows, &lhs_dict);
    }

    fn print_flowchart(&mut self, nodes: &[Rc<RefCell<Entry>>],
                       arrows: &[(usize, usize, String)],
                       lhs_dict: &HashMap<String, (usize, &'static str)>) {
        let title = nodes[0].borrow().comment_middle.clone();
        let fname = format!("{}.dot", title.replace('/', "-").replace(' ', "_"));
        let mut file = std::fs::File::create(&fname).unwrap();
        let mut w = |s: &str| { file.write_all(s.as_bytes()).unwrap(); };
        w("digraph {\n");
        w(&format!("\tlabel = \"{}\n \"\n", title));
        w("\tlabelloc = t\n\tfontsize = 20\n\tfontcolor = blue\n");
        w("\tnode [shape=rect fontsize=12 margin=0.2]\n");
        w("\n");
        let mut last_node = String::new();
        for head in nodes.iter().skip(1) {
            let mut cur = Some(head.clone());
            while let Some(c) = cur {
                // snapshot everything the branch needs; advance chain first
                let (nx, ln, col71, node_identifier, lhs, fcf, cp, cm, opcode, operand) = {
                    let n = c.borrow();
                    (n.next.clone(), n.line_number, n.col71.clone(), n.key.clone().unwrap(),
                     n.lhs.clone(), n.full_comment_front.clone(), n.comment_prefix.clone(),
                     n.comment_middle.clone(), n.opcode.clone(), n.operand.clone())
                };
                self.line_number = ln;
                self.col71 = col71.clone();
                cur = nx;
                let is_tra_hop = opcode.starts_with("TRA") || opcode.starts_with("HOP");
                let mut box_width = 20usize;
                let mut heading = String::new();
                let mut body = String::new();
                let mut attributes: String;
                let mut set_invisible = false;
                if ["J", "H", "E"].contains(&col71.as_str()) { continue; }
                if col71 == "Y" || col71 == "N" {
                    if lhs.is_empty() { continue; }
                    heading = lhs.clone();
                    attributes = self.start_shape.into();
                } else if col71 == "S" {
                    if !lhs.is_empty() { heading = lhs.clone(); }
                    else if !fcf.is_empty() { heading = fcf.clone(); }
                    else if !cp.is_empty() { heading = cp.clone(); }
                    else if !cm.is_empty() && !cm.contains(' ') { heading = cm.clone(); }
                    else { self.error71(); continue; }
                    attributes = self.start_shape.into();
                } else if col71 == "-" {
                    if self.debugs.get(&ln).map(|d| d == "NODE").unwrap_or(false) {
                        let r = repr(&c);
                        eprintln!("DEBUG (NODE): {}", r);
                    }
                    if lhs.contains('(') {
                        let (targ, fall) = {
                            let n = c.borrow();
                            (n.targeted, n.fallthrough)
                        };
                        if targ + fall > 1 {
                            attributes = self.connector_shape.into();
                        } else {
                            set_invisible = true;
                            attributes = "style=invis height=0 width=0 margin=0".into();
                        }
                        heading = String::new();
                    } else {
                        heading = lhs.clone();
                        attributes = self.start_shape.into();
                    }
                } else if col71 == "X" {
                    if !cm.is_empty() {
                        heading = cm.clone();
                        if heading.starts_with("THRU ") {
                            heading = heading[5..].to_string();
                            if heading.is_empty() || heading.contains(' ') {
                                self.error71();
                                continue;
                            }
                        }
                    } else if is_tra_hop {
                        heading = operand.clone();
                    } else {
                        self.error71();
                        continue;
                    }
                    attributes = self.start_shape.into();
                } else if ["B", "D", "L", "M"].contains(&col71.as_str()) {
                    if !fcf.is_empty() { heading = fcf.clone(); }
                    else if !cp.is_empty() { heading = cp.clone(); }
                    else if !lhs.is_empty() { heading = lhs.clone(); }
                    body = cm.clone();
                    attributes = String::new(); // default rectangular shape
                } else if col71 == "P" {
                    if !cp.is_empty() { heading = cp.clone(); }
                    else if is_tra_hop || opcode == "CALL" { heading = operand.clone(); }
                    body = cm.clone();
                    attributes = self.call_shape.into();
                } else if col71 == "I" {
                    heading = cp.clone();
                    body = cm.clone();
                    attributes = self.io_shape.into();
                } else if col71 == "G" {
                    if lhs_dict.contains_key(&operand) {
                        set_invisible = true;
                        attributes = "style=invis height=0 width=0 margin=0".into();
                        // stock also pops a never-set "xlabel" key here
                    } else {
                        heading = operand.clone();
                        attributes = self.start_shape.into();
                    }
                } else if col71 == "Q" || col71 == "?" {
                    heading = cp.clone();
                    body = cm.clone();
                    attributes = self.decision_shape2.into();
                    let mut length = cm.chars().count();
                    if !heading.is_empty() {
                        length += 1 + heading.chars().count();
                    } else if body.is_empty() {
                        // "Implementation error, maybe" — stock overwrites the
                        // nodeIdentifier heading immediately
                        heading = format!("Line {}", ln);
                    }
                    if length < 10 {
                        box_width = 12;
                        attributes = self.decision_shape0.into();
                    } else if length < 30 {
                        box_width = 12;
                        attributes = self.decision_shape.into();
                    }
                } else {
                    self.error(&format!("Node type {} not yet implemented", col71));
                    continue;
                }
                if body == heading { body = String::new(); }
                if !body.is_empty() && heading.starts_with("Line ") { heading = String::new(); }
                let mut text = format_text(&body, &heading, box_width);
                // stock xlabel append is dead (xlabel never set)
                if attributes == self.io_shape || attributes == self.decision_shape {
                    text = format!("  {}  ", text.replace('\n', "  \n  "));
                }
                if set_invisible {
                    c.borrow_mut().invisible = true;
                    c.borrow_mut().note(XK::Invisible);
                }
                w(&format!("\t{} [{} label=\"{}\"]\n", node_identifier, attributes, text));
                if arrows.is_empty() && !last_node.is_empty() {
                    w(&format!("\t{} -> {} [style=invis, weight=10]\n", last_node, node_identifier));
                }
                last_node = node_identifier;
            }
        }
        w("\n");
        for (a0, a1, cap) in arrows.iter() {
            let mut node0 = nodes[*a0].clone();
            let mut node1 = nodes[*a1].clone();
            let arrowhead = if node1.borrow().invisible { "arrowhead=none" } else { "" };
            if a0 == a1 {
                // destination is the first box of a split chain
                let nx = node1.borrow().next.clone();
                if let Some(n) = nx { node1 = n; }
            } else {
                // source is the last box of a split chain (stock assumes <=1 split)
                let nx = node0.borrow().next.clone();
                if let Some(n) = nx { node0 = n; }
            }
            let id0 = node0.borrow().key.clone().unwrap();
            let id1 = node1.borrow().key.clone().unwrap();
            if !cap.is_empty() {
                w(&format!("\t{} -> {} [{} label=\"{}\"]\n", id0, id1, arrowhead, cap));
            } else {
                w(&format!("\t{} -> {} [{}]\n", id0, id1, arrowhead));
            }
        }
        w("}\n");
    }
}

/// stock custom word-wrap inside printFlowchart (uniform-ish line lengths)
fn format_text(body: &str, heading: &str, line_length: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !body.is_empty() {
        let nlen = body.chars().count();
        let nominal_lines = (nlen + line_length - 1) / line_length;
        let mut nominal_line_len = (nlen + nominal_lines - 1) / nominal_lines;
        nominal_line_len += 2; // stock: "No good rationale. Maybe prettier."
        let mut line = String::new();
        for word in body.split_whitespace() {
            if line.is_empty() {
                line = word.to_string();
            } else if line.chars().count() + 1 + word.chars().count() <= nominal_line_len {
                line.push(' ');
                line.push_str(word);
            } else {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            }
        }
        if !line.is_empty() { lines.push(line); }
    }
    let mut out = lines;
    if !heading.is_empty() {
        out.insert(0, heading.to_string());
    }
    out.join("\n")
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "--help") {
        println!("Flowchart creator for properly marked-up LVDC source code.");
        println!("Usage:");
        println!("\tyaASMflowchart [OPTIONS] <SOURCE.lvdc");
        println!("The output is a set of DOT (graphviz) source files, which can");
        println!("be converted into images of flowcharts using graphviz's `dot`");
        println!("program.  The available options are:");
        println!("--no-sdl       Indicates that so-called SDL shapes should not be used.");
        println!("--simplified   Selects simplified visuals for the flowchart.");
        println!("--print-nodes  Enables a debugging mode in which graph nodes are printed.");
        std::process::exit(1);
    }
    let no_sdl = argv.iter().any(|a| a == "--no-sdl");
    let (start_shape, call_shape, io_shape, connector_shape) = if !no_sdl {
        ("shape=sdl_start peripheries=0", "shape=sdl_call peripheries=0",
         "shape=sdl_save peripheries=0", "shape=sdl_connector peripheries=0")
    } else {
        ("style=rounded", "", "shape=parallelogram height=1", "shape=circle")
    };
    let mut app = App {
        simplified: argv.iter().any(|a| a == "--simplified"),
        print_nodes_flag: argv.iter().any(|a| a == "--print-nodes"),
        lines: Vec::new(),
        debugs: HashMap::new(),
        line_number: -1,
        col71: String::new(),
        last_destination: None,
        start_shape, call_shape,
        decision_shape0: "shape=diamond height=.67 margin=0",
        decision_shape: "shape=diamond height=1 margin=0",
        decision_shape2: "shape=diamond height=1.33 margin=0.1",
        io_shape, connector_shape,
    };

    // ---- read loop ----
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw).unwrap();
    let mut flow = Flow::default();
    let mut forward_comment: Option<Rc<RefCell<Entry>>> = None;
    let mut last_was_flow = false;
    for raw_line in split_lines(&raw) {
        let entry = Rc::new(RefCell::new(Entry::new()));
        if last_was_flow {
            let f = flow.clone();
            let mut e = entry.borrow_mut();
            if let Some(v) = &f.col71 { e.col71 = v.clone(); }
            if let Some(v) = &f.lhs { e.lhs = v.clone(); }
            if let Some(v) = &f.opcode { e.opcode = v.clone(); }
            if let Some(v) = &f.operand { e.operand = v.clone(); }
            if let Some(v) = &f.fcf { e.full_comment_front = v.clone(); }
            if let Some(v) = &f.cp { e.comment_prefix = v.clone(); }
            if let Some(v) = &f.cm { e.comment_middle = v.clone(); }
            last_was_flow = false;
        } else {
            flow = Flow::default();
        }
        app.lines.push(entry.clone());
        let line_number = app.lines.len() as i128;
        entry.borrow_mut().line_number = line_number;
        let pad = rstrip(&raw_line);
        let padn = pad.chars().count();
        let rawline = if padn < 71 { format!("{}{}", pad, " ".repeat(71 - padn)) } else { pad.clone() };
        entry.borrow_mut().raw = rawline.clone();
        if rawline.starts_with('$') || rawline.starts_with('#') || rawline.starts_with("       TITLE") {
            continue;
        }
        // FLOW directive?
        let stripped = strip(&rawline);
        let fields: Vec<&str> = stripped.splitn(2, |c: char| is_ws_char(c) || c.is_whitespace()).collect();
        if fields.len() == 2 && fields[0] == "FLOW" {
            let rest = fields[1].trim_start_matches(|c: char| c.is_whitespace());
            let mut f = split_max6(rest);
            while f.len() < 7 { f.push(String::new()); }
            let mut fl = Flow::default();
            for i in 0..7 {
                if f[i].is_empty() {
                    f[i] = String::new(); // stock None
                } else {
                    f[i] = f[i].trim_matches('"').to_string();
                    if i == 4 && !f[i].is_empty() { f[i] = format!("*{}", f[i]); }
                    if i == 5 && !f[i].is_empty() { f[i] = format!("({})", f[i]); }
                }
            }
            // stock `if fields[0] == "": fields[0] = " "` is dead (None first)
            fl.col71 = (!f[0].is_empty()).then(|| f[0].clone());
            fl.lhs = (!f[1].is_empty()).then(|| f[1].clone());
            fl.opcode = (!f[2].is_empty()).then(|| f[2].clone());
            fl.operand = (!f[3].is_empty()).then(|| f[3].clone());
            fl.fcf = (!f[4].is_empty()).then(|| f[4].clone());
            fl.cp = (!f[5].is_empty()).then(|| f[5].clone());
            fl.cm = (!f[6].is_empty()).then(|| f[6].clone());
            if !f[4].is_empty() {
                app.debugs.insert(line_number + 1, f[4][1..].to_string());
            }
            flow = fl;
            last_was_flow = true;
            continue;
        }
        let mut col71 = flow.col71.clone().unwrap_or_else(|| rawline.chars().nth(70).unwrap().to_string());
        entry.borrow_mut().col71 = col71.clone();
        if rawline.starts_with('*') {
            if col71 != "J" && col71 != "H" {
                col71 = " ".into(); // "Just ignore all of these."
                entry.borrow_mut().col71 = " ".into();
            }
            entry.borrow_mut().full_comment = true;
            let comment = strip(&rawline.chars().take(70).collect::<String>());
            entry.borrow_mut().comment = comment.clone();
            let (mut fcf, mut cp, mut cm) = dissect_comment(&comment);
            if flow.fcf.is_some() { fcf = flow.fcf.clone().unwrap(); }
            if flow.cp.is_some() { cp = flow.cp.clone().unwrap(); }
            if flow.cm.is_some() { cm = flow.cm.clone().unwrap(); }
            entry.borrow_mut().full_comment_front = fcf;
            entry.borrow_mut().comment_prefix = cp;
            entry.borrow_mut().comment_middle = cm;
            if ["Q", "P", "B", "D", "L", "M"].contains(&col71.as_str()) {
                forward_comment = Some(entry.clone());
            }
            continue;
        }
        let mut lhs;
        if let Some(l) = &flow.lhs {
            lhs = l.clone();
        } else if let Some(m) = lhs_match(&rawline) {
            lhs = m;
            if col71 == " " {
                col71 = "-".into();
                entry.borrow_mut().col71 = "-".into();
            }
        } else {
            lhs = String::new();
        }
        entry.borrow_mut().lhs = lhs.clone();
        // stock slices the ORIGINAL line; rstrip makes rawline[:70].rstrip()
        // byte-identical
        let s0 = rstrip(&rawline.chars().take(70).collect::<String>());
        if s0.chars().count() < 8 { continue; }
        let mut opcode = match &flow.opcode {
            Some(o) => o.clone(),
            None => s0.chars().skip(7).take(8).collect::<String>().trim().to_string(),
        };
        if opcode == "BLOCK" { opcode = String::new(); }
        entry.borrow_mut().opcode = opcode.clone();
        let s1: String = s0.chars().skip(15).collect();
        if s1.is_empty() { continue; }
        let s1c: Vec<char> = s1.chars().collect();
        let (mut operand, mut comment);
        if s1c[..8.min(s1c.len())].iter().all(|c| is_ws_char(*c)) {
            operand = String::new();
            comment = lstrip(&s1);
        } else if s1c[0] == ' ' {
            continue; // operandPattern ^[^ ]+ fails
        } else {
            let end = s1c.iter().position(|c| *c == ' ').unwrap_or(s1c.len());
            operand = s1c[..end].iter().collect();
            comment = strip(&s1c[end..].iter().collect::<String>());
        }
        if let Some(o) = &flow.operand { operand = o.clone(); }
        entry.borrow_mut().operand = operand;
        entry.borrow_mut().comment = comment.clone();
        let (mut fcf, mut cp, mut cm) = dissect_comment(&comment);
        if !opcode.is_empty() {
            if let Some(fc) = forward_comment.clone() {
                if col71 == " " || col71 == "-" {
                    let fire = {
                        let f = fc.borrow();
                        let fcf_tail: String = f.full_comment_front.chars().skip(1).collect();
                        lhs.is_empty() || fcf_tail.is_empty() || fcf_tail == lhs
                    };
                    if fire {
                        let (fc71, fcm, fcp) = {
                            let f = fc.borrow();
                            (f.col71.clone(), f.comment_middle.clone(), f.comment_prefix.clone())
                        };
                        if opcode.contains('.') && fc71 != "Q" {
                            col71 = "P".into();
                        } else {
                            col71 = fc71;
                        }
                        entry.borrow_mut().col71 = col71.clone();
                        if cm.is_empty() { cm = fcm; }
                        if cp.is_empty() { cp = fcp; }
                    }
                }
                forward_comment = None;
            }
        }
        if flow.fcf.is_some() { fcf = flow.fcf.clone().unwrap(); }
        if flow.cp.is_some() { cp = flow.cp.clone().unwrap(); }
        if flow.cm.is_some() { cm = flow.cm.clone().unwrap(); }
        entry.borrow_mut().full_comment_front = fcf;
        entry.borrow_mut().comment_prefix = cp;
        entry.borrow_mut().comment_middle = cm;
        if app.debugs.get(&line_number).map(|d| d == "READ").unwrap_or(false) {
            let r = repr(&entry);
            eprintln!("DEBUG ({}): entry = {}", "READ", r);
        }
    }

    // ---- chart loop ----
    let mut in_j = false;
    let mut start_line: i128 = -1;
    let snapshot = app.lines.clone();
    for entry_rc in snapshot {
        let (col71, line_number) = {
            let e = entry_rc.borrow();
            (e.col71.clone(), e.line_number)
        };
        app.line_number = line_number;
        if col71 == "H" {
            if in_j {
                app.process_flowchart(start_line, line_number);
            } else {
                app.error("H outside of flowchart, no preceding J");
            }
            in_j = false;
        } else if col71 == "J" {
            if in_j {
                app.error("Duplicated J without intervening H");
                app.process_flowchart(start_line, line_number);
            }
            in_j = true;
            // stock quirk: `startLine = lineNumber` reads the GLOBAL, which a
            // processFlowchart in the duplicated-J branch just advanced to
            // that chart's last printed node — not this J's line.
            start_line = app.line_number;
        }
    }
    if in_j {
        app.error("No terminating H for final J");
        let last = app.lines.last().map(|e| e.borrow().line_number + 1).unwrap_or(1);
        app.process_flowchart(start_line, last);
    }
}

/// fields[1].split(",", 6): at most 6 separators; the remainder keeps commas
fn split_max6(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut rest = s;
    for _ in 0..6 {
        match rest.find(',') {
            Some(i) => { v.push(rest[..i].to_string()); rest = &rest[i + 1..]; }
            None => break,
        }
    }
    v.push(rest.to_string());
    v
}
