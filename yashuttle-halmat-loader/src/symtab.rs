//! Stock symtab.c: parse of the compiler-produced COMMON*.out tab-
//! separated symbol-table text report, incl. the post-read MATRIX/
//! VECTOR/ARRAY/MAJ_STRUC shape-resolution pass.

pub const HALMAT_SYM_FLAG_EXTERNAL: u32 = 0x0010_0000;
pub const HALMAT_SYM_FLAG_EXCLUSIVE: u32 = 0x0008_0000;
pub const HALMAT_SYM_FLAG_AUTOMATIC: u32 = 0x0000_0100;
pub const HALMAT_SYM_FLAG_SINGLE: u32 = 0x0080_0000;
pub const HALMAT_SYM_FLAG_DOUBLE: u32 = 0x0040_0000;

pub const HALMAT_SYM_MAX_ARRAY_DIMS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SymShape {
    #[default]
    None,
    Matrix,
    Vector,
    Array,
}

#[derive(Clone, Debug)]
pub struct SymtabEntry {
    /// SYT slot within its own unit
    pub index: usize,
    /// may be empty ("") for anonymous/reserved slots
    pub name: Vec<u8>,
    pub flags: u32,
    /// raw SYM_TYPE (0 if not present/parsed)
    pub hal_class: u8,
    pub shape: SymShape,
    /// MATRIX: rows x cols. VECTOR: cols = dimension.
    pub rows: i32,
    pub cols: i32,
    /// ARRAY: each dimension's bound (sign-extended 16-bit; negative =
    /// assumed-size marker), in order
    pub array_dims: [i32; HALMAT_SYM_MAX_ARRAY_DIMS],
    pub array_dim_count: i32,
    /// declared per-element width for BIT(n)/CHARACTER(n) symbols, 0 else
    pub bit_width: i32,
    /// MAJ_STRUC only: declared copy count for Q-STRUCTURE(n)
    pub struct_copies: i32,
    /// MAJ_STRUC instance only: SYT index of the template, -1 if unknown
    pub struct_template_syt: i32,
    /// MAJ_STRUC template only: SYT index of first field, -1 if none
    pub struct_first_field: i32,
    /// structure-field entry only: SYT index of next field, -1 if last
    pub struct_next_field: i32,
    /// raw SYM_PTR field (meaning depends on hal_class; see symtab.h)
    pub sym_ptr: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Symtab {
    pub entries: Vec<SymtabEntry>,
}

/// Stock C strtoul: leading blanks + optional sign, greedy digit run in
/// `base`, wrapping 64-bit accumulate, 0 if no digits.
fn strtoul(s: &[u8], base: u32) -> u64 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (s[i] >= 0x09 && s[i] <= 0x0d)) {
        i += 1;
    }
    let neg = if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        let n = s[i] == b'-';
        i += 1;
        n
    } else {
        false
    };
    let mut acc: u64 = 0;
    let mut any = false;
    while i < s.len() {
        let d = (s[i] as char).to_digit(base);
        match d {
            Some(d) => {
                acc = acc.wrapping_mul(base as u64).wrapping_add(d as u64);
                any = true;
                i += 1;
            }
            None => break,
        }
    }
    let _ = any;
    if neg {
        acc.wrapping_neg()
    } else {
        acc
    }
}

/// Stock dup_unquoted: strip one layer of surrounding single quotes.
fn dup_unquoted(s: &[u8]) -> Vec<u8> {
    if s.len() >= 2 && s[0] == b'\'' && s[s.len() - 1] == b'\'' {
        s[1..s.len() - 1].to_vec()
    } else {
        s.to_vec()
    }
}

/// Stock split_tabs: up to 8 tab-separated fields — at most 7 splits, so
/// an 8th "field" runs to end of line with its tabs intact (stock stops
/// writing NULs once fields[] is full).
fn split_tabs(line: &[u8]) -> Vec<&[u8]> {
    let mut fields = Vec::new();
    let mut start = 0usize;
    for (i, &b) in line.iter().enumerate() {
        if fields.len() == 7 {
            break;
        }
        if b == b'\t' {
            fields.push(&line[start..i]);
            start = i + 1;
        }
    }
    fields.push(&line[start..]);
    fields
}

