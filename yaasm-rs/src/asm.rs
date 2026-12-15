//! Verbatim-semantic transliteration of stock `yaASM.c`.
//!
//! Fidelity notes (byte-exactness contract with the stock oracle):
//! * stdout/stderr are byte buffers built exactly where the C printf /
//!   fprintf calls are; `NL` is "\r\n" on non-WIN32 (stock yaASM.h).
//! * The include-directive alias bug (`Input` points into the mutable
//!   `Fields[0]` buffer) is reproduced exactly: an included file's error
//!   messages print the CURRENT first field minus its first char.
//! * Stock UB paths (DATA/CODE s=3 or w=256, >8-char LHS feeding
//!   EQU/HOPC/SYN keys, >6-char HOP-(sym) operands, >9-digit OCT fields,
//!   "%lf" on ".", overwrite-abort inside the HOP-auto path reading
//!   Symbols[NumSymbols]) read or scribble out of bounds in C; we panic.
//!   None are reachable from the 7 stock decks; edge decks avoid them.

/// Small stand-ins for the C runtime pieces the port leans on.
pub mod clib {
    /// C isspace() on a byte read through signed char: bytes >= 0x80 are
    /// negative -> NOT space (locale C).
    pub fn isspace(b: u8) -> bool {
        matches!(b, b' ' | 0x09 | 0x0a | 0x0b | 0x0c | 0x0d)
    }

    /// C lround(): round half away from zero, exact (no +0.5 fp hazard).
    pub fn lround(x: f64) -> i32 {
        let t = x.abs();
        let f = t.floor();
        let r = if t - f >= 0.5 { f + 1.0 } else { f };
        let r = if x < 0.0 { -r } else { r };
        r as i32 // stock stores into int; decks keep |r| < 2^25
    }

    /// C %o / %05o / %09o: unsigned octal, zero-pad to MINIMUM width.
    pub fn oct(v: u32, width: usize) -> Vec<u8> {
        let s = format!("{:o}", v);
        if s.len() >= width {
            s.into_bytes()
        } else {
            let mut o = vec![b'0'; width - s.len()];
            o.extend_from_slice(s.as_bytes());
            o
        }
    }

    /// C "%-Ns": pad right with spaces to width, never truncate.
    pub fn pad(s: &[u8], width: usize) -> Vec<u8> {
        let mut o = s.to_vec();
        while o.len() < width {
            o.push(b' ');
        }
        o
    }

    /// glibc scanf `%o` for an int: optional whitespace, sign, digits;
    /// folds with wraparound into i32. Returns None on zero digits.
    pub fn scanf_oct(s: &[u8]) -> Option<i32> {
        let mut i = 0;
        while i < s.len() && isspace(s[i]) {
            i += 1;
        }
        let neg = match s.get(i) {
            Some(b'+') => {
                i += 1;
                false
            }
            Some(b'-') => {
                i += 1;
                true
            }
            _ => false,
        };
        let start = i;
        let mut v: i32 = 0;
        while i < s.len() && s[i] >= b'0' && s[i] <= b'7' {
            v = v.wrapping_mul(8).wrapping_add((s[i] - b'0') as i32);
            i += 1;
        }
        if i == start {
            None
        } else {
            Some(if neg { v.wrapping_neg() } else { v })
        }
    }

    /// glibc scanf `%d` for an int: sign + decimal digits, wrapping fold.
    pub fn scanf_dec(s: &[u8]) -> Option<i32> {
        let mut i = 0;
        while i < s.len() && isspace(s[i]) {
            i += 1;
        }
        let neg = match s.get(i) {
            Some(b'+') => {
                i += 1;
                false
            }
            Some(b'-') => {
                i += 1;
                true
            }
            _ => false,
        };
        let start = i;
        let mut v: i32 = 0;
        while i < s.len() && s[i].is_ascii_digit() {
            v = v.wrapping_mul(10).wrapping_add((s[i] - b'0') as i32);
            i += 1;
        }
        if i == start {
            None
        } else {
            Some(if neg { v.wrapping_neg() } else { v })
        }
    }
}

use clib::{lround, oct, pad, scanf_dec, scanf_oct};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

