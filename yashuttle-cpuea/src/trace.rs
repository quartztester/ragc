//! Fixture-driven trace reproduction — formats byte-identical to
//! oracle/probe.c `trace <section>`. Inputs are the probe's `emit` dumps
//! (tests/fixtures/*.in, committed); expected outputs are the oracle's
//! traces (tests/golden/*.golden, committed).

use crate::cpu::{Cpu, DInstr};

pub struct VOpts {
    pub nia_incr: i32,
    pub op_type: i32,
    pub addr_width: i32,
    pub index_width: i32,
    pub has_i: bool,
    pub i: u32,
    pub has_d: bool,
    pub d: u32,
    pub has_b: bool,
    pub b: u32,
    pub has_idx: bool,
    pub idx: u32,
    pub ia: u32,
    pub ii: u32,
}

fn nums(line: &str) -> Vec<u64> {
    line.split_whitespace().map(|t| t.parse().expect("fixture num")).collect()
}

pub fn read_lines(path: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .lines()
        .map(|s| s.to_string())
        .collect()
}

pub fn parse_vopts(line: &str) -> VOpts {
    let n = nums(line);
    VOpts {
        nia_incr: n[0] as i32,
        op_type: n[1] as i32,
        addr_width: n[2] as i32,
        index_width: n[3] as i32,
        has_i: n[4] != 0,
        i: n[5] as u32,
        has_d: n[6] != 0,
        d: n[7] as u32,
        has_b: n[8] != 0,
        b: n[9] as u32,
        has_idx: n[10] != 0,
        idx: n[11] as u32,
        ia: n[12] as u32,
        ii: n[13] as u32,
    }
}

/// make_v from stock test_cpu_ea.c.
pub fn make_v(o: &VOpts) -> DInstr {
    let mut v = DInstr::new();
    v.nia_incr = o.nia_incr;
    v.op_type = o.op_type;
    v.addr_width = o.addr_width;
    v.index_width = o.index_width;
    if o.has_i {
        v.df_set(b'I', o.i);
    }
    if o.has_d {
        v.df_set(b'd', o.d);
    }
    if o.has_b {
        v.df_set(b'b', o.b);
    }
    if o.has_idx {
        v.df_set(b'i', o.idx);
        v.ia = o.ia;
        v.ii = o.ii;
    }
    v
}

pub struct Baseline {
    pub regs: [[u32; 9]; 3],
    pub dse: [[u32; 4]; 3],
    pub mem: Vec<u16>,
    pub psw1: u32,
    pub psw2: u32,
}

pub fn parse_baseline(path: &std::path::Path) -> Baseline {
    let l = read_lines(path);
    let v: Vec<u64> = l.iter().map(|s| s.trim().parse().expect("baseline num")).collect();
    let mut regs = [[0u32; 9]; 3];
    let mut i = 0usize;
    for bank in 0..3 {
        for r in 0..9 {
            regs[bank][r] = v[i] as u32;
            i += 1;
        }
    }
    let mut dse = [[0u32; 4]; 3];
    for bank in 0..3 {
        for r in 0..4 {
            dse[bank][r] = v[i] as u32;
            i += 1;
        }
    }
    let mem: Vec<u16> = v[i..i + 4096].iter().map(|&x| x as u16).collect();
    i += 4096;
    Baseline { regs, dse, mem, psw1: v[i] as u32, psw2: v[i + 1] as u32 }
}

/// load_baseline from stock test_cpu_ea.c (regs, dse, mem, psw).
pub fn load_baseline(cpu: &mut Cpu, b: &Baseline) {
    for bank in 0..3 {
        cpu.reg_files[bank].regs.copy_from_slice(&b.regs[bank]);
        for r in 0..4 {
            cpu.reg_files[bank].set_dse(r as u32, b.dse[bank][r]);
        }
    }
    for (a, &m) in b.mem.iter().enumerate() {
        cpu.ram.set16(a as u32, m as u32, false);
    }
    cpu.ram.clear_touched();
    cpu.psw.load(b.psw1, b.psw2);
}

fn baseline_mem(b: &Baseline, a: u32) -> u32 {
    if (a as usize) < b.mem.len() {
        b.mem[a as usize] as u32
    } else {
        0
    }
}

/// probe.c print_diffs: registers 0..8 per bank vs baseline, then every
/// halfword the run actually wrote (probe full-scans; the touched set is the
/// same diff because all stores route through MemBus).
fn append_diffs(out: &mut String, cpu: &Cpu, b: &Baseline) {
    out.push_str(" R");
    for bank in 0..3 {
        for r in 0..9 {
            let got = cpu.reg_files[bank].regs[r];
            if got != b.regs[bank][r] {
                out.push_str(&format!(" {bank}:{r}:{got}"));
            }
        }
    }
    out.push_str(" M");
    let mut seen: Vec<u32> = cpu.ram.touched.clone();
    seen.sort_unstable();
    seen.dedup();
    for a in seen {
        let got = cpu.ram.get16(a);
        if got != baseline_mem(b, a) {
            out.push_str(&format!(" {a}:{got}"));
        }
    }
}

pub fn trace_ea(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        load_baseline(&mut cpu, b);
        let v = make_v(&parse_vopts(line));
        let ea = cpu.g_ea(&v);
        out.push_str(&format!("EA {i} {ea}"));
        append_diffs(&mut out, &cpu, b);
        out.push_str(&format!(" P {} {}\n", cpu.psw.psw1, cpu.psw.psw2));
    }
    out
}

pub fn trace_ea16(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        load_baseline(&mut cpu, b);
        let v = make_v(&parse_vopts(line));
        let ea = cpu.g_ea_16(&v);
        out.push_str(&format!("EA16 {i} {ea}"));
        append_diffs(&mut out, &cpu, b);
        out.push('\n');
    }
    out
}

pub fn trace_expand(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    load_baseline(&mut cpu, b);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let n = nums(line);
        out.push_str(&format!("EXPAND {i} {}\n", cpu.g_expand(n[0] as u32, n[1] as i32)));
    }
    out
}

pub fn trace_expanddse(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    load_baseline(&mut cpu, b);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let n = nums(line);
        out.push_str(&format!(
            "EXPANDDSE {i} {}\n",
            cpu.g_expand_dse(n[0] as u32, n[1] as i32, n[2] as u32)
        ));
    }
    out
}

pub fn trace_shift(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    load_baseline(&mut cpu, b);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let n = nums(line);
        out.push_str(&format!("SHIFT {i} {}\n", cpu.g_shift_cnt(n[0] as u32)));
    }
    out
}

pub fn trace_ccarith(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    load_baseline(&mut cpu, b);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let n = nums(line);
        cpu.compute_cc_arith(n[0] as u32, n[1] as u32);
        out.push_str(&format!("CCARITH {i} {}\n", cpu.psw.cc()));
    }
    out
}

pub fn trace_cclogical(b: &Baseline, lines: &[String]) -> String {
    let mut cpu = Cpu::new();
    load_baseline(&mut cpu, b);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let n = nums(line);
        cpu.compute_cc_logical(n[0] as u32);
        out.push_str(&format!("CCLOGICAL {i} {}\n", cpu.psw.cc()));
    }
    out
}
