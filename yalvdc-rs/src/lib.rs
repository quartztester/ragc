//! yalvdc-rs — Rust port of yaLVDC's LVDC/PTC CPU engine (tracker #47).
//!
//! Mirrors, in golden-differential lockstep with the stock C engine
//! (`oracle/lvdc_probe.c` links the stock TUs verbatim):
//!   * `readAssemblies.c::readOctalListing`  -> [`loader::load_tsv`]
//!   * `runOneInstruction.c`                 -> [`Lvdc::run_one_instruction`]
//!   * `processInterruptsAndIO.c::processPTCInterruptsAndIO` -> [`Lvdc::process_ptc_io`]
//! Pinned deviations (see docs/yalvdc-rs-plan.md): `ptc=1` always (PAST is
//! the PTC ADAPT self-test); `saveLOC=0` on non-branch instructions,
//! matching the oracle's `-ftrivial-auto-var-init=zero` probe build.

use std::io::Write;

pub mod repl;

pub const SIGN: u32 = 0o200000000; // stock signMask 0200000000 (bit 25)
pub const DATA_WORD_MASK: u32 = 0o377777777; // stock dataWordMask 0377777777 (26 bits)
const EMPTY: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hop {
    pub im: u8,
    pub is: u8,
    pub s: u8,
    pub loc: u8,
    pub dm: u8,
    pub ds: u8,
    pub dupin: u8,
    pub dupdn: u8,
}

#[derive(Default)]
pub struct Pending {
    pub pending: i32,
    pub next_hop: i32,
    pub pending_hop: i32,
    pub instruction: i16,
}

pub mod virtualwire;

pub struct State {
    pub restart: i32,
    pub hop: i32,
    pub acc: u32,
    pub pq: u32,
    pub pq_pend1: u32,
    pub pq_pend2: u32,
    pub mpy_div_count: i32,
    pub hop_saver: u32,
    // core[module][sector][syllable][loc]; i32 with -1 = empty sentinel,
    // mirroring stock's int32 cells exactly.
    pub core: Box<[[[[i32; 256]; 3]; 16]; 8]>,
    pub pio: [i32; 512],
    pub cio: [i32; 512],
    pub prs: [i32; 512],
    pub pending: Pending,
    pub rtc_divider: i32,
    pub timer_divider: i32,
    pub pio_change: i32,
    pub cio_change: i32,
    pub prs_change: i32,
    pub pio_change_full: i32,
    pub last_hop: i32,
    pub last_instruction: i16,
    pub busy_count_plotter: i32,
    pub busy_count_printer: i32,
    pub busy_count_typewriter: i32,
    pub busy_count_carriage_printer: i32,
    pub bb_plotter: i32,
    pub bb_printer: i32,
    pub bb_typewriter: i32,
    pub case_change: i32,
    pub current_typewriter_interrupt: i32,
    pub current_case_interrupt: i32,
    pub last_typewriter_char_case: i32,
    pub interrupt_inhibit_latches: i32,
    pub master_interrupt_latch: i32,
    pub pending_interrupt_index: i32,
    pub prog_reg_a17_22: i32,
    pub ri_last_hop: i32,
    pub ri_last_instruction: i32,
    pub ai3_shifter: i32,
    pub cio210_carr_busy: i32,
    pub cio264_buffer: i32,
    pub last_was_printer: i32,
    pub prs_delayed_parity: [i32; 5],
    pub prs_parity_delay_count: i32,
    pub inhibit250: i32,
    pub inhibit_interrupt_cycles: i32,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        State {
            restart: 0,
            hop: 0,
            acc: 0,
            pq: 0,
            pq_pend1: 0,
            pq_pend2: 0,
            mpy_div_count: 0,
            hop_saver: 0,
            core: Box::new([[[[EMPTY; 256]; 3]; 16]; 8]),
            pio: [0; 512],
            cio: [0; 512],
            prs: [0; 512],
            pending: Pending::default(),
            rtc_divider: 0,
            timer_divider: 0,
            pio_change: -1,
            cio_change: -1,
            prs_change: -1,
            pio_change_full: 0,
            last_hop: -1,
            last_instruction: 0,
            busy_count_plotter: 0,
            busy_count_printer: 0,
            busy_count_typewriter: 0,
            busy_count_carriage_printer: 0,
            bb_plotter: 0,
            bb_printer: 0,
            bb_typewriter: 0,
            case_change: 0,
            current_typewriter_interrupt: 0,
            current_case_interrupt: 0,
            last_typewriter_char_case: 0,
            interrupt_inhibit_latches: 0,
            master_interrupt_latch: 0,
            pending_interrupt_index: 0,
            prog_reg_a17_22: 0,
            ri_last_hop: 0,
            ri_last_instruction: 0,
            ai3_shifter: 0,
            cio210_carr_busy: 0,
            cio264_buffer: 0,
            last_was_printer: 0,
            prs_delayed_parity: [0; 5],
            prs_parity_delay_count: 0,
            inhibit250: 0,
            inhibit_interrupt_cycles: 0,
        }
    }
}

// readAssemblies.c stock prints these during the load preamble; the
// golden window starts after them, but we reproduce them for loader kills.
pub mod loader {
    use super::*;
    use std::io::Write;

    /// stock: any of these messages ends readAssemblies() with retVal=1,
    /// which makes main() abort. `fatal()` mirrors that single exit path.
    fn fatal() -> std::io::Error {
        std::io::Error::other("readAssemblies fatal")
    }

    /// readAssemblies.c `symbol_t` (debugger tier).
    #[derive(Clone, Debug, Default)]
    pub struct Symbol {
        pub name: String,
        pub module: u32,
        pub sector: u32,
        pub syllable: u32,
        pub loc: u32,
    }

    /// readAssemblies.c `sourceLine_t` (debugger tier).
    #[derive(Clone, Debug)]
    pub struct SourceLine {
        pub line: String,
        pub module: u32,
        pub sector: u32,
        pub syllable: u32,
        pub loc: u32,
        pub line_number: i32,
        pub assembled: u32,
        pub dm: u32,
        pub ds: u32,
    }

    #[derive(Default, Debug)]
    pub struct AsmMeta {
        pub code_words: i32,
        pub data_words: i32,
    }

    /// One loaded assembly as the debugger tier sees it.
    #[derive(Default)]
    pub struct Asm {
        pub name: String,
        pub symbols: Vec<Symbol>,
        pub src: Vec<SourceLine>,
        pub code_words: i32,
        pub data_words: i32,
    }

