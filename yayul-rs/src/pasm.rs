//! Literal Rust port of the stock yaYUL Block-2 (AGC) assembler pass engine.
//! Each function names its C origin. Block1/blk2/Raytheon/Hardware modes are
//! NOT ported (the pinned ropes assemble with default flags).

use crate::tables::{INTERPRETERS, PARSERS};
use std::collections::HashMap;
use std::path::Path;

pub const ILLEGAL: i64 = 0x80000000;

// ---------------------------------------------------------------------------
// Address_t (yaYUL.h). C bitfields truncate on store; setters reproduce that.
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Addr {
    pub invalid: bool,
    pub constant: bool,
    pub address: bool,
    pub sreg: u32, // 12 bits
    pub erasable: bool,
    pub fixed: bool,
    pub unbanked: bool,
    pub banked: bool,
    pub eb: u32, // 3 bits
    pub fb: u32, // 5 bits
    pub superbank: bool,
    pub overflow: bool,
    pub value: i32,
}

impl Addr {
    fn invalid_addr() -> Addr {
        Addr { invalid: true, ..Default::default() }
    }
    fn set_sreg(&mut self, v: i64) {
        self.sreg = (v as u32) & 0o7777;
    }
    fn set_eb(&mut self, v: i64) {
        self.eb = (v as u32) & 7;
    }
    fn set_fb(&mut self, v: i64) {
        self.fb = (v as u32) & 0o37;
    }
    fn reg(n: u32) -> Addr {
        // REG(n) = {0,0,1,n,1,0,1,0,0,0,0,0,n,0}
        Addr { address: true, sreg: n, erasable: true, unbanked: true, value: n as i32, ..Default::default() }
    }
    fn fixedadd(n: u32) -> Addr {
        // FIXEDADD(n) = {0,0,1,n,0,1,1,0,0,0,0,0,n,0}
        Addr { address: true, sreg: n, fixed: true, unbanked: true, value: n as i32, ..Default::default() }
    }
}

/// IncPc.c, Block-2 path.
fn inc_pc(old: &Addr, increment: i64) -> Addr {
    let mut n = *old;
    let (bank_increment, inc) = if increment >= 0 {
        (7 & (increment >> 12), increment & 0o7777)
    } else {
        let m = -increment;
        (-(7 & (m >> 12)), -(0o7777 & m))
    };
    if n.invalid {
        return n;
    }
    if n.constant {
        if n.value < 0 {
            return n;
        } else if n.value < 0o1400 {
            n.constant = false;
            n.address = true;
            n.erasable = true;
            n.fixed = false;
            n.banked = false;
            n.unbanked = true;
            n.eb = 0;
            n.fb = 0;
            n.superbank = false;
            n.set_sreg(n.value as i64);
        } else {
            return n;
        }
    }
    if n.overflow {
        return n;
    }
    let i = n.sreg as i64 + inc; // untruncated local `i` in C
    n.set_sreg(i);
    if n.erasable && n.banked {
        n.set_eb(n.eb as i64 + bank_increment);
    } else if n.fixed && n.banked {
        n.set_fb(n.fb as i64 + bank_increment);
    }
    if n.fixed && bank_increment != 0 && n.fb == 0 {
        n.constant = false;
        n.address = true;
        n.erasable = true;
        n.fixed = false;
        n.banked = false;
        n.unbanked = true;
        n.eb = 0;
        n.fb = 0;
        n.superbank = false;
    }
    let (min, max) = if n.erasable {
        if n.unbanked {
            (0, 0o1377)
        } else if n.banked {
            n.set_eb(n.eb as i64 + bank_increment); // yes, IncPc.c double-increments
            (0o1400, 0o1777)
        } else {
            n.invalid = true;
            return n;
        }
    } else if n.fixed {
        if n.banked {
            n.set_fb(n.fb as i64 + bank_increment); // ditto for FB
            (0o2000, 0o3777)
        } else if n.unbanked {
            (0o4000, 0o7777)
        } else {
            n.invalid = true;
            return n;
        }
    } else {
        n.invalid = true;
        return n;
    };
    if i < min {
        n.overflow = true;
        n.set_sreg(min);
    } else if i > max {
        n.overflow = true;
        n.set_sreg(max);
    }
    if n.unbanked {
        n.value = n.sreg as i32;
    } else if n.erasable {
        n.value = (n.sreg as i32 - 0o1400) + 0o400 * n.eb as i32;
    } else {
        n.value = 0o10000 + (n.sreg as i32 - 0o2000) + 0o2000 * n.fb as i32;
        if n.superbank && n.fb >= 0o30 {
            n.value += 0o10 * 0o2000;
        }
    }
    n
}

/// PseudoToStruct, Block-2 path. Err on out-of-range.
fn pseudo_to_struct(value: i64) -> Result<Addr, Addr> {
    let mut a = Addr::default(); // VALID_ADDRESS
    if !(0..=0o117777).contains(&value) {
        a.invalid = true;
        return Err(a);
    }
    if value <= 0o1377 {
        a.address = true;
        a.erasable = true;
        a.unbanked = true;
        a.set_sreg(value);
    } else if value <= 0o3777 {
        a.address = true;
        a.erasable = true;
        a.banked = true;
        a.set_sreg(0o1400 + (value & 0o377));
        a.set_eb(value / 0o400);
    } else if value <= 0o7777 {
        a.address = true;
        a.fixed = true;
        a.unbanked = true;
        a.set_sreg(value);
    } else {
        a.address = true;
        a.fixed = true;
        a.banked = true;
        a.set_sreg(0o2000 + (value & 0o1777));
        if (0o4000..=0o5777).contains(&value) {
            a.fb = 2;
        } else if (0o6000..=0o7777).contains(&value) {
            a.fb = 3;
        } else if value < 0o110000 {
            a.set_fb((value - 0o10000) / 0o2000);
        } else {
            a.superbank = true;
            a.set_fb((value - 0o30000) / 0o2000);
        }
    }
    a.value = value as i32;
    Ok(a)
}

/// GetOctOrDec.c. Some(v) == C's return 0 (success = numeric).
pub fn get_oct_or_dec(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let mut i = 0usize;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if i >= b.len() || b[i] == b'D' {
        return None;
    }
    // octal scan over the whole string
    let mut k = i;
    while k < b.len() && (b[k] >= b'0' && b[k] <= b'7') {
        k += 1;
    }
    if k == b.len() && k != 0 {
        // sscanf %o into int (glibc wraps at 32 bits)
        let v = i64::from_str_radix(&s.replace('+', ""), 8).ok()?;
        return Some(v as i32 as i64);
    }
    // decimal
    let mut p = 0usize;
    if p < b.len() && (b[p] == b'+' || b[p] == b'-') {
        p += 1;
    }
    let mut has_89 = false;
    let mut q = p;
    while q < b.len() {
        if b[q] == b'8' || b[q] == b'9' {
            has_89 = true;
            q += 1;
        } else if b[q] >= b'0' && b[q] <= b'9' {
            q += 1;
        } else {
            break;
        }
    }
    if (q < b.len() && b[q] == b'D' && q + 1 == b.len() && q != 0) || (has_89 && q == b.len()) {
        let d = if q < b.len() { &s[..q] } else { s };
        let v: i64 = d.parse().ok()?;
        return Some(v as i32 as i64);
    }
    None
}

// ---------------------------------------------------------------------------
// Table types (ParserMatch_t / InterpreterMatch_t)
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    BASIC,
    PSEUDO,
    DOWNLINK,
    INTERP,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    None,
    Parse2CADR,
    Parse2DEC,
    Parse2DECstar,
    Parse2FCADR,
    Parse2OCT,
    ParseAD,
    ParseADS,
    ParseADRES,
    ParseAUG,
    ParseBANK,
    ParseBBCON,
    ParseBBCONstar,
    ParseBLOCK,
    ParseBZF,
    ParseBZMF,
    ParseCA,
    ParseCADR,
    ParseCAE,
    ParseCAF,
    ParseCCS,
    ParseCHECKequals,
    ParseCS,
    ParseDAS,
    ParseDCA,
    ParseDCS,
    ParseDEC,
    ParseDECstar,
    ParseDIM,
    ParseDNCHAN,
    ParseDV,
    ParseDXCH,
    ParseEBANKEquals,
    ParseECADR,
    ParseEDRUPT,
    ParseEQUALS,
    ParseEquate,
    ParseEqMinus,
    ParseEqualsECADR,
    ParseERASE,
    ParseFCADR,
    ParseGENADR,
    ParseGeneral,
    ParseINCR,
    ParseINDEX,
    ParseLXCH,
    ParseMASK,
    ParseMP,
    ParseMSU,
    ParseOCT,
    ParseQXCH,
    ParseRAND,
    ParseREAD,
    ParseROR,
    ParseRXOR,
    ParseSBANKEquals,
    ParseSECSIZ,
    ParseSETLOC,
    ParseSTCALL,
    ParseSTODL,
    ParseSTORE,
    ParseSTOVL,
    ParseSU,
    ParseTC,
    ParseTCF,
    ParseTS,
    ParseVN,
    ParseWAND,
    ParseWOR,
    ParseWRITE,
    ParseXCH,
}

#[derive(Clone, Copy, Debug)]
pub struct OpDef {
    pub name: &'static str,
    pub kind: Kind,
    pub parser: P,
    pub alias_op: &'static str,
    pub alias_operand: &'static str,
    pub adder: i64,
    pub xmask: i64,
    pub adder2: i64,
    pub xmask2: i64,
    pub pinch: bool,
}

// ParseGeneral.c flags
const EXTENDED: i64 = 1 << 0;
const ENUMBER: i64 = 1 << 1;
const KPLUS1: i64 = 1 << 2;
const FIXED: i64 = 1 << 3;
const ERASABLE: i64 = 1 << 4;
const PC0: i64 = 1 << 8;
const PC1: i64 = 1 << 9;
const PC2: i64 = 1 << 10;
const PC3: i64 = 1 << 11;
const PC4: i64 = 1 << 12;
const PC5: i64 = 1 << 13;
const PC6: i64 = 1 << 14;
const PC7: i64 = 1 << 15;
const QC0: i64 = 1 << 16;
const QC1: i64 = 1 << 17;
const QC2: i64 = 1 << 18;
const QC3: i64 = 1 << 19;
const QCNOT0: i64 = 1 << 20;

fn basic_opcode(p: P) -> Option<(i64, i64)> {
    Some(match p {
        P::ParseAD => (0o60000, ENUMBER),
        P::ParseADS => (0o20000, QC3),
        P::ParseAUG => (0o20000, EXTENDED | QC2),
        P::ParseBZMF => (0o60000, EXTENDED | QCNOT0),
        P::ParseBZF => (0o10000, EXTENDED | QCNOT0),
        P::ParseCA => (0o30000, ENUMBER),
        P::ParseCAE => (0o30000, ERASABLE | ENUMBER),
        P::ParseCAF => (0o30000, FIXED | ENUMBER),
        P::ParseCCS => (0o10000, QC0 | ENUMBER),
        P::ParseCS => (0o40000, ENUMBER),
        P::ParseDAS => (0o20000, QC0 | KPLUS1),
        P::ParseDCA => (0o30000, EXTENDED | KPLUS1 | ENUMBER),
        P::ParseDCS => (0o40000, EXTENDED | KPLUS1 | ENUMBER),
        P::ParseDIM => (0o20000, EXTENDED | QC3),
        P::ParseDNCHAN => (0o34000, PC0 | ENUMBER),
        P::ParseDV => (0o10000, EXTENDED | QC0),
        P::ParseDXCH => (0o50000, QC1 | KPLUS1 | ENUMBER),
        P::ParseEDRUPT => (0o0, EXTENDED | PC7),
        P::ParseLXCH => (0o20000, QC1 | ENUMBER),
        P::ParseINCR => (0o20000, QC2),
        P::ParseMASK => (0o70000, 0),
        P::ParseMP => (0o70000, EXTENDED),
        P::ParseMSU => (0o20000, EXTENDED | QC0 | ENUMBER),
        P::ParseQXCH => (0o20000, EXTENDED | QC1 | ENUMBER),
        P::ParseRAND => (0o0, EXTENDED | PC2 | ENUMBER),
        P::ParseREAD => (0o0, EXTENDED | PC0 | ENUMBER),
        P::ParseROR => (0o0, EXTENDED | PC4 | ENUMBER),
        P::ParseRXOR => (0o0, EXTENDED | PC6 | ENUMBER),
        P::ParseSU => (0o60000, EXTENDED | QC0 | ENUMBER),
        P::ParseTC => (0o0, ENUMBER),
        P::ParseTCF => (0o10000, QCNOT0 | ENUMBER),
        P::ParseTS => (0o50000, QC2 | ENUMBER),
        P::ParseWAND => (0o0, EXTENDED | PC3 | ENUMBER),
        P::ParseWOR => (0o0, EXTENDED | PC5 | ENUMBER),
        P::ParseWRITE => (0o0, EXTENDED | PC1 | ENUMBER),
        P::ParseXCH => (0o50000, QC3 | ENUMBER),
        _ => return None,
    })
}

fn lookup_key(name: &str) -> String {
    name.chars().take(10).collect()
}

fn find_parser(name: &str) -> Option<&'static OpDef> {
    if name.is_empty() {
        return None;
    }
    let key = lookup_key(name);
    PARSERS.iter().find(|d| d.name == key)
}

#[derive(Clone, Copy)]
struct IMatch {
    code: u8,
    nops: u8,
    nnnn: i32,
    argtypes: [u8; 2],
}

