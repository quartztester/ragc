//! THE MEDS DISPLAY UNITS ON DK1 — port of deumodel.c INCLUDING the
//! dump/report tier the sibling crate (yashuttle-models-io) left out:
//! every stderr line, every counter, deumodel_report with its image
//! statistics, YAGPC_DEUDUMP / YAGPC_DEUIMAGE / YAGPC_TIMEFILL, the
//! per-200-command report and deu_render_word.  Fill, IPL, poll,
//! keystroke and listener semantics are verbatim from stock and from
//! the sibling crate's golden-verified port; see NOTES.md.

use std::cell::RefCell;
use std::time::Instant;

use crate::hostlog::elog;
use crate::{getenv, scan_i_long, Svc, SvcOut, BUSWORD_CMD_SYNC};

const DEU_IUA: u32 = 10;
const FUNC_SHIFT: u32 = 9;
const COUNT_MASK: u32 = 0x1ff;
const FUNC_POLL: u32 = 0x010;
const FUNC_BITE: u32 = 0x040;
const FUNC_RESET_SPL: u32 = 0x080;
const FUNC_TIME_FILL: u32 = 0x380;
const FUNC_DISPLAY_FILL: u32 = 0x38c;
const FUNC_FORMAT_FILL: u32 = 0x394;
const FUNC_MEDS_XFER: u32 = 0x398;
const FUNC_DUMP: u32 = 0x3a0;
const MEDS_XFER_WORDS: usize = 100;
const POLL_WORDS: usize = 16;
const LAST_FILL_WORDS: usize = 250;
const DEU_MEMORY_WORDS: usize = 8192;
const DEU_ID_ADDR: u32 = 0x001d;
const KEY_COUNT_HIGH: u16 = 0xff00;
const MAJOR_FUNC_SHIFT: u32 = 6;
const HDR_MAJOR_FUNC: u16 = 0x00c0;
const HDR_IPL_REQUIRED: u16 = 0x0001;
const BITE1_ALWAYS_ONE: u16 = 0x8000;
const BITE1_IPL_DONE: u16 = 0x4000;
const BITE2_HEALTHY: u16 = 0x8000;
const SWSTATUS_HEALTHY: u16 = 0x2000;
const XFER_MAX: usize = 511;
const REPLY_MAX: usize = 64;
const MAX_BATCHES: usize = 64;
const HDR_KYBD_MSG: u16 = 0x0008;
const KEYS_PER_WORD: usize = 3;
const MAX_KEYS_IPL: usize = 6;

fn keycode(n: &str) -> i32 {
    let t: &[(&str, i32)] = &[
        ("0", 0x00), ("1", 0x01), ("2", 0x02), ("3", 0x03), ("4", 0x04), ("5", 0x05),
        ("6", 0x06), ("7", 0x07), ("8", 0x08), ("9", 0x09), ("A", 0x0a), ("B", 0x0b),
        ("C", 0x0c), ("D", 0x0d), ("E", 0x0e), ("F", 0x0f), ("SYS_SUMM", 0x10),
        ("OPS", 0x11), ("SPEC", 0x12), ("FAULT_SUMM", 0x13), ("ITEM", 0x14),
        ("MINUS", 0x15), ("PLUS", 0x16), ("DECIMAL", 0x17), ("IO_RESET", 0x18),
        ("GPC_CRT", 0x19), ("CLEAR", 0x1a), ("RESUME", 0x1b), ("ACK", 0x1c),
        ("MSG_RESET", 0x1d), ("EXEC", 0x1e), ("PRO", 0x1f),
    ];
    t.iter().find(|(n2, _)| *n2 == n).map(|(_, v)| *v).unwrap_or(-1)
}

fn checksum(w: &[u16], n: usize) -> u16 {
    let mut s: u32 = 0;
    for x in w.iter().take(n) {
        s = (s + *x as u32) & 0xffff;
    }
    ((-(s as i32)) & 0xffff) as u16
}

struct Batch {
    after: i64,
    secs: i64,
    keys: String,
}

