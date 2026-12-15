//! Port of oracle/stock/timing.c — per-instruction AP-101S execution times
//! under two models: POO section-17 (default) and the HAL/S-FC PASS2
//! compiler estimate (`Cpu::timing_pass2`). Table data in `tables.rs`.
//! Stock quirks pinned here are catalogued in NOTES.md.

use crate::seam::{Cpu, OPTYPE_SHFT};
use crate::tables::{
    BRANCH_NOT_TAKEN, BRANCH_TAKEN, PLAIN_TIMES, POO_TIMING_TABLE, SHIFT_BASE, SHIFT_PER_UNIT,
    TIMING_TABLE,
};

pub use crate::tables::PooRow;

/// timing.h INSTR_TIME_UNKNOWN_US — the untabulated-instruction floor.
pub const INSTR_TIME_UNKNOWN_US: f64 = 0.25;

// instr.h NM_* opcode identity bits (InstrDesc.nmBits).
pub const NM_MVH: u32 = 1 << 0;
pub const NM_NCT: u32 = 1 << 1;
pub const NM_SUM: u32 = 1 << 2;
pub const NM_LXA: u32 = 1 << 3;
pub const NM_LXAR: u32 = 1 << 4;
pub const NM_ICR: u32 = 1 << 5;
pub const NM_IAL: u32 = 1 << 6;

const DINSTR_FIELD_TABLE_SIZE: usize = 128;

/// instr.h DInstr (only the fields this tier reads).
#[derive(Clone)]
pub struct DInstr {
    field: [u32; DINSTR_FIELD_TABLE_SIZE],
    present: [bool; DINSTR_FIELD_TABLE_SIZE],
    pub has_ia: bool,
    pub has_ii: bool,
    pub ia: u32,
    pub ii: u32,
    pub nia_incr: i32,
}

impl DInstr {
    pub fn new() -> Self {
        DInstr {
            field: [0; DINSTR_FIELD_TABLE_SIZE],
            present: [false; DINSTR_FIELD_TABLE_SIZE],
            has_ia: false,
            has_ii: false,
            ia: 0,
            ii: 0,
            nia_incr: 0,
        }
    }
    pub fn df_has(&self, c: u8) -> bool {
        self.present[c as usize]
    }
    pub fn df_get(&self, c: u8) -> u32 {
        self.field[c as usize]
    }
    pub fn df_set(&mut self, c: u8, v: u32) {
        self.field[c as usize] = v;
        self.present[c as usize] = true;
    }
}

/// instr.h InstrDesc (only the fields this tier reads/binds).
pub struct InstrDesc {
    pub nm: String,
    pub nm_bits: u32,
    pub op_type: i32,
    poo_row: Option<&'static PooRow>,
    poo_override_possible: bool,
}

impl InstrDesc {
    pub fn new(nm: &str, op_type: i32) -> Self {
        let mut d = InstrDesc {
            nm: nm.to_string(),
            nm_bits: nm_bits_of(nm),
            op_type,
            poo_row: None,
            poo_override_possible: false,
        };
        d.bind();
        d
    }

    /// instr_timing_bind(): settle the timing row + override flag once.
    pub fn bind(&mut self) {
        self.poo_row = POO_TIMING_TABLE.iter().find(|r| r.nm == self.nm);
        self.poo_override_possible = POO_OVERRIDE_NAMES.iter().any(|n| *n == self.nm);
    }
}

/// Mirror of cpu_instr.c's per-mnemonic nmBits assignment.
pub fn nm_bits_of(nm: &str) -> u32 {
    let mut b = 0;
    if nm == "MVH" { b |= NM_MVH; }
    if nm == "NCT" { b |= NM_NCT; }
    if nm == "SUM" { b |= NM_SUM; }
    if nm == "LXA" { b |= NM_LXA; }
    if nm == "LXAR" { b |= NM_LXAR; }
    if nm == "ICR" { b |= NM_ICR; }
    if nm == "IAL" { b |= NM_IAL; }
    b
}

