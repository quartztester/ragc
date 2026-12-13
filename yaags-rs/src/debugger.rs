//! Rust port of stock `yaAGS/DebuggerHookAGS.c` (increment 3, debugger
//! tier) plus the AGS backtrace ring from `aea_engine.c`
//! (`AddBacktraceAGS`/`ListBacktracesAGS`/`RegressToBacktraceAGS`).
//!
//! Headless + scriptable: command lines arrive in `Debugger::lines`
//! (the stdin-driven equivalent of stock `nbfgets`).  Differential
//! oracle: `oracle/debugger_probe.c` links stock DebuggerHookAGS.c +
//! symbol_table.c + nbfgets.c + aea_engine.c verbatim; session script
//! `fixtures/syn2/session.txt`, golden stream
//! `tests/golden/dbg_session_stock.txt`.
//!
//! GUI note: stock has no ncurses tier.  The only alternate stdin path
//! is GNU readline under `#ifdef USE_READLINE`, which the stock build
//! line (docs/yaags-rs-plan.md) never defines — nothing to skip, and
//! `nbfgets_ready()` prompts are readline-only no-ops here.
//!
//! Documented deterministic deviations from stock (see NOTES.md):
//! - `RealTimeAGS` pinned 0 and `NextKeycheckAGS` pinned huge in BOTH
//!   engines so the "keypress" stop arm can never fire (in stock it is
//!   a wall-clock race).  Arm kept structurally verbatim.
//! - `QUIT`/`EXIT`: stock `exit(0)`; here sets `exited` and unwinds.
//! - rfgetsAGS macro-file stack not ported: stdin lines only.
//!   `ChannelRoutineGeneric` and `ChannelOutputAGS` are silent stubs in
//!   the stock oracle too (SocketAPI tier).
//! - Stock stock quirk kept: `WATCH <symbol>` installs a Type-0
//!   *breakpoint* (aea DebuggerHookAGS.c line 740), not a watchpoint.

use crate::symtab::Symtab;
use crate::Aea;
use std::collections::VecDeque;
use std::io::Write;

pub const MAX_BREAKPOINTS_AGS: usize = 64;
pub const MAX_AGS_BACKTRACES: usize = 50;
const KEYSTROKE_CHECK_AGS: i64 = 250; // sysconf(_SC_CLK_TCK)/4 on Linux

const OPCODES: [&str; 32] = [
    "???", "???", "DVP", "MPY", "STO", "STQ", "LDQ", "???", "CLA", "ADD", "SUB",
    "MPR", "CLZ", "ADZ", "SUZ", "MPZ", "TRA", "TIX", "TOV", "TMI", "AXT",
    "LLS", "LRS", "ALS", "COM", "ABS", "INP", "OUT", "DLY", "TSQ", "???",
    "???",
];

/// `TranslateIoAddress` from DebuggerHookAGS.c: raw port addresses like
/// 0o2020 map to per-bit fictitious cells IO_2001+i / IO_6001+i; raw 0
/// maps to IO_ODISCRETES.
pub fn translate_io_address(raw: i32) -> i32 {
    const POWERS: [i32; 8] = [0o1, 0o2, 0o4, 0o10, 0o20, 0o40, 0o100, 0o200];
    if raw == 0 {
        return crate::IO_ODISCRETES as i32;
    }
    let low = raw & 0o377;
    let addr = raw & 0o7400;
    let base = if addr == 0o2000 {
        crate::IO_2001 as i32
    } else if addr == 0o6000 {
        crate::IO_6001 as i32
    } else {
        return -1;
    };
    for i in 0..8 {
        if POWERS[i] == low {
            return base + i as i32;
        }
    }
    -1
}

#[derive(Clone)]
struct Breakpoint {
    btype: i32,
    address: i32,
    value: i32,
    symbol: Option<String>, // stock keeps Symbol_t*; name is all we echo
    file_line: Option<(String, i32)>,
}

/// Engine + symbol-table bundle passed to `Aea::step_ex`.
pub struct DebugCtx {
    pub dbg: Debugger,
    pub st: Symtab,
}

pub struct Debugger {
    pub debug_mode: i32,
    pub have_symbols: bool,
    pub symbol_file: String,
    // stop machinery (stock file-scope statics)
    debug_stop_counter: i32,
    stop_for_new_instruction_type: bool,
    disassemble_count: i32,
    instruction_counts: [u64; 64],
    break_cause: String,
    breakpoints: Vec<Breakpoint>,
    // DUMP repeat memory
    last_address: i32,
    last_n: i32,
    last_type: i32,
    // backtrace ring (aea_engine.c)
    ring: Vec<Option<Aea>>,
    num_backtraces: i32,
    latest_backtrace: i32,
    // keycheck pins (see module docs): set identically in both engines
    pub real_time_ags: i64,
    pub next_keycheck_ags: i64,
    // stdin script
    pub lines: VecDeque<String>,
    pub exited: bool,
}

impl Default for Debugger {
    fn default() -> Self {
        Self::new()
    }
}

impl Debugger {
    pub fn new() -> Self {
        Debugger {
            debug_mode: 0,
            have_symbols: false,
            symbol_file: String::new(),
            debug_stop_counter: -1,
            stop_for_new_instruction_type: false,
            disassemble_count: 24,
            instruction_counts: [0; 64],
            break_cause: String::new(),
            breakpoints: Vec::new(),
            last_address: 0,
            last_n: 1,
            last_type: 1,
            ring: (0..MAX_AGS_BACKTRACES).map(|_| None).collect(),
            num_backtraces: 0,
            latest_backtrace: -1,
            real_time_ags: 0,
            next_keycheck_ags: i64::MAX / 4,
            lines: VecDeque::new(),
            exited: false,
        }
    }

    // ------------- AddBacktraceAGS / ListBacktraces / Regress -------------

