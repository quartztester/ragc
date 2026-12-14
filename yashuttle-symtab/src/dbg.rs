//! The debugger seam: the four pure statics of stock `debugger.c`
//! (lines 125-182, 1085-1125) — address formatting/resolution against a
//! `SymbolTable` and the command-line tokenizer with gdb-style digit
//! suffix splitting. Everything else in debugger.c (REPL loop,
//! dispatch_command, show_*/cmd_* printf trees, AGEHarness coupling) is
//! DOCUMENT-SKIP per the jWiz precedent — these five functions are the
//! only stdin/stdout-free core the file contains. The oracle compiles
//! the same code verbatim via `oracle/support/dbg_extract.c`.

use crate::strfmt::as_hex;
use crate::strnum::{strtoul_hex_u64};
use crate::symtab::SymbolTable;

pub const DEBUGGER_MAX_TOKENS: usize = 8;

/// debugger.c:125
pub fn format_addr_plain(addr: u32) -> Vec<u8> {
    as_hex(addr as i64, 5, 16)
}

/// debugger.c:132 — "ADDR <label>" / "ADDR <section+offset>" / "ADDR"
pub fn format_addr(sym: &SymbolTable, addr: u32) -> Vec<u8> {
    let hex = as_hex(addr as i64, 5, 16);
    if let Some(label) = sym.get_label_at(addr) {
        let mut out = hex;
        out.extend_from_slice(b" <");
        out.extend_from_slice(&label.name);
        out.push(b'>');
        return out;
    }
    if let Some(sect) = sym.get_section_at(addr) {
        for s in &sym.sections {
            if s.name == sect {
                let offset = addr - s.address;
                let mut out = hex;
                out.extend_from_slice(b" <");
                out.extend_from_slice(sect);
                out.push(b'+');
                out.extend_from_slice(&as_hex(offset as i64, 3, 16));
                out.push(b'>');
                return out;
            }
        }
    }
    hex
}

/// debugger.c:158 — bare/0x-prefixed hex string, else exact symbol name
/// (uppercased caller-side, capped at 63 bytes like stock).
pub fn resolve_addr(sym: &SymbolTable, s: &[u8]) -> Option<u32> {
    let mut p: &[u8] = s;
    if p.starts_with(b"0x") || p.starts_with(b"0X") {
        p = &p[2..];
    }
    let is_hex = !p.is_empty() && p.iter().all(|c| c.is_ascii_hexdigit());
    if is_hex {
        return Some(strtoul_hex_u64(p) as u32);
    }
    let upper: Vec<u8> = s.iter().take(63).map(|c| c.to_ascii_uppercase()).collect();
    sym.symbols.iter().find(|sy| sy.name == upper).map(|sy| sy.address)
}

/// debugger.c:1085 — strtok(" \t") split, capped at MAX_TOKENS.
/// Returns owned copies (C hands out in-line pointers).
pub fn tokenize(line: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for tok in line.split(|c| *c == b' ' || *c == b'\t') {
        if tok.is_empty() {
            continue;
        }
        out.push(tok.to_vec());
        if out.len() == DEBUGGER_MAX_TOKENS {
            break;
        }
    }
    out
}

/// debugger.c:1101 — "step5" -> "step" + "5"; "x32" excluded; only when
/// the first token is letters followed by digits and nothing else; the
/// digit run must be < 32 bytes; argc already at MAX means no split.
pub fn split_digit_suffix(tokens: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let argc = tokens.len();
    if argc == 0 || argc >= DEBUGGER_MAX_TOKENS {
        return tokens.to_vec();
    }
    let tok = &tokens[0];
    if tok == b"x32" {
        return tokens.to_vec();
    }
    let first_digit = tok.iter().position(|c| c.is_ascii_digit());
    let fd = match first_digit {
        Some(i) if i > 0 => i,
        _ => return tokens.to_vec(), // no letters before digits, or no digits
    };
    if !tok[fd..].iter().all(|c| c.is_ascii_digit()) {
        return tokens.to_vec(); // letters after the digit run — leave alone
    }
    if tok.len() - fd >= 32 {
        return tokens.to_vec(); // digitBuf[32] limit in stock
    }
    let mut out = Vec::with_capacity(argc + 1);
    out.push(tok[..fd].to_vec());
    out.push(tok[fd..].to_vec());
    out.extend_from_slice(&tokens[1..]);
    out
}
