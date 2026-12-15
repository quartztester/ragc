//! Global assembler state + the utility-function half of yaASM.py
//! (incDLOC/findDLOC/incLOC/getRoof/checkLOC/moveLOC/adjustDogField/
//! convertNumericLiteral/allocateNameless/storeAssembled/...).

use crate::errors::*;
use crate::expr::*;
use crate::preprocess::MacDef;
use crate::pyfmt::*;
use std::collections::{HashMap, HashSet};

pub const BA8421: [char; 64] = [
    ' ', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '#', '@', '?', '?', '?', '?', '/', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '‡', ',', '(', '?', '?', '?', '-', 'J', 'K', 'L', 'M', 'N',
    'O', 'P', 'Q', 'R', '?', '$', '*', '?', '?', '?', '+', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H',
    'I', '?', '.', ')', '?', '?', '?',
];
pub const EBCDICLIKE: [char; 64] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '!', '!', '\'', '=', '"', ' ', 'A', 'B',
    'C', 'D', 'E', 'F', 'G', 'H', 'I', '!', '.', ')', '(', '+', '!', '&', 'J', 'K', 'L', 'M', 'N',
    'O', 'P', 'Q', 'R', '!', '!', '*', ')', ';', '!', ' ', '/', 'S', 'T', 'U', 'V', 'W', 'X', 'Y',
    'Z', '!', ',', '(', '_', '>', '?',
];

pub fn legal_chars_bci() -> HashSet<char> {
    BA8421.iter().copied().collect::<HashSet<_>>().intersection(
        &EBCDICLIKE.iter().copied().collect::<HashSet<_>>(),
    ).copied().collect()
}

pub fn bci_pad(string: &str) -> String {
    let mut s = string.to_string();
    while s.chars().count() % 4 != 0 {
        s.push(' ');
    }
    if !s.ends_with("  ") {
        s.push_str("    ");
    }
    s
}

#[derive(Clone, Debug)]
pub struct Hop {
    pub im: i64,
    pub dupin: i64,
    pub is: i64,
    pub s: i64,
    pub loc: i64,
    pub dm: i64,
    pub dupdn: i64,
    pub ds: i64,
    pub dloc: i64,
    pub in_data_memory: Option<bool>,
    pub is_cds: Option<bool>,
    pub is_table: bool,
    pub is_block: bool,
    pub first_pass: bool,
    pub use_dat: Option<bool>,
    pub syn: Option<String>,
}

impl Hop {
    pub fn new(im: i64, dupin: i64, is: i64, s: i64, loc: i64, dm: i64, dupdn: i64, ds: i64, dloc: i64) -> Hop {
        Hop {
            im, dupin, is, s, loc, dm, dupdn, ds, dloc,
            in_data_memory: None,
            is_cds: None,
            is_table: false,
            is_block: false,
            first_pass: false,
            use_dat: None,
            syn: None,
        }
    }
    /// Python dict.update(newHop): copies exactly the 9 base fields.
    pub fn base_update(&mut self, src: &Hop) {
        self.im = src.im;
        self.dupin = src.dupin;
        self.is = src.is;
        self.s = src.s;
        self.loc = src.loc;
        self.dm = src.dm;
        self.dupdn = src.dupdn;
        self.ds = src.ds;
        self.dloc = src.dloc;
    }
}

#[derive(Clone, Debug, Default)]
pub struct InputLine {
    pub raw: String,
    pub vec_: bool,
    pub mat_: bool,
    pub num_expanded: usize,
    pub page: i64,
    pub not_raw: bool,
    pub in_macro_def: bool,
    pub lhs: Option<String>,
    pub hop: Option<usize>,
    pub operator: Option<String>,
    pub operand: Option<String>,
    pub in_data_memory: bool,
    pub is_cds: bool,
    pub is_table: bool,
    pub is_block: bool,
    pub first_pass: bool,
    pub use_dat: bool,
    pub switch_sector_at: Option<[i64; 8]>,
    pub syn: Option<String>,
    pub ud_dm: Option<i64>,
    pub ud_ds: Option<i64>,
    pub auto_variable: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub line_number: usize,
    pub expanded_line: InputLine,
    pub bci_lines: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub ptc: bool,
    pub past_bugs: bool,
    pub ignore_residuals: bool,
    pub debug_roof: i64,
    pub ceiling: i64,
    pub newer: bool,
    pub allow_unlist: bool,
    pub fuzzy: bool,
    pub syn_fix: bool,
    pub flowchart_folder: String,
    pub html: bool,
}

fn mi(m: usize, s: usize, y: usize, o: usize) -> usize {
    ((m * 16 + s) * 2 + y) * 256 + o
}
fn md(m: usize, s: usize, o: usize) -> usize {
    (m * 16 + s) * 256 + o
}
fn mo(m: usize, s: usize, y: usize, o: usize) -> usize {
    ((m * 16 + s) * 3 + y) * 256 + o
}

pub struct OpDef {
    pub opcode: i64,
    pub a9: Option<i64>,
    pub a8: Option<i64>,
}

