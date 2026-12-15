//! Fixture driver + golden comparator. The oracle probe's stdout is the
//! fixture: `E ...` lines are per-step seam payloads (and harvest echoes),
//! `T ...` lines are the stock machine's golden trace. This module replays
//! the same script through the ported `Cpu` and re-emits the `T` lines in
//! the exact probe wire format; `tests/golden_cpucore.rs` byte-compares.

use crate::cpu::{Cpu, StepEffect};
use std::collections::VecDeque;

pub fn read_lines(path: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .lines()
        .map(|s| s.to_string())
        .collect()
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace()
        .find(|t| t.starts_with(&format!("{key}=")))
        .unwrap_or_else(|| panic!("field {key} in: {line}"))
        .split_once('=')
        .unwrap()
        .1
}

/// fixture integer parse (0x-hex or decimal) — exported for tests/tools
pub fn pv(s: &str) -> u32 {
    num(s) as u32
}

fn num(s: &str) -> u64 {
    if let Some(h) = s.strip_prefix("0x") {
        u64::from_str_radix(h, 16).unwrap()
    } else {
        s.parse().unwrap()
    }
}

/// Same bit order as the probe's pend_pack().
pub fn pend_pack(c: &Cpu) -> u32 {
    let p = &c.int_pending;
    let mut m = 0u32;
    if p.power_transient { m |= 1 << 0; }
    if p.system_reset { m |= 1 << 1; }
    if p.ipl { m |= 1 << 2; }
    if p.machine_check { m |= 1 << 3; }
    if p.program_check { m |= 1 << 4; }
    if p.svc { m |= 1 << 5; }
    if p.clk1 { m |= 1 << 6; }
    if p.clk2 { m |= 1 << 7; }
    if p.ext2 { m |= 1 << 8; }
    if p.instr_monitor { m |= 1 << 9; }
    if p.ext3 { m |= 1 << 10; }
    if p.ext4 { m |= 1 << 11; }
    if p.iop_grp1 { m |= 1 << 12; }
    if p.iop_grp2 { m |= 1 << 13; }
    if p.iop_prog { m |= 1 << 14; }
    if p.age { m |= 1 << 15; }
    m
}

fn tline(c: &Cpu, tag: &str) -> String {
    format!(
        "T {tag} psw={:08x},{:08x} pend={} ic={:04x} mc={:04x} e1={:04x} \
         r0={} r1={} r2={} r3={} r4={} r5={} r6={} r7={} r8={} \
         c1={},{},{} c2={},{},{} tb={:x} lpf={:05x} spovr={} did={} pd={} spi={}",
        c.psw.psw1,
        c.psw.psw2,
        pend_pack(c),
        c.int_code,
        c.mc_code,
        c.ext1_code,
        c.reg_files[0].regs[0],
        c.reg_files[0].regs[1],
        c.reg_files[0].regs[2],
        c.reg_files[0].regs[3],
        c.reg_files[0].regs[4],
        c.reg_files[0].regs[5],
        c.reg_files[0].regs[6],
        c.reg_files[0].regs[7],
        c.reg_files[0].regs[8],
        c.counter1,
        c.counter1_enabled as u32,
        c.counter1_deferred as u32,
        c.counter2,
        c.counter2_enabled as u32,
        c.counter2_deferred as u32,
        c.elapsed_time_us.to_bits(),
        c.last_prot_fault_addr,
        c.store_protect_override as u32,
        c.diag_iu_store_detect as u32,
        c.prev_discont as u32,
        c.decode_failed as u32,
    )
}