    // ---- MiniScan: faithful mirror of the C sscanf field sequences -----
    // C quirk honored: %[@0-7] is documented not to skip leading spaces.
    struct MiniScan<'a> {
        b: &'a [u8],
        i: usize,
    }
    impl<'a> MiniScan<'a> {
        fn new(s: &'a str) -> Self {
            MiniScan { b: s.as_bytes(), i: 0 }
        }
        fn skip_ws(&mut self) {
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
                self.i += 1;
            }
        }
        fn lit(&mut self, c: u8) -> bool {
            // a literal tab in the format matches a (possibly empty) run of
            // whitespace in C; our buffers are tab-delimited so exact match
            // is the observed behavior; empty-field runs are kept by [%..].
            if self.i < self.b.len() && self.b[self.i] == c {
                self.i += 1;
                true
            } else {
                false
            }
        }
        fn backslash_lit(&mut self) -> bool {
            self.lit(b'\\')
        }
        fn o(&mut self) -> Option<u32> {
            self.skip_ws();
            let st = self.i;
            while self.i < self.b.len() && (b'0'..=b'7').contains(&self.b[self.i]) {
                self.i += 1;
            }
            if self.i == st {
                self.i = st;
                return None;
            }
            u32::from_str_radix(std::str::from_utf8(&self.b[st..self.i]).unwrap(), 8).ok()
        }
        fn s(&mut self) -> Option<String> {
            self.skip_ws();
            let st = self.i;
            while self.i < self.b.len() && !(self.b[self.i] as char).is_ascii_whitespace() {
                self.i += 1;
            }
            if self.i == st {
                return None;
            }
            Some(std::str::from_utf8(&self.b[st..self.i]).unwrap().to_string())
        }
        fn set(&mut self, ok: &dyn Fn(u8) -> bool) -> Option<Vec<u8>> {
            // %[..]: no leading-skip (per stock comment). Zero-width match
            // is a scan FAILURE in C sscanf: parsing aborts there and the
            // line falls through to the corrupt-line check.
            let st = self.i;
            while self.i < self.b.len() && ok(self.b[self.i]) {
                self.i += 1;
            }
            if self.i == st {
                return None;
            }
            Some(self.b[st..self.i].to_vec())
        }
        fn c(&mut self) -> Option<u8> {
            if self.i < self.b.len() {
                let c = self.b[self.i];
                self.i += 1;
                Some(c)
            } else {
                None
            }
        }
        fn d(&mut self) -> Option<i32> {
            self.skip_ws();
            let st = self.i;
            if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
                self.i += 1;
            }
            let dst = self.i;
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
                self.i += 1;
            }
            if self.i == dst {
                self.i = st;
                return None;
            }
            std::str::from_utf8(&self.b[st..self.i]).ok()?.parse::<i32>().ok()
        }
    }

    /// Mirror of `readOctalListing()`. Every stock `goto done` error path is
    /// reproduced: message to `w`, then Err (caller exits 1).
    pub fn load_tsv<W: Write>(w: &mut W, st: &mut State, name: &str, text: &str, meta: &mut AsmMeta) -> std::io::Result<()> {
        writeln!(w, "Reading octal file {}", format!("{}.tsv", name))?;
        let mut cur_mod: u32 = 0;
        let mut cur_sec: u32 = 0;
        for raw in text.split('\n') {
            // stock trim(): strips only trailing \n/\r (spaces & tabs kept!)
            let buffer0 = raw.trim_end_matches(['\n', '\r']);
            // SECTOR\t%o\t%o
            {
                let mut ms = MiniScan::new(buffer0);
                let hdr = ms.b.starts_with(b"SECTOR\t");
                if hdr {
                    ms.i = 7; // consume "SECTOR", leave '\t' for the literal
                    let _ = ms.lit(b'\t');
                    let mo = ms.o();
                    let ok1 = ms.lit(b'\t');
                    let se = if ok1 { ms.o() } else { None };
                    let i = match (mo, se) {
                        (Some(a), Some(b2)) => {
                            if check_address(w, a, b2, 0, 0)? {
                                return Err(fatal());
                            }
                            cur_mod = a;
                            cur_sec = b2;
                            2
                        }
                        _ => 0,
                    };
                    if i == 2 {
                        continue;
                    }
                }
            }
            // ' ' -> '@' before sscanf (stock workaround for %[...])
            let atbuf = buffer0.replace(' ', "@");
            let mut ms = MiniScan::new(&atbuf);
            let offset = match ms.o() {
                Some(o) => o,
                None => {
                    // i < 17: comments/blank ignored; else corrupt (fatal)
                    if buffer0.starts_with('#') || buffer0.chars().all(|c| c.is_whitespace()) {
                        continue;
                    }
                    writeln!(w, "Corrupt octal-listing line: {}", buffer0)?;
                    return Err(fatal());
                }
            };
            let mut vals: Vec<Vec<u8>> = Vec::with_capacity(8);
            let mut types: Vec<u8> = Vec::with_capacity(8);
            let mut complete = true;
            for _j in 0..8 {
                // C sscanf whitespace directive: matches zero-or-more ws,
                // never fails -- a value that ends mid-field (scanset stop)
                // still lets the following %c eat the stray char as type.
                ms.skip_ws();
                let v = match ms.set(&|ch| ch == b'@' || (b'0'..=b'7').contains(&ch)) {
                    Some(v) => v,
                    None => {
                        complete = false;
                        break;
                    }
                };
                // C sscanf whitespace directive: matches zero-or-more ws,
                // never fails -- a value that ends mid-field (scanset stop)
                // still lets the following %c eat the stray char as type.
                ms.skip_ws();
                let t = match ms.c() {
                    Some(t) => t,
                    None => {
                        complete = false;
                        break;
                    }
                };
                vals.push(v);
                types.push(t);
            }
            // restore '@' -> ' ' exactly as stock does after sscanf
            let dec = |v: &Vec<u8>| String::from_utf8_lossy(v).replace('@', " ");
            let i = if complete { 17 } else { 1 + 2 * vals.len() };
            if i == 17 {
                if check_address(w, cur_mod, cur_sec, 0, offset)? {
                    return Err(fatal());
                }
                for j in 0..8 {
                    let vals_s = dec(&vals[j]);
                    let mut tc = types[j];
                    if tc == b'@' {
                        tc = b' ';
                    }
                    let loc = (offset + j as u32) as usize;
                    if vals_s.len() != 11 {
                        writeln!(w, "Octal field is wrong length: {}", vals_s)?;
                        return Err(fatal());
                    }
                    if vals_s == "           " {
                        continue;
                    }
                    let duplex = match tc {
                        b' ' => false,
                        b'D' => true,
                        c => {
                            write!(w, "Unknown octal type {}", c as char)?;
                            return Err(fatal());
                        }
                    };
                    // 11-char pattern classifier (pd/pi10/pi01/pi11)
                    let (mut pd, mut pi10, mut pi01, mut pi11) = (0, 0, 0, 0);
                    let b = vals_s.as_bytes();
                    let mut illegal_a = false;
                    for k in 0..11 {
                        let c = b[k] as char;
                        let space = c == ' ';
                        let octal = ('0'..='7').contains(&c);
                        if !space && !octal {
                            writeln!(w, "Illegal octal pattern A: {}", vals_s)?;
                            illegal_a = true;
                            break;
                        }
                        if k == 0 {
                            if space { pd += 1; pi01 += 1; } else { pi10 += 1; pi11 += 1; }
                        } else if k == 10 {
                            if space { pd += 1; pi10 += 1; } else { pi01 += 1; pi11 += 1; }
                        } else if k == 5 {
                            if octal { pd += 1; } else { pi01 += 1; pi10 += 1; pi11 += 1; }
                        } else if k < 5 {
                            if octal { pd += 1; pi10 += 1; pi11 += 1; } else { pi01 += 1; }
                        } else {
                            if octal { pd += 1; pi01 += 1; pi11 += 1; } else { pi10 += 1; }
                        }
                    }
                    if illegal_a {
                        return Err(fatal());
                    }
                    let mut values = [-1i32; 3];
                    let mut conflict = false;
                    if pd == 11 {
                        let syl2 = parse_oct(vals_s.trim()).unwrap_or(0) as i32;
                        values[2] = syl2 >> 1;
                        conflict = st.core[cur_mod as usize][cur_sec as usize][0][loc] != EMPTY
                            || st.core[cur_mod as usize][cur_sec as usize][1][loc] != EMPTY
                            || (duplex && st.core[(cur_mod ^ 1) as usize][cur_sec as usize][0][loc] != EMPTY)
                            || (duplex && st.core[(cur_mod ^ 1) as usize][cur_sec as usize][1][loc] != EMPTY);
                    } else if pi10 == 11 {
                        let syl1 = parse_oct(vals_s.trim()).unwrap_or(0) as i32;
                        values[1] = syl1 >> 2;
                        conflict = st.core[cur_mod as usize][cur_sec as usize][2][loc] != EMPTY
                            || (duplex && st.core[(cur_mod ^ 1) as usize][cur_sec as usize][2][loc] != EMPTY);
                    } else if pi01 == 11 {
                        let syl0 = parse_oct(vals_s.trim()).unwrap_or(0) as i32;
                        values[0] = syl0 >> 1;
                        conflict = st.core[cur_mod as usize][cur_sec as usize][2][loc] != EMPTY
                            || (duplex && st.core[(cur_mod ^ 1) as usize][cur_sec as usize][2][loc] != EMPTY);
                    } else if pi11 == 11 {
                        let two: Vec<&str> = vals_s.split(' ').filter(|t| !t.is_empty()).collect();
                        if two.len() < 2 {
                            writeln!(w, "Illegal octal pattern B: {}", buffer0)?;
                            return Err(fatal());
                        }
                        let syl1 = parse_oct(two[0]).unwrap_or(0) as i32;
                        let syl0 = parse_oct(two[1]).unwrap_or(0) as i32;
                        values[1] = syl1 >> 2;
                        values[0] = syl0 >> 1;
                        conflict = st.core[cur_mod as usize][cur_sec as usize][2][loc] != EMPTY
                            || (duplex && st.core[(cur_mod ^ 1) as usize][cur_sec as usize][2][loc] != EMPTY);
                    } else {
                        writeln!(w, "Illegal octal pattern B: {}", buffer0)?;
                        return Err(fatal());
                    }
                    if conflict {
                        // stock prints WITHOUT a newline; the next print appends.
                        write!(w, "Conflict between instruction and data memory at {:o}-{:02o}-{:03o}", cur_mod, cur_sec, loc)?;
                    }
                    for sv in 0..3 {
                        if values[sv] == -1 {
                            continue;
                        }
                        let old = st.core[cur_mod as usize][cur_sec as usize][sv][loc];
                        let other = st.core[(cur_mod ^ 1) as usize][cur_sec as usize][sv][loc];
                        let fmtv = |v: i32| -> String {
                            if sv == 2 { format!("{:09o}", v as u32) } else { format!("{:05o}", v as u32) }
                        };
                        if old != EMPTY && old != values[sv] {
                            writeln!(
                                w,
                                "Octal conflict at {:o}-{:02o}-{:o}-{:03o}, {} != {}",
                                cur_mod, cur_sec, sv, loc, fmtv(old), fmtv(values[sv])
                            )?;
                        } else if duplex && other != EMPTY && other != values[sv] {
                            writeln!(
                                w,
                                "Duplex octal conflict at {:o}-{:02o}-{:o}-{:03o}, {} != {}",
                                cur_mod ^ 1, cur_sec, sv, loc, fmtv(other), fmtv(values[sv])
                            )?;
                        } else {
                            st.core[cur_mod as usize][cur_sec as usize][sv][loc] = values[sv];
                            if duplex {
                                st.core[(cur_mod ^ 1) as usize][cur_sec as usize][sv][loc] = values[sv];
                            }
                            // stock assembly->dataWords/codeWords++ (store only)
                            if sv == 2 {
                                meta.data_words += 1;
                            } else {
                                meta.code_words += 1;
                            }
                        }
                    }
                }
                continue;
            }
            // i != 17: comments/blank ignored; else corrupt (fatal)
            if buffer0.starts_with('#') || buffer0.chars().all(|c| c.is_whitespace()) {
                continue;
            }
            writeln!(w, "Corrupt octal-listing line: {}", buffer0)?;
            return Err(fatal());
        }
        Ok(())
    }

    /// Mirror of `readSymbolTable()` (parse + all fatal checks; the symbol
    /// table itself feeds only the debugger tier = increment 3).
    pub fn check_sym<W: Write>(w: &mut W, _filename: &str, text: &str) -> std::io::Result<()> {
        for raw in text.split('\n') {
            let buffer = raw.trim_end_matches(['\n', '\r']).trim();
            if buffer.is_empty() {
                continue;
            }
            let mut ms = MiniScan::new(buffer);
            let name = ms.s();
            let mut got = 0usize;
            let mut addr = [0u32; 4];
            if name.is_some() {
                got = 1;
                for f in 0..4 {
                    if !ms.lit(b'\t') {
                        break;
                    }
                    if f == 1 {
                        // stock "\%": gcc yields a bare '%' then 'o'... which
                        // cannot match a tab-delimited field, so sscanf would
                        // stall; observed stock behavior on real .sym files is
                        // full 5-field parse, so we parse normally. (Documented
                        // deviation, see NOTES.md.)
                    }
                    match ms.o() {
                        Some(v) => {
                            addr[f] = v;
                            got += 1;
                        }
                        None => break,
                    }
                }
            }
            if got != 5 {
                writeln!(w, "Ill-formed symbol table line: {}", buffer)?;
                return Err(fatal());
            }
            let name = name.unwrap();
            let l = name.len();
            if l < 1 || l > 9 || (l > 6 && !name.as_bytes()[0].is_ascii_digit()) {
                writeln!(w, "Symbol length wrong: {}", name)?;
                return Err(fatal());
            }
            if check_address(w, addr[0], addr[1], addr[2], addr[3])? {
                return Err(fatal());
            }
        }
        Ok(())
    }

    /// Mirror of `readSymbolTable()` full tier: parse + fatal checks +
    /// symbol table capture (names suffixed @A/@B/... after assembly 0).
    pub fn load_sym<W: Write>(w: &mut W, text: &str, count: usize, out: &mut Vec<Symbol>) -> std::io::Result<()> {
        for raw in text.split('\n') {
            let buffer = raw.trim_end_matches(['\n', '\r']).trim();
            if buffer.is_empty() {
                continue;
            }
            let mut ms = MiniScan::new(buffer);
            let name = ms.s();
            let mut got = 0usize;
            let mut addr = [0u32; 4];
            if name.is_some() {
                got = 1;
                for f in 0..4 {
                    if !ms.lit(b'\t') {
                        break;
                    }
                    let _ = f;
                    match ms.o() {
                        Some(v) => {
                            addr[f] = v;
                            got += 1;
                        }
                        None => break,
                    }
                }
            }
            if got != 5 {
                writeln!(w, "Ill-formed symbol table line: {}", buffer)?;
                return Err(fatal());
            }
            let name = name.unwrap();
            let l = name.len();
            if l < 1 || l > 9 || (l > 6 && !name.as_bytes()[0].is_ascii_digit()) {
                writeln!(w, "Symbol length wrong: {}", name)?;
                return Err(fatal());
            }
            if check_address(w, addr[0], addr[1], addr[2], addr[3])? {
                return Err(fatal());
            }
            let stored = if name.as_bytes()[0].is_ascii_digit() || count == 0 {
                name
            } else {
                format!("{}@{}", name, (b'A' + count as u8) as char)
            };
            out.push(Symbol {
                name: stored,
                module: addr[0],
                sector: addr[1],
                syllable: addr[2],
                loc: addr[3],
            });
        }
        Ok(())
    }

    /// Mirror of `readSourceLines()`.
    pub fn load_src<W: Write>(w: &mut W, text: &str, out: &mut Vec<SourceLine>) -> std::io::Result<()> {
        for raw in text.split('\n') {
            // stock trim(): only trailing \r/\n stripped (line text keeps spaces!)
            let buffer = raw.trim_end_matches(['\n', '\r']);
            if buffer.is_empty() {
                continue; // split() artifact / blank line (same skip as check_sym)
            }
            let mut ms = MiniScan::new(buffer);
            let mut v = [0u32; 8];
            let mut got = 0usize;
            let mut line_number = 0i32;
            for f in 0..4 {
                match ms.o() {
                    Some(x) => v[f] = x,
                    None => break,
                }
                got += 1;
            }
            if got == 4 {
                match ms.d() {
                    Some(x) => {
                        line_number = x;
                        got += 1;
                    }
                    None => {}
                }
            }
            let mut rawline: Option<Vec<u8>> = None;
            if got == 5 {
                // stock: %o%o%o then %[^\n] (assembled, dm, ds; text starts
                // at the delimiter the last %o left behind).
                let mut ok = true;
                for f in 4..7 {
                    match ms.o() {
                        Some(x) => v[f] = x,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                    got += 1;
                }
                if ok {
                    rawline = ms.set(&|c| c != b'\n');
                    if rawline.is_some() {
                        got += 1;
                    }
                }
            }
            if got != 9 {
                writeln!(w, "Ill-formed source-table line: {}", buffer)?;
                return Err(fatal());
            }
            let rawline = rawline.unwrap();
            // line = strcpy(rawline + 1): drop the leading delimiter char
            let line = String::from_utf8_lossy(&rawline[1.min(rawline.len())..]).to_string();
            if check_address(w, v[0], v[1], v[2], v[3])? {
                return Err(fatal());
            }
            out.push(SourceLine {
                line,
                module: v[0],
                sector: v[1],
                syllable: v[2],
                loc: v[3],
                line_number,
                assembled: v[4],
                dm: v[5],
                ds: v[6],
            });
        }
        Ok(())
    }

    // sortTables() tier: stable sort (glibc qsort's partition order is
    // irrelevant here — every comparator tie is fully duplicate-equal),
    // then the stock adjacent-dedup walk.
    fn cmp_addr_key(a: (u32, u32, u32, u32), b: (u32, u32, u32, u32)) -> std::cmp::Ordering {
        a.cmp(&b)
    }

    pub fn sort_dedup_symbols(symbols: &mut Vec<Symbol>) {
        symbols.sort_by(|x, y| {
            cmp_addr_key(
                (x.module, x.sector, x.syllable, x.loc),
                (y.module, y.sector, y.syllable, y.loc),
            )
            .then_with(|| x.name.as_bytes().cmp(y.name.as_bytes()))
        });
        if symbols.is_empty() {
            return;
        }
        let eq = |a: &Symbol, b: &Symbol| {
            a.module == b.module
                && a.sector == b.sector
                && a.syllable == b.syllable
                && a.loc == b.loc
                && a.name == b.name
        };
        let mut j = 0usize;
        for i in 0..symbols.len() {
            if !eq(&symbols[j], &symbols[i]) {
                j += 1;
                if i != j {
                    symbols.swap(j, i);
                }
            }
        }
        symbols.truncate(j + 1);
    }

    pub fn sort_dedup_src(lines: &mut Vec<SourceLine>) {
        lines.sort_by(|x, y| {
            cmp_addr_key(
                (x.module, x.sector, x.syllable, x.loc),
                (y.module, y.sector, y.syllable, y.loc),
            )
            .then_with(|| x.line.as_bytes().cmp(y.line.as_bytes()))
        });
        if lines.is_empty() {
            return;
        }
        let eq = |a: &SourceLine, b: &SourceLine| {
            a.module == b.module
                && a.sector == b.sector
                && a.syllable == b.syllable
                && a.loc == b.loc
                && a.line == b.line
        };
        let mut j = 0usize;
        for i in 0..lines.len() {
            if !eq(&lines[j], &lines[i]) {
                j += 1;
                if i != j {
                    lines.swap(j, i);
                }
            }
        }
        lines.truncate(j + 1);
    }

    fn parse_oct(s: &str) -> Option<u32> {
        u32::from_str_radix(s.trim(), 8).ok()
    }

    /// Mirror of `checkAddress()`: prints the first range message and the
    /// caller aborts. Returns Ok(true) = fatal.
    pub fn check_address<W: Write>(w: &mut W, m: u32, s: u32, sy: u32, l: u32) -> std::io::Result<bool> {
        if m > 0o7 {
            writeln!(w, "Module out of range: 0{:o}", m)?;
            return Ok(true);
        }
        if s > 0o17 {
            writeln!(w, "Sector out of range: 0{:o}", s)?;
            return Ok(true);
        }
        if sy > 2 {
            writeln!(w, "Syllable out of range: 0{:o}", sy)?;
            return Ok(true);
        }
        if l > 0o377 {
            writeln!(w, "Location out of range: 0{:o}", l)?;
            return Ok(true);
        }
        Ok(false)
    }
}

