//! REPL tier: port of `gdbInterface.c` (banner + 21 command tokens +
//! breakpoint/backtrace tables) plus the `yaLVDC.c` main-loop stepping
//! semantics the REPL drives (breakpoint scan, NEXT analysis, step loop).
//!
//! Differential contract: scripted stdin session pumped lockstep against
//! the live stock binary (`tests/repl_diff.rs`); prompt sentinel `\n> `.
//!
//! Named document-skips (wall-clock / socket / panel tier, see NOTES.md):
//!   * wall-clock pacing of the step loop (`times()`/`cyclesPerTick`):
//!     never affects stdout bytes, so the Rust loop executes steps eagerly.
//!   * `kbhit()` char-eating during steps: the lockstep pump keeps the
//!     pipe empty while instructions run, so the tiers agree.
//!   * 5-second-cycle snapshot `writeCore()` (`cycleCount >= nextSnapshot`):
//!     sessions stay far below one interval.
//!   * `CONTINUE`/`JUMP` success free-run to `INT_MAX` steps: bounded only
//!     by breakpoints/kbhit in stock; the Rust loop runs the same
//!     breakpoint-terminated semantics (no session token reaches it).
//!   * `PANEL` in --ptc mode: hands control to the PTC panel socket tier.
//!   * `RUN` + `Y`: full reload (goto restart) tier; `n` cancel is ported.
//!   * EstablishSocket/connectCheck: no stdout without clients (stock).

#![allow(clippy::too_many_arguments)]

use crate::loader::{Asm, SourceLine, Symbol};
use crate::{form_hop, parse_hop, Hop, Lvdc, State};
use std::io::{Read, Write};

const SECONDS_PER_CYCLE: f64 = 168.0 / 2048000.0;
const MAX_COMMAND_FIELDS: usize = 10;
const MAX_BREAKPOINTS: usize = 50;
const MAX_BACKTRACES: usize = 101;
const EMPTY: i32 = -1;
const INT_MAX: i32 = i32::MAX;

