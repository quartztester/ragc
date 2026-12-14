//! Scenario runner: parses the same `.in` scripts oracle/probe.c eats and
//! produces the identical transcript from the Rust port. tests/
//! golden_ap101.rs diffs this against the probe's committed stock output.

use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::cparse::{dec, hex};
use crate::diag::KNOBS;
use crate::machine::{psw_set_nia, FakeMachine};
use crate::Machine;

pub fn run(in_path: &Path, out: &mut String) {
    // stock caches YAGPC_* on first use per PROCESS; the probe gets a fresh
    // process per scenario, so the harness clears every knob first.
    for k in KNOBS.iter() {
        std::env::remove_var(k);
    }

    let text = fs::read_to_string(in_path).expect("scenario readable");
    let mut m = FakeMachine::new();
    let mut a = crate::Ap101::new();

    for raw0 in text.lines() {
        let raw0 = raw0.split('#').next().unwrap_or("");
        let raw = raw0.trim();
        if raw.is_empty() {
            continue;
        }
        let mut toks = raw.split_whitespace();
        let op = toks.next().unwrap_or("");
        let rest = &raw[raw.find(op).unwrap_or(0) + op.len()..];
        let arg = rest.trim();
        if op == "env" {
            if let Some(eq) = arg.find('=') {
                std::env::set_var(&arg[..eq], arg[eq + 1..].trim());
            } else {
                let _ = writeln!(out, "BAD {}", raw);
            }
        } else if op == "write" {
            let mut it = arg.split_whitespace();
            if let Some(path) = it.next() {
                let bytes: Vec<u8> = it.map(|h| (hex(h).0 & 0xff) as u8).collect();
                if fs::write(path, &bytes).is_err() {
                    let _ = writeln!(out, "BAD write {}", path);
                }
            }
        } else if op == "set_t" {
            m.set_elapsed_us(dec(arg).0);
        } else if op == "setmem" {
            let mut it = arg.split_whitespace();
            let (lo, hi) = (it.next().unwrap_or("0"), it.next().unwrap_or("0"));
            m.set16_noprotect(hex(lo).0 as u32, hex(hi).0 as u32);
        } else if op == "prot" {
            let mut it = arg.split_whitespace();
            let (lo, hi) = (it.next().unwrap_or("0"), it.next().unwrap_or("0"));
            m.set_store_protect(hex(lo).0 as u32, hi != "0");
        } else if op == "setreg" {
            let mut it = arg.split_whitespace();
            let b: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
            let i: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
            m.set_reg(b, i, hex(it.next().unwrap_or("0")).0 as u32);
        } else if op == "setdse" {
            let mut it = arg.split_whitespace();
            let b: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
            let i: usize = it.next().unwrap_or("0").parse().unwrap_or(0);
            m.set_dse(b, i, hex(it.next().unwrap_or("0")).0 as u32);
        } else if op == "setnia" {
            psw_set_nia(&mut m, hex(arg).0 as u32);
        } else if op == "setbsr" {
            m.set_bsr(hex(arg).0 as u32);
        } else if op == "setdsr" {
            m.set_dsr(hex(arg).0 as u32);
        } else if op == "exec1" {
            m.step = dec(arg).0;
            a.exec1(&mut m, out);
            state(&m, &a, raw, out);
        } else if op == "tick" {
            m.step = dec(arg).0;
            a.tick(&mut m, out);
            state(&m, &a, raw, out);
        } else if op == "resync" {
            a.iop_resync(&mut m);
            state(&m, &a, raw, out);
        } else if op == "reset" {
            a.reset(&mut m);
            state(&m, &a, raw, out);
        } else if op == "sysreset" {
            a.system_reset(&mut m);
            state(&m, &a, raw, out);
        } else if op == "dump" {
            let mut it = arg.split_whitespace();
            let lo = hex(it.next().unwrap_or("0")).0;
            let hi = hex(it.next().unwrap_or("0")).0;
            if lo <= hi {
                for k in lo..=hi {
                    let _ = writeln!(
                        out,
                        "hw {:05x} {:04x} {}",
                        k,
                        m.get16(k as u32),
                        if m.store_protect(k as u32) { 1 } else { 0 }
                    );
                }
            }
        } else if op == "dumpregs" {
            for b in 0..3 {
                for i in 0..8 {
                    let _ = writeln!(out, "r{}_{} {:08x}", b, i, m.regs[b][i]);
                }
            }
            for b in 0..2 {
                for i in 0..8 {
                    let _ = writeln!(out, "dse{}_{} {:x}", b, i, m.dse[b][i]);
                }
            }
            let _ = writeln!(
                out,
                "psw1 {:08x} psw2 {:08x} nia {:05x} bsr {:x} dsr {:x}",
                m.psw_raw(1),
                m.psw_raw(2),
                m.nia(),
                m.bsr(),
                m.dsr()
            );
        } else if op == "file" {
            match fs::read(arg.split_whitespace().next().unwrap_or("")) {
                Err(_) => {
                    let _ = writeln!(out, "file {} MISSING", arg);
                }
                Ok(b) => {
                    let mut sum: u32 = 0;
                    let mut head = String::new();
                    for (i, &byte) in b.iter().enumerate() {
                        sum = sum.wrapping_add(byte as u32);
                        if i < 16 {
                            head.push_str(&format!("{:02x}", byte));
                        }
                    }
                    let _ = writeln!(
                        out,
                        "file {} len={} sum={} head={}",
                        arg,
                        b.len(),
                        sum,
                        head
                    );
                }
            }
        } else {
            let _ = writeln!(out, "BAD {}", raw);
        }
    }
    let _ = writeln!(out, "=== end");
    // stock fires ap101_pccount_report via atexit — after main, i.e. here.
    a.pccount_report(out);
}

fn state(m: &FakeMachine, a: &crate::Ap101, raw: &str, out: &mut String) {
    let _ = writeln!(out, "# {}", raw);
    let _ = writeln!(
        out,
        "state t={:.6} next={:.6} ce={} ie={} ct={} src={} sri={} dp={}",
        m.elapsed_us(),
        a.iop_next_pass_us,
        m.ce,
        m.ie,
        m.ct,
        m.src,
        m.sri,
        m.dp
    );
}
