//! Command-stream replay: the exact counterpart of oracle/probe.c.
//! Same script syntax, same tagged stdout lines, so a golden generated
//! by the stock C probe diffs byte-for-byte against `run_stream` output
//! from this crate.

use crate::gpcops;
use crate::halucp::{HalEvent, HalUcp};

/// Run one probe script against a fresh HalUcp (same setup as the C
/// probe: fresh init + active=true + callbacks wired).
pub fn run_script(script: &str) -> Vec<u8> {
    let mut h = HalUcp::new(4096);
    h.active = true;
    let mut out: Vec<u8> = Vec::new();
    for raw in script.lines() {
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        run_command(&mut h, &mut out, line);
        drain_events(&mut h, &mut out);
    }
    out
}

fn drain_events(h: &mut HalUcp, out: &mut Vec<u8>) {
    for ev in h.events.drain(..) {
        match ev {
            HalEvent::Out { ch, text } => {
                if text == b"\n" {
                    out.extend_from_slice(format!("EOL {}\n", ch).as_bytes());
                } else if text == b"\x0c" {
                    out.extend_from_slice(format!("PG {}\n", ch).as_bytes());
                } else {
                    out.extend_from_slice(format!("OUT {} ", ch).as_bytes());
                    out.extend_from_slice(&text);
                    out.push(b'\n');
                }
            }
            HalEvent::InReq { ch, iocode } => {
                out.extend_from_slice(format!("INREQ {} {}\n", ch, iocode).as_bytes());
            }
            HalEvent::Err { msg } => {
                out.extend_from_slice(b"ERR ");
                out.extend_from_slice(&msg);
                out.push(b'\n');
            }
        }
    }
}