pub struct State {
    pub flags: Flags,
    // memory
    pub mem_used: Vec<bool>,        // [8][16][2][256]
    pub mem_duplex: Vec<i64>,       // [8][16][256]
    pub octals: Vec<Option<i128>>,  // [8][16][3][256]
    pub octals_check: Vec<Option<i128>>,
    pub sector_top_data: Vec<i64>,  // [8][16]
    pub ptc_dloc: Vec<i64>,         // [8][16]
    // workaround sets (WORK)
    pub roof_workarounds: Vec<(i64, i64, i64, i64)>,
    pub floor_workarounds: Vec<(i64, i64, i64, i64)>,
    pub block_workarounds: Vec<(i64, i64, i64, i64)>,
    pub inc_workarounds: Vec<(i64, i64, i64)>,
    pub dec_workarounds: Vec<(i64, i64, i64)>,
    pub cds_workarounds: HashSet<String>,
    // roof adders/removers: per (module,sector)
    pub roof_adders: Vec<Vec<OrderMap<[i64; 4]>>>,
    pub roof_removers: Vec<Vec<HashSet<String>>>,
    // tables
    pub operators: HashMap<String, OpDef>,
    pub pseudos: Vec<String>,
    pub preprocessed: Vec<&'static str>,
    pub ignore: Vec<&'static str>,
    pub dfw_bits: HashMap<i64, (i64, i64, i64)>,
    pub constants: OrderMap<ConstVal>,
    pub macros: OrderMap<MacDef>,
    pub mangled_symbols: OrderMap<Vec<ConstNum>>,
    pub synonyms: OrderMap<String>,
    pub forms: OrderMap<Vec<String>>,
    pub nameless: HashMap<String, i64>,
    pub symbols: HashMap<String, usize>,
    /// first-definition order of `symbols` keys — python dict insertion order,
    /// replayed for html anchor numbering (H3).
    pub symbol_order: Vec<String>,
    pub hops: Vec<Hop>,
    pub input_file: Vec<Entry>,
    pub errors: Errors,
    pub counts: Counts,
    pub check_the_octals: bool,
    pub roofed: Vec<Vec<Vec<String>>>,
    pub check_filename: String,
    // pointers
    pub im: i64,
    pub is: i64,
    pub s: i64,
    pub loc: i64,
    pub dm: i64,
    pub ds: i64,
    pub d_s: i64,
    pub dloc: i64,
    pub dupin: i64,
    pub dupdn: i64,
    pub use_dat: bool,
    pub ud_dm: i64,
    pub ud_ds: i64,
    pub last_org: bool,
    pub in_data_memory: bool,
    pub last_line_number: i64,
    pub line_number: usize,
    pub page: i64,
    pub in_macro: String,
    pub pending_syn: i64,
    pub count_rollovers: i64,
}

impl State {
    pub fn new(flags: Flags) -> State {
        let mut operators: HashMap<String, OpDef> = HashMap::new();
        for (k, (op, a9, a8)) in [
            ("HOP", (0b0000, None, None)),
            ("MPY", (0b0001, None, None)),
            ("PRS", (0b0001, None, None)),
            ("SUB", (0b0010, None, None)),
            ("DIV", (0b0011, None, None)),
            ("TNZ", (0b0100, None, None)),
            ("MPH", (0b0101, None, None)),
            ("CIO", (0b0101, None, None)),
            ("AND", (0b0110, None, None)),
            ("ADD", (0b0111, None, None)),
            ("TRA", (0b1000, None, None)),
            ("XOR", (0b1001, None, None)),
            ("PIO", (0b1010, None, None)),
            ("STO", (0b1011, None, None)),
            ("TMI", (0b1100, None, None)),
            ("RSU", (0b1101, None, None)),
            ("CDS", (0b1110, Some(0), None)),
            ("CDSD", (0b1110, Some(0), None)),
            ("CDSS", (0b1110, Some(0), None)),
            ("SHF", (0b1110, Some(1), Some(0))),
            ("EXM", (0b1110, Some(1), Some(1))),
            ("CLA", (0b1111, None, None)),
            ("SHR", (0b1110, Some(1), Some(0))),
            ("SHL", (0b1110, Some(1), Some(0))),
        ] {
            operators.insert(k.to_string(), OpDef { opcode: op, a9, a8 });
        }
        let mut roof_adders = Vec::new();
        let mut roof_removers = Vec::new();
        for _ in 0..8 {
            roof_adders.push((0..16).map(|_| OrderMap::new()).collect::<Vec<_>>());
            roof_removers.push((0..16).map(|_| HashSet::new()).collect::<Vec<_>>());
        }
        State {
            flags,
            mem_used: vec![false; 8 * 16 * 2 * 256],
            mem_duplex: vec![0; 8 * 16 * 256],
            octals: vec![None; 8 * 16 * 3 * 256],
            octals_check: vec![None; 8 * 16 * 3 * 256],
            sector_top_data: vec![0o400; 8 * 16],
            ptc_dloc: vec![1; 8 * 16],
            roof_workarounds: Vec::new(),
            floor_workarounds: Vec::new(),
            block_workarounds: Vec::new(),
            inc_workarounds: Vec::new(),
            dec_workarounds: Vec::new(),
            cds_workarounds: HashSet::new(),
            roof_adders,
            roof_removers,
            operators,
            pseudos: Vec::new(),
            preprocessed: vec![
                "EQU", "IF", "ENDIF", "MACRO", "ENDMAC", "FORM", "TELD", "REQ", "SPACE", "UNLIST",
                "LIST",
            ],
            ignore: vec!["TITLE"],
            dfw_bits: HashMap::from([
                (0o04, (0, 0, 0)),
                (0o14, (0, 0, 1)),
                (0o05, (0, 1, 0)),
                (0o15, (0, 1, 1)),
                (0o06, (1, 0, 0)),
                (0o16, (1, 0, 1)),
                (0o07, (1, 1, 0)),
                (0o17, (1, 1, 1)),
            ]),
            constants: OrderMap::new(),
            macros: OrderMap::new(),
            mangled_symbols: OrderMap::new(),
            synonyms: OrderMap::new(),
            forms: OrderMap::new(),
            nameless: HashMap::new(),
            symbols: HashMap::new(),
            symbol_order: Vec::new(),
            hops: Vec::new(),
            input_file: Vec::new(),
            errors: Errors::new(),
            counts: Counts::new(),
            check_the_octals: false,
            roofed: vec![vec![Vec::new(); 16]; 8],
            check_filename: String::new(),
            im: 0,
            is: 0,
            s: 1,
            loc: 0,
            dm: 0,
            ds: 0,
            d_s: 0,
            dloc: 0,
            dupin: 0,
            dupdn: 0,
            use_dat: false,
            ud_dm: 0,
            ud_ds: 0,
            last_org: false,
            in_data_memory: true,
            last_line_number: -1,
            line_number: 0,
            page: 0,
            in_macro: String::new(),
            pending_syn: -1,
            count_rollovers: 0,
        }
    }