#[derive(Default, Clone, Copy)]
struct RawShape {
    sym_type: u32,
    sym_length: u32,
    sym_array: u32,
    sym_ptr: u32,
    sym_link1: u32,
    sym_link2: u32,
}

struct ParseState {
    entries: Vec<SymtabEntry>,
    raw: Vec<RawShape>,
    have_current: bool,
    current_index: usize,
    current_name: Option<Vec<u8>>,
    current_flags: u32,
    current_raw: RawShape,
    extarray: Vec<u32>,
    /// stock extarray_count: highest written index + 1 (NOT the capacity)
    ext_count: usize,
}

impl Default for ParseState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            raw: Vec::new(),
            have_current: false,
            current_index: 0,
            current_name: None,
            current_flags: 0,
            current_raw: RawShape::default(),
            extarray: Vec::new(),
            ext_count: 0,
        }
    }
}

impl ParseState {
    fn flush_current(&mut self) {
        if !self.have_current {
            return;
        }
        self.entries.push(SymtabEntry {
            index: self.current_index,
            name: self.current_name.take().unwrap_or_default(),
            flags: self.current_flags,
            hal_class: 0,
            shape: SymShape::None,
            rows: 0,
            cols: 0,
            array_dims: [0; HALMAT_SYM_MAX_ARRAY_DIMS],
            array_dim_count: 0,
            bit_width: 0,
            struct_copies: 0,
            struct_template_syt: 0,
            struct_first_field: 0,
            struct_next_field: 0,
            sym_ptr: 0,
        });
        self.raw.push(self.current_raw);
    }

    fn process_line(&mut self, raw_line: &[u8]) {
        // strip trailing \n/\r like stock
        let mut line = raw_line;
        while matches!(line.last(), Some(b'\n') | Some(b'\r')) {
            line = &line[..line.len() - 1];
        }
        if line.is_empty() {
            return;
        }
        let fields = split_tabs(line);
        if fields.len() < 2 {
            return;
        }

        if fields[0] == b"/" && fields[1] == b"SYMuTAB" {
            self.flush_current();
            self.have_current = true;
            self.current_index =
                if fields.len() >= 3 { strtoul(fields[2], 10) as usize } else { 0 };
            self.current_name = None;
            self.current_flags = 0;
            self.current_raw = RawShape::default();
        } else if fields[0] == b"." && fields.len() >= 5 {
            let val16 = || strtoul(fields[4], 16) as u32;
            match &fields[1][..] {
                b"SYM_NAME" => self.current_name = Some(dup_unquoted(fields[4])),
                b"SYM_FLAGS" => self.current_flags = val16(),
                b"SYM_TYPE" => self.current_raw.sym_type = val16(),
                b"SYM_LENGTH" => self.current_raw.sym_length = val16(),
                b"SYM_ARRAY" => self.current_raw.sym_array = val16(),
                b"SYM_PTR" => self.current_raw.sym_ptr = val16(),
                b"SYM_LINK1" => self.current_raw.sym_link1 = val16(),
                b"SYM_LINK2" => self.current_raw.sym_link2 = val16(),
                _ => {}
            }
        } else if fields[0] == b"+"
            && fields.len() >= 5
            && fields[1] == b"EXTuARRAY"
        {
            let idx = strtoul(fields[2], 10) as usize;
            if idx >= self.extarray.len() {
                self.extarray.resize(idx + 64, 0);
            }
            self.extarray[idx] = strtoul(fields[4], 16) as u32;
            if idx + 1 > self.ext_count {
                self.ext_count = idx + 1;
            }
        }
    }

