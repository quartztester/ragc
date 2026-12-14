//! Rust port of stock `yaGPC2/src/discretes.c` + `discretes.h` (the GPC
//! discrete-input bus).  Byte-differentially tested against the stock C in
//! `tests/co_run.rs`; deviations are listed in `NOTES.md`.
//!
//! Sockets become an in-process [`Bus`]; the wall clock becomes the
//! instance's `now` field (stock `yagpc_monotonic_seconds()`); the
//! `pthread_mutex` is dropped (single-threaded by construction).

use std::collections::VecDeque;

pub const PORT_BASE_DEFAULT: i32 = 6900;
pub const DISCRETES_OFFSET: i32 = 80;
pub const STALE_SEC: f64 = 1.5;

pub const REG_A: i32 = 1;
pub const REG_B: i32 = 2;
pub const REG_OUT: i32 = 3;
pub const REG_FAILVOTE: i32 = 4;
pub const REG_CFAIL: i32 = 5;

const OP_SET: u32 = 1;
const OP_RESET: u32 = 2;
const OP_REQUEST: u32 = 3;
const OP_VALUE: u32 = 4;

const POLL_MIN_SECONDS: f64 = 250e-6;
const ATTEND_MAX_STEP: f64 = 0.05;
const ATTEND_SAMPLE: u32 = 32;

/// The in-process stand-in for the `239.255.1.1` multicast group: bound
/// ports get FIFOs; every send is tapped onto `wire` exactly once, like the
/// oracle probe's socket shim.
#[derive(Default)]
pub struct Bus {
    pub wire: Vec<(i32, Vec<u8>)>,
    queues: std::collections::BTreeMap<i32, VecDeque<Vec<u8>>>,
}

impl Bus {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn bind(&mut self, port: i32) {
        self.queues.entry(port).or_default();
    }
    pub fn sendto(&mut self, port: i32, b: &[u8]) {
        self.wire.push((port, b.to_vec()));
        if let Some(q) = self.queues.get_mut(&port) {
            // A full queue drops, like UDP. shortcut: bound is unbounded
            // here; stock sockets hold ~hundreds -- upgrade if a scenario
            // ever pushes thousands.
            q.push_back(b.to_vec());
        }
    }
    pub fn recv(&mut self, port: i32) -> Option<Vec<u8>> {
        self.queues.get_mut(&port)?.pop_front()
    }
}

fn reg_index(reg: i32) -> usize {
    match reg {
        REG_B => 1,
        REG_OUT => 2,
        REG_FAILVOTE => 3,
        REG_CFAIL => 4,
        _ => 0,
    }
}

fn reg_known(reg: i32) -> bool {
    (REG_A..=REG_CFAIL).contains(&reg)
}

/// See stock `bit_name()` -- names so `YAGPC_DISCRETETRACE` reads as prose.
fn bit_name(reg: i32, bit: u32) -> Option<&'static str> {
    let n = |v: u32| Some(v); // helper keeps the table dense
    let _ = n(0);
    if reg == REG_FAILVOTE {
        return match bit {
            27 => Some("inhibit fail discrete outputs"),
            28 => Some("fail vote N+1"),
            29 => Some("fail vote N+2"),
            30 => Some("fail vote N+3"),
            31 => Some("fail vote N+4"),
            _ => None,
        };
    }
    if reg == REG_CFAIL {
        return if bit == 31 { Some("computer fail (CAM diagonal)") } else { None };
    }
    if reg == REG_OUT {
        return match bit {
            7 => Some("I/O active tb"),
            9 => Some("READY tb"),
            12 => Some("MM1 reset"),
            13 => Some("MM2 reset"),
            20 => Some("STBY out"),
            22 => Some("BFS RUN out"),
            24 => Some("RUN out"),
            28 => Some("SYNC out"),
            30 => Some("ID source"),
            31 => Some("IPL out"),
            _ => None,
        };
    }
    if reg == REG_A {
        return match bit {
            0 => Some("HALT"),
            1 => Some("STANDBY"),
            2 => Some("RUN"),
            3 => Some("IPL"),
            4 => Some("MM1 IPL src"),
            5 => Some("MM2 IPL src"),
            6 => Some("MM1 READY"),
            7 => Some("MM2 READY"),
            8 => Some("BFS RUN N+1"),
            9 => Some("BFS RUN N+2"),
            10 => Some("BFS RUN N+3"),
            11 => Some("BFS RUN N+4"),
            12 => Some("IOP term A"),
            13 => Some("IOP term B"),
            15 => Some("dump request"),
            20 => Some("STBY N+1"),
            21 => Some("STBY N+2"),
            22 => Some("STBY N+3"),
            23 => Some("STBY N+4"),
            24 => Some("RUN N+1"),
            25 => Some("RUN N+2"),
            26 => Some("RUN N+3"),
            27 => Some("RUN N+4"),
            28 => Some("SYNC N+1"),
            29 => Some("SYNC N+2"),
            30 => Some("SYNC N+3"),
            31 => Some("SYNC N+4"),
            _ => None,
        };
    }
    match bit {
        0 | 1 | 2 => Some("GPC ID"),
        3 => Some("BFS engage 1"),
        4 => Some("BFS engage 2"),
        5 => Some("BFS engage 3"),
        6 => Some("CRT select A"),
        7 => Some("CRT select B"),
        _ => None,
    }
}

