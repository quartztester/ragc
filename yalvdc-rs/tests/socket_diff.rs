//! Differential: Rust `virtualwire` co-sim codec vs the stock-linking
//! oracle `oracle/socket_probe.c` (stock virtualWire.c verbatim,
//! recv/send/accept shimmed to in-memory queues).  Same script
//! (`fixtures/sock/script.txt`) -> byte-identical stream.
//!
//! The state here mirrors the PROBE's state, not the engine probe's:
//! a BSS-zeroed `state_t` (core cells 0, not the EMPTY sentinel; change
//! flags 0, not -1) with prsParityDelayCount=100 — exactly the C
//! probe's globals.

use std::collections::VecDeque;
use std::io::Write;
use yalvdc_rs::virtualwire::{self, CoSim, Panel, MAX_LISTENERS as MAXL};
use yalvdc_rs::{fold_core, Lvdc, State};

fn probe_state() -> State {
    let mut st = State::new();
    st.core = Box::new([[[[0i32; 256]; 3]; 16]; 8]); // C BSS zeros
    st.pio_change = 0;
    st.cio_change = 0;
    st.prs_change = 0;
    st.last_hop = 0;
    st.prs_parity_delay_count = 100; // stock main() pre-load value
    st
}

fn sscanfo(s: &str) -> Option<i32> {
    // C sscanf("%o"): consume leading octal digits (0o prefix tolerated
    // for harness legibility); a token whose FIRST char isn't an octal
    // digit makes sscanf return 0 and the destination keeps its value.
    let s = s.trim().trim_start_matches("0o");
    let taken: String = s.chars().take_while(|c| ('0'..='7').contains(c)).collect();
    if taken.is_empty() {
        None
    } else {
        Some(i64::from_str_radix(&taken, 8).unwrap() as i32)
    }
}

fn oct(s: &str) -> i32 {
    i64::from_str_radix(s.trim_start_matches("0o"), 8).unwrap() as i32
}

