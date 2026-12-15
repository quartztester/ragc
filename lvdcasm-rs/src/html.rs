//! The `--html` emission tier (yaASM.py H1-H25 sites: 407-408, 549-562,
//! 2073-2087, 2163-2343, plus the table/summary html echoes). Wave-3a landed
//! H1-H4/H6-H25; wave-3b adds the macro sites: H5 anchor loop (2081-2083),
//! colorizeSymbol `ma` (2186-2187), MACRO lhs (2284-2286), `opcode in
//! macros` (2294).

use crate::pyfmt::*;
use crate::state::State;
use std::collections::{HashMap, HashSet};

pub const TEMPLATE: &str = include_str!("../oracle/template.html");

/// stock `opcodes` set (yaASM.py 2163-2167).
pub const OPCODES: [&str; 28] = [
    "HOP", "HOP*", "MPY", "PRS", "SUB", "DIV", "TNZ", "TNZ*", "MPH", "CIO", "AND", "ADD", "TRA",
    "TRA*", "XOR", "PIO", "STO", "TMI", "TMI*", "RSU", "CDS", "CDSD", "CDSS", "SHF", "EXM", "CLA",
    "SHR", "SHL",
];

/// Anchor tables + membership sets, built once before pass 4 (stock
/// 2073-2087). Insertion order: symbols (first-definition order, Python dict
/// order), then constants (OrderMap order), then forms — macros are skipped
/// (wave-3b pointer), so with no macros registered the stream is contiguous
/// and identical to stock's.
pub struct ColorCtx {
    pub sym_anchor: HashMap<String, String>,
    pub sym_data: HashSet<String>,
    pub const_anchor: HashMap<String, String>,
    pub mac_anchor: HashMap<String, String>,
    pub form_anchor: HashMap<String, String>,
}

pub fn build_ctx(st: &State) -> ColorCtx {
    let mut ctx = ColorCtx {
        sym_anchor: HashMap::new(),
        sym_data: HashSet::new(),
        const_anchor: HashMap::new(),
        mac_anchor: HashMap::new(),
        form_anchor: HashMap::new(),
    };
    let mut n = 0usize;
    // stock aliases hop dicts (`symbols[u] = symbols[original]`), so the
    // anchor lives in the SHARED dict: later aliased keys overwrite earlier
    // names' anchors (last write wins). Replay via the hop arena.
    let mut hop_anchor: Vec<Option<String>> = vec![None; st.hops.len()];
    for name in &st.symbol_order {
        let idx = st.symbols[name];
        hop_anchor[idx] = Some(pyfmt("a%d", &[FmtArg::I(n as i128)]));
        if st.hops[idx].in_data_memory.unwrap_or(false) {
            ctx.sym_data.insert(name.clone());
        }
        n += 1;
    }
    for name in &st.symbol_order {
        ctx.sym_anchor.insert(name.clone(), hop_anchor[st.symbols[name]].clone().unwrap());
    }
    for k in st.constants.keys() {
        ctx.const_anchor.insert(k.clone(), pyfmt("a%d", &[FmtArg::I(n as i128)]));
        n += 1;
    }
    // stock 2081-2083: macros anchor between constants and forms; Python
    // dict order = defineMacros registration order (no aliasing — each MACRO
    // header builds a fresh dict at yaASMdefineMacros.py:113).
    for k in st.macros.keys() {
        ctx.mac_anchor.insert(k.clone(), pyfmt("a%d", &[FmtArg::I(n as i128)]));
        n += 1;
    }
    for k in st.forms.keys() {
        ctx.form_anchor.insert(k.clone(), pyfmt("a%d", &[FmtArg::I(n as i128)]));
        n += 1;
    }
    ctx
}

/// The html stream (one handle in stock; we buffer and write once at exit —
/// shortcut: only observable if the process dies mid-run, no pinned case
/// does; stock opens the file at argv-parse time).
pub struct Html {
    pub on: bool,
    pub buf: String,
    pub folder: String,
    pub footer: String,
}

impl Html {
    pub fn new(on: bool, folder: String) -> Html {
        Html { on, buf: String::new(), folder, footer: String::new() }
    }
    /// print(line, file=htmlFile)
    pub fn say(&mut self, line: &str) {
        if self.on {
            self.buf.push_str(line);
            self.buf.push('\n');
        }
    }
    /// raw bytes already newline-terminated
    pub fn raw(&mut self, s: &str) {
        if self.on {
            self.buf.push_str(s);
        }
    }
}

/// stock 549-561: stateful 3-pass read of template.html over one handle.
/// Returns (header to print now, footer lines to replay at exit).
pub fn template_split(t: &str) -> (String, String) {
    let lines: Vec<&str> = t.split_inclusive('\n').collect();
    let mut header = String::new();
    let mut p = 0usize;
    while p < lines.len() {
        if lines[p].starts_with("<!--") {
            p += 1;
            break;
        }
        header.push_str(lines[p]);
        p += 1;
    }
    while p < lines.len() {
        if lines[p].starts_with("<!--") {
            p += 1;
            break;
        }
        p += 1;
    }
    let footer = lines[p..].concat();
    (header, footer)
}