pub struct Deu {
    bus_id: i32,
    clock_us: f64, // < 0 stands for the stock NULL clock pointer
    ipled: bool,
    ipl_running: bool,
    major_func: i32,
    deu_id: u16,
    have_deu_id: bool,
    mem: Vec<u16>,
    xfer_active: bool,
    xfer_func: u32,
    xfer_left: usize,
    xfer_count: usize,
    xfer_words: Vec<u16>,
    reply: [u16; REPLY_MAX],
    reply_head: usize,
    reply_count: usize,
    lreply: [u16; REPLY_MAX],
    lhead: [usize; 6],
    lcount: [usize; 6],
    echo_pending: [bool; 6],
    echo_cmd: u32,
    commander: i32,
    listener_words: i64,
    // Counters, named as the real unit's harness names them.
    commands: i64,
    fills: i64,
    time_fills: i64,
    display_fills: i64,
    format_fills: i64,
    headerless: i64,
    polls: u64,
    bite: i64,
    dumps: i64, // stock never increments this; the report reads it
    meds_xfers: i64,
    resets: i64,
    unknown: i64,
    abandoned: i64,
    mode_status: i64,
    words_in: i64,
    words_out: i64,
    keys_sent: [bool; MAX_BATCHES],
    batches: RefCell<Option<Vec<Batch>>>,
    wall_t0: RefCell<Option<Instant>>,
    // YAGPC_TIMEFILL thinning and YAGPC_DEUTRACE state.  Stock keeps
    // these as FILE statics (per process); one model per process in
    // every fixture and harness, so they live per model here.
    timefill_nt: i64,
    traced_first: bool,
    calls_total: i64,
    calls_by_bus: [i64; 32],
}

impl Deu {
    pub fn deumodel_create(bus_id: i32) -> Deu {
        elog!("deu: model installed on bus {bus_id}\n");
        let mut d = Deu {
            bus_id,
            clock_us: -1.0,
            ipled: false,
            ipl_running: false,
            major_func: 0,
            deu_id: 0,
            have_deu_id: false,
            mem: vec![0; DEU_MEMORY_WORDS],
            xfer_active: false,
            xfer_func: 0,
            xfer_left: 0,
            xfer_count: 0,
            xfer_words: vec![0; XFER_MAX],
            reply: [0; REPLY_MAX],
            reply_head: 0,
            reply_count: 0,
            lreply: [0; REPLY_MAX],
            lhead: [0; 6],
            lcount: [0; 6],
            echo_pending: [false; 6],
            echo_cmd: 0,
            commander: 0,
            listener_words: 0,
            commands: 0,
            fills: 0,
            time_fills: 0,
            display_fills: 0,
            format_fills: 0,
            headerless: 0,
            polls: 0,
            bite: 0,
            dumps: 0,
            meds_xfers: 0,
            resets: 0,
            unknown: 0,
            abandoned: 0,
            mode_status: 0,
            words_in: 0,
            words_out: 0,
            keys_sent: [false; MAX_BATCHES],
            batches: RefCell::new(None),
            wall_t0: RefCell::new(None),
            timefill_nt: 0,
            traced_first: false,
            calls_total: 0,
            calls_by_bus: [0; 32],
        };
        // "asking for an IPL": the unit powers up unloaded, unless
        // YAGPC_DEUPRELOADED (captured live MEDS answers header 0000), or
        // YAGPC_DEU_EXTRA_PRELOADED for the units beyond DK1.
        if getenv("YAGPC_DEUPRELOADED").is_some()
            || (bus_id != 6 && getenv("YAGPC_DEU_EXTRA_PRELOADED").is_some())
        {
            d.ipled = true;
        }
        // YAGPC_DEUMF=<0..3>: the MAJOR FUNCTION switch this unit reports.
        if let Some(mf) = getenv("YAGPC_DEUMF") {
            d.major_func = (scan_i_long(&mf).map(|(v, _)| v).unwrap_or(0) & 3) as i32;
            let name = ["PL", "GNC", "SM", "ILLEGAL"][d.major_func as usize];
            elog!("deu: bus {bus_id} major function {} ({name})\n", d.major_func);
        }
        d
    }

    /// Stock keeps a POINTER to the shared microsecond clock and reads it
    /// when the SIMTIME gate consults it; here the caller pushes the
    /// current value (only the keystroke gate ever reads it).
    pub fn deumodel_set_clock(&mut self, clock_us: f64) {
        self.clock_us = clock_us;
    }

    fn header(&self) -> u16 {
        let mut hdr = (((self.major_func as u32) << MAJOR_FUNC_SHIFT) & HDR_MAJOR_FUNC as u32) as u16;
        if !self.ipled {
            hdr |= HDR_IPL_REQUIRED;
        }
        hdr
    }

