//! Rust port of stock `yaAGS/symbol_table.c` (+ the `NormalizeSourceName`
//! path joiner and the `nbfgets` source-file list).  Differential oracle:
//! `oracle/symtab_probe.c` links the stock TUs verbatim;
//! `tests/symtab_diff.rs` compares full stdout on `fixtures/syn/syn.symtab`.
//!
//! Byte-layout pinned by the stock probe's `Layout()` line:
//! `SymbolFile_t`=1032 (SourcePath@0, NumberSymbols@1024, NumberLines@1028),
//! `Symbol_t`=292 (Namespace@0, Name@1..11, Value: Address_t@12
//! {bits@12, Value@16, Syllable@20}, Type@24, FileName@28..284,
//! LineNumber@288), `SymbolLine_t`=272 (CodeAddress@0..11, FileName@12..267,
//! LineNumber@268).  Little-endian throughout (stock `LittleEndian32`
//! is a no-op on x86; files are defined little-endian).
//!
//! Deviations from stock (documented, see NOTES.md):
//! - Short/truncated record reads: stock leaves `calloc`/`malloc` garbage
//!   into the tables (UB).  We zero-fill instead.  Fixtures are complete.
//! - `regcomp(REG_ICASE|REG_NOSUB|REG_EXTENDED)` is approximated by the
//!   `regex` crate with `case_insensitive(true)`; the differential pattern
//!   set is restricted to constructs with identical semantics in both.

use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;

pub const MAX_NUM_FILES: usize = 128;
pub const MAX_LIST_LENGTH: i32 = 10;
pub const MAX_SYM_DUMP: usize = 300;
pub const MAX_FILE_DUMP: usize = 100;

const SYMBOL_REGISTER: i32 = 1;
const SYMBOL_LABEL: i32 = 2;
const SYMBOL_VARIABLE: i32 = 4;
#[allow(dead_code)]
const SYMBOL_CONSTANT: i32 = 8;

const SF_SIZE: usize = 1032;
const SYM_SIZE: usize = 292;
const LINE_SIZE: usize = 272;

#[derive(Clone, Default)]
pub struct Address {
    pub invalid: bool,
    pub constant: bool,
    pub address: bool,
    pub sreg: u32,
    pub value: i32,
}

fn parse_addr(b: &[u8]) -> Address {
    let bits = i32::from_le_bytes(b[0..4].try_into().unwrap());
    let value = i32::from_le_bytes(b[4..8].try_into().unwrap());
    Address {
        invalid: bits & 1 != 0,
        constant: bits & 2 != 0,
        address: bits & 4 != 0,
        sreg: ((bits >> 3) & 0o7777) as u32,
        value,
    }
}

#[derive(Clone)]
pub struct Symbol {
    pub name: Vec<u8>,
    pub value: Address,
    pub stype: i32,
    pub file_name: Vec<u8>,
    pub line_number: u32,
}

#[derive(Clone)]
pub struct SymbolLine {
    pub code_address: Address,
    pub file_name: Vec<u8>,
    pub line_number: u32,
}

fn cstr(b: &[u8]) -> Vec<u8> {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    b[..n].to_vec()
}

fn strcmp(a: &[u8], b: &[u8]) -> i32 {
    // C strcmp on unsigned bytes, NUL-terminated (cstr() already stripped).
    a.cmp(b) as i32
}

/// C printf("%o")/("%04o") on a non-negative int, plus the AGS AddressPrint.
fn oct(v: u32, width: usize) -> String {
    if width == 0 {
        format!("{:o}", v)
    } else {
        format!("{:0width$o}", v, width = width)
    }
}

fn address_print_ags(a: &Address) -> String {
    // stock AddressPrintAGS: every arm pads to 10 columns.
    if a.invalid {
        "   ????  ".to_string()
    } else if a.constant {
        format!("   {}  ", oct((a.value as u32) & 0o7777, 4))
    } else if a.address {
        format!("   {}  ", oct(a.sreg & 0o7777, 4))
    } else {
        "int-err  ".to_string()
    }
}

