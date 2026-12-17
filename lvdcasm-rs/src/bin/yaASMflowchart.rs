//! Port of yaASMflowchart.py (standalone tool, wave 4): read marked-up LVDC
//! source on stdin, emit one graphviz .dot file per J..H flowchart section.
//! NOT imported by the assembler core (stock yaASM.py mentions this file only
//! in a filename-formatting comment); the graphviz *rendering* pipeline
//! (dot/ps2png) stays EVIDENCE-SKIPped — only the deterministic .dot text is
//! ported here.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::rc::Rc;

/// python rstrip()/lstrip()/strip() on the ASCII whitespace set.
/// shortcut: non-ASCII whitespace (\x85, unicode) unhandled — cannot appear
/// in LVDC decks; upgrade if one ever does.
const WS: &[char] = &[' ', '\t', '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{1f}'];
fn rstrip(s: &str) -> String { s.trim_end_matches(|c| WS.contains(&c)).to_string() }
fn lstrip(s: &str) -> String { s.trim_start_matches(|c| WS.contains(&c)).to_string() }
fn strip(s: &str) -> String { lstrip(&rstrip(s)) }
fn is_ws(c: char) -> bool { WS.contains(&c) }

struct Entry {
    col71: String,
    comment: String,
    label: String,
    label_from: String,
    lhs: String,
    opcode: String,
    operand: String,
    line_number: i128,
    line_number_count: i128,
    line: String,
    heading: String,
    text: Option<String>, // added by the graph loop; no repr site sees it
}

impl Entry {
    /// python dict repr over the construction keys, insertion order (stock
    /// reprs an entry only at the "Unnamed entry point" failure, before any
    /// extra key exists).
    fn py_repr(&self) -> String {
        let e = |s: &str| py_repr_str(s);
        format!(
            "{{'col71': {}, 'comment': {}, 'label': {}, 'labelFrom': {}, 'lhs': {}, \
             'opcode': {}, 'operand': {}, 'lineNumber': {}, 'lineNumberCount': {}, \
             'line': {}, 'heading': {}}}",
            e(&self.col71), e(&self.comment), e(&self.label), e(&self.label_from), e(&self.lhs),
            e(&self.opcode), e(&self.operand), self.line_number, self.line_number_count,
            e(&self.line), e(&self.heading)
        )
    }
}

/// python str repr: prefer single quotes, double when the value has ' but no
/// "; escape \\ \n \r \t and \\xNN for other control chars.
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

