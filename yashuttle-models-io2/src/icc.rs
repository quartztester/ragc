//! THE INTERCOMPUTER BUS WIRE — port of iccmodel.c INCLUDING the report
//! tier the sibling crate (yashuttle-models-io) deliberately left out:
//! the lag histograms, first-full / full-head-age observation, the
//! expiry observation counters, the ICCCMD/ICCMSG/ICCSEQ/ICCORDER/
//! ICCLAG/ICCEXPIRE stderr previews with their trace caps, and
//! `iccmodel_report`.  Queue, time gate, expiry and presence semantics
//! are verbatim; `iccmodel_dump`/`iccmodel_load` live in the sibling
//! crate and the ageharness tier and are not duplicated here (NOTES).

use crate::hostlog::elog;
use crate::{getenv, monotonic_seconds, scan_f64, scan_i_long, scan_u_hex16, Svc, SvcOut, BUSWORD_CMD_SYNC};

pub const ICC_BUS_FIRST: i32 = 1;
pub const ICC_BUS_LAST: i32 = 5;
pub fn icc_is_bus(b: i32) -> bool {
    (ICC_BUS_FIRST..=ICC_BUS_LAST).contains(&b)
}

const ICC_QUEUE: usize = 2048;

/// YAGPC_ICCTRACE_MAX override; default 20000, `0` or less means no
/// limit (stock `v > 0 ? v : LONG_MAX`).
const ICCTRACE_DEFAULT_MAX: i64 = 20000;

fn icctrace_max() -> i64 {
    // stock: env present -> strtol base 10, >0 ? v : LONG_MAX (an EMPTY
    // value parses 0 -> LONG_MAX, not the default).
    match getenv("YAGPC_ICCTRACE_MAX") {
        Some(e) => match scan_i_long(&e) {
            Some((v, _)) if v > 0 => v,
            _ => i64::MAX,
        },
        None => ICCTRACE_DEFAULT_MAX,
    }
}

const fn icc_tag(seq: u32, pos: u32) -> u32 {
    (seq << 10) | (pos & 0x3ff)
}
const fn icc_seq(tag: u32) -> u32 {
    tag >> 10
}
const fn icc_pos(tag: u32) -> u32 {
    tag & 0x3ff
}

#[derive(Clone)]
struct Q {
    w: Vec<u32>,
    tag: Vec<u32>,
    at: Vec<f64>,
    head: usize,
    count: usize,
    dropped: u64,
    last_tag: u32,
    have_last: bool,
}

impl Q {
    fn new() -> Q {
        Q {
            w: vec![0; ICC_QUEUE],
            tag: vec![0; ICC_QUEUE],
            at: vec![0.0; ICC_QUEUE],
            head: 0,
            count: 0,
            dropped: 0,
            last_tag: 0,
            have_last: false,
        }
    }
}

type M66 = [[u64; 6]; 6];
type F66 = [[f64; 6]; 6];

pub struct IccModel {
    q: Vec<Q>, // [bus 0-5][gpc 0-5], index 0 rows unused, like stock
    present: [bool; 6],
    bus_xmit: [u64; 6],
    bus_recv: [u64; 6],

    seq_now: [u32; 6],
    pos_now: [u32; 6],
    len_of: [[u32; 64]; 6],
    // YAGPC_ICCMSG message-buffer capture (the 124-word SSIP TFICC
    // buffer: length word 8, messages positions 74..123).
    msg_buf: [[u16; 64]; 6],
    msg_len: [u16; 6],
    msg_last: [[u16; 64]; 6],
    msg_last_len: [u16; 6],
    msg_shown: u32,
    msg_want: Vec<u16>, // YAGPC_ICCMSG header list; empty = change mode
    shared_us: [f64; 6],