fn type_string(t: i32) -> &'static str {
    match t {
        SYMBOL_REGISTER => "REGISTER",
        SYMBOL_LABEL => "LABEL",
        SYMBOL_VARIABLE => "VARIABLE",
        SYMBOL_CONSTANT => "CONSTANT",
        _ => "",
    }
}

/// NormalizeSourceName(Directory, Filename) from yaAGC.
fn normalize_source_name(dir: &[u8], file: &[u8]) -> Vec<u8> {
    let mut v = dir.to_vec();
    if !dir.is_empty() {
        v.push(b'/');
    }
    v.extend_from_slice(file);
    v
}

pub struct Symtab {
    pub symbols: Vec<Symbol>,
    pub lines: Vec<SymbolLine>,
    pub source_files: Vec<Vec<u8>>, // sorted unique
    pub source_path: Vec<u8>,
    cur_fp: Option<BufReader<File>>,
    pub cur_file: Vec<u8>,
    pub cur_line_number: i32,
    pub cur_path: Vec<u8>,
}

impl Default for Symtab {
    fn default() -> Self {
        Self::new()
    }
}

impl Symtab {
    pub fn new() -> Self {
        Symtab {
            symbols: Vec::new(),
            lines: Vec::new(),
            source_files: Vec::new(),
            source_path: Vec::new(),
            cur_fp: None,
            cur_file: Vec::new(),
            cur_line_number: -1,
            cur_path: Vec::new(),
        }
    }

    /// stock ReadSymbolTable(); 0 ok, 1 fail (message printed to `out`).
    pub fn read(&mut self, fname: &str, out: &mut impl std::io::Write) -> i32 {
        let Ok(data) = std::fs::read(fname) else {
            let _ = writeln!(out, "Cannot open symbol table file: {}", fname);
            return 1;
        };
        // header
        let mut hdr = [0u8; SF_SIZE];
        let n = data.len().min(SF_SIZE);
        hdr[..n].copy_from_slice(&data[..n]);
        let (number_symbols, number_lines) = if n == SF_SIZE {
            (
                i32::from_le_bytes(hdr[1024..1028].try_into().unwrap()),
                i32::from_le_bytes(hdr[1028..1032].try_into().unwrap()),
            )
        } else {
            (0, 0)
        };
        // source path override: symtab dir (up to last '/' or '\\')
        let mut sp = fname.as_bytes().to_vec();
        if let Some(i) = sp.iter().rposition(|&c| c == b'/' || c == b'\\') {
            sp.truncate(i);
        }
        self.source_path = sp;

        self.symbols = (0..number_symbols.max(0))
            .map(|i| {
                let o = SF_SIZE + i as usize * SYM_SIZE;
                let mut e = [0u8; SYM_SIZE];
                if o + SYM_SIZE <= data.len() {
                    e.copy_from_slice(&data[o..o + SYM_SIZE]);
                } else if o < data.len() {
                    let k = data.len() - o;
                    e[..k].copy_from_slice(&data[o..]);
                }
                Symbol {
                    name: cstr(&e[1..12]),
                    value: parse_addr(&e[12..24]),
                    stype: i32::from_le_bytes(e[24..28].try_into().unwrap()),
                    file_name: cstr(&e[28..285]),
                    line_number: u32::from_le_bytes(e[288..292].try_into().unwrap()),
                }
            })
            .collect();
        self.lines = (0..number_lines.max(0))
            .map(|i| {
                let o = SF_SIZE + number_symbols.max(0) as usize * SYM_SIZE
                    + i as usize * LINE_SIZE;
                let mut e = [0u8; LINE_SIZE];
                if o + LINE_SIZE <= data.len() {
                    e.copy_from_slice(&data[o..o + LINE_SIZE]);
                } else if o < data.len() {
                    let k = data.len() - o;
                    e[..k].copy_from_slice(&data[o..]);
                }
                SymbolLine {
                    code_address: parse_addr(&e[0..12]),
                    file_name: cstr(&e[12..268]),
                    line_number: u32::from_le_bytes(e[268..272].try_into().unwrap()),
                }
            })
            .collect();
        self.create_file_list(out);
        0
    }