/// Faithful subset of textwrap.TextWrapper(width, break_long_words=False,
/// break_on_hyphens=True, drop_whitespace=True, expand_tabs=True,
/// replace_whitespace=True): chunks are whitespace runs (kept verbatim) and
/// hyphen/em-dash-split word pieces; oversize words go on their own line
/// intact.
fn textwrap_wrap(text: &str, width: usize) -> Vec<String> {
    // expand_tabs(8) then per-char whitespace normalization
    let mut munged: Vec<char> = Vec::new();
    let mut col = 0usize;
    for c in text.chars() {
        if c == '\t' {
            for _ in 0..(8 - (col % 8)) { munged.push(' '); col += 1; }
        } else {
            munged.push(if is_ws(c) { ' ' } else { c });
            col += 1;
        }
    }
    let ch = |i: isize| -> Option<char> {
        if i < 0 { None } else { munged.get(i as usize).copied() }
    };
    let is_letter = |c: Option<char>| matches!(c, Some(c) if c.is_ascii_alphabetic());
    let is_wordch = |c: Option<char>| matches!(c, Some(c) if c.is_ascii_alphanumeric() || c == '_');
    // python wordsep_re word_punct class [\w!"'&.,?]
    let is_wp = |c: Option<char>| is_wordch(c)
        || matches!(c, Some('!') | Some('"') | Some('\'') | Some('&') | Some('.') | Some(',') | Some('?'));

    let mut chunks: Vec<String> = Vec::new();
    let n = munged.len();
    let mut i = 0usize;
    while i < n {
        if is_ws(munged[i]) {
            let s = i;
            while i < n && is_ws(munged[i]) { i += 1; }
            chunks.push(munged[s..i].iter().collect());
            continue;
        }
        if munged[i] == '-' {
            let s = i;
            while i < n && munged[i] == '-' { i += 1; }
            // em-dash run chunk: (?<=wp)-{2,}(?=\w)
            if i - s >= 2 && is_wp(ch(i as isize - 1)) && is_wordch(ch(i as isize)) {
                chunks.push(munged[s..i].iter().collect());
                continue;
            }
            i = s; // hyphens belong to the word scan below
        }
        // word chunk
        let s = i;
        loop {
            if i + 1 >= n || is_ws(munged[i + 1]) { i += 1; break; }
            if munged[i + 1] == '-' {
                let mut j = i + 1;
                while j < n && munged[j] == '-' { j += 1; }
                let run = j - (i + 1);
                if run >= 2 && is_wordch(ch(j as isize)) {
                    i += 1; // word ends before em-dash run (?<=wp)(?=-{2,}\w)
                    break;
                }
                // hyphenated-word break: consume one '-' then test
                // lookbehind (?<=lt{2}-)|(?<=lt-lt-), lookahead (?=lt-?lt)
                if run == 1
                    && ((is_letter(ch(i as isize - 1)) && is_letter(ch(i as isize - 2)))
                        || (is_letter(ch(i as isize - 1)) && ch(i as isize - 2) == Some('-')
                            && is_letter(ch(i as isize - 3))))
                    && (is_letter(ch(i as isize + 2))
                        && (is_letter(ch(i as isize + 3))
                            || (ch(i as isize + 3) == Some('-') && is_letter(ch(i as isize + 4)))))
                {
                    i += 2; // hyphen stays in this chunk; break after it
                    break;
                }
                i += 1;
                continue;
            }
            i += 1;
        }
        chunks.push(munged[s..i].iter().collect());
    }

    // _wrap_chunks, break_long_words=False, empty indents
    let mut lines: Vec<String> = Vec::new();
    let mut r: Vec<String> = chunks.into_iter().rev().collect();
    while !r.is_empty() {
        if !lines.is_empty() && r.last().unwrap().trim().is_empty() {
            r.pop(); // drop_whitespace at line start (never first line)
            continue;
        }
        let mut cur: Vec<String> = Vec::new();
        let mut cur_len = 0usize;
        while let Some(c) = r.last() {
            let l = c.chars().count();
            if cur_len + l <= width {
                cur_len += l;
                cur.push(r.pop().unwrap());
            } else {
                break;
            }
        }
        if let Some(c) = r.last() {
            // _handle_long_word, break_long_words=False: oversize chunk only
            // on an otherwise-empty line
            if c.chars().count() > width && cur.is_empty() {
                cur.push(r.pop().unwrap());
            }
        }
        if let Some(last) = cur.last() {
            if last.trim().is_empty() {
                cur.pop(); // drop_whitespace at line end
            }
        }
        if !cur.is_empty() {
            lines.push(cur.concat());
        }
    }
    lines
}

/// stock re.search("^[A-Z][.A-Z0-9]*\\b", line): greedy char class with
/// backtracking until \b holds; no match at all if it never can.
fn lhs_match(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    match chars.first() {
        Some(c) if c.is_ascii_uppercase() => {}
        _ => return String::new(),
    }
    let mut end = 1usize;
    while end < chars.len()
        && (chars[end] == '.' || chars[end].is_ascii_uppercase() || chars[end].is_ascii_digit())
    { end += 1; }
    let bad = |k: usize| matches!(chars.get(k), Some(&c) if c.is_ascii_alphanumeric() || c == '_');
    loop {
        if !bad(end) { return chars[..end].iter().collect(); }
        if end == 1 { return String::new(); }
        end -= 1;
    }
}