    // Lag of every transfer per reader on the shared clock.
    sent_at: [[f64; 64]; 6],
    last_taken_sent_us: [f64; 6],
    last_taken_bus: [i32; 6],
    lag_n: M66,
    lag_hist: [[[u64; 8]; 6]; 6],
    lag_min: F66,
    lag_max: F66,
    lag_neg: M66,
    stale_at_cmd: M66,
    stale_words: M66,
    lag_shown: u32,
    expire_us: f64,
    expired: M66,
    first_full_us: F66,
    full_head_age_sum: F66,
    full_head_age_min: F66,
    full_head_age_max: F66,
    full_head_age_n: M66,
    expiry_runs: M66,
    expiry_skip_no_clock: M66,
    expiry_head_age_max: F66,
    unstamped: M66,
    expiry_blocked: M66,

    want_seq: [[u32; 64]; 6],
    have_want: [[bool; 64]; 6],
    cmd_as_data: M66, // incremented nowhere in stock; the report reads it
    skipped: M66,
    left_early: M66,
    seq_shown: u32,

    xmit_cmds: u64,
    xmit_words: u64,
    recv_words: u64,
    recv_polls: u64,
    recv_calls: u64,
    traced: u32,
}

impl IccModel {
    pub fn iccmodel_create() -> IccModel {
        let mut expire_us = 10000.0;
        if let Some(e) = getenv("YAGPC_ICC_EXPIRE_US") {
            if !e.is_empty() {
                expire_us = scan_f64(&e).map(|(v, _)| v).unwrap_or(0.0); // stock atof
            }
        }
        // YAGPC_ICCMSG=<hex>[,<hex>...]: wanted message headers.  Stock
        // parses this once per process on the first full transfer; the
        // knob never moves inside a run, so parsing at create is
        // identical (one process == one scenario == one fixture here).
        let mut msg_want: Vec<u16> = Vec::new();
        if let Some(e) = getenv("YAGPC_ICCMSG") {
            let mut p = e.as_str();
            while !p.is_empty() && msg_want.len() < 16 {
                match scan_u_hex16(p) {
                    Some((h, used)) => {
                        msg_want.push(h as u16);
                        p = &p[used..];
                        p = p.strip_prefix(',').unwrap_or("");
                    }
                    None => break,
                }
            }
        }
        elog!("icc: intercomputer buses {ICC_BUS_FIRST}-{ICC_BUS_LAST} wired between the computers, each commanding its own\n");
        IccModel {
            q: (0..36).map(|_| Q::new()).collect(),
            present: [false; 6],
            bus_xmit: [0; 6],
            bus_recv: [0; 6],
            seq_now: [0; 6],
            pos_now: [0; 6],
            len_of: [[0; 64]; 6],
            msg_buf: [[0; 64]; 6],
            msg_len: [0; 6],
            msg_last: [[0; 64]; 6],
            msg_last_len: [0; 6],
            msg_shown: 0,
            msg_want,
            shared_us: [-1.0; 6],
            sent_at: [[0.0; 64]; 6],
            last_taken_sent_us: [0.0; 6],
            last_taken_bus: [0; 6],
            lag_n: [[0; 6]; 6],
            lag_hist: [[[0; 8]; 6]; 6],
            lag_min: [[0.0; 6]; 6],
            lag_max: [[0.0; 6]; 6],
            lag_neg: [[0; 6]; 6],
            stale_at_cmd: [[0; 6]; 6],
            stale_words: [[0; 6]; 6],
            lag_shown: 0,
            expire_us,
            expired: [[0; 6]; 6],
            first_full_us: [[-1.0; 6]; 6],
            full_head_age_sum: [[0.0; 6]; 6],
            full_head_age_min: [[0.0; 6]; 6],
            full_head_age_max: [[0.0; 6]; 6],
            full_head_age_n: [[0; 6]; 6],
            expiry_runs: [[0; 6]; 6],
            expiry_skip_no_clock: [[0; 6]; 6],
            expiry_head_age_max: [[0.0; 6]; 6],
            unstamped: [[0; 6]; 6],
            expiry_blocked: [[0; 6]; 6],
            want_seq: [[0; 64]; 6],
            have_want: [[false; 64]; 6],
            cmd_as_data: [[0; 6]; 6],
            skipped: [[0; 6]; 6],
            left_early: [[0; 6]; 6],
            seq_shown: 0,
            xmit_cmds: 0,
            xmit_words: 0,
            recv_words: 0,
            recv_polls: 0,
            recv_calls: 0,
            traced: 0,
        }
    }