/// Parse the `R..=/S..=/M..=` delta tail of an E step line (after the
/// fixed fields), in probe emission order.
fn parse_diffs(tail: &str) -> (Vec<(u32, u32, u32)>, Vec<(u32, u32, u32)>, Vec<(u32, u32)>) {
    let (mut regs, mut dses, mut mems) = (vec![], vec![], vec![]);
    for tok in tail.split_whitespace() {
        if let Some(t) = tok.strip_prefix('R') {
            let (bi, v) = t.split_once('=').unwrap();
            let (b, i) = bi.split_once('.').unwrap();
            regs.push((num(b) as u32, num(i) as u32, num(v) as u32));
        } else if let Some(t) = tok.strip_prefix('S') {
            let (bi, v) = t.split_once('=').unwrap();
            let (b, i) = bi.split_once('.').unwrap();
            dses.push((num(b) as u32, num(i) as u32, num(v) as u32));
        } else if let Some(t) = tok.strip_prefix('M') {
            let (a, v) = t.split_once('=').unwrap();
            mems.push((num(a) as u32, num(v) as u32));
        }
    }
    (regs, dses, mems)
}

fn parse_effect(line: &str) -> StepEffect {
    let dfail = field(line, "dfail") == "1";
    let nia_incr = num(field(line, "incr")) as u32;
    let orig_len = num(field(line, "len")) as u32;
    let duration_us = f64::from_bits(u64::from_str_radix(field(line, "dur"), 16).unwrap());
    let nia_post = num(field(line, "nia")) as u32;
    let (psw1, psw2) = field(line, "psw").split_once(',').unwrap();
    let (psw1, psw2) = (num(psw1) as u32, num(psw2) as u32);
    let mut f = field(line, "hw").split(',').map(num);
    let fetch = (f.next().unwrap() as u32, f.next().unwrap() as u32, f.next().unwrap() as u32);
    let (regs, dses, mems) = parse_diffs(line);
    let pend_post = num(field(line, "pend")) as u32;
    let ic = num(field(line, "ic")) as u32;
    let vecs = match line.split_whitespace().find(|x| x.starts_with("vecs=")) {
        Some(t) => {
            let v = t.split_once('=').unwrap().1;
            if v == "-" { vec![] } else { v.split(',').map(|x| num(x) as u32).collect() }
        }
        None => vec![],
    };
    let mut sig = (0u32, 0u32);
    if let Some(tk) = line.split_whitespace().find(|x| x.starts_with("sig=")) {
        let mut it = tk[4..].split('/');
        sig = (u32::from_str_radix(it.next().unwrap(), 16).unwrap(),
               u32::from_str_radix(it.next().unwrap(), 16).unwrap());
    }
    let chk = match line.split_whitespace().find(|x| x.starts_with("chk=")) {
        Some(tk) => {
            let mut it = tk[4..].split(',').map(|x| u32::from_str_radix(x, 16).unwrap());
            (
                it.next().unwrap() != 0,
                it.next().unwrap(),
                it.next().unwrap(),
                it.next().unwrap(),
                it.next().unwrap(),
                it.next().unwrap(),
            )
        }
        None => (false, 0, 0, 0, 0, 0),
    };
    StepEffect {
        decode_failed: dfail,
        nia_incr,
        orig_len,
        duration_us,
        nia_post,
        psw1,
        psw2,
        regs,
        dses,
        mems,
        pend_post,
        ic,
        sig_set: sig.0,
        sig_clr: sig.1,
        chk_hit: chk.0,
        chk_pend: chk.1,
        chk_ic: chk.2,
        chk_mc: chk.3,
        chk_psw1: chk.4,
        chk_psw2: chk.5,
        vecs,
        fetch,
    }
}

