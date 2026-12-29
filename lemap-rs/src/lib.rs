//! lemap-rs — Rust port of yaLEMAP (VirtualAGC AGS/AEA cross-assembler)
//! and binLEMAP (binsource→binary tool), byte-faithful to the pinned
//! stock C sources in `~/workspace/agc-tools-virtualagc/yaLEMAP/`
//! (yaLEMAP.c 1590 lines, binLEMAP.c 268 lines, plus the SymbolTable.c
//! machinery yaLEMAP links from yaYUL).
//!
//! Differential scope (tests/lemap_diff.rs vs stock goldens): default
//! mode, `--compare=F`, `--unpound-page`, `--help`, unknown-switch and
//! missing-file paths, for all four pinned .aea inputs + fixtures.
//! `--html` is accepted but writes no HTML artifact (NOTES.md).

pub mod binlemap;
pub mod cscanf;

use cscanf::*;
use std::io::Write;

/// Read a file named by raw C-argv bytes. Portable replacement for the
/// unix-only `OsStr::from_bytes`; real inputs are ASCII map/source names,
/// so the lossy conversion never loses information.
fn read_named(b: &[u8]) -> std::io::Result<Vec<u8>> {
    std::fs::read(&*String::from_utf8_lossy(b))
}

const MEMSIZE: usize = 0o10000;
const REVISION: &str = "1.0";
const MAX_LABEL_LENGTH: usize = 10;
const MAX_CHECKSUM_REGIONS: usize = 16;

const SYMBOL_LABEL: u32 = 2;
const SYMBOL_VARIABLE: u32 = 4;
const SYMBOL_CONSTANT: u32 = 8;

// ---------------------------------------------------------------- formatting

/// C `%0<w>o` on `int`: two's-complement octal of the u32 view, zero-padded.
pub fn foct(v: i32, w: usize) -> String {
    let s = format!("{:o}", v as u32);
    if s.len() >= w {
        s
    } else {
        format!("{}{}", "0".repeat(w - s.len()), s)
    }
}

/// C `%-<w>s` on bytes: left-justify, never truncate.
fn fstr(b: &[u8], w: usize) -> String {
    let s = String::from_utf8_lossy(b).into_owned();
    if s.len() >= w {
        s
    } else {
        format!("{}{}", s, " ".repeat(w - s.len()))
    }
}