    pub fn iccmodel_note_shared_us(&mut self, gpc_id: i32, shared_us: f64) {
        if (1..=5).contains(&gpc_id) {
            self.shared_us[gpc_id as usize] = shared_us;
        }
    }

    fn idx(bus: i32, g: i32) -> usize {
        bus as usize * 6 + g as usize
    }

    /// YAGPC_ICC_TIMEGATE=0/off/no/false restores pre-#260 delivery.
    /// (Stock caches this once per process; the knob never moves inside
    /// one run, so reading it at the gate is identical.)
    fn timegate() -> bool {
        match getenv("YAGPC_ICC_TIMEGATE") {
            Some(e) => !(e == "0" || e == "off" || e == "no" || e == "false"),
            None => true,
        }
    }

    fn head_due(&self, bus: i32, gpc_id: i32) -> bool {
        let q = &self.q[Self::idx(bus, gpc_id)];
        if q.count == 0 {
            return false;
        }
        if !Self::timegate() {
            return true;
        }
        let at = q.at[q.head];
        let now = self.shared_us[gpc_id as usize];
        if at < 0.0 || now < 0.0 {
            return true; // no clock to judge by
        }
        at <= now
    }

    /// To everyone else ON THAT BUS: that is what a bus is.
    fn broadcast(&mut self, bus: i32, from: i32, word: u32, tag: u32) {
        for g in 1..=5i32 {
            if g == from || !self.present[g as usize] {
                continue;
            }
            let qi = Self::idx(bus, g);
            let stamp = self.shared_us[from as usize];
            {
                let q = &mut self.q[qi];
                // A FULL QUEUE DROPS ITS OLDEST WORD, NOT THE ARRIVING
                // ONE: the words standing in a full queue are the ones
                // nobody read; the arriving word is the live one (#193).
                if q.count >= ICC_QUEUE {
                    // WHEN did this queue first saturate, and HOW OLD
                    // was the head at that instant?  Report-only.
                    if self.first_full_us[bus as usize][g as usize] < 0.0
                        && stamp >= 0.0
                    {
                        self.first_full_us[bus as usize][g as usize] = stamp;
                    }
                    let h_at = q.at[q.head];
                    if h_at >= 0.0 && stamp >= 0.0 {
                        let age = stamp - h_at;
                        let b = bus as usize;
                        let gi = g as usize;
                        if self.full_head_age_n[b][gi] == 0 || age < self.full_head_age_min[b][gi]
                        {
                            self.full_head_age_min[b][gi] = age;
                        }
                        if self.full_head_age_n[b][gi] == 0 || age > self.full_head_age_max[b][gi]
                        {
                            self.full_head_age_max[b][gi] = age;
                        }
                        self.full_head_age_sum[b][gi] += age;
                        self.full_head_age_n[b][gi] += 1;
                    }
                    q.head = (q.head + 1) % ICC_QUEUE;
                    q.count -= 1;
                    q.dropped += 1;
                }
            }
            if stamp < 0.0 {
                self.unstamped[bus as usize][g as usize] += 1;
            }
            let at = (self.q[qi].head + self.q[qi].count) % ICC_QUEUE;
            self.q[qi].w[at] = word;
            self.q[qi].tag[at] = tag;
            self.q[qi].at[at] = stamp;
            self.q[qi].count += 1;
        }
    }