    /// `AddBacktraceAGS`: full `BacktracesAGS[i] = *State` snapshot.
    pub fn add_backtrace(&mut self, s: &Aea) {
        if self.debug_mode == 0 {
            return;
        }
        self.latest_backtrace += 1;
        if self.latest_backtrace >= MAX_AGS_BACKTRACES as i32 {
            self.latest_backtrace = 0;
        }
        if self.num_backtraces < MAX_AGS_BACKTRACES as i32 {
            self.num_backtraces += 1;
        }
        self.ring[self.latest_backtrace as usize] = Some(s.clone());
    }

    fn list_backtraces(&self, out: &mut impl Write) {
        let mut count_in_line = 0;
        let mut j = self.latest_backtrace;
        for i in 0..self.num_backtraces {
            let pc = self.ring[j as usize].as_ref().map(|s| s.program_counter).unwrap_or(0);
            let _ = write!(out, "{:2}:  {:04o}\t", i, pc);
            count_in_line += 1;
            if count_in_line == 5 {
                count_in_line = 0;
                let _ = out.write_all(b"\n");
            }
            j -= 1;
            if j < 0 {
                j = MAX_AGS_BACKTRACES as i32 - 1;
            }
        }
        if count_in_line != 0 {
            let _ = out.write_all(b"\n");
        }
    }

    fn regress_to_backtrace(&mut self, s: &mut Aea, n: i32, out: &mut impl Write) {
        if n < 0 || n >= self.num_backtraces {
            let _ = writeln!(out, "No such backtrace.");
            return;
        }
        self.latest_backtrace -= n;
        if self.latest_backtrace < 0 {
            self.latest_backtrace += MAX_AGS_BACKTRACES as i32;
        }
        if let Some(snap) = self.ring[self.latest_backtrace as usize].take() {
            *s = snap;
        }
        self.num_backtraces -= n + 1;
        self.latest_backtrace -= 1;
        if self.latest_backtrace < 0 {
            self.latest_backtrace += MAX_AGS_BACKTRACES as i32;
        }
    }

    // ------------------------- AddBreakWatch / Delete -------------------------

    #[allow(clippy::too_many_arguments)]
    fn add_breakwatch(
        &mut self,
        btype: i32,
        address: i32,
        value: i32,
        symbol: Option<String>,
        file_line: Option<(String, i32)>,
        out: &mut impl Write,
    ) {
        if self.breakpoints.len() >= MAX_BREAKPOINTS_AGS {
            let _ = writeln!(out, "Max break/watch points ({}) defined already.", MAX_BREAKPOINTS_AGS);
            return;
        }
        self.breakpoints.push(Breakpoint { btype, address, value, symbol, file_line });
    }

    fn delete_breakwatch(&mut self, btype: i32, address: i32, out: &mut impl Write) {
        if let Some(i) = self.breakpoints.iter().position(|b| b.btype == btype && b.address == address) {
            let _ = writeln!(out, "Breakpoint and/or watchpoint(s) deleted");
            self.breakpoints.remove(i);
        }
        // stock's "not found" printf is commented out
    }

    // ------------------------------ DumpAGS ------------------------------

    fn dump(&self, s: &Aea, out: &mut impl Write) {
        let mut count_on_line = 0;
        let mut address = self.last_address;
        for _ in 0..self.last_n {
            if count_on_line == 0 {
                if self.last_type == 2 {
                    let _ = out.write_all(b"I");
                } else if self.last_type == 3 {
                    let _ = out.write_all(b"O");
                }
                let _ = write!(out, "0{:04o}:", address);
            }
            // Stock indexes Memory[]/Ports[] directly (OOB = UB); we
            // read 0 past the end — the golden session stays in bounds.
            let v = match self.last_type {
                1 => s.memory.get(address as usize).copied().unwrap_or(0),
                2 => s.input_ports.get(address as usize).copied().unwrap_or(0),
                _ => s.output_ports.get(address as usize).copied().unwrap_or(0),
            };
            let _ = write!(out, "\t0{:06o}", v);
            address += 1;
            count_on_line += 1;
            if count_on_line >= 8 || (address & 7) == 0 {
                let _ = out.write_all(b"\n");
                count_on_line = 0;
            }
        }
        if count_on_line != 0 {
            let _ = out.write_all(b"\n");
        }
    }

    // --------------------------- DisassembleAGS ---------------------------

    fn disassemble(&self, s: &Aea, address: i32, mut count: i32, out: &mut impl Write) {
        if count > 0o10000 {
            count = 0o10000;
        }
        for k in 0..count {
            let j = address + k;
            if j < 0 || j > 0o7777 {
                continue;
            }
            let word = s.memory[j as usize];
            let _ = write!(out, "0{:04o}  0{:06o}\t", j, word);
            let i = ((word >> 13) & 0o37) as usize;
            let _ = write!(out, "{}", OPCODES[i]);
            if i != 0o31 && i != 0o30 {
                let _ = write!(out, "\t0{:04o}", word & 0o7777);
                if word & 0o10000 != 0 && i < 0o20 {
                    let _ = write!(out, ",1\t[0{:04o}]", s.index | (word & 0o7777));
                }
            }
            let _ = out.write_all(b"\n");
        }
    }

    // ------------------------- BREAK/WATCH resolvers -------------------------
    // Each returns None when the stock `sscanf && Resolve...` condition
    // is false, letting the else-if chain fall through like C's `&&`.

    fn try_break_line(&self, s: &str, st: &mut Symtab, out: &mut impl Write) -> Option<(i32, (String, i32))> {
        let lin = scan::break_dec(s)?;
        let l = st.resolve_line_number(lin, out)?;
        let addr = (l.code_address.sreg & 0o7777) as i32;
        Some((addr, (String::from_utf8_lossy(&l.file_name).into_owned(), l.line_number as i32)))
    }

