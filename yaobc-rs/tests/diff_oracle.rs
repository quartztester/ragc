//! sw-145 (batch 118) differential tests: replay the committed
//! stock-oracle goldens (yaobc-rs/tests/fixtures/*.out, produced by
//! oracle/obc_probe.c + oracle/panel_probe.cpp against the pinned
//! VERBATIM VirtualAGC sources) through the pure-Rust ports and assert
//! byte-identical stdout.
//!
//! The harness re-implements the PROBE (not the stock main/thread loop):
//! probe transcripts are cited in obc.rs / panel.rs / oracle comments.
//! Stock binaries are NOT needed here — CI runs this offline.

use std::fs;
use std::path::{Path, PathBuf};


use yaobc_rs::obc::{self, Obc, ProDirection, Watchmode};
use yaobc_rs::panel::FIELD_NAMES;
use yaobc_rs::panel::Panel;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn oct(s: &str) -> u64 {
    u64::from_str_radix(s.trim_start_matches('0'), 8).unwrap_or(0)
}

fn dec(s: &str) -> u64 {
    // sscanf %lu: leading decimal run; fixtures always supply one.
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

// =====================================================================
// OBC harness (mirrors oracle/obc_probe.c main-loop dispatch)
// =====================================================================

struct ObcHarness {
    o: Obc,
    out: String,
}

impl ObcHarness {
    fn new() -> Self {
        let mut o = Obc::new();
        // Stock Binary is BSS-zero (the probe never runs stock main(),
        // which would ReadBinaryFile/ILLEGAL-fill).
        for m in o.binary.iter_mut() {
            for p in m.iter_mut() {
                for s in p.iter_mut() {
                    for w in s.iter_mut() {
                        *w = 0;
                    }
                }
            }
        }
        o.event_order = 0;
        ObcHarness { o, out: String::new() }
    }

    fn flush_log(&mut self) {
        for e in self.o.log.drain(..) {
            if e.ends_with('\n') {
                self.out.push_str(&e);
            } else {
                self.out.push_str(&e);
                self.out.push('\n');
            }
        }
    }

    fn dump_state(&mut self) {
        let o = &self.o;
        let mut flags = 0u32;
        if o.emulator_breakpoint {
            flags |= 1;
        }
        if o.emulator_watchpoint {
            flags |= 2;
        }
        if o.emulator_end_of_sector {
            flags |= 4;
        }
        if o.emulator_pause {
            flags |= 8;
        }
        if o.emulator_timeout {
            flags |= 16;
        }
        if o.emulator_unimplemented_yx {
            flags |= 32;
        }
        self.out.push_str(&format!(
            "CYC {} ADR={} HWM={:01} ACC={:09o} PQ={:09o} TMR={:01} FLG={:03o}\n",
            o.total_cycles,
            obc::print_address(&o.hop),
            o.hop.half_word_mode,
            o.accumulator & obc::BITS26 as u32,
            o.pq_register & obc::BITS26 as u32,
            (o.pq_register >> 28) & 7,
            flags
        ));
    }

    // transcribed probe_inbound (obc_probe.c): same storage/order as
    // Obc::handle_inbound; drop-lines land in o.log before the rc line.
    fn inbound(&mut self, data: &str) {
        let rc = self.o.handle_inbound(data);
        self.flush_log();
        self.out.push_str(&format!("IN rc={}\n", rc as i32));
    }

    fn run(&mut self, script: &str, tmp: &Path) {
        for line in script.lines() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let cmd = match toks.first() {
                Some(c) => *c,
                None => continue,
            };
            let arg = toks.get(1).copied().unwrap_or("");
            let g = |i: usize| oct(toks.get(i).copied().unwrap_or("0"));
            match cmd {
                "METHOD" => {
                    self.o.io_driver = if arg == "sock" {
                        obc::IoDriver::Sock
                    } else {
                        obc::IoDriver::Mem
                    };
                    self.out.push_str(&format!("METHOD {}\n", arg));
                }
                "RUN" => self.o.run = dec(arg) as i32,
                "VERB" => self.o.verbosity = dec(arg) as i32,
                "HOPRAW" => self.o.hop = obc::build_address_from_obc_hop_register(g(1) as u32),
                "SETHOP" if toks.len() >= 6 => {
                    self.o.hop.module = g(1) as i32;
                    self.o.hop.page = g(2) as i32;
                    self.o.hop.syllable = g(3) as i32;
                    self.o.hop.word = g(4) as i32;
                    self.o.hop.half_word_mode = g(5) as i32;
                }
                "ACC" => self.o.accumulator = g(1) as u32,
                "PQ" => self.o.pq_register = g(1) as u32,
                "W" if toks.len() >= 6 => {
                    self.o.binary[g(1) as usize][g(2) as usize][g(3) as usize][g(4) as usize] =
                        g(5) as u16;
                }
                "CATSP" if toks.len() >= 4 => {
                    self.o.pro[g(1) as usize].direction = match g(2) {
                        0 => ProDirection::Illegal,
                        1 => ProDirection::Tbd,
                        2 => ProDirection::Output,
                        3 => ProDirection::Input,
                        4 => ProDirection::TrsPulses,
                        _ => ProDirection::ReentAtm,
                    };
                    self.o.pro[g(1) as usize].peripheral = g(3) as i32;
                }
                "CATSC" if toks.len() >= 3 => {
                    self.o.cld[g(1) as usize].peripheral = g(2) as i32;
                }
                "PV" if toks.len() >= 3 => {
                    self.o.pro[g(1) as usize].value = (g(2) & 0xffff_ffff) as u32 as i32
                }
                "PV" => {}
                "CV" if toks.len() >= 3 => {
                    self.o.cld[g(1) as usize].value = (g(2) & 0xffff_ffff) as u32 as i32
                }
                "CV" => {}
                "WATCH" => {
                    self.o.watchmode = match arg {
                        "any" => Watchmode::Any,
                        "write" => Watchmode::Write,
                        _ => Watchmode::Change,
                    }
                }
                "IN" => {
                    if let Some(pos) = line.find(' ') {
                        self.inbound(&line[pos + 1..]);
                    }
                }
                "DRAIN" => {
                    self.o.drain_events();
                    self.out
                        .push_str(&format!("DRAIN n={}\n", self.o.events.len()));
                }
                "DUMPQ" => {
                    for e in &self.o.events {
                        self.out.push_str(&format!(
                            "Q t={} yx={:o} d={} c={} o={}\n",
                            e.kind, e.yx, e.data, e.count, e.order
                        ));
                    }
                }
                "GETP" => self.out.push_str(&format!(
                    "GETP {:o}={:09o}\n",
                    g(1),
                    (self.o.pro[g(1) as usize].value as u32) & obc::BITS26 as u32
                )),
                "GETC" => self.out.push_str(&format!(
                    "GETC {:o}={}\n",
                    g(1),
                    (self.o.cld[g(1) as usize].value != 0) as i32
                )),
                "STEP" => {
                    for _ in 0..dec(arg) as u64 {
                        self.o.run_one_machine_cycle();
                        self.flush_log();
                        self.dump_state();
                    }
                }
                "CYC" => self.dump_state(),
                "MEM" if toks.len() >= 5 => {
                    let (m, p, s, w) = (g(1) as usize, g(2) as usize, g(3) as usize, g(4) as usize);
                    self.out.push_str(&format!(
                        "MEM {:o}-{:o}-{:o}-{:o}={:05o}\n",
                        m, p, s, w,
                        self.o.binary[m][p][s][w] & 0o177777u16
                    ));
                }
                "DUMPCPT" => self.out.push_str(&format!(
                    "CPT spd={:.6} cpt={:.6}\n",
                    self.o.speedup, self.o.cycles_per_tick
                )),
                "SAVE" => {
                    self.out.push_str(&format!(
                        "Writing snapshot file \"{}\" ...\n",
                        arg
                    ));
                    self.out.push_str("Finished writing snapshot file.\n");
                    fs::write(tmp.join(arg), self.o.write_binary_file()).unwrap();
                    self.out.push_str("SAVE rc=0\n");
                }
                "LOAD" => {
                    self.out
                        .push_str(&format!("Reading binary file \"{}\" ...\n", arg));
                    match fs::read(tmp.join(arg)) {
                        Ok(bytes) => {
                            let ok = self.o.read_binary_file(&bytes);
                            self.out.push_str("Finished reading binary file.\n");
                            self.out.push_str(&format!(
                                "Program entry point: {}\n",
                                obc::print_address(&self.o.hop)
                            ));
                            self.out.push_str(&format!("LOAD rc={}\n", ok as i32));
                        }
                        Err(_) => {
                            self.out.push_str(&format!(
                                "Selected binary file \"{}\" not found.\n",
                                arg
                            ));
                            self.out.push_str("LOAD rc=1\n");
                        }
                    }
                }
                "SAVEIO" => {
                    fs::write(tmp.join(arg), self.o.write_io_file()).unwrap();
                    self.out.push_str("SAVEIO rc=0\n");
                }
                "READIO" => {
                    let rc = match fs::read(tmp.join(arg)) {
                        Ok(b) => self.o.read_io_file(&b),
                        Err(_) => 1,
                    };
                    self.out.push_str(&format!("READIO rc={}\n", rc));
                }
                "IOFLAGS" => {
                    self.out
                        .push_str(&format!("IOFLAGS ignore_bp={}\n", self.o.ignore_breakpoint as i32));
                }
                _ => {
                    self.out.push_str(&format!("PROBE-UNKNOWN {}\n", cmd));
                    break;
                }
            }
        }
    }
}