/// C `%<w>d` right-justify space-padded.
fn fdec(v: i32, w: usize) -> String {
    let s = v.to_string();
    if s.len() >= w {
        s
    } else {
        format!("{}{}", " ".repeat(w - s.len()), s)
    }
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

// ---------------------------------------------------------------- symbol table

/// Mirror of yaYUL's `Address_t` as yaLEMAP uses it. Only the fields the
/// program touches are mutated; `sreg` models the 12-bit bitfield
/// (truncated on every store). The struct is a reused scratch across lines
/// (C stack local), so stale fields survive exactly like in C.
#[derive(Clone, Copy, Default)]
pub struct AddrVal {
    pub invalid: bool,
    pub constant: bool,
    pub address: bool,
    pub sreg: u16,
    pub value: i32,
    pub syllable: i32,
}

impl AddrVal {
    /// gcc x86-64 LE bitfield layout of the first u32 of Address_t.
    fn bits(&self) -> u32 {
        (self.invalid as u32)
            | ((self.constant as u32) << 1)
            | ((self.address as u32) << 2)
            | (((self.sreg & 0xFFF) as u32) << 3)
    }
}

#[derive(Clone)]
struct Sym {
    addr: AddrVal,
    name: Vec<u8>,
    ftype: u32,
    lineno: u32,
    filename: Vec<u8>,
}

#[derive(Clone)]
pub struct LineRec {
    pub addr: AddrVal,
    pub filename: Vec<u8>,
    pub lineno: i32,
}

struct Symtab {
    syms: Vec<Sym>,
}

impl Symtab {
    fn new() -> Self {
        Symtab { syms: Vec::new() }
    }

    /// yaYUL AddSymbol: names longer than 10 bytes are rejected with a
    /// printf and not inserted.
    fn add(&mut self, name: &[u8]) {
        if name.len() > MAX_LABEL_LENGTH {
            println!("Symbol name \"{}\" is too long.", lossy(name));
            return;
        }
        self.syms.push(Sym {
            addr: AddrVal { invalid: true, ..Default::default() },
            name: name.to_vec(),
            ftype: 0,
            lineno: 0,
            filename: Vec::new(),
        });
    }

    /// SortSymbols: sort by strcmp name, drop duplicates (printing one
    /// line per removed entry). Returns the duplicate count.
    fn sort(&mut self) -> i32 {
        self.syms.sort_by(|a, b| a.name.cmp(&b.name));
        let mut dups = 0;
        let mut i = 1;
        while i < self.syms.len() {
            if self.syms[i - 1].name == self.syms[i].name {
                println!(
                    "Symbol \"{}\" (namespace 0) is multiply-defined.",
                    lossy(&self.syms[i].name)
                );
                dups += 1;
                self.syms.remove(i);
            } else {
                i += 1;
            }
        }
        dups
    }

    fn find(&self, name: &[u8]) -> Option<usize> {
        if name.len() > MAX_LABEL_LENGTH {
            return None;
        }
        self.syms.iter().position(|s| s.name == name)
    }

    /// EditSymbolNew.
    fn edit(&mut self, name: &[u8], v: &AddrVal, ftype: u32, filename: &[u8], lineno: i32) {
        if let Some(idx) = self.find(name) {
            let s = &mut self.syms[idx];
            s.addr = *v;
            s.ftype = ftype;
            s.lineno = lineno as u32;
            s.filename = filename.to_vec();
        } else {
            println!(
                "Implementation error: symbol 0,\"{}\" lost between passes.",
                lossy(name)
            );
        }
    }

    fn unresolved(&self) -> usize {
        self.syms.iter().filter(|s| s.addr.invalid).count()
    }

    /// WriteSymbolsToFile: raw gcc x86-64 SymbolFile_t header + Symbol_t +
    /// SymbolLine_t records, little-endian (a no-op swap on this box, which
    /// is what the goldens capture).
    fn write_file(&self, lines: &[LineRec], fname: &str, cwd: &[u8]) -> bool {
        let mut buf: Vec<u8> = Vec::new();
        let mut path = vec![0u8; 1024];
        let n = cwd.len().min(1023);
        path[..n].copy_from_slice(&cwd[..n]);
        buf.extend_from_slice(&path);
        buf.extend_from_slice(&(self.syms.len() as i32).to_le_bytes());
        buf.extend_from_slice(&(lines.len() as i32).to_le_bytes());
        for s in &self.syms {
            // Symbol_t: Namespace(1) Name[11] Value{bits,val,syll}(12)
            //           Type(4) FileName[257] pad(3) LineNumber(4) = 288
            buf.push(0); // Namespace, always 0 (SymbolTable.c:712)
            let mut name = vec![0u8; 11];
            let n = s.name.len().min(11);
            name[..n].copy_from_slice(&s.name[..n]);
            buf.extend_from_slice(&name);
            buf.extend_from_slice(&s.addr.bits().to_le_bytes());
            buf.extend_from_slice(&s.addr.value.to_le_bytes());
            buf.extend_from_slice(&s.addr.syllable.to_le_bytes());
            buf.extend_from_slice(&s.ftype.to_le_bytes());
            let mut f = vec![0u8; 257];
            let n = s.filename.len().min(256);
            f[..n].copy_from_slice(&s.filename[..n]);
            buf.extend_from_slice(&f);
            buf.extend_from_slice(&[0u8; 3]); // alignment
            buf.extend_from_slice(&s.lineno.to_le_bytes());
        }
        for l in lines {
            buf.extend_from_slice(&l.addr.bits().to_le_bytes());
            buf.extend_from_slice(&l.addr.value.to_le_bytes());
            buf.extend_from_slice(&l.addr.syllable.to_le_bytes());
            let mut f = vec![0u8; 256];
            let n = l.filename.len().min(256);
            f[..n].copy_from_slice(&l.filename[..n]);
            buf.extend_from_slice(&f);
            buf.extend_from_slice(&l.lineno.to_le_bytes());
        }
        std::fs::File::create(fname)
            .and_then(|mut fp| fp.write_all(&buf))
            .is_ok()
    }
}

// ---------------------------------------------------------------- assembler

struct Region {
    start: i32,
    stop: i32,
    store: i32,
}

pub struct Asm {
    mem: Vec<i32>,
    valid: Vec<bool>,
    err: i32,
    warn: i32,
    file_selected: Vec<u8>,
    lines: i32,
    in_header: bool,
    dummy: i32, // C &Dummy: lines consumed inside HtmlCheck, per pass
    end_seen: bool,
    unpound_page: bool,
    regions: Vec<Region>,
    symtab: Symtab,
    line_table: Vec<LineRec>,
    lst: Box<dyn Write>,
    bins: Option<Box<dyn Write>>,
    // per-line parse state (C statics, reset per line)
    label: Vec<u8>,
    opfield: Vec<u8>,
    vars: Vec<u8>,
    sd: Vec<u8>,
    comment: Option<Vec<u8>>,
}

impl Asm {
    fn new(lst: Box<dyn Write>) -> Asm {
        Asm {
            mem: vec![0; MEMSIZE],
            valid: vec![false; MEMSIZE],
            err: 0,
            warn: 0,
            file_selected: Vec::new(),
            lines: 0,
            in_header: true,
            dummy: 0,
            end_seen: false,
            unpound_page: false,
            regions: Vec::new(),
            symtab: Symtab::new(),
            line_table: Vec::new(),
            lst,
            bins: None,
            label: Vec::new(),
            opfield: Vec::new(),
            vars: Vec::new(),
            sd: Vec::new(),
            comment: None,
        }
    }

    fn lst(&mut self, s: &str) {
        let _ = self.lst.write_all(s.as_bytes());
    }

    fn sing(&mut self, s: &str) {
        if let Some(b) = &mut self.bins {
            let _ = b.write_all(s.as_bytes());
        }
    }

    fn err_msg(&mut self, msg: &str) {
        self.err += 1;
        self.lst(&format!("*** Error *** {}\n", msg));
        eprintln!(
            "{}:{}: Error: {}",
            lossy(&self.file_selected),
            self.lines,
            msg
        );
    }

    fn warn_msg(&mut self, msg: &str) {
        self.warn += 1;
        self.lst(&format!("*** Warning *** {}\n", msg));
        eprintln!(
            "{}:{}: Warning: {}",
            lossy(&self.file_selected),
            self.lines,
            msg
        );
    }

    fn msg(&mut self, msg: &str) {
        self.lst(&format!("{}\n", msg));
        eprintln!("{}", msg);
    }

    /// yaLEMAP AddressPrint.
    fn address_print(lst: &mut Box<dyn Write>, a: &AddrVal) {
        if a.invalid {
            let _ = write!(lst, "????\t");
        } else if a.constant {
            let _ = write!(lst, "{}\t", foct(a.value & 0o7777, 4));
        } else if a.address {
            let _ = write!(lst, "{}\t", foct(a.sreg as i32 & 0o7777, 4));
        } else {
            let _ = write!(lst, "int-err ");
        }
    }

    fn print_comments(&mut self, mut i: usize) {
        let mut print_junk = false;
        let mut junk_size = 0usize;
        let comment = self.comment.clone().unwrap_or_default();
        let has_comment = self.comment.as_ref().map_or(false, |c| !c.is_empty());
        if has_comment {
            if i <= 6 && !self.sd.is_empty() {
                if self.sd.len() > 5 {
                    i = 7 - i;
                    junk_size = 8;
                } else {
                    i = 10 - i;
                    junk_size = 5;
                }
                print_junk = true;
            } else if i < 16 {
                i = 16 - i;
            } else {
                i = 1;
            }
            if print_junk {
                let s = format!(
                    "{}{} #{}",
                    " ".repeat(i),
                    fstr(&self.sd, junk_size),
                    lossy(&comment)
                );
                self.lst(&s);
            } else {
                let s = format!("{}#{}", " ".repeat(i), lossy(&comment));
                self.lst(&s);
            }
        }
        self.lst("\n");
    }

    fn print_vars_comments(&mut self) {
        let n = self.vars.len();
        let s = lossy(&self.vars.clone());
        self.lst(&s);
        self.print_comments(n);
    }

    // ------------------------------------------------------------ evaluation

    /// EvaluateDecimal. Returns (value, out_of_range_retval).
    fn evaluate_decimal(&mut self, tok: &[u8]) -> (i32, bool) {
        let mut pos = 0usize;
        let mut sign = 1i32;
        if pos < tok.len() && tok[pos] == b'+' {
            pos += 1;
        } else if pos < tok.len() && tok[pos] == b'-' {
            sign = -1;
            pos += 1;
        }
        let mut integer: i64 = 0;
        while pos < tok.len() && tok[pos].is_ascii_digit() {
            integer = (tok[pos] - b'0') as i64 + integer * 10;
            pos += 1;
        }
        if pos >= tok.len() || (tok[pos] != b'.' && tok[pos] != b'B' && tok[pos] != b'E') {
            let mut i = integer as i32;
            if i > 0o377777 {
                i = 0;
                return (0i32.wrapping_mul(sign), true);
            }
            return (i.wrapping_mul(sign), false);
        }
        let mut numerator: i64 = 0;
        let mut denominator: i64 = 1;
        if pos < tok.len() && tok[pos] == b'.' {
            pos += 1;
            while pos < tok.len() && tok[pos].is_ascii_digit() {
                numerator = (tok[pos] - b'0') as i64 + 10 * numerator;
                denominator *= 10;
                pos += 1;
            }
        }
        let rest = &tok[pos..];
        let (n1, mut v1) = b_d_e(rest);
        let (bn, en);
        if n1 > 0 {
            bn = v1[0];
            if n1 == 1 {
                en = 0;
            } else {
                en = v1.remove(1);
            }
        } else {
            let (n2, v2) = e_d_b(rest);
            if n2 == 2 {
                en = v2[0];
                bn = v2[1];
            } else {
                self.err_msg("Missing binary point.");
                return (0, false);
            }
        }
        let value = (integer as f64) + (numerator as f64) / (denominator as f64);
        let value = value * 10f64.powi(en as i32) * 2f64.powi(17 - bn as i32);
        // C `i = Value + 0.5;` truncates toward zero (Rust `as` saturates,
        // and any saturated value trips the 0377777 range check identically).
        let mut i = (value + 0.5) as i32;
        let mut ret = false;
        if i > 0o377777 {
            i = 0;
            ret = true;
        }
        ((i as i32).wrapping_mul(sign), ret)
    }

    /// EvaluateOctal. Returns (value, retval!=0).
    fn evaluate_octal(&mut self, tok: &[u8]) -> (i32, bool) {
        let mut ret = false;
        let (n, v) = oct_only(tok);
        let mut i = 0i32;
        if n == 1 {
            i = v[0] as i32;
        } else {
            self.err_msg("Not an octal value.");
            ret = true;
        }
        for &c in tok.iter().take_while(|&&c| c != b',') {
            if !(b'0'..=b'7').contains(&c) {
                self.err_msg("Non-octal digits in variable field.");
                ret = true;
                break;
            }
        }
        let _ = &mut i;
        (i, ret)
    }

    /// EvaluateExpression: `+`/`-` chained labels, constants, `*`.
    /// force_octal: -1 decimal, 0 auto, 1 octal.
    fn evaluate_expression(&mut self, expr: &[u8], location: i32, force_octal: i32, addr: &mut AddrVal) -> i32 {
        let mut num_addresses = 0i32;
        let mut value = 0i32;
        let mut ret_val = 0i32;
        let mut s = expr;
        // C local `int i` shared across the two number branches (uninit in
        // C; empty tokens are UB there — we keep the last value, 0 initial).
        let mut i_scratch = 0i32;
        loop {
            if s.is_empty() || s[0] == b',' {
                break;
            }
            let mut sign = 1i32;
            if s[0] == b'+' {
                s = &s[1..];
            } else if s[0] == b'-' {
                sign = -1;
                s = &s[1..];
            }
            let mut end = 1.min(s.len());
            while end < s.len() && s[end] != b',' && s[end] != b'-' && s[end] != b'+' {
                end += 1;
            }
            let tok = &s[..end];
            if tok.iter().all(|c| c.is_ascii_digit()) {
                // C treats the (vacuously all-digit) empty token as a number
                if force_octal == -1 || (tok.len() <= 3 && force_octal != 1) {
                    let (n, v) = dec_only(tok);
                    if n == 1 {
                        i_scratch = v[0] as i32;
                    }
                    value = value.wrapping_add(i_scratch.wrapping_mul(sign));
                } else {
                    let mut i = 0i32;
                    let (n, v) = oct_then_dec(tok);
                    if n != 1 {
                        ret_val = 1;
                    } else {
                        i = v[0] as i32;
                    }
                    value = value.wrapping_add(i.wrapping_mul(sign));
                }
            } else if !tok.is_empty() && tok[0] == b'*' {
                value = value.wrapping_add(location.wrapping_mul(sign));
            } else {
                let found = self.symtab.find(tok).map(|idx| self.symtab.syms[idx].addr);
                match found {
                    None => {
                        addr.invalid = true;
                        addr.constant = false;
                        addr.address = false;
                        ret_val = 2;
                        break;
                    }
                    Some(a) if a.invalid => {
                        addr.invalid = true;
                        addr.constant = false;
                        addr.address = false;
                        ret_val = 2;
                        break;
                    }
                    Some(a) => {
                        if a.constant {
                            value = value.wrapping_add(a.value.wrapping_mul(sign));
                        } else if a.address {
                            value = value.wrapping_add((a.sreg as i32).wrapping_mul(sign));
                            num_addresses += sign;
                        }
                    }
                }
            }
            s = &s[end.min(s.len())..];
        }
        if ret_val != 0 {
            addr.invalid = true;
            addr.constant = false;
            addr.address = false;
        } else {
            addr.invalid = false;
            if num_addresses == 1 {
                addr.address = true;
                addr.constant = false;
                addr.sreg = (value & 0xFFF) as u16;
            } else {
                addr.constant = true;
                addr.address = false;
                addr.value = value;
            }
        }
        ret_val
    }

    // ------------------------------------------------------------ line text

    /// Newline strip + toupper + comment split, exactly as PassLemap.
    fn parse_line(&mut self, raw: &[u8]) -> Vec<u8> {
        let mut s: Vec<u8> = Vec::with_capacity(raw.len());
        self.comment = None;
        let mut comment_at: Option<usize> = None;
        for &c in raw {
            if c == b'#' && comment_at.is_none() {
                comment_at = Some(s.len());
                s.push(c);
            } else if c == b'\n' {
                break;
            } else if comment_at.is_none() {
                s.push(c.to_ascii_uppercase());
            } else {
                s.push(c);
            }
        }
        if let Some(at) = comment_at {
            s.truncate(at);
            let mut tail: Vec<u8> = raw[at + 1..].to_vec();
            if tail.last() == Some(&b'\n') {
                tail.pop();
            }
            self.comment = Some(tail);
        }
        s
    }

    fn parse_fields(&mut self, s: &[u8]) {
        self.label.clear();
        self.opfield.clear();
        self.vars.clear();
        self.sd.clear();
        if s.is_empty() {
            return;
        }
        if !is_c_space(s[0]) {
            let (n, toks) = words(s, 4);
            let n = n.max(0) as usize;
            if n > 0 {
                self.label = toks[0].clone();
            }
            if n > 1 {
                self.opfield = toks[1].clone();
            }
            if n > 2 {
                self.vars = toks[2].clone();
            }
            if n > 3 {
                self.sd = toks[3].clone();
            }
        } else {
            let (n, toks) = words(s, 3);
            let n = n.max(0) as usize;
            if n > 0 {
                self.opfield = toks[0].clone();
            }
            if n > 1 {
                self.vars = toks[1].clone();
            }
            if n > 2 {
                self.sd = toks[2].clone();
            }
        }
    }

    // ------------------------------------------------------------ passes

    /// PassLemap. action: -1 symbol collect, 0 resolve, 1 listing.
    fn pass(&mut self, lines: &[Vec<u8>], action: i32) -> usize {
        self.lines = 0;
        self.err = 0;
        self.warn = 0;
        self.dummy = 0; // C `int Dummy = 0` local to PassLemap
        self.end_seen = false;
        let mut addr = AddrVal::default();
        let mut location = 0i32;
        let mut line_address = AddrVal::default();
        let mut i = 0usize;
        let mut pending = false; // retry line consumed by HtmlCheck, no Lines++
        while i < lines.len() {
            let raw = &lines[i];
            if !pending {
                self.lines += 1;
            }

            if action == 1 && !pending {
                let blank = raw.iter().all(|c| is_c_space(*c));
                let pound_line = raw.starts_with(b"##") && pound_page(raw) != 1;
                if !(blank || pound_line) {
                    self.in_header = false;
                }
            }
            pending = false;

            // HtmlCheck (HtmlOut == NULL): directive consumption.
            let dir = raw.starts_with(b"<HTML \"")
                || raw.starts_with(b"### FILE=\"")
                || raw.starts_with(b"### ANCHOR=")
                || raw.starts_with(b"### STYLE=");
            if dir {
                i += 1;
                continue;
            }
            let pound_insert = (raw.starts_with(b"## ") || raw.starts_with(b"##\t"))
                && !self.in_header
                && !(raw.len() >= 7 && &raw[3..7] == b"Page" && self.unpound_page);
            if pound_insert {
                let mut j = i + 1;
                while j < lines.len() && (lines[j].starts_with(b"## ") || lines[j].starts_with(b"##\t")) {
                    j += 1;
                }
                if j < lines.len() {
                    // consumed ## lines (j-i-1) + terminator (+1, retried in place)
                    self.lines += (j - i) as i32;
                    self.dummy += (j - i) as i32;
                    i = j;
                    pending = true;
                } else {
                    // EOF: only successfully-read lines were counted
                    self.lines += (j - i - 1) as i32;
                    self.dummy += (j - i - 1) as i32;
                    i = j;
                }
                continue;
            }
            let html_tag = raw.starts_with(b"<HTML>") || (raw.starts_with(b"<HTML") && html_width_tag(raw));
            if html_tag {
                let mut j = i + 1;
                let mut eof = false;
                while j < lines.len() {
                    if lines[j].starts_with(b"</HTML>") {
                        break;
                    }
                    j += 1;
                }
                if j >= lines.len() {
                    // fgets failed on the last probe: count reads only
                    self.lines += (j - i - 1) as i32;
                    self.dummy += (j - i - 1) as i32;
                    println!("Premature end-of-file.");
                    eprintln!(
                        "{}:{}: Premature end-of-file.",
                        lossy(&self.file_selected),
                        self.dummy
                    );
                    i = j;
                } else {
                    // lines i+1..=j (including </HTML>) each counted once
                    self.lines += (j - i) as i32;
                    self.dummy += (j - i) as i32;
                    i = j + 1;
                }
                let _ = eof;
                continue;
            }

            let s = self.parse_line(raw);
            self.parse_fields(&s);

            if action == -1 {
                if !self.label.is_empty() {
                    let l = self.label.clone();
                    self.symtab.add(&l);
                }
                i += 1;
                continue;
            }

            let mut operator: Vec<u8> = self.opfield.clone();
            let asterisk: u8 = if operator.first() == Some(&b'*') {
                operator.remove(0);
                b'*'
            } else {
                b' '
            };
            let op = operator;
            let opstr = lossy(&op);

            if action == 0 {
                let label = self.label.clone();
                let vars = self.vars.clone();
                let fs = self.file_selected.clone();
                let ln = self.lines;
                if op.is_empty() || opstr == "END" {
                    // no location counter change
                } else if opstr == "EQU" || opstr == "SYN" {
                    if !label.is_empty() {
                        self.evaluate_expression(&vars, location, 0, &mut addr);
                        self.symtab.edit(&label, &addr, SYMBOL_CONSTANT, &fs, ln);
                    }
                } else if opstr == "DEFINE" {
                    if !label.is_empty() {
                        self.evaluate_expression(&vars, location, 1, &mut addr);
                        self.symtab.edit(&label, &addr, SYMBOL_CONSTANT, &fs, ln);
                    }
                } else if opstr == "DEC" || opstr == "OCT" {
                    if !label.is_empty() {
                        addr.invalid = false;
                        addr.constant = false;
                        addr.address = true;
                        addr.sreg = (location & 0xFFF) as u16;
                        self.symtab.edit(&label, &addr, SYMBOL_VARIABLE, &fs, ln);
                    }
                    location += 1;
                    for &c in &vars {
                        if c == b',' {
                            location += 1;
                        }
                    }
                } else if opstr == "ORG" {
                    self.evaluate_expression(&vars, location, 1, &mut addr);
                    if addr.constant {
                        location = addr.value;
                    } else if addr.address {
                        // C quirk: `Location = Address.Address;` — assigns the
                        // 1-bit flag, not SReg.
                        location = addr.address as i32;
                    }
                    if !label.is_empty() {
                        addr.invalid = false;
                        addr.constant = false;
                        addr.address = true;
                        addr.sreg = (location & 0xFFF) as u16;
                        self.symtab.edit(&label, &addr, SYMBOL_LABEL, &fs, ln);
                    }
                } else if opstr == "BES" {
                    self.evaluate_expression(&vars, location, 0, &mut addr);
                    if addr.constant {
                        location += addr.value;
                    } else if addr.address {
                        location += addr.address as i32;
                    }
                    if !label.is_empty() {
                        addr.invalid = false;
                        addr.constant = false;
                        addr.address = true;
                        addr.sreg = (location & 0xFFF) as u16;
                        self.symtab.edit(&label, &addr, SYMBOL_LABEL, &fs, ln);
                    }
                } else if opstr == "BSS" {
                    if !label.is_empty() {
                        addr.invalid = false;
                        addr.constant = false;
                        addr.address = true;
                        addr.sreg = (location & 0xFFF) as u16;
                        self.symtab.edit(&label, &addr, SYMBOL_LABEL, &fs, ln);
                    }
                    self.evaluate_expression(&vars, location, 0, &mut addr);
                    if addr.constant {
                        location += addr.value;
                    } else if addr.address {
                        location += addr.address as i32;
                    }
                } else {
                    if !label.is_empty() {
                        addr.invalid = false;
                        addr.constant = false;
                        addr.address = true;
                        addr.sreg = (location & 0xFFF) as u16;
                        self.symtab.edit(&label, &addr, SYMBOL_LABEL, &fs, ln);
                    }
                    location += 1;
                    location &= 0o7777;
                }
                i += 1;
                continue;
            }

            // ---- final pass ----
            self.final_line(&op, &opstr, asterisk, &mut addr, &mut line_address, &mut location);
            if self.end_seen {
                break; // C `break` out of the line loop at END
            }
            i += 1;
        }
        if action == 1 {
            if let Some(b) = &mut self.bins {
                let _ = b.flush();
            }
            self.bins = None;
        }
        self.symtab.unresolved()
    }

    fn final_line(
        &mut self,
        op: &[u8],
        opstr: &str,
        asterisk: u8,
        addr: &mut AddrVal,
        line_address: &mut AddrVal,
        location: &mut i32,
    ) {
        let ln = self.lines;
        let label = self.label.clone();
        let vars = self.vars.clone();
        let sd = self.sd.clone();

        if opstr == "CHECKSUM" && vars == *b"RANGE" && oct_dash_oct(&sd).0 == 2 {
            let v = oct_dash_oct(&sd).1;
            let (i, j) = (v[0] as i32, v[1] as i32);
            self.lst(&format!(
                "{}: {}                        \t{}  CHECKSUM RANGE {}-{}\n",
                foct(ln, 4),
                foct(*location, 4),
                fstr(&label, 6),
                foct(i, 4),
                foct(j, 4)
            ));
            if self.regions.len() < MAX_CHECKSUM_REGIONS {
                self.regions.push(Region { start: i, stop: j, store: *location });
            } else {
                self.err_msg("Too many checksum regions defined.");
            }
            self.sing("0p\n");
            *location += 1;
            return;
        }
        if opstr == "END" {
            self.lst(&format!(
                "{}: {}                        \t{}  {}",
                foct(ln, 4),
                foct(*location, 4),
                fstr(&label, 6),
                fstr(op, 8)
            ));
            self.print_comments(24);
            // C `break` — end of file loop; caller stops by end-of-data flag.
            self.end_seen = true;
            return;
        }
        if op.is_empty() {
            let c = self.comment.clone();
            match c {
                None => self.lst(&format!("{}:\n", foct(ln, 4))),
                Some(ref c) if c.is_empty() => self.lst(&format!("{}:\n", foct(ln, 4))),
                Some(ref c) => {
                    self.lst(&format!(
                        "{}:                             \t#{}\n",
                        foct(ln, 4),
                        lossy(c)
                    ));
                    if c.starts_with(b"PAGE ") {
                        self.sing(&format!("\n#{} ---------------------\n", lossy(c)));
                    }
                }
            }
            return;
        }
        if opstr == "EQU" || opstr == "SYN" || opstr == "DEFINE" {
            let sym = self.symtab.find(&label).map(|idx| self.symtab.syms[idx].addr);
            match sym {
                None => {
                    self.err_msg("Label not found.");
                    self.lst(&format!(
                        "{}:                             \t{} {}{}",
                        foct(ln, 4),
                        fstr(&label, 6),
                        asterisk as char,
                        fstr(op, 8)
                    ));
                }
                Some(a) if a.invalid => {
                    self.err_msg("Label not resolved.");
                    self.lst(&format!(
                        "{}:                             \t{} {}{}",
                        foct(ln, 4),
                        fstr(&label, 6),
                        asterisk as char,
                        fstr(op, 8)
                    ));
                }
                Some(a) if a.address => {
                    self.lst(&format!(
                        "{}:                         {}\t{} {}{}",
                        foct(ln, 4),
                        foct(a.sreg as i32, 4),
                        fstr(&label, 6),
                        asterisk as char,
                        fstr(op, 8)
                    ));
                }
                Some(a) if a.constant => {
                    self.lst(&format!(
                        "{}:                         {}\t{} {}{}",
                        foct(ln, 4),
                        foct(a.value, 4),
                        fstr(&label, 6),
                        asterisk as char,
                        fstr(op, 8)
                    ));
                }
                Some(a) => {
                    if a.value > 0o7777 || a.value < -0o4000 {
                        self.warn_msg("Symbol value out of range.");
                        self.lst(&format!(
                            "{}:                         {}\t{} {}{}",
                            foct(ln, 4),
                            foct(0o7777 & a.value, 4),
                            fstr(&label, 6),
                            asterisk as char,
                            fstr(op, 8)
                        ));
                    }
                }
            }
            self.print_vars_comments();
            return;
        }
        if opstr == "DEC" || opstr == "OCT" {
            let force_octal = if opstr == "DEC" { -1 } else { 1 };
            let mut ss: &[u8] = &vars;
            let first = true;
            let mut first = first;
            loop {
                let (val, bad) = if force_octal == 1 {
                    self.evaluate_octal(ss)
                } else {
                    self.evaluate_decimal(ss)
                };
                if bad {
                    self.err_msg("Value out of range.");
                }
                let loc = *location;
                // Address.Constant / Address.Address decide the source field;
                // evaluate_* set constant=1 always, so C stores Value. (The
                // Address branch is unreachable for DEC/OCT, matching C.)
                self.mem[loc as usize] = val;
                if self.valid[loc as usize] {
                    self.warn_msg("Memory location overwritten.");
                }
                let mut m = self.mem[loc as usize];
                if m < -0o400000 || m > 0o777777 {
                    self.err_msg("Value out of range.");
                    m = 0;
                } else {
                    m &= 0o777777;
                }
                self.mem[loc as usize] = m;
                if first {
                    self.lst(&format!(
                        "{}: {}           {}       \t{} {}{}",
                        foct(ln, 4),
                        foct(loc, 4),
                        foct(m, 6),
                        fstr(&label, 6),
                        asterisk as char,
                        fstr(op, 8)
                    ));
                    self.print_vars_comments();
                    first = false;
                } else {
                    self.lst(&format!(
                        "{}: {}           {}\n",
                        foct(ln, 4),
                        foct(loc, 4),
                        foct(m, 6)
                    ));
                }
                self.sing(&format!("{}p\n", foct(m, 1)));
                self.valid[loc as usize] = false; // C: Valid[Location++] = 0;
                *location += 1;
                // advance to next comma-separated value
                let mut k = 0;
                while k < ss.len() && ss[k] != b',' {
                    k += 1;
                }
                if k >= ss.len() {
                    break;
                }
                ss = &ss[k + 1..];
            }
            return;
        }
        if opstr == "ORG" {
            self.evaluate_expression(&vars, *location, 1, addr);
            if addr.constant {
                *location = addr.value;
            } else if addr.address {
                *location = addr.address as i32; // C quirk (flag, not SReg)
            }
            if *location < 0 || *location > 0o7777 {
                self.warn_msg("Address out of range.");
                *location &= 0o7777;
            }
            self.lst(&format!(
                "{}: {}                        \t{}  {}",
                foct(ln, 4),
                foct(*location, 4),
                fstr(&label, 6),
                fstr(op, 8)
            ));
            self.print_vars_comments();
            self.sing(&format!("org {}p\n", foct(*location, 1)));
            return;
        }
        if opstr == "BES" {
            self.evaluate_expression(&vars, *location, 0, addr);
            let mut i = *location;
            if addr.constant {
                *location += addr.value;
            } else if addr.address {
                *location += addr.address as i32;
            }
            if *location < 0 || *location > 0o7777 {
                self.warn_msg("Address out of range.");
                *location &= 0o7777;
            }
            while i < *location {
                self.mem[i as usize] = 0;
                if self.valid[i as usize] {
                    self.warn_msg("Overwriting memory.");
                }
                self.valid[i as usize] = true;
                self.sing("0p");
                i += 1;
            }
            self.lst(&format!(
                "{}: {}                        \t{}  {}",
                foct(ln, 4),
                foct(*location, 4),
                fstr(&label, 6),
                fstr(op, 8)
            ));
            self.print_vars_comments();
            return;
        }
        if opstr == "BSS" {
            self.lst(&format!(
                "{}: {}                        \t{}  {}",
                foct(ln, 4),
                foct(*location, 4),
                fstr(&label, 6),
                fstr(op, 8)
            ));
            self.print_vars_comments();
            self.evaluate_expression(&vars, *location, 0, addr);
            let mut i = *location;
            if addr.constant {
                *location += addr.value;
            } else if addr.address {
                *location += addr.address as i32;
            }
            if *location < 0 || *location > 0o7777 {
                self.warn_msg("Address out of range (above).");
                *location &= 0o7777;
            }
            while i < *location {
                self.mem[i as usize] = 0;
                if self.valid[i as usize] {
                    self.warn_msg("Overwriting memory (above).");
                }
                self.valid[i as usize] = true;
                self.sing("0p");
                i += 1;
            }
            return;
        }

        // ---- instruction arm ----
        let mut opcode = 0i32;
        let known = match opstr {
            "ADD" => 0o22,
            "ADZ" => 0o32,
            "SUB" => 0o24,
            "SUZ" => 0o34,
            "MPY" => 0o6,
            "MPR" => 0o26,
            "MPZ" => 0o36,
            "DVP" => 0o4,
            "COM" => 0o60,
            "ABS" => 0o62,
            "CLA" => 0o20,
            "CLZ" => 0o30,
            "LDQ" => 0o14,
            "STO" => 0o10,
            "STQ" => 0o12,
            "ALS" => 0o56,
            "LLS" => 0o52,
            "LRS" => 0o54,
            "TRA" => 0o40,
            "TSQ" => 0o72,
            "TMI" => 0o46,
            "TOV" => 0o44,
            "AXT" => 0o50,
            "TIX" => 0o42,
            "DLY" => 0o70,
            "INP" => 0o64,
            "OUT" => 0o66,
            _ => -1,
        };
        if known < 0 {
            self.err_msg("Unknown operator.");
        } else {
            opcode = known;
        }
        let mut tag = 0i32;
        let mut a_addr = 0i32;
        self.evaluate_expression(&vars, *location, 0, addr);
        if addr.invalid {
            self.err_msg("Address expression cannot be resolved.");
        } else {
            if addr.constant {
                a_addr = addr.value;
            } else {
                a_addr = addr.sreg as i32;
            }
            if a_addr < 0 || a_addr > 0o7777 {
                self.warn_msg("Address out of range.");
                a_addr &= 0o7777;
            }
            if opstr == "AXT" && a_addr > 7 {
                self.err_msg("Address for index out of range.");
            }
            let mut k = 0;
            while k < vars.len() && vars[k] != b',' {
                k += 1;
            }
            if k < vars.len() {
                // comma: tag expression
                self.evaluate_expression(&vars[k + 1..], *location, 0, addr);
                if addr.invalid {
                    self.err_msg("Tag expression cannot be resolved.");
                } else {
                    if addr.constant {
                        tag = addr.value;
                    } else {
                        tag = addr.sreg as i32;
                    }
                    if tag != 0 && tag != 1 {
                        self.warn_msg("Tag out of range.");
                        tag &= 1;
                    }
                }
            } else if opstr == "TIX" || opstr == "AXT" {
                self.warn_msg("Missing tag.");
                tag = 1;
            }
        }
        let loc = *location;
        self.mem[loc as usize] = ((opcode | tag) << 12) | a_addr;
        if self.valid[loc as usize] {
            self.err_msg("Overwriting memory.");
        }
        self.valid[loc as usize] = true;
        self.lst(&format!(
            "{}: {} {} {} {}              \t{} {}{}",
            foct(ln, 4),
            foct(loc, 4),
            foct(opcode, 2),
            foct(tag, 1),
            foct(a_addr, 4),
            fstr(&label, 6),
            asterisk as char,
            fstr(op, 8)
        ));
        self.print_vars_comments();
        self.sing(&format!(
            "{}p {}p {}p\n",
            foct(opcode, 2),
            foct(tag, 1),
            foct(a_addr, 4)
        ));
        line_address.sreg = (loc & 0xFFF) as u16;
        line_address.address = true;
        let la = *line_address;
        let fs = self.file_selected.clone();
        self.line_table.push(LineRec { addr: la, filename: fs, lineno: ln });
        *location += 1;
        if *location > 0o7777 {
            self.warn_msg("Overflow of memory space.");
            *location &= 0o7777;
        }
    }
}

fn html_width_tag(s: &[u8]) -> bool {
    if s.len() < 7 || !s.starts_with(b"<HTML") {
        return false;
    }
    let mut i = 5;
    let mut w = 0u32;
    let mut ndig = 0;
    while i < s.len() && s[i].is_ascii_digit() && ndig < 2 {
        w = w * 10 + (s[i] - b'0') as u32;
        i += 1;
        ndig += 1;
    }
    ndig > 0 && i < s.len() && s[i] == b'>' && w > 0 && w <= 99
}

// ---------------------------------------------------------------- CLI

/// fgets emulation: split keeping '\n', cap 998-byte segments.
pub fn fgets_split(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for &c in data {
        if c == b'\n' {
            cur.push(c);
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
            if cur.len() == 998 {
                out.push(std::mem::take(&mut cur));
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Runs yaLEMAP exactly as the C `main()` does, relative to the process
/// cwd (all outputs land in cwd like the stock tool). Returns the exit code.
pub fn run_lemap(argv: &[Vec<u8>]) -> i32 {
    println!("AGS cross-assembler yaLEMAP, rev {}", REVISION);
    println!("Copyright 2005,2009 Ronald S. Burkey.");
    println!("Licensed under the General Public License (GPL).");

    let lst_file = match std::fs::File::create("yaLEMAP.lst") {
        Ok(f) => f,
        Err(_) => {
            eprintln!("Cannot create yaLEMAP.lst.");
            return 1;
        }
    };
    let mut asm = Asm::new(Box::new(std::io::BufWriter::new(lst_file)));
    asm.lst("AGS cross-assembler yaLEMAP rev ".to_string().as_str());
    asm.lst(&format!("{}\n", REVISION));
    asm.lst("Copyright 2005 Ronald S. Burkey.\n");
    asm.lst("Licensed under the General Public License (GPL).\n");

    let mut ret_val = 0i32;
    let mut compare: Option<Vec<u8>> = None;
    let mut file_selected: Option<Vec<u8>> = None;
    for arg in argv.iter().skip(1) {
        if arg.starts_with(b"--compare=") {
            compare = Some(arg[10..].to_vec());
        } else if arg == b"--html" {
            // exclusion: HTML artifact not produced (NOTES.md)
        } else if arg == b"--unpound-page" {
            asm.unpound_page = true;
        } else if arg == b"--help" {
            print!("{}", HELP_TEXT);
            ret_val += 1;
        } else if arg.first() == Some(&b'-') || file_selected.is_some() {
            eprintln!("Unknown command-line switch \"{}\".", lossy(arg));
            ret_val += 1;
        } else {
            file_selected = Some(arg.clone());
        }
    }
    if ret_val != 0 {
        return ret_val;
    }
    let fs_bytes = file_selected.clone().unwrap_or_else(|| b"(null)".to_vec());
    asm.file_selected = fs_bytes.clone();
    let data = match file_selected.as_deref().and_then(|f| read_named(f).ok()) {
        Some(d) => d,
        None => {
            eprintln!("The source file \"{}\" does not exist.", lossy(&fs_bytes));
            return 1;
        }
    };
    let lines = fgets_split(&data);

    // passes
    let mut unresolved = asm.pass(&lines, -1);
    let dup_symbols = asm.symtab.sort();
    let mut last_unresolved = unresolved + 1;
    let mut pass_count = 0;
    while unresolved != 0 && unresolved != last_unresolved {
        if pass_count >= 10 {
            break;
        }
        last_unresolved = unresolved;
        unresolved = asm.pass(&lines, 0);
        pass_count += 1;
    }
    asm.bins = std::fs::File::create("yaLEMAP.binsource")
        .ok()
        .map(|f| Box::new(std::io::BufWriter::new(f)) as Box<dyn Write>);
    asm.pass(&lines, 1);

    // checksums
    asm.lst("\n");
    if asm.regions.is_empty() {
        asm.regions.push(Region { start: 0o4000, stop: 0o7776, store: 0o7777 });
    }
    let mut regions = std::mem::take(&mut asm.regions);
    for r in &regions {
        let mut checksum = 0i32;
        let mut i = r.start as usize;
        while i <= r.stop as usize {
            checksum = checksum.wrapping_add(asm.mem.get(i).copied().unwrap_or(0));
            i += 1;
        }
        checksum = 0o777777 & checksum.wrapping_neg();
        let store = r.store as usize;
        if store < MEMSIZE && asm.valid[store] && asm.mem[store] != checksum {
            ret_val += 1;
            let msg = format!(
                "Checksum mismatch at address {} ({}-{}), computed={}, embedded={}.\n",
                foct(r.store, 4),
                foct(r.start, 4),
                foct(r.stop, 4),
                foct(checksum, 6),
                foct(asm.mem[store], 6)
            );
            asm.err_msg(&msg);
        } else if store < MEMSIZE {
            asm.mem[store] = checksum;
            asm.valid[store] = true;
        }
        asm.lst(&format!(
            "CHECKSUM at {} ({}) = {}\n",
            foct(r.store, 4),
            format!("{}-{}", foct(r.start, 4), foct(r.stop, 4)),
            foct(checksum, 6)
        ));
    }
    std::mem::swap(&mut asm.regions, &mut regions);

    // binary output
    let mut bin_ok = true;
    if let Ok(mut f) = std::fs::File::create("yaLEMAP.bin") {
        for w in &asm.mem {
            f.write_all(&[
                (w & 0xFF) as u8,
                ((w >> 8) & 0xFF) as u8,
                ((w >> 16) & 0x03) as u8,
                0,
            ])
            .ok();
        }
    } else {
        bin_ok = false;
        ret_val += 1;
        asm.err_msg("Cannot create output file.");
    }
    let _ = bin_ok;

    // SortLines(SORT_LEMAP): stable by SReg, dedupe with AddressPrint
    println!("Removing the duplicated lines... ");
    asm.line_table.sort_by_key(|l| l.addr.sreg);
    let mut k = 1;
    while k < asm.line_table.len() {
        if asm.line_table[k - 1].addr.sreg == asm.line_table[k].addr.sreg {
            let a = asm.line_table[k - 1].addr;
            Asm::address_print(&mut asm.lst, &a);
            asm.line_table.remove(k);
        } else {
            k += 1;
        }
    }
    // symtab file (C printf("\\nSymbol-table file written.\\n"))
    let cwd = std::env::current_dir().unwrap_or_default();
    if asm
        .symtab
        .write_file(&asm.line_table, "yaLEMAP.symtab", cwd.to_string_lossy().as_bytes())
    {
        println!("\nSymbol-table file written.");
    }

    // listing symbol table
    asm.lst("\n");
    let table: Vec<(Vec<u8>, AddrVal)> =
        asm.symtab.syms.iter().map(|s| (s.name.clone(), s.addr)).collect();
    asm.lst("Symbol Table\n------------\n");
    for (idx, (name, a)) in table.iter().enumerate() {
        if idx != 0 && (idx & 3) == 0 {
            asm.lst("\n");
        }
        asm.lst(&format!("{}: {} ", fdec(idx as i32 + 1, 6), fstr(name, MAX_LABEL_LENGTH)));
        Asm::address_print(&mut asm.lst, a);
        if 3 != (idx & 3) {
            asm.lst("\t");
        }
    }
    asm.lst("\n");
    asm.lst("\n");
    if dup_symbols != 0 {
        asm.msg(&format!("{} duplicate symbols.", dup_symbols));
    } else {
        asm.msg("No duplicate symbols.");
    }

    // binary comparison
    if let Some(cmp_name) = compare {
        asm.lst("\n");
        asm.lst(&format!("File comparison with \"{}\":\n", lossy(&cmp_name)));
        match read_named(&cmp_name) {
            Err(_) => asm.lst("\tCould not open file.\n"),
            Ok(b) => {
                ret_val = 0;
                for loc in 0..0o10000 {
                    let mut word = 0i32;
                    for b4 in 0..4 {
                        let o = loc * 4 + b4;
                        // C fgetc returns EOF(-1) past end of file
                        let byte: i32 = if o < b.len() { b[o] as i32 } else { -1 };
                        word = word.wrapping_add(byte.wrapping_mul(0x100i32.pow(b4 as u32)));
                    }
                    if word != asm.mem[loc] {
                        asm.lst(&format!(
                            "\t{}:  {} != {}\n",
                            foct(loc as i32, 4),
                            foct(word, 6),
                            foct(asm.mem[loc], 6)
                        ));
                    }
                }
                if ret_val == 0 {
                    asm.lst("\tBinary file is correct!\n");
                    println!("Binary file is correct!");
                }
            }
        }
        asm.lst("\n");
    } else {
        ret_val = asm.err + asm.warn;
    }

    if ret_val == 0 && asm.err == 0 && asm.warn == 0 {
        asm.msg("Successful!");
    } else {
        asm.msg(&format!("{} total errors.", asm.err));
        asm.msg(&format!("{} total warnings.", asm.warn));
    }
    if ret_val != 0 {
        let _ = std::fs::remove_file("yaLEMAP.bin");
        let _ = std::fs::remove_file("yaLEMAP.symtab");
    }
    // flush listing
    drop(asm);
    ret_val
}

const HELP_TEXT: &str = "\
Usage:
\tyaLEMAP [OPTIONS] SourceFile
The executable binary is output into the
file yaLEMAP.bin.  The assembly listing is
written to the file yaLEMAP.lst.
The available OPTIONs are:
--compare=F     Compare the binary output to the file F.
                Note that using this switch causes yaLEMAP's
                return code to be totally dependent on the
                result of the file comparison rather than on
                fatal errors and warnings.  This allows (for
                example) for a file comparison to be the basis
                of a regression test run from a makefile.
--html          Causes an HTML file to be created, which is 
                the same as the output listing except that it
                if a lot more convenient to use. It has syntax
                highlighting and hyperlinks from where each
                symbol is used back to where it was defined.
                The top-level HTML file produced is named the
                same as the input source file, except with .html
                replacing .s (if applicable).
--unpound-page  Bypass --html processing for \"## Page\".
";