/// stock 2168-2176.
pub fn apply_class(cl: &str, string: &str, anchor: Option<&str>, lhs: bool) -> String {
    let mut out = if !cl.is_empty() && !string.is_empty() {
        pyfmt(
            "<span class=\"%s\">%s</span>",
            &[FmtArg::st(cl.to_string()), FmtArg::st(string.to_string())],
        )
    } else {
        string.to_string()
    };
    if let Some(a) = anchor {
        out = if lhs {
            pyfmt("<a id=\"%s\"></a>", &[FmtArg::st(a.to_string())]) + &out
        } else {
            pyfmt("<a href=\"#%s\">", &[FmtArg::st(a.to_string())]) + &out + "</a>"
        };
    }
    out
}

fn cslice(v: &[char], a: usize, b: usize) -> String {
    let a = a.min(v.len());
    let b = b.min(v.len()).max(a);
    v[a..b].iter().collect()
}

/// re.compile("#[0-9]+").finditer
fn pound_matches(s: &[char]) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] == '#' && i + 1 < s.len() && s[i + 1].is_ascii_digit() {
            let st0 = i;
            i += 2;
            while i < s.len() && s[i].is_ascii_digit() {
                i += 1;
            }
            v.push((st0, i));
        } else {
            i += 1;
        }
    }
    v
}

fn is_word(c: char) -> bool {
    // python \b boundary chars (\w minus \s): unicode alnum + underscore
    c.is_alphanumeric() || c == '_'
}

/// re.compile("\\b[A-Z][.#A-Z0-9]*\\b").finditer, greedy + \b backtracking.
fn constant_name_matches(s: &[char]) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let prev_word = i > 0 && is_word(s[i - 1]);
        if !prev_word && s[i].is_ascii_uppercase() {
            let st0 = i;
            let mut j = i + 1;
            while j < s.len()
                && (s[j] == '.' || s[j] == '#' || s[j].is_ascii_uppercase() || s[j].is_ascii_digit())
            {
                j += 1;
            }
            while j > st0 + 1 {
                let last_word = is_word(s[j - 1]);
                let next_word = j < s.len() && is_word(s[j]);
                if last_word != next_word {
                    break;
                }
                j -= 1;
            }
            let last_word = is_word(s[j - 1]);
            let next_word = j < s.len() && is_word(s[j]);
            if last_word != next_word {
                v.push((st0, j));
                i = j;
                continue;
            }
        }
        i += 1;
    }
    v
}