/// See stock `discretes_rotate_out()`: the output register's STBY/BFS/RUN/
/// SYNC lines rotate onto the reader's neighbour groups.
pub fn rotate_out(source_gpc: i32, reader_gpc: i32, out_mask: u32) -> u32 {
    const WIRE: [(u32, u32); 4] = [(20, 20), (22, 8), (24, 24), (28, 28)];
    if !(1..=5).contains(&source_gpc) || !(1..=5).contains(&reader_gpc) {
        return 0;
    }
    let k = (source_gpc - reader_gpc + 5) % 5;
    if k == 0 {
        return 0; // a computer is not its own neighbour
    }
    let mut inp = 0u32;
    for (out_bit, in_base) in WIRE {
        if out_mask & (0x8000_0000u32 >> out_bit) != 0 {
            inp |= 0x8000_0000u32 >> (in_base + (k as u32 - 1));
        }
    }
    inp
}

pub fn sync_code_name(code: u32) -> &'static str {
    match code & 7 {
        7 => "null",
        6 => "SSIP",
        5 => "timer",
        4 => "SVC",
        3 => "(unassigned)",
        2 => "IPR",
        1 => "I/O complete",
        _ => "dead/halt/standby",
    }
}

fn sync_code(reg: u32, a_base: u32, b_base: u32, c_base: u32, off: u32) -> u32 {
    let mut code = 0;
    if reg & (0x8000_0000u32 >> (a_base + off)) != 0 {
        code |= 4;
    }
    if reg & (0x8000_0000u32 >> (b_base + off)) != 0 {
        code |= 2;
    }
    if reg & (0x8000_0000u32 >> (c_base + off)) != 0 {
        code |= 1;
    }
    code
}

/// Reader seat: which computer group `N+k` carries from this one.
fn sync_neighbour_gpc(reader_gpc: i32, k: i32) -> i32 {
    if !(1..=5).contains(&reader_gpc) {
        return 0;
    }
    ((reader_gpc - 1 + k) % 5) + 1
}

#[derive(Clone, Copy)]
struct SyncEvent {
    t: f64,
    sim: f64,
    kind: u8,
    who: u8,
    code: u8,
    a: u32,
    driven: u32,
    x: u32,
}

/// Stock `port_base()`'s lazy init: a bad/absent `NSTS_BUS_PORT_BASE` falls
/// back to 6900; a good one is 0 < v < 65536-100 with all digits consumed.
pub fn port_base_from_env(env: Option<&str>) -> i32 {
    let base = match env {
        Some(w) if !w.is_empty() => match w.parse::<i64>() {
            // C strtol accepts leading whitespace/'+'/'-' and stops early;
            // the `*end=='\0'` test rejects any trailing junk, so parse::<i64>
            // plus the range check reproduces the accepted set.
            Ok(v) if (1..(65536 - 100)).contains(&v) => v as i32,
            _ => PORT_BASE_DEFAULT,
        },
        _ => PORT_BASE_DEFAULT,
    };
    base
}

