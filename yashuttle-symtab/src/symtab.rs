//! Port of stock `symboltable.c` — linker symbol tables (`-lnk101.json`
//! / `.sym.json`), a deterministic loader + lookup/format codecs.
//!
//! `load` takes the path twice-in-one (`&Path`, message text = its
//! display bytes like stock's `%s`) and reports stock stderr diagnostics
//! through a caller-supplied sink instead of writing fd 2 (same pattern
//! as `yashuttle-support::opts`). All other behavior is the stock code,
//! quirks intact — see NOTES.md for the pinned list.

use std::path::Path;

use crate::json::{json_parse, JsonValue};
use crate::strfmt::{as_hex, str_rpad};
use crate::strnum::{d_to_i32, d_to_u32};

#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub address: u32,
    pub name: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub name: Vec<u8>,
    pub address: u32,
    pub size: u32,
    pub module: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reloc {
    pub address: u32,
    pub symbol: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SymType {
    pub kind: Option<Vec<u8>>,
    pub size: i32,
}

pub type Sink<'a> = &'a mut dyn FnMut(&[u8]);

#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    pub has_entry_point: bool,
    pub entry_point: u32,
    pub symbols: Vec<Symbol>,
    /// sorted by address (stable; glibc qsort is empirically stable for
    /// the small fixture arrays — the golden pins tie order)
    pub sections: Vec<Section>,
    pub relocs: Vec<Reloc>,
    pub sym_types: Vec<(Vec<u8>, SymType)>,
    pub loaded: bool,
}