    pub fn apply_ptc_operator_adjustments(&mut self) {
        if self.flags.ptc {
            self.operators.remove("MPY");
            self.operators.remove("MPH");
            self.operators.remove("DIV");
            self.operators.remove("EXM");
            self.operators.get_mut("SHF").unwrap().a9 = Some(0);
            self.operators.get_mut("SHL").unwrap().a9 = Some(0);
            self.operators.get_mut("SHR").unwrap().a9 = Some(0);
            let xor = self.operators.get("RSU").unwrap().clone_op();
            self.operators.insert("XOR".into(), xor);
            self.operators.get_mut("RSU").unwrap().opcode = 0b0011;
        } else {
            self.operators.remove("PRS");
            self.operators.remove("CIO");
        }
    }

    // ---- errors -------------------------------------------------------
    pub fn add_error(&mut self, n: usize, msg: &str, nn: i64, n_lines: usize) {
        if add_error(&mut self.errors, &mut self.counts, n, msg, nn, n_lines).is_none() {
            std::process::exit(1);
        }
    }
    pub fn ae(&mut self, msg: &str) {
        let n = self.line_number;
        let l = self.errors.list.len();
        self.add_error(n, msg, 0, l);
    }

    // ---- hop arena ----------------------------------------------------
    pub fn push_hop(&mut self, h: Hop) -> usize {
        self.hops.push(h);
        self.hops.len() - 1
    }

    /// symbols[name] = hop, recording python-dict first-insertion order.
    pub fn sym_insert(&mut self, name: &str, idx: usize) {
        if !self.symbols.contains_key(name) {
            self.symbol_order.push(name.to_string());
        }
        self.symbols.insert(name.to_string(), idx);
    }

    // ---- memory helpers (index-checked like Python would raise) -------
    pub fn used(&self, m: i64, s: i64, y: i64, o: i64) -> Option<bool> {
        if (0..8).contains(&m)
            && (0..16).contains(&s)
            && (0..2).contains(&y)
            && (0..256).contains(&o)
        {
            Some(self.mem_used[mi(m as usize, s as usize, y as usize, o as usize)])
        } else {
            None
        }
    }
    pub fn set_used(&mut self, m: i64, s: i64, y: i64, o: i64) -> Option<()> {
        if (0..8).contains(&m)
            && (0..16).contains(&s)
            && (0..2).contains(&y)
            && (0..256).contains(&o)
        {
            self.mem_used[mi(m as usize, s as usize, y as usize, o as usize)] = true;
            Some(())
        } else {
            None
        }
    }
    pub fn set_duplex_data(&mut self, m: i64, s: i64, o: i64) {
        if (0..8).contains(&m) && (0..16).contains(&s) && (0..256).contains(&o) {
            self.mem_duplex[md(m as usize, s as usize, o as usize)] = self.dupdn;
        }
    }
    pub fn set_duplex_inst(&mut self, m: i64, s: i64, o: i64) {
        if (0..8).contains(&m) && (0..16).contains(&s) && (0..256).contains(&o) {
            self.mem_duplex[md(m as usize, s as usize, o as usize)] = self.dupin;
        }
    }
    pub fn set_octal(&mut self, m: i64, s: i64, y: i64, o: i64, v: Option<i128>) -> Option<()> {
        if (0..8).contains(&m)
            && (0..16).contains(&s)
            && (0..3).contains(&y)
            && (0..256).contains(&o)
        {
            self.octals[mo(m as usize, s as usize, y as usize, o as usize)] = v;
            Some(())
        } else {
            None
        }
    }

    // ---- incDLOC / findDLOC / checkDLOC -------------------------------
    pub fn inc_dloc(&mut self, increment: i64, mark: bool) {
        let (dm, ds) = (self.dm, self.ds);
        let mut increment = increment;
        while increment > 0 {
            increment -= 1;
            let dloc1 = self.dloc + 1;
            if self.dloc < 0o400 && mark {
                let _ = self.set_used(dm, ds, 0, self.dloc);
                let _ = self.set_used(dm, ds, 1, self.dloc);
                self.set_duplex_data(dm, ds, self.dloc);
                if increment == 0 {
                    let std_top = self.sector_top_data[md(dm as usize, ds as usize, 0) % (8 * 16)];
                    let _ = std_top;
                    let sti = dm as usize * 16 + ds as usize;
                    if self.dloc == 0o377 || self.sector_top_data[sti] == dloc1 {
                        let mut top = self.dloc;
                        while top > 0
                            && self.used(dm, ds, 1, top - 1).unwrap_or(false)
                        {
                            top -= 1;
                        }
                        self.sector_top_data[sti] = top;
                    }
                }
            }
            self.dloc = dloc1;
        }
    }
    /// Returns start; errors appended as in stock.
    pub fn find_dloc(&mut self, start: i64, increment: i64) -> i64 {
        let (dm, ds) = (self.dm, self.ds);
        let mut n = start;
        let mut length = 0i64;
        let mut start = start;
        let mut reuse = false;
        while n < 0o400 && length < increment {
            let syl0 = self.used(dm, ds, 0, n).unwrap_or(false);
            let syl1 = self.used(dm, ds, 1, n).unwrap_or(false);
            let used = syl0 || syl1;
            if used {
                n += 1;
                length = 0;
                reuse = true;
                continue;
            }
            if length == 0 {
                start = n;
            }
            n += 1;
            length += 1;
        }
        if reuse {
            let msg = pyfmt(
                "Warning: Skipping memory locations already used (%o-%02o-%03o)",
                &[FmtArg::I(dm as i128), FmtArg::I(ds as i128), FmtArg::I(n as i128)],
            );
            self.ae(&msg);
        }
        if length < increment || start + length > 0o400 {
            let msg = pyfmt(
                "Error: No space of size %d found in memory bank (%o-%02o)",
                &[
                    FmtArg::I(increment as i128),
                    FmtArg::I(dm as i128),
                    FmtArg::I(ds as i128),
                ],
            );
            self.ae(&msg);
        }
        start
    }
    pub fn check_dloc(&mut self, increment: i64) {
        let d = self.dloc;
        let nd = self.find_dloc(d, increment);
        self.dloc = nd;
    }