    fn try_break_label(&self, s: &str, st: &Symtab) -> Option<i32> {
        let nm = scan::break_str(s)?;
        let sym = st.resolve_symbol(&nm, 2)?; // SYMBOL_LABEL
        Some((sym.value.sreg & 0o7777) as i32)
    }

    fn try_watch_symbol(&self, s: &str, st: &Symtab) -> Option<(i32, String)> {
        let nm = scan::watch_str(s)?;
        let sym = st.resolve_symbol(&nm, 4 | 1)?; // VARIABLE|REGISTER
        Some(((sym.value.sreg & 0o7777) as i32, String::from_utf8_lossy(&sym.name).into_owned()))
    }

    // ------------------------------ DebuggerHookAGS ------------------------------

    pub fn hook(&mut self, state: &mut Aea, st: &mut Symtab, out: &mut impl Write) {
        if self.debug_mode == 0 {
            return;
        }
        let mut stop = false;
        let opc = ((state.memory[state.program_counter as usize] >> 12) & 0o77) as usize;
        self.instruction_counts[opc] = self.instruction_counts[opc].saturating_add(1);
        if self.stop_for_new_instruction_type && self.instruction_counts[opc] == 1 {
            self.stop_for_new_instruction_type = false;
            stop = true;
            self.break_cause = "previously-unused instruction type.".into();
        }
        if self.debug_mode == 2 {
            stop = true;
            self.debug_mode = 1;
            self.break_cause = "program loaded.".into();
        }
        if self.debug_stop_counter > 0 {
            self.debug_stop_counter -= 1;
        }
        if !stop && self.real_time_ags >= self.next_keycheck_ags {
            self.next_keycheck_ags = self.real_time_ags + KEYSTROKE_CHECK_AGS;
            while self.lines.pop_front().is_some() {
                stop = true;
                self.break_cause = "keypress.".into();
            }
        }
        if !stop && self.debug_stop_counter == 0 {
            self.debug_stop_counter = -1;
            stop = true;
            self.break_cause = "step count reached.".into();
        }
        let mut i = 0;
        while !stop && i < self.breakpoints.len() {
            let bp = &mut self.breakpoints[i];
            match bp.btype {
                0 => {
                    stop |= state.program_counter == bp.address;
                    // stock overwrites BreakCause on every iteration
                    self.break_cause = match &bp.symbol {
                        Some(nm) => format!("breakpoint ({}).", nm),
                        None => "breakpoint.".into(),
                    };
                }
                1 => {
                    let m = state.memory[bp.address as usize & 0o7777];
                    stop |= m != bp.value;
                    self.break_cause = format!(
                        "watched memory location 0{:o} changed from 0{:o} to 0{:o}.",
                        bp.address, bp.value, m
                    );
                    bp.value = m;
                }
                2 => {
                    let m = state.input_ports[bp.address as usize];
                    stop |= m != bp.value;
                    self.break_cause = format!(
                        "watched input port 0{:o} changed from 0{:o} to 0{:o}.",
                        bp.address, bp.value, m
                    );
                    bp.value = m;
                }
                3 => {
                    let m = state.output_ports[bp.address as usize];
                    stop |= m != bp.value;
                    self.break_cause = format!(
                        "watched output port 0{:o} changed from 0{:o} to 0{:o}.",
                        bp.address, bp.value, m
                    );
                    bp.value = m;
                }
                4 => {
                    let m = state.memory[state.program_counter as usize];
                    stop |= (bp.value & (bp.address ^ m)) == 0;
                }
                _ => {}
            }
            i += 1;
        }
        if !stop {
            return;
        }

        'redraw: loop {
            let _ = out.write_all(b"\n");
            let _ = writeln!(out, "Stopped because {}", self.break_cause);
            let icount =
                self.instruction_counts[((state.memory[state.program_counter as usize] >> 12) & 0o77) as usize];
            let _ = write!(
                out,
                "A=0{:06o}\tQ=0{:06o}\tOverflow={}\tIndex={:03o}\tHalted={}\nIcount={}\tCycles={}\n",
                state.accumulator, state.quotient, state.overflow, state.index, state.halt, icount, state.cycle_counter
            );
            if self.have_symbols {
                let hit = st.resolve_line_ags(state.program_counter);
                let mut failed = hit.is_none();
                if let Some(line) = hit {
                    let fn_name = String::from_utf8_lossy(&line.file_name).into_owned();
                    let ln = line.line_number as i32;
                    let contents = format!(
                        "0{:06o} 0{:06o}",
                        state.program_counter, state.memory[state.program_counter as usize]
                    );
                    if st.list_source_line(&fn_name, ln, &contents, out) != 0 {
                        failed = true;
                    }
                }
                if failed {
                    self.disassemble(state, state.program_counter, 1, out);
                }
            } else {
                self.disassemble(state, state.program_counter, 1, out);
            }

            // ------------------ interactive command loop ------------------
            loop {
                let _ = out.write_all(b"> ");
                let raw = match self.lines.pop_front() {
                    Some(l) => l,
                    None => panic!("debugger stdin exhausted (stock would block on nbfgets)"),
                };
// strip leading whitespace (isspace == ascii here)
let lead = raw
    .bytes()
    .position(|c| !(c as char).is_ascii_whitespace())
    .unwrap_or(raw.len());
                let sraw: String = raw[lead..].to_string();
                let mut sv: Vec<u8> = sraw.bytes().collect();
                let mut k = 0usize;
                while k < sv.len() {
                    while k + 1 < sv.len()
                        && (sv[k] as char).is_ascii_whitespace()
                        && (sv[k + 1] as char).is_ascii_whitespace()
                    {
                        sv.remove(k);
                    }
                    if sv[k] == b'\n' {
                        sv.truncate(k);
                        break;
                    }
                    sv[k] = sv[k].to_ascii_uppercase();
                    k += 1;
                }
                let s = String::from_utf8_lossy(&sv).into_owned();
                let s = s.as_str();

                // ---- stock else-if chain, order pinned ----
                if s.starts_with('#') {
                    continue;
                } else if s.starts_with("HELP") {
                    help_ags(s, out);
                    continue;
                } else if let Some(i) = scan::step_oct(s).or_else(|| scan::next_oct(s)) {
                    if i >= 1 {
                        self.debug_stop_counter = i;
                    } else {
                        let _ = writeln!(out, "The step-count must be 1 or greater.");
                    }
                    break;
                } else if s == "STEP" || s == "NEXT" || s == "S" || s == "N" {
                    self.debug_stop_counter = 1;
                    break;
                } else if s == "QUIT" || s == "EXIT" {
                    self.exited = true;
                    return;
                } else if self.have_symbols
                    && self.try_break_line(s, st, out).is_some()
                {
                    let (addr, fl) = self.try_break_line(s, st, &mut std::io::sink()).unwrap();
                    self.add_breakwatch(0, addr, 0, None, Some(fl), out);
                } else if self.have_symbols && self.try_break_label(s, st).is_some() {
                    let addr = self.try_break_label(s, st).unwrap();
                    let nm = scan::break_str(s).unwrap();
                    let name = String::from_utf8_lossy(&st.resolve_symbol(&nm, 2).unwrap().name).into_owned();
                    self.add_breakwatch(0, addr, 0, Some(name), None, out);
                } else if let Some(i) = scan::break_star_oct(s) {
                    self.add_breakwatch(0, i, 0, None, None, out);
                } else if self.try_watch_symbol(s, st).is_some() {
                    let (addr, name) = self.try_watch_symbol(s, st).unwrap();
                    self.add_breakwatch(0, addr, 0, Some(name), None, out);
                } else if let Some(i) = scan::watch_oct(s) {
                    let v = state.memory[i as usize & 0o7777];
                    self.add_breakwatch(1, i, v, None, None, out);
                } else if let Some(i) = scan::watch_i_oct(s) {
                    let j = translate_io_address(i);
                    if j == -1 {
                        let _ = writeln!(out, "0{:o} is not a supported i/o address.", i);
                    } else {
                        let v = state.input_ports[j as usize];
                        self.add_breakwatch(2, j, v, None, None, out);
                    }
                } else if let Some(i) = scan::watch_o_oct(s) {
                    let j = translate_io_address(i);
                    if j == -1 {
                        let _ = writeln!(out, "0{:o} is not a supported i/o address.", i);
                    } else {
                        let v = state.output_ports[j as usize];
                        self.add_breakwatch(3, j, v, None, None, out);
                    }
                } else if let Some((i, j)) = scan::pattern_oct_oct(s) {
                    self.add_breakwatch(4, i, j, None, None, out);
                } else if s == "CONT" {
                    break;
                } else if s == "CONT-TIL-NEW" {
                    self.stop_for_new_instruction_type = true;
                    break;
                } else if let Some(i) = scan::delete_oct(s) {
                    self.delete_breakwatch(0, i, out);
                    self.delete_breakwatch(1, i, out);
                } else if let Some(i) = scan::delete_i_oct(s) {
                    self.delete_breakwatch(2, translate_io_address(i), out);
                } else if let Some(i) = scan::delete_o_oct(s) {
                    self.delete_breakwatch(3, translate_io_address(i), out);
                } else if s == "DELETE" {
                    self.breakpoints.clear();
                } else if s == "BREAKPOINTS" {
                    self.dump_breakpoints(out);
                } else if s == "DUMP" {
                    self.dump(state, out);
                } else if let Some((i, j)) = scan::dump_oct_oct(s) {
                    self.last_type = 1;
                    self.last_n = i;
                    self.last_address = j;
                    self.dump(state, out);
                } else if let Some(j) = scan::dump_oct(s) {
                    self.last_type = 1;
                    self.last_n = 1;
                    self.last_address = j;
                    self.dump(state, out);
                } else if let Some(j) = scan::dump_i_oct(s) {
                    let i = translate_io_address(j);
                    if i == -1 {
                        let _ = writeln!(out, "0{:o} is not a supported i/o address.", j);
                    } else {
                        self.last_type = 2;
                        self.last_n = 1;
                        self.last_address = i;
                        self.dump(state, out);
                    }
                } else if let Some(j) = scan::dump_o_oct(s) {
                    let i = translate_io_address(j);
                    if i == -1 {
                        let _ = writeln!(out, "0{:o} is not a supported i/o address.", j);
                    } else {
                        self.last_type = 3;
                        self.last_n = 1;
                        self.last_address = i;
                        self.dump(state, out);
                    }
                } else if let Some((i, j)) = scan::edit_oct_oct(s) {
                    if i < 0 || i > 0o7777 {
                        let _ = writeln!(out, "Address o{:o} out of range.", i);
                    } else {
                        state.memory[i as usize] = j & 0o777_777;
                    }
                } else if let Some((i, j)) = scan::edit_i_oct_oct(s) {
                    let k = translate_io_address(i);
                    if k == -1 {
                        let _ = writeln!(out, "I/O address o{:o} is not supported.", i);
                    } else {
                        state.input_ports[k as usize] = j & 0o777_777;
                    }
                } else if let Some((i, j)) = scan::edit_o_oct_oct(s) {
                    if i == 0 {
                        state.output_ports[crate::IO_ODISCRETES] = j & 0o777_777;
                        // stock also calls ChannelOutputAGS (SocketAPI
                        // peripheral feed): silent stub in the oracle too.
                    } else {
                        let mut tmp = String::new();
                        state.output(i, j, &mut tmp);
                        let _ = out.write_all(tmp.as_bytes());
                    }
                } else if let Some(j) = scan::edit_a_oct(s) {
                    if !(0..=0o777_777).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.accumulator = j;
                    }
                    continue 'redraw;
                } else if let Some(j) = scan::edit_q_oct(s) {
                    if !(0..=0o777_777).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.quotient = j;
                    }
                    continue 'redraw;
                } else if let Some(j) = scan::edit_overflow_oct(s) {
                    if !(0..=1).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.overflow = j;
                    }
                    continue 'redraw;
                } else if let Some(j) = scan::edit_index_oct(s) {
                    if !(0..=7).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.index = j;
                    }
                    continue 'redraw;
                } else if let Some(j) = scan::edit_halt_oct(s) {
                    if !(0..=1).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.halt = j;
                    }
                    continue 'redraw;
                } else if let Some(j) = scan::edit_pc_oct(s) {
                    if !(0..=0o7777).contains(&j) {
                        let _ = writeln!(out, "Value out of range.");
                    } else {
                        state.program_counter = j;
                    }
                    continue 'redraw;
                } else if s == "BACKTRACES" {
                    self.list_backtraces(out);
                } else if let Some(i) = scan::backtrace_dec(s) {
                    // stock goto Redraw on success AND on failure
                    self.regress_to_backtrace(state, i, out);
                    continue 'redraw;
                } else if let Some((i, j)) = scan::disassemble_oct_oct(s) {
                    self.disassemble_count = i;
                    let c = self.disassemble_count;
                    self.disassemble(state, j, c, out);
                } else if let Some(j) = scan::disassemble_oct(s) {
                    let c = self.disassemble_count;
                    self.disassemble(state, j, c, out);
                } else if s == "DISASSEMBLE" {
                    let (c, pc) = (self.disassemble_count, state.program_counter);
                    self.disassemble(state, pc, c, out);
                } else if s == "COUNTS" {
                    for i in 0..32 {
                        let _ = writeln!(
                            out,
                            "{:02o}:\t{}\t{}\t\t{:02o}:\t{},1\t{}",
                            2 * i,
                            OPCODES[i],
                            self.instruction_counts[2 * i],
                            2 * i + 1,
                            OPCODES[i],
                            self.instruction_counts[2 * i + 1]
                        );
                    }
                } else if let Some(nm) = scan::print_str(s) {
                    let sym = if self.have_symbols {
                        st.resolve_symbol(&nm, 4 | 1)
                    } else {
                        None
                    };
                    if let Some(sym) = sym {
                        self.last_type = 1;
                        self.last_n = 1;
                        self.last_address = (sym.value.sreg & 0o7777) as i32;
                        self.dump(state, out);
                    } else {
                        let _ = writeln!(out, "Symbol not found.");
                    }
                } else if let Some(nm) = scan::whatis_str(s) {
                    st.what_is_symbol(&nm, out);
                } else if s == "LIST -" {
                    st.list_backup_source(out);
                } else if let Some((a, b)) = scan::list_dec_dec(s) {
                    st.list_source_range(a, b, out);
                } else if let Some(a) = scan::list_dec(s) {
                    st.list_source(None, a, out);
                } else if scan::list_str(s).is_some() {
                    // stock: sscanf(sraw,"%s %s",Dummy,FileName) then
                    // strtok ':' on FileName (case preserved from sraw)
                    let toks: Vec<&str> = sraw.split_whitespace().collect();
                    let fname = match toks.get(1) {
                        Some(t) => *t,
                        None => continue, // stock reads uninit stack (UB); skip
                    };
                    let mut parts = fname.splitn(2, ':');
                    let tname = parts.next().unwrap_or("");
                    if let Some(rest) = parts.next() {
                        let ln = c_atoi(rest);
                        st.list_source(Some(tname), ln, out);
                    } else if let Some(sym) = st.resolve_symbol(tname, 2) {
                        let f = String::from_utf8_lossy(&sym.file_name).into_owned();
                        let ln = sym.line_number as i32;
                        st.list_source(Some(&f), ln, out);
                    } else {
                        let _ = writeln!(out, "Invalid symbol name.");
                    }
                } else if s == "LIST" {
                    st.list_source(None, -1, out);
                } else if s.starts_with("SYMBOL-FILE") {
                    let toks: Vec<&str> = sraw.split_whitespace().collect();
                    if toks.len() == 2 {
                        self.symbol_file = toks[1].to_string();
                        st.reset();
                        let f = self.symbol_file.clone();
                        // stock: HaveSymbolsAGS = !ReadSymbolTable(file)
                        self.have_symbols = st.read(&f, out) == 0;
                    }
                } else if let Some(pat) = scan::symdump_str(s) {
                    if self.have_symbols {
                        st.dump_symbols(&pat, out);
                    } else {
                        let _ = writeln!(out, "No symbol table loaded.");
                    }
                } else if let Some(pat) = scan::files_str(s) {
                    if self.have_symbols {
                        st.dump_files(&pat, out);
                    } else {
                        let _ = writeln!(out, "No symbol table loaded.");
                    }
                } else {
                    let _ = writeln!(out, "Unrecognized command \"{}\".", s);
                }
            }
            break 'redraw;
        }
    }

    // --------------------------- BREAKPOINTS listing ---------------------------

    fn dump_breakpoints(&self, out: &mut impl Write) {
        if self.breakpoints.is_empty() {
            let _ = writeln!(out, "No breakpoints or watchpoints are defined.");
            return;
        }
        for b in &self.breakpoints {
            match b.btype {
                0 => {
                    let _ = out.write_all(b"Breakpoint");
                    if let Some(nm) = &b.symbol {
                        let _ = write!(out, " ({})", nm);
                    }
                    let _ = write!(out, " at address 0{:04o}", b.address);
                    if let Some((f, l)) = &b.file_line {
                        let _ = write!(out, " in file {}:{}", f, l);
                    }
                    let _ = out.write_all(b"\n");
                }
                1 => {
                    let _ = out.write_all(b"Memory watchpoint");
                    if let Some(nm) = &b.symbol {
                        let _ = write!(out, " ({})", nm);
                    }
                    let _ = writeln!(out, " at address 0{:04o}.", b.address);
                }
                2 | 3 => {
                    let _ = out.write_all(if b.btype == 2 { b"Input watchpoint" } else { b"Output watchpoint" });
                    let mut j = b.address;
                    let io2001 = crate::IO_2001 as i32;
                    let io2200 = crate::IO_2200 as i32;
                    let io6001 = crate::IO_6001 as i32;
                    let io6200 = crate::IO_6200 as i32;
                    if b.btype == 3 && j == crate::IO_ODISCRETES as i32 {
                        j = 0;
                    } else if (io2001..=io2200).contains(&j) {
                        j = 0o2000 + (1 << (j - io2001));
                    } else if (io6001..=io6200).contains(&j) {
                        j = 0o6000 + (1 << (j - io6001));
                    } else {
                        j = -1;
                    }
                    let _ = writeln!(out, " at address 0{:04o}.", j);
                }
                4 => {
                    let _ = writeln!(out, "Pattern 0{:011o} with mask 0{:011o}.", b.address, b.value);
                }
                _ => {}
            }
        }
    }
}