pub struct Discretes {
    pub gpc_id: i32,
    /// stock YAGPC_SYNCTRACE, per-instance here (a process static in C)
    pub trace_sync: bool,
    open: bool,
    trace: bool,
    pub sync_reads: bool, // stock YAGPC_SYNC_READS (a process static in C)
    pub now: f64,         // stock yagpc_monotonic_seconds(), fake in tests
    port_base: i32,
    stale_sec: f64,
    messages: u64,
    generation: u32,
    value: [u32; 5],
    canonical: [u32; 5],
    local_wired: [u32; 5],
    last_seen: [[f64; 32]; 5],
    self_driven: [u32; 5],
    poll_calls: u32,
    attentive: f64,
    attend_calls: u32,
    last_attend_sec: f64,
    last_poll_sec: f64,
    sim_us: f64,
    sync_out_last: u32,
    sync_in_last: [u32; 5],
    hist: Vec<SyncEvent>,
    hist_head: usize,
    hist_count: usize,
    /// Stock `outHook`: OUT-register changes reported as (gpc, before, after).
    pub out_events: Vec<(i32, u32, u32)>,
    /// Stock `YAGPC_DISCRETETRACE` stderr lines.
    pub trace_lines: Vec<String>,
    /// Stock `YAGPC_SYNCTRACE` / `discretes_dump_history` stderr lines.
    pub sync_lines: Vec<String>,
}

impl Discretes {
    /// `hist_n` mirrors `YAGPC_SYNC_HISTORY`.
    pub fn new(gpc_id: i32, port_base: i32, hist_n: usize, bus: &mut Bus) -> Self {
        let mut d = Self {
            gpc_id,
            trace_sync: false,
            open: true,
            trace: false,
            sync_reads: false,
            now: 100.0,
            port_base,
            stale_sec: STALE_SEC,
            messages: 0,
            generation: 0,
            value: [0; 5],
            canonical: [0; 5],
            local_wired: [0; 5],
            last_seen: [[0.0; 32]; 5],
            self_driven: [0; 5],
            poll_calls: 0,
            // The attentive clock starts at 1.0, not 0: lastSeen's 0.0 means
            // "never published" and a first datagram must not look never-seen.
            attentive: 1.0,
            attend_calls: 0,
            last_attend_sec: 0.0,
            last_poll_sec: 0.0,
            sim_us: 0.0,
            sync_out_last: 8, // 8 is "nothing yet", which no real code is
            sync_in_last: [8; 5],
            hist: Vec::new(),
            hist_head: 0,
            hist_count: 0,
            out_events: Vec::new(),
            trace_lines: Vec::new(),
            sync_lines: Vec::new(),
        };
        if hist_n > 0 {
            d.hist = vec![
                SyncEvent { t: 0.0, sim: 0.0, kind: 0, who: 0, code: 0, a: 0, driven: 0, x: 0 };
                hist_n.min(1_000_000)
            ];
        }
        bus.bind(d.bound_port());
        d
    }