    fn bite1(&self) -> u16 {
        BITE1_ALWAYS_ONE | if self.ipled { BITE1_IPL_DONE } else { 0 }
    }

    fn queue_reply(&mut self, words: &[u16], n: usize) {
        let n = n.min(REPLY_MAX);
        self.reply_head = 0;
        self.reply_count = n;
        self.reply[..n].copy_from_slice(&words[..n]);
        self.words_out += n as i64;
        self.lreply[..n].copy_from_slice(&words[..n]);
        for r in 1..=5 {
            if r == self.commander as usize {
                continue;
            }
            self.lhead[r] = 0;
            self.lcount[r] = n;
        }
    }

    fn parse_batches(&self) {
        if self.batches.borrow().is_some() {
            return;
        }
        let Some(spec) = getenv("YAGPC_DEUKEYS") else {
            return;
        };
        // stock truncates the spec to specBuf[16384]
        let spec: String = spec.chars().take(16383).collect();
        let mut dflt: i64 = 400;
        if let Some(w) = getenv("YAGPC_DEUKEYS_AFTER") {
            if let Some((v, used)) = scan_i_long(&w) {
                // stock: end != w && *end == '\0' && v >= 0
                if used == w.len() && v >= 0 {
                    dflt = v;
                }
            }
        }
        let mut batches = Vec::new();
        let mut p = spec.as_str();
        while !p.is_empty() && batches.len() < MAX_BATCHES {
            let semi = p.find(';').unwrap_or(p.len());
            let save_semi = semi < p.len();
            let seg = &p[..semi];
            let mut after = dflt;
            let mut keys = seg;
            let mut secs: i64 = -1;
            if seg.starts_with('@') {
                if let Some(colon) = seg.find(':') {
                    let head = &seg[1..colon];
                    let v = scan_i_long(head).map(|(x, _)| x).unwrap_or(0);
                    let head_end_s = head.ends_with('s') || head.ends_with('S');
                    if head_end_s {
                        secs = v;
                    } else {
                        after = v;
                    }
                    keys = &seg[colon + 1..];
                }
            }
            batches.push(Batch { after, secs, keys: keys.to_string() });
            p = if save_semi { &p[semi + 1..] } else { &p[semi..] };
        }
        *self.batches.borrow_mut() = Some(batches);
    }

    /// Seconds since the first keystroke check of this unit — the wall
    /// clock the "@Ns:" gate measures against.
    fn wall_seconds(&self) -> f64 {
        let mut t0 = self.wall_t0.borrow_mut();
        match *t0 {
            Some(t) => t.elapsed().as_secs_f64(),
            None => {
                *t0 = Some(Instant::now());
                0.0
            }
        }
    }

    /// Fills w[1..] with the pending keys and returns the header bit to
    /// set, or 0 when there is nothing to send.  One batch per poll, each
    /// batch exactly once, delivered per-unit (keys_sent).
    fn pending_keys(&mut self, w: &mut [u16; POLL_WORDS]) -> u16 {
        if getenv("YAGPC_DEUKEYS").is_none() {
            return 0;
        }
        self.parse_batches();
        let simtime = getenv("YAGPC_DEUKEYS_SIMTIME").is_some();
        let mut gate_sec = self.wall_seconds();
        if simtime && self.clock_us >= 0.0 {
            gate_sec = self.clock_us / 1e6;
        }
        let which = {
            let bs = self.batches.borrow();
            let bs = bs.as_ref().unwrap();
            let mut which = -1isize;
            for (i, b) in bs.iter().enumerate() {
                if self.keys_sent[i] {
                    continue;
                }
                let due = if b.secs >= 0 {
                    gate_sec >= b.secs as f64
                } else {
                    (self.polls as i64) >= b.after
                };
                if due {
                    which = i as isize;
                    break;
                }
            }
            which
        };
        if which < 0 {
            return 0;
        }
        self.keys_sent[which as usize] = true;
        let spec = self.batches.borrow().as_ref().unwrap()[which as usize].keys.clone();
        let mut codes: Vec<i32> = Vec::new();
        let mut p = spec.as_str();
        while !p.is_empty() && codes.len() < MAX_KEYS_IPL {
            let e = p.find(',').unwrap_or(p.len());
            let c = keycode(&p[..e]);
            if c < 0 {
                elog!("deu: YAGPC_DEUKEYS: unknown key '{}'\n", &p[..e]);
            } else {
                codes.push(c);
            }
            p = if e < p.len() { &p[e + 1..] } else { &p[e..] };
        }
        if codes.is_empty() {
            return 0;
        }
        for (i, c) in codes.iter().enumerate() {
            // bits 15-11 the first key, 10-6 the second, 5-1 the third:
            // the shifts are 11/6/1, NOT 10/5/0 (KYBD01 decodes with
            // SLDL R4,5 from the top of the halfword).
            let shift = (KEYS_PER_WORD - 1 - i % KEYS_PER_WORD) * 5 + 1;
            w[2 + i / KEYS_PER_WORD] |= ((c << shift) & 0xffff) as u16;
        }
        w[1] = KEY_COUNT_HIGH | codes.len() as u16;
        let simt = if self.clock_us >= 0.0 { self.clock_us / 1e6 } else { -1.0 };
        elog!(
            "deu: YAGPC_DEUKEYS delivered {} keystroke(s) poll={} simt={:.3} s wall={:.1} s\n",
            codes.len(), self.polls, simt, self.wall_seconds()
        );
        HDR_KYBD_MSG
    }