// =====================================================================
// Panel harness (mirrors oracle/panel_probe.cpp main-loop dispatch)
// =====================================================================

fn obc_field_name(i: usize) -> &'static str {
    FIELD_NAMES.get(i).copied().unwrap_or("?")
}

struct PanelHarness {
    p: Panel,
    out: String,
    dc_w: i32,
    dc_h: i32,
    link_pending: bool,
    ticks_since_link: u32,
    link_up: bool,
    first_tick_done: bool,
    /// Sends queued by the panel; they become visible at the server
    /// only after the NEXT client enet_host_service (TimerEvent/tick).
    wire: Vec<String>,
    inflight: Vec<String>,
}

impl PanelHarness {
    fn new() -> Self {
        PanelHarness {
            p: Panel::new(),
            out: String::new(),
            dc_w: 1,
            dc_h: 1,
            link_pending: false,
            ticks_since_link: 0,
            link_up: false,
            first_tick_done: false,
            wire: Vec::new(),
            inflight: Vec::new(),
        }
    }

    fn wire_or_fail(&mut self, s: String) {
        // stock SendPacket (yaPanel.cpp:642-652): the peer-NULL check
        // happens at SEND time and hits stderr immediately.
        if self.link_up {
            self.wire.push(s.to_string());
        } else {
            self.p
                .vlog
                .push(format!("Sending packet \"{}\" failed.", s));
        }
    }