    // ---- incLOC ---------------------------------------------------------
    pub fn inc_loc(&mut self) {
        // Python wraps the whole body in try/except and silently returns.
        if self.use_dat {
            let (dm, ds, d_s, dloc) = (self.dm, self.ds, self.d_s, self.dloc);
            if dloc < 256 {
                if self.set_used(dm, ds, d_s, dloc).is_none() {
                    return;
                }
                self.set_duplex_data(dm, ds, dloc);
            }
            self.d_s = 1 - d_s;
            if self.d_s == 1 {
                self.dloc += 1;
            }
        } else {
            let (im, is, s, loc) = (self.im, self.is, self.s, self.loc);
            if loc < 256 {
                if self.set_used(im, is, s, loc).is_none() {
                    return;
                }
                self.set_duplex_inst(im, is, loc);
            }
            self.loc += 1;
        }
    }

    // ---- getRoof --------------------------------------------------------
    pub fn get_roof(&self, imod: i64, isec: i64, syl: i64, loc: i64, extra: i64) -> i64 {
        let _ = loc;
        let mut roof = self.sector_top_data[imod as usize * 16 + isec as usize] - 1;
        if isec == 0o17 && roof >= 0o375 {
            roof = 0o374;
        }
        let num_needed: i64;
        if syl == 0 {
            num_needed = 0;
        } else {
            let adders: Vec<String> =
                self.roof_adders[imod as usize][isec as usize].keys().to_vec();
            let removers = &self.roof_removers[imod as usize][isec as usize];
            let needed: HashSet<&String> =
                adders.iter().filter(|s| !removers.contains(s.as_str())).collect();
            num_needed = needed.len() as i64;
            if roof == 0o377 {
                roof = 0o374;
                if num_needed > 2 {
                    roof -= num_needed - 2;
                }
            } else if roof == 0o376 {
                roof = 0o374;
                if num_needed > 1 {
                    roof -= num_needed - 1;
                }
            } else if roof == 0o375 {
                // stock typo preserved: `roof == 0o374 - numNeeded` (comparison!)
                let _ = roof == 0o374 - num_needed;
            } else {
                roof -= num_needed;
            }
        }
        let mut extra = extra;
        if extra > 0 {
            extra -= 1;
        }
        roof -= extra;
        let params = (imod, isec, syl, loc);
        if self.roof_workarounds.contains(&params) {
            roof -= 1;
        }
        let nfloors = self.floor_workarounds.iter().filter(|p| **p == params).count() as i64;
        roof += nfloors;
        roof
    }

    // ---- addAdder / addRemover ----------------------------------------
    pub fn add_adder(&mut self, symbol: &str, im: i64, is: i64, s: i64, loc: i64, dm: i64, ds: i64) {
        let map = &mut self.roof_adders[im as usize][is as usize];
        if !map.contains_key(symbol) {
            map.insert(symbol, [s, loc, dm, ds]);
        }
    }
    pub fn add_remover(&mut self, symbol: &str, im: i64, is: i64, s: i64, loc: i64, dm: i64, ds: i64) {
        let set = &mut self.roof_removers[im as usize][is as usize];
        if set.contains(symbol) {
            return;
        }
        let added_at = self.roof_adders[im as usize][is as usize].get(symbol).copied();
        if let Some(added_at) = added_at {
            if self.flags.newer && (dm != added_at[2] || ds != added_at[3]) {
                return;
            }
            if self.flags.ceiling < 0o1000 {
                let distance = (0o400 * s + loc) - (0o400 * added_at[0] + added_at[1]);
                if distance >= self.flags.ceiling {
                    return;
                }
            }
        }
        self.roof_removers[im as usize][is as usize].insert(symbol.to_string());
    }

    // ---- normalizeDecimal ----------------------------------------------
    /// float("%.7e" % decimal)
    pub fn normalize_decimal(decimal: f64) -> Option<f64> {
        let s = format!("{:.7e}", decimal);
        py_float(&s)
    }