    fn poll_response(&mut self) {
        let mut w = [0u16; POLL_WORDS];
        w[0] = self.header();
        w[1] = KEY_COUNT_HIGH; // no keys queued
        let k = self.pending_keys(&mut w);
        w[0] |= k;
        w[12] = self.bite1();
        w[13] = BITE2_HEALTHY;
        w[14] = SWSTATUS_HEALTHY;
        w[15] = checksum(&w, 15);
        self.queue_reply(&w, POLL_WORDS);
    }

    fn bite_response(&mut self) {
        let mut w = [self.bite1(), BITE2_HEALTHY, SWSTATUS_HEALTHY, 0, 0];
        w[4] = checksum(&w, 4);
        self.queue_reply(&w, 5);
    }

    /// YAGPC_TIMEFILL: decode what PASS is actually sending.  Seven
    /// halfwords — mission and event time as 48-bit IBM floats (sign,
    /// 7-bit excess-64 characteristic, 40-bit base-16 fraction), then the
    /// conversion word — printed as day/hh:mm:ss, sampled forever and
    /// thinned.  hostGMT is the host's own clock; the golden masks it.
    fn timefill_trace(&mut self, w: &[u16]) {
        let old = self.timefill_nt;
        self.timefill_nt += 1;
        if !(old < 4 || self.timefill_nt % 20 == 0) {
            return;
        }
        let mut v = [0.0f64; 2];
        for k in 0..2 {
            let f = &w[3 * k..];
            let frac = (((f[0] & 0x00ff) as u64) << 32) | (((f[1] as u64) << 16) | f[2] as u64);
            let ex = ((f[0] >> 8) & 0x7f) as i32 - 64;
            let mut x = frac as f64 / 1099511627776.0; // 2^40
            x *= 16f64.powi(ex);
            v[k] = if f[0] & 0x8000 != 0 { -x } else { x };
        }
        let ms = (v[0] + 0.5) as i64;
        elog!(
            "deu: timefill mission={:.3} ({:03}/{:02}:{:02}:{:02}) event={:.3} conv={:04x} hostGMT=000/00:00:00\n",
            v[0], ms / 86400, (ms / 3600) % 24, (ms / 60) % 60, ms % 60, v[1], w[6]
        );
    }