/// Derived from poo_override's own name comparisons (stock comment: add a
/// name there and it must appear here too).
const POO_OVERRIDE_NAMES: [&str; 20] = [
    "D", "DR", "ICR", "ISPB", "LXA", "LXAR", "M", "ME", "MER", "MR", "NCT", "SLDL", "SLL", "SRA",
    "SRDA", "SRDL", "SRDR", "SRL", "SRR", "SUM",
];

fn is_indexed(v: &DInstr) -> bool {
    v.df_has(b'i') && v.df_get(b'i') != 0
}

/// Historical "(SHL(F,1)+IA) > 0".
fn is_extended_indirect(v: &DInstr) -> bool {
    v.has_ia && v.has_ii && ((v.ia | v.ii) != 0)
}

/// instr_time_pre_n(): capture operand state before execution.
pub fn instr_time_pre_n(cpu: &mut Cpu, desc: &InstrDesc, v: &DInstr, hw1: u32) -> u32 {
    cpu.time_poo_override_us = -1.0;

    if desc.op_type == OPTYPE_SHFT {
        return cpu.g_shift_cnt(hw1);
    }

    if desc.nm_bits & NM_MVH != 0 {
        let r1 = cpu.r(v.df_get(b'x') as usize);
        let r2 = cpu.r(v.df_get(b'y') as usize);
        let dest_addr = (r1 >> 16) & 0xffff;
        let count = r1 & 0xffff;
        if count & 0x8000 != 0 {
            // negative count: no-op move; PSW-DSR destination path is 2.25 us faster
            cpu.time_poo_override_us = if dest_addr & 0x8000 != 0 { 7.5 - 2.25 } else { 7.5 };
            return count;
        }
        let mut src_addr = (r2 >> 16) & 0x7fff;
        if r2 & 0x8000_0000 != 0 {
            src_addr = ((r2 & 0xf) << 15) | src_addr;
        }
        let dest_uses_dsr = dest_addr & 0x8000 != 0;
        let mut dest_addr = dest_addr;
        if dest_uses_dsr {
            dest_addr = (cpu.psw.dsr() << 15) | (dest_addr & 0x7fff);
        } else {
            let dse = cpu.reg_files[cpu.psw.reg_set()].get_dse(v.df_get(b'x') as usize);
            dest_addr = (dse << 15) | (dest_addr & 0x7fff);
        }
        let mut t;
        if count == 0 {
            t = 7.75;
        } else if src_addr.wrapping_sub(dest_addr) == 1 {
            // stock C compares (uint32 src - uint32 dest) == 1 — wraps; mirrored
            t = 9.5 + 1.75 * (count as f64);
        } else if count % 2 == 0 {
            t = 10.25 + 0.875 * (count as f64);
        } else {
            t = 12.0 + 0.875 * ((count - 1) as f64);
        }
        if dest_uses_dsr {
            t -= 2.25;
        }
        cpu.time_poo_override_us = t;
        return count;
    }

    if desc.nm_bits & NM_NCT != 0 {
        let mut v2 = cpu.r(v.df_get(b'y') as usize);
        if v2 == 0 {
            return 0;
        }
        let mut n = 0u32;
        while n < 32 && ((v2 >> 31) & 1) == ((v2 >> 30) & 1) {
            v2 <<= 1;
            n += 1;
        }
        return n;
    }
    if desc.nm_bits & NM_SUM != 0 {
        return (cpu.r(v.df_get(b'y') as usize) >> 16) & 0xffff;
    }
    if desc.nm_bits & (NM_LXA | NM_LXAR) != 0 {
        return cpu.reg_files[cpu.psw.reg_set()].get_dse(v.df_get(b'x') as usize);
    }
    if desc.nm_bits & NM_ICR != 0 {
        return (cpu.r(v.df_get(b'y') as usize) >> 27) & 0x1f;
    }
    0
}