fn split_lines(s: &str) -> Vec<String> {
    // python readlines(): the "" after a trailing newline is not a line
    let mut v: Vec<String> = s.split('\n').map(str::to_string).collect();
    if v.last().map(|x| x.is_empty()).unwrap_or(false) { v.pop(); }
    v
}

fn format_text(text: &str, heading: &str, line_length: usize, left_justify: bool) -> String {
    let prefix = if !heading.is_empty() { format!("{}\n", heading) } else { String::new() };
    let mut lines = textwrap_wrap(text, line_length);
    if left_justify && lines.len() > 1 {
        for l in lines.iter_mut() {
            *l = format!("{:<width$}", l, width = line_length);
        }
    }
    format!("{}{}", prefix, lines.join("\n"))
}

struct Ctx {
    shape_start: &'static str,
    shape_call: &'static str,
    shape_decision: &'static str,
    shape_io: &'static str,
    left_justify: bool,
    fixed_font: &'static str,
    nodes: Vec<(String, Rc<RefCell<Entry>>)>,
    ix: HashMap<String, usize>,
    arrows: Vec<(String, String, String)>,
    destinations: HashMap<String, i128>,
}

impl Ctx {
    fn insert_node(&mut self, key: String, e: Rc<RefCell<Entry>>) {
        // dict semantics: replacing an existing key keeps its position
        match self.ix.get(&key) {
            Some(i) => self.nodes[*i].1 = e,
            None => { self.ix.insert(key.clone(), self.nodes.len()); self.nodes.push((key, e)); }
        }
    }
    fn in_nodes(&self, k: &str) -> bool { self.ix.contains_key(k) }
    fn reset_chart(&mut self) {
        self.nodes.clear();
        self.ix.clear();
        self.arrows.clear();
    }

    /// stock addArrow: a half-answered queryStatus XOR auto-captions blank
    /// arrows (YES/NO) and resets it.  The yesUsed/noUsed bookkeeping is
    /// dead in stock (`nodes[node1] == "Q"` compares a dict to a str).
    fn add_arrow(&mut self, node1: &str, node2: &str, caption: &str,
                 query_status: &mut Option<(bool, bool)>) {
        let mut caption = caption.to_string();
        if caption.is_empty() {
            if let Some((y, no)) = *query_status {
                if y ^ no {
                    caption = if y { "NO".into() } else { "YES".into() };
                    *query_status = None;
                }
            }
        }
        if node1.is_empty() { return; }
        *self.destinations.entry(node2.to_string()).or_insert(0) += 1;
        self.arrows.push((node1.to_string(), node2.to_string(), caption));
    }

    /// stock cleanup(): removeSuperfluous/addConnectors are `return` stubs.
    fn cleanup(&mut self, in_j: &mut bool, title: &str) {
        if *in_j {
            self.print_flowchart(title);
            *in_j = false;
        }
    }