    /// Stock symtab_finalize: flush + shape resolution over the whole file
    /// (EXTuARRAY tables appear after the SYMuTAB blocks referencing them).
    fn finalize(mut self) -> Symtab {
        self.flush_current();
        let extarray_count = self.ext_count;
        for (i, e) in self.entries.iter_mut().enumerate() {
            let r = self.raw[i];
            e.hal_class = r.sym_type as u8;
            e.sym_ptr = r.sym_ptr as i32;
            if r.sym_type == 1 || r.sym_type == 2 {
                // BIT(n): per-element width; CHARACTER(n): declared max
                // length — both live in the same bit_width slot (symtab.h)
                e.bit_width = r.sym_length as i32;
            }
            // struct links: real forward refs are small positive SYT
            // indices; "no next" is any negative int16_t (0xFFFC/0xFFFB
            // observed — sign, not a fixed sentinel)
            e.struct_first_field = (r.sym_link1 as u16) as i16 as i32;
            if e.struct_first_field < 0 {
                e.struct_first_field = -1;
            }
            e.struct_next_field = (r.sym_link2 as u16) as i16 as i32;
            if e.struct_next_field < 0 {
                e.struct_next_field = -1;
            }
            if r.sym_type == 0x0A {
                // MAJ_STRUC: SYM_ARRAY is a direct copy count, SYM_LENGTH
                // the template's SYT index (symtab.h)
                e.struct_copies = r.sym_array as i32;
                e.struct_template_syt =
                    if r.sym_length != 0 { r.sym_length as i32 } else { -1 };
            } else if r.sym_array != 0 {
                e.shape = SymShape::Array;
                let base = r.sym_array as usize;
                if base < extarray_count {
                    let mut dim_count = self.extarray[base] as usize;
                    if dim_count > HALMAT_SYM_MAX_ARRAY_DIMS {
                        dim_count = HALMAT_SYM_MAX_ARRAY_DIMS;
                    }
                    e.array_dim_count = dim_count as i32;
                    for d in 0..dim_count {
                        if base + 1 + d < extarray_count {
                            // EXT_ARRAY bounds are 16-bit BIT fields:
                            // sign-extend (negative = assumed-size marker)
                            e.array_dims[d] =
                                (self.extarray[base + 1 + d] as u16) as i16 as i32;
                        }
                    }
                }
                // ARRAY-of-VECTOR/MATRIX: SYM_LENGTH still packs the
                // element's own shape (symtab.c comment block)
                if r.sym_type == 3 {
                    e.rows = ((r.sym_length >> 8) & 0xFF) as i32;
                    e.cols = (r.sym_length & 0xFF) as i32;
                } else if r.sym_type == 4 {
                    e.cols = r.sym_length as i32;
                }
            } else if r.sym_type == 3 {
                e.shape = SymShape::Matrix;
                e.rows = ((r.sym_length >> 8) & 0xFF) as i32;
                e.cols = (r.sym_length & 0xFF) as i32;
            } else if r.sym_type == 4 {
                e.shape = SymShape::Vector;
                e.cols = r.sym_length as i32;
            }
        }
        Symtab { entries: self.entries }
    }
}

/// Stock halmat_symtab_load_from_buffer(): '\n'-delimited lines, MAX_LINE
/// (2048) truncation like fgets, trailing partial line counts.
pub fn halmat_symtab_load_from_buffer(buf: &[u8]) -> Symtab {
    const MAX_LINE: usize = 2048;
    let mut st = ParseState::default();
    let mut pos = 0usize;
    while pos < buf.len() {
        let start = pos;
        while pos < buf.len() && buf[pos] != b'\n' {
            pos += 1;
        }
        let mut line_len = pos - start;
        if line_len > MAX_LINE - 1 {
            line_len = MAX_LINE - 1; // match fgets' MAX_LINE cap
        }
        st.process_line(&buf[start..start + line_len]);
        if pos < buf.len() {
            pos += 1; // consume the '\n'
        }
    }
    st.finalize()
}

/// Stock halmat_symtab_load(): fgets lines cap at 2048 bytes each
/// (including '\n'), which the buffer reader reproduces.
pub fn halmat_symtab_load(path: &str) -> Result<Symtab, String> {
    let buf = std::fs::read(path)
        .map_err(|_| format!("cannot open symbol table '{path}'"))?;
    Ok(halmat_symtab_load_from_buffer(&buf))
}

impl Symtab {
    /// Case-sensitive name lookup (HAL/S identifiers compile upper-case);
    /// None for empty names, first match wins.
    pub fn find(&self, name: &[u8]) -> Option<&SymtabEntry> {
        if name.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|e| !e.name.is_empty() && e.name == name)
    }

    /// Lookup by SYT slot index, first entry with that index.
    pub fn find_by_index(&self, index: usize) -> Option<&SymtabEntry> {
        self.entries.iter().find(|e| e.index == index)
    }
}