    /// stock ResetSymbolTable() (file list + tables dropped).
    pub fn reset(&mut self) {
        self.symbols.clear();
        self.lines.clear();
        self.source_files.clear();
        self.cur_fp = None;
        self.cur_file.clear();
        self.cur_line_number = -1;
    }

    fn create_file_list(&mut self, out: &mut impl std::io::Write) {
        let mut files: Vec<Vec<u8>> = Vec::new();
        for l in &self.lines {
            if !files.iter().any(|f| *f == l.file_name) {
                if files.len() >= MAX_NUM_FILES {
                    let _ = writeln!(out, "Out of memory in source file list");
                    break;
                }
                files.push(l.file_name.clone());
            }
        }
        files.sort();
        self.source_files = files;
    }

    /// stock ResolveSymbol(): glibc bsearch loop (mid = lo + size/2,
    /// lo = mid+1 on less) restricted to name comparison; hit entry is
    /// engine-independent for unique keys in sorted order.
    pub fn resolve_symbol(&self, name: &str, typemask: i32) -> Option<&Symbol> {
        let key = name.as_bytes();
        let mut tbl = &self.symbols[..];
        while !tbl.is_empty() {
            let half = tbl.len() / 2;
            let mid = half;
            let cmp = strcmp(&tbl[mid].name, key);
            if cmp == 0 {
                return if tbl[mid].stype & typemask != 0 {
                    Some(&tbl[mid])
                } else {
                    None
                };
            }
            if cmp < 0 {
                tbl = &tbl[mid + 1..];
            } else {
                tbl = &tbl[..mid];
            }
        }
        None
    }

    /// stock WhatIsSymbol(_, ARCH_AGS).
    pub fn what_is_symbol(&self, name: &str, out: &mut impl std::io::Write) {
        match self.resolve_symbol(name, SYMBOL_REGISTER | SYMBOL_LABEL | SYMBOL_VARIABLE | SYMBOL_CONSTANT) {
            Some(f) => {
                let a = address_print_ags(&f.value);
                let _ = writeln!(
                    out,
                    "{:>12}\t{:>10}\t{:>10}\t{}:{}",
                    String::from_utf8_lossy(&f.name),
                    a,
                    type_string(f.stype),
                    String::from_utf8_lossy(&f.file_name),
                    f.line_number as i32
                );
            }
            None => {
                let _ = writeln!(out, "Symbol {} not found in symbol table", name);
            }
        }
    }

    /// stock DumpSymbols(Pattern, ARCH_AGS): REG_ICASE|REG_EXTENDED|NOSUB.
    pub fn dump_symbols(&self, pattern: &str, out: &mut impl std::io::Write) {
        let re = match regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
        {
            Ok(r) => r,
            Err(_) => {
                let _ = writeln!(out, "Illegal regular-expression.");
                return;
            }
        };
        let _ = write!(out, "There are {} symbols in the symbol table\n", self.symbols.len());
        let _ = write!(
            out,
            "{:>6}\t{:>12}\t{:>9}\t{:>8}\t{}\n",
            "NUM", "NAME", "ADDRESS  ", "TYPE", "FILE:LINE #"
        );
        let _ = write!(out, "{}\n", "-".repeat(64));
        let mut count = 0usize;
        for (i, s) in self.symbols.iter().enumerate() {
            if !re.is_match(&String::from_utf8_lossy(&s.name)) {
                continue;
            }
            if count >= MAX_SYM_DUMP {
                let _ = writeln!(out, "... Dump truncated at {} symbols ...", MAX_SYM_DUMP);
                break;
            }
            let a = address_print_ags(&s.value);
            let _ = writeln!(
                out,
                "{:>6}\t{:>12}\t{:>9}\t{:>8}\t{}:{}",
                i,
                String::from_utf8_lossy(&s.name),
                a,
                type_string(s.stype),
                String::from_utf8_lossy(&s.file_name),
                s.line_number as i32
            );
            count += 1;
        }
        let _ = write!(out, "\n");
    }