/// resolve_times_index(): TIMES() index 0-94 -> concrete number.
fn resolve_times_index(idx: u8, pre_n: u32, branch_taken: bool) -> f64 {
    if idx == 0 {
        return 0.0; // historical unused slot: "no time recorded"
    }
    if idx < 84 {
        return PLAIN_TIMES[idx as usize];
    }
    if idx == 84 {
        // MVH parametric, resolved from the real count (stock does too)
        let n = (pre_n & 0xffff) as u16 as i16;
        if n == 1 {
            return 11.25;
        }
        if n == 0 {
            return 7.75;
        }
        if n < 0 {
            return 7.5;
        }
        if n % 2 == 0 {
            return 10.25 + 0.875 * (n as f64);
        }
        return 12.0 + 0.875 * ((n - 1) as f64);
    }
    if idx <= 90 {
        let k = (idx - 85) as usize;
        return if branch_taken { BRANCH_TAKEN[k] } else { BRANCH_NOT_TAKEN[k] };
    }
    if idx <= 94 {
        let k = (idx - 91) as usize;
        return SHIFT_BASE[k] + SHIFT_PER_UNIT[k] * (pre_n as f64);
    }
    0.0
}

/// xt_pick(): pick the addressing-mode column, "--" falls back to normal.
fn xt_pick(t: &[f64; 7], xt_case: i32) -> f64 {
    let x = if xt_case >= 0 && xt_case < 7 { t[xt_case as usize] } else { t[0] };
    if x < 0.0 {
        t[0]
    } else {
        x
    }
}

/// poo_override(): rows the manual states as formula/condition.
/// Negative return = "no override; use the table row".
fn poo_override(cpu: &Cpu, desc: &InstrDesc, v: &DInstr, pre_n: u32, xt_case: i32) -> f64 {
    let nm = desc.nm.as_str();
    let odd_r = (v.df_get(b'x') & 1) != 0;

    if cpu.time_poo_override_us >= 0.0 {
        return cpu.time_poo_override_us; // MVH, computed before execution
    }
    if !desc.poo_override_possible {
        return -1.0;
    }

    const D_ODD: [f64; 7] = [4.675, 8.8, 7.55, 7.55, 7.55, 9.8, 10.05];
    // NOTES: timing.c:600 M_ODD table verbatim — 6.28 is a µs value, not consts::TAU.
    #[allow(clippy::approx_constant)]
    const M_ODD: [f64; 7] = [2.15, 6.28, 7.28, 6.03, 7.28, 8.53, 10.28];
    const ME_ODD: [f64; 7] = [5.75, 10.0, 9.75, 9.75, 9.75, 11.0, 12.75];

    if odd_r {
        if nm == "DR" { return 4.675; }
        if nm == "MR" { return 2.15; }
        if nm == "MER" { return 5.5; }
        if nm == "D" { return xt_pick(&D_ODD, xt_case); }
        if nm == "M" { return xt_pick(&M_ODD, xt_case); }
        if nm == "ME" { return xt_pick(&ME_ODD, xt_case); }
    } else if nm == "ME" && v.nia_incr == 1 {
        return 5.75; // short (SRS) form is 5.75 either parity
    }

    // stock checks SLL before SRA/SRL/SRR/SRDA: with per-name equality all
    // orders agree; kept verbatim for poison traceability.
    if nm == "SLL" { return 0.675 + 0.1 * (pre_n as f64); }
    if nm == "SRA" { return 0.65 + 0.1 * (pre_n as f64); }
    if nm == "SRL" { return 0.65 + 0.1 * (pre_n as f64); }
    if nm == "SRR" { return 0.65 + 0.1 * ((pre_n % 32) as f64); }
    if nm == "SLDL" { return 1.0 + 0.25 * (pre_n as f64); }
    if nm == "SRDA" { return 1.0 + 0.25 * (pre_n as f64); }
    if nm == "SRDL" { return 1.0 + 0.1 * (pre_n as f64); }
    if nm == "SRDR" {
        return 2.0 + 0.5 * (if pre_n < 32 { pre_n } else { pre_n - 32 }) as f64;
    }

    if nm == "NCT" {
        return 1.05 + 0.075 * (pre_n as f64);
    }

    if nm == "SUM" {
        // over-estimates early-out scans; stock's own acknowledged gap.
        let n = if pre_n != 0 { pre_n } else { 1 };
        return 2.5 * (n as f64);
    }

    if nm == "LXA" || nm == "LXAR" {
        // -1.25 us microcode early-out when the loaded DSE is already there.
        let dse_now = cpu.reg_files[cpu.psw.reg_set()].get_dse(v.df_get(b'x') as usize);
        if dse_now != pre_n {
            return -1.0;
        }
        return match desc.poo_row {
            Some(p) => xt_pick(&p.t, xt_case) - 1.25,
            None => -1.0,
        };
    }

    if nm == "ISPB" {
        // stock cutoff is M1 >= 4 (M1 = 4 is an illegal encoding; see NOTES)
        if v.df_get(b'x') >= 4 {
            return 0.125;
        }
        return -1.0;
    }

    if nm == "ICR" {
        return match pre_n {
            0x00 => 5.5,  // read counter 1
            0x01 => 5.75, // read counter 2
            0x08 => 3.5,  // load counter 1
            0x09 => 3.75, // load counter 2
            0x05 => 20.25, // read AGE
            0x0d => 20.0, // load AGE
            _ => -1.0,    // undocumented: table row
        };
    }

    -1.0
}