fn find_interpreter(name: &str) -> Option<IMatch> {
    if name.is_empty() {
        return None;
    }
    let key = lookup_key(name);
    INTERPRETERS
        .iter()
        .find(|e| e.0 == key)
        .map(|e| IMatch { code: e.1, nops: e.2, nnnn: e.4, argtypes: e.5 })
}

// ---------------------------------------------------------------------------
// Records (ParseInput_t / ParseOutput_t, fields relevant to Block 2)
// ---------------------------------------------------------------------------
#[derive(Clone)]
struct EBank {
    pending: bool,
    current: Addr,
    last: Addr,
}
impl EBank {
    fn invalid() -> EBank {
        EBank { pending: false, current: Addr::invalid_addr(), last: Addr::invalid_addr() }
    }
}

#[derive(Clone)]
struct SBank {
    pending: bool,
    current: u32,
    last: u32,
}
impl SBank {
    fn invalid() -> SBank {
        SBank { pending: false, current: 0, last: 0 }
    }
}

struct Out {
    opname: Option<&'static str>,
    pc: Addr,
    words: [i64; 2],
    numwords: u8,
    label_value: Addr,
    warning: bool,
    warning_msg: String,
    fatal: bool,
    fatal_msg: String,
    label_value_valid: bool,
    extend: u8,
    index_valid: bool,
    ebank: EBank,
    sbank: SBank,
    equals: bool,
}
impl Out {
    fn default_out() -> Out {
        Out {
            opname: None,
            pc: Addr::invalid_addr(),
            words: [0, 0],
            numwords: 0,
            label_value: Addr::invalid_addr(),
            warning: false,
            warning_msg: String::new(),
            fatal: false,
            fatal_msg: String::new(),
            label_value_valid: false,
            extend: 0,
            index_valid: false,
            ebank: EBank::invalid(),
            sbank: SBank::invalid(),
            equals: false,
        }
    }
    fn fatal(&mut self, msg: &str) {
        self.fatal = true;
        self.fatal_msg = msg.to_string();
    }
    fn warn(&mut self, msg: &str) {
        if !self.warning {
            self.warning_msg = msg.to_string();
        }
        self.warning = true;
    }
}

struct In {
    pc: Addr,
    label: String,
    operator: String,
    operand: String,
    mod1: String,
    mod2: String,
    extra: String,
    alias: String,
    extend: u8,
    index_valid: bool,
    ebank: EBank,
    sbank: SBank,
}

// ---------------------------------------------------------------------------
// Flattened source lines
// ---------------------------------------------------------------------------
pub enum RawLine {
    /// Real code/blank/comment line (tab-expanded, 1024-char truncated),
    /// with provenance: (text, filename as opened, 1-based line in that file).
    Code(String, String, u32),
    /// Line swallowed by HtmlCheck (## runs, ### FILE/ANCHOR/STYLE, <HTML>).
    Skipped,
    /// Synthesized at each include-file EOF: Pass.c:1619 prints
    /// "(End of include-file %s, resuming %s)" on the write pass.
    Echo(String),
}