    fn print_flowchart(&mut self, title: &str) {
        let fname = format!("{}.dot", title.replace('/', "-").replace(' ', "_"));
        let mut file = std::fs::File::create(&fname).unwrap();
        let mut w = |s: &str| { file.write_all(s.as_bytes()).unwrap(); };
        w("digraph {\n");
        w(&format!("\tlabel = \"{}\n \"\n", title));
        w("\tlabelloc = t\n\tfontsize = 20\n\tfontcolor = blue\n");
        if self.left_justify {
            w(&format!("\tnode [shape=rect fontname=\"{}\" fontsize=12]\n", self.fixed_font));
        } else {
            w("\tnode [shape=rect]\n");
        }
        w("\n");
        // stock leak: an unrecognized node type (e.g. col71 "C") prints with
        // the *previous* node's attribute string; unbound (first node) is a
        // NameError (rc=1 traceback pinned empty, header+prior nodes flushed).
        let mut attrs: Option<String> = None;
        for (name, nrc) in self.nodes.iter() {
            let n = nrc.borrow();
            let text24 = || format_text(n.text.as_deref().unwrap_or(""), &n.heading, 24, self.left_justify);
            match n.col71.as_str() {
                "S" | "X" | "D" => attrs = Some(format!("{} label=\"{}\"", self.shape_start, text24())),
                "G" => attrs = Some(format!("{} label=\"{}\"", self.shape_start, text24())),
                "P" => attrs = Some(format!("{} label=\"{}\"", self.shape_call, text24())),
                "B" | "M" | "L" => attrs = Some(format!("label=\"{}\"", text24())), // stock lists "D" too, unreachable
                "Q" => attrs = Some(format!("{} label=\"{}\"", self.shape_decision,
                    format_text(n.text.as_deref().unwrap_or(""), &n.heading, 12, self.left_justify))),
                "I" => attrs = Some(format!("{} label=\"{}\"", self.shape_io, text24())),
                "-" | "+" => {
                    if n.col71 == "-" && !self.destinations.contains_key(name.as_str()) { continue; }
                    attrs = Some(format!("{} label=\"{}\"", self.shape_start, n.label));
                }
                _ => {} // keep stale attrs
            }
            let attrs = match &attrs {
                Some(a) => a.clone(),
                None => std::process::exit(1),
            };
            w(&format!("\tn{:08}_{:03} [{}]\n", n.line_number, n.line_number_count, attrs));
        }
        w("\n");
        let arrows = self.arrows.clone();
        for (a0, a1, cap) in arrows {
            let i0 = match self.nodes.iter().position(|(k, _)| *k == a0) {
                Some(i) => i,
                None => { eprintln!("Could not find arrow source {}", a0); continue; }
            };
            let i1 = match self.nodes.iter().position(|(k, _)| *k == a1) {
                Some(i) => i,
                None => { eprintln!("Could not find arrow target {}", a1); continue; }
            };
            let n0 = self.nodes[i0].1.borrow();
            let n1 = self.nodes[i1].1.borrow();
            let mut id0 = format!("n{:08}_{:03}", n0.line_number, n0.line_number_count);
            if !matches!(n0.col71.as_str(), "S" | "X" | "D" | "G" | "-" | "Q") {
                id0.push_str(":s");
            }
            let mut id1 = format!("n{:08}_{:03}", n1.line_number, n1.line_number_count);
            if !matches!(n1.col71.as_str(), "S" | "X" | "D" | "G" | "-") {
                id1.push_str(":n");
            }
            if cap.is_empty() {
                w(&format!("\t{} -> {}\n", id0, id1));
            } else {
                w(&format!("\t{} -> {} [label=\"{}\"]\n", id0, id1, cap));
            }
        }
        w("}\n");
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let sdl = argv.iter().any(|a| a == "--sdl");
    let left_justify = argv.iter().any(|a| a == "--left-justify");
    let fixed_font = if argv.iter().any(|a| a == "--inconsolata") { "inconsolata" } else { "courier" };
    // stock connectorShape is defined but never referenced by printFlowchart.
    let (shape_start, shape_call, shape_decision, shape_io) = if sdl {
        ("shape=sdl_start peripheries=0", "shape=sdl_call peripheries=0",
         "shape=diamond height=1", "shape=sdl_save peripheries=0")
    } else {
        ("style=rounded", "", "shape=diamond height=1", "shape=parallelogram height=1")
    };
    let mut ctx = Ctx {
        shape_start, shape_call, shape_decision, shape_io, left_justify, fixed_font,
        nodes: Vec::new(), ix: HashMap::new(), arrows: Vec::new(), destinations: HashMap::new(),
    };

    // ---- read loop (stock 148-230) ----
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw).unwrap();
    let mut flowchart: Vec<Rc<RefCell<Entry>>> = Vec::new();
    let mut line_number = 0i128;
    for raw_line in split_lines(&raw) {
        line_number += 1;
        let line = rstrip(&raw_line);
        let label = lhs_match(&line);
        let label_from = if label.is_empty() { "Nowhere" } else { "Label" };

        if line.starts_with('$') || line.starts_with('#') || line.starts_with("       TITLE") {
            if !label.is_empty() {
                flowchart.push(Rc::new(RefCell::new(Entry {
                    col71: "-".into(), comment: String::new(), label: label.clone(),
                    label_from: label_from.into(), lhs: label, opcode: String::new(),
                    operand: String::new(), line_number, line_number_count: 0,
                    line, heading: String::new(), text: None })));
            }
            continue;
        }
        let line: String = if line.chars().count() < 71 { format!("{:<71}", line) } else { line };
        let col71: String = line.chars().nth(70).unwrap().to_string();
        let line = rstrip(&line.chars().take(70).collect::<String>());
        if line.chars().count() < 15 {
            continue;
        }
        let mut opcode = String::new();
        let mut operand = String::new();
        let mut comment;
        if line.starts_with('*') {
            // full-line comment (stock 187-197); heading takes the leading
            // non-space token, but "*      TEXT" leaves it empty
            let dummy: Vec<char> = line.chars().skip(1).collect();
            if dummy.is_empty() { continue; }
            let mut ht = 0usize;
            while ht < dummy.len() && dummy[ht] != ' ' { ht += 1; }
            let mut heading: String = dummy[..ht].iter().collect();
            let rest: String = dummy[ht..].iter().collect();
            if col71 == "S" && heading.is_empty() {
                heading = strip(&rest);
            }
            comment = lstrip(&dummy[1.min(dummy.len())..].iter().collect::<String>());
            let e = Rc::new(RefCell::new(Entry {
                col71, comment: String::new(), label, label_from: label_from.into(),
                lhs: String::new(), opcode, operand, line_number, line_number_count: 0,
                line, heading: String::new(), text: None }));
            e.borrow_mut().heading = heading;
            finish_entry(&e, &mut comment);
            e.borrow_mut().comment = comment;
            flowchart.push(e);
            continue;
        }
        opcode = line.chars().skip(7).take(8).collect::<String>().trim().to_string();
        let chars: Vec<char> = line.chars().collect();
        let mut col = 15usize;
        while col < chars.len() && chars[col] != ' ' { col += 1; }
        operand = chars[15.min(chars.len())..col].iter().collect::<String>().trim().to_string();
        comment = if col < chars.len() {
            lstrip(&chars[col..].iter().collect::<String>())
        } else { String::new() };
        let e = Rc::new(RefCell::new(Entry {
            col71, comment: String::new(), label: label.clone(), label_from: label_from.into(),
            lhs: label.clone(), opcode, operand, line_number, line_number_count: 0,
            line, heading: String::new(), text: None }));
        finish_entry(&e, &mut comment);
        e.borrow_mut().comment = comment;
        flowchart.push(e);
    }