/// Suppresses fetch messages, mirroring `inhibitFetchMessages = 1`.
struct Null;
impl Write for Null {
    fn write(&mut self, _b: &[u8]) -> std::io::Result<usize> {
        Ok(_b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// ------------------------------------------------------------------ sscanf

/// C `%o` into an int: optional sign, then 0-7 digits, strtoul wraparound
/// truncated to i32. Returns (value, bytes consumed); None = no digits.
fn scan_o(s: &str) -> Option<(i32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    let neg = if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        let n = b[i] == b'-';
        i += 1;
        n
    } else {
        false
    };
    let st = i;
    while i < b.len() && (b'0'..=b'7').contains(&b[i]) {
        i += 1;
    }
    if i == st {
        return None;
    }
    let mut v: i64 = 0;
    for c in &b[st..i] {
        v = (v << 3) + (c - b'0') as i64;
        v = (v as u32) as i64; // strtoul-ish wrap (fields stay small in practice)
    }
    Some((
        if neg {
            ((v as u32).wrapping_neg()) as i32
        } else {
            v as u32 as i32
        },
        i,
    ))
}

/// C `%d` into an int.
fn scan_d(s: &str) -> Option<(i32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    let neg = if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        let n = b[i] == b'-';
        i += 1;
        n
    } else {
        false
    };
    let st = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == st {
        return None;
    }
    let mut v: i64 = 0;
    for c in &b[st..i] {
        v = v * 10 + (c - b'0') as i64;
    }
    Some(((if neg { -v } else { v }) as i32, i))
}

/// C `%x` into an int.
fn scan_x(s: &str) -> Option<(i32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    let st = i;
    while i < b.len() && b[i].is_ascii_hexdigit() {
        i += 1;
    }
    if i == st {
        return None;
    }
    let mut v: i64 = 0;
    for c in &b[st..i] {
        let d = (*c as char).to_digit(16).unwrap();
        v = (v << 4) + d as i64;
    }
    Some((v as i32, i))
}

/// atoi() = strtol base-10, 0 on garbage (C gives 0, not failure).
fn atoi(s: &str) -> i32 {
    scan_d(s).map(|(v, _)| v).unwrap_or(0)
}

/// octal printf helper: C `%o`/`%0No` on an int argument prints its
/// bit pattern as unsigned octal.
fn oc(v: i32) -> u32 {
    v as u32
}

// ------------------------------------------------------------- command set

#[derive(PartialEq, Clone, Copy)]
enum Tok {
    Step,
    Next,
    Delete,
    Continue,
    Jump,
    Goto,
    List,
    Disassemble,
    X,
    Clear,
    Break,
    TBreak,
    Backtrace,
    Info,
    Run,
    Quit,
    Set,
    Show,
    Panel,
    Help,
    Multiplier,
    None,
}

// (token, string, syntax, description) in stock priority order.
const ASSOC: [(Tok, &str, &str, &str); 32] = [
    (Tok::Step, "STEPI", "STEPI [n]", "Step n instructions, default n=1."),
    (Tok::Step, "SI", "SI [n]", "Same as STEPI."),
    (Tok::Next, "NEXTI", "NEXTI [n]", "Next n instructions, w/o entry."),
    (Tok::Next, "NI", "NI [n]", "Same as NEXTI."),
    (Tok::Delete, "DELETE", "DELETE", "Delete all breakpoints."),
    (Tok::Delete, "DELETE", "DELETE n", "Delete breakpoint n."),
    (Tok::Continue, "CONTINUE", "CONTINUE", "Continue running emulation."),
    (
        Tok::Jump,
        "JUMP",
        "JUMP *address M-SS",
        "Jump to code-memory address and assign DM/DS as M-SS and run.",
    ),
    (
        Tok::Jump,
        "JUMP",
        "JUMP [asm:]name",
        "Jump. Operand is symbolic name of a HOP constant in data memory.",
    ),
    (
        Tok::Jump,
        "JUMP",
        "JUMP [asm:]name M-SS",
        "Jump to symbol in code memory and assign DM/DS as M-SS.",
    ),
    (
        Tok::Jump,
        "JUMP",
        "JUMP octal",
        "Jump using literal octal HOP constant. Note that JUMP 0 is a restart.",
    ),
    (Tok::Goto, "GOTO", "GOTO ...", "Same as JUMP, except pause rather than run."),
    (Tok::List, "LIST", "LIST", "List following block of source code."),
    (Tok::List, "LIST", "LIST -", "List preceding block source code."),
    (Tok::List, "LIST", "LIST [asm:]n", "List source block at line #n."),
    (
        Tok::List,
        "LIST",
        "LIST [asm:]name",
        "List source block at function.",
    ),
    (
        Tok::Disassemble,
        "DISASSEMBLE",
        "DISASSEMBLE",
        "Disassemble next LISTSIZE instructions in current HOP environment.",
    ),
    (
        Tok::Disassemble,
        "DISASSEMBLE",
        "DISASSEMBLE - D-TT",
        "Disassemble preceding LISTSIZE instructions; D-TT is starting DM/DS.",
    ),
    (
        Tok::Disassemble,
        "DISASSEMBLE",
        "DISASSEMBLE M-SS-Y-LLL EEE D-TT",
        "Disassemble from code address M-SS-Y-LLL to EEE using data sector D-TT.",
    ),
    (Tok::X, "X", "X[/[n][b|d|o]] address", "Show n words at address."),
    (
        Tok::X,
        "X",
        "X[/[n][b|d|o]] &[asm:]name",
        "Show n words at name.",
    ),
    (
        Tok::Clear,
        "CLEAR",
        "CLEAR [asm:]name",
        "Delete breakpoint at function.",
    ),
    (
        Tok::Clear,
        "CLEAR",
        "CLEAR [asm:]number",
        "Delete breakpoint at line #.",
    ),
    (
        Tok::Clear,
        "CLEAR",
        "CLEAR *address",
        "Delete breakpoint at address.",
    ),
    (
        Tok::Break,
        "BREAK",
        "BREAK [asm:]name",
        "Set breakpoint at function.",
    ),
    (
        Tok::Break,
        "BREAK",
        "BREAK [asm:]number",
        "Set breakpoint at line #.",
    ),
    (Tok::Break, "BREAK", "BREAK *address", "Set breakpoint at address."),
    (Tok::TBreak, "TBREAK", "TBREAK ...", "Same as BREAK, but temporary."),
    (
        Tok::Backtrace,
        "BACKTRACE",
        "BACKTRACE [n]",
        "Show last n backtraces, default=20.",
    ),
    (Tok::Backtrace, "BT", "BT [n]", "Same as BACKTRACE."),
    (Tok::Info, "INFO", "INFO ASSEMBLIES", "List all loaded assemblies."),
    (Tok::Info, "INFO", "INFO BREAKPOINTS", "List all breakpoints."),
];

// Tail entries past the 32-slot prefix table (kept separate for array size).
const ASSOC2: [(Tok, &str, &str, &str); 7] = [
    (Tok::Info, "INFO", "INFO BREAK", "List all breakpoint numbers."),
    (Tok::Run, "RUN", "RUN", "Reboot the LVDC/PTC emulation."),
    (Tok::Quit, "QUIT", "QUIT", "Quit the LVDC/PTC emulator."),
    (Tok::Set, "SET", "SET LISTSIZE n", "Sets default size used for LIST."),
    (Tok::Set, "SET", "SET name = n", "Store value n in variable name."),
    (
        Tok::Set,
        "SET",
        "SET *address = n",
        "Store value n at memory address.",
    ),
    (Tok::Show, "SHOW", "SHOW LISTSIZE", "Show current size for LIST."),
];
const ASSOC3: [(Tok, &str, &str, &str); 4] = [
    (
        Tok::Panel,
        "PANEL",
        "PANEL",
        "Resume full control by PTC front panel.",
    ),
    (
        Tok::Multiplier,
        "MULTIPLIER",
        "MULTIPLIER n",
        "(Don't use.) Temporarily set clock multiplier to n; reverts at next breakpoint.",
    ),
    (Tok::Help, "HELP", "HELP", "Print this list of commands."),
    // terminator entry {ctNone, ""}
    (Tok::None, "", "", ""),
];

fn find_token(f0: &str) -> Tok {
    let n = f0.len();
    for (tok, s, _, _) in ASSOC
        .iter()
        .chain(ASSOC2.iter())
        .chain(ASSOC3.iter())
    {
        if tok == &Tok::None {
            break;
        }
        if f0[..n.min(f0.len())].eq_ignore_ascii_case(&s[..n.min(s.len())]) {
            return *tok;
        }
    }
    Tok::None
}

#[derive(Clone, Default)]
pub struct Bp {
    module: u32,
    sector: u32,
    syllable: u32,
    location: u32,
    which_type: i32,
    temporary: i32,
    number: i32,
    name: String,
}

#[derive(Clone, Copy, Default)]
struct Bt {
    from_instruction: i32,
    from_where: i32,
    to_where: i32,
    cycle_count: u64,
    instruction_count: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum AddrType {
    Code,
    Data,
    Pio,
    Cio,
    Prs,
    None,
}

// parseInputAddress(): M-SS-Y-LLL / M-SS-LLL / PIO-LLL / CIO-LLL / PRS-LLL
fn parse_input_address(s: &str) -> (AddrType, i32, i32, i32, i32) {
    let (mut m, mut sec, mut sy, mut l) = (0i32, 0i32, 0i32, 0i32);
    // "%o-%o-%o-%o%s": four octals on '-' separators; trailing %s must not
    // consume input on success (stock checks == 4).
    if let Some((v1, _)) = scan_o(s) {
        let rest = &s[s.len()..];
        let _ = rest;
        // manual field walk
        if let Some((a, ia)) = scan_o(s) {
            let r1 = &s[ia..];
            if r1.starts_with('-') {
                if let Some((b, ib)) = scan_o(&r1[1..]) {
                    let r2 = &r1[1 + ib..];
                    if r2.starts_with('-') {
                        if let Some((c, ic)) = scan_o(&r2[1..]) {
                            let r3 = &r2[1 + ic..];
                            if r3.starts_with('-') {
                                if let Some((d, id)) = scan_o(&r3[1..]) {
                                    let tail = &r3[1 + id..].trim_start();
                                    if tail.is_empty() {
                                        m = a;
                                        sec = b;
                                        sy = c;
                                        l = d;
                                        return (AddrType::Code, m, sec, sy, l);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // "%o-%o-%o%s" == 3
    if let Some((a, ia)) = scan_o(s) {
        let r1 = &s[ia..];
        if r1.starts_with('-') {
            if let Some((b, ib)) = scan_o(&r1[1..]) {
                let r2 = &r1[1 + ib..];
                if r2.starts_with('-') {
                    if let Some((c, ic)) = scan_o(&r2[1..]) {
                        let tail = &r2[1 + ic..].trim_start();
                        if tail.is_empty() {
                            m = a;
                            sec = b;
                            l = c;
                            return (AddrType::Data, m, sec, sy, l);
                        }
                    }
                }
            }
        }
    }
    // PIO/CIO/PRS-LLL
    if s.len() > 3 {
        if let Some((v, _)) = scan_o(&s[3..]) {
            if s[3..].starts_with('-') {
                if s[..3].eq_ignore_ascii_case("PIO") {
                    return (AddrType::Pio, 0, 0, 0, v);
                } else if s[..3].eq_ignore_ascii_case("CIO") {
                    return (AddrType::Cio, 0, 0, 0, v);
                } else if s[..3].eq_ignore_ascii_case("PRS") {
                    return (AddrType::Prs, 0, 0, 0, v);
                }
            }
        }
    }
    (AddrType::None, 0, 0, 0, 0)
}

// ----------------------------------------------------- fetched value format

fn to_binary(value: i32, pad_to: usize, buf: &mut String) -> bool {
    let mut v = value;
    let mut s = vec![b'0'; pad_to];
    let mut p = pad_to;
    while p > 0 {
        p -= 1;
        if v & 1 != 0 {
            s[p] = b'1';
        }
        v >>= 1;
    }
    *buf = String::from_utf8(s).unwrap();
    v != 0
}

fn format_fetched_value(value: i32, type_: u8, size: bool, syllable: i32) -> String {
    if value == EMPTY && size {
        return "empty data location".into();
    }
    if value == EMPTY && !size {
        return "empty code location".into();
    }
    if type_ == b'o' && size {
        return format!("{:09o} ({:09o})", oc(value), ((value as i64) << 1) as u32);
    }
    if type_ == b'o' && !size {
        let sh = if syllable != 0 { 2 } else { 1 };
        return format!("{:05o} ({:05o})", oc(value), ((value << sh) as u32));
    }
    if type_ == b'd' {
        let mut v = value;
        if size && (v as u32 & crate::SIGN) != 0 {
            v = -((v as u32 & 0o177777777) as i32);
        }
        return format!("{}", v);
    }
    if type_ == b'b' {
        let num_bits = if !size { 13 } else { 26 };
        let mut buf = String::new();
        to_binary(value, num_bits, &mut buf);
        return buf;
    }
    "unknown".into()
}

// ------------------------------------------------------------- disassembly

#[derive(Default, Clone, Copy)]
pub struct DisState {
    valid: bool,
    #[allow(dead_code)]
    error: bool,
    im: i32,
    is: i32,
    s: i32,
    loc: i32,
    dm: i32,
    ds: i32,
}

// hop fields with stock's zero-init fallback (probe-build semantics).
const ZERO_HS: Hop = Hop { im: 0, is: 0, s: 0, loc: 0, dm: 0, ds: 0, dupin: 0, dupdn: 0 };

pub struct Session {
    pub lv: Lvdc,
    pub ptc: bool,
    pub cold_start: bool,
    pub asms: Vec<Asm>,
    out: std::cell::RefCell<OutSink>,
    // loop state (gdbInterface globals)
    run_step_n: i32,
    in_next_not_step: bool,
    in_next_hop: bool,
    in_next_hop_im: i32,
    in_next_hop_is: i32,
    in_next_hop_s: i32,
    in_next_hop_loc: i32,
    last_line: String,
    line_buffer: String,
    list_size: i32,
    breakpoints: Vec<Bp>,
    bts: [Bt; MAX_BACKTRACES],
    first_used: usize,
    first_empty: usize,
    clock_multiplier: i32,
    parm_clock_multiplier: i32,
    instruction_count: u64,
    cycle_count: u64,
    // banner-carried state used by commands
    hs: Hop,
    value: i32,
    found: bool,
    assembly: usize,
    line_index: usize,
    // symbol lookup outputs (stock globals)
    symbol_assembly: usize,
    line_number_assembly: usize,
    asm_source_line_by_address: usize,
    fields: Vec<String>,
}

pub enum Exit {
    Quit(i32),
}

fn fields_of(line: &str) -> Vec<String> {
    // parseCommand(): returns 0 fields on a whitespace-only/empty line;
    // otherwise field0 = leading alpha run uppercased (possibly empty when
    // the line starts non-alphabetic — C quirk preserved), then
    // whitespace-delimited fields, capped at MAX_COMMAND_FIELDS (stock keeps
    // overwriting slot 9 with each extra field).
    let s = line.trim_start();
    if s.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let f0: String = s
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .flat_map(|c| c.to_uppercase())
        .collect();
    out.push(f0.clone());
    let mut idx = f0.len(); // ASCII alpha run == byte length
    while out.len() < MAX_COMMAND_FIELDS && idx < s.len() {
        let rest = s[idx..].trim_start();
        if rest.is_empty() {
            break;
        }
        let tok: &str = rest
            .split_whitespace()
            .next()
            .unwrap_or("");
        out.push(tok.to_string());
        idx = s.len() - rest.len() + tok.len();
    }
    out
}

impl Session {
    pub fn new(
        lv: Lvdc,
        ptc: bool,
        cold_start: bool,
        asms: Vec<Asm>,
        out: &mut dyn Write,
        instruction_count: u64,
        cycle_count: u64,
    ) -> Self {
        Session {
            lv,
            ptc,
            cold_start,
            asms,
            out: std::cell::RefCell::new(OutSink(unsafe {
                std::mem::transmute_copy::<*mut dyn Write, *mut (dyn Write + 'static)>(&(out as *mut dyn Write))
            })),
            run_step_n: 0,
            in_next_not_step: false,
            in_next_hop: false,
            in_next_hop_im: 0,
            in_next_hop_is: 0,
            in_next_hop_s: 0,
            in_next_hop_loc: 0,
            last_line: String::new(),
            line_buffer: String::new(),
            list_size: 20,
            breakpoints: Vec::new(),
            bts: [Bt::default(); MAX_BACKTRACES],
            first_used: 0,
            first_empty: 0,
            clock_multiplier: 1,
            parm_clock_multiplier: 1,
            instruction_count,
            cycle_count,
            hs: ZERO_HS,
            value: 0,
            found: false,
            assembly: 0,
            line_index: 0,
            symbol_assembly: 0,
            line_number_assembly: 0,
            asm_source_line_by_address: 0,
            fields: Vec::new(),
        }
    }

    fn p(&self, s: &str) {
        let mut o = self.out.borrow_mut();
        let _ = o.write_all(s.as_bytes());
    }
    fn pf(&self, args: std::fmt::Arguments) {
        let mut o = self.out.borrow_mut();
        let _ = write!(o, "{}", args);
    }
    fn flush_out(&self) {
        let _ = self.out.borrow_mut().flush();
    }

    fn st(&self) -> &State {
        &self.lv.st
    }

    // formHopDescription(): returns (buffer, failed).
    fn form_hop_desc(&self, hop_constant: i32, module: i32, sector: i32, location: i32) -> (String, bool) {
        let mut hc = hop_constant;
        if hc == -1 {
            if module < 0
                || module > 7
                || sector < 0
                || sector > 0o17
                || location < 0
                || location > 0o377
            {
                // sprintf("????????? (%-19s)", "illegal address")
                return (format!("{:<9} ({:<19})", "", "illegal address").replacen("         (", "????????? (", 1), true);
            }
            if self.st().core[module as usize][sector as usize][2][location as usize] == EMPTY {
                return (format!("????????? ({:<19})", "empty address"), true);
            }
            hc = self.st().core[module as usize][sector as usize][2][location as usize];
        }
        match parse_hop(hc, self.ptc) {
            Ok(hs) => (
                format!(
                    "{:09o} (ADR={:o}-{:02o}-{:o}-{:03o}/{:o}-{:02o})",
                    oc(hc), hs.im, hs.is, hs.s, hs.loc, hs.dm, hs.ds
                ),
                false,
            ),
            Err(_) => (format!("{:09o} ({:<19})", oc(hc), "invalid HOP constant"), true),
        }
    }

    fn st_line(&mut self, line: &mut String) -> bool {
        let r = std::io::stdin().read_line(line);
        match r {
            Ok(0) => false,
            Ok(_) => true,
            Err(_) => false,
        }
    }

    fn read_command(&mut self) -> bool {
        self.p("\n> ");
        self.flush_out();
        let mut l = String::new();
        let ok = self.st_line(&mut l);
        if ok {
            self.line_buffer = l;
            self.p("\n");
        }
        ok
    }

    // -------------------------------------------------- symbol/source lookups

    fn find_symbol(&mut self, name: &str, code: bool) -> Option<(u32, u32, u32, u32)> {
        let (aname, sname) = match name.split_once(':') {
            Some((a, s)) => (Some(a.to_string()), s.to_string()),
            None => (None, name.to_string()),
        };
        let (start, end) = match &aname {
            Some(a) => match self.asms.iter().position(|x| &x.name == a) {
                Some(i) => (i, i + 1),
                None => {
                    self.p("No such assembly.\n");
                    self.symbol_assembly = 0;
                    return None;
                }
            },
            None => (0, self.asms.len()),
        };
        self.symbol_assembly = 0;
        let mut sym: Option<&Symbol> = None;
        let mut sa = 0usize;
        for ai in start..end {
            for s in &self.asms[ai].symbols {
                if s.name.eq_ignore_ascii_case(&sname)
                    && ((code && s.syllable < 2) || (!code && s.syllable == 2))
                {
                    if sym.is_none() {
                        sym = Some(s);
                        sa = ai;
                    } else {
                        self.p("Symbol specification is not unique.\n");
                    }
                }
            }
        }
        let s = sym?;
        self.symbol_assembly = sa;
        Some((s.module, s.sector, s.syllable, s.loc))
    }

    fn find_symbol_by_address(&mut self, module: u32, sector: u32, syllable: u32, location: u32) -> Option<(usize, usize)> {
        for (ai, a) in self.asms.iter().enumerate() {
            for (si, s) in a.symbols.iter().enumerate() {
                if module == s.module
                    && sector == s.sector
                    && syllable == s.syllable
                    && location == s.loc
                {
                    self.symbol_assembly = ai;
                    return Some((ai, si));
                }
            }
        }
        self.symbol_assembly = usize::MAX;
        None
    }

    fn find_symbol_by_data_address(
        &mut self,
        module: u32,
        sector: u32,
        residual: u32,
        location: u32,
    ) -> Option<(usize, usize)> {
        if residual == 0 {
            self.find_symbol_by_address(module, sector, 2, location)
        } else if self.ptc {
            self.find_symbol_by_address(0, 0o17, 2, location)
        } else {
            self.find_symbol_by_address(module, 0o17, 2, location)
        }
    }

    fn find_line_number(&mut self, s: &str) -> Option<(usize, usize)> {
        let (aname, lno) = match s.split_once(':') {
            Some((a, n)) => (Some(a.to_string()), atoi(n)),
            None => (None, atoi(s)),
        };
        let (start, end) = match &aname {
            Some(a) => match self.asms.iter().position(|x| &x.name == a) {
                Some(i) => (i, i + 1),
                None => {
                    self.p("No such assembly.\n");
                    return None;
                }
            },
            None => (0, self.asms.len()),
        };
        let mut res: Option<(usize, usize)> = None;
        for ai in start..end {
            for (li, sl) in self.asms[ai].src.iter().enumerate() {
                if sl.line_number == lno {
                    if res.is_none() {
                        res = Some((ai, li));
                    } else {
                        self.p("Source line-number specification is not unique.\n");
                    }
                }
            }
        }
        if let Some((ai, _)) = res {
            self.line_number_assembly = ai;
        }
        res
    }

    fn find_source_line_by_address(&mut self, m: u32, s: u32, sy: u32, l: u32) -> Option<usize> {
        let core = &self.st().core;
        if core[m as usize][s as usize][sy as usize][l as usize] != EMPTY
            || core[m as usize][s as usize][2][l as usize] != EMPTY
        {
            for (ai, a) in self.asms.iter().enumerate() {
                for (i, sl) in a.src.iter().enumerate() {
                    if sl.module != m || sl.sector != s || sl.syllable != sy || sl.loc != l {
                        continue;
                    }
                    self.asm_source_line_by_address = ai;
                    return Some(i);
                }
            }
        }
        None
    }

    fn print_source_block(&mut self, asm: usize, start: isize, end: isize) {
        let start = if start < 0 { 0 } else { start };
        let n = self.asms[asm].src.len() as isize;
        let end = if end > n { n } else { end };
        let name = self.asms[asm].name.clone();
        self.pf(format_args!("Assembly {}:\n", name));
        if start >= end {
            return;
        }
        for i in start..end {
            let sl = self.asms[asm].src[i as usize].clone();
            let mut c = ' ';
            for bp in &self.breakpoints {
                if bp.module == sl.module
                    && bp.sector == sl.sector
                    && bp.syllable == sl.syllable
                    && bp.location == sl.loc
                {
                    c = '*';
                    break;
                }
            }
            self.pf(format_args!(
                "{:>6}:{}  {:o}-{:02o}-{:o}-{:03o} {:o}-{:02o} {:05o}   {}\n",
                sl.line_number, c, sl.module, sl.sector, sl.syllable, sl.loc, sl.dm, sl.ds, sl.assembled, sl.line
            ));
        }
    }

    // ------------------------------------------------------------- disassembly

    fn setup_disassembly(&mut self, hop: i32, hs: Option<Hop>) -> bool {
        self.lv.dis.valid = false;
        self.lv.dis.error = false;
        let h = match hs {
            Some(h) => h,
            None => match parse_hop(hop as i32, self.ptc) {
                Ok(h) => h,
                Err(_) => return true,
            },
        };
        if h.im > 7 {
            return true;
        }
        self.lv.dis.im = h.im as i32;
        if h.is > 0o17 {
            return true;
        }
        self.lv.dis.is = h.is as i32;
        if h.s > 1 {
            return true;
        }
        self.lv.dis.s = h.s as i32;
        if h.loc as i32 > 0o377 {
            return true;
        }
        self.lv.dis.loc = h.loc as i32;
        if h.dm > 7 {
            return true;
        }
        self.lv.dis.dm = h.dm as i32;
        if h.ds > 0o17 {
            return true;
        }
        self.lv.dis.ds = h.ds as i32;
        self.lv.dis.valid = true;
        false
    }

    fn disassemble_line(&mut self) -> String {
        let mut line = String::new();
        if !self.lv.dis.valid {
            line.push_str("(disassembly process not initialized)");
            self.lv.dis.error = true;
            return line;
        }
        let d = self.lv.dis;
        line.push_str(&format!(
            "{:o}-{:02o}-{:o}-{:03o} {:o}-{:02o} ",
            d.im, d.is, d.s, d.loc, d.dm, d.ds
        ));
        if d.loc > 0o377 {
            line.push_str("(address past end of sector)");
            self.lv.dis.error = true;
            return line;
        }
        let lhs = match self.find_symbol_by_address(d.im as u32, d.is as u32, d.s as u32, d.loc as u32) {
            Some((a, i)) => self.asms[a].symbols[i].name.clone(),
            None => String::new(),
        };
        let instruction = match self.lv.fetch_instruction(&mut Null, d.im as u8, d.is as u8, d.s as u8, d.loc as u8) {
            Ok(v) => v,
            Err(_) => {
                line.push_str("(no instruction at current address)");
                self.lv.dis.error = true;
                self.lv.dis.loc += 1;
                return line;
            }
        };
        line.push_str(&format!("{:05o}   ", instruction));
        let op = (instruction & 0o17) as i32;
        let a9 = ((instruction >> 4) & 1) as i32;
        let operand = ((instruction >> 5) & 0o377) as i32;
        let a8 = ((operand >> 7) & 1) as i32;
        let a91: i32 = (a9 << 8) | operand;
        let mut opcode = String::new();
        let mut operand_string = String::new();
        let mut kind = 0i32; // 1 hop, 2 usual, 3 tra, 4 literal
        let ptc = self.ptc;
        let mut err = false;
        if op == 0o00 {
            opcode = "HOP".into();
            kind = 1;
        } else if !ptc && op == 0o01 {
            opcode = "MPY".into();
            kind = 2;
        } else if !ptc && op == 0o05 {
            opcode = "MPH".into();
            kind = 2;
        } else if ptc && op == 0o01 {
            opcode = "PRS".into();
            kind = 4;
        } else if ptc && op == 0o05 {
            opcode = "CIO".into();
            kind = 4;
        } else if op == 0o02 {
            opcode = "SUB".into();
            kind = 2;
        } else if !ptc && op == 0o03 {
            opcode = "DIV".into();
            kind = 2;
        } else if op == 0o04 {
            opcode = "TNZ".into();
            kind = 3;
        } else if op == 0o06 {
            opcode = "AND".into();
            kind = 2;
        } else if op == 0o07 {
            opcode = "ADD".into();
            kind = 2;
        } else if op == 0o10 {
            opcode = "TRA".into();
            kind = 3;
        } else if (!ptc && op == 0o11) || (ptc && op == 0o15) {
            opcode = "XOR".into();
            kind = 2;
        } else if op == 0o12 {
            opcode = "PIO".into();
            kind = 4;
        } else if op == 0o13 {
            opcode = "STO".into();
            kind = 2;
        } else if op == 0o14 {
            opcode = "TMI".into();
            kind = 3;
        } else if (!ptc && op == 0o15) || (ptc && op == 0o03) {
            opcode = "RSU".into();
            kind = 2;
        } else if ptc && op == 0o16 && a8 == 1 {
            opcode = "CDS".into();
            let (dm, ds) = ((operand >> 4) & 1, operand & 0xF);
            self.lv.dis.dm = dm;
            self.lv.dis.ds = ds;
            operand_string = format!("{:o},{:o}", dm, ds);
        } else if !ptc && op == 0o16 && a8 == 0 && a9 == 0 {
            opcode = "CDS".into();
            let (dm, ds) = ((operand >> 1) & 7, (operand >> 4) & 0xF);
            self.lv.dis.dm = dm;
            self.lv.dis.ds = ds;
            operand_string = format!("{:o},{:o}", dm, ds);
        } else if ptc && op == 0o16 && a8 == 0 {
            opcode = if (operand & 0o100) == 0 { "SHL" } else { "SHR" }.into();
            operand_string = match operand & 0o77 {
                0o01 => "1".into(),
                0o02 => "2".into(),
                0o04 => "3".into(),
                0o10 => "4".into(),
                0o20 => "5".into(),
                0o30 => "6".into(),
                _ => "(illegal value)".into(),
            };
        } else if !ptc && op == 0o16 && a8 == 0 && a9 == 1 {
            let (o, os) = match operand {
                0o00 => ("SHF", "0"),
                0o01 => ("SHR", "1"),
                0o02 => ("SHR", "2"),
                0o20 => ("SHL", "1"),
                0o40 => ("SHL", "2"),
                _ => ("SHF", "(illegal value)"),
            };
            opcode = o.into();
            operand_string = os.into();
        } else if !ptc && op == 0o16 && a8 == 1 && a9 == 1 {
            opcode = "EXM".into();
            operand_string = format!(
                "{:o},{:o},{:o}",
                (instruction >> 4) & 7,
                (operand >> 4) & 1,
                operand & 0xF
            );
        } else if op == 0o17 {
            opcode = "CLA".into();
            kind = 2;
        } else {
            line = format!("(cannot disassemble value {:05o})", instruction);
            self.lv.dis.error = true;
            self.lv.dis.loc += 1;
            return line;
        }
        let _ = err;
        let d = self.lv.dis;
        if kind == 1 {
            let operand_symbol = self.find_symbol_by_data_address(d.dm as u32, d.ds as u32, a9 as u32, operand as u32);
            let hop_value = self.lv.fetch_data(&mut Null, d.dm as u8, a9 as u8, d.ds as u8, operand as u8);
            let mut hop_symbol: Option<String> = None;
            let mut hsc: Option<Hop> = None;
            if let Ok(hv) = hop_value {
                if let Ok(h) = parse_hop(hv as i32, self.ptc) {
                    if let Some((a, i)) = self.find_symbol_by_address(h.im as u32, h.is as u32, h.s as u32, h.loc as u32) {
                        hop_symbol = Some(self.asms[a].symbols[i].name.clone());
                    }
                    hsc = Some(h);
                }
            }
            if let Some(nm) = hop_symbol {
                operand_string = format!("{} (destination), ", nm);
            } else if let Some(h) = &hsc {
                operand_string = format!(
                    "{:o}-{:02o}-{:o}-{:03o} (destination), ",
                    h.im, h.is, h.s, h.loc
                );
            } else if hop_value.is_err() {
                operand_string = "Missing HOP value, ".into();
            } else {
                operand_string = "Corrupt HOP value, ".into();
            }
            if let Some((a, i)) = operand_symbol {
                operand_string.push_str(&format!("{} (operand)", self.asms[a].symbols[i].name.clone()));
            } else if a9 == 0 {
                operand_string.push_str(&format!(
                    "{:o}-{:02o}-{:03o} (operand)",
                    d.dm, d.ds, operand
                ));
            } else if ptc {
                operand_string.push_str(&format!("0-17-{:03o} (operand)", operand));
            } else {
                operand_string.push_str(&format!("{:o}-17-{:03o} (operand)", d.dm, operand));
            }
        } else if kind == 2 {
            let operand_symbol = self.find_symbol_by_data_address(d.dm as u32, d.ds as u32, a9 as u32, operand as u32);
            operand_string = String::new();
            if let Some((a, i)) = operand_symbol {
                let nm = self.asms[a].symbols[i].name.clone();
                let prefix = if nm.as_bytes().first().map(|c| c.is_ascii_digit()).unwrap_or(false) { "=O" } else { "" };
                operand_string.push_str(&format!("{}{}", prefix, nm));
            } else if a9 == 0 {
                operand_string.push_str(&format!("{:o}-{:02o}-{:03o}", d.dm, d.ds, operand));
            } else if ptc {
                operand_string.push_str(&format!("0-17-{:03o}", operand));
            } else {
                operand_string.push_str(&format!("{:o}-17-{:03o}", d.dm, operand));
            }
            match self.lv.fetch_data(&mut Null, d.dm as u8, a9 as u8, d.ds as u8, operand as u8) {
                Ok(v) => operand_string.push_str(&format!(", stored value = {:09o}", oc(v as i32))),
                Err(_) => operand_string.push_str(", memory location is empty"),
            }
        } else if kind == 3 {
            // NOTE: stock passes (is, im) swapped into findSymbolByAddress.
            let operand_symbol = self.find_symbol_by_address(d.is as u32, d.im as u32, a9 as u32, operand as u32);
            operand_string = match operand_symbol {
                Some((a, i)) => self.asms[a].symbols[i].name.clone(),
                None => format!("{:o}-{:o}-{:o}-{:03o}", d.im, d.is, a9, operand),
            };
        } else if kind == 4 {
            operand_string = format!("{:03o}", a91);
        }
        line.push_str(&format!("{:<8}{:<8}{}", lhs, opcode, operand_string));
        self.lv.dis.loc += 1;
        line
    }

    // ---------------------------------------------------------------- banner

    fn banner(&mut self) {
        let st = self.st();
        let hop = st.hop;
        let hop_saver = st.hop_saver;
        let acc = st.acc;
        let pq = st.pq;
        // HOP = ...
        let (hop_buffer, failed) = self.form_hop_desc(hop, 0, 0, 0);
        self.pf(format_args!("\n HOP = {}", hop_buffer));
        if failed {
            self.pf(format_args!("   VAL = {:<5}", "n/a"));
            self.value = 0;
            // NOTES: stock failure path leaves *hs untouched (gdbInterface.c:77-80).
            #[allow(clippy::self_assignment)]
            {
                self.hs = self.hs; // unchanged (stale in C as well)
            }
        } else {
            let hs = parse_hop(hop, self.ptc).unwrap_or(ZERO_HS);
            self.hs = hs;
            self.pf(format_args!("   VAL = "));
            match self.fetch_ins_out(false, hs.im, hs.is, hs.s, hs.loc) {
                Ok(ins) => {
                    self.value = ins as i32;
                    self.pf(format_args!("{:05o}", ins));
                }
                Err(_) => {
                    self.p("empty");
                    self.value = -1;
                }
            }
        }
        // source-line search on hs (zero-init when hop invalid)
        let hs = self.hs;
        let li = self.find_source_line_by_address(hs.im as u32, hs.is as u32, hs.s as u32, hs.loc as u32);
        self.found = li.is_some();
        if let Some(i) = li {
            self.line_index = i;
            self.assembly = self.asm_source_line_by_address;
        }
        self.pf(format_args!("   ACC = {:09o}", acc));
        if !self.ptc {
            self.pf(format_args!("  P-Q = {:09o}", pq));
        }
        self.p("\n");
        let (b1, _) = self.form_hop_desc(-1, 0, 0o17, 0o377);
        self.pf(format_args!("(777)= {}", b1));
        let (b2, _) = self.form_hop_desc(-1, 0, 0o17, 0o376);
        self.pf(format_args!("  (776)= {}\n", b2));
        let (b3, _) = self.form_hop_desc(hop_saver as i32, 0, 0, 0);
        if self.ptc {
            let st = self.st();
            self.pf(format_args!(
                " PRT = {}   CNT = {}   PR1 = {:09o}   PR2 = {:09o}   PR3 = {:09o}   CCB = {}   CB = {:09o}  INT = {:09o}  INH = {:09o}  INB = {}\n",
                st.busy_count_printer,
                st.prs_parity_delay_count,
                oc(st.prs_delayed_parity[1]),
                oc(st.prs_delayed_parity[2]),
                oc(st.prs_delayed_parity[3]),
                st.busy_count_carriage_printer,
                oc(st.cio210_carr_busy),
                oc(st.cio[0o154]),
                oc(st.interrupt_inhibit_latches),
                st.master_interrupt_latch
            ));
        } else {
            let st = self.st();
            self.pf(format_args!(
                " INT = {:09o}  INB = {}\n",
                oc(st.pio[0o137]),
                st.master_interrupt_latch
            ));
        }
        self.pf(format_args!(" RET = {}\n", b3));
        self.pf(format_args!("Instructions: {}", self.instruction_count));
        self.pf(format_args!(", Cycles: {}", self.cycle_count));
        self.pf(format_args!(
            ", Time: {:.6} seconds\n",
            self.cycle_count as f64 * SECONDS_PER_CYCLE
        ));
        if self.found {
            self.p("Source line: ");
            if self.asms.len() > 1 {
                let n = self.asms[self.assembly].name.clone();
                self.pf(format_args!("{}:", n));
            }
            let ln = self.asms[self.assembly].src[self.line_index].line_number;
            self.pf(format_args!("{}\n", ln));
        } else {
            self.p("Source line not found\n");
        }
        if self.found {
            let sl = self.asms[self.assembly].src[self.line_index].clone();
            if self.value as u32 != sl.assembled {
                self.pf(format_args!(
                    "Code in memory ({:05o}) has changed from load ({:05o}).\n",
                    self.value as u32, sl.assembled
                ));
                self.pf(format_args!(
                    "From source:\t{:o}-{:02o}-{:o}-{:03o} {:o}-{:02o} {:05o}   {}\n",
                    sl.module, sl.sector, sl.syllable, sl.loc, sl.dm, sl.ds, sl.assembled, sl.line
                ));
                self.must_disassemble();
            } else {
                self.pf(format_args!(
                    "{:o}-{:02o}-{:o}-{:03o} {:o}-{:02o} {:05o}   {}\n",
                    sl.module, sl.sector, sl.syllable, sl.loc, sl.dm, sl.ds, sl.assembled, sl.line
                ));
            }
        } else {
            self.p("From source:\t(not found)\n");
            self.must_disassemble();
        }
    }

    fn must_disassemble(&mut self) {
        let hop = self.st().hop;
        self.setup_disassembly(hop, None);
        let l = self.disassemble_line();
        self.pf(format_args!("Disassembled:\t{}\n", l));
    }

    // ------------------------------------------------------------- main loop

    pub fn run(&mut self) -> Exit {
        // gdbInterface entry (breakpoint=None at cold REPL entry) then the
        // stepping loop that commands re-enter.
        let mut exit = self.gdb_interface(None);
        loop {
            match exit {
                StepExit::Repl(bp) => exit = self.gdb_interface(bp),
                StepExit::Quit(rc) => return Exit::Quit(rc),
            }
        }
    }

    fn gdb_interface(&mut self, breakpoint: Option<usize>) -> StepExit {
        let mut bp_info_done = false;
        while self.run_step_n <= 0 {
            if !bp_info_done {
                bp_info_done = true;
                if let Some(bi) = breakpoint {
                    if self.clock_multiplier != self.parm_clock_multiplier {
                        self.p("Restoring clock multiplier to its normal value.\n");
                        self.clock_multiplier = self.parm_clock_multiplier;
                    }
                    let bp = self.breakpoints.get(bi).cloned();
                    if let Some(bp) = bp {
                        self.pf(format_args!(
                            "Hit breakpoint #{} at address {:o}-{:02o}-{:o}-{:03o}",
                            bi, bp.module, bp.sector, bp.syllable, bp.location
                        ));
                        match bp.which_type {
                            0 => self.pf(format_args!(" due to name match {}.\n", bp.name)),
                            1 => self.pf(format_args!(" due to source line-number match {}.\n", bp.number)),
                            2 => self.p(" due to address match.\n"),
                            _ => self.p(".\n"),
                        }
                        if bp.temporary != 0 {
                            if bi < self.breakpoints.len() {
                                self.breakpoints.remove(bi);
                            }
                            self.p("Temporary breakpoint deleted.\n");
                        }
                    }
                }
            }
            // nextCommand: (goto nextCommand re-runs from here, banner included)
            let loop_next = loop {
                self.banner();
                if !self.read_command() {
                    // EOF: C leaves the stale lineBuffer in place and reprints;
                    // with no stdin we cannot make progress (stock spins too).
                    // Treat as QUIT parity for the pump (session always QUITs).
                    return StepExit::Quit(1);
                }
                match self.command() {
                    CmdFlow::NextCmd => continue,
                    CmdFlow::OuterContinue => break true,
                    CmdFlow::Leave(bp) => return StepExit::Repl(bp),
                    CmdFlow::Quit(rc) => return StepExit::Quit(rc),
                    CmdFlow::Step => break false,
                }
            };
            let _ = loop_next;
            if self.run_step_n > 0 {
                break;
            }
        }
        self.step_until_repl()
    }

    // stepping loop body, mirroring yaLVDC.c runStepN>0 region
    fn step_until_repl(&mut self) -> StepExit {
        // Stock structure: the iteration that returns from gdbInterface has
        // already run its breakpoint scan (pre-command, with runStepN==0) and
        // falls straight through to runOneInstruction. Only subsequent
        // iterations scan the fresh hop first. Wall-clock catch-up
        // (targetCycles) is skipped: pump lockstep keeps runStepN >> target.
        let mut first_iter = true;
        loop {
            // while (cycleCount < targetCycles) body, eager (see header).
            self.lv.check_for_interrupts();
            let mut bp_hit: Option<usize> = None;
            if !first_iter {
            if let Ok(hs) = parse_hop(self.st().hop, self.ptc) {
                let mut n = self.breakpoints.len();
                let mut found = None;
                // search from the end downward (stock)
                let mut idx = self.breakpoints.len();
                while idx > 0 {
                    idx -= 1;
                    let bp = &self.breakpoints[idx];
                    if bp.module == hs.im as u32
                        && bp.sector == hs.is as u32
                        && bp.syllable == hs.s as u32
                        && bp.location == hs.loc as u32
                    {
                        found = Some(idx);
                        break;
                    }
                }
                n = self.breakpoints.len();
                let _ = n;
                if found.is_some() {
                    self.run_step_n = 0;
                    bp_hit = found;
                }
            }
            if self.run_step_n > 0 && self.in_next_not_step {
                // NEXT analysis
                let hs = match parse_hop(self.st().hop, self.ptc) {
                    Ok(h) => h,
                    Err(_) => {
                        self.p("Failed to fetch or analyze instruction.\n");
                        self.run_step_n = 0;
                        continue;
                    }
                };
                if self.in_next_hop
                    && self.in_next_hop_im == hs.im as i32
                    && self.in_next_hop_is == hs.is as i32
                    && self.in_next_hop_s == hs.s as i32
                    && self.in_next_hop_loc == hs.loc as i32
                {
                    self.in_next_hop = false;
                    self.run_step_n -= 1;
                }
                if !self.in_next_hop && self.run_step_n > 0 {
                    let ins = match self.fetch_ins_out(false, hs.im, hs.is, hs.s, hs.loc) {
                        Ok(v) => v,
                        Err(_) => {
                            self.p("Failed to fetch or analyze instruction.\n");
                            self.run_step_n = 0;
                            continue;
                        }
                    };
                    let op = (ins & 0o17) as i32;
                    if op == 0o00 || op == 0o10 || op == 0o04 || op == 0o14 {
                        let a9 = ((ins >> 4) & 1) as u8;
                        let a81 = ((ins >> 5) & 0o377) as u8;
                        let instructiond: i32;
                        if op == 0o00 {
                            let dest = match self.fetch_data_out(false, hs.dm, a9, hs.ds, a81) {
                                Ok(v) => v,
                                Err(_) => {
                                    self.p("Failed to fetch or analyze instruction.\n");
                                    self.run_step_n = 0;
                                    continue;
                                }
                            };
                            let hsd = match parse_hop(dest as i32, self.ptc) {
                                Ok(h) => h,
                                Err(_) => {
                                    self.p("Failed to fetch or analyze instruction.\n");
                                    self.run_step_n = 0;
                                    continue;
                                }
                            };
                            instructiond = match self.fetch_ins_out(true, hsd.im, hsd.is, hsd.s, hsd.loc) {
                                Ok(v) => v as i32,
                                Err(_) => -1,
                            };
                        } else {
                            instructiond = match self.fetch_ins_out(true, hs.im, hs.is, a9, a81) {
                                Ok(v) => v as i32,
                                Err(_) => -1,
                            };
                        }
                        if instructiond == -1 {
                            self.p("Failed to fetch or analyze instruction.\n");
                            self.run_step_n = 0;
                            continue;
                        }
                        if instructiond == 0o17733 || instructiond == 0o17773 {
                            self.in_next_hop = true;
                            self.in_next_hop_im = hs.im as i32;
                            self.in_next_hop_is = hs.is as i32;
                            self.in_next_hop_s = hs.s as i32;
                            self.in_next_hop_loc = hs.loc as i32 + 1;
                        }
                    }
                }
            }
            } // end !first_iter (scan + NEXT analysis; the iteration that
              // entered gdbInterface already ran them pre-command)
            if self.run_step_n <= 0 {
                self.in_next_not_step = false;
                self.in_next_hop = false;
                return StepExit::Repl(bp_hit);
            }
            // execute one instruction (co_run prologue semantics)
            let (cycle_before, instr_before) = (self.cycle_count, self.instruction_count);
            self.lv.repl_prologue();
            let (ret, cycles_used) = self.run_step_ins();
            if ret != 0 {
                // stock: goto done -> main returns 1; process exits.
                return StepExit::Quit(1);
            }
            {
                let st = &mut self.lv.st;
                st.rtc_divider += cycles_used;
            }
            let st = self.st();
            let (li, lh, hp) = (st.last_instruction as i32, st.last_hop, st.hop);
            if lh != -1 {
                self.add_backtrace(li, lh, hp, cycle_before, instr_before);
            }
            self.cycle_count += cycles_used as u64;
            self.instruction_count += 1;
            if self.ptc {
                self.run_ptc_io();
            } else {
                self.lv.process_lvda_io();
            }
            if self.run_step_n > 0 && self.run_step_n != INT_MAX && !self.in_next_hop {
                self.run_step_n -= 1;
            }
            first_iter = false;
        }
    }

    fn add_backtrace(
        &mut self,
        from_instruction: i32,
        from_where: i32,
        to_where: i32,
        cycle_count: u64,
        instruction_count: u64,
    ) {
        self.bts[self.first_empty] = Bt {
            from_instruction,
            from_where,
            to_where,
            cycle_count,
            instruction_count,
        };
        self.first_empty = (self.first_empty + 1) % MAX_BACKTRACES;
        if self.first_used == self.first_empty {
            self.first_used = (self.first_used + 1) % MAX_BACKTRACES;
        }
    }

    fn out2(&self) -> OutSink {
        OutSink(self.out.borrow().0)
    }
    fn fetch_ins_out(&mut self, silent: bool, m: u8, s: u8, sy: u8, l: u8) -> Result<u16, ()> {
        let mut w: Box<dyn Write> = if silent { Box::new(Null) } else { Box::new(self.out2()) };
        self.lv.fetch_instruction(&mut w, m, s, sy, l)
    }
    fn fetch_data_out(&mut self, silent: bool, m: u8, r: u8, s: u8, l: u8) -> Result<u32, ()> {
        let mut w: Box<dyn Write> = if silent { Box::new(Null) } else { Box::new(self.out2()) };
        self.lv.fetch_data(&mut w, m, r, s, l)
    }
    fn run_step_ins(&mut self) -> (i32, i32) {
        let mut w = self.out2();
        self.lv.run_one_instruction(&mut w)
    }
    fn run_ptc_io(&mut self) {
        let mut w = self.out2();
        self.lv.process_ptc_io(&mut w);
    }

    // -------------------------------------------------------------- commands

    fn command(&mut self) -> CmdFlow {
        let n = {
            let lb = self.line_buffer.clone();
            self.fields = fields_of(&lb);
            self.fields.len()
        };
        // parseCommand()==0 semantics: a line of pure whitespace yields 0
        // fields; C repeats lastLine or continues. fields_of returns 0 only
        // for empty-after-ws lines... it also pushes the (empty) first field
        // for digit-leading lines; stock pushes the empty first field too.
        if n < 1 || (n == 1 && self.fields[0].is_empty() && self.line_buffer.trim().is_empty()) {
            if !self.last_line.is_empty() {
                self.line_buffer = self.last_line.clone();
                return self.command();
            }
            return CmdFlow::OuterContinue;
        }
        let f0 = self.fields[0].clone();
        let count = n;
        match find_token(&f0) {
            Tok::Help => {
                self.last_line.clear();
                let mut j = 0usize;
                for (_, _, syn, _) in assoc_all() {
                    if syn.len() > j {
                        j = syn.len();
                    }
                }
                self.p("Available commands:\n");
                for (_, _, syn, desc) in assoc_all() {
                    self.pf(format_args!("  {:<j$}   {}\n", syn, desc, j = j));
                }
                self.p("\nNotes:\n");
                self.p(" 1. Commands are not case sensitive.\n");
                self.p(" 2. Command abbreviations (like S for STEP) are accepted.\n");
                self.p(" 3. An empty command sometimes repeats previous command.\n");
                self.p(" 4. Addresses have the following formats:\n");
                self.p("    * Code memory:  M-SS-Y-LLL, where M is memory module\n");
                self.p("      (0-7), SS is sector (00-17 octal), Y is syllable\n");
                self.p("      (0 or 1), and LLL is offset within the sector\n");
                self.p("      (000-377 octal).\n");
                self.p("    * Data memory:  M-SS-LLL, where M is the memory module\n");
                self.p("      (0-7), SS is the sector (00-17 octal), and LLL is the\n");
                self.p("      offset within the sector (000-377 octal).\n");
                self.p("    * PIO port:  PIO-LLL, where LLL is the port number\n");
                self.p("      (000-777 octal).\n");
                self.p("    * CIO port:  CIO-LLL, where LLL is the port number\n");
                self.p("      (000-777 octal).\n");
                self.p("    * PRS port:  PRS-LLL, where LLL is the PRS operand number\n");
                self.p("      (000-777 octal).\n");
                self.p(" 5. Source line numbers (decimal) come from the input .src\n");
                self.p("    file, not from the original .lvdc source-code file.\n");
                self.p(" 6. A free-running emulation can be paused by hitting any\n");
                self.p("    key on the keyboard.\n");
                self.p(" 7. If optional assembly names ([asm:]) are omitted, then\n");
                self.p("    all loaded assemblies are searched, even though naming\n");
                self.p("    conflicts may occur.  Only the first match encountered\n");
                self.p("    is affected by the command.\n");
                self.p(" 8. For commands like \"SET ... = n\", the number n is hex\n");
                self.p("    if it has leading 0x, octal if it merely has leading\n");
                self.p("    0, and decimal otherwise.\n");
                self.p(" 9. All data displayed from memory or written to memory does\n");
                self.p("    NOT include parity bits or locations for parity bits.\n");
                CmdFlow::NextCmd
            }
            Tok::Panel => {
                if !self.ptc {
                    self.p("Not emulating PTC; no PTC front panel available.\n");
                    return CmdFlow::NextCmd;
                }
                // --ptc: hands over to the PTC panel socket tier (named skip).
                CmdFlow::Quit(0)
            }
            Tok::Backtrace => {
                let mut n2: i32 = 20;
                let num = (self.first_empty as i64 - self.first_used as i64).rem_euclid(MAX_BACKTRACES as i64) as i32;
                if count > 1 {
                    n2 = atoi(self.f(1));
                }
                self.p("Recent HOP, TRA, TNZ, or TMI control transfers:\n");
                if n2 > MAX_BACKTRACES as i32 - 1 {
                    n2 = MAX_BACKTRACES as i32 - 1;
                }
                if n2 > num {
                    n2 = num;
                }
                if n2 == 0 {
                    self.p("\t(none)\n");
                    return CmdFlow::NextCmd;
                }
                let mut i = (self.first_empty as i64 - n2 as i64).rem_euclid(MAX_BACKTRACES as i64) as usize;
                while i != self.first_empty {
                    let bt = self.bts[i];
                    let mnemonic = match bt.from_instruction & 0o17 {
                        0o00 => "HOP",
                        0o04 => "TNZ",
                        0o10 => "TRA",
                        0o14 => "TMI",
                        _ => "TBD",
                    };
                    let (buffer, _) = self.form_hop_desc(bt.from_where, 0, 0, 0);
                    let sym = parse_hop(bt.from_where, self.ptc)
                        .ok()
                        .and_then(|h| self.find_symbol_by_address(h.im as u32, h.is as u32, h.s as u32, h.loc as u32))
                        .map(|(a, si)| self.asms[a].symbols[si].name.clone());
                    self.pf(format_args!(
                        "\tCycle count = {}, Instruction count = {}, from instruction {:05o} ({}) at {}",
                        bt.cycle_count, bt.instruction_count, oc(bt.from_instruction) as u16, mnemonic, buffer
                    ));
                    if let Some(s) = sym {
                        self.pf(format_args!(" ({})", s));
                    }
                    let (buffer, _) = self.form_hop_desc(bt.to_where, 0, 0, 0);
                    let sym = parse_hop(bt.to_where, self.ptc)
                        .ok()
                        .and_then(|h| self.find_symbol_by_address(h.im as u32, h.is as u32, h.s as u32, h.loc as u32))
                        .map(|(a, si)| self.asms[a].symbols[si].name.clone());
                    self.pf(format_args!(" to {}", buffer));
                    if let Some(s) = sym {
                        self.pf(format_args!(" ({})", s));
                    }
                    self.p(".\n");
                    i = (i + 1) % MAX_BACKTRACES;
                }
                CmdFlow::NextCmd
            }
            Tok::Run => {
                if self.cold_start {
                    self.p("Because the --cold-start command-line switch was used,\n");
                    self.p("this will restore the emulation to a clean start state,\n");
                    self.p("including all registers, memory, i/o ports, and so on.\n");
                } else {
                    self.p("Because the --cold-start command-line switch was not\n");
                    self.p("used, this will restore the state of the emulation from\n");
                    self.p("the most-recently created snapshot file (yaLVDC.core).\n");
                    self.p("If your desire is instead to have a completely clean\n");
                    self.p("startup, exit yaLVDC and rerun it with --cold-start.\n");
                    self.p("Or, manually delete the core file before proceeding.\n");
                }
                self.p("Are you sure?  Input Y to proceed, anything else to cancel: ");
                let _ = self.flush_out();
                let mut l = String::new();
                let ok = self.st_line(&mut l);
                if ok {
                    self.p("\n");
                }
                let first = l.chars().next().unwrap_or('\0').to_ascii_uppercase();
                if ok && first == 'Y' {
                    // Full reload (goto restart) tier: named skip. Cancel-only
                    // sessions never reach here.
                    self.p("Restoring state, restarting emulation.\n");
                    let _ = self.flush_out();
                    std::process::exit(0);
                } else {
                    self.p("*** Canceled ***\n");
                }
                CmdFlow::NextCmd
            }
            Tok::X => self.cmd_x(count),
            Tok::Set => self.cmd_set(count),
            Tok::Show => {
                if count >= 2 && self.f(1).eq_ignore_ascii_case("listsize") {
                    self.pf(format_args!("Default block size for LIST is {} lines.\n", self.list_size));
                }
                CmdFlow::NextCmd
            }
            Tok::Disassemble => self.cmd_disassemble(count),
            Tok::List => self.cmd_list(count),
            Tok::Quit => {
                self.last_line.clear();
                CmdFlow::Quit(1)
            }
            Tok::Step | Tok::Next => {
                self.in_next_not_step = matches!(find_token(&f0), Tok::Next);
                self.in_next_hop = false;
                if count == 1 {
                    self.run_step_n = 1;
                } else {
                    self.run_step_n = atoi(self.f(1));
                }
                self.last_line = self.line_buffer.clone();
                CmdFlow::Step
            }
            Tok::Continue => {
                self.run_step_n = INT_MAX;
                self.last_line = self.line_buffer.clone();
                CmdFlow::Step
            }
            Tok::Info => self.cmd_info(count),
            Tok::Break | Tok::Clear | Tok::TBreak => self.cmd_break_like(count, &f0),
            Tok::Jump | Tok::Goto => self.cmd_jump_goto(count, matches!(find_token(&f0), Tok::Goto)),
            Tok::Delete => {
                if count < 2 {
                    self.breakpoints.clear();
                    self.p("All breakpoints deleted.\n");
                } else {
                    let i = atoi(self.f(1));
                    if i >= 0 && (i as usize) < self.breakpoints.len() {
                        self.breakpoints.remove(i as usize);
                        self.pf(format_args!("Breakpoint #{} deleted.\n", i));
                    }
                }
                CmdFlow::NextCmd
            }
            Tok::Multiplier => {
                if count > 1 {
                    let n2 = atoi(self.f(1));
                    if n2 > 1 {
                        self.pf(format_args!("Temporarily changing clock multiplier to {}.\n", n2));
                        self.clock_multiplier = n2;
                    }
                }
                CmdFlow::NextCmd
            }
            Tok::None => {
                self.last_line.clear();
                self.pf(format_args!("Unknown command: {}\n", f0));
                CmdFlow::NextCmd
            }
        }
    }

    fn f(&self, i: usize) -> &str {
        self.fields.get(i).map(|s| s.as_str()).unwrap_or("")
    }

    fn cmd_x(&mut self, count: usize) -> CmdFlow {
        if count == 2 || (count >= 3 && self.f(1).starts_with('/')) {
            let mut print_count = 1i32;
            let mut format_type = b'o';
            let mut adr_field = String::new();
            if count >= 3 && self.f(1).starts_with('/') {
                adr_field = self.f(2).to_string();
                // sscanf ladder, exact C return-count semantics:
                // "/%d%c%s"==2 -> digits + exactly one fmt char, nothing left
                // "/%d%s"==1   -> digits only (ft reset to 'o' by C)
                // "/%c%s"==1   -> one fmt char, nothing left (pc stays 1)
                // anything else (digits + leftovers, etc.) -> Unrecognized
                let f1 = self.f(1).to_string();
                let body = &f1[1..];
                let nothing_left = |s: &str| s.trim().is_empty();
                let mut done = false;
                if let Some((d, i)) = scan_d(body) {
                    let rest = &body[i..];
                    if let Some(fc) = rest.chars().next() {
                        let after = &rest[fc.len_utf8()..];
                        if nothing_left(after) {
                            print_count = d;
                            format_type = fc as u32 as u8;
                            done = true;
                        }
                    }
                    if !done {
                        if nothing_left(rest) {
                            print_count = d;
                            format_type = b'o';
                            done = true;
                        }
                    }
                }
                if !done {
                    print_count = 1;
                    if let Some(fc) = body.chars().next() {
                        let after = &body[fc.len_utf8()..];
                        if nothing_left(after) {
                            format_type = fc as u32 as u8;
                            done = true;
                        }
                    }
                }
                if !done || !matches!(format_type, b'b' | b'd' | b'o') {
                    self.pf(format_args!("Unrecognized format {}\n", f1));
                    return CmdFlow::NextCmd;
                }
            } else {
                adr_field = self.f(1).to_string();
            }
            let mut at = AddrType::None;
            let (mut module, mut sector, mut syllable, mut location): (i32, i32, i32, i32) = (0, 0, 0, 0);
            if adr_field.starts_with('&') {
                if let Some((m, s, sy, l)) = self.find_symbol(&adr_field[1..], true) {
                    at = AddrType::Code;
                    module = m as i32;
                    sector = s as i32;
                    syllable = sy as i32;
                    location = l as i32;
                } else if let Some((m, s, _sy, l)) = self.find_symbol(&adr_field[1..], false) {
                    at = AddrType::Data;
                    module = m as i32;
                    sector = s as i32;
                    syllable = 2;
                    location = l as i32;
                }
            } else {
                let (t, m, s, sy, l) = parse_input_address(&adr_field);
                at = t;
                module = m;
                sector = s;
                syllable = sy;
                location = l;
            }
            while print_count > 0 {
                let bad = match at {
                    AddrType::Code => {
                        !(module < 0 || module > 7 || sector < 0 || sector > 0o17 || syllable < 0 || syllable > 1 || location < 0 || location > 0o377)
                    }
                    AddrType::Data => {
                        !(module < 0 || module > 7 || sector < 0 || sector > 0o17 || location < 0 || location > 0o377)
                    }
                    AddrType::Pio | AddrType::Cio | AddrType::Prs => {
                        !(location < 0 || location > 0o777)
                    }
                    AddrType::None => true,
                };
                if !bad {
                    self.p("Nonexistent address.\n");
                    break;
                }
                match at {
                    AddrType::Code => {
                        let v = self.st().core[module as usize][sector as usize][syllable as usize][location as usize];
                        let s = format_fetched_value(v, format_type, false, syllable);
                        self.pf(format_args!("{:o}-{:02o}-{:o}-{:03o}: {}\n", module, sector, syllable, location, s));
                        location += 1;
                    }
                    AddrType::Data => {
                        let v = self.st().core[module as usize][sector as usize][2][location as usize];
                        let s = format_fetched_value(v, format_type, true, 2);
                        self.pf(format_args!("{:o}-{:02o}-{:03o}: {}\n", module, sector, location, s));
                        location += 1;
                    }
                    AddrType::Pio => {
                        let v = self.st().pio[location as usize];
                        let s = format_fetched_value(v, format_type, true, 2);
                        self.pf(format_args!("PIO-{:03o}: {}\n", location, s));
                        location += 1;
                    }
                    AddrType::Cio => {
                        let v = self.st().cio[location as usize];
                        let s = format_fetched_value(v, format_type, true, 2);
                        self.pf(format_args!("CIO-{:03o}: {}\n", location, s));
                        location += 1;
                    }
                    AddrType::Prs => {
                        let v = self.st().prs[location as usize];
                        let s = format_fetched_value(v, format_type, true, 2);
                        self.pf(format_args!("PRS-{:03o}: {}\n", location, s));
                    }
                    AddrType::None => {
                        self.p("Unrecognized format\n");
                        // C: break out of the for-loop's switch, then loop
                        // condition re-check -> infinite; stock `break` exits
                        // the switch only. printCount never decrements, so
                        // the *switch* breaks and the for-loop spins; ported
                        // as loop end (stock prints once per word request).
                        break;
                    }
                }
                print_count -= 1;
            }
            CmdFlow::NextCmd
        } else {
            self.p("Unrecognized command\n");
            CmdFlow::NextCmd
        }
    }

    fn cmd_set(&mut self, count: usize) -> CmdFlow {
        let mut assignment = false;
        if count > 1 {
            let f1 = self.f(1).to_string();
            if f1.eq_ignore_ascii_case("variable") || f1.starts_with('*') {
                assignment = true;
            } else if f1.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
                && (f1.contains('=') || (count > 2 && self.f(2).contains('=')))
            {
                assignment = true;
            }
        }
        if count >= 3 && self.f(1).eq_ignore_ascii_case("listsize") {
            self.list_size = atoi(self.f(2));
            return CmdFlow::NextCmd;
        }
        if !assignment {
            self.p("Unrecognized SET command.\n");
            return CmdFlow::NextCmd;
        }
        self.cmd_set_impl(count)
    }

    fn cmd_set_impl(&mut self, count: usize) -> CmdFlow {
        let mut start = 1usize;
        if self.f(1).eq_ignore_ascii_case("variable") {
            start += 1;
        }
        if start >= count {
            self.p("Illegal SET command.\n");
            return CmdFlow::NextCmd;
        }
        let (destination, value_str) = {
            let f_start = self.f(start).to_string();
            if let Some(eqpos) = f_start.find('=') {
                let dest = f_start[..eqpos].to_string();
                let after = &f_start[eqpos + 1..];
                let v = if !after.is_empty() {
                    after.to_string()
                } else if start + 1 < count {
                    self.f(start + 1).to_string()
                } else {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                };
                (dest, v)
            } else {
                let f_next = if start + 1 < count {
                    self.f(start + 1).to_string()
                } else {
                    String::new()
                };
                if !f_next.starts_with('=') {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                }
                let v = if f_next.len() > 1 {
                    f_next[1..].to_string()
                } else if start + 2 < count {
                    self.f(start + 2).to_string()
                } else {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                };
                (f_start, v)
            }
        };
        // Value format ladder + trailing-%s check.
        let int_value = if value_str.len() >= 2 && value_str[..2].eq_ignore_ascii_case("0x") {
            let v = &value_str[2..];
            match scan_x(v) {
                Some((n, i)) if v[i..].trim().is_empty() => n,
                _ => {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                }
            }
        } else if value_str.starts_with('0') {
            match scan_o(&value_str.replace('_', "")) {
                Some((n, i)) if value_str[i..].trim().is_empty() => n,
                _ => {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                }
            }
        } else {
            match scan_d(&value_str) {
                Some((n, i)) if value_str[i..].trim().is_empty() => n,
                _ => {
                    self.p("Illegal SET command.\n");
                    return CmdFlow::NextCmd;
                }
            }
        };
        let mut at = AddrType::None;
        let (mut module, mut sector, mut syllable, mut location): (i32, i32, i32, i32) = (0, 0, 0, 0);
        if destination.starts_with('*') {
            let (t, m, s, sy, l) = parse_input_address(&destination[1..]);
            at = t;
            module = m;
            sector = s;
            syllable = sy;
            location = l;
        } else if let Some((m, s, _sy, l)) = self.find_symbol(&destination, false) {
            at = AddrType::Data;
            module = m as i32;
            sector = s as i32;
            syllable = 2;
            location = l as i32;
        } else if let Some((m, s, sy, l)) = self.find_symbol(&destination, true) {
            at = AddrType::Code;
            module = m as i32;
            sector = s as i32;
            syllable = sy as i32;
            location = l as i32;
        }
        if at == AddrType::None {
            self.p("Illegal SET command.\n");
            return CmdFlow::NextCmd;
        }
        if at == AddrType::Code || at == AddrType::Data {
            if (self.ptc && module > 1)
                || module < 0
                || module > 7
                || sector < 0
                || sector > 0o17
                || syllable < 0
                || syllable > 2
                || location < 0
                || location > 0o377
            {
                self.p("Code or data memory address out of range.\n");
                self.p("Illegal SET command.\n");
                return CmdFlow::NextCmd;
            }
        }
        if at == AddrType::Pio && (location < 0 || location > 0o777) {
            self.p("PIO port out of range.\n");
            self.p("Illegal SET command.\n");
            return CmdFlow::NextCmd;
        }
        if at == AddrType::Cio && (location < 0 || location > 0o777) {
            self.p("CIO port out of range.\n");
            self.p("Illegal SET command.\n");
            return CmdFlow::NextCmd;
        }
        let mut int_value = int_value;
        if at == AddrType::Code {
            if int_value & !0o17777 != 0 {
                self.p("Value out of range.\n");
                self.p("Illegal SET command.\n");
                return CmdFlow::NextCmd;
            }
        } else {
            let overflow = int_value & !(0o377777777i32);
            if overflow != 0 && overflow != !(0o377777777i32) {
                self.p("Value out of range.\n");
                self.p("Illegal SET command.\n");
                return CmdFlow::NextCmd;
            }
            int_value &= 0o377777777;
        }
        let mut conflict = false;
        let mut do_confirm;
        match at {
            AddrType::Code => {
                self.p("Note that the destination address is in code memory.\n");
                if self.st().core[module as usize][sector as usize][2][location as usize] != EMPTY {
                    conflict = true;
                    self.p("Note that this will conflict with data memory contents.\n");
                }
                do_confirm = true;
            }
            AddrType::Data => {
                if self.st().core[module as usize][sector as usize][0][location as usize] != EMPTY
                    || self.st().core[module as usize][sector as usize][1][location as usize] != EMPTY
                {
                    conflict = true;
                    self.p("Note that this will conflict with code memory contents.\n");
                }
                do_confirm = conflict;
            }
            AddrType::Pio | AddrType::Cio | AddrType::Prs => do_confirm = false,
            AddrType::None => do_confirm = false,
        }
        let _ = conflict;
        if do_confirm {
            self.p("Are you sure? Input Y to continue, anything else to cancel: ");
            let _ = self.flush_out();
            let mut l = String::new();
            let ok = self.st_line(&mut l);
            if ok {
                self.p("\n");
            }
            if !ok || l.chars().next().unwrap_or('\0').to_ascii_uppercase() != 'Y' {
                self.p("*** Canceled ***\n");
                return CmdFlow::NextCmd;
            }
        }
        let st = &mut self.lv.st;
        let dest_ptr: &mut i32 = match at {
            AddrType::Code => &mut st.core[module as usize][sector as usize][syllable as usize][location as usize],
            AddrType::Data => &mut st.core[module as usize][sector as usize][2][location as usize],
            AddrType::Pio => {
                st.pio_change = location;
                &mut st.pio[location as usize]
            }
            AddrType::Cio => {
                st.cio_change = location;
                &mut st.cio[location as usize]
            }
            AddrType::Prs => {
                st.prs_change = location;
                &mut st.prs[location as usize]
            }
            AddrType::None => unreachable!(),
        };
        let old = {
            let old = *dest_ptr;
            *dest_ptr = int_value;
            old
        };
        if old == EMPTY {
            self.pf(format_args!("Overwriting empty location with {:09o}.\n", oc(int_value)));
        } else {
            self.pf(format_args!(
                "Overwriting value {:09o} with {:09o}.\n",
                oc(old),
                oc(int_value)
            ));
        }
        if matches!(at, AddrType::Pio | AddrType::Cio | AddrType::Prs) {
            if self.ptc {
                self.run_ptc_io();
            } else {
                self.lv.process_lvda_io();
            }
        }
        CmdFlow::NextCmd
    }

    fn cmd_disassemble(&mut self, count: usize) -> CmdFlow {
        if count >= 3 || count < 2 {
            let hs = self.hs;
            let (mut im, mut is, mut s, mut startloc, mut dm, mut ds) =
                (hs.im as i32, hs.is as i32, hs.s as i32, hs.loc as i32, hs.dm as i32, hs.ds as i32);
            let mut endloc: i32;
            let mut warn = true;
            if count == 3 && self.f(1) != "-" {
                // sscanf(fields[2], "%o-%o", &dm,&ds) with dm<=7 ds<=017
                if let Some((a, i)) = scan_o(self.f(2)) {
                    let r = &self.f(2)[i..];
                    if let Some(rest) = r.strip_prefix('-') {
                        if let Some((b, ib)) = scan_o(rest) {
                            if rest[ib..].trim().is_empty() && a <= 7 && b <= 0o17 {
                                dm = a;
                                ds = b;
                                endloc = startloc - 1;
                                startloc -= self.list_size;
                                if startloc < 0 {
                                    startloc = 0;
                                }
                                if endloc < 0 {
                                    endloc = 0;
                                }
                                self.p("Disassembling (note: starting DM/DS not known):\n");
                                return self.dis_range(im, is, s, startloc, endloc, dm, ds);
                            }
                        }
                    }
                }
                self.p("Invalid arguments.\n");
                CmdFlow::NextCmd
            } else if count == 1 {
                warn = false;
                endloc = startloc + self.list_size - 1;
                if endloc > 0o377 {
                    endloc = 0o377;
                }
                if !warn {
                    self.p("Disassembling:\n");
                }
                self.dis_range(im, is, s, startloc, endloc, dm, ds)
            } else if count >= 4 {
                // 4-octal start, end octal, D-TT
                let f1 = self.f(1);
                let f2 = self.f(2);
                let f3 = self.f(3);
                if let Some((a, i)) = scan_o(f1) {
                    if let Some(r) = f1[i..].strip_prefix('-') {
                        if let Some((b, i2)) = scan_o(r) {
                            if let Some(r2) = r[i2..].strip_prefix('-') {
                                if let Some((c, i3)) = scan_o(r2) {
                                    if let Some(r3) = r2[i3..].strip_prefix('-') {
                                        if let Some((d, i4)) = scan_o(r3) {
                                            if r3[i4..].trim().is_empty() {
                                                if let Some((e, ie)) = scan_o(f2) {
                                                    if f2[ie..].trim().is_empty() {
                                                        if let Some((g, ig)) = scan_o(f3) {
                                                            if let Some(r4) = f3[ig..].strip_prefix('-') {
                                                                if let Some((h2, ih)) = scan_o(r4) {
                                                                    if r4[ih..].trim().is_empty()
                                                                        && a <= 7
                                                                        && b <= 0o17
                                                                        && c <= 1
                                                                        && d <= 0o377
                                                                        && e <= 0o377
                                                                        && g <= 7
                                                                        && h2 <= 0o17
                                                                    {
                                                                        im = a;
                                                                        is = b;
                                                                        s = c;
                                                                        startloc = d;
                                                                        endloc = e;
                                                                        dm = g;
                                                                        ds = h2;
                                                                        self.p("Disassembling (note: starting DM/DS not known):\n");
                                                                        return self.dis_range(im, is, s, startloc, endloc, dm, ds);
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                self.p("Invalid arguments.\n");
                CmdFlow::NextCmd
            } else {
                self.p("Invalid arguments.\n");
                CmdFlow::NextCmd
            }
        } else {
            CmdFlow::NextCmd
        }
    }

    fn dis_range(&mut self, im: i32, is: i32, s: i32, mut startloc: i32, endloc: i32, dm: i32, ds: i32) -> CmdFlow {
        if endloc < startloc {
            self.p("\t(empty address range)\n");
            return CmdFlow::NextCmd;
        }
        let h = Hop {
            im: im as u8,
            is: is as u8,
            s: s as u8,
            loc: startloc as u8,
            dm: dm as u8,
            ds: ds as u8,
            dupin: 0,
            dupdn: 0,
        };
        if self.setup_disassembly(-1, Some(h)) {
            self.p("Unable to set up disassembly.\n");
            return CmdFlow::NextCmd;
        }
        while startloc <= endloc {
            let l = self.disassemble_line();
            self.pf(format_args!("{:>10}{}\n", "", l));
            startloc += 1;
        }
        CmdFlow::NextCmd
    }

    fn cmd_list(&mut self, count: usize) -> CmdFlow {
        let colon = if count > 1 { self.f(1).find(':') } else { None };
        if count == 1 && self.found {
            let (a, li) = (self.assembly, self.line_index);
            let n = self.list_size;
            self.print_source_block(a, li as isize, li as isize + n as isize);
        } else if count < 2 {
        } else if self.f(1) == "-" && self.found {
            let (a, li) = (self.assembly, self.line_index);
            let n = self.list_size;
            self.print_source_block(a, li as isize - n as isize, li as isize);
        } else if ((colon.is_none() && self.f(1).chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            || (colon.is_some_and(|p| self.f(1)[p + 1..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))))
        {
            let f = self.f(1).to_string();
            if self.find_line_number(&f).is_none() {
                self.p("Line number not found.\n");
            } else {
                let a = self.line_number_assembly;
                // find_line_number returned index; recompute stock pointer math:
                let (ai, li) = {
                    let lno = atoi(f.split(':').last().unwrap_or(&f));
                    let idx = self.asms[a].src.iter().position(|sl| sl.line_number == lno).unwrap_or(0);
                    (a, idx)
                };
                let n = self.list_size;
                self.print_source_block(ai, li as isize, li as isize + n as isize);
            }
        } else if ((colon.is_none() && self.f(1).chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false))
            || (colon.is_some_and(|p| self.f(1)[p + 1..].chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false))))
        {
            let f = self.f(1).to_string();
            if let Some((m, s, sy, l)) = self.find_symbol(&f, true) {
                let idx = self.find_source_line_by_address(m, s, sy, l);
                let a = self.asm_source_line_by_address;
                let n = self.list_size;
                match idx {
                    Some(i) => self.print_source_block(a, i as isize, i as isize + n as isize),
                    None => self.print_source_block(a, -1, n as isize - 1),
                }
            } else {
                self.p("Symbol not found.\n");
            }
        } else {
            self.p("Unrecognized command.\n");
        }
        CmdFlow::NextCmd
    }

    fn cmd_info(&mut self, count: usize) -> CmdFlow {
        if count >= 2 {
            if self.f(1).eq_ignore_ascii_case("assemblies") {
                if self.asms.is_empty() {
                    self.p("No assemblies are loaded.\n");
                } else {
                    for a in &self.asms {
                        self.pf(format_args!(
                            "Assembly {}, {} symbols, {} source lines, {} code words, {} data words.\n",
                            a.name,
                            a.symbols.len(),
                            a.src.len(),
                            a.code_words,
                            a.data_words
                        ));
                    }
                }
            } else if self.f(1).eq_ignore_ascii_case("breakpoints") {
                if self.breakpoints.is_empty() {
                    self.p("No breakpoints are set.\n");
                }
                let bps = self.breakpoints.clone();
                for bp in bps {
                    self.pf(format_args!(
                        "Breakpoint ({}) at {:o}-{:02o}-{:o}-{:03o}",
                        if bp.temporary != 0 { "temporary" } else { "permanent" },
                        bp.module, bp.sector, bp.syllable, bp.location
                    ));
                    match bp.which_type {
                        0 => self.pf(format_args!(", name match {}.\n", bp.name)),
                        1 => self.pf(format_args!(", source line-number match {}.\n", bp.number)),
                        2 => self.p(", address match.\n"),
                        _ => self.p(".\n"),
                    }
                }
            } else if self.f(1).eq_ignore_ascii_case("break") {
                if self.breakpoints.is_empty() {
                    self.p("No breakpoints are set.\n");
                }
                for (i, bp) in self.breakpoints.clone().iter().enumerate() {
                    self.pf(format_args!(
                        "{}: {:o}-{:02o}-{:o}-{:03o} ({})\n",
                        i,
                        bp.module,
                        bp.sector,
                        bp.syllable,
                        bp.location,
                        if bp.temporary != 0 { "temporary" } else { "permanent" }
                    ));
                }
            } else {
                self.p("Unrecognized INFO option.\n");
            }
        }
        CmdFlow::NextCmd
    }

    fn cmd_break_like(&mut self, count: usize, _f0: &str) -> CmdFlow {
        let token = find_token(&self.fields[0].clone());
        if count < 2 {
            return CmdFlow::NextCmd;
        }
        let f1 = self.f(1).to_string();
        let colon = f1.find(':');
        let (mut im, mut is, mut s, mut loc): (i32, i32, i32, i32) = (0, 0, 0, 0);
        let mut ok = false;
        let mut which_type = 0i32;
        if colon.is_none() && f1.starts_with('*') {
            which_type = 2;
            // stock BREAK: sscanf("*%o-%o-%o-%o") == 4, TRAILING JUNK ALLOWED
            // (no %c in this format, unlike GOTO's)
            let body = &f1[1..];
            if let Some((a, i)) = scan_o(body) {
                if let Some(r) = body[i..].strip_prefix('-') {
                    if let Some((b, i2)) = scan_o(r) {
                        if let Some(r2) = r[i2..].strip_prefix('-') {
                            if let Some((c, i3)) = scan_o(r2) {
                                if let Some(r3) = r2[i3..].strip_prefix('-') {
                                    if let Some((d, _)) = scan_o(r3) {
                                        if c == 1 || c == 0 {
                                            im = a;
                                            is = b;
                                            s = c;
                                            loc = d;
                                            ok = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !ok {
                self.p("Not a location in code memory.\n");
            }
        } else if ((colon.is_none() && f1.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            || colon.is_some_and(|p| f1[p + 1..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)))
        {
            which_type = 1;
            if let Some((a, i)) = self.find_line_number(&f1) {
                let sl = self.asms[a].src[i].clone();
                im = sl.module as i32;
                is = sl.sector as i32;
                s = sl.syllable as i32;
                loc = sl.loc as i32;
                ok = true;
            } else {
                self.p("Line number not found.\n");
            }
        } else if ((colon.is_none() && f1.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false))
            || colon.is_some_and(|p| f1[p + 1..].chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)))
        {
            which_type = 0;
            if let Some((m, se, sy, l)) = self.find_symbol(&f1, true) {
                im = m as i32;
                is = se as i32;
                s = sy as i32;
                loc = l as i32;
                ok = true;
            } else {
                self.p("Symbol not found.\n");
            }
        } else {
            self.p("Breakpoint type not recognized.\n");
        }
        if ok {
            let mut i = 0usize;
            while i < self.breakpoints.len() {
                let bp = &self.breakpoints[i];
                if im as u32 == bp.module
                    && is as u32 == bp.sector
                    && s as u32 == bp.syllable
                    && loc as u32 == bp.location
                {
                    match token {
                        Tok::Clear => {
                            self.breakpoints.remove(i);
                            self.pf(format_args!("Breakpoint #{} deleted.\n", i));
                        }
                        _ => {
                            let bp = &mut self.breakpoints[i];
                            if bp.temporary != 0 && token == Tok::Break {
                                bp.temporary = 0;
                                self.p("Existing breakpoint changed from temporary to permanent\n");
                            } else if bp.temporary == 0 && token == Tok::TBreak {
                                bp.temporary = 1;
                                self.p("Existing breakpoint changed from permanent to temporary\n");
                            } else {
                                self.p("Breakpoint already exists.\n");
                            }
                        }
                    }
                    ok = false;
                    break;
                }
                i += 1;
            }
            if ok && token != Tok::Clear {
                if i >= self.breakpoints.len() {
                    if self.breakpoints.len() >= MAX_BREAKPOINTS {
                        self.p("The breakpoint table is full already.\n");
                    } else {
                        self.breakpoints.push(Bp {
                            module: im as u32,
                            sector: is as u32,
                            syllable: s as u32,
                            location: loc as u32,
                            which_type,
                            temporary: if token == Tok::TBreak { 1 } else { 0 },
                            number: if which_type == 1 { atoi(&f1) } else { 0 },
                            name: if which_type == 0 { f1.clone() } else { String::new() },
                        });
                    }
                }
            }
        }
        CmdFlow::NextCmd
    }

    fn cmd_jump_goto(&mut self, count: usize, is_goto: bool) -> CmdFlow {
        let mut hop: i32 = 0;
        let mut found = false;
        if count == 2 {
            let f1 = self.f(1).to_string();
            // sscanf("%o%c") == 1 and hop <= 0400000000  (%c must FAIL: the
            // field must be fully consumed by %o)
            if let Some((v, end)) = scan_o(&f1) {
                if end == f1.len() && v >= 0 && (v as u32) <= 0o400000000 {
                    hop = v;
                    found = true;
                }
            }
            if !found && f1.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
                if let Some((m, s, _sy, l)) = self.find_symbol(&f1, false) {
                    match self.fetch_data_out(false, m as u8, 0, s as u8, l as u8) {
                        Ok(v) => {
                            hop = v as i32;
                            found = true;
                        }
                        Err(_) => {
                            self.p("Cannot fetch value of HOP constant from memory.\n");
                            return CmdFlow::NextCmd;
                        }
                    }
                } else {
                    self.p("Symbol not found in data memory.\n");
                    return CmdFlow::NextCmd;
                }
            }
        } else if count == 3 {
            // sscanf(fields[2], "%o-%o%c") == 2 (strict: %c must fail)
            let f2 = self.f(2).to_string();
            let mut dm = 0;
            let mut ds = 0;
            let mut ok3 = false;
            if let Some((a, i)) = scan_o(&f2) {
                if let Some(r) = f2[i..].strip_prefix('-') {
                    if let Some((b, j)) = scan_o(r) {
                        if j == r.len() {
                            dm = a;
                            ds = b;
                            ok3 = true;
                        }
                    }
                }
            }
            if ok3 {
                let f1 = self.f(1).to_string();
                let mut h: Option<Hop> = None;
                if f1.starts_with('*') {
                    let body = &f1[1..];
                    if let Some((a, i)) = scan_o(body) {
                        if let Some(r) = body[i..].strip_prefix('-') {
                            if let Some((b, i2)) = scan_o(r) {
                                if let Some(r2) = r[i2..].strip_prefix('-') {
                                    if let Some((c, i3)) = scan_o(r2) {
                                        if let Some(r3) = r2[i3..].strip_prefix('-') {
                                            if let Some((d, j)) = scan_o(r3) {
                                                // strict *%o-%o-%o-%o%c == 4
                                                if j == r3.len() {
                                                    h = Some(Hop {
                                                        im: a as u8,
                                                        is: b as u8,
                                                        s: c as u8,
                                                        loc: d as u8,
                                                        dm: 0,
                                                        ds: 0,
                                                        dupin: 0,
                                                        dupdn: 0,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if f1.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
                    if let Some((m, s, sy, l)) = self.find_symbol(&f1, true) {
                        h = Some(Hop {
                            im: m as u8,
                            is: s as u8,
                            s: sy as u8,
                            loc: l as u8,
                            dm: 0,
                            ds: 0,
                            dupin: 0,
                            dupdn: 0,
                        });
                    } else {
                        self.p("Symbol not found in code memory.\n");
                        return CmdFlow::NextCmd;
                    }
                }
                if let Some(mut hh) = h {
                    hh.dm = dm as u8;
                    hh.ds = ds as u8;
                    hh.dupdn = 0;
                    hh.dupin = 0;
                    match form_hop(&hh) {
                        Ok(v) => {
                            hop = v as i32;
                            found = true;
                        }
                        Err(_) => {
                            self.p("Cannot form HOP constant.\n");
                            return CmdFlow::NextCmd;
                        }
                    }
                }
            }
        }
        if !found {
            self.p("Illegal syntax.\n");
            return CmdFlow::NextCmd;
        }
        self.lv.st.hop = hop;
        if !is_goto {
            self.run_step_n = INT_MAX;
            return CmdFlow::Step;
        }
        CmdFlow::NextCmd
    }
}

enum CmdFlow {
    NextCmd,
    OuterContinue,
    Leave(Option<usize>),
    Step,
    Quit(i32),
}

enum StepExit {
    Repl(Option<usize>),
    Quit(i32),
}

fn assoc_all() -> Vec<(Tok, &'static str, &'static str, &'static str)> {
    ASSOC
        .iter()
        .chain(ASSOC2.iter())
        .chain(ASSOC3.iter())
        .map(|x| *x)
        .filter(|x| x.0 != Tok::None)
        .collect()
}

/// Raw-pointer stdout sink so engine calls can borrow self.lv while the
/// output target lives in self.out (single-threaded, non-reentrant).
struct OutSink(*mut dyn Write);
impl Write for OutSink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        // SAFETY: exclusive borrow chain, the pointer stays valid for the
        // duration of the single engine call the sink is passed to.
        unsafe { (*self.0).write(b) }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        unsafe { (*self.0).flush() }
    }
}
