//! Port of stock `trace.c` — trace/register-dump line formatters shared
//! by batch (plain) and debug (ANSI) modes. Buffer-size quirks of the C
//! originals are preserved at the same constants (changes 2048, prefix
//! 400, changes blob 4096, per-line 200, final out 4096) — see NOTES.md.
//!
//! `reg_dump` seam: the stock function pulls its inputs out of a live
//! `CPU` (register bank selected by PSW, FP bank 2, PSW fields). That
//! extraction belongs to the CPU tier, so this port takes the already
//! extracted words (`RegDumpIn`); the golden `# G` lines carry the stock
//! accessor values so the seam itself is also pinned.

use crate::strfmt::{as_hex, str_lpad, str_rpad};
use crate::symtab::SymbolTable;

#[derive(Debug, Clone, Copy)]
pub struct TraceColors {
    pub reset: &'static str,
    pub bold: &'static str,
    pub dim: &'static str,
    pub red: &'static str,
    pub green: &'static str,
    pub yellow: &'static str,
    pub blue: &'static str,
    pub magenta: &'static str,
    pub cyan: &'static str,
    pub white: &'static str,
    pub bgred: &'static str,
}

pub const TRACE_COLOR_ANSI: TraceColors = TraceColors {
    reset: "\x1b[0m",
    bold: "\x1b[1m",
    dim: "\x1b[2m",
    red: "\x1b[31m",
    green: "\x1b[32m",
    yellow: "\x1b[33m",
    blue: "\x1b[34m",
    magenta: "\x1b[35m",
    cyan: "\x1b[36m",
    white: "\x1b[37m",
    bgred: "\x1b[41m",
};

pub const TRACE_COLOR_PLAIN: TraceColors = TraceColors {
    reset: "",
    bold: "",
    dim: "",
    red: "",
    green: "",
    yellow: "",
    blue: "",
    magenta: "",
    cyan: "",
    white: "",
    bgred: "",
};

#[derive(Debug, Clone, PartialEq)]
pub struct RegChange {
    pub name: Vec<u8>,
    pub old_val: u32,
    pub new_val: u32,
}