    // ---- convertNumericLiteral ------------------------------------------
    pub fn convert_numeric_literal(&mut self, n: &str, is_octal: bool) -> String {
        let constant_string: String;
        if is_octal || n.starts_with('O') {
            let cs: String = if is_octal { n.to_string() } else { n.chars().skip(1).collect() };
            let len = cs.chars().count();
            if len > 9 || len == 0 {
                return String::new();
            }
            if !cs.chars().all(|c| ('0'..='7').contains(&c)) {
                return String::new();
            }
            let mut cs = cs;
            while cs.len() < 9 {
                cs.push('0');
            }
            constant_string = cs;
        } else {
            let mut decimal = n.to_string();
            let mut scale = "B26".to_string();
            let mut is_int = true;
            if decimal.contains('.') || decimal.contains('E') {
                is_int = false;
            }
            if let Some(wb) = decimal.find('B') {
                is_int = false;
                scale = decimal[wb..].to_string();
                decimal = decimal[..wb].to_string();
                if let Some(we) = scale.find('E') {
                    decimal += &scale[we..];
                    scale = scale[..we].to_string();
                }
            } else if self.flags.newer {
                match hround(&HroundIn::Str(&decimal)) {
                    Some(v) => decimal = pyfmt("%d", &[FmtArg::I(v.as_i().unwrap_or(0))]),
                    None => {
                        self.ae(&("Implementation: Non-decimal expression: ".to_string() + &decimal));
                        decimal = "0".to_string();
                    }
                }
                is_int = true;
            }
            // try: ... except: error
            let computed = (|| -> Option<String> {
                let value: i128 = if !is_int {
                    let d = py_float(&decimal)?;
                    let d = if self.flags.newer { Self::normalize_decimal(d)? } else { d };
                    let sc = py_int(&scale[1..], 10)?;
                    let p = num_pow(&Num::I(2), &Num::I(27 - sc - 1 - 1));
                    let prod = num_mul(&Num::F(d), &p);
                    let hr = hround(&HroundIn::Num(&prod))?;
                    hr.as_i()? << 1
                } else {
                    let d = py_int(&decimal, 10)?;
                    let sc = py_int(&scale[1..], 10)?;
                    let p = num_pow(&Num::I(2), &Num::I(27 - sc));
                    let prod = num_mul(&Num::I(d), &p);
                    hround(&HroundIn::Num(&prod))?.as_i()?
                };
                let mut value = value;
                if value < 0 {
                    value += 0o1000000000;
                }
                Some(pyfmt("%09o", &[FmtArg::I(value)]))
            })();
            match computed {
                Some(v) => constant_string = v,
                None => {
                    self.ae(&("Error: Cannot compute constant expression ".to_string() + n));
                    return String::new();
                }
            }
        }
        let key = (self.dm, self.ds, self.dloc);
        if self.inc_workarounds.contains(&key) {
            let v = py_int(&constant_string, 8).unwrap_or(0);
            pyfmt("%09o", &[FmtArg::I(2 + v)])
        } else if self.dec_workarounds.contains(&key) {
            let v = py_int(&constant_string, 8).unwrap_or(0);
            pyfmt("%09o", &[FmtArg::I(-2 + v)])
        } else {
            constant_string
        }
    }

    // ---- allocateNameless ------------------------------------------------
    pub fn allocate_nameless(
        &mut self,
        line_number: usize,
        constant_string: &str,
        use_residual: bool,
        search_residual: bool,
    ) -> (i64, i64) {
        let (dm, ds) = (self.dm, self.ds);
        let value = pyfmt(
            "%o_%02o_%s",
            &[FmtArg::I(dm as i128), FmtArg::I(ds as i128), FmtArg::st(constant_string)],
        );
        let value_r =
            pyfmt("%o_17_%s", &[FmtArg::I(dm as i128), FmtArg::st(constant_string)]);
        if let Some(&loc) = self.nameless.get(&value) {
            return (loc, 0);
        }
        if search_residual && ds != 0o17 {
            if let Some(&loc) = self.nameless.get(&value_r) {
                return (loc, 1);
            }
        }
        for loc in 0..0o400 {
            let syl0 = self.used(dm, ds, 0, loc);
            let syl1 = self.used(dm, ds, 1, loc);
            if syl0.is_none() || syl1.is_none() {
                let msg = pyfmt(
                    "Error: Nameless allocation to %o-%02o-%03o",
                    &[FmtArg::I(dm as i128), FmtArg::I(ds as i128), FmtArg::I(loc as i128)],
                );
                self.add_error(line_number, &msg, 0, self.errors.list.len());
                return (0, 0);
            }
            if !(syl0.unwrap() || syl1.unwrap()) {
                let _ = self.set_used(dm, ds, 0, loc);
                let _ = self.set_used(dm, ds, 1, loc);
                self.set_duplex_data(dm, ds, loc);
                let _ = self.set_octal(dm, ds, 2, loc, Some(0));
                self.nameless.insert(value.clone(), loc);
                return (loc, 0);
            }
        }
        if use_residual && ds != 0o17 {
            for loc in 0..0o400 {
                let syl0 = self.used(dm, 0o17, 0, loc);
                let syl1 = self.used(dm, 0o17, 1, loc);
                if syl0.is_none() || syl1.is_none() {
                    let msg = pyfmt(
                        "Error: Nameless allocation to %o-17-%03o",
                        &[FmtArg::I(dm as i128), FmtArg::I(loc as i128)],
                    );
                    self.add_error(line_number, &msg, 0, self.errors.list.len());
                    return (0, 0);
                }
                if !(syl0.unwrap() || syl1.unwrap()) {
                    let _ = self.set_used(dm, 0o17, 0, loc);
                    let _ = self.set_used(dm, 0o17, 1, loc);
                    self.set_duplex_data(dm, 0o17, loc);
                    let _ = self.set_octal(dm, 0o17, 2, loc, Some(0));
                    self.nameless.insert(value_r.clone(), loc);
                    return (loc, 1);
                }
            }
        }
        self.add_error(
            line_number,
            &("Error: No remaining memory to store nameless constant (".to_string() + &value + ")"),
            0,
            self.errors.list.len(),
        );
        (0, 0)
    }