fn expand_tabs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut col = 0usize;
    for ch in s.chars() {
        if ch == '\t' {
            let stop = (col + 8) & !7usize;
            while col < stop {
                out.push(' ');
                col += 1;
            }
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

/// Flatten main file + `$` includes, reproducing Pass.c's per-line handling
/// order: +SIMULATION comment-out, header/## classification, HtmlCheck
/// swallowing, $ include, tab expansion, 1024-char truncation.
pub fn flatten(path: &Path, label: &str, depth: usize, out: &mut Vec<RawLine>) -> Result<(), String> {
    if depth >= 5 {
        return Err("Too many levels of include-files.".to_string());
    }
    let data = std::fs::read(path).map_err(|e| format!("Include-file \"{}\" does not exist: {}", path.display(), e))?;
    let text = String::from_utf8_lossy(&data).into_owned();
    let raw_lines: Vec<String> = text.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
    let mut in_header = true;
    let mut idx = 0usize;
    while idx < raw_lines.len() {
        let mut line = raw_lines[idx].clone();
        idx += 1;
        if line.len() > 1024 {
            // fgets truncation (bytes, incl. virtual newline)
            line.truncate(1024);
        }
        // --simulation inactive: lines containing "+SIMULATION" are commented.
        if !line.starts_with('#') && line.contains("+SIMULATION") {
            line.insert(0, '#');
        }
        // classification (affects inHeader only)
        let blank = line.trim().is_empty();
        let dcomment = !blank
            && line.starts_with("##")
            && !has_page_digits(&line);
        if blank {
            // header persists
        } else if dcomment {
            // header persists
        } else {
            in_header = false;
        }
        // HtmlCheck
        if line.starts_with("<HTML \"")
            || line.starts_with("### FILE=\"")
            || line.starts_with("### ANCHOR=")
            || line.starts_with("### STYLE=")
            || starts_html_tag(&line)
        {
            if starts_html_tag(&line) {
                // consume until </HTML>
                while idx < raw_lines.len() {
                    let l = raw_lines[idx].clone();
                    idx += 1;
                    if l.starts_with("</HTML>") {
                        break;
                    }
                }
            }
            out.push(RawLine::Skipped);
            continue;
        }
        if (line.starts_with("## ") || line.starts_with("##\t")) && !in_header {
            // swallow the whole ## run
            out.push(RawLine::Skipped);
            while idx < raw_lines.len() {
                let l = &raw_lines[idx];
                if !l.starts_with("## ") && !l.starts_with("##\t") {
                    break;
                }
                idx += 1;
                out.push(RawLine::Skipped);
            }
            continue;
        }
        // include directive
        if line.starts_with('$') {
            out.push(RawLine::Skipped);
            let fname = line[1..].split_whitespace().next().unwrap_or("").to_string();
            if fname.is_empty() {
                return Err("Include-directive has no filename.".to_string());
            }
            let p = path.parent().unwrap_or(Path::new(".")).join(&fname);
            flatten(&p, &fname, depth + 1, out)?;
            out.push(RawLine::Echo(format!(
                "(End of include-file {fname}, resuming {label})"
            )));
            // Pop: inHeader = 0 in C at EOF of included file.
            in_header = false;
            continue;
        }
        out.push(RawLine::Code(
            expand_tabs(&line),
            path.display().to_string(),
            idx as u32,
        ));
    }
    Ok(())
}

fn has_page_digits(line: &str) -> bool {
    // sscanf(s, "## Page%d", &k) == 1
    let rest = match line.strip_prefix("## Page") {
        Some(r) => r,
        None => return false,
    };
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    j > i
}

fn starts_html_tag(line: &str) -> bool {
    if line.starts_with("<HTML>") {
        return true;
    }
    // sscanf("<HTML%d%c", &Width, &c): <HTML12> form, 1..=99, '>'
    if let Some(rest) = line.strip_prefix("<HTML") {
        let b = rest.as_bytes();
        let mut i = 0;
        while i < b.len() && b[i].is_ascii_digit() && i < 3 {
            i += 1;
        }
        if i > 0 && i < b.len() && b[i] == b'>' {
            let w: i32 = rest[..i].parse().unwrap_or(0);
            return w > 0 && w <= 99;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------
pub struct AsmResult {
    /// Object image: 36 fixed banks x 02000 words, each a 15-bit core word.
    pub obj: Vec<u16>,
    /// Per-word even-parity bits as computed by the stock emit path.
    pub parities: Vec<bool>,
    /// Words used per fixed bank (final pass, pre-bugger).
    pub used: [i32; 36],
    /// Provenance of instruction words (bank, offset, mnemonic) for
    /// BASIC-parsed ops: cross-check target for ragc-core's disassembler.
    pub code_words: Vec<(usize, usize, &'static str)>,
    /// Trace of every emitted word: (bank, sreg-cell, operator token).
    pub wtrace: Vec<(usize, usize, String)>,
    pub fatals: u32,
    pub warnings: u32,
    pub unresolved: u32,
    pub fatal_msgs: Vec<String>,
    /// Write-pass diagnostics with file:line provenance (Pass.c's
    /// `printf("%s:%d: Fatal Error: %s")` / warning twin, in source order).
    pub diags: Vec<Diag>,
    /// yaYUL.c bugger-word-phase events, in BankRaw emission order.
    pub bugger_events: Vec<BuggerEvent>,
    /// Write-pass stdout stream in exact source order: diagnostics and
    /// Pass.c:1619 include-EOF echoes interleaved as the C code prints them.
    pub stdout_events: Vec<StdoutEvent>,
}

/// One stdout emission during the write pass.
#[derive(Debug, Clone)]
pub enum StdoutEvent {
    Diag(Diag),
    Line(String),
}

/// One write-pass fatal/warning, mirroring Pass.c's `CurrentFilename` /
/// `CurrentLineInFile` context.
#[derive(Debug, Clone)]
pub struct Diag {
    pub file: String,
    pub line: u32,
    pub fatal: bool,
    pub msg: String,
}

/// Events from yaYUL.c's bugger-word insertion loop (stdout order).
#[derive(Debug, Clone)]
pub enum BuggerEvent {
    /// `Bugger word %05o at %02o,%04o.`
    Written { bugger: u16, bank: usize, addr: usize },
    /// REPORT_BANK_FULL: bank slot occupied (adds one fatal).
    BankFull { bank: usize, addr: usize },
}

/// Emission switches affecting object output (subset of yaYUL.c flags).
#[derive(Debug, Clone, Copy, Default)]
pub struct EmitOpts {
    /// --no-checksums: skip all bank-id tags and bugger words.
    pub no_checksums: bool,
    /// --pos-checksums: always use the +B bugger word.
    pub pos_checksums: bool,
    /// --blk2: skip the two pre-bugger tag words.
    pub blk2: bool,
    /// --hardware: yaYUL.c:526 skips the bank 0..3 flip-flop (changes the
    /// order in which the bugger-word phase visits/prints banks).
    pub hardware: bool,
}

impl AsmResult {
    /// Byte image of `yaYUL --binary` output: banks in raw order 0..43 with
    /// banks 0-3 written in order 2,3,0,1; each word emitted big-endian as
    /// (word << 1) (Parity flag off, as in the pinned invocations).
    pub fn bin_image(&self) -> Vec<u8> {
        self.bin_image_opts(false, false)
    }
    /// yaYUL.c object-output loop with --parity / --hardware variants:
    /// --hardware keeps raw bank order (no 0,1<->2,3 flip) and moves the
    /// parity bit to bit 15; --parity (without --hardware) puts it in bit 1.
    pub fn bin_image_opts(&self, parity: bool, hardware: bool) -> Vec<u8> {
        let mut v = Vec::with_capacity(36 * 1024 * 2);
        for raw in 0..36usize {
            let bank = if raw < 4 && !hardware { raw ^ 2 } else { raw };
            for off in 0..1024usize {
                let idx = bank * 1024 + off;
                let mut w = (self.obj[idx] as u32) << 1;
                let p = self.parities[idx] as u32;
                if hardware {
                    w = (w & 0o100000) | (p << 14) | ((w & 0o77776) >> 1);
                } else if parity {
                    w |= p;
                }
                v.push((w >> 8) as u8);
                v.push(w as u8);
            }
        }
        v
    }
    pub fn word(&self, bank: usize, offset: usize) -> u16 {
        self.obj[bank * 1024 + offset]
    }
}

pub fn assemble(main_agc: &Path) -> Result<AsmResult, String> {
    assemble_with(main_agc, 10, &EmitOpts::default(), &mut |_| {})
}

/// `assemble` with yaYUL.c's outer-loop knobs: `--max-passes=n`, the
/// checksum switches, and a sink for the `Pass #N` progress lines.
pub fn assemble_with(
    main_agc: &Path,
    max_passes: usize,
    emit: &EmitOpts,
    log: &mut dyn FnMut(&str),
) -> Result<AsmResult, String> {
    let mut lines = Vec::new();
    flatten(main_agc, &main_agc.display().to_string(), 0, &mut lines)?;
    let syms0 = collect_symbols(&lines);
    let mut asm = Assembler::new(syms0);
    asm.run(&lines, max_passes, log);
    Ok(asm.finish(emit))
}

/// SymbolPass.c: labels are Fields[0] at column 0 (with SymbolPass's exact
/// false-label rule), except for MEMORY/CHECK= operator lines.
pub fn collect_symbols(lines: &[RawLine]) -> HashMap<String, Addr> {
    let mut map = HashMap::new();
    for l in lines {
        let text = match l {
            RawLine::Code(t, ..) => t,
            RawLine::Skipped | RawLine::Echo(_) => continue,
        };
        let cut = text.find('#').unwrap_or(text.len());
        let code = &text[..cut];
        let toks = tokenize(code);
        if toks.is_empty() {
            continue;
        }
        let (col0, tok0) = toks[0];
        let (label, opidx) = if col0 == 0 {
            (Some(tok0.to_string()), 1)
        } else if tok0.starts_with('+') || tok0.starts_with('-') {
            (None, 1)
        } else {
            (None, 0)
        };
        if let Some(lab) = label {
            let op = toks.get(opidx).map(|t| t.1).unwrap_or("");
            if op != "MEMORY" && op != "CHECK=" && lab.chars().count() <= 10 {
                map.entry(lab).or_insert(Addr::invalid_addr());
            }
        }
    }
    map
}

/// sscanf "%s" equivalent: (column, token) pairs.
fn tokenize(line: &str) -> Vec<(usize, &str)> {
    let mut v = Vec::new();
    let b = line.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'\0' {
            break;
        }
        if (b[i] as char).is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && !((b[i] as char).is_whitespace() || b[i] == b'\0') {
            i += 1;
        }
        v.push((start, &line[start..i]));
    }
    v
}

fn is_false_label(s: &str) -> bool {
    // IsFalseLabel.c
    let b = s.as_bytes();
    if b.is_empty() || (b[0] != b'-' && b[0] != b'+') {
        return false;
    }
    let mut i = 1usize;
    if i >= b.len() || !b[i].is_ascii_digit() {
        return false;
    }
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == b.len() {
        return true;
    }
    if b[i] == b'D' && i + 1 == b.len() {
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// The assembler
// ---------------------------------------------------------------------------
struct Assembler {
    syms: HashMap<String, Addr>,
    obj: Vec<u16>,
    parities: Vec<bool>,
    used: [i32; 36],
    prior_used: [i32; 36],
    fatals: u32,
    warnings: u32,
    fatal_msgs: Vec<String>,
    diags: Vec<Diag>,
    bugger_events: Vec<BuggerEvent>,
    stdout_events: Vec<StdoutEvent>,
    // per-line/per-pass interpretive state (Pass.c globals)
    nio: i32,
    raw_nio: i32,
    nnnn: [i32; 4],
    swinc: [u8; 4],
    opcode_offset: i64,
    argtype: i32,
    stadr_invert: i32, // global: persists across passes, like C
    pinch_hitting: bool,
    num_reassigned: u32,
    fields: [String; 6], // static Fields[] with C's staleness
    /// Provenance of emitted instruction words: (bank, offset, mnemonic)
    /// for BASIC-parsed ops only (ragc-core disasm cross-check, sw-126).
    code_words: Vec<(usize, usize, &'static str)>,
    /// Trace of every emitted word: (bank, sreg-cell, operator token).
    pub wtrace: Vec<(usize, usize, String)>,
}

impl Assembler {
    fn new(syms: HashMap<String, Addr>) -> Assembler {
        let mut a = Assembler {
            syms,
            obj: vec![0u16; 36 * 1024],
            parities: vec![false; 36 * 1024],
            used: [0; 36],
            prior_used: [0; 36],
            fatals: 0,
            warnings: 0,
            fatal_msgs: Vec::new(),
            diags: Vec::new(),
            bugger_events: Vec::new(),
            stdout_events: Vec::new(),
            nio: 0,
            raw_nio: 0,
            nnnn: [0; 4],
            swinc: [0; 4],
            opcode_offset: 0,
            argtype: 0,
            stadr_invert: 0,
            pinch_hitting: false,
            num_reassigned: 0,
            fields: Default::default(),
            code_words: Vec::new(),
            wtrace: Vec::new(),
        };
        // yaYUL.c main (Block 2 branch)
        for (n, r) in [("$3", 3u32), ("$4", 4), ("$5", 5), ("$6", 6), ("$7", 7), ("$16", 0o16), ("$17", 0o17), ("$25", 0o25)] {
            a.syms.insert(n.to_string(), Addr::reg(r));
        }
        a.syms.insert("$5777".to_string(), Addr::fixedadd(0o5777));
        a
    }

    fn unresolved(&self) -> u32 {
        self.syms.values().filter(|v| v.invalid).count() as u32
    }

    fn edit_symbol(&mut self, name: &str, value: &Addr) {
        // EditSymbolNew: GetSymbol first; missing symbol -> "lost", no create.
        if name.chars().count() > 10 {
            return;
        }
        match self.syms.get_mut(name) {
            Some(slot) => {
                if slot != value {
                    self.num_reassigned += 1;
                }
                *slot = *value;
            }
            None => {}
        }
    }

    fn get_symbol(&self, name: &str) -> Option<Addr> {
        if name.chars().count() > 10 {
            return None;
        }
        self.syms.get(name).copied()
    }

    // ---- yaYUL.c main pass loop --------------------------------------------
    fn run(&mut self, lines: &[RawLine], max_passes: usize, log: &mut dyn FnMut(&str)) {
        let mut last_unresolved = self.unresolved();
        for passno in 1..=max_passes {
            log(&format!("Pass #{}\n", passno));
            self.start_pass();
            self.one_pass(lines, false);
            let k = self.unresolved();
            if (k == 0 || k >= last_unresolved) && self.num_reassigned == 0 {
                log(&format!("Pass #{}\n", passno + 1));
                self.start_pass();
                self.one_pass(lines, true);
                break;
            }
            last_unresolved = k;
            if passno == max_passes {
                // C: loop exhausted without a write pass; do one anyway.
                self.start_pass();
                self.one_pass(lines, true);
            }
        }
    }

    /// Pass() prologue: SaveUsedCounts, numSymbolsReassigned=0,
    /// StartBankCounts, clear ObjectCode/Parities, reset Fatals/Warnings.
    fn start_pass(&mut self) {
        self.prior_used = self.used;
        self.used = [0; 36];
        self.obj.iter_mut().for_each(|w| *w = 0);
        self.parities.iter_mut().for_each(|p| *p = false);
        self.num_reassigned = 0;
        self.fatals = 0;
        self.warnings = 0;
        self.fatal_msgs.clear();
        self.diags.clear();
    }

    /// yaYUL.c bugger words + object image finalization.
    fn finish(&mut self, emit: &EmitOpts) -> AsmResult {
        for raw in 0..36usize {
            // C: Bank = BankRaw; if (Bank < 4 && !Hardware && !Block1) Bank ^= 2;
            // (Block1 never reaches this phase through our CLI stub.)
            let bank = if raw < 4 && !emit.hardware { raw ^ 2 } else { raw };
            if emit.no_checksums {
                continue;
            }
            let offset = match bank {
                2 => 0o4000,
                3 => 0o6000,
                _ => 0o2000,
            };
            let mut value = self.used[bank];
            if value > 0 {
                let mut skip = false;
                if !emit.blk2 && value < 0o1776 {
                    let idx = bank * 1024 + value as usize;
                    if self.obj[idx] != 0 || self.parities[idx] {
                        skip = true; // REPORT_BANK_FULL
                        self.bugger_events.push(BuggerEvent::BankFull {
                            bank,
                            addr: 0o2000 + value as usize,
                        });
                        self.fatals += 1;
                    } else {
                        let d = ((value + offset) as u16) & 0o77777;
                        self.obj[idx] = d;
                        self.parities[idx] = calculate_parity(d as i64);
                        value += 1;
                    }
                }
                if !skip && !emit.blk2 && value < 0o1777 {
                    let idx = bank * 1024 + value as usize;
                    if self.obj[idx] != 0 || self.parities[idx] {
                        skip = true;
                        self.bugger_events.push(BuggerEvent::BankFull {
                            bank,
                            addr: 0o2000 + value as usize,
                        });
                        self.fatals += 1;
                    } else {
                        let d = ((value + offset) as u16) & 0o77777;
                        self.obj[idx] = d;
                        self.parities[idx] = calculate_parity(d as i64);
                        value += 1;
                    }
                }
                if !skip && value < 0o2000 {
                    let idx0 = bank * 1024;
                    if self.obj[idx0 + value as usize] != 0 || self.parities[idx0 + value as usize] {
                        skip = true;
                        self.bugger_events.push(BuggerEvent::BankFull {
                            bank,
                            addr: 0o2000 + value as usize,
                        });
                        self.fatals += 1;
                    } else {
                        let mut bugger: u16 = 0;
                        for off in 0..value as usize {
                            let w = self.obj[idx0 + off];
                            bugger = agc_add(bugger, w);
                        }
                        let guess = if (bugger & 0o40000) == 0 || emit.pos_checksums {
                            agc_add(bank as u16, !bugger & 0o77777)
                        } else {
                            agc_add(!bank as u16 & 0o77777, !bugger & 0o77777)
                        };
                        self.obj[idx0 + value as usize] = guess;
                        let addr = 0o2000 + value as usize;
                        self.parities[idx0 + value as usize] = calculate_parity(guess as i64);
                        self.bugger_events.push(BuggerEvent::Written {
                            bugger: guess,
                            bank,
                            addr,
                        });
                    }
                }
                let _ = skip;
            }
        }
        AsmResult {
            obj: self.obj.clone(),
            parities: self.parities.clone(),
            used: self.used,
            code_words: std::mem::take(&mut self.code_words),
            wtrace: std::mem::take(&mut self.wtrace),
            fatals: self.fatals,
            warnings: self.warnings,
            unresolved: self.unresolved(),
            fatal_msgs: std::mem::take(&mut self.fatal_msgs),
            diags: std::mem::take(&mut self.diags),
            bugger_events: std::mem::take(&mut self.bugger_events),
            stdout_events: std::mem::take(&mut self.stdout_events),
        }
    }

    /// Pass.c Pass(), Block-2 AGC target, lines pre-flattened.
    fn one_pass(&mut self, lines: &[RawLine], write_output: bool) {
        self.nio = 0;
        self.raw_nio = 0;
        self.fields = Default::default();
        let mut out_pc = Addr::invalid_addr(); // DefaultAddress
        let mut out_ebank = EBank::invalid();
        let mut out_sbank = SBank::invalid();
        let mut out_extend: u8 = 0;
        let mut out_index_valid = false;

        for raw in lines {
            let (text, src_file, src_line) = match raw {
                RawLine::Code(t, f, l) => (t.as_str(), f.as_str(), *l),
                RawLine::Skipped => continue,
                RawLine::Echo(t) => {
                    if write_output {
                        self.stdout_events.push(StdoutEvent::Line(t.clone()));
                    }
                    continue;
                }
            };
            self.opcode_offset = 0;
            self.argtype = 0;
            self.pinch_hitting = false;

            let mut out = Out {
                warning_msg: String::new(),
                ..Out::default_out()
            };
            out.ebank = out_ebank.clone();
            out.sbank = out_sbank.clone();

            let mut inp = In {
                pc: out_pc,
                label: String::new(),
                operator: String::new(),
                operand: String::new(),
                mod1: String::new(),
                mod2: String::new(),
                extra: String::new(),
                alias: String::new(),
                extend: out_extend,
                index_valid: out_index_valid,
                ebank: out_ebank.clone(),
                sbank: out_sbank.clone(),
            };

            self.parse_fields(text, &mut inp);
            self.execute_line(&inp, &mut out, write_output, src_file, src_line);

            out_pc = out.pc;
            out_ebank = out.ebank;
            out_sbank = out.sbank;
            out_extend = out.extend;
            out_index_valid = out.index_valid;
        }
    }

    /// Pass.c field-selection stage (lines ~1839-2043).
    fn parse_fields(&mut self, text: &str, inp: &mut In) {
        let cut = text.find('#').unwrap_or(text.len());
        let code = &text[..cut];
        let toks = tokenize(code);
        let num_fields = toks.len().min(6);
        for (i, t) in toks.iter().take(6).enumerate() {
            self.fields[i] = t.1.to_string();
        }
        if num_fields < 1 {
            return;
        }
        let which_column = toks[0].0;
        let mut i = 0usize;
        if which_column == 0 {
            inp.label = std::mem::take(&mut self.fields[i]);
            i += 1;
        } else if is_false_label(&self.fields[0]) && which_column < 8 {
            if num_fields == 1 {
                // C: `goto NotOffset` with i == 0 => Operand = Fields[0].
                inp.operand = std::mem::take(&mut self.fields[0]);
                return;
            }
            i += 1; // FalseLabel = Fields[i++]
        } else if which_column < 8 {
            i += 1;
        }

        // noOperator: Fields[i] must appear at column 16 (0-based) of the line.
        let mut no_operator = true;
        if code.len() >= 16 {
            if let Some(f) = self.fields.get(i) {
                if !f.is_empty() && code.as_bytes().get(16..16 + f.len()) == Some(f.as_bytes()) {
                    no_operator = false;
                }
            }
        }

        let fmatch_pre = if no_operator { None } else { find_interpreter(&self.fields.get(i).cloned().unwrap_or_default()) };
        let match_pre = find_parser(&self.fields.get(i).cloned().unwrap_or_default());

        if (self.nio != 0) && fmatch_pre.is_none() && match_pre.is_none() {
            inp.operator = String::new();
        } else if match_pre.is_some() && self.nio != 0 && i + 1 >= num_fields {
            // "TC"/"VN" used as a data label with no operand
            inp.operator = String::new();
        } else if let Some(m) = match_pre {
            if m.pinch && self.nio != 0 {
                self.nio -= 1;
                self.pinch_hitting = true;
                if i < num_fields {
                    inp.operator = std::mem::take(&mut self.fields[i]);
                    i += 1;
                }
            } else {
                self.nio = 0;
                if i < num_fields {
                    inp.operator = std::mem::take(&mut self.fields[i]);
                    i += 1;
                }
            }
        } else {
            self.nio = 0;
            if i < num_fields {
                inp.operator = std::mem::take(&mut self.fields[i]);
                i += 1;
            }
        }
        // NotOffset:
        if i < num_fields {
            inp.operand = std::mem::take(&mut self.fields[i]);
            i += 1;
        }
        if i < num_fields {
            inp.mod1 = std::mem::take(&mut self.fields[i]);
            i += 1;
        }
        if i < num_fields {
            inp.mod2 = std::mem::take(&mut self.fields[i]);
            i += 1;
        }
        if i < num_fields {
            inp.extra = self.fields[i].clone();
        }

        // `TC` with empty operand => `TC -0`
        if inp.operand.is_empty() && inp.operator == "TC" {
            inp.operand = "-0".to_string();
        }
    }

    /// Pass.c dispatch + WriteDoIt (lines ~2142-2660), Block 2.
    fn execute_line(
        &mut self,
        inp0: &In,
        out: &mut Out,
        write_output: bool,
        src_file: &str,
        src_line: u32,
    ) {
        let mut inp = clone_in(inp0);
        if inp.operator.is_empty() && self.nio == 0 {
            out.pc = inp.pc;
            out.extend = inp.extend;
            out.ebank = inp.ebank.clone();
            out.sbank = inp.sbank.clone();
            out.index_valid = inp.index_valid;
        } else {
            if inp.operator == "NOOP" && self.nio == 0 {
                if !inp.operand.is_empty() {
                    out.warn("Extra fields in line.");
                }
                if inp.pc.erasable {
                    inp.operator = "CA".to_string();
                    inp.operand = "A".to_string();
                } else {
                    inp.operator = "TCF".to_string();
                    inp.operand = "+1".to_string();
                }
                inp.alias = "NOOP".to_string();
            }

            // AliasRetry:
            let mut done = false;
            let mut guard = 0;
            while !done {
                guard += 1;
                if guard > 100 {
                    break;
                }
                // recompute iMatch from current operator
                let imatch = find_interpreter(&inp.operator.clone());
                if let Some(im) = imatch {
                    self.exec_interp_op(&mut inp, out, im);
                    done = true;
                } else if self.nio != 0 && !self.pinch_hitting {
                    self.exec_interp_operand_line(&mut inp, out);
                    done = true;
                } else {
                    let m = find_parser(&inp.operator.clone()).cloned();
                    match m {
                        None => {
                            if get_oct_or_dec(&inp.operator.clone()).is_some() {
                                self.exec_numeric_operator(&mut inp, out);
                            } else {
                                out.pc = inp.pc;
                                out.ebank = inp.ebank.clone();
                                out.sbank = inp.sbank.clone();
                                out.fatal(&format!("Unrecognized opcode/pseudo-op \"{}\".", inp.operator));
                                out.pc = inc_pc(&inp.pc, 1);
                            }
                            done = true;
                        }
                        Some(def) => {
                            if def.parser == P::None && def.alias_op.is_empty() {
                                out.pc = inp.pc; // silently discard
                                done = true;
                            } else if def.parser == P::None {
                                if !inp.operand.is_empty() {
                                    out.warn("Extra fields are present.");
                                }
                                inp.alias = inp.operator.clone();
                                inp.operator = def.alias_op.to_string();
                                inp.operand = def.alias_operand.to_string();
                                inp.mod1 = String::new();
                                inp.mod2 = String::new();
                                // goto AliasRetry
                            } else {
                                self.run_parser(&def, &mut inp, out);
                                // Pass.c 2477-2480: OpcodeOffset, then bit-15 fixup
                                let w0 = out.words[0];
                                out.words[0] = add_agc64(w0, self.opcode_offset);
                                if (out.words[0] & 0o40000) != 0 && (w0 & 0o40000) == 0 {
                                    out.words[0] -= 1;
                                }
                                out.words[0] = (out.words[0] + def.adder) ^ def.xmask;
                                out.words[1] = (out.words[1] + def.adder2) ^ def.xmask2;

                                if inp.ebank.pending
                                    && (def.parser == P::ParseBBCON || def.parser == P::ParseBBCONstar || def.parser == P::Parse2CADR)
                                {
                                    out.ebank.current = inp.ebank.last.clone();
                                }
                                if inp.sbank.pending
                                    && (def.parser == P::ParseBBCON || def.parser == P::ParseBBCONstar || def.parser == P::Parse2CADR)
                                {
                                    out.sbank.current = inp.sbank.last;
                                }
                                if def.parser != P::ParseEBANKEquals {
                                    out.ebank.pending = false;
                                }
                                if def.parser != P::ParseSBANKEquals {
                                    out.sbank.pending = false;
                                }
                                done = true;
                            }
                        }
                    }
                }
            }
        }

        // ---- WriteDoIt ----
        if self.stadr_invert != 0 && out.numwords > 0 {
            if self.stadr_invert == 1 {
                out.words[0] = 0o77777 & !out.words[0];
            }
            self.stadr_invert -= 1;
        }
        self.update_bank_counts(&out.pc);
        if out.pc.fb >= 0o30 && out.pc.fb <= 0o37 && out.numwords > 0 {
            out.sbank.current = if out.pc.superbank { 4 } else { 3 };
        }

        // label definition
        if !inp.label.is_empty()
            && !out.equals
            && inp.operator != "MEMORY"
            && inp.operator != "CHECK="
        {
            let v = inp.pc;
            self.edit_symbol(&inp.label.clone(), &v);
        }

        if write_output {
            if out.fatal {
                self.fatals += 1;
                self.diags.push(Diag {
                    file: src_file.to_string(),
                    line: src_line,
                    fatal: true,
                    msg: out.fatal_msg.clone(),
                });
                self.stdout_events.push(StdoutEvent::Diag(self.diags.last().unwrap().clone()));
                if self.fatal_msgs.len() < 50 {
                    self.fatal_msgs.push(out.fatal_msg.clone());
                }
            } else if out.warning {
                self.warnings += 1;
                self.diags.push(Diag {
                    file: src_file.to_string(),
                    line: src_line,
                    fatal: false,
                    msg: out.warning_msg.clone(),
                });
                self.stdout_events.push(StdoutEvent::Diag(self.diags.last().unwrap().clone()));
            }
            if out.numwords > 0
                && out.words[0] != ILLEGAL
                && !inp.pc.invalid
                && inp.pc.address
                && inp.pc.fixed
            {
                let bank = if inp.pc.banked {
                    let mut b = inp.pc.fb;
                    if b >= 0o20 && inp.pc.superbank {
                        b += 0o10;
                    }
                    b as usize
                } else {
                    (inp.pc.sreg / 0o2000) as usize
                };
                for j in 0..out.numwords as usize {
                    let sreg = (inp.pc.sreg as usize + j) & 0o1777;
                    let data = (out.words[j] as u16) & 0o77777;
                    self.obj[bank * 1024 + sreg] = data;
                    self.parities[bank * 1024 + sreg] = calculate_parity(data as i64);
                }
                for j in 0..out.numwords as usize {
                    if self.wtrace.len() < 200_000 {
                        self.wtrace.push((
                            bank,
                            (inp.pc.sreg as usize + j) & 0o1777,
                            if !inp.operator.is_empty() {
                                inp.operator.clone()
                            } else if !inp.operand.is_empty() {
                                format!("<opnd>{}", inp.operand)
                            } else {
                                inp.label.clone()
                            },
                        ));
                    }
                }
                if let Some(name) = out.opname {
                    if self.code_words.len() < 60000 {
                        self.code_words
                            .push((bank, inp.pc.sreg as usize & 0o1777, name));
                    }
                }
            }
        }
    }

    // ---- interpretive opcode line (Pass.c 2200-2289) ----
    fn exec_interp_op(&mut self, inp: &mut In, out: &mut Out, im: IMatch) {
        if inp.operator == "STADR" || inp.operand == "STADR" {
            self.stadr_invert = 2;
        }
        self.nio = 0;
        let im2 = if !inp.operand.is_empty() {
            match find_interpreter(&inp.operand.clone()) {
                Some(m) => Some(m),
                None => {
                    out.fatal(&format!("Unrecognized interpretive opcode \"{}\".", inp.operand));
                    None
                }
            }
        } else {
            None
        };
        self.nio = 0;
        out.numwords = 1;
        if im.nops != 0 {
            self.swinc[self.nio as usize] = im.argtypes[0];
            self.nnnn[self.nio as usize] = im.nnnn;
            self.nio += 1;
            if im.nops > 1 {
                self.swinc[self.nio as usize] = im.argtypes[1];
                self.nnnn[self.nio as usize] = 0;
                self.nio += 1;
            }
        }
        if let Some(m2) = im2 {
            if m2.nops != 0 {
                self.swinc[self.nio as usize] = m2.argtypes[0];
                self.nnnn[self.nio as usize] = m2.nnnn;
                self.nio += 1;
                if m2.nops > 1 {
                    self.swinc[self.nio as usize] = m2.argtypes[1];
                    self.nnnn[self.nio as usize] = 0;
                    self.nio += 1;
                }
            }
        }
        self.raw_nio = self.nio;
        let mut w = 0o177 & (im.code as i64 + 1);
        if let Some(m2) = im2 {
            w |= 0o37600 & ((m2.code as i64 + 1) << 7);
        }
        out.words[0] = 0o77777 & !w;
        out.pc = inc_pc(&inp.pc, 1);
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
    }

    // ---- interpretive operand line (Pass.c 2290-2338) ----
    fn exec_interp_operand_line(&mut self, inp: &mut In, out: &mut Out) {
        if inp.operator.is_empty() && inp.operand.is_empty() {
            out.words[0] = 0;
            out.pc = inp.pc;
            out.ebank = inp.ebank.clone();
            out.sbank = inp.sbank.clone();
            return;
        } else if inp.operator.is_empty() && !inp.operand.is_empty() {
            out.numwords = 1;
            self.parse_interpretive_operand(inp, out);
            self.nio -= 1;
            out.pc = inc_pc(&inp.pc, out.numwords as i64);
            out.ebank = inp.ebank.clone();
            out.sbank = inp.sbank.clone();
            return;
        } else {
            out.fatal("Missing interpretive operands.");
            out.numwords = 1;
            out.words[0] = 0;
            self.nio = 0;
            out.pc = inc_pc(&inp.pc, 1);
            out.ebank = inp.ebank.clone();
            out.sbank = inp.sbank.clone();
        }
    }

    // ---- numeric-operator special case (Pass.c 2344-2397) ----
    fn exec_numeric_operator(&mut self, inp: &mut In, out: &mut Out) {
        let num_operator = get_oct_or_dec(&inp.operator.clone()).unwrap() as i32;
        let mut value: i32 = 0;
        let mut flags: i64 = 0;
        if let Some(v) = get_oct_or_dec(&inp.operand.clone()) {
            value = v as i32;
        } else {
            let mut k = Addr::invalid_addr();
            let args = inp.mod1.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &inp.operand.clone(), &args, &mut k).is_some() {
                out.fatal(&format!("Symbol \"{}\" undefined or offset bad", inp.operand));
            }
            value = k.sreg as i32;
        }
        let ext = inp.extend != 0;
        if (!ext && num_operator == 2 && (value & 0o6000) == 0) // DAS
            || (!ext && num_operator == 5 && (value & 0o6000) == 0o2000) // DXCH
            || (ext && num_operator == 4) // DCA
            || (ext && num_operator == 5)
        {
            // DCS
            flags |= KPLUS1;
        }
        self.parse_general(inp, out, (num_operator as i64) << 12, flags);
        // Pass.c 2390-2394: add OpcodeOffset, clear both oneshots.
        let w0 = out.words[0];
        out.words[0] = add_agc64(w0, self.opcode_offset);
        out.ebank.pending = false;
        out.sbank.pending = false;
    }

    // ---- FetchSymbolPlusOffset (ParseEQUALS.c) ----
    // Returns Some(()) on failure (C return 1).
    fn fetch_symbol_plus_offset(&mut self, pc: &Addr, operand: &str, mod1: &str, value: &mut Addr) -> Option<()> {
        if operand.is_empty() {
            *value = *pc;
            return None;
        }
        if let Some(off) = get_oct_or_dec(operand) {
            *value = inc_pc(pc, off);
            return None;
        }
        value.invalid = true;
        let sym = match self.get_symbol(operand) {
            Some(s) => s,
            None => return Some(()),
        };
        *value = sym;
        if let Some(off) = get_oct_or_dec(mod1) {
            // Block 2: fold symbol value + offset through PseudoToStruct
            match pseudo_to_struct(sym.value as i64 + off) {
                Ok(d) => *value = d,
                Err(d) => *value = d,
            }
        }
        None
    }

    // ---- ParseGeneral.c ----
    fn parse_general(&mut self, inp: &mut In, out: &mut Out, mut opcode: i64, flags: i64) {
        let mut args = String::new();
        args.push_str(&inp.mod1.clone());
        args.push_str(&inp.mod2.clone());

        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;

        if flags & PC1 != 0 {
            opcode |= 0o1000;
        } else if flags & PC2 != 0 {
            opcode |= 0o2000;
        } else if flags & PC3 != 0 {
            opcode |= 0o3000;
        } else if flags & PC4 != 0 {
            opcode |= 0o4000;
        } else if flags & PC5 != 0 {
            opcode |= 0o5000;
        } else if flags & PC6 != 0 {
            opcode |= 0o6000;
        } else if flags & PC7 != 0 {
            opcode |= 0o7000;
        } else if flags & QC1 != 0 {
            opcode |= 0o2000;
        } else if flags & QC2 != 0 {
            opcode |= 0o4000;
        } else if flags & QC3 != 0 {
            opcode |= 0o6000;
        }
        out.words[0] = opcode;
        if flags & QCNOT0 != 0 {
            out.words[0] |= 0o6000;
        }

        if inp.extend != 0 && (flags & EXTENDED) == 0 && !inp.index_valid {
            if inp.extend != 2 {
                out.fatal("Illegally preceded by EXTEND.");
            }
            out.extend = 0;
        } else if inp.extend == 0 && (flags & EXTENDED) != 0 {
            out.fatal("Required EXTEND is missing.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.index_valid = false;
        }

        let numeric = get_oct_or_dec(&inp.operand.clone());
        let mut k = Addr::default();
        let mut resolved = true;

        if numeric.is_some()
            && (flags & ENUMBER) != 0
            && !inp.operand.starts_with('+')
            && !inp.operand.starts_with('-')
        {
            k = pseudo_to_struct(numeric.unwrap()).unwrap_or_else(|a| a);
            if let Some(off) = get_oct_or_dec(&args.clone()) {
                self.opcode_offset = off;
            }
        } else if let Some(v) = numeric {
            if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                k = inc_pc(&inp.pc, v);
            } else {
                k = pseudo_to_struct(v).unwrap_or_else(|a| a);
            }
            if !args.is_empty() {
                if let Some(v2) = get_oct_or_dec(&args.clone()) {
                    self.opcode_offset = v2;
                }
            }
        } else {
            // symbol
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &args.clone(), &mut kk).is_none() {
                k = kk;
            } else {
                let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
                out.fatal(&msg);
                resolved = false;
            }
        }

        if resolved {
            if k.invalid {
                out.fatal("Destination address not resolved.");
            } else if k.overflow {
                out.fatal("Destination address out of range.");
            } else if !k.address {
                if k.constant {
                    // AddressFound with constant
                    k = pseudo_to_struct(k.value as i64).unwrap_or_else(|a| a);
                    self.finish_general(inp, out, opcode, flags, &mut k);
                } else {
                    out.fatal("Destination not an address.");
                }
            } else {
                if k.constant {
                    k = pseudo_to_struct(k.value as i64).unwrap_or_else(|a| a);
                }
                self.finish_general(inp, out, opcode, flags, &mut k);
            }
        }

        // TC 6 extend special (C runs this even on fatal paths with garbage K;
        // our zero-initialized K yields Extend=0, matching benign behavior).
        out.extend = 0;
        if opcode == 0
            && (flags & EXTENDED) == 0
            && !k.invalid
            && (k.constant || (k.erasable && k.unbanked))
            && k.sreg == 0o6
        {
            if inp.alias.is_empty() {
                out.extend = 2;
            } else {
                out.extend = 1;
            }
        }
        out.index_valid = false;
    }

    fn finish_general(&mut self, inp: &In, out: &mut Out, opcode: i64, flags: i64, k: &mut Addr) {
        if flags & KPLUS1 != 0 {
            *k = inc_pc(k, 1);
        }
        let mut i = k.sreg as i64;
        if !inp.index_valid {
            if (flags & FIXED) != 0 && !k.fixed {
                i &= !0o7000;
                out.fatal("The address is not in fixed memory.");
            } else if (flags & ERASABLE) != 0 && !k.erasable {
                i &= !0o7600;
                out.fatal("The address is not in erasable memory.");
            }
            if flags & (PC0 | PC1 | PC2 | PC3 | PC4 | PC5 | PC6 | PC7) != 0 {
                if (i & 0o7000) != 0 && (i & 0o7000) != (opcode & 0o7000) {
                    i &= !0o7000;
                    out.fatal("Operand out of range.");
                }
            } else if flags & (QC0 | QC1 | QC2 | QC3) != 0 {
                if (i & 0o6000) != 0 && (i & 0o6000) != (opcode & 0o6000) {
                    i &= !0o6000;
                    out.fatal("Operand out of range.");
                }
            } else if flags & QCNOT0 != 0 {
                if (k.sreg & 0o6000) == 0 {
                    i |= 0o6000;
                    out.fatal("Operand out of range.");
                }
            }
        }
        out.words[0] = opcode | i;
    }

    // ---- ParseInterpretiveOperand.c (Block 2) ----
    fn parse_interpretive_operand(&mut self, inp: &mut In, out: &mut Out) {
        self.argtype = parse_comma(&mut inp.mod1, &mut inp.operand);
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        out.words[0] = 0;

        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }

        let mut k = Addr::default();
        let mut ok = true;
        if let Some(v) = get_oct_or_dec(&inp.operand.clone()) {
            if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                k = inc_pc(&inp.pc, v);
            } else {
                k = Addr { constant: true, value: v as i32, ..Default::default() };
            }
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, "", &mut kk).is_some() {
                ok = false;
            }
            k = kk;
        }
        let msg = format!("Operand \"{}\" not resolved.", inp.operand.clone());
        if !ok || k.invalid {
            out.fatal(&msg);
            return;
        }

        let mut opcode_offset = 0i64;
        if !inp.mod1.is_empty() {
            let mut args = inp.mod1.clone();
            args.push_str(&inp.mod2.clone());
            match get_oct_or_dec(&args) {
                Some(v) => opcode_offset = v,
                None => {
                    let m = format!("Modifier \"{}\" not resolved.", inp.mod1.clone());
                    out.fatal(&m);
                    return;
                }
            }
        }
        self.opcode_offset = opcode_offset;
        let mut oo = opcode_offset;

        // RetryMem:
        let idx = (self.raw_nio - self.nio) as usize;
        let nnn = self.nnnn.get(idx).copied().unwrap_or(0);
        if k.constant {
            if (nnn & 3) == 1 {
                out.words[0] = (((k.value as i64 / 15) & 0o77) << 8) | (k.value as i64 % 15);
                out.words[0] |= 0o360 & (nnn as i64);
            } else if (nnn & 3) == 2 {
                out.words[0] = k.value as i64 | (nnn as i64 & !3);
            } else {
                let mut i = k.value as i64 + oo;
                if i < 0 {
                    i -= 1;
                }
                i &= 0o77777;
                oo = 0;
                self.opcode_offset = 0; // C line 201: offset folded into K
                if 0o40000 & i != 0 {
                    out.words[0] = i;
                } else {
                    match pseudo_to_struct(i) {
                        Ok(kk) if kk.address && !kk.invalid => {
                            k = kk;
                            // RetryMem with non-constant K:
                            self.retry_mem_nonconst(out, &k, idx, oo);
                            self.finish_interp_operand_block2(out, idx);
                            return;
                        }
                        _ => {
                            out.fatal("Incorrect operand type.");
                            return;
                        }
                    }
                }
            }
        } else {
            self.retry_mem_nonconst(out, &k, idx, oo);
        }
        self.finish_interp_operand_block2(out, idx);
    }

    fn retry_mem_nonconst(&self, out: &mut Out, k: &Addr, _idx: usize, _oo: i64) {
        if k.address && k.erasable {
            if !k.banked {
                out.words[0] = k.sreg as i64;
            } else {
                out.words[0] = 0o400 * k.eb as i64 + (k.sreg as i64 - 0o1400);
            }
        } else if k.address && k.fixed {
            if !k.banked {
                out.words[0] = k.sreg as i64;
            } else {
                out.words[0] = 0o2000 * k.fb as i64 + (k.sreg as i64 - 0o2000);
            }
        } else {
            out.fatal("Incorrect operand type.");
        }
    }

    fn finish_interp_operand_block2(&self, out: &mut Out, idx: usize) {
        out.words[0] = out.words[0] + self.opcode_offset;
        if self.swinc.get(idx).copied().unwrap_or(0) != 0 {
            out.words[0] += 1;
            out.words[0] &= 0o37777;
            if self.argtype == 2 {
                out.words[0] = 0o77777 & !out.words[0];
            }
        }
    }

    // ---- ParseST.c (STCALL/STODL/STORE/STOVL) ----
    fn parse_st(&mut self, inp: &mut In, out: &mut Out, mut opcode: i64, flags: i64) {
        opcode += 0o4000 * self.argtype as i64; // blk2? 02000: 04000
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;

        if flags & PC1 != 0 {
            opcode |= 0o1000;
        } else if flags & PC2 != 0 {
            opcode |= 0o2000;
        } else if flags & PC3 != 0 {
            opcode |= 0o3000;
        } else if flags & PC4 != 0 {
            opcode |= 0o4000;
        } else if flags & PC5 != 0 {
            opcode |= 0o5000;
        } else if flags & PC6 != 0 {
            opcode |= 0o6000;
        } else if flags & PC7 != 0 {
            opcode |= 0o7000;
        } else if flags & QC1 != 0 {
            opcode |= 0o2000;
        } else if flags & QC2 != 0 {
            opcode |= 0o4000;
        } else if flags & QC3 != 0 {
            opcode |= 0o6000;
        }
        out.words[0] = opcode;
        if flags & QCNOT0 != 0 {
            out.words[0] |= 0o6000;
        }
        if inp.extend != 0 && (flags & EXTENDED) == 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        } else if inp.extend == 0 && (flags & EXTENDED) != 0 {
            out.fatal("Required EXTEND is missing.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.index_valid = false;
        }

        let numeric = get_oct_or_dec(&inp.operand.clone());
        let mut k = Addr::default();
        let mut resolved = true;
        if numeric.is_some()
            && (flags & ENUMBER) != 0
            && !inp.operand.starts_with('+')
            && !inp.operand.starts_with('-')
        {
            k = pseudo_to_struct(numeric.unwrap()).unwrap_or_else(|a| a);
            if let Some(off) = get_oct_or_dec(&inp.mod1.clone()) {
                self.opcode_offset = off;
            }
            self.st_doit(inp, out, opcode, flags, &mut k);
        } else if numeric.is_some() && inp.mod1.is_empty() {
            k = inc_pc(&inp.pc, numeric.unwrap());
            self.st_doit(inp, out, opcode, flags, &mut k);
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            let m1 = inp.mod1.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut kk).is_none() {
                if kk.constant {
                    kk = pseudo_to_struct(kk.value as i64).unwrap_or_else(|a| a);
                }
                k = kk;
                self.st_doit(inp, out, opcode, flags, &mut k);
            } else {
                resolved = false;
            }
        }
        if !resolved {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
        }
        out.extend = 0;
        out.index_valid = false;
    }

    fn st_doit(&mut self, _inp: &In, out: &mut Out, opcode: i64, flags: i64, k: &mut Addr) {
        let mut fatal_pre = false;
        let _ = &mut fatal_pre;
        if k.invalid {
            out.fatal("Destination address not resolved.");
            return;
        } else if k.overflow {
            out.fatal("Destination address out of range.");
            return;
        } else if !k.address {
            out.fatal("Destination not an address.");
            return;
        }
        if k.constant {
            *k = pseudo_to_struct(k.value as i64).unwrap_or_else(|a| a);
        }
        if flags & KPLUS1 != 0 {
            *k = inc_pc(k, 1);
        }
        let mut i = k.sreg as i64;
        if !k.erasable {
            i = 0;
            out.fatal("The Address is not in erasable memory.");
        } else if !k.banked {
            i = k.sreg as i64;
        } else {
            i = 0o400 * k.eb as i64 + (k.sreg as i64 - 0o1400);
        }
        out.words[0] = opcode | i;
    }

    // ---- ParseOCT / Parse2OCT ----
    fn parse_oct(&mut self, inp: &In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.words[0] = ILLEGAL;
        out.numwords = 1;
        if let Some(mag) = oct_only(&inp.operand) {
            let mut value = mag & 0xFFFF_FFFF; // %o into int (magnitude)
            if value & !0o77777 != 0 {
                value &= 0o77777;
                out.warn("Value out of range.");
            }
            if inp.operand.starts_with('-') {
                value = !value;
            }
            out.words[0] = value;
        } else {
            out.fatal("Not an octal number.");
        }
    }

    fn parse_2oct(&mut self, inp: &In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 2);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.words[0] = ILLEGAL;
        out.numwords = 2;
        if let Some(v1) = oct_only(&inp.operand) {
            let value1 = v1 as i64;
            let value = match oct_only(&inp.mod1) {
                Some(v2) => ((value1 & 0o77777) << 15) | (v2 & 0o77777),
                None => value1 & 0o7777777777,
            };
            let mut value = value as u32 as i64; // C int truncation
            if value & !0o7777777777 != 0 {
                value &= 0o7777777777;
                out.warn("Value out of range.");
            }
            if inp.operand.starts_with('-') {
                value = !value;
            }
            out.words[0] = 0o77777 & (value >> 15);
            out.words[1] = 0o77777 & value;
        } else {
            out.fatal("Not an octal number.");
        }
    }

    // ---- Parse2DEC.c: ParseDEC / Parse2DEC ----
    fn parse_dec(&mut self, inp: &In, out: &mut Out, dbl: bool) {
        let nbits = if dbl { 28 } else { 14 };
        let default_scale = if dbl { "B-28" } else { "B-14" };
        out.pc = inc_pc(&inp.pc, if dbl { 2 } else { 1 });
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.words[0] = ILLEGAL;
        out.words[1] = ILLEGAL;
        out.numwords = if dbl { 2 } else { 1 };
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
        }
        if inp.index_valid {
            out.index_valid = false;
        }
        if inp.operand.is_empty() {
            out.fatal("Operand is missing.");
            return;
        }
        let operand = inp.operand.clone();
        let b0 = operand.as_bytes()[0];
        // Effective scale strings after all C pointer aliasing resolves, plus
        // whether each scale aliases the (mutated) Mod1 field.
        let tmpval: f64;
        let mut smod1: String;
        let mut smod2: String;
        let mut m1_aliases_mod1 = false;
        let mut m2_aliases_mod1 = false;
        let mut op_after: String;
        if b0 == b'E' || b0 == b'B' {
            tmpval = 1.0;
            smod1 = operand.clone();
            smod2 = inp.mod1.clone();
            m2_aliases_mod1 = true;
            op_after = operand.clone();
        } else if dbl {
            // Parse2DEC: split E/B scales out of the operand itself.
            let ei = operand.find('E');
            let bi = operand.find('B');
            match (ei, bi) {
                (Some(e), Some(bi_)) => {
                    let (m1s, m2s, cut) = if e < bi_ {
                        (operand[e..bi_].to_string(), operand[bi_..].to_string(), e)
                    } else {
                        (operand[bi_..e].to_string(), operand[e..].to_string(), bi_)
                    };
                    // NOTE: C's assignment order is intricate; for strings
                    // containing both E and B it ends up mod1 = second scale
                    // marker, mod2 = first. Verified unused in pinned ropes.
                    smod1 = m2s;
                    smod2 = m1s;
                    op_after = operand[..cut].to_string();
                    tmpval = strtod(&op_after);
                }
                (Some(e), None) => {
                    smod1 = operand[e..].to_string();
                    smod2 = String::new();
                    op_after = operand[..e].to_string();
                    tmpval = strtod(&op_after);
                }
                (None, Some(bi_)) => {
                    smod1 = operand[bi_..].to_string();
                    smod2 = String::new();
                    op_after = operand[..bi_].to_string();
                    tmpval = strtod(&op_after);
                }
                (None, None) => {
                    tmpval = strtod(&operand);
                    op_after = operand.clone();
                    if !inp.extra.is_empty() {
                        if inp.mod1 == "E" || inp.mod1 == "B" {
                            smod1 = format!("{}{}", inp.mod1, inp.mod2);
                            smod2 = inp.extra.clone();
                        } else {
                            smod1 = inp.mod1.clone();
                            m1_aliases_mod1 = true;
                            smod2 = format!("{}{}", inp.mod2, inp.extra);
                        }
                    } else if inp.mod1 == "E" || inp.mod1 == "B" {
                        smod1 = format!("{}{}", inp.mod1, inp.mod2);
                        smod2 = String::new();
                    } else {
                        smod1 = inp.mod1.clone();
                        m1_aliases_mod1 = true;
                        smod2 = inp.mod2.clone();
                    }
                }
            }
        } else {
            // ParseDEC (single word)
            tmpval = strtod(&operand);
            op_after = operand.clone();
            smod1 = inp.mod1.clone();
            m1_aliases_mod1 = true;
            smod2 = inp.mod2.clone();
        }
        // `if (strstr(Operand,".")==NULL && *Mod1==0 && *Mod2==0) Mod1="B-xx"`
        // with C's pointer aliasing.
        if !op_after.contains('.') && inp.mod1.is_empty() && inp.mod2.is_empty() {
            if m1_aliases_mod1 {
                smod1 = default_scale.to_string();
            }
            if m2_aliases_mod1 {
                smod2 = default_scale.to_string();
            }
        }
        let x0 = tmpval * scale_factor(&smod1) * scale_factor(&smod2);
        let sign = operand.starts_with('-');
        let mut x = if sign { -x0 } else { x0 };
        let value: i64;
        if fuzzed_is_int(x) {
            value = x as i64;
        } else {
            if x >= 1.0 {
                return; // C return 1: Words stay ILLEGAL
            }
            let mut vv: i64 = 0;
            for _ in 0..nbits {
                vv <<= 1;
                if x >= 0.5 {
                    vv += 1;
                    x -= 0.5;
                }
                x *= 2.0;
            }
            if x >= 0.5 && vv < (1 << nbits) - 1 {
                vv += 1;
            }
            value = vv;
        }
        if dbl {
            let mut lo = value & 0x3fff;
            let mut hi = (value >> 14) & 0x3fff;
            if sign {
                hi = !hi;
                lo = !lo;
                lo &= 0x7fff;
                hi &= 0x7fff;
            }
            out.words[0] = hi;
            out.words[1] = lo;
        } else {
            let mut v = value;
            if sign {
                v = 0x7fff & !v;
            }
            out.words[0] = v;
        }
    }

    fn parse_vn(&mut self, inp: &In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.words[0] = ILLEGAL;
        out.numwords = 1;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        if inp.operand.is_empty() {
            out.fatal("Operand is missing.");
            return;
        }
        // sscanf("%u%c") == 1: whole token must parse as unsigned decimal.
        let v: u32 = match parse_u32_strict(&inp.operand) {
            Some(v) => v,
            None => {
                out.fatal("Operand is not a decimal number.");
                return;
            }
        };
        out.words[0] = ((v % 100) | ((v / 100) << 7)) as i64;
    }

    // ---- ParseECADR / ParseGENADR / ParseCADR ----
    fn parse_ecadr(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        out.words[0] = 0;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let mut resolved = true;
        let numeric = get_oct_or_dec(&inp.operand.clone());
        if numeric.is_some() && inp.mod1.is_empty() {
            addr = inc_pc(&inp.pc, numeric.unwrap());
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            let m1 = inp.mod1.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut kk).is_none() {
                addr = kk;
            } else {
                resolved = false;
            }
        }
        if !resolved {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        // DoIt
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if addr.constant && !addr.address {
            if addr.value < 0o1400 {
                addr.constant = false;
                addr.address = true;
                addr.erasable = true;
                addr.banked = false;
                addr.set_sreg(addr.value as i64);
            } else if addr.value < 0o4000 {
                addr.constant = false;
                addr.address = true;
                addr.erasable = true;
                addr.banked = true;
                addr.set_eb(addr.value as i64 / 0o400);
                addr.set_sreg((addr.value as i64 % 0o400) + 0o1400);
            }
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        if !addr.erasable {
            out.fatal("Destination not in erasable memory.");
            return;
        }
        if !(0..=0o3777).contains(&(addr.value as i64)) {
            out.fatal("Destination address out of range.");
            return;
        }
        out.words[0] = addr.value as i64;
    }

    fn parse_genadr(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let mut resolved = true;
        let numeric = get_oct_or_dec(&inp.operand.clone());
        if numeric.is_some() && inp.mod1.is_empty() {
            addr = inc_pc(&inp.pc, numeric.unwrap());
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            let m1 = inp.mod1.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut kk).is_none() {
                addr = kk;
            } else {
                resolved = false;
            }
        }
        if !resolved {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            out.words[0] = 0;
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if addr.constant {
            addr = pseudo_to_struct(addr.value as i64).unwrap_or_else(|a| a);
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        out.words[0] = addr.sreg as i64;
        let op = inp.operator.clone();
        if op == "ADRES" || op == "DNPTR" || op == "-DNPTR" {
            if inp.pc.erasable && addr.erasable && inp.pc.banked && addr.banked && inp.pc.eb != addr.eb {
                out.fatal("Destination must be in current erasable bank.");
            } else if inp.pc.fixed && addr.fixed && inp.pc.banked && addr.banked && (inp.pc.fb != addr.fb || inp.pc.superbank != addr.superbank) {
                out.fatal("Destination must be in current fixed bank.");
            }
        } else if op == "REMADR" {
            if inp.pc.erasable && addr.erasable && inp.pc.eb == addr.eb {
                out.fatal("Destination must not be in current erasable bank.");
            } else if inp.pc.fixed && addr.fixed && inp.pc.fb == addr.fb && inp.pc.superbank == addr.superbank {
                out.fatal("Destination must not be in current fixed bank.");
            }
        }
    }

    fn parse_cadr(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        out.words[0] = 0;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let mut resolved = true;
        let numeric = get_oct_or_dec(&inp.operand.clone());
        if numeric.is_some() && inp.mod1.is_empty() {
            addr = pseudo_to_struct(numeric.unwrap()).unwrap_or_else(|a| a);
        } else {
            let mut args = String::new();
            if !inp.mod1.is_empty() {
                args.push_str(&inp.mod1.clone());
            }
            args.push_str(&inp.mod2.clone());
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &args, &mut kk).is_none() {
                addr = kk;
            } else {
                resolved = false;
            }
        }
        if !resolved {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        // Block 2
        if !addr.fixed || !addr.banked {
            out.fatal("Destination not in an F-bank.");
            return;
        }
        if addr.superbank && addr.fb >= 0o30 {
            addr.value -= 0o10 * 0o2000;
        }
        if !(0o10000..=0o107777).contains(&(addr.value as i64)) {
            out.fatal("Destination address out of range.");
            return;
        }
        out.words[0] = addr.value as i64 - 0o10000;
    }

    fn parse_2cadr(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 2);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 2;
        out.words[0] = 0;
        out.words[1] = 0;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let op = inp.operand.clone();
        let m1 = inp.mod1.clone();
        let failed = self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut addr).is_some();
        if failed {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        out.words[0] = addr.sreg as i64;
        let ebs = inp.ebank.current.clone();
        if (ebs.sreg as i64) >= 0 && (ebs.sreg as i64) < 0o1400 {
            out.words[1] = (ebs.sreg / 0o400) as i64;
        } else {
            out.words[1] = ebs.eb as i64;
        }
        if addr.sreg < 0o2000 {
            // nothing
        } else if addr.sreg <= 0o7777 {
            if addr.sreg < 0o4000 {
                out.words[1] |= (addr.fb as i64) << 10;
            } else {
                out.words[1] |= ((addr.sreg / 0o2000) as i64) << 10;
            }
        } else {
            out.fatal("Internal error implementing 2CADR.");
            return;
        }
        if addr.fb >= 0o30 && addr.fb <= 0o37 {
            let asbank: i64 = if addr.superbank { 4 } else { 3 };
            out.words[1] |= asbank << 4;
        } else {
            out.words[1] |= (inp.sbank.current as i64) << 4;
        }
    }

    fn parse_2fcadr(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 2);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 2;
        out.words[0] = 0;
        out.words[1] = 0;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let op = inp.operand.clone();
        let m1 = inp.mod1.clone();
        if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut addr).is_some() {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        if !addr.fixed {
            out.fatal("Destination not in fixed memory.");
            return;
        }
        if addr.sreg >= 0o2000 && addr.sreg <= 0o3777 {
            out.words[0] = ((addr.fb as i64) << 10) | (addr.sreg as i64 - 0o2000);
            out.words[1] = addr.sreg as i64;
        } else if addr.sreg >= 0o4000 && addr.sreg <= 0o7777 {
            out.words[0] = addr.sreg as i64;
            out.words[1] = addr.sreg as i64;
        } else {
            out.fatal("Internal error implementing 2FCADR.");
        }
    }

    // ---- ParseERASE ----
    fn parse_erase(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            Some(value) => {
                if value < 0 {
                    out.warn("Address increment is negative.");
                } else if inp.mod1 == "-" {
                    self.parse_equals(inp, out);
                } else {
                    if !inp.mod1.is_empty() && !out.fatal {
                        out.warn("Extra fields are present.");
                    }
                    out.pc = inc_pc(&inp.pc, 1 + value);
                    if !out.pc.invalid {
                        if !out.pc.erasable {
                            out.fatal("Not in erasable memory.");
                        } else if out.pc.overflow {
                            out.warn("May overflow memory bank.");
                        }
                    }
                }
            }
            None => {
                if !inp.operand.is_empty() {
                    out.fatal("Illegal number.");
                }
            }
        }
    }

    // ---- ParseEQUALS.c (also '='; ERASE's `-` form calls this) ----
    fn parse_equals(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inp.pc;
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.label_value = Addr::invalid_addr();
        out.numwords = 0;
        out.equals = true;
        if inp.label.is_empty() {
            out.label_value_valid = false;
            return;
        }
        if inp.operand.is_empty() && inp.mod1.is_empty() {
            let pc = inp.pc;
            self.edit_symbol(&inp.label.clone(), &pc);
            out.label_value = pc;
            return;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            None => {
                // symbol (with optional Mod1 / Mod1+Mod2 offset)
                let mut label_value = Addr::invalid_addr();
                let mut mod_str = inp.mod1.clone();
                if inp.mod1 == "+" || inp.mod1 == "-" {
                    if inp.mod2.is_empty() {
                        out.fatal("Syntax error, invalid offset specified");
                        return;
                    }
                    mod_str.push_str(&inp.mod2.clone());
                }
                let op = inp.operand.clone();
                if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &mod_str, &mut label_value).is_some() {
                    let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
                    out.fatal(&msg);
                    return;
                }
                if self.opcode_offset != 0 {
                    if label_value.constant {
                        label_value.value += self.opcode_offset as i32;
                    } else {
                        label_value = inc_pc(&label_value, self.opcode_offset);
                    }
                }
                let lv = label_value;
                self.edit_symbol(&inp.label.clone(), &lv);
                out.label_value_valid = true;
                out.label_value = lv;
            }
            Some(value) => {
                let mut label_value = Addr::invalid_addr();
                if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                    label_value = inc_pc(&inp.pc, value);
                } else {
                    let mut v = value;
                    if !(-16383..=32767).contains(&v) {
                        out.warn("Value out of range---truncating");
                        if v < -16383 {
                            v = -16383;
                        } else {
                            v = 32767;
                        }
                    }
                    label_value = Addr { constant: true, value: v as i32, ..Default::default() };
                    match pseudo_to_struct(v) {
                        Ok(mut pc) => {
                            label_value = pc.clone();
                            if inp.operator == "ERASE" || (v >= 0o2000 && inp.operator == "EQUALS") {
                                label_value.constant = false;
                            } else {
                                label_value.constant = true;
                            }
                            let _ = &mut pc;
                        }
                        Err(pc) => {
                            label_value = pc; // invalid
                        }
                    }
                }
                let lv = label_value;
                self.edit_symbol(&inp.label.clone(), &lv);
                out.label_value = lv;
            }
        }
    }

    // ---- ParseEqMinus.c (=MINUS) ----
    fn parse_eq_minus(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inp.pc;
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.label_value = Addr::invalid_addr();
        out.numwords = 0;
        out.equals = true;
        if inp.label.is_empty() {
            out.label_value_valid = false;
            return;
        }
        if inp.operand.is_empty() {
            out.fatal("Missing operand.");
            return;
        }
        let mut label_value = Addr::invalid_addr();
        let op = inp.operand.clone();
        let m1 = inp.mod1.clone();
        if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut label_value).is_some() {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
        } else {
            label_value.invalid = false;
            label_value.constant = true;
            label_value.address = false;
            label_value.erasable = false;
            label_value.fixed = false;
            label_value.value = label_value.sreg as i32 - inp.pc.sreg as i32;
        }
        let lv = label_value;
        self.edit_symbol(&inp.label.clone(), &lv);
        out.label_value = lv;
    }

    // ---- ParseSETLOC.c ----
    fn parse_setloc(&mut self, inp: &mut In, out: &mut Out) {
        out.pc = inp.pc;
        out.sbank = inp.sbank.clone();
        out.extend = inp.extend;
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            Some(v) => {
                if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                    let p = out.pc;
                    out.pc = inc_pc(&p, v);
                } else {
                    match pseudo_to_struct(v) {
                        Ok(pc) => out.pc = pc,
                        Err(pc) => {
                            out.fatal("Addresses must be between 0 and 0117777.");
                            out.pc = pc;
                        }
                    }
                }
            }
            None => {
                let op = inp.operand.clone();
                match self.get_symbol(&op) {
                    Some(s) => out.pc = s,
                    None => {
                        let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
                        out.fatal(&msg);
                        out.pc.invalid = true;
                    }
                }
            }
        }
        if let Some(v) = get_oct_or_dec(&inp.mod1.clone()) {
            let p = out.pc;
            out.pc = inc_pc(&p, v);
        }
        if !out.pc.invalid && out.pc.erasable {
            out.ebank.current = out.pc;
            out.ebank.last = out.pc;
            out.ebank.pending = false;
        }
        // C: InRecord->ProgramCounter = OutRecord->ProgramCounter (aliasing
        // effect: label of this line takes the new pc). Reproduce by copying
        // back into the caller's In (handled via inp mutation here):
        inp.pc = out.pc;
    }

    // ---- ParseEBANKEquals.c ----
    fn parse_ebank_equals(&mut self, inp: &mut In, out: &mut Out) {
        out.extend = inp.extend;
        out.index_valid = inp.index_valid;
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 0;
        out.pc = inp.pc;
        if !inp.mod1.is_empty() {
            out.warn("Extra fields.");
        }
        let mut addr = Addr::invalid_addr();
        let mut ok = true;
        if let Some(v) = get_oct_or_dec(&inp.operand.clone()) {
            if !(0o10..=0o3777).contains(&v) {
                out.fatal("EBank address value out of range.");
                return;
            }
            match pseudo_to_struct(v) {
                Ok(a) => addr = a,
                Err(a) => addr = a,
            }
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, "", &mut kk).is_none() {
                addr = inc_pc(&kk, self.opcode_offset);
            } else {
                ok = false;
            }
        }
        if !ok {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.erasable {
            out.fatal("Destination not erasable.");
            return;
        }
        if !((0..=0o1777).contains(&(addr.sreg as i64))) {
            out.fatal("Destination address out of range.");
            return;
        }
        out.ebank.last = out.ebank.current.clone();
        out.ebank.current = addr.clone();
        out.ebank.pending = true;
        out.label_value = addr;
        out.label_value_valid = true;
    }

    // ---- ParseSBANKEquals.c ----
    fn parse_sbank_equals(&mut self, inp: &mut In, out: &mut Out) {
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 0;
        out.pc = inp.pc;
        if inp.operand.is_empty() {
            return;
        }
        if !inp.mod1.is_empty() {
            out.warn("Extra fields.");
        }
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let mut ok = true;
        if let Some(v) = get_oct_or_dec(&inp.operand.clone()) {
            match pseudo_to_struct(v) {
                Ok(a) => addr = a,
                Err(a) => addr = a,
            }
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, "", &mut kk).is_none() {
                addr = inc_pc(&kk, self.opcode_offset);
            } else {
                ok = false;
            }
        }
        if !ok {
            out.fatal("Symbol undefined or offset bad");
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.fixed {
            out.fatal("Destination not in fixed memory.");
            return;
        }
        if !((0o2000..=0o3777).contains(&(addr.sreg as i64))) {
            out.fatal("Destination address out of range.");
            return;
        }
        if addr.fb >= 0o30 && addr.fb <= 0o37 {
            out.sbank.last = out.sbank.current;
            out.sbank.current = if addr.superbank { 4 } else { 3 };
        } else {
            out.fatal("Destination address not in superbank.");
            out.sbank.current = 0;
            return;
        }
        out.sbank.pending = true;
        out.label_value = addr;
        out.label_value_valid = true;
    }

    // ---- ParseBANK.c ----
    fn parse_bank(&mut self, inp: &mut In, out: &mut Out) {
        out.extend = inp.extend;
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        if inp.operand.is_empty() {
            out.pc = inp.pc;
            if out.pc.invalid {
                return;
            }
            if !out.pc.address || !out.pc.fixed {
                out.fatal("Works only for fixed-memory.");
                return;
            }
            if out.pc.banked {
                let i = out.pc.fb + 0o10 * out.pc.superbank as u32;
                let u = self.used[i as usize] as u32;
                out.pc.set_sreg(0o2000 + u as i64);
                out.pc.value = (0o10000 + i as i32 * 0o2000 + u as i32) as i32;
            } else if (0o4000..=0o5777).contains(&(out.pc.value as i64)) {
                let u = self.used[2] as i32;
                out.pc.set_sreg(0o4000 + u as i64);
                out.pc.value = out.pc.sreg as i32;
            } else if (0o6000..=0o7777).contains(&(out.pc.value as i64)) {
                let u = self.used[3] as i32;
                out.pc.set_sreg(0o6000 + u as i64);
                out.pc.value = out.pc.sreg as i32;
            }
            inp.pc = out.pc;
            return;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            Some(v) if (0..=0o43).contains(&v) => {
                let mut pc = Addr::default();
                pc.address = true;
                pc.set_sreg(0o2000);
                pc.fixed = true;
                pc.banked = true;
                if v >= 0o40 {
                    pc.superbank = true;
                    pc.fb = (v - 0o10) as u32;
                } else {
                    pc.superbank = false;
                    pc.fb = v as u32;
                }
                if v == 2 || v == 3 {
                    pc.value = (v * 0o2000) as i32;
                } else {
                    pc.value = (0o10000 + v * 0o2000) as i32;
                }
                let u = self.used[v as usize];
                pc.set_sreg(pc.sreg as i64 + u as i64);
                pc.value += u;
                out.pc = pc;
            }
            Some(_) => {
                out.fatal("BANK operand range is 00 to 43.");
                out.pc = Addr::invalid_addr();
            }
            None => {
                out.fatal("BANK pseudo-op has an invalid operand.");
                out.pc = Addr::invalid_addr();
            }
        }
        inp.pc = out.pc;
    }

    fn parse_block(&mut self, inp: &mut In, out: &mut Out) {
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            Some(v @ (0 | 2 | 3)) => {
                let used = self.used[v as usize] + v as i32 * 0o2000;
                let mut pc = Addr::default();
                pc.address = true;
                pc.set_sreg(used as i64);
                if v == 0 {
                    pc.erasable = true;
                } else {
                    pc.fixed = true;
                }
                pc.unbanked = true;
                pc.value = used;
                out.pc = pc;
                if v == 0 {
                    out.ebank.current = out.pc;
                }
            }
            Some(_) => {
                out.fatal("BLOCK operand must be 0, 2, or 3.");
                out.pc = Addr::invalid_addr();
            }
            None => {
                out.fatal("BLOCK pseudo-op has no operand.");
                out.pc = Addr::invalid_addr();
            }
        }
        inp.pc = out.pc;
    }

    fn parse_secsiz(&mut self, inp: &In, out: &mut Out) {
        let section_size: i64 = match oct_only_strict(&inp.operand) {
            Some(v) if v != 0 => v,
            _ => {
                out.warn("Irregular SECSIZ.");
                out.pc = inp.pc;
                out.extend = inp.extend;
                out.ebank = inp.ebank.clone();
                out.sbank = inp.sbank.clone();
                out.index_valid = inp.index_valid;
                return;
            }
        };
        out.pc = inp.pc;
        out.extend = inp.extend;
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.index_valid = inp.index_valid;
        let pc = &inp.pc;
        let (count, bank) = if pc.invalid || !pc.address || !pc.fixed || pc.overflow {
            out.warn("Irregular SECSIZ.");
            return;
        } else if pc.banked {
            (pc.sreg as i64 - 0o2000, (pc.fb + 0o10 * pc.superbank as u32) as usize)
        } else if pc.unbanked {
            if (0o4000..0o6000).contains(&(pc.sreg as i64)) {
                (pc.sreg as i64 - 0o4000, 2)
            } else if (0o6000..0o10000).contains(&(pc.sreg as i64)) {
                (pc.sreg as i64 - 0o6000, 3)
            } else {
                out.warn("Irregular SECSIZ.");
                return;
            }
        } else {
            out.warn("Irregular SECSIZ.");
            return;
        };
        let new_size = count + section_size;
        if new_size > 0o2000 {
            self.used_set(bank, 0o2000);
            out.warn("Irregular SECSIZ.");
            return;
        }
        if new_size > self.used[bank] as i64 {
            self.used_set(bank, new_size as i32);
        }
    }

    fn used_set(&mut self, bank: usize, v: i32) {
        self.used[bank] = v;
    }

    // ---- ParseBBCON.c ----
    fn parse_bbcon(&mut self, inp: &mut In, out: &mut Out, star: bool) {
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        out.words[0] = 0;
        if inp.extend != 0 && !inp.index_valid {
            out.fatal("Illegally preceded by EXTEND.");
            out.extend = 0;
        }
        if inp.index_valid {
            out.fatal("Illegally preceded by INDEX.");
            out.index_valid = false;
        }
        let mut addr = Addr::invalid_addr();
        let mut resolved = true;
        let numeric = get_oct_or_dec(&inp.operand.clone());
        if (numeric.is_some() && inp.mod1.is_empty()) || star {
            addr = inc_pc(&inp.pc, numeric.unwrap_or(0));
        } else {
            let mut kk = Addr::invalid_addr();
            let op = inp.operand.clone();
            let m1 = inp.mod1.clone();
            if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut kk).is_none() {
                addr = kk;
            } else {
                resolved = false;
            }
        }
        if star {
            // BBCON*: last-used bank of prior pass
            let mut bank = 0usize;
            let mut highest = 0i32;
            for b in (0..36usize).rev() {
                highest = self.prior_used[b];
                if highest > 0 {
                    bank = b;
                    break;
                }
            }
            addr = Addr::default();
            addr.address = true;
            addr.banked = true;
            addr.constant = false;
            addr.eb = 0;
            addr.erasable = false;
            addr.fb = if bank >= 0o40 { (bank - 0o10) as u32 } else { bank as u32 };
            addr.fixed = true;
            addr.invalid = false;
            addr.overflow = false;
            addr.set_sreg(0o4000 + highest as i64);
            addr.superbank = bank >= 0o40;
            addr.value = (0o10000 + (addr.sreg as i32 - 0o2000) + 0o2000 * addr.fb as i32) as i32;
            if addr.superbank && addr.fb >= 0o30 {
                addr.value += 0o10 * 0o2000;
            }
        }
        if !resolved {
            let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
            out.fatal(&msg);
            return;
        }
        if addr.invalid {
            out.fatal("Destination address not resolved.");
            return;
        }
        if !addr.address {
            out.fatal("Destination is not a memory address.");
            return;
        }
        if !addr.fixed {
            out.fatal("Destination is not in fixed memory.");
            return;
        }
        if !((0o2000..=0o7777).contains(&(addr.sreg as i64))) {
            out.fatal("Destination address out of range.");
            return;
        }
        let mut value: i64 = if !addr.banked { (addr.sreg / 0o2000) as i64 } else { addr.fb as i64 };
        let mut ebank = inp.ebank.current.clone();
        if (ebank.sreg as i64) >= 0 && (ebank.sreg as i64) < 0o1400 {
            ebank.eb = (ebank.sreg / 0o400) as u32;
        }
        value = (value << 10) | ebank.eb as i64;
        if addr.fb >= 0o30 && addr.fb <= 0o37 {
            let asbank: i64 = if addr.superbank { 4 } else { 3 };
            value |= asbank << 4;
        } else {
            value |= (inp.sbank.current as i64) << 4;
        }
        out.words[0] = value;
    }

    // ---- ParseCHECKequals.c ----
    fn parse_check_equals(&mut self, inp: &mut In, out: &mut Out) {
        let mut label_value = Addr::invalid_addr();
        let mut check_value = Addr::invalid_addr();
        let mut lh_value = 0i32;
        let mut rh_value = 0i64;
        let mut lh_valid = false;
        let mut rh_valid = false;
        out.pc = inp.pc;
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 0;
        if inp.label.is_empty() {
            out.fatal("Label must be supplied for CHECK= directive.");
            return;
        } else {
            let lab = inp.label.clone();
            match self.get_symbol(&lab) {
                None => {
                    let msg = format!("Symbol \"{}\" not defined, skipping...", inp.label.clone());
                    out.warn(&msg);
                    return;
                }
                Some(s) => {
                    label_value = s;
                    lh_value = label_value.value;
                    lh_valid = true;
                }
            }
        }
        if inp.operand.is_empty() && inp.mod1.is_empty() {
            out.fatal("Operand must be supplied for CHECK= directive.");
            return;
        }
        match get_oct_or_dec(&inp.operand.clone()) {
            None => {
                let mut cv = Addr::invalid_addr();
                let op = inp.operand.clone();
                let m1 = inp.mod1.clone();
                if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut cv).is_some() {
                    let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
                    out.warn(&msg);
                    return;
                }
                check_value = cv;
                if self.opcode_offset != 0 {
                    if check_value.constant {
                        check_value.value += self.opcode_offset as i32;
                    } else {
                        check_value = inc_pc(&check_value, self.opcode_offset);
                    }
                    rh_value = check_value.value as i64;
                    rh_valid = true;
                }
            }
            Some(rv) => {
                let mut rv = rv;
                if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                    check_value = inc_pc(&inp.pc, rv);
                } else {
                    if !(-16383..=32767).contains(&rv) {
                        out.warn("Value out of range, truncating");
                        if rv < -16383 {
                            rv = -16383;
                        } else {
                            rv = 32767;
                        }
                    }
                    check_value = Addr { constant: true, value: rv as i32, ..Default::default() };
                }
                rh_value = check_value.value as i64;
                rh_valid = true;
            }
        }
        if lh_valid && rh_valid && lh_value as i64 != rh_value {
            out.fatal("Address check failed");
        }
    }

    // ---- ParseINDEX.c ----
    fn parse_index(&mut self, inp: &mut In, out: &mut Out) {
        out.opname = Some("INDEX");
        out.extend = inp.extend;
        out.pc = inc_pc(&inp.pc, 1);
        if !out.pc.invalid && out.pc.overflow {
            out.warn("Next code may overflow storage.");
        }
        out.ebank = inp.ebank.clone();
        out.sbank = inp.sbank.clone();
        out.numwords = 1;
        out.index_valid = true;
        let opcode = 0o50000i64; // OPCODE for Block 2
        let mut offset = Addr::default();
        match get_oct_or_dec(&inp.operand.clone()) {
            Some(v) => {
                if inp.operand.starts_with('+') || inp.operand.starts_with('-') {
                    offset = inc_pc(&inp.pc, v);
                } else {
                    offset = pseudo_to_struct(v).unwrap_or_else(|a| a);
                }
                if !inp.mod1.is_empty() {
                    if let Some(v2) = get_oct_or_dec(&inp.mod1.clone()) {
                        self.opcode_offset = v2;
                    }
                }
                // DoIt
                if !offset.address && !offset.constant {
                    out.fatal("Index is not an address.");
                    offset.sreg = 0;
                }
                if (inp.extend != 0 && (offset.sreg as i64) > 0o7777)
                    || (inp.extend == 0 && (offset.sreg as i64) > 0o1777)
                {
                    out.fatal("Index is out of range.");
                    offset.sreg = 0;
                }
                out.words[0] = if offset.constant {
                    opcode + offset.value as i64
                } else {
                    opcode + offset.sreg as i64
                };
            }
            None => {
                let mut off = Addr::invalid_addr();
                let op = inp.operand.clone();
                let m1 = inp.mod1.clone();
                if self.fetch_symbol_plus_offset(&inp.pc.clone(), &op, &m1, &mut off).is_none() {
                    offset = off;
                    if !offset.address && !offset.constant {
                        out.fatal("Index is not an address.");
                        offset.sreg = 0;
                    }
                    if (inp.extend != 0 && (offset.sreg as i64) > 0o7777)
                        || (inp.extend == 0 && (offset.sreg as i64) > 0o1777)
                    {
                        out.fatal("Index is out of range.");
                        offset.sreg = 0;
                    }
                    out.words[0] = if offset.constant {
                        opcode + offset.value as i64
                    } else {
                        opcode + offset.sreg as i64
                    };
                } else {
                    let msg = format!("Symbol \"{}\" undefined or offset bad", inp.operand.clone());
                    out.fatal(&msg);
                    out.words[0] = opcode;
                }
            }
        }
        if out.words[0] == 0o50017 {
            out.index_valid = false;
        }
    }

    // ---- dispatch to the ported parsers ----
    fn run_parser(&mut self, def: &OpDef, inp: &mut In, out: &mut Out) {
        // Pre-parser bookkeeping for the ST family (ParseST.c wrappers).
        match def.parser {
            P::ParseSTCALL => {
                self.argtype = parse_comma(&mut inp.mod1, &mut inp.operand);
                self.swinc[0] = 0;
                self.nnnn[0] = 0;
                self.raw_nio = 1;
                self.nio = 1;
                self.parse_st(inp, out, 0o34000, ERASABLE | ENUMBER | KPLUS1); // blk2?036000
                return;
            }
            P::ParseSTODL => {
                self.argtype = parse_comma(&mut inp.mod1, &mut inp.operand);
                self.swinc[0] = 1;
                self.nnnn[0] = 0;
                self.raw_nio = 1;
                self.nio = 1;
                self.parse_st(inp, out, 0o14000, ERASABLE | ENUMBER | KPLUS1); // blk2?06000
                return;
            }
            P::ParseSTOVL => {
                self.argtype = parse_comma(&mut inp.mod1, &mut inp.operand);
                self.swinc[0] = 1;
                self.nnnn[0] = 0;
                self.raw_nio = 1;
                self.nio = 1;
                self.parse_st(inp, out, 0o24000, ERASABLE | ENUMBER | KPLUS1); // blk2?022000
                return;
            }
            P::ParseSTORE => {
                self.argtype = parse_comma(&mut inp.mod1, &mut inp.operand);
                self.nio = 0;
                self.parse_st(inp, out, 0o00000, ERASABLE | ENUMBER | KPLUS1);
                return;
            }
            _ => {}
        }
        if let Some((opc, flags)) = basic_opcode(def.parser) {
            out.opname = Some(if inp.alias == "EXTEND" {
                "EXTEND"
            } else {
                def.name
            });
            self.parse_general(inp, out, opc, flags);
            return;
        }
        match def.parser {
            P::ParseOCT => self.parse_oct(inp, out),
            P::Parse2OCT => self.parse_2oct(inp, out),
            P::ParseDEC | P::ParseDECstar => self.parse_dec(inp, out, false),
            P::Parse2DEC | P::Parse2DECstar => self.parse_dec(inp, out, true),
            P::ParseVN => self.parse_vn(inp, out),
            P::ParseECADR => self.parse_ecadr(inp, out),
            P::ParseEqualsECADR => { /* ParseEqualsECADR.c is a no-op */ }
            P::ParseGENADR | P::ParseADRES => self.parse_genadr(inp, out),
            P::ParseCADR | P::ParseFCADR => self.parse_cadr(inp, out),
            P::Parse2CADR => self.parse_2cadr(inp, out),
            P::Parse2FCADR => self.parse_2fcadr(inp, out),
            P::ParseERASE => self.parse_erase(inp, out),
            P::ParseEQUALS | P::ParseEquate => self.parse_equals(inp, out),
            P::ParseEqMinus => self.parse_eq_minus(inp, out),
            P::ParseSETLOC => self.parse_setloc(inp, out),
            P::ParseEBANKEquals => self.parse_ebank_equals(inp, out),
            P::ParseSBANKEquals => self.parse_sbank_equals(inp, out),
            P::ParseBANK => self.parse_bank(inp, out),
            P::ParseBLOCK => self.parse_block(inp, out),
            P::ParseSECSIZ => self.parse_secsiz(inp, out),
            P::ParseBBCON => self.parse_bbcon(inp, out, false),
            P::ParseBBCONstar => self.parse_bbcon(inp, out, true),
            P::ParseCHECKequals => self.parse_check_equals(inp, out),
            P::ParseINDEX => self.parse_index(inp, out),
            P::ParseEDRUPT => {
                // blk2=0: behaves exactly like ParseGeneral(0, EXTENDED|PC7).
                self.parse_general(inp, out, 0o0, EXTENDED | PC7);
            }
            _ => {
                out.fatal(&format!("yayul-rs: unimplemented parser {:?}", def.parser));
            }
        }
    }

    // UpdateBankCounts (ParseBANK.c), Block 2.
    fn update_bank_counts(&mut self, pc: &Addr) {
        if pc.invalid || !pc.address || !pc.fixed || pc.overflow {
            return;
        }
        let (count, bank) = if pc.banked {
            (pc.sreg as i32 - 0o2000, (pc.fb + 0o10 * pc.superbank as u32) as usize)
        } else if pc.unbanked {
            if (0o4000..0o6000).contains(&(pc.sreg as i64)) {
                (pc.sreg as i32 - 0o4000, 2)
            } else if (0o6000..0o10000).contains(&(pc.sreg as i64)) {
                (pc.sreg as i32 - 0o6000, 3)
            } else {
                return;
            }
        } else {
            return;
        };
        if bank < 36 && count > self.used[bank] {
            self.used[bank] = count;
        }
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------
fn clone_in(i: &In) -> In {
    In {
        pc: i.pc,
        label: i.label.clone(),
        operator: i.operator.clone(),
        operand: i.operand.clone(),
        mod1: i.mod1.clone(),
        mod2: i.mod2.clone(),
        extra: i.extra.clone(),
        alias: i.alias.clone(),
        extend: i.extend,
        index_valid: i.index_valid,
        ebank: i.ebank.clone(),
        sbank: i.sbank.clone(),
    }
}

fn add_agc64(n1: i64, n2: i64) -> i64 {
    0o77777 & (n1 + n2)
}

/// ParseComma.c (ParseST.c): strips ",1"/",2" from Mod1 or Operand.
fn parse_comma(mod1: &mut String, operand: &mut String) -> i32 {
    fn strip(s: &mut String) -> i32 {
        if s.chars().count() < 3 {
            return 0;
        }
        if s.ends_with(",1") {
            let n = s.len() - 2;
            s.truncate(n);
            1
        } else if s.ends_with(",2") {
            let n = s.len() - 2;
            s.truncate(n);
            2
        } else {
            0
        }
    }
    if !mod1.is_empty() {
        return strip(mod1);
    }
    if !operand.is_empty() {
        return strip(operand);
    }
    0
}

/// ParseOCT's octal-only gate: [+-]?digits0-7, nonempty.
fn oct_only(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    for &c in &b[i..] {
        if !(b'0'..=b'7').contains(&c) {
            return None;
        }
    }
    let mag = i64::from_str_radix(s.trim_start_matches(['+', '-']), 8).ok()?;
    Some(mag)
}

/// sscanf %o: leading octal digits only (for SECSIZ).
fn oct_only_strict(s: &str) -> Option<i64> {
    if s.is_empty() {
        return None;
    }
    let b = s.as_bytes();
    let mut i = 0;
    if b[0] == b'+' || b[0] == b'-' {
        i = 1;
    }
    let mut j = i;
    while j < b.len() && (b[j] >= b'0' && b[j] <= b'7') {
        j += 1;
    }
    if j == i {
        return None;
    }
    i64::from_str_radix(&s.replace('+', ""), 8).ok()
}

/// strtod for simple decimal/scientific numbers (used for DEC operands).
fn strtod(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

fn scale_factor(s: &str) -> f64 {
    if s.is_empty() {
        return 1.0;
    }
    let b = s.as_bytes();
    if b[0] == b'E' {
        let n: i32 = atoi(&s[1..]);
        return 10f64.powi(n);
    }
    if b[0] == b'B' {
        let n: i32 = atoi(&s[1..]);
        return 2f64.powi(n);
    }
    1.0
}

fn atoi(s: &str) -> i32 {
    let b = s.as_bytes();
    let mut i = 0;
    let mut neg = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        neg = b[i] == b'-';
        i += 1;
    }
    let mut v: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        v = v * 10 + (b[i] - b'0') as i64;
        i += 1;
    }
    let v = if neg { -v } else { v };
    v as i32
}