/// C atoi (whitespace, sign, digits; 0 on garbage).
fn c_atoi(s: &str) -> i32 {
    scan::atoi(s)
}

// ------------------------------ HelpAGS ------------------------------
// All strings copied verbatim from DebuggerHookAGS.c (HelpAGS).
// MAX_FILE_DUMP / MAX_SYM_DUMP are 1000 (agc_symtab.h).

fn help_ags(s: &str, out: &mut impl Write) {
    let t: &[&str] = match s {
        "HELP" => &[
            "\n",
            "Unless otherwise specified, all numbers are in octal notation.\n",
            "Addresses are a single octal number (like 130 or 4655). Input\n",
            "ports are prefixed with I (like I1, I5) and output ports are\n",
            "prefixed with O (like O2, O4).\n",
            "\n",
            "For information on specific topics, use one of the following:\n",
            "\thelp backtrace\n",
            "\thelp backtraces\n",
            "\thelp break\n",
            "\thelp breakpoints\n",
            "\thelp cont\n",
            "\thelp cont-til-new\n",
            "\thelp delete\n",
            "\thelp disassemble\n",
            "\thelp dump\n",
            "\thelp edit\n",
            "\thelp files\n",
            "\thelp list\n",
            "\thelp pattern\n",
            "\thelp print\n",
            "\thelp quit\n",
            "\thelp step\n",
            "\thelp sym-dump\n",
            "\thelp symbol-file\n",
            "\thelp watch\n",
            "\thelp whatis",
            "\n",
        ],
        "HELP BACKTRACE" => &[
            "\n",
            "backtrace N\n",
            "\tJump to a given backtrace point, as identified by the\n",
            "\tindex numbers shown in the 'backtraces' command.\n",
            "\tIndex 0 is the most recent backtrace point, index 1\n",
            "\tthe next-most-recent, and so on.  This restores all\n",
            "\terasable memory and i/o channels.  However, any\n",
            "\tperipherals (such as a DSKY) will not necessarily\n",
            "\treturn to their previous states.\n",
            "\n",
        ],
        "HELP BACKTRACES" => &["\n", "backtraces\n", "\tDisplays the most recent backtrace points.\n", "\n"],
        "HELP BREAK" => &[
            "\n",
            "break A\n",
            "\tSet a breakpoint at A, where A is:\n",
            "\t  LABEL:    set a breakpoint at the label\n",
            "\t  LINE:     set a breakpoint in the current file at a line number\n",
            "\t  *ADDRESS: set a breakpoint at address A.\n",
            "\n",
        ],
        "HELP BREAKPOINTS" => &[
            "\n",
            "breakpoints\n",
            "\tList the defined breakpoints, watchpoints, and patterns.\n",
            "\n",
        ],
        "HELP CONT" => &[
            "\n",
            "cont\n",
            "\tContinue execution.  The program will continue executing\n",
            "\tuntil a breakpoint is reached or, in Linux or (for versions\n",
            "\t20040810 or later) Win32, until you hit the carriage-return\n",
            "\tkey.\n",
            "\n",
        ],
        "HELP CONT-TIL-NEW" => &[
            "\n",
            "cont-til-new\n",
            "\tContinue execution until a new type of instruction is reached.\n",
            "\n",
        ],
        "HELP DELETE" => &[
            "\n",
            "delete [A]\n",
            "\tDelete the breakpoint or watchpoint at address A.  If \n",
            "\tA is omitted, all breakpoints and watchpoints are deleted.\n",
            "\n",
            "delete V M\n",
            "\tDelete the pattern with value V and mask M.\n",
            "\n",
        ],
        "HELP DISASSEMBLE" => &[
            "\n",
            "disassemble [A] <N>\n",
            "\tDisassemble N instructions beginning at address A. If\n",
            "\tN is ommitted, only a single instruction is displayed\n",
            "\n",
        ],
        "HELP DUMP" => &[
            "\n",
            "dump [N] A\n",
            "\tDump values of N memory or i/o channel locations, from\n",
            "\taddress A.  If N is omitted, it defaults to 1.\n",
            "\n",
            "dump\n",
            "\tSimply repeat the last DUMP performed.\n",
            "\n",
        ],
        "HELP EDIT" => &[
            "\n",
            "edit [A] V\n",
            "\tChange value of memory location or i/o channel A to V.\n",
            "\tSpecial cases of the EDIT command include:\n",
            "\tEDIT A V: Sets the Accumulator register to V\n",
            "\tEDIT Q V: Sets the Quotient register to V\n",
            "\tEDIT OVERFLOW V: Sets the Overflow register to V\n",
            "\tEDIT INDEX V: Sets the Index register to V\n",
            "\tEDIT HALT V: Sets the Halt register to V\n",
            "\tEDIT PC V: Sets the Program Counter to V\n",
            "\n",
        ],
        "HELP FILES" => &[
            "\n",
            "files RegularExpression\n",
            "\tDumps all of the source files whose names match the specified\n",
            "\tregular expression.  For example,\n",
            "\t\tfiles not           All files containing NOT.\n",
            "\t\tfiles ^not          All files beginning with NOT.\n",
            "\t\tfiles not$          All files ending with NOT.\n",
            "\t\tfiles (^not)|(not$) Beginning or ending with NOT.\n",
            "\tThe list is arbitrarily truncated after 1000 files.\n",
        ],
        "HELP LIST" => &[
            "\n",
            "list\n",
            "\tList displays lines in a source file. There are several\n",
            "\tvariants of this command\n",
            "\t  list FILENAME:LINENO, to list around a line number in a file\n",
            "\t  list LABEL, to list beginning at a label\n",
            "\t  list LINENO, to list around a line in the current file\n",
            "\t  list FROM,TO, to list a range of lines\n",
            "\t  list -, to list lines previous to the current listing\n",
            "\t  list, to list the next set of lines\n",
            "\n",
        ],
        "HELP PATTERN" => &[
            "\n",
            "pattern V M\n",
            "\tSet a pattern with value V and mask M.  A \"pattern\"\n",
            "\tis like a breakpoint, except that instead of halting\n",
            "\tupon reaching a certain address, the program-halt occurs\n",
            "\tupon reaching a certain value (V) at the program counter.\n",
            "\tThe instruction stored at the program counter is logically\n",
            "\tbitwise ANDed with the mask M before comparing it to V.\n",
            "\tThis can be used (for example) to select a given instruction\n",
            "\ttype.  V and M are both in octal.\n",
            "\n",
        ],
        "HELP PRINT" => &["\n", "print S\n", "\tPrints out the value of the symbol S\n"],
        "HELP QUIT" => &["\n", "quit (or exit)\n", "\tEnd the program.\n", "\n"],
        "HELP STEP" => &[
            "\n",
            "step [N] (or next [N])\n",
            "\tStep through N instructions.  If omitted, N defaults to 1.\n",
            "\tYou can also use just the first letter, as shorthand.\n",
            "\n",
        ],
        "HELP SYM-DUMP" => &[
            "\n",
            "sym-dump RegularExpression\n",
            "\tDumps all of the symbols whose names match the specified\n",
            "\tregular expression.  For example,\n",
            "\t\tsym-dump not           All symbols containing NOT.\n",
            "\t\tsym-dump ^not          All symbols beginning with NOT.\n",
            "\t\tsym-dump not$          All symbols ending with NOT.\n",
            "\t\tsym-dump (^not)|(not$) Beginning or ending with NOT.\n",
            "\tThe list is arbitrarily truncated after 1000 symbols.\n",
        ],
        "HELP SYMBOL-FILE" => &["\n", "symbol-file FILE\n", "\tLoads the FILE as the symbol table\n", "\n"],
        "HELP WATCH" => &[
            "\n",
            "watch A\n",
            "\tHalt execution when a value is written to the address A.\n",
            "\tThe break occurs AFTER the value is changed, but the\n",
            "\t\"before\" and \"after\" values stored at the address\n",
            "\tare displayed after execution stops.  The address\n",
            "\tobviously has to be in erasable memory or i/o-channel memory.\n",
            "\tNote that the value stored at the address has to CHANGE to\n",
            "\ttrigger the break.\n",
            "\n",
        ],
        "HELP WHATIS" => &["\n", "whatis S\n", "\tPrints information about the symbol S\n", "\n"],
        _ => &[],
    };
    for line in t {
        let _ = out.write_all(line.as_bytes());
    }
    if s == "HELP" {
        let _ = out.write_all(b"\n");
    }
}
// ------------------------------ sscanf emulation ------------------------------
// Faithful to glibc sscanf for the format strings used by
// DebuggerHookAGS.c.  Each helper returns Some only when the stock
// `N == sscanf(...)` test would succeed on the whole `&&` condition it
// guards (count semantics preserved exactly).