    // ---- graph loop (stock 239-581) ----
    let mut in_j = false;
    let mut title = String::new();
    let mut preceding_node = String::new();
    let mut tbd_messages: Vec<String> = Vec::new();
    let mut last_line_number = 0i128;
    let mut line_number_count = 0i128;
    let mut query_status: Option<(bool, bool)> = None; // stock dict or {}

    for entry_rc in flowchart.clone() {
        let (col71, comment, opcode, operand, mut label, mut lhs, heading, line_text) = {
            let e = entry_rc.borrow();
            (e.col71.clone(), e.comment.clone(), e.opcode.clone(), e.operand.clone(),
             e.label.clone(), e.lhs.clone(), e.heading.clone(), e.line.clone())
        };
        let line_number = entry_rc.borrow().line_number;
        if line_number == last_line_number {
            line_number_count += 1;
        } else {
            line_number_count = 0;
            last_line_number = line_number;
        }
        entry_rc.borrow_mut().line_number_count = line_number_count;

        if in_j && !lhs.is_empty() && preceding_node.is_empty() && heading != lhs {
            // stock 427-447: synthesize a "+" node for a labelled line with no
            // current predecessor; its "line" is stock's leaked read-loop
            // variable, which no output ever reads.  The node keeps the
            // PRE-increment lineNumberCount; the source entry gets the post.
            let plus = Rc::new(RefCell::new(Entry {
                col71: "+".into(), comment: String::new(), label: lhs.clone(),
                label_from: "Label".into(), lhs: lhs.clone(), opcode: String::new(),
                operand: String::new(), line_number, line_number_count,
                line: String::new(), heading: lhs.clone(), text: None }));
            ctx.insert_node(lhs.clone(), plus);
            line_number_count += 1;
            entry_rc.borrow_mut().line_number_count = line_number_count;
            preceding_node = lhs.clone();
            lhs = String::new();
            label = String::new();
            entry_rc.borrow_mut().label = String::new();
            entry_rc.borrow_mut().lhs = String::new();
        }
        if label.is_empty() {
            label = format!("node{}_{}", line_number, line_number_count);
        }

        if col71 == "J" {
            ctx.cleanup(&mut in_j, &title);
            in_j = true;
            title = comment.clone();
            if title.is_empty() {
                // stock `title[-1]` IndexError -> traceback (rc=1, stderr
                // traceback pinned empty); header/prior files already flushed
                std::process::exit(1);
            }
            if title.ends_with('*') {
                title.pop();
                title = rstrip(&title);
            }
            ctx.reset_chart();
            preceding_node = String::new();
        } else if col71 == "H" {
            ctx.cleanup(&mut in_j, &title);
        } else if in_j {
            if col71 == " " {
                // stock lastUnmarked = entry: never read
            } else if col71 == "$" {
                // ignored
            } else if col71 == "S" {
                let start_label = heading.clone();
                if start_label.is_empty() {
                    eprintln!("Unnamed entry point: {}", entry_rc.borrow().py_repr());
                } else {
                    // stock `startLabel in flowchart` tests a str against a
                    // list of dicts: always False (dead duplicate check)
                    ctx.insert_node(start_label.clone(), entry_rc.clone());
                    entry_rc.borrow_mut().text = Some(String::new());
                    preceding_node = start_label;
                }
            } else if col71 == "X"
                || ((col71 == "C" || col71 == "G")
                    && (opcode.starts_with("HOP") || opcode.starts_with("TRA")))
            {
                let exit_label = if (col71 == "C" || col71 == "G") && comment != "RETURN" {
                    operand.clone()
                } else {
                    comment.clone()
                };
                if !ctx.in_nodes(&exit_label) {
                    entry_rc.borrow_mut().heading = exit_label.clone();
                    entry_rc.borrow_mut().text = Some(String::new());
                    ctx.insert_node(exit_label.clone(), entry_rc.clone());
                }
                ctx.add_arrow(&preceding_node, &exit_label, "", &mut query_status);
                preceding_node = String::new();
            } else if ["B", "M", "D", "P", "I", "L"].contains(&col71.as_str()) {
                entry_rc.borrow_mut().text = Some(comment.clone());
                ctx.insert_node(label.clone(), entry_rc.clone());
                ctx.add_arrow(&preceding_node, &label, "", &mut query_status);
                preceding_node = label;
            } else if col71 == "Q" {
                entry_rc.borrow_mut().text = Some(comment.clone());
                ctx.insert_node(label.clone(), entry_rc.clone());
                ctx.add_arrow(&preceding_node, &label, "", &mut query_status);
                preceding_node = label;
                query_status = Some((false, false));
            } else if col71 == "G" {
                tbd(&col71, &mut tbd_messages);
            } else if col71 == "Y" || col71 == "N" {
                if !ctx.in_nodes(&preceding_node) {
                    continue;
                }
                if query_status.is_none() {
                    // stock 508-519: Y/N with no preceding Q becomes one
                    entry_rc.borrow_mut().text = Some(comment.clone());
                    entry_rc.borrow_mut().col71 = "Q".into();
                    ctx.insert_node(label.clone(), entry_rc.clone());
                    ctx.add_arrow(&preceding_node, &label, "", &mut query_status);
                    preceding_node = label.clone();
                    query_status = Some((false, false));
                }
                let (yes, no) = query_status.unwrap();
                if !yes && !no {
                    let starttra_hop = opcode.starts_with("TRA") || opcode.starts_with("HOP");
                    if opcode.starts_with("TMI") || opcode.starts_with("TNZ") || starttra_hop {
                        if col71 == "Y" {
                            query_status = Some((true, false));
                            ctx.add_arrow(&preceding_node, &operand, "YES", &mut query_status);
                        } else {
                            query_status = Some((false, true));
                            ctx.add_arrow(&preceding_node, &operand, "NO", &mut query_status);
                        }
                        if starttra_hop { preceding_node = String::new(); }
                    } else {
                        println!("Yes/No at line {} is not TMI/TNZ: {}", line_number, opcode);
                    }
                } else if yes && !no {
                    if col71 == "N" {
                        ctx.add_arrow(&preceding_node, &operand, "NO", &mut query_status);
                        preceding_node = String::new();
                        query_status = None;
                    } else {
                        // stock quirk: the duplicated-Y case prints "Duplicated N"
                        println!("Duplicated N at line {} for Query", line_number);
                    }
                } else if no && !yes {
                    if col71 == "Y" {
                        ctx.add_arrow(&preceding_node, &operand, "YES", &mut query_status);
                        preceding_node = String::new();
                        query_status = None;
                    } else {
                        println!("Duplicated Y at line {} for Query", line_number);
                    }
                } else {
                    // "can't happen" both-answered state
                    preceding_node = String::new();
                    query_status = None;
                }
            } else if col71 == "E" || col71 == "*" {
                tbd(&col71, &mut tbd_messages);
            } else if col71 == "-" {
                // internal-only marker ($/#/TITLE labelled lines); stock never
                // assigns col71 "-" to instruction lines
                ctx.insert_node(label.clone(), entry_rc.clone());
                if preceding_node.is_empty() {
                    entry_rc.borrow_mut().col71 = "+".into();
                    entry_rc.borrow_mut().text = Some(label.clone());
                } else {
                    ctx.add_arrow(&preceding_node, &label, "", &mut query_status);
                }
                preceding_node = label;
            } else {
                println!("Unknown directive {} in line \"{}\"", col71, line_text);
            }
        }
    }
    ctx.cleanup(&mut in_j, &title); // stock: missing H at EOF
}