    // ---- checkLOC --------------------------------------------------------
    pub fn check_loc(&mut self, extra: i64) -> Option<[i64; 8]> {
        if self.flags.ptc && self.last_org {
            return None;
        }
        if self.use_dat {
            if self.dloc >= 256 {
                self.ae("Error: No room left in memory sector");
            } else if self.d_s == 1
                && (self.used(self.dm, self.ds, 0, self.dloc).unwrap_or(false)
                    || self.used(self.dm, self.ds, 1, self.dloc).unwrap_or(false))
            {
                let mut t_loc = self.dloc;
                let msg = pyfmt(
                    "Warning: Skipping memory locations already used (%o-%02o-%03o)",
                    &[
                        FmtArg::I(self.dm as i128),
                        FmtArg::I(self.ds as i128),
                        FmtArg::I(self.dloc as i128),
                    ],
                );
                self.ae(&msg);
                while t_loc < 256
                    && self.d_s == 1
                    && (self.used(self.dm, self.ds, 0, t_loc).unwrap_or(false)
                        || self.used(self.dm, self.ds, 1, t_loc).unwrap_or(false))
                {
                    t_loc += 1;
                }
                if t_loc >= 256 {
                    let msg = pyfmt(
                        "Error: No room left in memory sector (%o-%02o)",
                        &[FmtArg::I(self.dm as i128), FmtArg::I(self.ds as i128)],
                    );
                    self.ae(&msg);
                } else {
                    self.dloc = t_loc;
                    return None;
                }
            }
            return None;
        }
        // USE INST
        let mut auto_switch = false;
        let next_used = if !self.last_org && self.loc < 256 {
            match self.used(self.im, self.is, self.s, self.loc) {
                Some(v) => v,
                None => {
                    let msg = pyfmt(
                        "Error: Space-check failed %o-%02o-%o-%03o",
                        &[
                            FmtArg::I(self.im as i128),
                            FmtArg::I(self.is as i128),
                            FmtArg::I(self.s as i128),
                            FmtArg::I(self.loc as i128),
                        ],
                    );
                    self.ae(&msg);
                    return None;
                }
            }
        } else {
            false
        };
        if !self.last_org && (self.loc >= 256 || next_used) {
            self.ae("Error: No memory available at current location");
            return None;
        }
        let roof = self.get_roof(self.im, self.is, self.s, self.loc, extra);
        let next_used2 = if self.loc < roof {
            match self.used(self.im, self.is, self.s, self.loc + 1) {
                Some(v) => v,
                None => {
                    let msg = pyfmt(
                        "Error: Space-check failed %o-%02o-%o-%03o",
                        &[
                            FmtArg::I(self.im as i128),
                            FmtArg::I(self.is as i128),
                            FmtArg::I(self.s as i128),
                            FmtArg::I(self.loc as i128 + 1),
                        ],
                    );
                    self.ae(&msg);
                    return None;
                }
            }
        } else {
            false
        };
        if self.loc >= roof || next_used2 {
            if self.last_org {
                let msg = pyfmt(
                    "Warning: Skipping memory locations already used (%o-%02o-%o-%03o)",
                    &[
                        FmtArg::I(self.im as i128),
                        FmtArg::I(self.is as i128),
                        FmtArg::I(self.s as i128),
                        FmtArg::I(self.loc as i128 + 1),
                    ],
                );
                self.ae(&msg);
            } else {
                let _ = self.set_used(self.im, self.is, self.s, self.loc);
                self.set_duplex_inst(self.im, self.is, self.loc);
                auto_switch = true;
            }
            let (mut t_loc, mut t_syl, mut t_sec, mut t_mod) =
                (self.loc, self.s, self.is, self.im);
            loop {
                let roof = self.get_roof(t_mod, t_sec, t_syl, t_loc, extra);
                if t_loc < roof
                    && !self.used(t_mod, t_sec, t_syl, t_loc).unwrap_or(true)
                    && !self.used(t_mod, t_sec, t_syl, t_loc + 1).unwrap_or(true)
                {
                    let ret = if auto_switch {
                        Some([self.im, self.is, self.s, self.loc, t_mod, t_sec, t_syl, t_loc])
                    } else {
                        None
                    };
                    self.im = t_mod;
                    self.is = t_sec;
                    self.s = t_syl;
                    self.loc = t_loc;
                    return ret;
                }
                t_loc += 1;
                if t_loc >= roof {
                    t_loc = 0;
                    t_syl += 1;
                    if t_syl >= 2 {
                        t_syl = 0;
                        t_sec += 1;
                        if t_sec >= 16 {
                            t_sec = 0;
                            t_mod += 2;
                            if t_mod >= 8 {
                                self.ae("Error: Memory totally exhausted");
                                return None;
                            }
                        }
                    }
                }
            }
        }
        None
    }

    // ---- moveLOC ----------------------------------------------------------
    pub fn move_loc(&mut self, extra: i64) -> bool {
        let (mut t_loc, mut t_syl, mut t_sec, mut t_mod) =
            (self.loc, self.s, self.is, self.im);
        loop {
            let roof = self.get_roof(t_mod, t_sec, t_syl, t_loc, extra);
            if t_loc < roof
                && !self.used(t_mod, t_sec, t_syl, t_loc).unwrap_or(true)
                && !self.used(t_mod, t_sec, t_syl, t_loc + 1).unwrap_or(true)
            {
                self.im = t_mod;
                self.is = t_sec;
                self.s = t_syl;
                self.loc = t_loc;
                return true;
            }
            t_loc += 1;
            if t_loc >= roof {
                t_loc = 0;
                t_syl += 1;
                if t_syl >= 2 {
                    t_syl = 0;
                    t_sec += 1;
                    if t_sec >= 16 {
                        t_sec = 0;
                        t_mod += 2;
                        if t_mod >= 8 {
                            self.ae("Error: Memory totally exhausted");
                            return false;
                        }
                    }
                }
            }
        }
    }