    /// Client enet_host_service: everything queued earlier is now on
    /// the wire.
    fn client_service(&mut self) {
        self.inflight.append(&mut self.wire);
    }

    // Server-side drain: print packets that made it onto the wire.
    fn drain(&mut self) {
        for s in self.inflight.drain(..) {
            self.out.push_str(&format!("OUT {}\n", s));
        }
    }

    fn tick(&mut self) {
        if !self.first_tick_done {
            self.first_tick_done = true;
            // Stock first TimerEvent repaint: render(wxPaintDC size).
            self.p.render_resize(self.dc_w, self.dc_h);
        }
        if self.link_pending {
            self.ticks_since_link += 1;
            if self.ticks_since_link == 2 {
                self.out.push_str("LINKED\n");
                self.link_up = true;
                self.link_pending = false;
            }
        }
        // TimerEvent == a client service + packet processing + drain.
        self.client_service();
        self.drain();
    }

    fn run(&mut self, script: &str, coords: &str) {
        for line in script.lines() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            let cmd = match toks.first() {
                Some(c) => *c,
                None => continue,
            };
            match cmd {
                "INIT" => {
                    self.p.verbosity = 1; // probe passes --verbose
                    self.p.vlog.push("Starting up enet client.".to_string());
                    self.p.parse_coordinates(coords);
                    self.out.push_str("INIT ok=1\n");
                    self.out.push_str("SERVER ok\n");
                }
                "DC" if toks.len() >= 3 => {
                    self.dc_w = toks[1].parse().unwrap_or(1);
                    self.dc_h = toks[2].parse().unwrap_or(1);
                }
                "MARK" => {
                    if let Some(pos) = line.find(' ') {
                        self.out.push_str(&line[pos + 1..]);
                        self.out.push('\n');
                    }
                }
                "LINK" => self.link_pending = true,
                "TICK" => self.tick(),
                "BC" => {
                    if let Some(pos) = line.find(' ') {
                        let data = &line[pos + 1..].to_string();
                        // probe: 3 x { server pump; tick }. The packet
                        // is delivered on round 1's client service; its
                        // replies queue after that service, so they
                        // surface on round 2's drain.
                        self.client_service();
                        let mut outs: Vec<String> = Vec::new();
                        self.p
                            .on_host_packet(data, &mut |s| outs.push(s.to_string()));
                        for s in outs {
                            self.wire_or_fail(s);
                        }
                        self.drain();
                        self.tick();
                        self.tick();
                    }
                }
                "CLICK" if toks.len() >= 3 => {
                    let x: i32 = toks[1].parse().unwrap_or(0);
                    let y: i32 = toks[2].parse().unwrap_or(0);
                    let mut outs: Vec<String> = Vec::new();
                    self.p
                        .left_down(x, y, &mut |s| outs.push(s.to_string()));
                    for s in outs {
                        self.wire_or_fail(s);
                    }
                    // probe drains the SERVER only — no client service,
                    // so these sends wait for the next tick.
                    self.drain();
                    self.out.push_str(&format!("CLICK {} {}\n", x, y));
                }
                "UP" => {
                    self.p.left_up();
                    self.drain();
                }
                "DUMP" => {
                    self.out.push_str(&format!(
                        "ST ic={} mdrpower={} key={} drive={:o} sel={}{}{} mag={}{}{}{} w={} h={} bw={} bh={}\n",
                        self.p.instruction_count,
                        self.p.mdr_power,
                        self.p.mdk_key_buffer,
                        self.p.mdr_display_drive,
                        self.p.mdr_select1,
                        self.p.mdr_select2,
                        self.p.mdr_select4,
                        self.p.mdr_magnitude1,
                        self.p.mdr_magnitude2,
                        self.p.mdr_magnitude4,
                        self.p.mdr_magnitude8,
                        self.p.w,
                        self.p.h,
                        self.p.background_width,
                        self.p.background_height
                    ));
                    for (i, f) in self.p.fields.iter().enumerate() {
                        self.out.push_str(&format!(
                            "F {} {} t={} st={} x={} y={} L={} T={} R={} B={}\n",
                            i, obc_field_name(i), f.ftype as i32, f.state, f.x, f.y,
                            f.left, f.top, f.right, f.bottom
                        ));
                    }
                }
                "EXIT" => break,
                _ => {
                    self.out.push_str(&format!("PROBE-UNKNOWN {}\n", cmd));
                    self.p.vlog.push(format!("PROBE-UNKNOWN {}", cmd));
                    break;
                }
            }
        }
        for v in &self.p.vlog {
            self.out.push_str(&format!("V {}\n", v));
        }
        self.out.push_str("END\n");
    }
}