/// `Number::asHex(8)` for everything except CC/NIA (plain decimal).
pub fn trace_format_reg_val(name: &[u8], val: u32) -> Vec<u8> {
    if name == b"CC" || name == b"NIA" {
        val.to_string().into_bytes()
    } else {
        as_hex(val as i64, 8, 16) // stock callers pass char[16]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TraceLineOpts<'a> {
    pub color: Option<&'a TraceColors>,
    pub sym: Option<&'a SymbolTable>,
    pub step_width: i32,
    pub nia_width: i32,
    pub elapsed_time_us: Option<f64>,
}

fn fmt_t(elapsed: f64) -> String {
    // stock "T=%.2f ": glibc printf and Rust both round the binary value
    // half-to-even at 2 decimals; goldens use exactly-representable
    // halves where the tie rule is observable.
    format!("T={elapsed:.2} ")
}

pub fn trace_format_line(
    step: i32,
    nia: u32,
    hw1: u32,
    hw2: u32,
    disasm: &[u8],
    instr_len: i32,
    changes: &[RegChange],
    opts: &TraceLineOpts,
    out_size: usize,
) -> Vec<u8> {
    let c = opts.color.unwrap_or(&TRACE_COLOR_PLAIN);
    let step_width = if opts.step_width != 0 { opts.step_width } else { 6 };
    let nia_width = if opts.nia_width != 0 { opts.nia_width } else { 5 };

    let step_str = str_lpad(step.to_string().as_bytes(), b" ", step_width, 32);
    let nia_str = as_hex(nia as i64, nia_width, 24);

    let mut sect = Vec::new();
    if let Some(sym) = opts.sym {
        sect.push(b' ');
        sect.extend_from_slice(&sym.format_csect(nia));
    }

    let hw1_str = as_hex(hw1 as i64, 4, 16);
    let hw2_str = if instr_len > 1 { as_hex(hw2 as i64, 4, 16) } else { b"    ".to_vec() };

    // stock changesStr[2048] with snprintf-position accounting
    let mut changes_str: Vec<u8> = Vec::new();
    if !changes.is_empty() {
        let mut pos: usize = 0; // would-be length (snprintf semantics)
        let append = |s: &[u8], pos: &mut usize, out: &mut Vec<u8>| {
            if *pos < 2048 {
                let take = s.len().min(2047 - *pos);
                out.extend_from_slice(&s[..take]);
            }
            *pos += s.len();
        };
        append(b"  ", &mut pos, &mut changes_str);
        for (i, ch) in changes.iter().enumerate() {
            if pos >= 2048 {
                break;
            }
            let old = trace_format_reg_val(&ch.name, ch.old_val);
            let new = trace_format_reg_val(&ch.name, ch.new_val);
            if i > 0 {
                append(b", ", &mut pos, &mut changes_str);
            }
            let mut tok = ch.name.clone();
            tok.extend_from_slice(b": ");
            tok.extend_from_slice(&old);
            tok.extend_from_slice(b"->");
            tok.extend_from_slice(&new);
            append(&tok, &mut pos, &mut changes_str);
        }
    }

    let disasm_padded = str_rpad(disasm, b" ", 28, 256);
    let time_str = match opts.elapsed_time_us {
        Some(e) => fmt_t(e).into_bytes(),
        None => Vec::new(),
    };

    // snprintf(out, outSize, "%s[%s]%s %s%s%s: %s %s  %s%s%s%s", dim,
    //          step, reset, time, nia, sect, hw1, hw2, disasm, yellow,
    //          changes, reset)
    let parts: [&[u8]; 18] = [
        c.dim.as_bytes(),
        b"[",
        &step_str,
        b"]",
        c.reset.as_bytes(),
        b" ",
        &time_str,
        &nia_str,
        &sect,
        b": ",
        &hw1_str,
        b" ",
        &hw2_str,
        b"  ",
        &disasm_padded,
        c.yellow.as_bytes(),
        &changes_str,
        c.reset.as_bytes(),
    ];
    trunc_join(&parts, out_size)
}

/// Stock snprintf-to-buffer truncation over concatenated parts.
fn trunc_join(parts: &[&[u8]], out_size: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if out_size == 0 {
        return out;
    }
    for p in parts {
        let take = p.len().min(out_size - 1 - out.len());
        out.extend_from_slice(&p[..take]);
        if out.len() == out_size - 1 {
            break;
        }
    }
    out
}

/// "NAME: OLD->NEW, ..." wrapped at whole entries; continuation lines
/// indent to the prefix width. Returns the changes portion only.
pub fn trace_format_changes_wrapped(
    line_width: i32,
    prefix: &[u8],
    changes: &[RegChange],
    out_size: usize,
) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if changes.is_empty() {
        return out;
    }
    let prefix_len = prefix.len();
    let mut pos: usize = 0; // would-be, snprintf semantics
    let mut line_len = prefix_len;
    let mut first_on_line = true;
    let mut append = |s: &[u8], out: &mut Vec<u8>| {
        if pos < out_size {
            let take = s.len().min(out_size.saturating_sub(1).saturating_sub(out.len()));
            out.extend_from_slice(&s[..take]);
        }
        pos += s.len();
    };
    for (i, ch) in changes.iter().enumerate() {
        let old = trace_format_reg_val(&ch.name, ch.old_val);
        let new = trace_format_reg_val(&ch.name, ch.new_val);
        let is_last = i == changes.len() - 1;
        let mut token = ch.name.clone();
        token.extend_from_slice(b": ");
        token.extend_from_slice(&old);
        token.extend_from_slice(b"->");
        token.extend_from_slice(&new);
        if !is_last {
            token.extend_from_slice(b", ");
        }
        let token_len = token.len();

        if !first_on_line && line_width > 0 && line_len + token_len > line_width as usize {
            let nl: Vec<u8> = std::iter::once(b'\n')
                .chain(std::iter::repeat(b' ').take(prefix_len))
                .collect();
            append(&nl, &mut out);
            line_len = prefix_len;
            first_on_line = true; // stock sets it; overwritten below before any read (dead in C too)
        }
        append(&token, &mut out);
        line_len += token_len;
        first_on_line = false;
    }
    out
}

/// Full trace-line composer shared by run --debug and gpcops htrace
/// (prefix[400] truncation and 4096 changes blob preserved).
pub fn trace_format_debug_line(
    step: i64,
    nia: u32,
    hw1: u32,
    hw2: u32,
    disasm: &[u8],
    instr_len: i32,
    changes: &[RegChange],
    sym: Option<&SymbolTable>,
    elapsed_time_us: Option<f64>,
    line_width: i32,
    out_size: usize,
) -> Vec<u8> {
    let step_str = str_lpad(step.to_string().as_bytes(), b" ", 5, 32);
    let nia_str = as_hex(nia as i64, 6, 16);

    let mut sect_off = Vec::new();
    if let Some(s) = sym {
        sect_off.push(b' ');
        sect_off.extend_from_slice(&s.format_section_offset(nia));
    }

    let hw1_str = as_hex(hw1 as i64, 4, 16);
    let hw2_str = if instr_len > 1 { as_hex(hw2 as i64, 4, 16) } else { b"    ".to_vec() };
    let disasm_padded = str_rpad(disasm, b" ", 28, 256);
    let time_str = match elapsed_time_us {
        Some(e) => fmt_t(e).into_bytes(),
        None => Vec::new(),
    };

    // prefix[400]: "[%s] %s%s%s: %s %s  %s"
    let prefix = trunc_join(
        &[
            b"[".as_slice(),
            &step_str,
            b"] ".as_slice(),
            &time_str,
            &nia_str,
            &sect_off,
            b": ".as_slice(),
            &hw1_str,
            b" ".as_slice(),
            &hw2_str,
            b"  ".as_slice(),
            &disasm_padded,
        ],
        400,
    );

    let changes_blob = trace_format_changes_wrapped(line_width, &prefix, changes, 4096);
    trunc_join(&[&prefix, &changes_blob], out_size)
}