    fn complete_fill(&mut self) {
        let n = self.xfer_count;
        let func = self.xfer_func;
        // A TIME FILL carries mission time as IBM floats and a MEDS
        // TRANSFER a fixed payload; neither has a length/address header
        // and neither is a fill in the loading sense.
        if func == FUNC_TIME_FILL {
            self.time_fills += 1;
            if n >= 7 && getenv("YAGPC_TIMEFILL").is_some() {
                let w7 = self.xfer_words[..7].to_vec(); // copy-out: borrow split
                self.timefill_trace(&w7);
            }
            self.xfer_active = false;
            self.xfer_count = 0;
            return;
        }
        if func == FUNC_MEDS_XFER {
            self.meds_xfers += 1;
            self.xfer_active = false;
            self.xfer_count = 0;
            return;
        }
        let w = &self.xfer_words;
        if n < 2 || w[0] as usize + 2 != n {
            self.headerless += 1;
            let mut line = format!("deu: unheadered fill of {n} halfwords, ignored:");
            for i in 0..n.min(8) {
                line.push_str(&format!(" {:04x}", w[i]));
            }
            line.push_str(&format!("   (func {})\n", self.xfer_func));
            elog!("{line}");
            self.xfer_active = false;
            self.xfer_count = 0;
            return;
        }
        self.fills += 1;
        if func == FUNC_DISPLAY_FILL {
            self.display_fills += 1;
        } else if func == FUNC_FORMAT_FILL {
            self.format_fills += 1;
        }
        let count = w[0] as usize;
        let addr = w[1] as u32;
        if !self.ipled && !self.ipl_running {
            self.ipl_running = true;
            elog!("deu: load started\n");
        }
        // A load completes on the block whose payload is exactly
        // LAST_FILL_WORDS — that rule, not the address, is what ends it.
        if self.ipl_running && count == LAST_FILL_WORDS {
            self.ipl_running = false;
            self.ipled = true;
            if addr <= DEU_ID_ADDR && DEU_ID_ADDR < addr + count as u32 {
                self.deu_id = w[2 + (DEU_ID_ADDR - addr) as usize];
                self.have_deu_id = true;
            }
            elog!("deu: load complete ({count} halfwords at 0x{addr:x}), reporting initialized");
            if self.have_deu_id {
                elog!(" as unit {}", self.deu_id);
            }
            elog!("\n");
        }
        for i in 0..count {
            let ix = (addr as usize + i) & (DEU_MEMORY_WORDS - 1);
            self.mem[ix] = w[2 + i];
        }
        self.xfer_active = false;
        self.xfer_count = 0;
    }

    fn command(&mut self, cmd24: u32) {
        let iua = (cmd24 >> 19) & 0x1f;
        let func = (cmd24 >> FUNC_SHIFT) & 0x3ff;
        let count = (cmd24 & COUNT_MASK) as usize;
        if iua != DEU_IUA {
            return; // not addressed to a display unit
        }
        self.commands += 1;
        // Reported as it goes, not only at teardown: a run of this is
        // normally ended by a timeout from outside.
        if self.commands % 200 == 0 {
            self.deumodel_report();
        }
        // A new command abandons whatever transfer was part way through.
        if self.xfer_active && self.xfer_count < self.xfer_left {
            self.abandoned += 1;
            elog!("deu: transfer abandoned, {} halfwords short\n", self.xfer_left - self.xfer_count);
        }
        self.xfer_active = false;
        self.xfer_count = 0;
        match func {
            FUNC_TIME_FILL | FUNC_DISPLAY_FILL | FUNC_FORMAT_FILL | FUNC_DUMP => {
                self.xfer_active = true;
                self.xfer_func = func;
                self.xfer_left = count;
            }
            FUNC_MEDS_XFER => {
                self.xfer_active = true;
                self.xfer_func = func;
                self.xfer_left = MEDS_XFER_WORDS;
            }
            FUNC_POLL => {
                self.polls += 1;
                // While a load is running the unit answers a poll with
                // the header alone — the rule that starves a 16-word
                // receive mid-IPL.
                if self.ipl_running {
                    let hdr = self.header();
                    self.mode_status += 1;
                    self.queue_reply(&[hdr], 1);
                } else {
                    self.poll_response();
                }
            }
            FUNC_BITE => {
                self.bite += 1;
                self.bite_response();
            }
            FUNC_RESET_SPL => self.resets += 1,
            _ => self.unknown += 1,
        }
        if self.xfer_active && self.xfer_left == 0 {
            self.xfer_active = false;
        }
    }