// =====================================================================
// Golden drivers
// =====================================================================

fn compare(stem: &str, mine: &str) {
    let fx = fixtures();
    let want = fs::read_to_string(fx.join(format!("{}.out", stem))).expect("golden");
    if want != mine {
        let w: Vec<&str> = want.lines().collect();
        let m: Vec<&str> = mine.lines().collect();
        let mut msg = format!("golden mismatch for {}\n", stem);
        let n = w.len().max(m.len());
        let mut shown = 0;
        for i in 0..n {
            let a = w.get(i).copied().unwrap_or("<eof>");
            let b = m.get(i).copied().unwrap_or("<eof>");
            if a != b {
                msg.push_str(&format!("  line {}:\n    stock: {}\n    rust : {}\n", i + 1, a, b));
                shown += 1;
                if shown >= 8 {
                    break;
                }
            }
        }
        msg.push_str(&format!("  (stock {} lines, rust {} lines)\n", w.len(), m.len()));
        panic!("{}", msg);
    }
}

#[test]
fn obc_golden_differential() {
    let fx = fixtures();
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut stems: Vec<String> = Vec::new();
    for e in fs::read_dir(&fx).unwrap() {
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        if let Some(s) = n.strip_prefix("obc_").and_then(|r| r.strip_suffix(".in")) {
            stems.push(s.to_string());
        }
    }
    stems.sort();
    assert_eq!(
        stems,
        vec!["drain", "files", "ops", "overflow", "queue"],
        "obc fixture set changed"
    );
    for s in stems {
        let script = fs::read_to_string(fx.join(format!("obc_{}.in", s))).unwrap();
        let mut h = ObcHarness::new();
        h.run(&script, &tmp);
        compare(&format!("obc_{}", s), &h.out);
    }
}

#[test]
fn panel_golden_differential() {
    let fx = fixtures();
    let coords = fs::read_to_string(fx.join("yaPanel.coordinates")).unwrap();
    let mut stems: Vec<String> = Vec::new();
    for e in fs::read_dir(&fx).unwrap() {
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        if let Some(s) = n.strip_prefix("panel_").and_then(|r| r.strip_suffix(".in")) {
            stems.push(s.to_string());
        }
    }
    stems.sort();
    assert_eq!(
        stems,
        vec!["init", "mdk", "mdr", "periph", "resize"],
        "panel fixture set changed"
    );
    for s in stems {
        let script = fs::read_to_string(fx.join(format!("panel_{}.in", s))).unwrap();
        let mut h = PanelHarness::new();
        h.run(&script, &coords);
        compare(&format!("panel_{}", s), &h.out);
    }
}

#[allow(dead_code)]
fn _unused_halsock(_: fn(&str) -> Option<f64>) {}