/// Stock `state_t` core-image size (offsetof probe against pinned yaLVDC.h).
pub const STATE_BYTES: usize = 399556;

fn put32(b: &mut Vec<u8>, off: usize, v: i32) {
    let x = v.to_le_bytes();
    b[off] = x[0];
    b[off + 1] = x[1];
    b[off + 2] = x[2];
    b[off + 3] = x[3];
}
fn get32(b: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// Serialize to the stock `fwrite(&state, sizeof(state), 1, fp)` byte layout
/// (little-endian ints, gaps zero). Offsets pinned by C offsetof probe.
pub fn pack_state(st: &State) -> Vec<u8> {
    let mut b = vec![0u8; STATE_BYTES];
    put32(&mut b, 4, st.hop);
    put32(&mut b, 8, st.acc as i32);
    put32(&mut b, 12, st.pq as i32);
    put32(&mut b, 16, st.pq_pend1 as i32);
    put32(&mut b, 20, st.pq_pend2 as i32);
    put32(&mut b, 24, st.mpy_div_count);
    put32(&mut b, 28, st.hop_saver as i32);
    let mut o = 32usize;
    for m in st.core.iter() {
        for sec in m.iter() {
            for sy in sec.iter() {
                for c in sy.iter() {
                    put32(&mut b, o, *c);
                    o += 4;
                }
            }
        }
    }
    for (base, arr) in [(393248usize, &st.pio[..]), (395296, &st.cio[..]), (397344, &st.prs[..])] {
        for (i, v) in arr.iter().enumerate() {
            put32(&mut b, base + 4 * i, *v);
        }
    }
    put32(&mut b, 399392, st.pending.pending);
    put32(&mut b, 399396, st.pending.instruction as i32);
    put32(&mut b, 399400, st.pending.pending_hop);
    put32(&mut b, 399404, st.pending.next_hop);
    put32(&mut b, 399408, st.rtc_divider);
    put32(&mut b, 399412, st.timer_divider);
    put32(&mut b, 399416, st.pio_change);
    put32(&mut b, 399420, st.cio_change);
    put32(&mut b, 399424, st.prs_change);
    put32(&mut b, 399428, st.pio_change_full);
    put32(&mut b, 399432, st.last_hop);
    put32(&mut b, 399436, st.last_instruction as i32);
    put32(&mut b, 399440, st.busy_count_plotter);
    put32(&mut b, 399520, st.last_was_printer);
    for (i, v) in st.prs_delayed_parity.iter().enumerate() {
        put32(&mut b, 399524 + 4 * i, *v);
    }
    put32(&mut b, 399544, st.prs_parity_delay_count);
    put32(&mut b, 399548, st.inhibit250);
    put32(&mut b, 399552, st.inhibit_interrupt_cycles);
    b
}

/// Inverse of [`pack_state`]; fields outside the pinned map read back 0.
pub fn unpack_state(b: &[u8]) -> State {
    let mut st = State::new();
    st.hop = get32(b, 4);
    st.acc = get32(b, 8) as u32;
    st.pq = get32(b, 12) as u32;
    st.pq_pend1 = get32(b, 16) as u32;
    st.pq_pend2 = get32(b, 20) as u32;
    st.mpy_div_count = get32(b, 24);
    st.hop_saver = get32(b, 28) as u32;
    let mut o = 32usize;
    for m in st.core.iter_mut() {
        for sec in m.iter_mut() {
            for sy in sec.iter_mut() {
                for c in sy.iter_mut() {
                    *c = get32(b, o);
                    o += 4;
                }
            }
        }
    }
    for (base, arr) in [(393248usize, &mut st.pio[..]), (395296, &mut st.cio[..]), (397344, &mut st.prs[..])] {
        for (i, v) in arr.iter_mut().enumerate() {
            *v = get32(b, base + 4 * i);
        }
    }
    st.pending.pending = get32(b, 399392);
    st.pending.instruction = get32(b, 399396) as i16;
    st.pending.pending_hop = get32(b, 399400);
    st.pending.next_hop = get32(b, 399404);
    st.rtc_divider = get32(b, 399408);
    st.timer_divider = get32(b, 399412);
    st.pio_change = get32(b, 399416);
    st.cio_change = get32(b, 399420);
    st.prs_change = get32(b, 399424);
    st.pio_change_full = get32(b, 399428);
    st.last_hop = get32(b, 399432);
    st.last_instruction = get32(b, 399436) as i16;
    st.busy_count_plotter = get32(b, 399440);
    st.last_was_printer = get32(b, 399520);
    for (i, v) in st.prs_delayed_parity.iter_mut().enumerate() {
        *v = get32(b, 399524 + 4 * i);
    }
    st.prs_parity_delay_count = get32(b, 399544);
    st.inhibit250 = get32(b, 399548);
    st.inhibit_interrupt_cycles = get32(b, 399552);
    st
}

/// Mirror of readWriteCore.c's post-read sanity sweep ("corrupted" verdict).
pub fn core_corrupted(st: &State) -> bool {
    for m in 0..8 {
        for sec in 0..0o20 {
            for loc in 0..0o400 {
                for sy in 0..3 {
                    let v = st.core[m][sec][sy][loc];
                    if v == -1 {
                        continue;
                    }
                    if v < 0 {
                        return true;
                    }
                    match sy {
                        0 => {
                            if v > 0o77777 || (v & 0o40001) != 0 {
                                return true;
                            }
                        }
                        1 => {
                            if v > 0o77777 || (v & 0o3) != 0 {
                                return true;
                            }
                        }
                        _ => {
                            if v > 0o777777777i32
                                || (v & 1) != 0
                                || st.core[m][sec][0][loc] != -1
                                || st.core[m][sec][1][loc] != -1
                            {
                                return true;
                            }
                        }
                    }
                }
            }
        }
    }
    false
}

/// The LVDC engine. `ptc` selects PTC-mode vs LVDC-mode decode arms
/// (stock global `ptc`); `dump_pr` appends the probe PR fold column.
pub struct Lvdc {
    pub st: State,
    pub cycle_count: u64,
    pub instruction_count: u64,
    pub panel_pause: i32,
    pub printer_octal_mode: i32,
    pub ptc: bool,
    pub dump_pr: bool,
    /// gdbInterface.c file-static `disassemblyState` (REPL tier).
    pub dis: crate::repl::DisState,
    pub typewriter_chars_in_line: i32,
}

// processInterruptsAndIO.c tables
const PATN: [i32; 64] = [
    0o0000010000 >> 1, 0o177000000 >> 1, 0o067000000 >> 1, 0o076000000 >> 1,
    0o127000000 >> 1, 0o136000000 >> 1, 0o026000000 >> 1, 0o037000000 >> 1,
    0o117000000 >> 1, 0o106000000 >> 1, 0o016000000 >> 1, 0o007000000 >> 1,
    0o517000000 >> 1, 0o106000000 >> 1, 0o016000000 >> 1, 0o007000000 >> 1,
    0o163000000 >> 1, 0o172000000 >> 1, 0o062000000 >> 1, 0o073000000 >> 1,
    0o122000000 >> 1, 0o133000000 >> 1, 0o023000000 >> 1, 0o032000000 >> 1,
    0o112000000 >> 1, 0o103000000 >> 1, 0o032000000 >> 1, 0o002000000 >> 1,
    0o112000000 >> 1, 0o103000000 >> 1, 0o163000000 >> 1, 0o002000000 >> 1,
    0o165000000 >> 1, 0o174000000 >> 1, 0o064000000 >> 1, 0o075000000 >> 1,
    0o124000000 >> 1, 0o135000000 >> 1, 0o025000000 >> 1, 0o034000000 >> 1,
    0o114000000 >> 1, 0o105000000 >> 1, 0o034000000 >> 1, 0o004000000 >> 1,
    0o114000000 >> 1, 0o105000000 >> 1, 0o165000000 >> 1, 0o004000000 >> 1,
    0o160000000 >> 1, 0o171000000 >> 1, 0o061000000 >> 1, 0o070000000 >> 1,
    0o121000000 >> 1, 0o130000000 >> 1, 0o020000000 >> 1, 0o031000000 >> 1,
    0o111000000 >> 1, 0o100000000 >> 1, 0o031000000 >> 1, 0o001000000 >> 1,
    0o111000000 >> 1, 0o100000000 >> 1, 0o160000000 >> 1, 0o001000000 >> 1,
];
const PATN134: [i32; 6] = [
    0o0000010000 >> 1, 0o0000040000 >> 1, 0o0000100000 >> 1, 0o0000200000 >> 1,
    0o0000020000 >> 1, 0o0000400000 >> 1,
];
const UPCASE: [i32; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1,
];

fn native(w: u32) -> i32 {
    let w = w & DATA_WORD_MASK;
    if w & SIGN != 0 {
        (w | !DATA_WORD_MASK) as i32
    } else {
        w as i32
    }
}
fn word(i: i32) -> u32 {
    (i as u32) & DATA_WORD_MASK
}

// runOneInstruction.c mpyDelta1/mpyDelta2 (radix-4 multiplication steps).
fn mpy_delta1(multiplier: i32, multiplicand: i32) -> i64 {
    match (multiplier & 0o7) as u8 {
        0o1 | 0o2 => 2 * multiplicand as i64,
        0o3 => 4 * multiplicand as i64,
        0o4 => -4 * multiplicand as i64,
        0o5 | 0o6 => -2 * multiplicand as i64,
        _ => 0,
    }
}
fn mpy_delta2(multiplier: i32, multiplicand: i32) -> i64 {
    match ((multiplier >> 2) & 0o7) as u8 {
        0o1 | 0o2 => 8 * multiplicand as i64,
        0o3 => 16 * multiplicand as i64,
        0o4 => -16 * multiplicand as i64,
        0o5 | 0o6 => -8 * multiplicand as i64,
        _ => 0,
    }
}

pub(crate) fn parse_hop(h: i32, ptc: bool) -> Result<Hop, ()> {
    // stock parseHopConstant: !ptc rejects bit 0100000; ptc rejects 03300003
    let bad = if ptc { (h as u32) & 0o3300003 != 0 } else { (h as u32) & 0o100000 != 0 };
    if bad {
        return Err(());
    }
    let h = h as u32;
    Ok(Hop {
        im: (((h >> 25) & 1) | ((h << 1) & 6)) as u8,
        is: ((h >> 2) & 0o17) as u8,
        s: ((h >> 6) & 1) as u8,
        loc: ((h >> 7) & 0o377) as u8,
        dupdn: ((h >> 16) & 1) as u8,
        dm: ((h >> 17) & 7) as u8,
        ds: ((h >> 20) & 0o17) as u8,
        dupin: ((h >> 24) & 1) as u8,
    })
}

// NOTES: runOneInstruction.c:158-176 formHopConstant validates its int fields
// verbatim; `loc > 0o377` is dead on the u8 port field but kept transcription-faithful.
#[allow(clippy::absurd_extreme_comparisons)]
fn form_hop(h: &Hop) -> Result<u32, ()> {
    if h.im > 7 || h.is > 0o17 || h.s > 1 || h.loc > 0o377 || h.dupdn > 1 || h.dm > 7 || h.ds > 0o17 || h.dupin > 1 {
        return Err(());
    }
    let mut c = ((h.im >> 1) & 3) as u32 | ((h.im & 1) as u32) << 25;
    c |= (h.is as u32) << 2;
    c |= (h.s as u32) << 6;
    c |= (h.loc as u32) << 7;
    c |= (h.dupdn as u32) << 16;
    c |= (h.dm as u32) << 17;
    c |= (h.ds as u32) << 20;
    c |= (h.dupin as u32) << 24;
    Ok(c)
}

impl Lvdc {
    pub fn new(st: State) -> Self {
        Lvdc { st, cycle_count: 0, instruction_count: 0, panel_pause: 0, printer_octal_mode: 0, ptc: true, dump_pr: false, typewriter_chars_in_line: 0, dis: crate::repl::DisState::default() }
    }

    /// Stock main() boot (cold-start path) + probe contract.
    pub fn boot(st: State, ptc: bool) -> Self {
        let mut l = Lvdc::new(st);
        l.ptc = ptc;
        l.st.hop_saver = 0;
        l.st.hop = 0;
        l
    }

    pub(crate) fn fetch_data<W: Write>(&mut self, w: &mut W, module: u8, residual: u8, sector: u8, loc: u8) -> Result<u32, ()> {
        let (mut module, mut sector) = (module as usize, sector as usize);
        let loc = loc as usize;
        if residual != 0 {
            if !self.ptc && loc == 0o375 {
                return Ok(self.st.pq as u32); // PQ register, not memory
            }
            sector = 0o17;
            if self.ptc {
                module = 0; // ptc
            }
        }
        let mut data = self.st.core[module][sector][2][loc];
        if data == EMPTY {
            let fetch1 = self.st.core[module][sector][1][loc];
            let fetch0 = self.st.core[module][sector][0][loc];
            if fetch0 == EMPTY && fetch1 == EMPTY {
                let _ = write!(w, "Fetching data from empty location {:o}-{:02o}-{:03o}\n", module, sector, loc);
                if !self.ptc {
                    return Err(()); // LVDC: fatal (stock runStepN=0; goto done)
                }
                // ptc: not fatal, data = 0
                data = 0;
            } else {
                let (f0, f1) = (if fetch0 == EMPTY { 0 } else { fetch0 }, if fetch1 == EMPTY { 0 } else { fetch1 });
                data = (f1 << 13) + f0;
            }
        }
        Ok(data as u32)
    }

    fn store_data(&mut self, module: u8, residual: u8, sector: u8, loc: u8, mut data: u32) {
        let (mut module, mut sector) = (module as usize, sector as usize);
        let loc = loc as usize;
        if residual != 0 {
            if loc == 0o375 {
                self.st.pq = data;
                return;
            } else if loc == 0o376 || loc == 0o377 {
                data = self.st.hop_saver;
            }
            if self.ptc {
                module = 0; // ptc
            }
            sector = 0o17;
        }
        self.st.core[module][sector][2][loc] = data as i32;
        if self.st.core[module][sector][1][loc] != EMPTY || self.st.core[module][sector][0][loc] != EMPTY {
            self.st.core[module][sector][1][loc] = EMPTY;
            self.st.core[module][sector][0][loc] = EMPTY;
        }
    }

    pub(crate) fn fetch_instruction<W: Write>(&mut self, w: &mut W, module: u8, sector: u8, syllable: u8, loc: u8) -> Result<u16, ()> {
        let (m, s) = (module as usize, sector as usize);
        let mut v = self.st.core[m][s][syllable as usize][loc as usize];
        if v == EMPTY {
            v = self.st.core[m][s][2][loc as usize];
            if v == EMPTY {
                let _ = write!(w, "Cannot fetch instruction from empty address {:o}-{:02o}-{:o}-{:03o}.\n", m, s, syllable, loc);
                return Err(());
            }
            if syllable == 1 {
                v >>= 13;
            }
            v &= 0o17777;
        }
        Ok(v as u16)
    }

    pub fn check_for_interrupts(&mut self) {
        if self.st.master_interrupt_latch == 0 {
            if self.ptc {
                let mut latch = self.st.cio[0o154] as u32;
                let mut inhibit = self.st.interrupt_inhibit_latches as u32;
                let mut i = 0;
                while i < 16 {
                    if latch & 0o200000000 != 0 && inhibit & 1 == 0 {
                        break;
                    }
                    latch = latch.wrapping_shl(1);
                    inhibit >>= 1;
                    i += 1;
                }
                if i < 16 {
                    self.st.master_interrupt_latch = 1;
                    self.st.pending_interrupt_index = i;
                }
            } else {
                // stock LVDC: latch vs inhibit, no index scan.
                if self.st.pio[0o137] & !(self.st.pio[0o072] << 1) != 0 {
                    self.st.master_interrupt_latch = 1;
                    self.st.pending_interrupt_index = 0;
                }
            }
        } else if self.st.master_interrupt_latch == 1 {
            if self.st.inhibit_interrupt_cycles == 0 {
                self.st.master_interrupt_latch = 2;
                self.st.pending.next_hop = self.st.hop;
                self.st.pending.pending = 1;
                self.st.pending.pending_hop = self.st.pending.next_hop;
                self.st.pending.instruction = (0o00020 | (self.st.pending_interrupt_index << 5)) as i16;
            }
        }
    }

    /// One stock runOneInstruction() call. Returns (ret, cyclesUsed).
    pub fn run_one_instruction<W: Write>(&mut self, w: &mut W) -> (i32, i32) {
        let mut delta_cycles: i32 = 1;
        let mut next_loc: i32 = 0;
        let mut next_s: i32 = 0;
        let mut save_loc: i32 = 0; // pinned 0 on non-branch (see plan doc)
        let mut is_hop = false;
        let mut raw: Hop;
        let mut instruction: u16;

        loop {
            // ---- reenterForEXM: ----
            if self.st.inhibit_interrupt_cycles > 0 {
                self.st.inhibit_interrupt_cycles -= 1;
            }
            if self.st.mpy_div_count > 0 {
                self.st.mpy_div_count -= 1;
                if self.st.mpy_div_count > 0 {
                    self.st.pq = self.st.pq_pend1;
                } else {
                    self.st.pq = self.st.pq_pend2;
                }
            }
            let mut hop_structure: Hop;
            if self.st.pending.pending != 0 {
                self.st.pending.pending = 0;
                self.st.hop = self.st.pending.pending_hop;
                hop_structure = match parse_hop(self.st.hop, self.ptc) {
                    Ok(h) => h,
                    Err(_) => {
                        let _ = writeln!(w, "Cannot interpret current instruction address (HOP={:09o})", self.st.hop as u32);
                        return (1, 0);
                    }
                };
                let raw_h = match parse_hop(self.st.pending.next_hop, self.ptc) {
                    Ok(h) => h,
                    Err(_) => {
                        let _ = writeln!(w, "Cannot interpret next instruction address (HOP={:09o})", self.st.pending.next_hop as u32);
                        return (1, 0);
                    }
                };
                next_loc = raw_h.loc as i32;
                next_s = raw_h.s as i32;
                instruction = self.st.pending.instruction as u16;
                raw = raw_h;
            } else {
                hop_structure = match parse_hop(self.st.hop, self.ptc) {
                    Ok(h) => h,
                    Err(_) => {
                        let _ = writeln!(w, "Cannot interpret current instruction address (HOP={:09o})", self.st.hop as u32);
                        return (1, 0);
                    }
                };
                raw = hop_structure;
                next_loc = hop_structure.loc as i32;
                next_s = hop_structure.s as i32;
                if hop_structure.loc != 0o377 {
                    next_loc += 1;
                }
                instruction = match self.fetch_instruction(w, hop_structure.im, hop_structure.is, hop_structure.s, hop_structure.loc) {
                    Ok(i) => i,
                    Err(_) => return (1, 0),
                };
            }
            let rawest0 = raw; // C memcpy of rawHopStructure at fetch time
            self.st.ri_last_instruction = instruction as i32;
            self.st.last_instruction = instruction as i16;

            let op = (instruction & 0o17) as u8;
            let a9 = ((instruction >> 4) & 1) as u8;
            let operand = ((instruction >> 5) & 0o377) as u8;
            let a8 = ((operand >> 7) & 1) as u8;
            let residual = a9;
            let operand9 = (operand as u16) | ((a9 as u16) << 8);
            is_hop = false;

            // ---- decode ----
            match op {
                0o000 => {
                    // HOP
                    is_hop = true;
                    self.st.inhibit_interrupt_cycles = 1;
                    match self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        Ok(f) => {
                            self.st.last_hop = self.st.hop;
                            self.st.hop = f as i32;
                            save_loc = next_loc;
                        }
                        Err(_) => {
                            let _ = writeln!(w, "HOP to empty location");
                            return (1, 0);
                        }
                    }
                }
                0o002 => {
                    // SUB
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc = word(native(self.st.acc).wrapping_sub(native(f)));
                    } else {
                        return (1, 0);
                    }
                }
                0o003 if self.ptc => {
                    // RSU (ptc)
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc = word(native(f).wrapping_sub(native(self.st.acc)));
                    } else {
                        return (1, 0);
                    }
                }
                0o003 => {
                    // DIV (LVDC): stock non-restoring division, bit at a time.
                    let f = match self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        Ok(f) => f,
                        Err(_) => return (1, 0),
                    };
                    let mut remainder = native(self.st.acc);
                    let divisor = native(f);
                    let mut quotient: i32 = 0;
                    for _ in 0..24 {
                        if (remainder >= 0 && divisor >= 0) || (remainder < 0 && divisor < 0) {
                            quotient = (quotient | 1) << 1;
                            remainder = (remainder << 1) - divisor;
                        } else {
                            quotient = quotient << 1;
                            remainder = (remainder << 1) + divisor;
                        }
                    }
                    quotient = (quotient << 1) ^ 0o200000000;
                    self.st.pq_pend1 = 0;
                    self.st.pq_pend2 = word(quotient);
                    self.st.mpy_div_count = 8;
                    self.st.inhibit_interrupt_cycles = 8;
                }
                0o004 => {
                    // TNZ
                    if self.st.acc != 0 {
                        save_loc = next_loc;
                        next_loc = operand as i32;
                        next_s = residual as i32;
                        self.st.last_hop = self.st.hop;
                    }
                }
                0o006 => {
                    // AND
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc &= f;
                    } else {
                        return (1, 0);
                    }
                }
                0o007 => {
                    // ADD
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc = word(native(self.st.acc).wrapping_add(native(f)));
                    } else {
                        let _ = writeln!(w, "Failed");
                        return (1, 0);
                    }
                }
                0o010 => {
                    // TRA
                    save_loc = next_loc;
                    next_loc = operand as i32;
                    next_s = residual as i32;
                    self.st.last_hop = self.st.hop;
                }
                0o015 if self.ptc => {
                    // XOR (ptc; LVDC-mode XOR is op 011)
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc ^= f;
                    } else {
                        return (1, 0);
                    }
                }
                0o015 => {
                    // RSU (LVDC)
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc = word(native(f).wrapping_sub(native(self.st.acc)));
                    } else {
                        return (1, 0);
                    }
                }
                0o011 if !self.ptc => {
                    // XOR (LVDC; PTC-mode XOR is op 015 — stock leaves PTC
                    // op 011 to the implementation-error fallthrough)
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc ^= f;
                    } else {
                        return (1, 0);
                    }
                }
                0o012 => {
                    // PIO
                    if (operand9 & 3) == 3 {
                        self.st.acc = self.st.pio[operand9 as usize] as u32;
                    } else {
                        self.st.pio_change = if self.ptc {
                            operand9 as i32 // ptc keeps the 9-bit channel
                        } else {
                            (operand & 0o177) as i32 // LVDC masks off A9
                        };
                        self.st.pio_change_full = operand9 as i32;
                        let source = if a8 == 0 {
                            self.st.acc
                        } else {
                            self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand).unwrap_or(0)
                        };
                        self.st.pio[self.st.pio_change as usize] = source as i32;
                    }
                }
                0o013 => {
                    // STO
                    self.store_data(hop_structure.dm, residual, hop_structure.ds, operand, self.st.acc);
                }
                0o014 => {
                    // TMI
                    if self.st.acc & SIGN != 0 {
                        save_loc = next_loc;
                        next_loc = operand as i32;
                        next_s = residual as i32;
                        self.st.last_hop = self.st.hop;
                    }
                }
                0o016 if self.ptc && a8 == 1 => {
                    // CDS (ptc)
                    raw.dm = ((operand >> 4) & 1) as u8;
                    raw.ds = (operand & 0o17) as u8;
                }
                0o016 if !self.ptc && a9 == 0 => {
                    // CDS (LVDC)
                    raw.dm = ((operand >> 1) & 7) as u8;
                    raw.ds = ((operand >> 4) & 0o17) as u8;
                    raw.dupdn = (operand & 1) as u8;
                }
                0o016 if self.ptc && a8 == 0 => {
                    // SHF (ptc)
                    let direction = operand & 0o100;
                    let sign = self.st.acc & SIGN;
                    if direction != 0 {
                        let n = operand & 0o77;
                        let shift: u32 = match n {
                            0o001 => 1,
                            0o002 => 2,
                            0o004 => 3,
                            0o010 => 4,
                            0o020 => 5,
                            0o040 => 6,
                            _ => {
                                let _ = writeln!(w, "Illegal SHF instruction");
                                return (1, 0);
                            }
                        };
                        let mut a = sign;
                        for k in 1..shift {
                            a |= sign >> k;
                        }
                        self.st.acc = (a | (self.st.acc >> shift)) & DATA_WORD_MASK;
                    } else {
                        let shift: u32 = match operand & 0o77 {
                            0o001 => 1,
                            0o002 => 2,
                            0o004 => 3,
                            0o010 => 4,
                            0o020 => 5,
                            0o040 => 6,
                            _ => {
                                let _ = writeln!(w, "Illegal SHF instruction");
                                return (1, 0);
                            }
                        };
                        self.st.acc = self.st.acc << shift & DATA_WORD_MASK;
                    }
                }
                0o016 if !self.ptc && a8 == 0 => {
                    // SHF (LVDC): operand selects the variant directly.
                    let sign = self.st.acc & SIGN;
                    self.st.acc = match operand {
                        0o000 => 0,
                        0o001 => sign | (self.st.acc >> 1),
                        0o002 => sign | (sign >> 1) | (self.st.acc >> 2),
                        0o020 => self.st.acc << 1,
                        0o040 => self.st.acc << 2,
                        _ => {
                            let _ = writeln!(w, "Illegal SHF instruction");
                            return (1, 0);
                        }
                    } & DATA_WORD_MASK;
                }
                0o016 if !self.ptc && a8 == 1 => {
                    // EXM (LVDC): fetch sector-017 instruction, splice modifier
                    // bits, execute it immediately via the pending re-entry loop.
                    const LOCS: [u8; 4] = [0o200, 0o240, 0o300, 0o340];
                    const SECS: [u8; 8] = [0o04, 0o14, 0o05, 0o15, 0o06, 0o16, 0o07, 0o17];
                    let mod_bits = operand & 0o17;
                    let syllable = (operand >> 4) & 1;
                    let loc = LOCS[((operand >> 5) & 3) as usize];
                    let mut ins = match self.fetch_instruction(w, hop_structure.dm, 0o17, syllable, loc) {
                        Ok(i) => i,
                        Err(_) => return (1, 0),
                    };
                    let ds_index = ((ins >> 4) & 7) as usize;
                    ins = (ins & !0o160) | ((mod_bits as u16) << 5);
                    self.st.pending.instruction = ins as i16;
                    raw.loc = next_loc as u8;
                    raw.s = next_s as u8;
                    self.st.pending.next_hop = match form_hop(&raw) {
                        Ok(c) => c as i32,
                        Err(_) => return (1, 0),
                    };
                    let mut ph = Hop {
                        im: hop_structure.dm,
                        is: 0o17,
                        s: syllable,
                        loc,
                        dupdn: raw.dupdn,
                        dm: hop_structure.dm,
                        ds: SECS[ds_index],
                        dupin: raw.dupin,
                    };
                    self.st.pending.pending_hop = match form_hop(&mut ph) {
                        Ok(c) => c as i32,
                        Err(_) => return (1, 0),
                    };
                    self.st.pending.pending = 1;
                    delta_cycles += 1;
                    continue; // goto reenterForEXM
                }
                0o017 => {
                    // CLA
                    if let Ok(f) = self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        self.st.acc = f;
                    } else {
                        return (1, 0);
                    }
                }
                // PTC-mode PRS (op 001) and CIO (op 005):
                0o001 if self.ptc => {
                    let data;
                    if residual == 0 || (residual == 1 && operand <= 0o373) {
                        match self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                            Ok(f) => {
                                self.st.acc = f;
                                data = f;
                            }
                            Err(_) => return (1, 0),
                        }
                    } else if residual == 1 && operand == 0o374 {
                        data = 0o77;
                    } else if residual == 1 && operand == 0o375 {
                        data = self.st.acc;
                    } else {
                        return (1, 0);
                    }
                    let location = (operand as usize) | ((residual as usize) << 8);
                    self.st.prs[location] = data as i32;
                    self.st.prs_change = location as i32;
                    self.st.cio264_buffer = self.st.cio[0o264];
                    self.st.last_was_printer = 1;
                }
                0o001 | 0o005 if !self.ptc => {
                    // MPY / MPH (LVDC): stock radix-4 partial-product loop.
                    let f = match self.fetch_data(w, hop_structure.dm, residual, hop_structure.ds, operand) {
                        Ok(f) => f,
                        Err(_) => return (1, 0),
                    };
                    let mut multiplier = ((self.st.acc >> 1) & !1) as i32;
                    let multiplicand = native(f) & !3;
                    let mut dummy: i64 = 0;
                    for i in 0..6u8 {
                        dummy += mpy_delta2(multiplier, multiplicand) + mpy_delta1(multiplier, multiplicand);
                        dummy >>= 4;
                        multiplier >>= 4;
                        if i == 2 {
                            self.st.pq_pend1 = (dummy & DATA_WORD_MASK as i64) as u32;
                        }
                    }
                    self.st.pq_pend2 = (dummy & DATA_WORD_MASK as i64) as u32;
                    if op == 0o005 {
                        delta_cycles = 5;
                        self.st.mpy_div_count = 1;
                        self.st.acc = self.st.pq_pend2;
                        self.st.inhibit_interrupt_cycles = 1;
                    } else {
                        self.st.mpy_div_count = 4;
                        self.st.inhibit_interrupt_cycles = 5;
                    }
                }
                0o005 if self.ptc => {
                    // CIO (ptc)
                    let o9 = operand9 as usize;
                    if o9 == 0o154 || o9 == 0o214 || o9 == 0o220 || o9 == 0o175 {
                        self.st.acc = self.st.cio[o9] as u32;
                        if o9 == 0o214 {
                            self.st.acc |= (self.st.prog_reg_a17_22 | self.st.bb_printer | self.st.bb_plotter | self.st.bb_typewriter) as u32;
                            if self.st.cio[0o210] & 8 != 0 {
                                self.st.acc |= 1;
                            }
                            if self.st.cio[0o210] & 16 != 0 {
                                self.st.acc |= 1;
                            }
                        } else if o9 == 0o154 {
                            if self.st.last_was_printer != 0 {
                                self.st.acc |= self.st.cio210_carr_busy as u32;
                            } else {
                                self.st.acc |= (self.st.cio210_carr_busy & !0o0000400000) as u32;
                            }
                            if self.st.prs_parity_delay_count > 0 && self.st.prs_parity_delay_count < 4 {
                                self.st.acc = (self.st.acc & !0o0002000000) | self.st.prs_delayed_parity[self.st.prs_parity_delay_count as usize] as u32;
                            }
                            if (self.st.cio264_buffer & 2) != 0 && (self.st.cio[0o210] & 4) == 0 {
                                if self.printer_octal_mode != 0 {
                                    self.st.acc |= 0o0000400000 | (((self.st.cio264_buffer & 3) as u32) << 24);
                                } else {
                                    self.st.acc |= 0o100000000;
                                }
                            }
                        }
                    } else {
                        self.st.cio_change = operand9 as i32;
                        self.st.cio[o9] = self.st.acc as i32;
                    }
                    if operand == 0o001 {
                        self.st.acc = self.st.ai3_shifter as u32;
                    }
                }
                _ => {
                    let _ = writeln!(w, "Implementation error");
                    return (1, 0);
                }
            }

            raw.loc = next_loc as u8;
            raw.s = next_s as u8;
            if !is_hop {
                match form_hop(&raw) {
                    Ok(c) => self.st.hop = c as i32,
                    Err(_) => return (1, 0),
                }
            }
            let mut rawest = rawest0;
            rawest.loc = save_loc as u8;
            self.st.hop_saver = match form_hop(&rawest) {
                Ok(c) => c,
                Err(_) => EMPTY as u32,
            };
            // NOTES: stock bumps deltaCycleCount only via the reenterForEXM label
            // (runOneInstruction.c:573); the no-op marks that re-entry point.
            #[allow(clippy::self_assignment)]
            {
                delta_cycles = delta_cycles; // EXM re-entry would ++ here (LVDC-mode only)
            }
            break;
        }
        (0, delta_cycles)
    }

    /// Mirror of processPTCInterruptsAndIO() (pendingVirtualWireActivity = no-op).
    pub fn process_ptc_io<W: Write>(&mut self, w: &mut W) -> i32 {
        let st = &mut self.st;
        let last_interrupt_latch = st.cio[0o154];
        if st.pio_change != -1 {
            let channel = st.pio_change;
            let payload = st.pio[channel as usize];
            let latch = &mut st.cio[0o154];
            let set = |bit: i32, l: &mut i32| *l |= bit;
            match channel {
                0o000 => *latch = 0,
                0o001 => set(0o200000000, latch),
                0o002 => set(0o100000000, latch),
                0o004 => set(0o040000000, latch),
                0o010 => set(0o020000000, latch),
                0o020 => set(0o010000000, latch),
                0o040 => set(0o004000000, latch),
                0o100 => set(0o002000000, latch),
                0o200 => set(0o001000000, latch),
                0o400 => set(0o000400000, latch),
                _ => {}
            }
            if !(0..=9).contains(&match channel {
                0o000 | 0o001 | 0o002 | 0o004 | 0o010 | 0o020 | 0o040 | 0o100 | 0o200 | 0o400 => 0,
                _ => 10,
            }) {
                // morePIO: channel untouched downstream
            } else {
                let _ = payload;
                st.pio_change = -1;
            }
        } else if st.cio_change != -1 {
            let channel = st.cio_change;
            let payload = st.cio[channel as usize];
            if channel == 0o250 {
                if payload & 0o200000000 != 0 {
                    st.inhibit250 = 1;
                }
                if payload & 0o100000000 != 0 {
                    st.inhibit250 = 0;
                }
            }
            let mut fully_processed = false;
            if channel == 0o240 {
                if (st.cio[0o214] & (1 << 9)) != 0 {
                    let _ = writeln!(w, "PROG ERR ... pausing CPU.");
                    self.panel_pause = 2;
                }
            } else if channel == 0o234 {
                st.ai3_shifter = payload;
                fully_processed = true;
            } else {
                fully_processed = true; // default until proven 'moreCIO'
                if channel == 0o74 {
                    st.cio210_carr_busy &= !0o0000010000;
                }
                let remainder = channel % 4;
                let quotient = channel / 4;
                let mut latch = st.cio[0o154];
                macro_rules! setlatch {
                    ($n:expr) => {{
                        let n = $n;
                        if (1..=16).contains(&n) {
                            latch |= 1 << (26 - n);
                        }
                    }};
                }
                macro_rules! resett {
                    ($n:expr) => {{
                        let n = $n;
                        if (1..=16).contains(&n) {
                            latch &= !(1 << (26 - n));
                        }
                    }};
                }
                if remainder == 0 {
                    if channel == 0o000 {
                        st.interrupt_inhibit_latches |= payload & 0o77777;
                    } else if channel == 0o004 {
                        st.interrupt_inhibit_latches &= !(payload & 0o77777);
                    } else if channel <= 0o104 {
                        resett!(quotient - 1);
                        st.cio264_buffer &= !(1 << (quotient - 2));
                    } else if channel == 0o110 {
                        st.master_interrupt_latch = 0;
                    } else if channel == 0o120 || channel == 0o124 || channel == 0o130 {
                        let index = if channel == 0o120 {
                            (payload >> 20) & 0o77
                        } else if channel == 0o124 {
                            (payload >> 22) & 0o17
                        } else {
                            let mut ix = (payload >> 23) & 0o7;
                            if ix == 0 {
                                ix = 0o12;
                            }
                            ix
                        };
                        self.typewriter_chars_in_line += 1;
                        let char_case = UPCASE[index as usize];
                        if char_case != st.last_typewriter_char_case {
                            st.last_typewriter_char_case = char_case;
                            st.current_case_interrupt = if char_case != 0 { 0o200000000 } else { 0o100000000 };
                            latch |= st.current_case_interrupt;
                            st.case_change = 1;
                            st.current_typewriter_interrupt = PATN[index as usize];
                        } else {
                            latch |= PATN[index as usize];
                        }
                    } else if channel == 0o134 {
                        let bits = payload as u32;
                        for i in 0..6 {
                            if (bits << i) & 0o200000000 != 0 {
                                latch |= PATN134[i];
                                match i {
                                    0 => self.typewriter_chars_in_line += 1,
                                    4 => self.typewriter_chars_in_line = 80, // typewriterMargin
                                    5 => {
                                        self.typewriter_chars_in_line += 1;
                                        while self.typewriter_chars_in_line % 5 != 0 {
                                            self.typewriter_chars_in_line += 1;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    } else if channel == 0o210 {
                        st.prog_reg_a17_22 = (payload & 0o77) << 3;
                        if (payload & 0o35) != 0 && st.bb_printer == 0 {
                            st.bb_printer = 1;
                            st.busy_count_printer = 20; // MEDIUM_BUSY_CYCLES
                        } else if (payload & 0o35) == 0 && st.bb_printer != 0 {
                            st.bb_printer = 0;
                            st.busy_count_printer = 0;
                        }
                        if (payload & 0o5) == 0 && st.bb_typewriter != 0 {
                            st.bb_typewriter = 0;
                            st.busy_count_typewriter = 0;
                        }
                        if (payload & 4) != 0 {
                            st.cio210_carr_busy = 0o0001020000 >> 1;
                            latch |= PATN134[4];
                            st.bb_typewriter = 4;
                            self.typewriter_chars_in_line = 0;
                            st.busy_count_typewriter = 15; // SHORT_BUSY_CYCLES
                            st.busy_count_printer = 20;
                            st.busy_count_carriage_printer = 3;
                        }
                        if (payload & 32) != 0 {
                            latch = (latch & !0o377770000) | 0o305010000;
                            st.prs_delayed_parity[1] = 0;
                            st.prs_delayed_parity[2] = 0;
                            st.prs_delayed_parity[3] = 0;
                        }
                    } else if channel == 0o224 {
                        latch |= (payload & 0o377774000) | ((payload & 0o3777) << 15);
                    } else {
                        fully_processed = false; // moreCIO
                    }
                } else if remainder == 1 {
                    if channel <= 0o061 {
                        setlatch!(quotient + 3);
                    } else if channel <= 0o071 {
                        setlatch!(quotient - 4);
                    } else if channel <= 0o151 {
                        setlatch!(quotient - 0o16);
                    } else if channel <= 0o175 {
                        // SPARE: no processing
                    } else {
                        fully_processed = false;
                    }
                } else if remainder == 2 {
                    if channel <= 0o072 {
                        setlatch!(quotient + 1);
                    } else if channel == 0o076 {
                        setlatch!(11);
                    } else if channel == 0o102 {
                        setlatch!(13);
                    } else if channel <= 0o176 {
                        setlatch!(quotient - 0o20);
                    } else if channel == 0o202 {
                        setlatch!(12);
                    } else if channel == 0o206 {
                        setlatch!(14);
                    } else if channel <= 0o216 {
                        setlatch!(quotient - 0o41);
                    } else {
                        fully_processed = false;
                    }
                } else {
                    fully_processed = false; // remainder == 3
                }
                st.cio[0o154] = latch;
            }
            if fully_processed {
                st.cio_change = -1;
            }
        }
        if last_interrupt_latch != st.cio[0o154] {
            st.prs_parity_delay_count = 100;
        }
        // pendingVirtualWireActivity(): silent stub
        0
    }

    /// Mirror of processLVDAInterruptsAndIO() (pendingVirtualWireActivity = no-op).
    pub fn process_lvda_io(&mut self) {
        let st = &mut self.st;
        // RTC ticks once every 3 cycles; timers at half that rate.
        while st.rtc_divider >= 3 {
            st.rtc_divider -= 3;
            st.pio[0o103] = 0o377760000u32 as i32 | ((st.pio[0o103] + 1) & 0o17777);
            st.timer_divider = if st.timer_divider != 0 { 0 } else { 1 };
            if st.timer_divider != 0 {
                // Minor loop timer: counts down, wraps, latches on 0.
                st.pio[0o076] = (st.pio[0o076] - 1) & 0o17777;
                if st.pio[0o076] == 0 {
                    st.pio[0o137] |= 0o200000000;
                }
                // Switch-selector timer: counts to 0, no wrap.
                if st.pio[0o062] > 0 {
                    st.pio[0o062] -= 1;
                    if st.pio[0o062] == 0 {
                        st.pio[0o137] |= 0o100000000;
                    }
                }
            }
        }
        if st.pio_change != -1 {
            let channel = st.pio_change;
            let payload = st.pio[channel as usize];
            if channel == 0o032 {
                // Written 1-bits clear the interrupt register; latch always resets.
                st.pio[0o137] &= !(payload << 1);
                st.master_interrupt_latch = 0;
            }
        }
        st.pio_change = -1;
    }

    /// Stock runOneInstruction prologue (busy counters, ai3, parity,
    /// change latches) — shared by the probe co-run and the REPL step loop.
    pub fn repl_prologue(&mut self) {
        let st = &mut self.st;
        st.pio_change = -1;
        st.cio_change = -1;
        st.prs_change = -1;
        st.last_hop = -1;
        st.ri_last_hop = st.hop;
        if st.busy_count_plotter != 0 {
            st.busy_count_plotter -= 1;
            if st.busy_count_plotter == 0 {
                st.bb_plotter = 0;
            }
        }
        if st.busy_count_printer != 0 {
            st.busy_count_printer -= 1;
            if st.busy_count_printer == 0 {
                st.bb_printer = 0;
            }
        }
        if st.busy_count_carriage_printer != 0 && (st.cio[0o210] & 4) == 0 {
            st.busy_count_carriage_printer -= 1;
            if st.busy_count_carriage_printer == 0 {
                st.cio210_carr_busy = 0;
            }
        }
        if st.busy_count_typewriter != 0 && (st.cio[0o210] & 5) == 0 {
            st.busy_count_typewriter -= 1;
            if st.busy_count_typewriter == 0 {
                if st.case_change != 0 {
                    st.case_change = 0;
                    st.cio[0o154] |= st.current_typewriter_interrupt;
                    st.busy_count_typewriter = 1060; // CASE_CHANGE_BUSY_CYCLES
                } else {
                    st.bb_typewriter = 0;
                }
            }
        }
        st.ai3_shifter = (st.ai3_shifter << 1) & 0o377777777i32; // stock 0377777777 (26 bits)
        if st.prs_parity_delay_count < 3 {
            st.prs_parity_delay_count += 1;
        }
    }

    /// The probe loop (oracle dump contract). Runs `steps` steps or until halt.
    pub fn co_run<W: Write>(&mut self, w: &mut W, steps: u32) -> i32 {
        for i in 1..=steps {
            self.check_for_interrupts();
            // stock runOneInstruction prologue (busy counters, ai3, parity)
            self.repl_prologue();
            let (ret, cycles_used) = self.run_one_instruction(w);
            let cu = if ret != 0 { 0 } else { cycles_used };
            if ret == 0 {
                self.st.rtc_divider += cycles_used;
                self.cycle_count += cycles_used as u64;
                self.instruction_count += 1;
                if self.ptc {
                    self.process_ptc_io(w);
                } else {
                    self.process_lvda_io();
                }
            }
            let (ck, pk) = (fold_core(&self.st), fold_pio(&self.st));
            let st = &self.st;
            write!(
                w,
                "S {:05} HOP={:09o} ACC={:09o} PQ={:09o} SAV={:09o} INS={:05o} CU={:01} CY={:01} PD={:01} MPC={:01} IIC={:01} CK={:09o} PK={:09o}",
                i,
                st.hop as u32,
                st.acc,
                st.pq,
                st.hop_saver,
                (st.last_instruction as i32 & 0o177777) as u32,
                cu,
                self.cycle_count,
                st.pending.pending,
                st.mpy_div_count,
                st.inhibit_interrupt_cycles,
                ck,
                pk
            )
            .unwrap();
            if self.dump_pr {
                write!(w, " PR={:09o}", fold_prs(&self.st)).unwrap();
            }
            writeln!(w).unwrap();
            if ret != 0 {
                writeln!(w, "HALT i={} ret={}", i, ret).unwrap();
                return 1;
            }
            if self.panel_pause != 0 {
                writeln!(w, "PANELPAUSE i={}", i).unwrap();
                return 2;
            }
        }
        0
    }
}

/// Probe fold: mask matches oracle's `& 0777777777u` (NOT the 26-bit word mask).
pub fn fold_core(st: &State) -> u32 {
    let mut s: u32 = 0;
    for m in st.core.iter() {
        for sec in m.iter() {
            for sy in sec.iter() {
                for c in sy.iter() {
                    s = s.wrapping_add(*c as u32);
                }
            }
        }
    }
    s & 0o777_777_777
}

/// Probe PR fold (oracle foldPrs): sum of prs[0..01000] masked 30-bit.
pub fn fold_prs(st: &State) -> u32 {
    let mut s: u32 = 0;
    for c in st.prs.iter().take(0o1000) {
        s = s.wrapping_add(*c as u32);
    }
    s & 0o777_777_777
}

pub fn fold_pio(st: &State) -> u32 {
    let mut s: u32 = 0;
    for c in st.pio.iter() {
        s = s.wrapping_add(*c as u32);
    }
    s & 0o777_777_777
}