    pub fn deumodel_service(&mut self, svc: Svc, bus_id: i32, in_word: u32) -> SvcOut {
        let mut out = SvcOut::default();
        if getenv("YAGPC_DEUTRACE").is_some() && !self.traced_first {
            self.traced_first = true;
            elog!("deu: first service call, svc={} bus={bus_id}\n", svc_num(svc));
        }
        // Every call, whatever bus: if the machine is doing bus I/O at
        // all, this says so and says where.
        if bus_id >= 0 && bus_id < 32 {
            self.calls_by_bus[bus_id as usize] += 1;
        }
        self.calls_total += 1;
        if self.calls_total % 5000 == 0 && getenv("YAGPC_DEUTRACE").is_some() {
            let mut line = format!("deu: {} service calls; by bus:", self.calls_total);
            for i in 0..32 {
                if self.calls_by_bus[i] != 0 {
                    line.push_str(&format!(" {i}={}", self.calls_by_bus[i]));
                }
            }
            elog!("{line}\n");
        }
        if bus_id != self.bus_id {
            // Another bus: nothing is listening, which is the truth.
            match svc {
                Svc::XmitCmd | Svc::XmitWord => out.ok = true,
                Svc::RecvPoll => out.available = false,
                Svc::RecvWord => {
                    out.available = false;
                    out.word = 0;
                }
            }
            return out;
        }
        match svc {
            Svc::XmitCmd => {
                self.command(in_word & 0x00ff_ffff);
                out.ok = true;
            }
            Svc::XmitWord => {
                self.words_in += 1;
                if self.xfer_active && self.xfer_count < XFER_MAX {
                    self.xfer_words[self.xfer_count] = in_word as u16;
                    self.xfer_count += 1;
                    if self.xfer_count >= self.xfer_left {
                        self.complete_fill();
                    }
                }
                out.ok = true;
            }
            Svc::RecvPoll => {
                out.available = self.reply_count > 0;
            }
            Svc::RecvWord => {
                if self.reply_count > 0 {
                    out.available = true;
                    out.word = self.reply[self.reply_head] as u32;
                    self.reply_head += 1;
                    self.reply_count -= 1;
                } else {
                    out.available = false;
                    out.word = 0;
                }
            }
        }
        out
    }

    pub fn deumodel_service_as(
        &mut self,
        gpc_id: i32,
        svc: Svc,
        bus_id: i32,
        in_word: u32,
    ) -> SvcOut {
        let g = if (1..=5).contains(&gpc_id) { gpc_id } else { 0 };
        if g != 0 && bus_id == self.bus_id {
            match svc {
                Svc::XmitCmd => {
                    // Only a transmitter-enabled computer commands; its
                    // word supersedes what listeners had, and each waits
                    // on an echo of it.
                    self.commander = g;
                    self.echo_cmd = in_word & 0x00ff_ffff;
                    for r in 1..=5 {
                        self.echo_pending[r] = r != g as usize;
                        self.lcount[r] = 0;
                    }
                } // and on to the unit itself
                Svc::RecvPoll => {
                    if g != self.commander && self.commander != 0 {
                        return SvcOut {
                            available: self.echo_pending[g as usize] || self.lcount[g as usize] > 0,
                            ..Default::default()
                        };
                    }
                }
                Svc::RecvWord => {
                    if g != self.commander && self.commander != 0 {
                        if self.echo_pending[g as usize] {
                            self.echo_pending[g as usize] = false;
                            return SvcOut {
                                available: true,
                                word: self.echo_cmd | BUSWORD_CMD_SYNC,
                                ..Default::default()
                            };
                        } else if self.lcount[g as usize] > 0 {
                            let w = self.lreply[self.lhead[g as usize]];
                            self.lhead[g as usize] += 1;
                            self.lcount[g as usize] -= 1;
                            self.listener_words += 1;
                            return SvcOut {
                                available: true,
                                word: w as u32,
                                ..Default::default()
                            };
                        } else {
                            return SvcOut::default();
                        }
                    }
                }
                Svc::XmitWord => {}
            }
        }
        self.deumodel_service(svc, bus_id, in_word)
    }

    /// Mid-transfer: this unit is part way through handing a computer the
    /// words it asked for.
    pub fn deumodel_in_transfer(&self) -> bool {
        self.xfer_active && self.xfer_count < self.xfer_left
    }

    /// What the unit's memory actually holds: zeros, the fill patterns,
    /// and the count of distinct halfwords.
    fn image_stats(&self) -> (u32, u32, u32) {
        let mut seen = vec![false; 65536];
        let (mut z, mut f, mut n) = (0u32, 0u32, 0u32);
        for &v in &self.mem {
            if v == 0 {
                z += 1;
            } else if v == 0xc9fb || v == 0xc6c6 {
                f += 1;
            }
            if !seen[v as usize] {
                seen[v as usize] = true;
                n += 1;
            }
        }
        (z, f, n)
    }