    // ---- checkBLOCKafterORG ----------------------------------------------
    pub fn check_block_after_org(&self, n: i64, extra: i64) -> Option<[i64; 4]> {
        let mut index: Option<[i64; 4]> = None;
        let mut sector = self.is;
        let mut syllable = self.s;
        let mut offset = self.loc;
        let mut im = self.im;
        while im < 0o10 {
            let mut j = sector;
            while j < 0o20 {
                let mut k = syllable;
                while k < 2 {
                    let roof = self.get_roof(im, j, k, offset, extra);
                    let mut in_used = true;
                    let mut len_unused = 0i64;
                    let mut l = offset;
                    while l < roof {
                        if self.used(im, j, k, l).unwrap_or(false) {
                            in_used = true;
                            index = None;
                            len_unused = 0;
                        } else if in_used {
                            in_used = false;
                            index = Some([im, j, k, l]);
                            len_unused = 1;
                        } else {
                            len_unused += 1;
                        }
                        if len_unused >= n {
                            return index;
                        }
                        l += 1;
                    }
                    offset = 0;
                    k += 1;
                }
                syllable = 0;
                j += 1;
            }
            sector = 0;
            im += 2;
        }
        index
    }

    // ---- storeAssembled ---------------------------------------------------
    pub fn store_assembled(&mut self, line_number: usize, value: i128, hop: usize, data: bool) {
        let mut check_syl = -1i64;
        let (module, sector, location, syllable);
        let h = &self.hops[hop];
        if data {
            module = h.dm;
            sector = h.ds;
            location = h.dloc;
            syllable = -1;
            check_syl = 2;
            if self.set_octal(module, sector, 2, location, Some(value)).is_none() {
                let msg = pyfmt(
                    "Error: Invalid data address %o-%02o-%03o.",
                    &[
                        FmtArg::I(module as i128),
                        FmtArg::I(sector as i128),
                        FmtArg::I(location as i128),
                    ],
                );
                self.add_error(line_number, &msg, 0, self.errors.list.len());
            }
        } else {
            module = h.im;
            sector = h.is;
            syllable = h.s;
            location = h.loc;
            if self.use_dat {
                let mut value = value & 0o17777;
                if syllable == 1 {
                    value <<= 14;
                } else {
                    value <<= 1;
                }
                let idx = mo(module as usize, sector as usize, 2, location as usize);
                let valid_idx = (0..8).contains(&module)
                    && (0..16).contains(&sector)
                    && (0..256).contains(&location);
                if !valid_idx {
                    let msg = pyfmt(
                        "Error: Storing non-existent data %o-%02o-%03o",
                        &[
                            FmtArg::I(module as i128),
                            FmtArg::I(sector as i128),
                            FmtArg::I(location as i128),
                        ],
                    );
                    self.add_error(line_number, &msg, 0, self.errors.list.len());
                    return;
                }
                if self.octals[idx].is_none() {
                    self.octals[idx] = Some(value);
                } else {
                    check_syl = 2;
                    self.octals[idx] = Some(self.octals[idx].unwrap() | value);
                }
            } else {
                check_syl = syllable;
                let stored = if syllable == 1 {
                    (value << 2) & 0o77774
                } else {
                    (value << 1) & 0o37776
                };
                if self
                    .set_octal(module, sector, syllable, location, Some(stored))
                    .is_none()
                {
                    let msg = pyfmt(
                        "Error: Storing non-existent instruction %o-%02o-%o-%03o",
                        &[
                            FmtArg::I(module as i128),
                            FmtArg::I(sector as i128),
                            FmtArg::I(check_syl as i128),
                            FmtArg::I(location as i128),
                        ],
                    );
                    self.add_error(line_number, &msg, 0, self.errors.list.len());
                    return;
                }
            }
        }
        if self.check_the_octals && check_syl >= 0 {
            let valid = (0..8).contains(&module)
                && (0..16).contains(&sector)
                && (0..3).contains(&check_syl)
                && (0..256).contains(&location);
            if !valid {
                let msg = pyfmt(
                    "Error: Checking non-existent instruction %o-%02o-%o-%03o",
                    &[
                        FmtArg::I(module as i128),
                        FmtArg::I(sector as i128),
                        FmtArg::I(check_syl as i128),
                        FmtArg::I(location as i128),
                    ],
                );
                self.add_error(line_number, &msg, 0, self.errors.list.len());
                return;
            }
            let idx = mo(module as usize, sector as usize, check_syl as usize, location as usize);
            let assembled = self.octals[idx];
            let check = self.octals_check[idx];
            if self.flags.fuzzy && assembled.is_some() && check.is_some()
                && (assembled.unwrap() - check.unwrap()).abs() == 2
            {
                let direction = if assembled.unwrap() > check.unwrap() { "large" } else { "small" };
                let msg = pyfmt(
                    "Rounding: %09o too %s by 1",
                    &[FmtArg::I(assembled.unwrap()), FmtArg::st(direction)],
                );
                self.add_error(line_number, &msg, 0, self.errors.list.len());
            } else if assembled != check {
                let mut msg = String::from("Mismatch: Octal mismatch, ");
                let mut xor = 0i128;
                match check {
                    None => {
                        let add = if check_syl == 2 {
                            pyfmt(
                                "%o,%02o,%o,%03o, %09o != None",
                                &[
                                    FmtArg::I(module as i128),
                                    FmtArg::I(sector as i128),
                                    FmtArg::I(check_syl as i128),
                                    FmtArg::I(location as i128),
                                    FmtArg::I(assembled.unwrap_or(0)),
                                ],
                            )
                        } else {
                            pyfmt(
                                "%o,%02o,%o,%03o, %05o != None",
                                &[
                                    FmtArg::I(module as i128),
                                    FmtArg::I(sector as i128),
                                    FmtArg::I(check_syl as i128),
                                    FmtArg::I(location as i128),
                                    FmtArg::I(assembled.unwrap_or(0)),
                                ],
                            )
                        };
                        msg.push_str(&add);
                    }
                    Some(ck) => {
                        let a = assembled.unwrap_or(0);
                        xor = a ^ ck;
                        let add = if check_syl == 2 {
                            pyfmt(
                                "%o,%02o,%o,%03o, %09o != %09o, xor = %09o",
                                &[
                                    FmtArg::I(module as i128),
                                    FmtArg::I(sector as i128),
                                    FmtArg::I(check_syl as i128),
                                    FmtArg::I(location as i128),
                                    FmtArg::I(a),
                                    FmtArg::I(ck),
                                    FmtArg::I(xor),
                                ],
                            )
                        } else {
                            pyfmt(
                                "%o,%02o,%o,%03o, %05o != %05o, xor = %05o",
                                &[
                                    FmtArg::I(module as i128),
                                    FmtArg::I(sector as i128),
                                    FmtArg::I(check_syl as i128),
                                    FmtArg::I(location as i128),
                                    FmtArg::I(a),
                                    FmtArg::I(ck),
                                    FmtArg::I(xor),
                                ],
                            )
                        };
                        msg.push_str(&add);
                    }
                }
                if !(self.flags.ptc
                    && self.flags.ignore_residuals
                    && ((check_syl == 0 && xor == 0o100) || (check_syl == 1 && xor == 0o100)))
                {
                    self.add_error(line_number, &msg, 0, self.errors.list.len());
                }
            }
        }
    }