    pub fn bound_port(&self) -> i32 {
        self.port_base + DISCRETES_OFFSET + self.gpc_id
    }
    pub fn enabled(&self) -> bool {
        self.open
    }
    pub fn message_count(&self) -> u64 {
        self.messages
    }
    pub fn generation(&self) -> u32 {
        self.generation
    }
    pub fn set_trace(&mut self, on: bool) {
        self.trace = on;
    }
    pub fn set_stale_sec(&mut self, v: f64) {
        if v > 0.0 {
            self.stale_sec = v;
        }
    }
    pub fn value(&self, reg: i32) -> u32 {
        if !self.open {
            return 0;
        }
        self.value[reg_index(reg)]
    }
    pub fn driven_mask(&self, reg: i32) -> u32 {
        if !self.open {
            return 0;
        }
        let r = reg_index(reg);
        let mut m = 0u32;
        for bit in 0..32u32 {
            let t = self.last_seen[r][bit as usize];
            if t > 0.0 && (self.attentive - t) <= self.stale_sec {
                m |= 0x8000_0000u32 >> bit;
            }
        }
        // Our own multicast comes back to us; honouring it would replace a
        // device's in-process state with the same state a trip later.
        m & !self.self_driven[r]
    }
    pub fn bit_age(&self, reg: i32, bit: u32) -> f64 {
        if !self.open || bit > 31 {
            return -1.0;
        }
        let t = self.last_seen[reg_index(reg)][bit as usize];
        if t > 0.0 {
            self.attentive - t
        } else {
            -1.0
        }
    }
    pub fn set_canonical(&mut self, reg: i32, value: u32) {
        if !self.open || !reg_known(reg) {
            return;
        }
        self.canonical[reg_index(reg)] = value;
    }
    pub fn set_local_wired(&mut self, reg: i32, mask: u32) {
        if !reg_known(reg) {
            return;
        }
        self.local_wired[reg_index(reg)] = mask;
    }
    pub fn sync_code_out(&mut self) -> u32 {
        sync_code(self.value[reg_index(REG_OUT)], 20, 24, 28, 0)
    }
    pub fn note_sim_us(&mut self, us: f64) {
        self.sim_us = us;
    }
    pub fn note_io_done(&mut self, bce: i32, error: bool) {
        if bce < 0 || bce > 255 {
            return;
        }
        self.sync_record(if error { 3 } else { 2 }, bce as u8, 0, 0, 0);
    }
    /// DEAD IN THE INTEGRATED RUNTIME (nothing in the stock tree calls it):
    /// kept for API parity with stock `discretes_note_svc`.
    pub fn note_svc(&mut self, psw1: u32, ea: u32, pl: u32) {
        if self.hist.is_empty() {
            return;
        }
        self.sync_record_x(4, 0, 0, psw1, ea, pl);
    }
    pub fn note_read(&mut self, value: u32) {
        if !self.sync_reads || self.hist.is_empty() {
            return;
        }
        self.sync_record_x(5, 0, 0, value, 0, 0);
    }

    fn sync_record(&mut self, kind: u8, who: u8, code: u8, a: u32, driven: u32) {
        self.sync_record_x(kind, who, code, a, driven, 0);
    }
    fn sync_record_x(&mut self, kind: u8, who: u8, code: u8, a: u32, driven: u32, x: u32) {
        if self.hist.is_empty() {
            return;
        }
        let n = self.hist.len();
        self.hist[self.hist_head] = SyncEvent {
            t: self.now,
            sim: self.sim_us,
            kind,
            who,
            code,
            a,
            driven,
            x,
        };
        self.hist_head = (self.hist_head + 1) % n;
        if self.hist_count < n {
            self.hist_count += 1;
        }
    }