/// instr_time_poo(): section-17 hardware model — the default.
fn instr_time_poo(cpu: &Cpu, desc: &InstrDesc, v: &DInstr, pre_n: u32, branch_taken: bool) -> f64 {
    let xt_case = cpu.xt_case;

    let ovr = poo_override(cpu, desc, v, pre_n, xt_case);
    if ovr >= 0.0 {
        return ovr;
    }
    let p = match desc.poo_row {
        Some(p) => p,
        None => return INSTR_TIME_UNKNOWN_US,
    };
    if xt_case == 0 && p.bt[0] >= 0.0 {
        return if branch_taken { p.bt[0] } else { p.bt[1] };
    }
    let t = xt_pick(&p.t, xt_case);
    if t < 0.0 {
        INSTR_TIME_UNKNOWN_US
    } else {
        t
    }
}

/// find_entry(): PASS2 mnemonic table lookup.
fn find_entry(nm: &str) -> Option<(u8, u8, u8)> {
    TIMING_TABLE.iter().find(|e| e.0 == nm).map(|e| (e.1, e.2, e.3))
}

/// instr_time_pass2(): the HAL/S-FC PASS2 compiler's estimate.
fn instr_time_pass2(cpu: &Cpu, desc: &InstrDesc, v: &DInstr, pre_n: u32, branch_taken: bool) -> f64 {
    let nm = desc.nm.as_str();
    let odd_r = (v.df_get(b'x') & 1) != 0;
    let indexed = is_indexed(v);
    let see_poo = is_extended_indirect(v);

    if odd_r && nm == "MR" {
        return PLAIN_TIMES[11];
    }
    if odd_r && nm == "DR" {
        return PLAIN_TIMES[21];
    }
    if odd_r && nm == "MER" {
        return PLAIN_TIMES[27];
    }
    if odd_r && nm == "M" {
        return if indexed {
            if see_poo { PLAIN_TIMES[31] } else { PLAIN_TIMES[54] }
        } else {
            PLAIN_TIMES[21]
        };
    }
    if odd_r && nm == "D" {
        return if indexed {
            if see_poo { PLAIN_TIMES[39] } else { PLAIN_TIMES[52] }
        } else {
            PLAIN_TIMES[21]
        };
    }
    if odd_r && nm == "ME" {
        return if indexed {
            if see_poo { PLAIN_TIMES[50] } else { PLAIN_TIMES[62] }
        } else {
            PLAIN_TIMES[29]
        };
    }

    let e = match find_entry(nm) {
        Some(e) => e,
        None => return instr_time_poo(cpu, desc, v, pre_n, branch_taken),
    };
    let (normal, indirect, index) = e;
    let idx = if (indirect != 0 || index != 0) && indexed {
        if see_poo {
            indirect
        } else {
            index
        }
    } else {
        normal
    };
    let t = resolve_times_index(idx, pre_n, branch_taken);
    if t > 0.0 {
        t
    } else {
        INSTR_TIME_UNKNOWN_US
    }
}

/// instr_time_us(): execution time in us of the just-executed instruction.
pub fn instr_time_us(cpu: &Cpu, desc: &InstrDesc, v: &DInstr, pre_n: u32, branch_taken: bool) -> f64 {
    if cpu.timing_pass2 {
        instr_time_pass2(cpu, desc, v, pre_n, branch_taken)
    } else {
        instr_time_poo(cpu, desc, v, pre_n, branch_taken)
    }
}