/// Replay a probe fixture; returns the emitted golden lines.
pub fn run_fixture(lines: &[String]) -> Vec<String> {
    let mut c = Cpu::new();
    let mut out = Vec::new();
    // Step payloads trail their STEP directive in the transcript (probe
    // echoes the directive first, then runs the step), so replay walks
    // with an index and grabs the following "E step" line when it hits a
    // "#D STEP".
    let mut pending: std::collections::VecDeque<StepEffect> = VecDeque::new();
    // Inside an "E HARVEST" block, the echoed MEM lines ARE the payload:
    // they carry the harvested instruction halfwords into main store.
    let mut in_harvest = false;
    let mut hv_n: u32 = 0;

    let mut idx = 0usize;
    while idx < lines.len() {
        let raw = &lines[idx];
        idx += 1;
        let line = raw.trim_end();
        let line = line.trim_end();
        if line.is_empty() || (line.starts_with('#') && !line.starts_with("#D ")) {
            continue; // scenario comments and the golden transcript
        }
        let is_directive = line.starts_with("#D ");
        let line = line.strip_prefix("#D ").unwrap_or(line);
        let mut it = line.split_whitespace();
        let tag = it.next().unwrap();
        let rest: Vec<&str> = it.collect();
        let arg = |i: usize| -> u64 { num(rest[i]) };
        match tag {
            "E" => {
                // E step lines queue a payload; E HARVEST opens a block of
                // MEM echoes; E/MEM/T transcript lines carry no directive.
                if rest.first() == Some(&"step") {
                    pending.push_back(parse_effect(line));
                } else if rest.first() == Some(&"HARVEST") {
                    in_harvest = true;
                    hv_n = 0;
                }
            }
            "MEM" => {
                if !is_directive && !in_harvest {
                    continue; // bare golden-transcript echo, not a directive
                }
                if in_harvest {
                    out.push(line.to_string()); // replay the harvest echo
                }
                if in_harvest {
                    hv_n += 1; // one fixture entry per MEM line
                }
                let mut i = 0;
                while i + 1 < rest.len() {
                    c.mem.set16(arg(i) as u32, arg(i + 1) as u32, false);
                    i += 2;
                }
            }
            "PROT" => {
                let mut i = 0;
                while i + 1 < rest.len() {
                    c.mem.set_store_protect(arg(i) as u32, arg(i + 1) != 0);
                    i += 2;
                }
            }
            "REG" => {
                let mut i = 0;
                while i + 2 < rest.len() {
                    c.reg_files[arg(i) as usize].regs[arg(i + 1) as usize] = arg(i + 2) as u32;
                    i += 3;
                }
            }
            "DSE" => {
                let mut i = 0;
                while i + 2 < rest.len() {
                    c.reg_files[arg(i) as usize].set_dse(arg(i + 1) as u32, arg(i + 2) as u32);
                    i += 3;
                }
            }
            "CNT" => {
                let (n, en, lo, hi) = (arg(0), arg(1), arg(2) as u32, arg(3) as u32);
                if n == 1 {
                    c.counter1 = lo;
                    c.counter1_enabled = en != 0;
                } else {
                    c.counter2 = lo;
                    c.counter2_enabled = en != 0;
                }
                c.mem.set16(if n == 1 { 0x00b0 } else { 0x00b1 }, hi, false);
            }
            "PSW" | "LOADPSW" => {
                c.load_psw(arg(0) as u32, arg(1) as u32);
                out.push(tline(&c, tag));
            }
            "NIA" => {
                c.psw.set_nia(arg(0) as u32);
                out.push(tline(&c, "NIA"));
            }
            "PSW1F" => {
                let (f, v) = (rest[0].as_bytes()[0], arg(1) as u32);
                match f {
                    b'c' => c.psw.set_cc(v),
                    b'r' => c.psw.set_carry(v),
                    b'v' => c.psw.set_overflow(v),
                    b'f' => c.psw.set_fixed_pt_overflow(v),
                    b'u' => c.psw.set_exponent_underflow(v),
                    b's' => c.psw.set_significance_mask(v),
                    b'b' => c.psw.set_bsr(v),
                    b'd' => c.psw.set_dsr(v),
                    b'e' => c.psw.set_ea_high(v),
                    _ => panic!("bad PSW1F {f}"),
                }
                out.push(tline(&c, "PSW1F"));
            }
            "PSW2F" => {
                let (f, v) = (rest[0].as_bytes()[0], arg(1) as u32);
                match f {
                    b'm' => c.psw.set_int_mask(v),
                    b'w' => c.psw.set_wait_state(v),
                    b'p' => c.psw.set_problem_state(v),
                    b'i' => c.psw.set_int_code(v),
                    b'r' => c.psw.set_reg_set(v),
                    b'c' => c.psw.set_mach_check_mask(v),
                    _ => panic!("bad PSW2F {f}"),
                }
                out.push(tline(&c, "PSW2F"));
            }
            "STEP" => {
                // The payload rides the next lines until the next #D
                // directive; "E step" after "T STEP" is the NEXT step's.
                if pending.is_empty() {
                    let mut j = idx;
                    while j < lines.len() {
                        let l = lines[j].trim_end();
                        if l.starts_with("#D ") {
                            break;
                        }
                        if l.starts_with("E step") {
                            pending.push_back(parse_effect(l));
                            idx = j + 1;
                            break;
                        }
                        j += 1;
                    }
                }
                let eff = pending.pop_front().expect("STEP without E step payload");
                c.exec1(&eff);
                assert_eq!(
                    eff.fetch, c.last_fetch,
                    "IU-shadow fetch mismatch vs oracle harvest"
                );
                out.push(tline(&c, "STEP"));
            }
            "TICK" => {
                c.advance_time_us(parse_us(rest[0]));
                c.check_interrupts();
                out.push(tline(&c, "TICK"));
            }
            "PEND" => {
                // "PEND bits,ic,mc,e1" — same packing as the probe's
                // pend_pack (codes above the 16 latches).
                let f: Vec<u64> = rest[0].split(',').map(num).collect();
                let g = |i: usize| f.get(i).copied().unwrap_or(0);
                let (ic, mc, e1) = (g(1), g(2), g(3));
                let w = f[0] | (ic << 20) | (mc << 36) | (e1 << 52);
                let p = &mut c.int_pending;
                *p = crate::cpu::IntPending::default();
                p.power_transient = (w >> 0) & 1 != 0;
                p.system_reset = (w >> 1) & 1 != 0;
                p.ipl = (w >> 2) & 1 != 0;
                p.machine_check = (w >> 3) & 1 != 0;
                p.program_check = (w >> 4) & 1 != 0;
                p.svc = (w >> 5) & 1 != 0;
                p.clk1 = (w >> 6) & 1 != 0;
                p.clk2 = (w >> 7) & 1 != 0;
                p.ext2 = (w >> 8) & 1 != 0;
                p.instr_monitor = (w >> 9) & 1 != 0;
                p.ext3 = (w >> 10) & 1 != 0;
                p.ext4 = (w >> 11) & 1 != 0;
                p.iop_grp1 = (w >> 12) & 1 != 0;
                p.iop_grp2 = (w >> 13) & 1 != 0;
                p.iop_prog = (w >> 14) & 1 != 0;
                p.age = (w >> 15) & 1 != 0;
                c.int_code = ((w >> 20) & 0xffff) as u32;
                c.mc_code = ((w >> 36) & 0xffff) as u32;
                c.ext1_code = ((w >> 52) & 0xffff) as u32;
                out.push(tline(&c, "PEND"));
            }
            "SIG" => {
                match arg(0) {
                    0 => c.signal_fixed_overflow(),
                    1 => c.signal_exponent_overflow(),
                    2 => c.signal_exponent_underflow(),
                    3 => c.signal_significance(),
                    4 => c.signal_fp_divide(),
                    5 => c.signal_convert_overflow(),
                    6 => c.signal_illegal_op(),
                    7 => c.signal_privileged_op(),
                    8 => c.signal_protection_violation(),
                    9 => c.signal_dma_protect_violation(),
                    10 => c.signal_addressing_exception(),
                    k => panic!("bad SIG {k}"),
                }
                out.push(tline(&c, "SIG"));
            }
            "SWP" => {
                c.swap_psw(arg(0) as u32, arg(1) as u32);
                out.push(tline(&c, "SWP"));
            }
            "STOREHW" => {
                c.store_hw(arg(0) as u32, arg(1) as u32);
                out.push(tline(&c, "STOREHW"));
            }
            "STOREFW" => {
                c.store_fw(arg(0) as u32, arg(1) as u32);
                out.push(tline(&c, "STOREFW"));
            }
            "SHADOW" => {
                c.shadow_iu_store(arg(0) as u32);
                out.push(tline(&c, "SHADOW"));
            }
            "RESET" => {
                c.reset();
                out.push(tline(&c, "RESET"));
            }
            "POWERON" => {
                c.power_on();
                out.push(tline(&c, "POWERON"));
            }
            "SYSRESET" => {
                c.system_reset();
                out.push(tline(&c, "SYSRESET"));
            }
            "WAKE" => out.push(format!("T WAKE r={}", c.can_wake() as u32)),
            "NEXTTIMER" => {
                out.push(format!("T NEXTTIMER nsb={:x}", c.next_timer_ns().to_bits()))
            }
            "HARVEST" => { /* harvest MEM echoes ride the E block */ }
            "T" => {
                // transcript only; "T HARVEST" closes the MEM block (and
                // its n= echo is a golden line: MEM pairs loaded)
                if rest.first() == Some(&"HARVEST") {
                    in_harvest = false;
                    out.push(format!("T HARVEST n={hv_n}"));
                } else if rest.iter().any(|x| x.starts_with("c1=")) {
                    if std::env::var("CC_TRACE").is_ok() {
                        eprintln!("R adopt@{}", c.step);
                    }
                    // Stock-truth sync point: adopt the interval-timer
                    // struct state. exec_ICR writes counter1/enabled
                    // OPAQUELY (struct fields, not regfile/memory), so a
                    // deck's ICR arms/loads counters the port cannot see
                    // mid-step; the inter-step T line carries stock's
                    // exact counter state and re-grounds us.
                    let f = |k: &str| -> Vec<u32> {
                        rest.iter()
                            .find(|x| x.starts_with(&format!("{k}=")))
                            .map(|x| x.split('=').nth(1).unwrap().split(',').map(|v| num(v) as u32).collect())
                            .unwrap_or_default()
                    };
                    let c1 = f("c1");
                    let c2 = f("c2");
                    if c1.len() == 3 {
                        c.counter1 = c1[0];
                        c.counter1_enabled = c1[1] != 0;
                        c.counter1_deferred = c1[2] != 0;
                    }
                    if c2.len() == 3 {
                        c.counter2 = c2[0];
                        c.counter2_enabled = c2[1] != 0;
                        c.counter2_deferred = c2[2] != 0;
                    }
                    // Full stock-truth entry grounding: PSW, pend, codes.
                    // exec bodies poke CPU struct fields (ICR counter
                    // clears clk latches, ISPB latches six externals,
                    // DIAG latches MC) that no reg/MEM/sig channel can
                    // carry; adopting the end-of-step state pins the
                    // ENTRY of the next step to stock. Kill power is
                    // untouched: the port still performs fetch/incr/arm/
                    // tick/check itself and the post-check asserts bind
                    // its end state to the seam.
                    let pf = |k: &str| -> Option<&str> {
                        rest.iter()
                            .find(|x| x.starts_with(&format!("{k}=")))
                            .map(|x| x.split_once('=').unwrap().1)
                    };
                    let hx = |s: &str| u32::from_str_radix(s, 16).unwrap();
                    if let Some(p) = pf("psw") {
                        let (a, b) = p.split_once(',').unwrap();
                        c.psw.load(hx(a), hx(b));
                    }
                    if let Some(p) = pf("pend") {
                        c.int_pending.unpack(num(p) as u32);
                    }
                    if let Some(x) = pf("ic") {
                        c.int_code = hx(x);
                    }
                    if let Some(x) = pf("mc") {
                        c.mc_code = hx(x);
                    }
                    if let Some(x) = pf("e1") {
                        c.ext1_code = hx(x);
                    }
                }
            }
            "SETSPROTOVR" => c.store_protect_override = arg(0) != 0,
            "SETDIUDET" => c.diag_iu_store_detect = arg(0) != 0,
            "SETTIMEP2" => c.timing_pass2 = arg(0) != 0,
            "SETFCOS" => c.fcos_mode = arg(0) != 0,
            _ => panic!("fixture: unknown directive '{tag}'"),
        }
    }
    out
}

/// TICK us arrives as the probe's strtod-parsable token; we wrote
/// scenario files with hex-bit values (0x...{bits}) to stay exact.
fn parse_us(s: &str) -> f64 {
    if let Some(h) = s.strip_prefix("0x") {
        f64::from_bits(u64::from_str_radix(h, 16).unwrap())
    } else {
        s.parse().unwrap()
    }
}