    pub fn dump_history(&self, why: &str) -> Vec<String> {
        let mut out = Vec::new();
        if self.hist.is_empty() || self.hist_count == 0 {
            return out;
        }
        let n = self.hist.len();
        out.push(format!(
            "SYNCHIST GPC{} {} -- last {} events, oldest first",
            self.gpc_id, why, self.hist_count
        ));
        let start = (self.hist_head + n - self.hist_count) % n;
        for i in 0..self.hist_count {
            let e = &self.hist[(start + i) % n];
            match e.kind {
                4 => {
                    // FCMSFAIL's R7 expansion: the NIA is psw1's HIGH
                    // halfword, the BSR its bits 24-27 (IBM numbering).
                    let nn = e.a >> 16;
                    let caller = if nn & 0x8000 != 0 {
                        (((e.a >> 4) & 0xf) << 15) | (nn & 0x7fff)
                    } else {
                        nn
                    };
                    out.push(format!(
                        "SYNCHIST GPC{} t={:.6} sim={:.6} svc nia={:05x} psw1={:08x} ea={:05x} pl={:04x} {:04x}",
                        self.gpc_id, e.t, e.sim / 1e6, caller, e.a, e.driven,
                        e.x >> 16, e.x & 0xffff
                    ));
                }
                5 => out.push(format!(
                    "SYNCHIST GPC{} t={:.6} sim={:.6} read A={:08x}",
                    self.gpc_id, e.t, e.sim / 1e6, e.a
                )),
                2 | 3 => out.push(format!(
                    "SYNCHIST GPC{} t={:.6} sim={:.6} io BCE{} {}",
                    self.gpc_id, e.t, e.sim / 1e6, e.who,
                    if e.kind == 3 { "ERROR-TERMINATED" } else { "done" }
                )),
                0 => out.push(format!(
                    "SYNCHIST GPC{} t={:.6} sim={:.6} out {}{}{} {}",
                    self.gpc_id, e.t, e.sim / 1e6,
                    (e.code >> 2) & 1, (e.code >> 1) & 1, e.code & 1,
                    sync_code_name(e.code as u32)
                )),
                _ => out.push(format!(
                    "SYNCHIST GPC{} t={:.6} sim={:.6} <- GPC{} {}{}{} {} A={:08x} driven={:08x}",
                    self.gpc_id, e.t, e.sim / 1e6, e.who,
                    (e.code >> 2) & 1, (e.code >> 1) & 1, e.code & 1,
                    sync_code_name(e.code as u32), e.a, e.driven
                )),
            }
        }
        out
    }

    fn send_msg(&mut self, bus: &mut Bus, op: u32, reg: i32, mask: u32) {
        if !self.open {
            return;
        }
        let b: [u8; 8] = [
            (op >> 8) as u8,
            op as u8,
            (reg >> 8) as u8,
            reg as u8,
            (mask >> 24) as u8,
            (mask >> 16) as u8,
            (mask >> 8) as u8,
            mask as u8,
        ];
        bus.sendto(self.bound_port(), &b);
    }

    fn attend(&mut self) {
        self.attend_calls = self.attend_calls.wrapping_add(1);
        if self.attend_calls & (ATTEND_SAMPLE - 1) != 0 {
            return;
        }
        let now = self.now;
        if self.last_attend_sec > 0.0 {
            let gap = now - self.last_attend_sec;
            if gap > 0.0 {
                self.attentive += if gap < ATTEND_MAX_STEP { gap } else { ATTEND_MAX_STEP };
            }
        }
        self.last_attend_sec = now;
    }

    pub fn poll_one(&mut self, bus: &mut Bus) -> bool {
        if !self.open {
            return false;
        }
        self.attend();
        let b = match bus.recv(self.bound_port()) {
            Some(b) => b,
            None => return false,
        };
        let n = b.len();
        self.apply(bus, &b, n);
        self.generation = self.generation.wrapping_add(1);
        self.synctrace(bus);
        true
    }

    pub fn poll(&mut self, bus: &mut Bus) {
        if !self.open {
            return;
        }
        self.poll_calls = self.poll_calls.wrapping_add(1);
        if self.poll_calls & 31 != 0 {
            return;
        }
        let now = self.now;
        if now - self.last_poll_sec < POLL_MIN_SECONDS && now >= self.last_poll_sec {
            return;
        }
        self.last_poll_sec = now;
        self.attend();
        loop {
            let b = match bus.recv(self.bound_port()) {
                Some(b) => b,
                None => break,
            };
            let n = b.len();
            self.apply(bus, &b, n);
            self.generation = self.generation.wrapping_add(1);
        }
        self.synctrace(bus);
    }