mod scan {
    struct Sc<'a> {
        b: &'a [u8],
        i: usize,
        n: usize,
    }

    impl<'a> Sc<'a> {
        fn new(s: &'a str) -> Self {
            Sc { b: s.as_bytes(), i: 0, n: 0 }
        }
        fn lit(&mut self, l: &[u8]) -> bool {
            for &c in l {
                if c == b' ' {
                    // a space in a C format string skips 0+ whitespace
                    while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
                        self.i += 1;
                    }
                } else if self.i < self.b.len() && self.b[self.i] == c {
                    self.i += 1;
                } else {
                    return false;
                }
            }
            true
        }
        fn ws(&mut self) {
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
                self.i += 1;
            }
        }
        fn num(&mut self, radix: u32) -> Option<i32> {
            self.ws();
            let mut sign: i64 = 1;
            let mut j = self.i;
            if j < self.b.len() && (self.b[j] == b'-' || self.b[j] == b'+') {
                if self.b[j] == b'-' {
                    sign = -1;
                }
                j += 1;
            }
            let start = j;
            let mut v: i64 = 0;
            while j < self.b.len() {
                match (self.b[j] as char).to_digit(radix) {
                    Some(d) => {
                        v = v * radix as i64 + d as i64;
                        j += 1;
                    }
                    None => break,
                }
            }
            if j == start {
                return None; // conversion failure: sscanf stops counting
            }
            self.n += 1;
            self.i = j;
            Some((sign * v) as i32)
        }
        fn oct(&mut self) -> Option<i32> {
            self.num(8)
        }
        fn dec(&mut self) -> Option<i32> {
            self.num(10)
        }
        fn tok(&mut self) -> Option<String> {
            self.ws();
            let start = self.i;
            while self.i < self.b.len() && !(self.b[self.i] as char).is_ascii_whitespace() {
                self.i += 1;
            }
            if self.i == start {
                return None;
            }
            self.n += 1;
            Some(String::from_utf8_lossy(&self.b[start..self.i]).into_owned())
        }
    }

    fn pre<'b>(s: &'b str, prefix: &[u8]) -> Option<Sc<'b>> {
        let mut sc = Sc::new(s);
        if sc.lit(prefix) {
            Some(sc)
        } else {
            None
        }
    }

    pub(super) fn step_oct(s: &str) -> Option<i32> {
        pre(s, b"STEP")?.oct()
    }
    pub(super) fn next_oct(s: &str) -> Option<i32> {
        pre(s, b"NEXT")?.oct()
    }
    /// `1 == sscanf(s, "BREAK %d%s", &LineNumber, Garbage)`: exactly one
    /// conversion, i.e. a decimal with NO trailing token.
    pub(super) fn break_dec(s: &str) -> Option<i32> {
        let mut sc = pre(s, b"BREAK ")?;
        let d = sc.dec()?;
        if sc.tok().is_some() {
            return None; // count 2 fails the `1 ==` test
        }
        Some(d)
    }
    pub(super) fn break_str(s: &str) -> Option<String> {
        pre(s, b"BREAK ")?.tok()
    }
    pub(super) fn break_star_oct(s: &str) -> Option<i32> {
        pre(s, b"BREAK *")?.oct()
    }
    pub(super) fn watch_str(s: &str) -> Option<String> {
        pre(s, b"WATCH ")?.tok()
    }
    pub(super) fn watch_oct(s: &str) -> Option<i32> {
        pre(s, b"WATCH")?.oct()
    }
    pub(super) fn watch_i_oct(s: &str) -> Option<i32> {
        pre(s, b"WATCH I")?.oct()
    }
    pub(super) fn watch_o_oct(s: &str) -> Option<i32> {
        pre(s, b"WATCH O")?.oct()
    }
    pub(super) fn pattern_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"PATTERN ")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn delete_oct(s: &str) -> Option<i32> {
        pre(s, b"DELETE")?.oct()
    }
    pub(super) fn delete_i_oct(s: &str) -> Option<i32> {
        pre(s, b"DELETE I")?.oct()
    }
    pub(super) fn delete_o_oct(s: &str) -> Option<i32> {
        pre(s, b"DELETE O")?.oct()
    }
    pub(super) fn dump_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"DUMP")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn dump_oct(s: &str) -> Option<i32> {
        pre(s, b"DUMP")?.oct()
    }
    pub(super) fn dump_i_oct(s: &str) -> Option<i32> {
        pre(s, b"DUMP I")?.oct()
    }
    pub(super) fn dump_o_oct(s: &str) -> Option<i32> {
        pre(s, b"DUMP O")?.oct()
    }
    pub(super) fn edit_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"EDIT")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn edit_i_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"EDIT I")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn edit_o_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"EDIT O")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn edit_a_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT A ")?.oct()
    }
    pub(super) fn edit_q_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT Q ")?.oct()
    }
    pub(super) fn edit_overflow_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT OVERFLOW ")?.oct()
    }
    pub(super) fn edit_index_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT INDEX ")?.oct()
    }
    pub(super) fn edit_halt_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT HALT ")?.oct()
    }
    pub(super) fn edit_pc_oct(s: &str) -> Option<i32> {
        pre(s, b"EDIT PC ")?.oct()
    }
    pub(super) fn backtrace_dec(s: &str) -> Option<i32> {
        pre(s, b"BACKTRACE")?.dec()
    }
    pub(super) fn disassemble_oct_oct(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"DISASSEMBLE")?;
        let a = sc.oct()?;
        let b = sc.oct()?;
        Some((a, b))
    }
    pub(super) fn disassemble_oct(s: &str) -> Option<i32> {
        pre(s, b"DISASSEMBLE")?.oct()
    }
    pub(super) fn print_str(s: &str) -> Option<String> {
        pre(s, b"PRINT ")?.tok()
    }
    pub(super) fn whatis_str(s: &str) -> Option<String> {
        pre(s, b"WHATIS ")?.tok()
    }
    pub(super) fn list_dec_dec(s: &str) -> Option<(i32, i32)> {
        let mut sc = pre(s, b"LIST ")?;
        let a = sc.dec()?;
        if !sc.lit(b",") {
            return None;
        }
        let b = sc.dec()?;
        Some((a, b))
    }
    pub(super) fn list_dec(s: &str) -> Option<i32> {
        pre(s, b"LIST ")?.dec()
    }
    pub(super) fn list_str(s: &str) -> Option<String> {
        pre(s, b"LIST ")?.tok()
    }
    pub(super) fn symdump_str(s: &str) -> Option<String> {
        pre(s, b"SYM-DUMP")?.tok()
    }
    pub(super) fn files_str(s: &str) -> Option<String> {
        pre(s, b"FILES")?.tok()
    }

    pub(super) fn atoi(s: &str) -> i32 {
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() && (b[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        let mut sign: i64 = 1;
        if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
            if b[i] == b'-' {
                sign = -1;
            }
            i += 1;
        }
        let mut v: i64 = 0;
        while i < b.len() {
            match (b[i] as char).to_digit(10) {
                Some(d) => {
                    v = v * 10 + d as i64;
                    i += 1;
                }
                None => break,
            }
        }
        (sign * v) as i32
    }
}