    /// Judge the word a receiver just took against the one before it.
    fn check_order(&mut self, bus: i32, rx: i32, tag: u32, word: u32) {
        let mut what: Option<&str> = None;
        let (seq, pos) = (icc_seq(tag), icc_pos(tag));
        if pos == 0 {
            // A command word is expected now; whether it is stored as
            // data is the receiving BCE's business.
        } else {
            let qi = Self::idx(bus, rx);
            if self.q[qi].have_last {
                let lseq = icc_seq(self.q[qi].last_tag);
                let lpos = icc_pos(self.q[qi].last_tag);
                if seq == lseq && pos != lpos + 1 {
                    self.skipped[bus as usize][rx as usize] += 1;
                    what = Some("skipped a position");
                } else if seq != lseq
                    && lpos != 0
                    && lpos < self.len_of[bus as usize][(lseq & 63) as usize]
                {
                    self.left_early[bus as usize][rx as usize] += 1;
                    what = Some("moved to a new transfer before finishing the last");
                }
            }
        }
        if what.is_some() && self.seq_shown < 60 && getenv("YAGPC_ICCSEQ").is_some() {
            self.seq_shown += 1;
            let qi = Self::idx(bus, rx);
            let (pl, pp) = (
                icc_seq(self.q[qi].last_tag),
                icc_pos(self.q[qi].last_tag),
            );
            elog!(
                "ICCSEQ t={:.6} bus={} rx=GPC{} {}: transfer {} pos {} (of {}) word={:06x}, previous transfer {} pos {}\n",
                monotonic_seconds(), bus, rx, what.unwrap(), seq, pos,
                self.len_of[bus as usize][(seq & 63) as usize], word & 0xffffff, pl, pp
            );
        }
        let qi = Self::idx(bus, rx);
        self.q[qi].last_tag = tag;
        self.q[qi].have_last = true;
    }