    /// Text on a DEU is carried in its OWN character set inside a Format
    /// Control Word: "11aaaaaaabbbbbbb", two 7-bit glyphs drawn g1 then
    /// g2.  A halfword without those top two bits is geometry or control
    /// and prints as blanks, so the words that ARE text stand out.  From
    /// 0x20 up the DEU set coincides with ASCII; only the low codes need
    /// a table, and the few with no ASCII equivalent are approximated.
    /// (USA-003090 p.104; deuFCW.coffee.)
    fn render_word(w: u16) -> String {
        const LOW: [&str; 0x20] = [
            " ", "]", "[", "?", ".", ":", "V", ".", " ", "/", "Y", ">", "<", " ", "P", "S", "a",
            "b", "r", "w", "e", "O", "_", "-", "'", "<", "#", "o", "^", "v", ">", "<",
        ];
        if w & 0xc000 != 0xc000 {
            return "  ".to_string();
        }
        let mut s = String::new();
        for g in [((w >> 7) & 0x7f) as usize, (w & 0x7f) as usize] {
            if (0x20..0x7f).contains(&g) {
                s.push((g as u8) as char);
            } else {
                s.push_str(LOW[g & 0x1f]);
            }
        }
        s
    }

    /// THE REPORT.  Image statistics first (measured after every fill has
    /// been stored), then YAGPC_DEUDUMP's raw image and YAGPC_DEUIMAGE's
    /// runs as text, then the counters, then the listener line.
    pub fn deumodel_report(&self) {
        let (z, f, n) = self.image_stats();
        elog!("deu: image {z} zeros, {f} fill, {n} distinct of {DEU_MEMORY_WORDS} words\n");
        // YAGPC_DEUDUMP=<prefix>: the WHOLE image, raw big-endian, to
        // <prefix>-bus<n>.bin — rewritten on every report.
        if let Some(pfx) = getenv("YAGPC_DEUDUMP") {
            let path = format!("{pfx}-bus{}.bin", self.bus_id);
            let mut bytes = Vec::with_capacity(DEU_MEMORY_WORDS * 2);
            for &v in &self.mem {
                bytes.push((v >> 8) as u8);
                bytes.push((v & 0xff) as u8);
            }
            let _ = std::fs::write(path, bytes); // stock ignores fopen failure
        }
        if getenv("YAGPC_DEUIMAGE").is_some() {
            // The non-zero runs, with the DISPLAY LIST read as text beside
            // them.  Truncated to eight words and sixteen characters per
            // run — a legibility aid, the dump file is the record.
            let mut i = 0usize;
            while i < DEU_MEMORY_WORDS {
                if self.mem[i] == 0 {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j < DEU_MEMORY_WORDS && self.mem[j] != 0 {
                    j += 1;
                }
                let mut line = format!("  0x{i:04x}..0x{:04x} ({}):", j - 1, j - i);
                let mut k = i;
                while k < j && k < i + 8 {
                    line.push_str(&format!(" {:04x}", self.mem[k]));
                    k += 1;
                }
                line.push_str("  |");
                let mut k = i;
                while k < j && k < i + 16 {
                    line.push_str(&Deu::render_word(self.mem[k]));
                    k += 1;
                }
                line.push_str("|\n");
                elog!("{line}");
                i = j;
            }
        }
        elog!(
            "deu: {{\"commands\":{},\"fills\":{},\"timeFills\":{},\"displayFills\":{},\"formatFills\":{},\"medsXfers\":{},\"headerless\":{},\"polls\":{},\"bite\":{},\"dumps\":{},\"resets\":{},\"unknown\":{},\"wordsIn\":{},\"wordsOut\":{},\"abandoned\":{},\"modeStatus\":{},\"ipled\":{}}}\n",
            self.commands, self.fills, self.time_fills, self.display_fills,
            self.format_fills, self.meds_xfers, self.headerless, self.polls,
            self.bite, self.dumps, self.resets, self.unknown, self.words_in,
            self.words_out, self.abandoned, self.mode_status,
            if self.ipled { "true" } else { "false" }
        );
        if self.listener_words > 0 {
            elog!(
                "deu (bus {}): {} word(s) delivered to listening computers\n",
                self.bus_id, self.listener_words
            );
        }
    }
}

fn svc_num(svc: Svc) -> i32 {
    // yaGpcIntegration.h: GPC_SVC_XMIT_WORD=0, XMIT_CMD=1, RECV_WORD=2, RECV_POLL=3
    match svc {
        Svc::XmitWord => 0,
        Svc::XmitCmd => 1,
        Svc::RecvWord => 2,
        Svc::RecvPoll => 3,
    }
}