fn run_script(script: &str) -> String {
    let _dbg = std::env::var("SOCK_DBG").is_ok();
    let st = probe_state();
    let mut lv = Lvdc::boot(st, false);
    let mut cs = CoSim::default();
    let mut pn = Panel::default();
    let mut out = Vec::new();
    // stock static outPacket[] persists across probe commands: the 'A'
    // command's connectCheck formats into it and the NEXT 'S' sends it.
    let mut op = virtualwire::OutPacket::default();
    let mut pass = 0usize;

    for line in script.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.is_empty() || t[0].starts_with('#') {
            continue;
        }
        if _dbg { eprintln!("CMD {line:?}"); }
        match t[0] {
            "O" => lv.st.pio[oct(t[1]) as usize & 0o777] = oct(t[2]),
            "Q" => lv.st.cio[oct(t[1]) as usize & 0o777] = oct(t[2]),
            "X" => {
                let c = oct(t[1]);
                lv.st.pio_change = c;
                lv.st.pio_change_full = c;
                lv.st.pio[c as usize & 0o777] = oct(t[2]);
            }
            "Y" => {
                lv.st.pio_change = oct(t[2]);
                lv.st.pio_change_full = oct(t[1]);
                lv.st.pio[oct(t[2]) as usize & 0o777] = oct(t[3]);
            }
            "I" => {
                let c = oct(t[1]);
                lv.st.cio_change = c;
                lv.st.cio[c as usize & 0o777] = oct(t[2]);
            }
            "R" => {
                let c = oct(t[1]);
                lv.st.prs_change = c;
                lv.st.prs[c as usize & 0o777] = oct(t[2]);
            }
            "W" => {
                let h: i32 = t[1].parse().unwrap();
                let q = cs.queues.entry(h).or_insert_with(VecDeque::new);
                for b in &t[2..] {
                    q.push_back(u8::from_str_radix(b, 16).unwrap());
                }
            }
            "C" => {
                // drop queued wire bytes + stale parse buffer
                let h: i32 = t[1].parse().unwrap();
                cs.queues.insert(h, VecDeque::new());
                for l in 0..MAXL {
                    if cs.listeners[l].0 == h {
                        cs.buffers[l].clear();
                    }
                }
            }
            "E" => {
                let l: usize = t[1].parse().unwrap();
                let h: i32 = t[2].parse().unwrap();
                cs.listeners[l] = (h, false);
                cs.buffers[l].clear();
                if l >= cs.num_listeners {
                    cs.num_listeners = l + 1;
                }
            }
            "A" => {
                // stock probe 'A': ServerBaseSocket = 0; connectCheck();
                virtualwire::connect_check(&mut cs, &mut lv.st, &mut out, &mut op);
            }
            "N" => cs.accept_value = t[1].parse().unwrap(),
            "Z" => {
                let h: i32 = t[1].parse().unwrap();
                let m: i32 = t[2].parse().unwrap();
                if m == 1 {
                    cs.fail_recv.insert(h, true);
                }
                if m == 2 {
                    cs.fail_send.insert(h, true);
                }
            }
            "V" => match t[1] {
                "ptc" => {
                    if let Some(v) = sscanfo(t[2]) {
                        lv.ptc = v != 0;
                    }
                }
                "panelPause" => {
                    if let Some(v) = sscanfo(t[2]) {
                        cs.panel_pause = v;
                        lv.panel_pause = v;
                    }
                }
                "hop" => {
                    if let Some(v) = sscanfo(t[2]) {
                        lv.st.hop = v;
                    }
                }
                "acc" => {
                    if let Some(v) = sscanfo(t[2]) {
                        lv.st.acc = v as u32;
                    }
                }
                "inhibit250" => {
                    if let Some(v) = sscanfo(t[2]) {
                        lv.st.inhibit250 = v;
                    }
                }
                "ppda" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.pattern_data_address = v;
                    }
                }
                "ppia" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.pattern_instruction_address = v;
                    }
                }
                "pdmp" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.display_mode_plus = v;
                    }
                }
                "pmc" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.mode_control = v;
                    }
                }
                "tcl" => {
                    if let Some(v) = sscanfo(t[2]) {
                        lv.typewriter_chars_in_line = v;
                    }
                }
                "tm" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.typewriter_margin = v;
                    }
                }
                "tt" => {
                    if let Some(v) = sscanfo(t[2]) {
                        pn.typewriter_tab_stop = v;
                    }
                }
                other => panic!("BADV {other}"),
            },
            "M" => {
                let (m, sec, syl, loc, v) =
                    (oct(t[1]), oct(t[2]), oct(t[3]), oct(t[4]), oct(t[5]));
                lv.st.core[m as usize][sec as usize][syl as usize][loc as usize] = v;
            }
            "S" => {
                lv.pending_virtual_wire_activity(&mut cs, &mut pn, &mut out, &mut op);
                writeln!(
                    out,
                    "PASS {pass}: ptc={} pp={} hop={:09o} acc={:09o} ch={}/{}/{} full={} \
                     oct={} mctl={} acomp={} dsel={} dmp={:09o} pda={:09o} pia={:09o} \
                     pdm={} pds={:02o} pdloc={:03o} pdv={:09o} tm={} tt={} tcl={} \
                     bb={}{}{} bcp={} bcr={} bcw={} lwp={} c264={:09o} \
                     dp={:09o} {:09o} {:09o} pdc={} i250={} \
                     pio={:09o} {:09o} {:09o} {:09o} cio={:09o} {:09o} {:09o} {:09o} CK={:09o}",
                    lv.ptc as i32,
                    cs.panel_pause,
                    lv.st.hop as u32,
                    lv.st.acc,
                    lv.st.pio_change,
                    lv.st.cio_change,
                    lv.st.prs_change,
                    lv.st.pio_change_full,
                    lv.printer_octal_mode,
                    pn.mode_control,
                    pn.address_compare,
                    pn.display_select,
                    pn.display_mode_plus as u32,
                    pn.pattern_data_address as u32,
                    pn.pattern_instruction_address as u32,
                    pn.pattern_dm,
                    pn.pattern_ds,
                    pn.pattern_dloc,
                    pn.pattern_data_value as u32,
                    pn.typewriter_margin,
                    pn.typewriter_tab_stop,
                    lv.typewriter_chars_in_line,
                    lv.st.bb_plotter,
                    lv.st.bb_printer,
                    lv.st.bb_typewriter,
                    lv.st.busy_count_plotter,
                    lv.st.busy_count_printer,
                    lv.st.busy_count_typewriter,
                    lv.st.last_was_printer,
                    lv.st.cio264_buffer as u32,
                    lv.st.prs_delayed_parity[1] as u32,
                    lv.st.prs_delayed_parity[2] as u32,
                    lv.st.prs_delayed_parity[3] as u32,
                    lv.st.prs_parity_delay_count,
                    lv.st.inhibit250,
                    lv.st.pio[0o43] as u32,
                    lv.st.pio[0o57] as u32,
                    lv.st.pio[0o137] as u32,
                    lv.st.pio[0o6] as u32,
                    lv.st.cio[0o154] as u32,
                    lv.st.cio[0o264] as u32,
                    lv.st.cio[0o214] as u32,
                    lv.st.cio[0o220] as u32,
                    fold_core(&lv.st),
                )
                .ok();
                pass += 1;
            }
            _ => {}
        }
    }
    writeln!(out, "DONE passes={pass} nl={}", cs.num_listeners).ok();
    String::from_utf8(out).unwrap()
}

#[test]
fn virtualwire_cosim_session_0_diff_vs_stock() {
    let script = include_str!("../fixtures/sock/script.txt");
    let got = run_script(script);
    if let Ok(p) = std::env::var("SOCK_GOT") {
        std::fs::write(p, &got).unwrap();
    }
    let want = include_str!("golden/sock/session_stock.txt");
    if got != want {
        let g: Vec<&str> = got.lines().collect();
        let w: Vec<&str> = want.lines().collect();
        let mut shown = 0;
        for i in 0..g.len().max(w.len()) {
            let a = g.get(i).copied().unwrap_or("<eof>");
            let b = w.get(i).copied().unwrap_or("<eof>");
            if a != b {
                eprintln!("diff line {}:\n rust: {a:?}\nstock: {b:?}", i + 1);
                shown += 1;
                if shown >= 12 {
                    break;
                }
            }
        }
        panic!(
            "session diff: rust {} lines vs stock {} lines",
            g.len(),
            w.len()
        );
    }
}