/// Inputs the stock reg-dump extracts from a live CPU.
#[derive(Debug, Clone, Copy)]
pub struct RegDumpIn {
    pub bank: u32, // psw_get_reg_set
    pub r: [u32; 8],
    pub fp: [u32; 8],
    pub psw1: u32,
    pub psw2: u32,
    pub nia: u32,
    pub cc: u32,
    pub bsr: u32,
    pub dsr: u32,
}

pub const TRACE_REGDUMP_LINES: usize = 6;

pub fn trace_format_reg_dump(step: i32, color: Option<&TraceColors>, inp: &RegDumpIn) -> Vec<Vec<u8>> {
    let c = color.unwrap_or(&TRACE_COLOR_PLAIN);
    let mut lines: Vec<Vec<u8>> = Vec::new();

    let mut head = Vec::new();
    head.extend_from_slice(c.bold.as_bytes());
    head.extend_from_slice(format!("--- Registers (step {step}, bank {}) ---", inp.bank).as_bytes());
    head.extend_from_slice(c.reset.as_bytes());
    lines.push(trunc_line(&head));

    for row_start in [0usize, 4] {
        let mut parts: Vec<Vec<u8>> = Vec::new();
        for k in 0..4 {
            let i = row_start + k;
            let mut p = Vec::new();
            p.extend_from_slice(c.cyan.as_bytes());
            p.extend_from_slice(format!("R{i:02}").as_bytes());
            p.extend_from_slice(c.reset.as_bytes());
            p.push(b'=');
            p.extend_from_slice(&as_hex(inp.r[i] as i64, 8, 16));
            parts.push(p);
        }
        lines.push(trunc_line(&join_line("  ", &parts, true)));
    }
    for row_start in [0usize, 4] {
        let mut parts: Vec<Vec<u8>> = Vec::new();
        for k in 0..4 {
            let i = row_start + k;
            let mut p = Vec::new();
            p.extend_from_slice(c.cyan.as_bytes());
            p.extend_from_slice(format!("FP{i}").as_bytes());
            p.extend_from_slice(c.reset.as_bytes());
            p.push(b'=');
            p.extend_from_slice(&as_hex(inp.fp[i] as i64, 8, 16));
            parts.push(p);
        }
        lines.push(trunc_line(&join_line("  ", &parts, true)));
    }

    let psw1h = as_hex(inp.psw1 as i64, 8, 16);
    let psw2h = as_hex(inp.psw2 as i64, 8, 16);
    const NH: usize = 16;
    let niah = as_hex(inp.nia as i64, 5, NH);
    let mut tail = Vec::new();
    let cy = c.cyan.as_bytes();
    let rs = c.reset.as_bytes();
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"PSW1");
    tail.extend_from_slice(rs);
    tail.push(b'=');
    tail.extend_from_slice(&psw1h);
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"PSW2");
    tail.extend_from_slice(rs);
    tail.push(b'=');
    tail.extend_from_slice(&psw2h);
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"NIA");
    tail.extend_from_slice(rs);
    tail.push(b'=');
    tail.extend_from_slice(&niah);
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"CC");
    tail.extend_from_slice(rs);
    tail.extend_from_slice(format!("={}", inp.cc).as_bytes());
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"BSR");
    tail.extend_from_slice(rs);
    tail.extend_from_slice(format!("={}", inp.bsr).as_bytes());
    tail.extend_from_slice(b"  ");
    tail.extend_from_slice(cy);
    tail.extend_from_slice(b"DSR");
    tail.extend_from_slice(rs);
    tail.extend_from_slice(format!("={}", inp.dsr).as_bytes());
    lines.push(trunc_line(&tail));
    lines
}

fn join_line(sep: &str, parts: &[Vec<u8>], lead: bool) -> Vec<u8> {
    // stock line format is "  %s  %s  %s  %s" — separator doubles as indent
    let mut out = Vec::new();
    if lead {
        out.extend_from_slice(sep.as_bytes());
    }
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(sep.as_bytes());
        }
        out.extend_from_slice(p);
    }
    out
}

/// snprintf(lines[i], 200, ...) truncation
fn trunc_line(s: &[u8]) -> Vec<u8> {
    s[..s.len().min(199)].to_vec()
}