/// re.compile("\\([^)]+\\)").finditer
fn paren_matches(s: &[char]) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s[i] == '(' {
            if let Some(r) = (i + 1..s.len()).position(|k| s[k] == ')') {
                let j = i + 1 + r;
                if j > i + 1 {
                    v.push((i, j + 1));
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    v
}

/// stock 2178-2190.
pub fn colorize_symbol(op: &str, lhs: bool, ctx: &ColorCtx) -> String {
    if let Some(a) = ctx.sym_anchor.get(op) {
        let cl = if ctx.sym_data.contains(op) { "va" } else { "sm" };
        return apply_class(cl, op, Some(a), lhs);
    }
    if let Some(a) = ctx.const_anchor.get(op) {
        return apply_class("cn", op, Some(a), lhs);
    }
    if let Some(a) = ctx.mac_anchor.get(op) {
        // stock 2186-2187
        return apply_class("ma", op, Some(a), lhs);
    }
    if let Some(a) = ctx.form_anchor.get(op) {
        return apply_class("fo", op, Some(a), lhs);
    }
    op.to_string()
}

/// stock 2192-2245.
pub fn colorize_operand(operand: &str, ctx: &ColorCtx) -> String {
    // strip #nnn suffixes, reversed like stock (same result: disjoint)
    let mut ch: Vec<char> = operand.chars().collect();
    for (s0, e0) in pound_matches(&ch).into_iter().rev() {
        ch.drain(s0..e0);
    }
    let mut op: String = ch.into_iter().collect();
    let mut prefix = String::new();
    let mut suffix = String::new();
    if op.starts_with("=H'") {
        prefix = "=H'".to_string();
        op = op[3..].to_string();
        if op.ends_with('\'') {
            suffix = "'".to_string();
            op.pop();
        }
    }
    let fields: Vec<String> = op
        .split(',')
        .map(|f| {
            let cs: Vec<char> = f.chars().collect();
            let idx = cs
                .iter()
                .position(|c| *c == '+')
                .or_else(|| cs.iter().position(|c| *c == '-'))
                .unwrap_or(cs.len());
            colorize_symbol(&cslice(&cs, 0, idx), false, ctx) + &cslice(&cs, idx, cs.len())
        })
        .collect();
    let out = prefix + &fields.join(",") + &suffix;
    // parenthesized expressions: colorize known constants, reversed order
    let cs: Vec<char> = out.chars().collect();
    let mut parts = cs.clone();
    for (ms, me) in paren_matches(&cs).into_iter().rev() {
        let mut expr: Vec<char> = cs[ms..me].to_vec();
        for (ns, ne) in constant_name_matches(&expr).into_iter().rev() {
            let name: String = expr[ns..ne].iter().collect();
            if let Some(a) = ctx.const_anchor.get(&name) {
                let rep: Vec<char> = apply_class("cn", &name, Some(a), false).chars().collect();
                expr.drain(ns..ne);
                expr.splice(ns..ns, rep);
            }
        }
        parts.drain(ms..me);
        parts.splice(ms..ms, expr);
    }
    parts.into_iter().collect()
}

/// stock 2246-2310.
pub fn colorize(raw_in: &str, ctx: &ColorCtx) -> String {
    if raw_in.is_empty() {
        return raw_in.to_string();
    }
    let mut raw: Vec<char> = raw_in.chars().collect();
    let mut flow = String::new();
    if raw.len() >= 71 && raw[70] != ' ' {
        flow = apply_class("fl", &raw[70].to_string(), None, false);
        raw.truncate(70);
    }
    if raw[0] == '*' {
        return apply_class("co", &cslice(&raw, 0, raw.len()).replace('<', "&lt;"), None, false)
            + &flow;
    }
    if raw.len() < 9 || raw[6] != ' ' {
        return cslice(&raw, 0, raw.len()); // stock returns (raw) — flow dropped
    }
    let opcode_column = if raw[7] == ' ' && raw[8] != ' ' { 8 } else { 7 };
    let operand_column = opcode_column + 8;
    let mut comment_column = raw.len();
    let mut n = operand_column;
    while n < raw.len() {
        comment_column = n;
        if raw[n] == ' ' {
            break;
        }
        n += 1;
    }
    if comment_column == raw.len() - 1 && raw[comment_column] != ' ' {
        comment_column += 1;
    }
    let lhs_s = cslice(&raw, 0, opcode_column).trim_end().to_string();
    let opcode_s = cslice(&raw, opcode_column, operand_column).trim_end().to_string();
    let operand_s = cslice(&raw, opcode_column + 8, comment_column);
    let mut lhs_class = String::new();
    let mut lhs_anchor: Option<String> = None;
    if ctx.const_anchor.contains_key(&lhs_s)
        && ["EQU", "REQ", "DEQD", "DEQS"].contains(&opcode_s.as_str())
    {
        lhs_class = "cn".to_string();
        lhs_anchor = ctx.const_anchor.get(&lhs_s).cloned();
    } else if ctx.sym_anchor.contains_key(&lhs_s) {
        lhs_class = if ctx.sym_data.contains(&lhs_s) { "va" } else { "sm" }.to_string();
        lhs_anchor = ctx.sym_anchor.get(&lhs_s).cloned();
    }
    // stock 2284-2286: MACRO definitions anchor their name as `ma`.
    else if opcode_s == "MACRO" {
        lhs_class = "ma".to_string();
        lhs_anchor = ctx.mac_anchor.get(&lhs_s).cloned();
    } else if opcode_s == "FORM" {
        lhs_class = "fo".to_string();
        lhs_anchor = ctx.form_anchor.get(&lhs_s).cloned();
    }
    let opcode_class = if OPCODES.contains(&opcode_s.as_str()) {
        "op"
    } else if opcode_s == "CALL" || opcode_s == "TELM" || ctx.mac_anchor.contains_key(&opcode_s) {
        // stock 2294: `opcode in macros` covers listed calls and macro bodies.
        "ma"
    } else if ctx.form_anchor.contains_key(&opcode_s) {
        "fo"
    } else {
        "ps"
    };
    let lhs_raw = cslice(&raw, 0, opcode_column);
    let op_raw = cslice(&raw, opcode_column, operand_column);
    let out_lhs = if !lhs_class.is_empty() && !lhs_s.is_empty() {
        apply_class(&lhs_class, &lhs_raw, lhs_anchor.as_deref(), true)
    } else {
        lhs_raw
    };
    let out_op = if !opcode_class.is_empty() && !opcode_s.is_empty() {
        apply_class(opcode_class, &op_raw, None, false)
    } else {
        op_raw
    };
    let out_operand = colorize_operand(&operand_s, ctx);
    let comment = cslice(&raw, comment_column, raw.len());
    let out_comment = apply_class("co", &comment.replace('<', "&lt;"), None, false);
    out_lhs + &out_op + &out_operand + &out_comment + &flow
}