fn read_whole_file(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

fn ends_with_sym_json(path: &Path) -> bool {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    path.as_os_str().as_bytes().ends_with(b".sym.json")
}

impl Default for SymType {
    fn default() -> Self {
        SymType { kind: None, size: -1 }
    }
}

impl SymbolTable {
    pub fn new() -> Self {
        Self::default()
    }

    fn find_section_containing(&self, addr: u32) -> Option<&Section> {
        // stock binary search verbatim: last section with address <= addr
        let mut lo: i64 = 0;
        let mut hi: i64 = self.sections.len() as i64 - 1;
        let mut best: i64 = -1;
        while lo <= hi {
            let mid = (lo + hi) / 2;
            if self.sections[mid as usize].address <= addr {
                best = mid;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        if best < 0 {
            return None;
        }
        let s = &self.sections[best as usize];
        if addr < s.address.wrapping_add(s.size) {
            Some(s)
        } else {
            None
        }
    }

    fn load_symtypes(&mut self, sym_path: &Path, verbose: bool, diag: Sink) {
        use std::os::unix::ffi::OsStrExt;
        let types_path: std::path::PathBuf = if ends_with_sym_json(sym_path) {
            let b = sym_path.as_os_str().as_bytes();
            let mut v = b[..b.len() - b".sym.json".len()].to_vec();
            v.extend_from_slice(b".symtypes.json");
            std::path::PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(v))
        } else {
            sym_path.to_path_buf()
        };
        if let Some(text) = read_whole_file(&types_path) {
            if let Some(root) = json_parse(&text) {
                if let JsonValue::Obj(members) = &root {
                    for (key, val) in members {
                        let kind = val
                            .obj_get(b"type")
                            .and_then(|t| match t {
                                JsonValue::Str(s) => Some(s.clone()),
                                _ => None,
                            });
                        let size = d_to_i32(val.obj_get(b"size").map(|v| v.as_number(-1.0)).unwrap_or(-1.0));
                        self.sym_types.push((key.clone(), SymType { kind, size }));
                    }
                    if verbose {
                        let tp = types_path.to_string_lossy().into_owned().into_bytes();
                        let mut msg = b"SymbolTable: Loaded symtypes from ".to_vec();
                        msg.extend_from_slice(&tp);
                        msg.extend_from_slice(format!(" ({} entries)\n", self.sym_types.len()).as_bytes());
                        diag(&msg);
                    }
                }
            }
        }
        // `@symTypes['IOBUF'] ?= { type: 'ascii', size: 43 }` — always ensured
        if !self.sym_types.iter().any(|(n, _)| n == b"IOBUF") {
            self.sym_types.push((
                b"IOBUF".to_vec(),
                SymType { kind: Some(b"ascii".to_vec()), size: 43 },
            ));
        }
    }

    /// Stock `symtable_load`. Returns whether a numeric `entryPoint` was
    /// present (stock's return value); `ep_out` set only then, matching
    /// C's out-param contract. Diagnostics go to `diag` (stock stderr).
    pub fn load(&mut self, path: &Path, verbose: bool, ep_out: &mut Option<u32>, diag: Sink) -> bool {
        let text = match read_whole_file(path) {
            Some(t) => t,
            None => {
                let mut msg = b"SymbolTable: Could not load symbols: ENOENT: no such file or directory, open '".to_vec();
                msg.extend_from_slice(path.to_string_lossy().as_bytes());
                msg.push(b'\'');
                msg.push(b'\n');
                diag(&msg);
                return false;
            }
        };
        let root = match json_parse(&text) {
            Some(r) => r,
            None => {
                diag(b"SymbolTable: Could not load symbols: Unexpected token in JSON\n");
                return false;
            }
        };

        if let Some(sections) = root.obj_get(b"sections") {
            let n = sections.arr_count();
            if n > 0 {
                for i in 0..n as usize {
                    let s = sections.arr_get(i).unwrap();
                    let name = s.obj_get(b"name").map(|v| v.as_string(b"").to_vec()).unwrap_or_default();
                    let address = d_to_u32(s.obj_get(b"address").map(|v| v.as_number(0.0)).unwrap_or(0.0));
                    let size = d_to_u32(s.obj_get(b"size").map(|v| v.as_number(0.0)).unwrap_or(0.0));
                    let module = s.obj_get(b"module").map(|v| v.as_string(b"").to_vec()).unwrap_or_default();
                    self.sections.push(Section { name, address, size, module });
                }
                self.sections.sort_by_key(|s| s.address);
            }
        }
        if let Some(symbols) = root.obj_get(b"symbols") {
            let n = symbols.arr_count();
            if n > 0 {
                for i in 0..n as usize {
                    let s = symbols.arr_get(i).unwrap();
                    let address = d_to_u32(s.obj_get(b"address").map(|v| v.as_number(0.0)).unwrap_or(0.0));
                    let name = s.obj_get(b"name").map(|v| v.as_string(b"").to_vec()).unwrap_or_default();
                    self.symbols.push(Symbol { address, name });
                }
            }
        }
        if let Some(relocs) = root.obj_get(b"relocations") {
            let n = relocs.arr_count();
            if n > 0 {
                for i in 0..n as usize {
                    let r = relocs.arr_get(i).unwrap();
                    let address = d_to_u32(r.obj_get(b"address").map(|v| v.as_number(0.0)).unwrap_or(0.0));
                    let symbol = r.obj_get(b"symbol").map(|v| v.as_string(b"").to_vec()).unwrap_or_default();
                    self.relocs.push(Reloc { address, symbol });
                }
            }
        }

        self.load_symtypes(path, verbose, diag);

        if verbose {
            let mut msg = format!(
                "SymbolTable: Loaded {} symbols, {} sections from ",
                self.symbols.len(),
                self.sections.len()
            )
            .into_bytes();
            msg.extend_from_slice(path.to_string_lossy().as_bytes());
            msg.push(b'\n');
            diag(&msg);
        }

        let ep = root.obj_get(b"entryPoint");
        let has_ep = !JsonValue::is_null_or_missing(ep) && matches!(ep, Some(JsonValue::Number(_)));
        if has_ep {
            self.entry_point = d_to_u32(ep.unwrap().as_number(0.0));
            self.has_entry_point = true;
            *ep_out = Some(self.entry_point);
        }
        self.loaded = true;
        has_ep
    }

    /// first symbol at addr, or None
    pub fn get_label_at(&self, addr: u32) -> Option<&Symbol> {
        self.symbols.iter().find(|s| s.address == addr)
    }
    pub fn get_section_at(&self, addr: u32) -> Option<&[u8]> {
        self.find_section_containing(addr).map(|s| s.name.as_slice())
    }
    pub fn get_module_at(&self, addr: u32) -> Option<&[u8]> {
        self.find_section_containing(addr).map(|s| s.module.as_slice())
    }
    pub fn get_reloc_at(&self, instr_addr: u32, instr_len: i32) -> Option<&[u8]> {
        for i in 0..instr_len {
            let addr = instr_addr.wrapping_add(i as u32);
            for r in self.relocs.iter().rev() {
                if r.address == addr {
                    return Some(&r.symbol);
                }
            }
        }
        None
    }

    /// "NNNNNNNN+HHHHH" / "        +     " (always ≤ 17 bytes, so no
    /// out_size param — every stock caller buffer is >= 32)
    pub fn format_csect(&self, addr: u32) -> Vec<u8> {
        match self.find_section_containing(addr) {
            Some(s) => {
                let offset = addr - s.address;
                let mut name = s.name.clone();
                name.truncate(8); // %-8.8s
                while name.len() < 8 {
                    name.push(b' ');
                }
                let mut out = name;
                out.extend_from_slice(format!("+{offset:05x}").as_bytes());
                out
            }
            None => b"        +     ".to_vec(),
        }
    }

    /// BatchRunner#formatSectionOffset flavor (uppercase name, 4 hex,
    /// "" when no symbols loaded at all).
    pub fn format_section_offset(&self, addr: u32) -> Vec<u8> {
        if !self.loaded {
            return Vec::new();
        }
        match self.find_section_containing(addr) {
            Some(s) => {
                let offset = addr - s.address;
                let upper: Vec<u8> = s.name.iter().take(8).map(|c| c.to_ascii_uppercase()).collect();
                let padded = str_rpad(&upper, b" ", 8, 9);
                let hex = as_hex(offset as i64, 4, 16);
                let mut out = padded;
                out.push(b'+');
                out.extend_from_slice(&hex);
                out
            }
            None => b"        +    ".to_vec(),
        }
    }

    pub fn get_symtype(&self, name: &[u8]) -> Option<&SymType> {
        self.sym_types.iter().find(|(n, _)| n == name).map(|(_, t)| t)
    }

    /// Symbol display size in halfwords (stock get_symbol_size).
    pub fn get_symbol_size(&self, sym: &Symbol, display_type: Option<&[u8]>, display_size: i32) -> i32 {
        if display_size > 1 {
            return display_size;
        }
        if let Some(dt) = display_type {
            if dt == b"fw" || dt == b"int32" || dt == b"float" {
                return 2;
            }
            if dt == b"dfloat" {
                return 4;
            }
            if dt == b"ebcdic" || dt == b"ascii" {
                return display_size;
            }
        }
        if let Some(s) = self.find_section_containing(sym.address) {
            let section_end = s.address.wrapping_add(s.size);
            let mut next_addr = section_end;
            for other in &self.symbols {
                let oa = other.address;
                if oa > sym.address && oa < next_addr {
                    next_addr = oa;
                }
            }
            let diff = next_addr.wrapping_sub(sym.address) as i32;
            return if diff > 1 { diff } else { 1 };
        }
        1
    }
}