/// shared heading/comment tail of the read loop (stock 209-218)
fn finish_entry(e: &Rc<RefCell<Entry>>, comment: &mut String) {
    let (label, col71, opcode, operand) = {
        let e = e.borrow();
        (e.label.clone(), e.col71.clone(), e.opcode.clone(), e.operand.clone())
    };
    let mut heading = String::new();
    if comment.starts_with('(') && comment.contains(')') {
        let end = comment.find(')').unwrap();
        heading = comment.chars().take(end + 1).collect();
        *comment = comment.chars().skip(end + 1).collect(); // stock keeps leading space
    } else if !label.is_empty() && col71 != "P" {
        heading = label;
    } else if opcode.starts_with("HOP") && !operand.is_empty() {
        heading = operand;
    }
    // stock: full-comment lines can already have a heading (leading token or
    // the S-strip); the cascade only overwrites it via the (..) branch.
    let prev_heading = e.borrow().heading.clone();
    let heading = if heading.is_empty() { prev_heading } else { heading };
    if heading == *comment {
        *comment = String::new();
    }
    e.borrow_mut().heading = heading;
}

fn tbd(col71: &str, seen: &mut Vec<String>) {
    if !seen.iter().any(|m| m == col71) {
        seen.push(col71.to_string());
        println!("Directive {} not yet fully implemented", col71);
    }
}