    // ---- formConstantHOP ---------------------------------------------------
    pub fn form_constant_hop(&self, hop: Option<usize>) -> i128 {
        let h = match hop {
            None => return 0,
            Some(i) => &self.hops[i],
        };
        let mut c: i128 = 0;
        c |= ((h.im & 1) as i128) << 25;
        c |= (h.dupin as i128) << 24;
        c |= (h.ds as i128) << 20;
        c |= (h.dm as i128) << 17;
        c |= (h.dupdn as i128) << 16;
        c |= (h.loc as i128) << 7;
        c |= (h.s as i128) << 6;
        c |= (h.is as i128) << 2;
        c |= ((h.im as i128) & 6) >> 1;
        c << 1
    }

    // ---- adjustDogField ------------------------------------------------------
    pub fn adjust_dog_field(&mut self, line_number: usize, d: i64, field: &str) -> i64 {
        let fc: Vec<char> = field.chars().collect();
        if fc.is_empty() {
            self.add_error(
                line_number,
                &("Error: Illegal DOG field ".to_string() + field),
                0,
                self.errors.list.len(),
            );
            return d;
        }
        let (sign, n) = if fc.len() == 1 && fc[0] == '*' {
            return d;
        } else if field.starts_with("*+") {
            (1i64, &field[2..])
        } else if field.starts_with("*-") {
            (-1i64, &field[2..])
        } else {
            self.add_error(
                line_number,
                &("Error: Illegal DOG field ".to_string() + field),
                0,
                self.errors.list.len(),
            );
            return d;
        };
        if n.starts_with('(') && n.ends_with(')') && n.chars().count() >= 2 {
            let inner: String = n.chars().skip(1).take(n.chars().count() - 2).collect();
            match ya_evaluate(&inner, &self.constants) {
                Err(error) => {
                    self.add_error(
                        line_number,
                        &format!("Error: {}", error),
                        0,
                        self.errors.list.len(),
                    );
                }
                Ok(v) => {
                    let mut val = v.number.clone();
                    if let Some(sc) = v.scale {
                        val = num_mul(&val, &num_pow(&Num::I(2), &Num::I(sc as i128)));
                    }
                    return d + sign * hround(&HroundIn::Num(&val)).and_then(|x| x.as_i()).unwrap_or(0) as i64;
                }
            }
            return d;
        }
        match hround(&HroundIn::Str(n)).or_else(|| py_float(n).map(Num::F).and_then(|f| hround(&HroundIn::Num(&f)))) {
            Some(v) => d + sign * v.as_i().unwrap_or(0) as i64,
            None => {
                self.add_error(
                    line_number,
                    &format!("Error: Cannot evaluate increment in DOG field ({})", n),
                    0,
                    self.errors.list.len(),
                );
                d
            }
        }
    }
}

impl OpDef {
    fn clone_op(&self) -> OpDef {
        OpDef { opcode: self.opcode, a9: self.a9, a8: self.a8 }
    }
}
impl State {
    pub fn octal(&self, m: i64, s: i64, y: i64, o: i64) -> Option<i128> {
        if m < 0 || m > 7 || s < 0 || s > 15 || y < 0 || y > 2 || o < 0 || o > 255 {
            return None;
        }
        self.octals[mo(m as usize, s as usize, y as usize, o as usize)]
    }
    pub fn octal_check(&self, m: i64, s: i64, y: i64, o: i64) -> Option<i128> {
        if m < 0 || m > 7 || s < 0 || s > 15 || y < 0 || y > 2 || o < 0 || o > 255 {
            return None;
        }
        self.octals_check[mo(m as usize, s as usize, y as usize, o as usize)]
    }
    pub fn set_octal_check(&mut self, m: i64, s: i64, y: i64, o: i64, v: Option<i128>) {
        if m < 0 || m > 7 || s < 0 || s > 15 || y < 0 || y > 2 || o < 0 || o > 255 {
            return;
        }
        self.octals_check[mo(m as usize, s as usize, y as usize, o as usize)] = v;
    }
    pub fn duplex(&self, m: i64, s: i64, o: i64) -> i64 {
        if m < 0 || m > 7 || s < 0 || s > 15 || o < 0 || o > 255 {
            return 0;
        }
        self.mem_duplex[md(m as usize, s as usize, o as usize)]
    }
}