fn toks(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

fn hx(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap_or(0)
}

fn run_command(h: &mut HalUcp, out: &mut Vec<u8>, line: &str) {
    let t = toks(line);
    let rest_verbatim = |pre: usize| -> Vec<u8> {
        let r = &line.as_bytes()[pre.min(line.len())..];
        match r.iter().position(|&c| c != b' ') {
            Some(p) => r[p..].to_vec(),
            None => Vec::new(),
        }
    };
    match t[0] {
        "SET" if t.len() >= 3 => match t[1] {
            "lw" => h.line_width = t[2].parse().unwrap_or(0),
            "lpp" => h.lines_per_page = t[2].parse().unwrap_or(0),
            "fmtblanks" => h.format_num_blanks = t[2].parse().unwrap_or(0),
            "chan" => h.channel = t[2].parse().unwrap_or(0),
            "ascii" => h.iobuf_ascii = t[2] != "0",
            "verbose" => h.verbose = t[2] != "0",
            "svc_enabled" => h.svc_enabled = t[2] != "0",
            "trap_svc_error" => h.trap_svc_error = t[2] != "0",
            "elapsed" => h.cpu.elapsed_time_us = t[2].parse().unwrap_or(0.0),
            "anchor" => {} // date/time SVCs are excluded from this tier
            "trap_outrap" => {
                h.outrap = hx(t[2]);
                h.has_trap_addrs = true;
            }
            "trap_intrap" => {
                h.intrap = hx(t[2]);
                h.has_trap_addrs = true;
            }
            "trap_cntrap" => {
                h.cntrap = hx(t[2]);
                h.has_trap_addrs = true;
            }
            "iocode_addr" => h.iocode_addr = hx(t[2]),
            "iobuf_addr" => h.iobuf_addr = hx(t[2]),
            _ => out.extend_from_slice(format!("UNKNOWN CMD: {}\n", line).as_bytes()),
        },
        "MODE" if t.len() >= 3 => h.set_channel_mode(t[1].parse().unwrap_or(0), t[2]),
        "MEM" if t.len() >= 3 => {
            let addr = hx(t[1]);
            let val = hx(t[2]);
            h.cpu.mem.set16(addr, val);
        }
        "OUT" => {
            let used = h.is_trap_addr(h.outrap) && h.check_trap(h.outrap);
            drain_events(h, out); // stock callbacks printf DURING the hal call
            out.extend_from_slice(format!("TRAP OUT used={}\n", used as u8).as_bytes());
        }
        "CTRL" => {
            let used = h.is_trap_addr(h.cntrap) && h.check_trap(h.cntrap);
            drain_events(h, out);
            out.extend_from_slice(format!("TRAP CTRL used={}\n", used as u8).as_bytes());
        }
        "INPUT_EOF" => h.provide_eof(),
        "INPUT" => {
            let text = rest_verbatim("INPUT".len());
            h.provide_input(&text);
        }
        "IN" => {
            if h.is_trap_addr(h.intrap) {
                let cont = h.check_trap(h.intrap);
                drain_events(h, out);
                out.extend_from_slice(
                    format!(
                        "TRAP IN used=1 check={}\n",
                        if cont { "continue" } else { "block" }
                    )
                    .as_bytes(),
                );
            } else {
                out.extend_from_slice(b"TRAP IN used=0\n");
            }
        }
        "SVC" if t.len() >= 2 => {
            let ea = hx(t[1]);
            let handled = h.handle_svc(ea, 0);
            drain_events(h, out);
            out.extend_from_slice(
                format!(
                    "SVC {:x}={}\n",
                    ea,
                    if handled { "handled" } else { "passed" }
                )
                .as_bytes(),
            );
        }
        "FLUSH" if t.len() >= 2 => h.flush_channel(t[1].parse().unwrap_or(0)),
        "FLUSHALL" => h.flush_all_pending(),
        "NOTIFY" if t.len() >= 2 => h.notify_interactive_input(t[1].parse().unwrap_or(0)),
        "IOTYPE" if t.len() >= 2 => {
            let code: i32 = t[1].parse().unwrap_or(0);
            out.extend_from_slice(
                format!("IOTYPE {} {}\n", code, HalUcp::iocode_type_name(code)).as_bytes(),
            );
        }
        "VALIDATE" if t.len() >= 2 => {
            let code: i32 = t[1].parse().unwrap_or(0);
            // C: strchr(line+9, ' '); r = sp+1 verbatim (may keep a space)
            let after = &line["VALIDATE ".len()..];
            let text = match after.find(' ') {
                Some(p) => after[p + 1..].as_bytes().to_vec(),
                None => Vec::new(),
            };
            let bad = HalUcp::validate_input(&text, code);
            out.extend_from_slice(format!("VALIDATE {} ", code).as_bytes());
            out.extend_from_slice(&text);
            out.extend_from_slice(match bad {
                Some(m) => format!(" -> {}\n", m).into_bytes(),
                None => b" -> OK\n".to_vec(),
            }.as_slice());
        }
        "SETREG" if t.len() >= 3 => {
            let n: usize = t[1].parse().unwrap_or(0);
            if n < 8 {
                h.cpu.r[n] = hx(t[2]);
            }
        }
        "SETFREG" if t.len() >= 4 => {
            let n: usize = t[1].parse().unwrap_or(0);
            h.cpu.f[n * 2] = hx(t[2]);
            h.cpu.f[n * 2 + 1] = hx(t[3]);
        }
        "REG" if t.len() >= 2 => {
            let n: usize = t[1].parse().unwrap_or(0);
            out.extend_from_slice(format!("R{}={:08x}\n", n, h.cpu.r[n]).as_bytes());
        }
        "FREG" if t.len() >= 2 => {
            let n: usize = t[1].parse().unwrap_or(0);
            out.extend_from_slice(
                format!("F{}={:08x},{:08x}\n", n, h.cpu.f[n * 2], h.cpu.f[n * 2 + 1]).as_bytes(),
            );
        }
        "PSW" => out.extend_from_slice(
            format!(
                "PSW1={:08x} PSW2={:08x} NIA={:x} WAIT={}\n",
                h.cpu.psw.psw1,
                h.cpu.psw.psw2,
                h.cpu.psw.get_nia(),
                h.cpu.psw.wait_state() as u8
            )
            .as_bytes(),
        ),
        "CHMODE" if t.len() >= 2 => {
            let ch: i32 = t[1].parse().unwrap_or(0);
            out.extend_from_slice(
                format!("CHMODE {} {}\n", ch, h.get_channel_mode(ch)).as_bytes(),
            );
        }
        "CHSTAT" if t.len() >= 2 => {
            let ch: usize = t[1].parse().unwrap_or(0);
            out.extend_from_slice(
                format!(
                    "CHSTAT {} line={} col={}\n",
                    ch,
                    h.line_number[ch],
                    h.column[ch]
                )
                .as_bytes(),
            );
        }
        "DUMP" if t.len() >= 3 => {
            let addr = hx(t[1]);
            let n: usize = t[2].parse().unwrap_or(0);
            out.extend_from_slice(format!("MEM {:x}", addr).as_bytes());
            for i in 0..n {
                out.extend_from_slice(format!(" {:04x}", h.cpu.mem.get16(addr + i as u32)).as_bytes());
            }
            out.push(b'\n');
        }
        "STATE" => out.extend_from_slice(
            format!(
                "STATE active={} waiting={} svcTrapped={} haltedEof={} err={}:{} sendErrPend={} pendingIO={} readTerm={}\n",
                h.active as u8,
                h.waiting_for_input as u8,
                h.svc_trapped as u8,
                h.halted_on_unhandled_eof as u8,
                h.last_err_group,
                h.last_err_num,
                h.send_error_pending as u8,
                h.pending_iocode,
                h.read_terminated as u8,
            )
            .as_bytes(),
        ),
        "STATUS" => {
            let st = gpcops::engine_status(h);
            drain_events(h, out);
            out.extend_from_slice(format!("STATUS {}\n", st.code()).as_bytes());
        }
        _ => out.extend_from_slice(format!("UNKNOWN CMD: {}\n", line).as_bytes()),
    }
}