const NL: &[u8] = b"\r\n"; // stock: non-WIN32 NL
const LINESIZE: usize = 135;
const MAX_FIELDS: usize = 4;
const MAX_SYMSIZE: usize = 8;
const MAXSYMBOLS: usize = 4096;
const MAX_MODULES: usize = 8;
const MAX_SECTORS: usize = 16;
const MAX_SYLLABLES: usize = 3;
const MAX_WORDS: usize = 256;
const MAXFILEDEPTH: usize = 16;
const ILLEGAL_VALUE: u16 = 0xFFFF;
const RESIDUAL_SECTOR: i16 = 0o17;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Addr {
    pub module: i16,
    pub page: i16,
    pub syllable: i16,
    pub word: i16,
    pub half: i16,
}
impl Addr {
    const fn new(m: i16, p: i16, s: i16, w: i16) -> Addr {
        Addr { module: m, page: p, syllable: s, word: w, half: 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum SymType {
    None = 0,
    Code,
    Variable,
    Constant,
    Hopc,
    Equ,
    Syn,
    HopLhs,
}

#[derive(Clone)]
struct Sym {
    symtype: SymType,
    reftype: SymType,
    addr: Addr,
    value: i32,
    name: Vec<u8>,
    refname: Vec<u8>,
    line: i32,
}

/// Stock Operators[] order — index IS the Operator_t enum value.
const OPERATORS: [&[u8]; 24] = [
    b"HOP", b"DIV", b"PRO", b"RSU", b"ADD", b"SUB", b"CLA", b"AND", b"MPY", b"TRA", b"SHF", b"TMI",
    b"STO", b"SPQ", b"CLD", b"TNZ", b"NOP", b"SHR", b"SHL", b"DEC", b"OCT", b"SYN", b"EQU",
    b"HOPC",
];
const OP_NOP: usize = 16;
const OP_OPCODES: usize = 19; // == OP_DEC
const OP_OCT: usize = 20;
const OP_ALLOCS: usize = 21; // == OP_SYN
const OP_SYN: usize = 21;
const OP_EQU: usize = 22;
const OP_HOPC: usize = 23;
const OP_COUNT: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperandType {
    Address,
    Yx,
    Cyx,
    None_,
    Shr,
    Shl,
    Nop,
}

#[derive(Clone, Copy)]
struct ParseType {
    opcode: i32,
    ot: OperandType,
    at_code: bool, // stock AddressType; false == AT_DATA (zero-init default)
}

const PARSE_TYPES: [ParseType; OP_OPCODES] = [
    ParseType { opcode: 0o0, ot: OperandType::Address, at_code: false },  // HOP
    ParseType { opcode: 0o1, ot: OperandType::Address, at_code: false },  // DIV
    ParseType { opcode: 0o2, ot: OperandType::Cyx, at_code: false },      // PRO
    ParseType { opcode: 0o3, ot: OperandType::Address, at_code: false },  // RSU
    ParseType { opcode: 0o4, ot: OperandType::Address, at_code: false },  // ADD
    ParseType { opcode: 0o5, ot: OperandType::Address, at_code: false },  // SUB
    ParseType { opcode: 0o6, ot: OperandType::Address, at_code: false },  // CLA
    ParseType { opcode: 0o7, ot: OperandType::Address, at_code: false },  // AND
    ParseType { opcode: 0o10, ot: OperandType::Address, at_code: false }, // MPY
    ParseType { opcode: 0o11, ot: OperandType::Address, at_code: true },  // TRA
    ParseType { opcode: 0o12, ot: OperandType::Yx, at_code: false },      // SHF
    ParseType { opcode: 0o13, ot: OperandType::Address, at_code: true },  // TMI
    ParseType { opcode: 0o14, ot: OperandType::Address, at_code: false }, // STO
    ParseType { opcode: 0o15, ot: OperandType::Address, at_code: false }, // SPQ
    ParseType { opcode: 0o16, ot: OperandType::Yx, at_code: false },      // CLD
    ParseType { opcode: 0o17, ot: OperandType::Address, at_code: true },  // TNZ
    ParseType { opcode: 0o11, ot: OperandType::Nop, at_code: false },     // NOP (opcode bug kept)
    ParseType { opcode: 0o12, ot: OperandType::Shr, at_code: false },     // SHR
    ParseType { opcode: 0o12, ot: OperandType::Shl, at_code: false },     // SHL
];

/// What the C `Input` pointer points at right now (see module docs).
#[derive(Clone)]
enum InputRef {
    Arg(Vec<u8>),      // --input= argv text
    Snap(Vec<u8>),     // Files[].Input strcpy snapshot (restore on pop)
    FieldAlias(usize), // &Fields[0][off]
}

struct FileFrame {
    line_in_file: i32,
    data: Vec<u8>,
    pos: usize,
    input: Vec<u8>,
}

pub struct Outcome {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub bin: Option<Vec<u8>>, // yaASM.bin contents, if the output stage ran
    pub rc: i32,
}

struct Asm {
    hwm: bool, // global HalfWordMode
    ip: Addr,
    dp: Addr,
    starting_ip: Addr,
    starting_dp: Addr,
    obc_entry: Addr,
    symbols: Vec<Sym>,
    binary: Box<[[[[u16; MAX_WORDS]; MAX_SYLLABLES]; MAX_SECTORS]; MAX_MODULES]>,
    error_count: i32,
    inputline: [u8; LINESIZE],
    linebuf: Vec<u8>,
    comment: Vec<u8>,
    fields: [Vec<u8>; MAX_FIELDS],
    field_starts: [Option<usize>; MAX_FIELDS],
    num_fields: usize,
    files: Vec<FileFrame>,
    fin: Option<(Vec<u8>, usize)>,
    input: InputRef,
    line_total: i32,
    line_in_file: i32,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Asm {
    fn new() -> Asm {
        Asm {
            hwm: false,
            ip: Addr::new(0, 0, 2, 0),
            dp: Addr::new(0, 0, 0, 0),
            starting_ip: Addr::new(0, 0, 2, 0),
            starting_dp: Addr::new(0, 0, 0, 0),
            obc_entry: Addr::new(0, 0, 2, 0),
            symbols: Vec::new(),
            binary: Box::new([[[[ILLEGAL_VALUE; MAX_WORDS]; MAX_SYLLABLES]; MAX_SECTORS]; MAX_MODULES]),
            error_count: 0,
            inputline: [0; LINESIZE],
            linebuf: Vec::new(),
            comment: Vec::new(),
            fields: Default::default(),
            field_starts: [None; MAX_FIELDS],
            num_fields: 0,
            files: Vec::new(),
            fin: None,
            input: InputRef::Arg(Vec::new()),
            line_total: 0,
            line_in_file: 0,
            out: Vec::new(),
            err: Vec::new(),
        }
    }

    fn pf(&mut self, b: &[u8]) {
        self.out.extend_from_slice(b);
    }
    fn ef(&mut self, b: &[u8]) {
        self.err.extend_from_slice(b);
    }
    /// stdout "<file>:<line>: error: <msg>\r\n" + ErrorCount++
    fn err_line(&mut self, msg: &[u8]) {
        let name = self.input_bytes();
        let line = self.line_in_file;
        self.pf(&name);
        self.pf(b":");
        self.pf(line.to_string().as_bytes());
        self.pf(b": error: ");
        self.pf(msg);
        self.pf(NL);
        self.error_count += 1;
    }
    /// stderr "<file>:<line>: error: <msg>\n"
    fn err_line_e(&mut self, msg: &[u8]) {
        let name = self.input_bytes();
        let line = self.line_in_file;
        self.ef(&name);
        self.ef(b":");
        self.ef(line.to_string().as_bytes());
        self.ef(b": error: ");
        self.ef(msg);
        self.ef(b"\n");
    }

    fn input_bytes(&self) -> Vec<u8> {
        match &self.input {
            InputRef::Arg(v) | InputRef::Snap(v) => v.clone(),
            InputRef::FieldAlias(off) => {
                let f = &self.fields[0];
                if *off <= f.len() {
                    f[*off..].to_vec()
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// C fgets(buf,135,fin): reads bytes (embedded NULs kept) up to 134 or
    /// a consumed '\n'; false only on EOF-with-zero-bytes.
    fn fgets(&mut self) -> bool {
        for x in self.inputline.iter_mut() {
            *x = 0;
        }
        self.inputline[LINESIZE - 1] = 127; // stock sentinel stamp
        let mut n = 0usize;
        let mut hit_eof = true;
        {
            let fin = match self.fin.as_mut() {
                Some(f) => f,
                None => return false,
            };
            while n < LINESIZE - 1 {
                if fin.1 >= fin.0.len() {
                    break;
                }
                let b = fin.0[fin.1];
                fin.1 += 1;
                hit_eof = false;
                self.inputline[n] = b;
                n += 1;
                if b == b'\n' {
                    break;
                }
            }
        }
        if n == 0 && hit_eof {
            return false;
        }
        self.inputline[n] = 0;
        true
    }

    fn parse_to_fields(&mut self, buf: &[u8]) {
        for i in 0..MAX_FIELDS {
            self.fields[i] = Vec::new();
            self.field_starts[i] = None;
        }
        let mut i = 0usize;
        let mut s = 0usize;
        while i < MAX_FIELDS {
            while s < buf.len() && clib::isspace(buf[s]) {
                s += 1;
            }
            if s >= buf.len() {
                break;
            }
            self.field_starts[i] = Some(s);
            let start = s;
            while s < buf.len() && !clib::isspace(buf[s]) {
                s += 1;
            }
            self.fields[i] = buf[start..s].to_vec();
            i += 1;
        }
        self.num_fields = i;
    }

    /// bytes from FieldStarts[k] to end of the comment-stripped line
    fn suffix(&self, k: usize) -> Vec<u8> {
        match self.field_starts.get(k).and_then(|o| *o) {
            Some(s) => self.linebuf[s..].to_vec(),
            None => Vec::new(),
        }
    }

    fn write_binary(&mut self, st: SymType, addr: Addr, value: u32) -> i32 {
        let count = match st {
            SymType::Code => 1,
            SymType::Variable | SymType::Constant => {
                if addr.half != 0 {
                    1
                } else {
                    2
                }
            }
            _ => 0,
        };
        let mut ret = 0;
        for i in 0..count {
            let m = addr.module as usize;
            let p = addr.page as usize;
            // stock can index syllable 3 / word 256 here (UB); we panic —
            // see module "UB-skips".
            let slot = &mut self.binary[m][p][(addr.syllable as usize) + i][addr.word as usize];
            if *slot != ILLEGAL_VALUE {
                ret += 1;
                let mut msg = b"Trying to overwrite binary at address ".to_vec();
                msg.extend_from_slice(&oct(addr.module as u32, 1));
                msg.extend_from_slice(b"-");
                msg.extend_from_slice(&oct(addr.page as u32, 2));
                msg.extend_from_slice(b"-");
                msg.extend_from_slice(&oct(addr.syllable as u32, 1));
                msg.extend_from_slice(b"-");
                msg.extend_from_slice(&oct(addr.word as u32, 3));
                msg.extend_from_slice(b"\n");
                self.ef(&msg);
            } else {
                *slot = (0x1FFF & (value >> (13 * i))) as u16;
            }
        }
        ret
    }

    fn lookup_op(f: &[u8]) -> usize {
        for (i, o) in OPERATORS.iter().enumerate() {
            if *o == f {
                return i;
            }
        }
        OP_COUNT
    }

    /// bsearch over the name-sorted table; after the duplicate check names
    /// are unique, so the "arbitrary equal" bsearch ambiguity is moot.
    fn find_sym(&self, name: &[u8]) -> Option<&Sym> {
        self.symbols
            .binary_search_by(|s| s.name.as_slice().cmp(name))
            .ok()
            .map(|i| &self.symbols[i])
    }
    fn find_sym_owned(&self, name: &[u8]) -> Option<Sym> {
        self.find_sym(name).cloned()
    }

    fn print_ref(&mut self, sym: &Sym) {
        match sym.reftype {
            SymType::None => {}
            SymType::HopLhs => self.pf(b", created indirectly via LHS operand in HOP/CLS/STO"),
            _ => {
                self.pf(b", created via \"");
                match sym.reftype {
                    SymType::Syn => self.pf(b"SYN"),
                    SymType::Equ => self.pf(b"EQU"),
                    SymType::Hopc => self.pf(b"HOPC"),
                    _ => {}
                }
                self.pf(b" ");
                self.pf(&sym.refname);
                self.pf(b"\"");
            }
        }
    }

    fn type_text(&mut self, sym: &Sym) {
        match sym.symtype {
            SymType::Code => self.pf(b"Left-hand symbol"),
            SymType::Variable => self.pf(b"Uninitialized variable"),
            SymType::Constant => {
                self.pf(b"Constant (");
                self.pf(&oct(sym.value as u32, 9));
                self.pf(b")");
            }
            SymType::Syn | SymType::Equ | SymType::Hopc => {
                self.pf(b"Unresolved SYM, EQU, or HOPC (implementation error): ");
                self.pf(&sym.refname);
            }
            _ => self.pf(b"Unknown type (implementation error)"),
        }
    }

    fn addr_print(&mut self, a: Addr) {
        self.pf(&oct(a.module as u32, 1));
        self.pf(b"-");
        self.pf(&oct(a.page as u32, 2));
        self.pf(b"-");
        self.pf(&oct(a.syllable as u32, 1));
        self.pf(b"-");
        self.pf(&oct(a.word as u32, 3));
    }

    /// stock HOP-constant encoder for a code address
    fn hop_const(a: Addr) -> i32 {
        let mut v = (a.word as u32) & 0o377;
        if a.half != 0 {
            v |= 0o400000;
        }
        v |= ((a.syllable as u32) & 3) << 14;
        v |= ((a.page as u32) & 0x0F) << 9;
        if a.page == RESIDUAL_SECTOR {
            v |= 0o400;
        }
        v as i32
    }

    /////////////////////////////////////////////////////////////////////////
    // One pass over the source (stock Pass()).

    fn pass(&mut self, code_pass: bool) -> i32 {
        self.ip = self.starting_ip;
        self.dp = self.starting_dp;
        self.line_total = 0;
        self.line_in_file = 0;
        if code_pass {
            self.pf(b"Listing created by OBC assembler yaASM rev 1.0");
            self.pf(NL);
            self.pf(b"Source file ");
            let name = self.input_bytes();
            self.pf(&name);
            self.pf(b" processed ");
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            self.pf(crate::ctime_utc(now).as_bytes()); // ctime ends in '\n'
            self.pf(NL);
        }

        loop {
            // ---- read a line (fgets + file-pop) ----
            if !self.fgets() {
                if self.files.is_empty() {
                    break;
                }
                let fr = self.files.pop().unwrap();
                self.fin = Some((fr.data, fr.pos));
                self.input = InputRef::Snap(fr.input);
                self.line_in_file = fr.line_in_file;
                continue;
            }
            self.line_total += 1;
            self.line_in_file += 1;
            if self.inputline[LINESIZE - 1] == 0 {
                self.err_line(b"Line too long.");
            }
            let first_char = self.inputline[0];
            let end = self
                .inputline
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(LINESIZE);
            let mut buf = self.inputline[..end].to_vec();
            if let Some(i) = buf.iter().position(|&c| c == b'\n') {
                buf.truncate(i);
            }
            if let Some(i) = buf.iter().position(|&c| c == b'\r') {
                buf.truncate(i);
            }
            let mut commented = false;
            if let Some(i) = buf.iter().position(|&c| c == b'#') {
                self.comment = buf[i + 1..].to_vec();
                buf.truncate(i);
                commented = true;
            }
            self.linebuf = buf.clone();
            self.parse_to_fields(&buf);

            let mut cf = 0usize;
            if self.num_fields == 0 {
                if code_pass {
                    if commented {
                        self.pf(b"   ");
                        if first_char == b'#' {
                            self.pf(b"                   \t#");
                            let c = self.comment.clone();
                            self.pf(&c);
                        } else {
                            self.pf(
                                b"                   \t                               \t#",
                            );
                            let c = self.comment.clone();
                            self.pf(&c);
                        }
                    }
                    self.pf(NL);
                }
                continue;
            }

            // ---- include directive ----
            if self.fields[0].first() == Some(&b'$') {
                if self.fields[0].len() == 1 {
                    self.err_line(b"No include-file specified.");
                }
                if self.files.len() >= MAXFILEDEPTH {
                    self.err_line(b"Too many nested include-files.");
                    self.err_line_e(b"Too many nested include-files.");
                    return 1;
                }
                let (data, pos) = self.fin.take().unwrap();
                self.files.push(FileFrame {
                    line_in_file: self.line_in_file,
                    data,
                    pos,
                    input: self.input_bytes(),
                });
                self.input = InputRef::FieldAlias(1); // Input = &Fields[0][1]
                cf += 1;
                if cf < self.num_fields {
                    if commented {
                        let mut m = self.input_bytes();
                        let l = self.line_in_file;
                        m.extend_from_slice(
                            format!(":{l}: warning: Garbage between include-directive and comment: ").as_bytes(),
                        );
                        let sfx = self.suffix(cf);
                        m.extend_from_slice(&sfx);
                        m.push(b'\n');
                        self.ef(&m);
                    } else {
                        self.comment = self.suffix(cf);
                        commented = true;
                    }
                }
                let name = self.input_bytes();
                self.line_in_file = 0;
                match std::fs::read(OsStr::from_bytes(&name)) {
                    Ok(data) => self.fin = Some((data, 0)),
                    Err(_) => {
                        let msg = format!(
                            "Include-file {} not found or too many files open.",
                            String::from_utf8_lossy(&name)
                        );
                        self.err_line(msg.as_bytes());
                        self.err_line_e(msg.as_bytes());
                        return 1;
                    }
                }
                continue;
            }

            // ---- pointer-change directives ----
            if self.fields[0] == b"HALF" {
                self.hwm = true;
                self.ip.half = 1;
                if code_pass {
                    self.pf(b"   ");
                    self.pf(b"                   \t         ");
                    let f = self.fields[0].clone();
                    self.pf(&f);
                    self.pf(NL);
                }
                continue;
            }
            if self.fields[0] == b"NORM" {
                self.hwm = false;
                self.ip.half = 0;
                if code_pass {
                    self.pf(b"   ");
                    self.pf(b"                   \t         ");
                    let f = self.fields[0].clone();
                    self.pf(&f);
                    self.pf(NL);
                }
                continue;
            }
            if self.fields[0] == b"DATA" || self.fields[0] == b"CODE" {
                let is_code = self.fields[0] == b"CODE";
                if self.num_fields < 2 {
                    self.err_line(b"DATA or CODE require an operand.");
                    self.fields[1] = b"0-00-0-000".to_vec();
                    self.num_fields = 2;
                }
                if self.num_fields > 2 {
                    self.err_line(b"Garbage following operand for DATA/CODE.");
                    self.num_fields = 2;
                }
                let parsed = scan_oct4(&self.fields[1].clone());
                let (mut m, mut p, mut s, mut w) = match parsed {
                    Some(v) => v,
                    None => {
                        self.err_line(b"Operand for DATA/CODE needs 4 fields.");
                        (0, 0, 0, 0)
                    }
                };
                // stock range bugs preserved: s > 3 and w > MAX_WORDS
                if m < 0 || m >= MAX_MODULES as i32 || p < 0
                    || p >= MAX_SECTORS as i32
                    || s < 0
                    || s > 3
                    || w < 0
                    || w > MAX_WORDS as i32
                {
                    self.err_line(b"Operand for DATA/CODE out of range.");
                    m = 0;
                    p = 0;
                    s = 0;
                    w = 0;
                }
                if is_code {
                    self.ip.module = m as i16;
                    self.ip.page = p as i16;
                    self.ip.syllable = s as i16;
                    self.ip.word = w as i16;
                    self.ip.half = self.hwm as i16;
                } else {
                    if s == 1 {
                        self.err_line(b"Data syllable for OBC must be 0 or 2.");
                        s = 0;
                    }
                    self.dp.module = m as i16;
                    self.dp.page = p as i16;
                    self.dp.syllable = s as i16;
                    self.dp.word = w as i16;
                    self.dp.half = self.hwm as i16;
                    self.hwm = s != 0;
                }
                if code_pass {
                    self.pf(b"   ");
                    self.pf(b"                   \t         ");
                    let f = self.fields[0].clone();
                    self.pf(&f);
                    self.pf(b" ");
                    self.pf(&oct(m as u32, 1));
                    self.pf(b"-");
                    self.pf(&oct(p as u32, 2));
                    self.pf(b"-");
                    self.pf(&oct(s as u32, 1));
                    self.pf(b"-");
                    self.pf(&oct(w as u32, 3));
                    self.pf(NL);
                }
                continue;
            }

            // ---- left-hand symbol? ----
            let mut op = Self::lookup_op(&self.fields[cf].clone());
            let mut lhs = false;
            let mut pending: Option<Sym> = None;
            if op >= OP_COUNT {
                lhs = true;
                if !code_pass {
                    if self.fields[cf].len() > MAX_SYMSIZE {
                        let f = self.fields[cf].clone();
                        let mut msg = b"Left-hand symbol ".to_vec();
                        msg.extend_from_slice(&f);
                        msg.extend_from_slice(b" has too many characters.");
                        self.err_line(&msg);
                        self.fields[cf].truncate(MAX_SYMSIZE);
                    }
                    if self.symbols.len() >= MAXSYMBOLS {
                        self.err_line(b"Max symbol-table size exceeded.");
                        self.err_line_e(b"Max symbol-table size exceeded.");
                        return 1;
                    }
                    pending = Some(Sym {
                        symtype: SymType::None,
                        reftype: SymType::None,
                        addr: self.dp,
                        value: -1, // 0xFFFFFFFF "invalid value"
                        name: self.fields[cf].clone(),
                        refname: Vec::new(),
                        line: self.line_total,
                    });
                }
                cf += 1;
            }

            let mut symtype = SymType::None;
            let mut operated = false;
            if cf >= self.num_fields {
                if lhs {
                    symtype = SymType::Variable;
                }
            } else {
                operated = true;
                op = Self::lookup_op(&self.fields[cf].clone());
                symtype = if op < OP_OPCODES {
                    SymType::Code
                } else if op < OP_ALLOCS {
                    SymType::Constant
                } else if op == OP_SYN {
                    SymType::Syn
                } else if op == OP_EQU {
                    SymType::Equ
                } else if op == OP_HOPC {
                    SymType::Hopc
                } else {
                    let f = self.fields[cf].clone();
                    let mut msg = b"Unrecognized operator ".to_vec();
                    msg.extend_from_slice(&f);
                    msg.extend_from_slice(b".");
                    self.err_line(&msg);
                    symtype = SymType::Code;
                    op = OP_NOP;
                    SymType::Code
                };
            }

            // finish the symbol-table entry (pass 1 only)
            if lhs && !code_pass {
                let mut sym = pending.take().unwrap();
                sym.addr = if symtype == SymType::Code { self.ip } else { self.dp };
                sym.symtype = symtype;
                self.symbols.push(sym);
            }

            if operated {
                cf += 1;
                if symtype == SymType::Code && op == OP_NOP {
                    // stock: operandless NOP is fine
                } else if cf >= self.num_fields {
                    let f = self.fields.get(cf.wrapping_sub(1)).cloned().unwrap_or_default();
                    let mut msg = b"Missing operand for ".to_vec();
                    msg.extend_from_slice(&f);
                    msg.extend_from_slice(b".");
                    self.err_line(&msg);
                    symtype = SymType::Code;
                    op = OP_NOP;
                }
                if cf + 1 < self.num_fields {
                    if commented {
                        let sfx = self.suffix(cf + 1);
                        let mut msg = b"Garbage after operand: ".to_vec();
                        msg.extend_from_slice(&sfx);
                        msg.extend_from_slice(b".");
                        self.err_line(&msg);
                        self.num_fields = cf + 1;
                    }
                    self.comment = self.suffix(cf + 1);
                    commented = true;
                }
            }

            let f0 = self.fields[0].clone();
            let fopname = OPERATORS[op.min(OP_COUNT - 1)];

            match symtype {
                SymType::Variable => {
                    if self.dp.word > 255 {
                        self.err_line(b"Variable allocation past end of page.");
                        self.dp.word = 255;
                    }
                    if code_pass {
                        self.addr_print(self.dp);
                        self.pf(b" ");
                        self.pf(b"          ");
                        self.pf(b"\t");
                        self.pf(&pad(&f0, MAX_SYMSIZE));
                        self.pf(b" ");
                        self.pf(b"(ALLOCATION)          ");
                        if commented {
                            self.pf(b"\t#");
                            let c = self.comment.clone();
                            self.pf(&c);
                        }
                        self.pf(NL);
                    }
                    self.dp.word += 1;
                }
                SymType::Syn | SymType::Equ | SymType::Hopc => {
                    if !lhs {
                        self.err_line(
                            b"SYN, EQU, or SYN meaningful only with left-hand symbol.",
                        );
                        continue;
                    }
                    if !code_pass {
                        let f = self.fields.get(cf).cloned().unwrap_or_default();
                        self.symbols.last_mut().unwrap().refname = f;
                    }
                    if code_pass {
                        // stock bsearches Fields[0]; an LHS missing from the
                        // table here is stock UB (module docs).
                        let sym = self
                            .find_sym_owned(&f0)
                            .expect("stock UB: EQU/HOPC/SYN left-hand symbol not in table");
                        self.addr_print(sym.addr);
                        self.pf(b" ");
                        if sym.symtype == SymType::Constant {
                            if sym.addr.syllable == 2 {
                                self.pf(b"    ");
                                self.pf(&oct(sym.value as u32, 5));
                                self.pf(b" ");
                            } else {
                                self.pf(&oct(sym.value as u32, 9));
                                self.pf(b" ");
                            }
                        } else {
                            self.pf(b"          ");
                        }
                        self.pf(b"\t");
                        self.pf(&pad(&f0, MAX_SYMSIZE));
                        self.pf(b" ");
                        self.pf(&pad(fopname, 4));
                        self.pf(b" ");
                        let fo = self.fields.get(cf).cloned().unwrap_or_default();
                        self.pf(&pad(&fo, 16));
                        self.pf(b" ");
                        if commented {
                            self.pf(b"\t#");
                            let c = self.comment.clone();
                            self.pf(&c);
                        }
                        self.pf(NL);
                    }
                    if op == OP_EQU || op == OP_HOPC {
                        self.dp.word += 1;
                    }
                }
                SymType::Constant => {
                    if self.dp.word > 255 {
                        self.err_line(b"Constant allocation past end of page.");
                        self.dp.word = 255;
                    }
                    let mut ov: i32 = 0;
                    if op == OP_OCT {
                        let f = self.fields.get(cf).cloned().unwrap_or_default();
                        let bad = f.iter().any(|c| !(b'0'..=b'7').contains(c));
                        if bad {
                            let mut msg = b"Not an octal number: ".to_vec();
                            msg.extend_from_slice(&f);
                            msg.extend_from_slice(b".");
                            self.err_line(&msg);
                            ov = 0;
                        } else {
                            // sscanf %o on an all-octal field; empty field
                            // would read stock stack garbage (UB) -> 0.
                            ov = scanf_oct(&f).unwrap_or(ov);
                        }
                        if ov >= (2 << 26) {
                            let mut msg = b"Octal constant out-of-range: ".to_vec();
                            msg.extend_from_slice(&f);
                            msg.extend_from_slice(b".");
                            self.err_line(&msg);
                            ov = 0;
                        }
                    } else if op == OP_OPCODES {
                        // DEC
                        let mut f = self.fields.get(cf).cloned().unwrap_or_default();
                        let mut operand_is_int = true;
                        let mut i = 0usize;
                        if matches!(f.first(), Some(b'+') | Some(b'-')) {
                            i = 1;
                        }
                        while i < f.len() && f[i].is_ascii_digit() {
                            i += 1;
                        }
                        if i < f.len() {
                            if f[i] == b'.' {
                                i += 1;
                                operand_is_int = false;
                            }
                            while i < f.len() && f[i].is_ascii_digit() {
                                i += 1;
                            }
                            if i < f.len() {
                                let mut msg = b"Not a decimal number: ".to_vec();
                                msg.extend_from_slice(&f);
                                msg.extend_from_slice(b".");
                                self.err_line(&msg);
                                f = b"0".to_vec();
                                self.fields[cf] = f.clone(); // stock strcpy
                            }
                        }
                        let shift = if self.hwm { 12 } else { 25 };
                        if operand_is_int {
                            // stock sscanf %d on a validated numeric field;
                            // on a no-digit field ov keeps its stale value.
                            ov = scanf_dec(&f).unwrap_or(ov);
                            if ov >= (2 << shift) || ov < -(2 << shift) {
                                let mut msg =
                                    b"Integer decimal constant out-of-range: ".to_vec();
                                msg.extend_from_slice(&f);
                                msg.extend_from_slice(b".");
                                self.err_line(&msg);
                                self.fields[cf] = b"0".to_vec();
                                // stock deliberately keeps ov (mask below)
                            }
                        } else {
                            let mut fv = scan_ld(&f);
                            while fv.abs() >= 1.0 {
                                fv /= 2.0;
                            }
                            if fv != 0.0 {
                                while fv.abs() < 0.5 {
                                    fv *= 2.0;
                                }
                            }
                            ov = lround(fv * ((1i64 << shift) as f64));
                        }
                    } else {
                        self.err_line(b"Implementation error, unparsed constant.");
                        ov = 0;
                    }
                    ov &= 0x3FF_FFFF; // stock 26-bit mask
                    if lhs && !code_pass {
                        self.symbols.last_mut().unwrap().value = ov;
                    }
                    if code_pass {
                        if self.write_binary(SymType::Constant, self.dp, ov as u32) > 0 {
                            self.err_line(b"Binary-write error.");
                        }
                        self.addr_print(self.dp);
                        self.pf(b" ");
                        if self.dp.syllable == 2 {
                            self.pf(b"    ");
                            self.pf(&oct(ov as u32, 5));
                            self.pf(b" ");
                        } else {
                            self.pf(&oct(ov as u32, 9));
                            self.pf(b" ");
                        }
                        if lhs {
                            self.pf(b"\t");
                            self.pf(&pad(&f0, MAX_SYMSIZE));
                            self.pf(b" ");
                        } else {
                            self.pf(b"\t         ");
                        }
                        self.pf(&pad(fopname, 4));
                        self.pf(b" ");
                        let fo = self.fields.get(cf).cloned().unwrap_or_default();
                        self.pf(&pad(&fo, 16));
                        self.pf(b" ");
                        if commented {
                            self.pf(b"\t#");
                            let c = self.comment.clone();
                            self.pf(&c);
                        }
                        self.pf(NL);
                    }
                    self.dp.word += 1;
                }
                SymType::Code => {
                    if !code_pass {
                        self.ip.word += 1;
                        continue;
                    }
                    if self.ip.word > 255 {
                        self.err_line(b"Code past end of page.");
                        self.ip.word = 255;
                    }
                    let pto = PARSE_TYPES[op];
                    let mut ov: i32 = 0;
                    match pto.ot {
                        OperandType::Yx => {
                            let f = self.fields.get(cf).cloned().unwrap_or_default();
                            let ok = f.len() == 2
                                && (b'0'..=b'7').contains(&f[0])
                                && (b'0'..=b'7').contains(&f[1]);
                            if !ok {
                                self.err_line(b"Not a legal YX operand.");
                                self.fields[cf] = b"00".to_vec();
                            }
                            let nf = self.fields[cf].clone();
                            ov = scanf_oct(&nf).unwrap_or(0);
                        }
                        OperandType::Cyx => {
                            let f = self.fields.get(cf).cloned().unwrap_or_default();
                            let bad = f.len() < 2
                                || f.len() > 3
                                || !(b'0'..=b'7').contains(&f[0])
                                || !(b'0'..=b'7').contains(&f[1])
                                || (f.len() == 3 && f[2] != b'0' && f[2] != b'4');
                            if bad {
                                self.err_line(b"Not a legal operand.");
                                ov = 0;
                            } else {
                                ov = scanf_oct(&f).unwrap_or(0);
                            }
                        }
                        OperandType::None_ => ov = 0,
                        OperandType::Shr => {
                            let f = self.fields.get(cf).cloned().unwrap_or_default();
                            if f == b"1" {
                                ov = 0o21;
                            } else if f == b"2" {
                                ov = 0o20;
                            } else {
                                self.err_line(b"SHR operand must be 1 or 2.");
                                ov = 0o21;
                            }
                        }
                        OperandType::Shl => {
                            let f = self.fields.get(cf).cloned().unwrap_or_default();
                            if f == b"1" {
                                ov = 0o30;
                            } else if f == b"2" {
                                ov = 0o40;
                            } else {
                                self.err_line(b"SHL operand must be 1 or 2.");
                                ov = 0o30;
                            }
                        }
                        OperandType::Nop => ov = self.ip.word as i32 + 1,
                        OperandType::Address => match self.op_address(cf, op) {
                            Ok(v) => ov = v,
                            Err(_) => return 1, // stock goto Done
                        },
                    }
                    ov |= pto.opcode << 9;
                    if self.write_binary(SymType::Code, self.ip, ov as u32) > 0 {
                        self.err_line(b"Write-binary error.");
                    }
                    self.addr_print(self.ip);
                    self.pf(b" ");
                    self.pf(b"    ");
                    self.pf(&oct(ov as u32, 5));
                    self.pf(b" ");
                    if lhs {
                        self.pf(b"\t");
                        self.pf(&pad(&f0, MAX_SYMSIZE));
                        self.pf(b" ");
                    } else {
                        self.pf(b"\t         ");
                    }
                    self.pf(&pad(OPERATORS[op], 4));
                    self.pf(b" ");
                    let fo = self.fields.get(cf).cloned().unwrap_or_default();
                    self.pf(&pad(&fo, 16));
                    self.pf(b" ");
                    if commented {
                        self.pf(b"\t#");
                        let c = self.comment.clone();
                        self.pf(&c);
                    }
                    self.pf(NL);
                    self.ip.word += 1;
                }
                _ => {
                    self.err_line(b"Implementation error, unparsed line.");
                }
            }
        }
        0
    }

    /// OT_ADDRESS operand evaluation (stock's biggest case arm). Returns
    /// Err(-1) to mean "goto Done out of Pass()".
    fn op_address(&mut self, cf: usize, op: usize) -> Result<i32, i32> {
        let pto = PARSE_TYPES[op];
        let mut operand = self.fields.get(cf).cloned().unwrap_or_default();

        // HOP/CLA/STO left-hand magic (stock keys on NumericalOpCode)
        if operand.first() != Some(&b'*')
            && (pto.opcode == 0 || pto.opcode == 6 || pto.opcode == 0o14)
        {
            let key = operand.clone(); // stock strcpy(Key.Name, OperandField)
            let mut key = key;
            let mut res = self.find_sym_owned(&key);
            // "STO (LHS)" / "CLA (LHS)" before a "HOP LHS" made (LHS):
            if res.is_none() && operand.first() == Some(&b'(') {
                if let Some(ss) = operand.iter().position(|&c| c == b')') {
                    if ss > 1 {
                        let inner = operand[1..ss].to_vec();
                        if let Some(r2) = self.find_sym_owned(&inner) {
                            if r2.symtype == SymType::Code {
                                operand = inner.clone();
                                self.fields[cf] = inner.clone();
                                res = Some(r2);
                                key = inner; // stock memcpy(&Key, &Key2)
                            }
                        }
                    }
                }
            }
            if let Some(r) = res {
                if r.symtype == SymType::Code {
                    if operand.len() > MAX_SYMSIZE - 2 {
                        self.err_line(
                            b"In this usage, the LHS length must be 6 or less.",
                        );
                        operand.truncate(MAX_SYMSIZE - 2);
                        // stock scribbles the truncation into the live field
                        self.fields[cf] = operand.clone();
                    }
                    // stock searches "(<truncated operand>)"...
                    let mut key2 = b"(".to_vec();
                    key2.extend_from_slice(&operand);
                    key2.push(b')');
                    if self.find_sym(&key2).is_none() {
                        // ...but CREATES "(<untruncated Key.Name>)" (SB,
                        // stock strncpy into SymbolName_t[9]): when the
                        // operand was truncated the two names differ, so
                        // the lookup below legitimately "not finds" it.
                        let mut create = b"(".to_vec();
                        create.extend_from_slice(&key[..key.len().min(MAX_SYMSIZE)]);
                        create.push(b')');
                        if self.symbols.len() >= MAXSYMBOLS {
                            self.err_line(b"Out of symbol space for HOP constant.");
                            self.err_line_e(b"Out of symbol space for HOP constant.");
                            return Err(-1);
                        }
                        // lowest unused word in residual sector, syl 0
                        let mut max_word = -1i32;
                        for s in &self.symbols {
                            if s.addr.page == 0o17 && s.addr.syllable == 0
                                && s.addr.word as i32 > max_word
                            {
                                max_word = s.addr.word as i32;
                            }
                        }
                        max_word += 1;
                        if max_word >= MAX_WORDS as i32 {
                            self.err_line(b"Out of space in sector for HOP constant.");
                            max_word -= 1;
                        }
                        let mut nsym = Sym {
                            symtype: SymType::Constant,
                            reftype: SymType::HopLhs,
                            addr: Addr {
                                module: 0,
                                page: 0o17,
                                syllable: 0,
                                word: max_word as i16,
                                half: 0,
                            },
                            value: hop_const_of(r.addr),
                            name: create,
                            refname: key.clone(),
                            line: self.line_total,
                        };
                        if self.write_binary(
                            SymType::Constant,
                            nsym.addr,
                            nsym.value as u32,
                        ) > 0
                        {
                            // stock prints this with Symbols[NumSymbols]
                            // (out-of-bounds read) — UB, panic instead.
                            panic!("stock UB: overwrite-abort inside HOP-auto path");
                        }
                        self.symbols.push(nsym);
                        self.symbols.sort_by(|a, b| a.name.cmp(&b.name));
                    }
                    operand = key2;
                }
            }
        }

        let addr = if pto.at_code { self.ip } else { self.dp };
        let ov: i32;
        if operand.first() == Some(&b'*') && pto.at_code {
            let mut v: i32 = 0;
            if operand.len() == 1 {
                v = addr.word as i32;
            } else if operand[1] == b'+' && scanf_oct(&operand[2..]).is_some() {
                v = addr.word as i32 + scanf_oct(&operand[2..]).unwrap();
            } else if operand[1] == b'-' && scanf_oct(&operand[2..]).is_some() {
                v = addr.word as i32 - scanf_oct(&operand[2..]).unwrap();
            } else {
                self.err_line(b"Illegal relative addressing.");
                v = addr.word as i32;
            }
            if v < 0 || v > 255 {
                self.err_line(b"Relative addressing past end of page.");
                v = if v < 0 { 0 } else { 255 };
            }
            ov = v;
        } else {
            let r = match self.find_sym_owned(&operand) {
                Some(r) => r,
                None => {
                    self.err_line(b"Symbol used as operand not found.");
                    Sym {
                        symtype: SymType::None,
                        reftype: SymType::None,
                        addr: Addr::new(0, 0, 0, 0),
                        value: 0,
                        name: Vec::new(),
                        refname: Vec::new(),
                        line: 0,
                    }
                }
            };
            if (pto.at_code && r.symtype != SymType::Code)
                || (!pto.at_code
                    && r.symtype != SymType::Variable
                    && r.symtype != SymType::Constant)
            {
                self.err_line(b"Operand symbol is wrong type (code vs. data).");
            }
            if self.hwm {
                self.err_line(b"Half-word mode not implemented yet.");
            } else if r.symtype == SymType::Variable || r.symtype == SymType::Constant {
                if r.addr.syllable != 0 {
                    self.err_line(
                        b"Not in half-word mode, cannot access syllable 2 data.",
                    );
                }
            } else if r.addr.syllable != addr.syllable {
                self.err_line(
                    b"Cannot TRA, TMI, or TNZ to code in different syllable.",
                );
            }
            let mut v = r.addr.word as i32;
            if r.addr.page == RESIDUAL_SECTOR {
                v |= 0o400; // residual sector bit
            } else if r.addr.page != addr.page {
                self.err_line(b"Operand symbol is in an inaccessible page.");
            }
            ov = v;
        }
        Ok(ov)
    }
}

fn hop_const_of(a: Addr) -> i32 {
    Asm::hop_const(a)
}

/// DATA/CODE operand: sscanf "%o-%o-%o-%o"
fn scan_oct4(f: &[u8]) -> Option<(i32, i32, i32, i32)> {
    let mut parts = [0i32; 4];
    let mut i = 0usize;
    for (n, part) in parts.iter_mut().enumerate() {
        let mut j = i;
        let neg = match f.get(j) {
            Some(b'-') => {
                j += 1;
                true
            }
            Some(b'+') => {
                j += 1;
                false
            }
            _ => false,
        };
        let start = j;
        let mut v: i32 = 0;
        while j < f.len() && f[j] >= b'0' && f[j] <= b'7' {
            v = v.wrapping_mul(8).wrapping_add((f[j] - b'0') as i32);
            j += 1;
        }
        if j == start {
            return None;
        }
        *part = if neg { v.wrapping_neg() } else { v };
        i = j;
        if n < 3 && f.get(i) != Some(&b'-') {
            return None;
        }
        if n < 3 {
            i += 1;
        }
    }
    Some((parts[0], parts[1], parts[2], parts[3]))
}

/// sscanf "%lf" on a field already validated as [-+]?digits[.digits]?
fn scan_ld(f: &[u8]) -> f64 {
    let mut i = 0usize;
    let neg = match f.first() {
        Some(b'+') => {
            i = 1;
            false
        }
        Some(b'-') => {
            i = 1;
            true
        }
        _ => false,
    };
    let mut int_v: f64 = 0.0;
    while i < f.len() && f[i].is_ascii_digit() {
        int_v = int_v * 10.0 + (f[i] - b'0') as f64;
        i += 1;
    }
    let mut frac = 0.0;
    let mut scale = 1.0;
    if f.get(i) == Some(&b'.') {
        i += 1;
        while i < f.len() && f[i].is_ascii_digit() {
            frac = frac * 10.0 + (f[i] - b'0') as f64;
            scale *= 10.0;
            i += 1;
        }
    }
    if i < f.len() {
        panic!("stock UB: %lf on non-numeric field");
    }
    let v = int_v + frac / scale;
    if neg {
        -v
    } else {
        v
    }
}

fn help(a: &mut Asm) {
    a.ef(b"USAGE:\n\tyaASM [OPTIONS] --input=Input.obc >Output.lst\nThe binary (if any) is output to yaASM.bin.\nThe available OPTIONS are:\n--help          Shows this help-menu.\n--hwm           Start assembly in \"half-word\n                mode\". (HALF or NORM directives\n                within the source code itself can\n                change the mode.)\n--code=M-P-S-W  Starting address for instructions.\n                M is the module number (0-7). P is\n                the page number in octal (0-17). S is\n                the syllable number (0,1,2). W is the\n                word number in octal (0-377).  CODE\n                directives embedded within the source\n                code can change this.\n--data=M-P-S-W  Starting address for data. The same\n                interpretations apply as for --code, except\n                that for the OBC S=2 is legal only with\n                --hwm and S=0 is legal only without --hwm,\n                while S=1 is never legal.  DATA directives\n                within the source code can change the data\n                pointer as well.\n");
}

/// sscanf("%d-%d-%d-%d") after the "--code="/"--data=" prefix
fn sscanf_addr4(s: &[u8]) -> Option<(i32, i32, i32, i32)> {
    let mut i = 0usize;
    let mut out = [0i32; 4];
    for (n, v) in out.iter_mut().enumerate() {
        let (d, j) = match scanf_dec(&s[i..]) {
            None => return None,
            Some(d) => {
                let mut j = i;
                if matches!(s.get(j), Some(b'+') | Some(b'-')) {
                    j += 1;
                }
                let ds = j;
                while j < s.len() && s[j].is_ascii_digit() {
                    j += 1;
                }
                if j == ds {
                    return None;
                }
                (d, j)
            }
        };
        *v = d;
        i = j;
        if n < 3 {
            if s.get(i) != Some(&b'-') {
                return None;
            }
            i += 1;
        }
    }
    Some((out[0], out[1], out[2], out[3]))
}

/// stock "Syllable/W/M/P out of range" chain after --code/--data
fn addr_range_check(a: &mut Asm, m: i32, p: i32, s: i32, w: i32) -> bool {
    if m < 0 || m >= MAX_MODULES as i32 {
        a.ef(b"Module number out of range.\n");
        return false;
    }
    if p < 0 || p >= MAX_SECTORS as i32 {
        a.ef(b"Sector number out of range.\n");
        return false;
    }
    if s < 0 || s >= MAX_SYLLABLES as i32 {
        a.ef(b"Syllable number out of range.\n");
        return false;
    }
    if w < 0 || w >= MAX_WORDS as i32 {
        a.ef(b"Word-number out of range.\n");
        return false;
    }
    true
}

/// The stock main(). `args` = argv[1..].
pub fn run(args: &[Vec<u8>]) -> Outcome {
    let mut a = Asm::new();
    let mut retval: i32 = 1;
    let mut input: Option<Vec<u8>> = None;
    let mut bin: Option<Vec<u8>> = None;

    // ---- command line ----
    let mut i = 0usize;
    while i < args.len() {
        let av = args[i].clone();
        if av == b"--help" {
            retval = 0;
            help(&mut a);
            return finish(a, retval, bin);
        } else if av.starts_with(b"--input=") {
            input = Some(av[8..].to_vec());
        } else if av == b"--hwm" {
            a.hwm = true;
        } else if av.starts_with(b"--code=") {
            match sscanf_addr4(&av[7..]) {
                Some((m, p, s, w)) => {
                    a.starting_ip = Addr {
                        module: m as i16,
                        page: p as i16,
                        syllable: s as i16,
                        word: w as i16,
                        half: 0,
                    };
                    if !addr_range_check(&mut a, m, p, s, w) {
                        help(&mut a);
                        return finish(a, retval, bin);
                    }
                }
                None => {
                    unrecognized(&mut a, &av);
                    return finish(a, retval, bin);
                }
            }
        } else if av.starts_with(b"--data=") {
            match sscanf_addr4(&av[7..]) {
                Some((m, p, s, w)) => {
                    a.starting_dp = Addr {
                        module: m as i16,
                        page: p as i16,
                        syllable: s as i16,
                        word: w as i16,
                        half: 0,
                    };
                    if !addr_range_check(&mut a, m, p, s, w) {
                        help(&mut a);
                        return finish(a, retval, bin);
                    }
                }
                None => {
                    unrecognized(&mut a, &av);
                    return finish(a, retval, bin);
                }
            }
        } else {
            unrecognized(&mut a, &av);
            return finish(a, retval, bin);
        }
        i += 1;
    }

    // stock quirk: these tests read the ZERO-INITIALIZED DataPointer, not
    // the parsed one -> --hwm can never pass.
    if a.hwm && a.dp.syllable != 2 {
        a.ef(b"Syllable must be 2 for data in half-word mode.\n");
        help(&mut a);
        return finish(a, retval, bin);
    }
    if !a.hwm && a.dp.syllable != 0 {
        a.ef(b"Syllable must be 0 for data when OBC is not in half-word mode.\n");
        help(&mut a);
        return finish(a, retval, bin);
    }
    let name = match input {
        Some(n) => n,
        None => {
            a.ef(b"No input file specified.\n");
            help(&mut a);
            return finish(a, retval, bin);
        }
    };
    let data = match std::fs::read(OsStr::from_bytes(&name)) {
        Ok(d) => d,
        Err(_) => {
            let mut m = b"Could not open input file ".to_vec();
            m.extend_from_slice(&name);
            m.push(b'\n');
            a.ef(&m);
            help(&mut a);
            return finish(a, retval, bin);
        }
    };
    a.fin = Some((data, 0));
    a.input = InputRef::Arg(name.clone());

    // ---- pass 1: symbols ----
    if a.pass(false) != 0 {
        return finish(a, retval, bin);
    }

    // ---- duplicate check (qsort by name first) ----
    a.symbols.sort_by(|x, y| x.name.cmp(&y.name));
    let mut j = 0usize;
    for k in 1..a.symbols.len() {
        if a.symbols[k - 1].name == a.symbols[k].name {
            j += 1;
            let mut m = b"The symbol ".to_vec();
            m.extend_from_slice(&a.symbols[k].name);
            m.extend_from_slice(
                format!(
                    " had multiple definitions, at line {} and line {}.",
                    a.symbols[k - 1].line, a.symbols[k].line
                )
                .as_bytes(),
            );
            m.extend_from_slice(NL);
            a.pf(&m);
            a.error_count += 1;
        }
    }
    if j != 0 {
        return finish(a, retval, bin);
    }

    // ---- SYN/EQU/HOPC resolution ----
    let mut k: i32 = 1;
    j = 1;
    let mut n: i32 = 1;
    while n != 0 && j != 0 {
        n = 0;
        j = 0;
        for si in 0..a.symbols.len() {
            let t = a.symbols[si].symtype;
            if t != SymType::Syn && t != SymType::Equ && t != SymType::Hopc {
                continue;
            }
            let refname = a.symbols[si].refname.clone();
            let me = a.symbols[si].name.clone();
            let r = match a.find_sym_owned(&refname) {
                Some(r) => r,
                None => {
                    j += 1;
                    let mut m = format!("FYI: On pass {k}, symbol ").into_bytes();
                    m.extend_from_slice(&refname);
                    m.extend_from_slice(b" referenced by symbol ");
                    m.extend_from_slice(&me);
                    m.extend_from_slice(b" not resolved.\n");
                    a.ef(&m);
                    continue;
                }
            };
            if r.symtype == SymType::Syn
                || r.symtype == SymType::Equ
                || r.symtype == SymType::Hopc
            {
                j += 1;
                let mut m = format!("FYI: On pass {k}, symbol ").into_bytes();
                m.extend_from_slice(&refname);
                m.extend_from_slice(b" referenced by symbol ");
                m.extend_from_slice(&me);
                m.extend_from_slice(b" not resolved.\n");
                a.ef(&m);
                continue;
            }
            n = 1;
            match t {
                SymType::Syn => {
                    let s = &mut a.symbols[si];
                    s.addr = r.addr;
                    s.reftype = SymType::Syn;
                    s.symtype = r.symtype;
                    s.value = r.value;
                }
                SymType::Equ => {
                    if r.symtype != SymType::Constant {
                        let mut m = b"EQU for ".to_vec();
                        m.extend_from_slice(&me);
                        m.extend_from_slice(b"->");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b" inappropriate since ");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b" not a constant.\n");
                        a.ef(&m);
                        return finish(a, retval, bin);
                    }
                    let s = &mut a.symbols[si];
                    s.symtype = SymType::Constant;
                    s.reftype = SymType::Equ;
                    s.value = r.value;
                    let (saddr, sval) = (s.addr, s.value);
                    if a.write_binary(SymType::Constant, saddr, sval as u32) > 0 {
                        let mut m = b"Aborting resolution of \"".to_vec();
                        m.extend_from_slice(&me);
                        m.extend_from_slice(b" HOPC ");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b"\".\n");
                        a.ef(&m);
                        return finish(a, retval, bin);
                    }
                }
                SymType::Hopc => {
                    if r.symtype != SymType::Code {
                        let mut m = b"EQU for ".to_vec();
                        m.extend_from_slice(&me);
                        m.extend_from_slice(b"->");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b" inappropriate since ");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b" does not point to code.\n");
                        a.ef(&m);
                        return finish(a, retval, bin);
                    }
                    let s = &mut a.symbols[si];
                    s.symtype = SymType::Constant;
                    s.reftype = SymType::Hopc;
                    s.value = hop_const_of(r.addr);
                    let (saddr, sval) = (s.addr, s.value);
                    if a.write_binary(SymType::Constant, saddr, sval as u32) > 0 {
                        let mut m = b"Aborting resolution of \"".to_vec();
                        m.extend_from_slice(&me);
                        m.extend_from_slice(b" HOPC ");
                        m.extend_from_slice(&refname);
                        m.extend_from_slice(b"\".\n");
                        a.ef(&m);
                        return finish(a, retval, bin);
                    }
                }
                _ => {}
            }
        }
        k += 1;
    }
    a.ef(
        format!(
            "FYI: {} symbol-resolution passes performed, {} symbols remain unresolved.\n",
            k - 1,
            j
        )
        .as_bytes(),
    );
    if j != 0 {
        return finish(a, retval, bin);
    }

    // ---- pass 2: code + listing ----
    if let Some(f) = a.fin.as_mut() {
        f.1 = 0; // rewind(fin)
    }
    if a.pass(true) != 0 {
        return finish(a, retval, bin);
    }

    // ---- alphabetized symbol table ----
    a.pf(NL);
    a.pf(b"ALPHABETIZED SYMBOL TABLE");
    a.pf(NL);
    a.pf(b"-------------------------");
    a.pf(NL);
    for i in 0..a.symbols.len() {
        let sym = a.symbols[i].clone();
        a.pf(&pad(&sym.name, MAX_SYMSIZE));
        a.pf(b" at address ");
        a.addr_print(sym.addr);
        a.pf(b": ");
        a.type_text(&sym);
        a.print_ref(&sym);
        if sym.symtype == SymType::Code && sym.name == b"OBCENTRY" {
            a.obc_entry = sym.addr;
        }
        a.pf(NL);
    }

    // ---- address-ordered symbol table ----
    a.symbols.sort_by(|x, y| {
        x.addr
            .module
            .cmp(&y.addr.module)
            .then(x.addr.page.cmp(&y.addr.page))
            .then(x.addr.syllable.cmp(&y.addr.syllable))
            .then(x.addr.word.cmp(&y.addr.word))
            .then(x.reftype.cmp(&y.reftype))
            .then(x.name.cmp(&y.name))
    });
    a.pf(NL);
    a.pf(b"SYMBOL TABLE, BY ADDRESS");
    a.pf(NL);
    a.pf(b"------------------------");
    a.pf(NL);
    for i in 0..a.symbols.len() {
        let sym = a.symbols[i].clone();
        a.addr_print(sym.addr);
        a.pf(b", ");
        a.pf(&pad(&sym.name, MAX_SYMSIZE));
        a.pf(b": ");
        a.type_text(&sym);
        a.print_ref(&sym);
        a.pf(NL);
    }

    // ---- octal listing ----
    a.pf(NL);
    a.pf(b"OCTAL LISTING (SYL2-SYL1-SYL0)");
    a.pf(NL);
    a.pf(b"------------------------------");
    a.pf(NL);
    let mut jstate = 0i32;
    for m in 0..MAX_MODULES {
        for p in 0..MAX_SECTORS {
            let mut w = 0usize;
            while w < MAX_WORDS {
                if w & 3 == 0 {
                    let mut initialized = false;
                    'chk: for s2 in 0..MAX_SYLLABLES {
                        for k2 in 0..4 {
                            if a.binary[m][p][s2][w + k2] != ILLEGAL_VALUE {
                                initialized = true;
                                break 'chk;
                            }
                        }
                    }
                    if initialized {
                        jstate = 0;
                    } else if jstate != 0 {
                        w += 4; // stock: w += 3; continue (loop++)
                        continue;
                    } else {
                        jstate = 1;
                    }
                    a.pf(&oct(m as u32, 1));
                    a.pf(b"-");
                    a.pf(&oct(p as u32, 2));
                    a.pf(b"-N-");
                    a.pf(&oct(w as u32, 3));
                    a.pf(b":");
                    if jstate != 0 {
                        a.pf(b"  ----------------------------- (uninitialized) ----------------------------");
                        a.pf(NL);
                        w += 4;
                        continue;
                    }
                }
                a.pf(b"  ");
                for s2 in (0..MAX_SYLLABLES).rev() {
                    if s2 != MAX_SYLLABLES - 1 {
                        a.pf(b"-");
                    }
                    let v = a.binary[m][p][s2][w];
                    if v == ILLEGAL_VALUE {
                        a.pf(b"XXXXX");
                    } else {
                        a.pf(&oct(v as u32, 5));
                    }
                }
                if w & 3 == 3 {
                    a.pf(NL);
                }
                w += 1;
            }
        }
    }

    // ---- yaASM.bin ----
    let mut b = Vec::with_capacity(196620);
    for m in 0..MAX_MODULES {
        for p in 0..MAX_SECTORS {
            for s2 in 0..MAX_SYLLABLES {
                for w in 0..MAX_WORDS {
                    b.extend_from_slice(&a.binary[m][p][s2][w].to_le_bytes());
                }
            }
        }
    }
    let e = a.obc_entry;
    let hop: u32 = ((e.word as u32) & 0o777)
        | (((e.page as u32) & 0o17) << 9)
        | (((e.syllable as u32) & 3) << 14)
        | (((e.half as u32) & 1) << 17);
    b.extend_from_slice(&hop.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes()); // Accumulator
    b.extend_from_slice(&0u32.to_le_bytes()); // PqRegister
    bin = Some(b);

    if a.error_count == 0 {
        retval = 0;
    }
    finish(a, retval, bin)
}

fn unrecognized(a: &mut Asm, av: &[u8]) {
    let mut m = b"Unrecognized option: ".to_vec();
    m.extend_from_slice(av);
    m.push(b'\n');
    a.ef(&m);
    help(a);
}

fn finish(mut a: Asm, retval: i32, bin: Option<Vec<u8>>) -> Outcome {
    a.pf(b"\r\n");
    a.pf(a.error_count.to_string().as_bytes());
    a.pf(b" error(s) detected.");
    a.pf(NL);
    Outcome {
        stdout: a.out,
        stderr: a.err,
        bin,
        rc: retval,
    }
}