    /// stock DumpFiles(Pattern).
    pub fn dump_files(&self, pattern: &str, out: &mut impl std::io::Write) {
        let re = match regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
        {
            Ok(r) => r,
            Err(_) => {
                let _ = writeln!(out, "Illegal regular-expression.");
                return;
            }
        };
        let mut count = 0usize;
        for f in &self.source_files {
            if !re.is_match(&String::from_utf8_lossy(f)) {
                continue;
            }
            if count >= MAX_FILE_DUMP {
                let _ = writeln!(out, "... Dump truncated at {} files ...", MAX_FILE_DUMP);
                break;
            }
            let _ = writeln!(out, "{}", String::from_utf8_lossy(f));
            count += 1;
        }
    }

    /// stock ResolveLineAGS(): bsearch by CodeAddress.SReg only.
    pub fn resolve_line_ags(&self, address12: i32) -> Option<&SymbolLine> {
        let key = (address12 as u32) & 0o7777;
        let mut tbl = &self.lines[..];
        while !tbl.is_empty() {
            let mid = tbl.len() / 2;
            let a = tbl[mid].code_address.sreg & 0o7777;
            if a == key {
                return Some(&tbl[mid]);
            }
            if a < key {
                tbl = &tbl[mid + 1..];
            } else {
                tbl = &tbl[..mid];
            }
        }
        None
    }

    // ------------------------------------------------------------------
    // source listing tier (OpenSourceFile/Position/Skip/Display + List*)
    // ------------------------------------------------------------------

    /// stock OpenSourceFile(); 0 ok, 1 fail.
    fn open_source_file(&mut self, file_name: &[u8], out: &mut impl std::io::Write) -> i32 {
        if self.cur_fp.is_some() {
            self.cur_fp = None;
            self.cur_line_number = -1;
        }
        let path = normalize_source_name(&self.source_path, file_name);
        let Ok(f) = File::open(std::path::Path::new(std::ffi::OsStr::from_bytes(&path))) else {
            let _ = writeln!(out, "Cannot open source: {}", String::from_utf8_lossy(&path));
            self.cur_path.clear();
            return 1;
        };
        self.cur_fp = Some(BufReader::new(f));
        // strip dir from the printed path (last '/', ':' or '\\')
        let mut p = path.clone();
        if let Some(i) = p.iter().rposition(|&c| c == b'/' || c == b':' || c == b'\\') {
            if i + 1 < p.len() {
                p = p[i + 1..].to_vec();
            } else {
                p.clear();
            }
        }
        self.cur_path = p;
        self.cur_file = file_name.to_vec();
        0
    }

    fn position_file_pointer(&mut self, line_number: i32) {
        if let Some(r) = &mut self.cur_fp {
            let _ = r.seek(std::io::SeekFrom::Start(0));
            let mut buf = Vec::new();
            for _ in 1..line_number {
                buf.clear();
                let _ = r.read_until(b'\n', &mut buf); // EOF keeps returning 0 bytes, like stock fgets
            }
        }
    }

    fn skip_file_pointer(&mut self, number_lines: i32) {
        if let Some(r) = &mut self.cur_fp {
            let mut buf = Vec::new();
            for _ in 0..number_lines {
                buf.clear();
                let _ = r.read_until(b'\n', &mut buf);
            }
        }
    }

    fn display_source(&mut self, number_lines: i32, address_field: Option<&str>, out: &mut impl std::io::Write) {
        for _ in 0..number_lines {
            let mut buf = Vec::new();
            if let Some(r) = &mut self.cur_fp {
                let _ = r.read_until(b'\n', &mut buf);
            }
            if !buf.is_empty() {
                let line = String::from_utf8_lossy(&buf).into_owned();
                match address_field {
                    None => {
                        let _ = write!(out, "{}\t{}", self.cur_line_number, line);
                    }
                    Some(af) => {
                        let _ = write!(out, "{}{}", af, line);
                    }
                }
                self.cur_line_number += 1;
            } else {
                let _ = writeln!(
                    out,
                    "<End of File: {}>",
                    String::from_utf8_lossy(&self.cur_file)
                );
                break;
            }
        }
    }

    fn backup_line_number(line_number: i32, amount: i32) -> i32 {
        (line_number - amount).max(1)
    }