fn fuzzed_is_int(x: f64) -> bool {
    let x = (x % 1.0).abs();
    x < 1.0e-10 || x > 1.0 - 1.0e-10
}

fn parse_u32_strict(s: &str) -> Option<u32> {
    // sscanf("%u%c", operand, &v, &c) == 1 requires the whole token to be
    // a decimal number.
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match s.parse::<u64>() {
        Ok(v) => Some(v as u32),
        Err(_) => None,
    }
}

/// yaYUL.c Add(): 15-bit ones-complement addition.
fn agc_add(n1: u16, n2: u16) -> u16 {
    let to_native = |n: u16| -> i32 {
        if n & 0o40000 != 0 {
            -(0o77777u16.wrapping_sub(n & 0o77777) as i32)
        } else {
            (n & 0o77777) as i32
        }
    };
    let mut sum = to_native(n1) + to_native(n2);
    if sum > 16383 {
        sum = sum - 16384 + 1;
    } else if sum < -16383 {
        sum = sum + 16384 - 1;
    }
    if sum >= 0 {
        (sum & 0o77777) as u16
    } else {
        (!(-sum) & 0o77777) as u16
    }
}

/// CalculateParity.c: 1 for even popcount.
fn calculate_parity(value: i64) -> bool {
    (value as u16).count_ones() % 2 == 0
}