    /// Apply one well-formed message; anything else is ignored, never guessed.
    fn apply(&mut self, bus: &mut Bus, b: &[u8], n: usize) {
        if n < 8 {
            return;
        }
        let op = ((b[0] as u32) << 8) | b[1] as u32;
        let reg = ((b[2] as i32) << 8) | b[3] as i32;
        if !reg_known(reg) {
            return;
        }
        let mut mask =
            ((b[4] as u32) << 24) | ((b[5] as u32) << 16) | ((b[6] as u32) << 8) | b[7] as u32;
        if op == OP_REQUEST {
            // A late attachee asks what the register holds; this GPC holds
            // it and is the only thing that may answer.
            let cv = self.canonical[reg_index(reg)];
            self.send_msg(bus, OP_VALUE, reg, cv);
            self.messages += 1;
            return;
        }
        if op == OP_VALUE {
            return; // only a GPC sends one, and this IS the GPC
        }
        if op != OP_SET && op != OP_RESET {
            return;
        }
        if reg == REG_OUT || reg == REG_FAILVOTE || reg == REG_CFAIL {
            return; // this computer's own registers; its loopback copy is stale
        }
        let r = reg_index(reg);
        mask &= !self.local_wired[r]; // a neighbour in-process wires these directly
        if mask == 0 {
            return;
        }
        let before = self.value[r];
        if op == OP_SET {
            self.value[r] |= mask;
        } else {
            self.value[r] &= !mask;
        }
        for bit in 0..32usize {
            if mask & (0x8000_0000u32 >> bit) != 0 {
                self.last_seen[r][bit] = self.attentive;
            }
        }
        self.messages += 1;
        let after = self.value[r];
        if self.trace && after != before {
            let mut s = format!("DISCRETE GPC{} {}  {:08x}  ->  {:08x}   ", self.gpc_id,
                        if op == OP_SET { "SET  " } else { "RESET" }, mask, after);
            let mut sep = "";
            for bit in 0..32u32 {
                if mask & (0x8000_0000u32 >> bit) == 0 {
                    continue;
                }
                let nm = match bit_name(reg, bit) {
                    Some(n) => n.to_string(),
                    None => format!("bit {}", bit),
                };
                s.push_str(sep);
                s.push_str(&nm);
                sep = ", ";
            }
            self.trace_lines.push(s);
        }
    }

    pub fn apply_external(&mut self, reg: i32, mask: u32, on: bool, bus: &mut Bus) {
        if !self.open || mask == 0 || !reg_known(reg) {
            return;
        }
        let r = reg_index(reg);
        if on {
            self.value[r] |= mask;
        } else {
            self.value[r] &= !mask;
        }
        for bit in 0..32usize {
            if mask & (0x8000_0000u32 >> bit) != 0 {
                self.last_seen[r][bit] = self.attentive;
            }
        }
        self.messages += 1;
        self.generation = self.generation.wrapping_add(1);
        self.synctrace(bus);
    }

    pub fn apply_external_pair(&mut self, reg: i32, set_mask: u32, clr_mask: u32, bus: &mut Bus) {
        if !self.open || !reg_known(reg) {
            return;
        }
        if set_mask | clr_mask == 0 {
            return;
        }
        let r = reg_index(reg);
        self.value[r] = (self.value[r] | set_mask) & !clr_mask;
        let touched = set_mask | clr_mask;
        for bit in 0..32usize {
            if touched & (0x8000_0000u32 >> bit) != 0 {
                self.last_seen[r][bit] = self.attentive;
            }
        }
        self.messages += 1;
        self.generation = self.generation.wrapping_add(1);
        self.synctrace(bus);
    }

    pub fn publish(&mut self, bus: &mut Bus, reg: i32, mask: u32, on: bool) {
        if !self.open || mask == 0 {
            return;
        }
        self.self_driven[reg_index(reg)] |= mask;
        self.generation = self.generation.wrapping_add(1);
        let op = if on { OP_SET } else { OP_RESET };
        self.send_msg(bus, op, reg, mask);
    }

    pub fn publish_to(&mut self, bus: &mut Bus, dest_gpc: i32, reg: i32, mask: u32, on: bool) {
        if !self.open || mask == 0 {
            return;
        }
        let dest = self.port_base + DISCRETES_OFFSET + dest_gpc;
        let op = if on { OP_SET } else { OP_RESET };
        let b: [u8; 8] = [
            (op >> 8) as u8,
            op as u8,
            (reg >> 8) as u8,
            reg as u8,
            (mask >> 24) as u8,
            (mask >> 16) as u8,
            (mask >> 8) as u8,
            mask as u8,
        ];
        bus.sendto(dest, &b);
        // NOTE: stock publish_to does NOT bump the sender's generation.
    }