    pub fn iccmodel_service(
        &mut self,
        gpc_id: i32,
        svc: Svc,
        bus: i32,
        in_word: u32,
    ) -> SvcOut {
        let mut out = SvcOut::default();
        if !(1..=5).contains(&gpc_id) || !icc_is_bus(bus) {
            return out;
        }
        let (b, gi) = (bus as usize, gpc_id as usize);
        self.present[gi] = true;
        // A BUS HOLDS NOTHING: a word not taken within expireUs of being
        // sent is gone before a receive can see it.  Without a shared
        // clock there is no age to judge and nothing expires.
        if matches!(svc, Svc::RecvPoll | Svc::RecvWord) && self.expire_us > 0.0 {
            let now = self.shared_us[gi];
            if now < 0.0 {
                self.expiry_skip_no_clock[b][gi] += 1;
            } else {
                self.expiry_runs[b][gi] += 1;
                let qi = Self::idx(bus, gpc_id);
                if self.q[qi].count > 0 {
                    let h = self.q[qi].at[self.q[qi].head];
                    if h >= 0.0 {
                        let a = now - h;
                        if a > self.expiry_head_age_max[b][gi] {
                            self.expiry_head_age_max[b][gi] = a;
                        }
                    }
                }
                let expire = self.expire_us;
                let order = getenv("YAGPC_ICCORDER").is_some();
                let q = &mut self.q[qi];
                while q.count > 0 {
                    let at = q.at[q.head];
                    if at < 0.0 {
                        self.expiry_blocked[b][gi] += 1;
                        break; // an unstamped head blocks the expiry
                    }
                    if now - at <= expire {
                        break;
                    }
                    if order {
                        elog!("ICCEXPIRE reader=GPC{gpc_id} bus={bus} sent={at:.1} age={:.1} us tshared={now:.1}\n", now - at);
                    }
                    q.head = (q.head + 1) % ICC_QUEUE;
                    q.count -= 1;
                    self.expired[b][gi] += 1;
                }
            }
        }
        match svc {
            Svc::XmitCmd => {
                self.xmit_cmds += 1;
                if (self.traced as i64) < icctrace_max() && getenv("YAGPC_ICCTRACE").is_some() {
                    self.traced += 1;
                    elog!("ICCCMD t={:.1} gpc={gpc_id} bus={bus} cmd={in_word:08x}\n", monotonic_seconds());
                }
                self.bus_xmit[b] += 1;
                for g in 1..=5i32 {
                    let qi = Self::idx(bus, g);
                    if g == gpc_id
                        || self.q[qi].count == 0
                        || self.lag_n[b][g as usize] == 0
                    {
                        continue;
                    }
                    self.stale_at_cmd[b][g as usize] += 1;
                    self.stale_words[b][g as usize] += self.q[qi].count as u64;
                }
                self.seq_now[b] += 1;
                self.pos_now[b] = 0;
                self.len_of[b][(self.seq_now[b] & 63) as usize] = (in_word & 0x1ff) + 1;
                // The command word goes to the listeners marked command
                // sync (busword.h); the receiving BCE decides by its mode.
                let tag = icc_tag(self.seq_now[b], 0);
                self.broadcast(bus, gpc_id, (in_word & 0x00ff_ffff) | BUSWORD_CMD_SYNC, tag);
                out.ok = true;
            }
            Svc::XmitWord => {
                self.xmit_words += 1;
                self.pos_now[b] += 1;
                let seq = self.seq_now[b];
                let pos = self.pos_now[b];
                if pos == self.len_of[b][(seq & 63) as usize] {
                    self.sent_at[b][(seq & 63) as usize] = self.shared_us[gi];
                }
                let w16 = (in_word & 0xffff) as u16;
                if pos == 8 {
                    self.msg_len[b] = w16;
                }
                if (74..=123).contains(&pos) {
                    self.msg_buf[b][(pos - 74) as usize] = w16;
                }
                // End of a full SSIP buffer: YAGPC_ICCMSG reports the
                // MESSAGE part — only transfers carrying one of the
                // wanted headers, or every change of content when no
                // list is given (capped).
                if pos == 123 && getenv("YAGPC_ICCMSG").is_some() {
                    let n = if self.msg_len[b] > 50 { 50 } else { self.msg_len[b] };
                    let mut show = false;
                    if !self.msg_want.is_empty() {
                        'outer: for k in 0..n {
                            for w in &self.msg_want {
                                if self.msg_buf[b][k as usize] == *w {
                                    show = true;
                                    break 'outer;
                                }
                            }
                        }
                        if show {
                            self.want_seq[b][(seq & 63) as usize] = seq;
                            self.have_want[b][(seq & 63) as usize] = true;
                        }
                    } else if n != self.msg_last_len[b]
                        || self.msg_buf[b][..n as usize] != self.msg_last[b][..n as usize]
                    {
                        self.msg_last_len[b] = n;
                        self.msg_last[b] = self.msg_buf[b];
                        show = n > 0 && self.msg_shown < 400;
                    }
                    if show && self.msg_shown < 4000 {
                        self.msg_shown += 1;
                        let mut line = format!(
                            "ICCMSG t={:.6} tshared={:.1} bus={bus} from GPC{gpc_id} transfer {} len={}:",
                            monotonic_seconds(),
                            self.shared_us[gi], seq, self.msg_len[b]
                        );
                        for k in 0..n {
                            line.push_str(&format!(" {:04x}", self.msg_buf[b][k as usize]));
                        }
                        line.push('\n');
                        elog!("{line}");
                    }
                }
                let tag = icc_tag(seq, pos);
                self.broadcast(bus, gpc_id, in_word, tag);
                out.ok = true;
            }
            Svc::RecvPoll => {
                self.recv_polls += 1;
                out.available = self.head_due(bus, gpc_id);
            }
            Svc::RecvWord => {
                self.recv_calls += 1;
                if self.head_due(bus, gpc_id) {
                    out.available = true;
                    let qi = Self::idx(bus, gpc_id);
                    out.word = self.q[qi].w[self.q[qi].head];
                    let tg = self.q[qi].tag[self.q[qi].head];
                    self.check_order(bus, gpc_id, tg, out.word);
                    let (seq, pos) = (icc_seq(tg), icc_pos(tg));
                    // HOW LATE this reader finished the transfer.
                    if pos != 0 && pos == self.len_of[b][(seq & 63) as usize] {
                        let lag = self.shared_us[gi] - self.sent_at[b][(seq & 63) as usize];
                        const EDGE: [f64; 7] = [1e3, 10e3, 100e3, 150e3, 170e3, 330e3, 1e6];
                        let mut bk = 0usize;
                        while bk < 7 && lag >= EDGE[bk] {
                            bk += 1;
                        }
                        self.lag_hist[b][gi][bk] += 1;
                        if self.lag_n[b][gi] == 0 || lag < self.lag_min[b][gi] {
                            self.lag_min[b][gi] = lag;
                        }
                        if self.lag_n[b][gi] == 0 || lag > self.lag_max[b][gi] {
                            self.lag_max[b][gi] = lag;
                        }
                        self.lag_n[b][gi] += 1;
                        if lag < 0.0 {
                            self.lag_neg[b][gi] += 1;
                        }
                        if self.lag_shown < 60 && getenv("YAGPC_ICCLAG").is_some() {
                            self.lag_shown += 1;
                            let qi = Self::idx(bus, gpc_id);
                            elog!(
                                "ICCLAG bus={bus} rx=GPC{gpc_id} transfer={seq} sent={:.1} read={:.1} lag_us={:.1} queued_after={}\n",
                                self.sent_at[b][(seq & 63) as usize],
                                self.shared_us[gi], lag,
                                self.q[qi].count - 1
                            );
                        }
                    }
                    // OUT OF TIME ORDER?  Only at a transfer's command
                    // word, where processing of that message begins.
                    if pos == 0 && getenv("YAGPC_ICCORDER").is_some() {
                        let sent = self.sent_at[b][(seq & 63) as usize];
                        let prev_bus = self.last_taken_bus[gi];
                        let prev_sent = self.last_taken_sent_us[gi];
                        if prev_bus > 0
                            && prev_bus != bus
                            && sent > 0.0
                            && prev_sent > 0.0
                            && sent < prev_sent
                        {
                            elog!(
                                "ICCORDER reader=GPC{gpc_id} took bus={bus} sent={sent:.1} AFTER bus={prev_bus} sent={prev_sent:.1} (inverted by {:.1} us) tshared={:.1}\n",
                                prev_sent - sent, self.shared_us[gi]
                            );
                        }
                        self.last_taken_bus[gi] = bus;
                        self.last_taken_sent_us[gi] = sent;
                    }
                    // The receiver has taken the last word of a wanted
                    // transfer: it has the whole of it.
                    if pos == 123
                        && self.have_want[b][(seq & 63) as usize]
                        && self.want_seq[b][(seq & 63) as usize] == seq
                    {
                        self.have_want[b][(seq & 63) as usize] = false;
                        elog!("ICCMSG-READ t={:.6} tshared={:.1} bus={bus} transfer {seq} read in full by GPC{gpc_id}\n",
                            monotonic_seconds(), self.shared_us[gi]);
                    }
                    self.q[qi].head = (self.q[qi].head + 1) % ICC_QUEUE;
                    self.q[qi].count -= 1;
                    self.bus_recv[b] += 1;
                    self.recv_words += 1;
                }
            }
        }
        out
    }

    /// EVERYTHING THIS MODEL HOLDS FOR ONE COMPUTER TO READ, DISCARDED.
    pub fn iccmodel_clear_input(&mut self, gpc_id: i32) -> usize {
        if !(1..=5).contains(&gpc_id) {
            return 0;
        }
        let mut n = 0;
        for bus in ICC_BUS_FIRST..=ICC_BUS_LAST {
            let q = &mut self.q[Self::idx(bus, gpc_id)];
            n += q.count;
            q.head = 0;
            q.count = 0;
            q.have_last = false;
        }
        n
    }

    /// THE END-OF-RUN REPORT.  Cumulative counters only — no host clock,
    /// every byte goldened.
    pub fn iccmodel_report(&self) {
        let mut dropped = 0u64;
        let mut pending = 0u64;
        for bus in ICC_BUS_FIRST..=ICC_BUS_LAST {
            for g in 1..=5usize {
                let q = &self.q[Self::idx(bus, g as i32)];
                dropped += q.dropped;
                pending += q.count as u64;
            }
        }
        elog!(
            "icc: {{\"xmitCmds\":{},\"xmitWords\":{},\"recvPolls\":{},\"recvCalls\":{},\"recvWords\":{},\"pending\":{},\"dropped\":{}}}\n",
            self.xmit_cmds, self.xmit_words, self.recv_polls, self.recv_calls,
            self.recv_words, pending, dropped
        );
        // PER BUS, because "the ICC works" is not one question but five.
        for bus in ICC_BUS_FIRST..=ICC_BUS_LAST {
            let mut pend = 0u64;
            let mut drop = 0u64;
            for g in 1..=5usize {
                let q = &self.q[Self::idx(bus, g as i32)];
                pend += q.count as u64;
                drop += q.dropped;
            }
            if self.bus_xmit[bus as usize] == 0
                && self.bus_recv[bus as usize] == 0
                && pend == 0
            {
                continue;
            }
            elog!(
                "icc: bus {bus} (GPC{bus}'s): {} commands out, {} words read, {pend} pending, {drop} dropped\n",
                self.bus_xmit[bus as usize], self.bus_recv[bus as usize]
            );
            for g in 1..=5usize {
                if self.lag_n[bus as usize][g] == 0 {
                    continue;
                }
                let h = &self.lag_hist[bus as usize][g];
                elog!(
                    "icc: bus {bus} read by GPC{g}: {} transfers ({} read before they were sent), lag us min {:.0} max {:.0}, hist [<1ms {}, <10ms {}, <100ms {}, <150ms {}, <170ms {}, <330ms {}, <1s {}, >=1s {}]; {} new commands found older words still queued ({} words)\n",
                    self.lag_n[bus as usize][g], self.lag_neg[bus as usize][g],
                    self.lag_min[bus as usize][g], self.lag_max[bus as usize][g],
                    h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7],
                    self.stale_at_cmd[bus as usize][g], self.stale_words[bus as usize][g]
                );
                if self.first_full_us[bus as usize][g] >= 0.0 {
                    elog!(
                        "icc: bus {bus} read by GPC{g}: queue FIRST FULL at shared t={:.6} s -- compare against when that computer was voted out\n",
                        self.first_full_us[bus as usize][g] / 1e6
                    );
                }
                if self.full_head_age_n[bus as usize][g] > 0 {
                    elog!(
                        "icc: bus {bus} read by GPC{g}: with the queue FULL the head word's age was min {:.1}, mean {:.1}, max {:.1} us over {} drop(s) -- the expiry is {:.0} us\n",
                        self.full_head_age_min[bus as usize][g],
                        self.full_head_age_sum[bus as usize][g]
                            / self.full_head_age_n[bus as usize][g] as f64,
                        self.full_head_age_max[bus as usize][g],
                        self.full_head_age_n[bus as usize][g],
                        self.expire_us
                    );
                }
                if self.expiry_runs[bus as usize][g] > 0
                    || self.expiry_skip_no_clock[bus as usize][g] > 0
                {
                    elog!(
                        "icc: bus {bus} read by GPC{g}: the expiry ran {} time(s), was skipped for want of a reader clock {} time(s), and the oldest head it ever saw was {:.1} us\n",
                        self.expiry_runs[bus as usize][g],
                        self.expiry_skip_no_clock[bus as usize][g],
                        self.expiry_head_age_max[bus as usize][g]
                    );
                }
                if self.unstamped[bus as usize][g] > 0 || self.expiry_blocked[bus as usize][g] > 0 {
                    elog!(
                        "icc: bus {bus} read by GPC{g}: {} word(s) queued before their sender had a shared time, and the expiry stopped at such a word {} time(s)\n",
                        self.unstamped[bus as usize][g], self.expiry_blocked[bus as usize][g]
                    );
                }
                if self.expired[bus as usize][g] > 0 {
                    elog!(
                        "icc: bus {bus} read by GPC{g}: {} word(s) expired unread (not taken within {:.0} us of being sent)\n",
                        self.expired[bus as usize][g], self.expire_us
                    );
                }
            }
            for g in 1..=5usize {
                if self.cmd_as_data[bus as usize][g] == 0
                    && self.skipped[bus as usize][g] == 0
                    && self.left_early[bus as usize][g] == 0
                {
                    continue;
                }
                elog!(
                    "icc: bus {bus} read by GPC{g}: {} command word(s) taken as data, {} position(s) skipped, {} transfer(s) left before finishing\n",
                    self.cmd_as_data[bus as usize][g], self.skipped[bus as usize][g],
                    self.left_early[bus as usize][g]
                );
            }
        }
    }
}