    /// stock ListSource(SourceFile, LineNumber).
    pub fn list_source(&mut self, file: Option<&str>, line_number: i32, out: &mut impl std::io::Write) {
        let fbytes = file.map(|s| s.as_bytes().to_vec());
        if fbytes.is_none() && self.cur_fp.is_none() {
            let _ = write!(out, "No current source file.\n");
        } else if fbytes.is_none() && line_number != -1 {
            let _ = writeln!(out, "Source file = {}", String::from_utf8_lossy(&self.cur_path));
            self.cur_line_number = Self::backup_line_number(line_number, 5);
            self.position_file_pointer(self.cur_line_number);
            self.display_source(MAX_LIST_LENGTH, None, out);
        } else if fbytes.is_none() && line_number == -1 {
            let _ = writeln!(out, "Source file = {}", String::from_utf8_lossy(&self.cur_path));
            self.display_source(MAX_LIST_LENGTH, None, out);
        } else if self.open_source_file(&fbytes.unwrap(), out) == 0 {
            let _ = writeln!(out, "Source file = {}", String::from_utf8_lossy(&self.cur_path));
            self.cur_line_number = Self::backup_line_number(line_number, 5);
            self.position_file_pointer(self.cur_line_number);
            self.display_source(MAX_LIST_LENGTH, None, out);
        }
    }

    /// stock ListBackupSource().
    pub fn list_backup_source(&mut self, out: &mut impl std::io::Write) {
        if self.cur_fp.is_none() {
            let _ = write!(out, "No current source file.\n");
        } else {
            let _ = writeln!(out, "Source file = {}", String::from_utf8_lossy(&self.cur_path));
            self.cur_line_number =
                Self::backup_line_number(self.cur_line_number, 2 * MAX_LIST_LENGTH);
            self.position_file_pointer(self.cur_line_number);
            self.display_source(MAX_LIST_LENGTH, None, out);
        }
    }

    /// stock ListSourceRange().
    pub fn list_source_range(&mut self, from: i32, to: i32, out: &mut impl std::io::Write) {
        if self.cur_fp.is_none() {
            let _ = write!(out, "No current source file.\n");
        } else if from < 1 || to < 1 || from > to {
            let _ = write!(out, "Invalid line number ranges given.\n");
        } else {
            let _ = writeln!(out, "Source file = {}", String::from_utf8_lossy(&self.cur_path));
            self.cur_line_number = from;
            self.position_file_pointer(from);
            self.display_source(to - from + 1, None, out);
        }
    }

    /// stock ListSourceLine(); Contents = 16-col address field.
    pub fn list_source_line(&mut self, file: &str, line_number: i32, contents: &str, out: &mut impl std::io::Write) -> i32 {
        if self.cur_fp.is_some() && self.cur_file == file.as_bytes() && self.cur_line_number <= line_number {
            self.skip_file_pointer(line_number - self.cur_line_number);
            self.cur_line_number = line_number;
            let _ = writeln!(
                out,
                "Source file = {}:{}",
                String::from_utf8_lossy(&self.cur_path),
                self.cur_line_number
            );
            self.display_source(1, Some(contents), out);
        } else if self.open_source_file(file.as_bytes(), out) == 0 {
            self.cur_line_number = line_number;
            self.position_file_pointer(line_number);
            let _ = writeln!(
                out,
                "Source file = {}:{}",
                String::from_utf8_lossy(&self.cur_path),
                self.cur_line_number
            );
            self.display_source(1, Some(contents), out);
        } else {
            let _ = writeln!(out, "Cannot find source file: {}", file);
            return 1;
        }
        0
    }

    /// stock ResolveLineNumber(); needs a current open file.
    pub fn resolve_line_number(&mut self, line_number: i32, out: &mut impl std::io::Write) -> Option<&SymbolLine> {
        if self.cur_fp.is_none() {
            let _ = write!(out, "There is no current source file.\n");
            return None;
        }
        // stock returns a raw pointer into LineTable; we must not borrow
        // `self` while writing, so clone-then-return semantics via scan.
        let idx = self.lines.iter().position(|l| {
            l.file_name == self.cur_file && l.line_number as i32 == line_number
        });
        idx.map(|i| &self.lines[i])
    }
}