    pub fn publish_out(&mut self, bus: &mut Bus, before: u32, after: u32) {
        if !self.open {
            return;
        }
        let changed = before ^ after;
        self.value[reg_index(REG_OUT)] = after;
        self.canonical[reg_index(REG_OUT)] = after;
        if changed == 0 {
            return;
        }
        if changed & after != 0 {
            self.send_msg(bus, OP_SET, REG_OUT, changed & after);
        }
        if changed & !after != 0 {
            self.send_msg(bus, OP_RESET, REG_OUT, changed & !after);
        }
        self.generation = self.generation.wrapping_add(1);
        // And onward to the other computers: these four lines are wired there.
        self.out_events.push((self.gpc_id, before, after));
        self.synctrace(bus);
    }

    pub fn publish_failvote(&mut self, bus: &mut Bus, value: u32, synctrace: bool) {
        if !self.open {
            return;
        }
        let r = reg_index(REG_FAILVOTE);
        let before = self.value[r];
        let value = value & 0x1f; // five bits, and only five
        if value == before {
            return;
        }
        self.value[r] = value;
        self.canonical[r] = value;
        let changed = before ^ value;
        if changed & value != 0 {
            self.send_msg(bus, OP_SET, REG_FAILVOTE, changed & value);
        }
        if changed & !value != 0 {
            self.send_msg(bus, OP_RESET, REG_FAILVOTE, changed & !value);
        }
        self.generation = self.generation.wrapping_add(1);
        if synctrace {
            self.sync_lines.push(format!(
                "SYNC GPC{} fail-vote {:08x} -> {:08x}  (rotated; see discretes.h)",
                self.gpc_id, before, value
            ));
        }
    }

    pub fn publish_cfail(&mut self, bus: &mut Bus, lit: bool, synctrace: bool) {
        if !self.open {
            return;
        }
        let r = reg_index(REG_CFAIL);
        let value = if lit { 1 } else { 0 };
        let before = self.value[r];
        if value == before {
            return;
        }
        self.value[r] = value;
        self.canonical[r] = value;
        let op = if lit { OP_SET } else { OP_RESET };
        self.send_msg(bus, op, REG_CFAIL, 1);
        self.generation = self.generation.wrapping_add(1);
        if synctrace {
            self.sync_lines.push(format!(
                "SYNC GPC{} computer fail lamp {}",
                self.gpc_id,
                if lit { "ON" } else { "OFF" }
            ));
        }
    }

    pub fn synctrace(&mut self, _bus: &mut Bus) {
        let say = self.trace_sync;
        if !say && self.hist.is_empty() {
            return;
        }
        let out = sync_code(self.value[reg_index(REG_OUT)], 20, 24, 28, 0);
        if out != self.sync_out_last {
            self.sync_out_last = out;
            self.sync_record(0, 0, out as u8, 0, 0);
            if say {
                self.sync_lines.push(format!(
                    "SYNC t={:.6} GPC{} out  {}{}{} {}",
                    self.now, self.gpc_id,
                    (out >> 2) & 1, (out >> 1) & 1, out & 1, sync_code_name(out)
                ));
            }
        }
        let inp = self.value[reg_index(REG_A)];
        for k in 1..=4usize {
            let code = sync_code(inp, 20, 24, 28, (k - 1) as u32);
            if code == self.sync_in_last[k] {
                continue;
            }
            self.sync_in_last[k] = code;
            let from = sync_neighbour_gpc(self.gpc_id, k as i32);
            let dr = self.driven_mask(REG_A);
            self.sync_record(1, from as u8, code as u8, inp, dr);
            if !say {
                continue;
            }
            self.sync_lines.push(format!(
                "SYNC t={:.6} GPC{}  <- N+{} (GPC{})  {}{}{} {} A={:08x} driven={:08x}",
                self.now, self.gpc_id, k, from,
                (code >> 2) & 1, (code >> 1) & 1, code & 1,
                sync_code_name(code), inp, dr
            ));
        }
    }
}
