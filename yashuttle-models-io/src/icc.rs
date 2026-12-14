//! THE INTERCOMPUTER BUS WIRE — port of iccmodel.c.
//! Buses 1-5, one per computer: a word one computer transmits is
//! delivered to every OTHER present computer's per-(bus,receiver) queue.
//! A full queue drops its OLDEST word (a wire holds nothing; ledger
//! #193).  Words older than `expireUs` on the shared clock expire at the
//! read end; the time gate hides a word until the reader's clock reaches
//! the instant it was sent (#260).
//!
//! Stock carries a large instrumentation payload (lag histograms, first-
//! full timestamps, head-age sums, trace caps) that feeds only the
//! end-of-run stderr report; none of it is observable through the model
//! API and none is ported (see NOTES).  Everything the queues, the dump,
//! and the receive path can act on IS ported.

use crate::{getenv, scan_f64, Svc, SvcOut, BUSWORD_CMD_SYNC};

pub const ICC_BUS_FIRST: i32 = 1;
pub const ICC_BUS_LAST: i32 = 5;
pub fn icc_is_bus(b: i32) -> bool {
    (ICC_BUS_FIRST..=ICC_BUS_LAST).contains(&b)
}

const ICC_QUEUE: usize = 2048;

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

pub struct IccModel {
    q: Vec<Q>, // [bus 0-5][gpc 0-5], index 0 rows unused, like stock
    present: [bool; 6],
    shared_us: [f64; 6],
    expire_us: f64,
    seq_now: [u32; 6],
    pos_now: [u32; 6],
    len_of: [[u32; 64]; 6],
    sent_at: [[f64; 64]; 6],
    want_seq: [[u32; 64]; 6],
    have_want: [[bool; 64]; 6],
}

impl IccModel {
    pub fn iccmodel_create() -> IccModel {
        let mut expire_us = 10000.0;
        if let Some(e) = getenv("YAGPC_ICC_EXPIRE_US") {
            if !e.is_empty() {
                expire_us = scan_f64(&e).map(|(v, _)| v).unwrap_or(0.0); // stock atof
            }
        }
        IccModel {
            q: (0..36).map(|_| Q::new()).collect(),
            present: [false; 6],
            shared_us: [-1.0; 6],
            expire_us,
            seq_now: [0; 6],
            pos_now: [0; 6],
            len_of: [[0; 64]; 6],
            sent_at: [[0.0; 64]; 6],
            want_seq: [[0; 64]; 6],
            have_want: [[false; 64]; 6],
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
            Some(e) => {
                !(e == "0" || e == "off" || e == "no" || e == "false")
            }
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
            {
                let q = &mut self.q[qi];
                // A FULL QUEUE DROPS ITS OLDEST WORD, NOT THE ARRIVING
                // ONE: the words standing in a full queue are the ones
                // nobody read; the arriving word is the live one (#193).
                if q.count >= ICC_QUEUE {
                    q.head = (q.head + 1) % ICC_QUEUE;
                    q.count -= 1;
                    q.dropped += 1;
                }
            }
            let at = (self.q[qi].head + self.q[qi].count) % ICC_QUEUE;
            let stamp = self.shared_us[from as usize];
            self.q[qi].w[at] = word;
            self.q[qi].tag[at] = tag;
            self.q[qi].at[at] = stamp;
            self.q[qi].count += 1;
        }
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
        self.present[gpc_id as usize] = true;
        // A BUS HOLDS NOTHING: a word not taken within expireUs of being
        // sent is gone before a receive can see it.  Without a shared
        // clock there is no age to judge and nothing expires.
        if matches!(svc, Svc::RecvPoll | Svc::RecvWord)
            && self.expire_us > 0.0
            && self.shared_us[gpc_id as usize] >= 0.0
        {
            let qi = Self::idx(bus, gpc_id);
            let now = self.shared_us[gpc_id as usize];
            let expire = self.expire_us;
            let q = &mut self.q[qi];
            while q.count > 0 {
                let at = q.at[q.head];
                if at < 0.0 {
                    break; // an unstamped head blocks the expiry
                }
                if now - at <= expire {
                    break;
                }
                q.head = (q.head + 1) % ICC_QUEUE;
                q.count -= 1;
            }
        }
        match svc {
            Svc::XmitCmd => {
                self.seq_now[bus as usize] += 1;
                self.pos_now[bus as usize] = 0;
                self.len_of[bus as usize][(self.seq_now[bus as usize] & 63) as usize] =
                    (in_word & 0x1ff) + 1;
                // The command word goes to the listeners marked command
                // sync (busword.h); the receiving BCE decides by its mode.
                let tag = icc_tag(self.seq_now[bus as usize], 0);
                self.broadcast(bus, gpc_id, (in_word & 0x00ff_ffff) | BUSWORD_CMD_SYNC, tag);
                out.ok = true;
            }
            Svc::XmitWord => {
                self.pos_now[bus as usize] += 1;
                let seq = self.seq_now[bus as usize];
                let pos = self.pos_now[bus as usize];
                if pos == self.len_of[bus as usize][(seq & 63) as usize] {
                    self.sent_at[bus as usize][(seq & 63) as usize] =
                        self.shared_us[gpc_id as usize];
                }
                let tag = icc_tag(seq, pos);
                self.broadcast(bus, gpc_id, in_word, tag);
                out.ok = true;
            }
            Svc::RecvPoll => {
                out.available = self.head_due(bus, gpc_id);
            }
            Svc::RecvWord => {
                if self.head_due(bus, gpc_id) {
                    out.available = true;
                    let qi = Self::idx(bus, gpc_id);
                    out.word = self.q[qi].w[self.q[qi].head];
                    let tg = self.q[qi].tag[self.q[qi].head];
                    // Order judgment against the previous word: the
                    // skipped/leftEarly verdicts counted nothing but the
                    // report; the state is the last tag itself.
                    self.q[qi].last_tag = tg;
                    self.q[qi].have_last = true;
                    // The receiver has taken the last word of a wanted
                    // transfer: it has the whole of it.
                    if icc_pos(tg) == 123
                        && self.have_want[bus as usize][(icc_seq(tg) & 63) as usize]
                        && self.want_seq[bus as usize][(icc_seq(tg) & 63) as usize] == icc_seq(tg)
                    {
                        self.have_want[bus as usize][(icc_seq(tg) & 63) as usize] = false;
                    }
                    self.q[qi].head = (self.q[qi].head + 1) % ICC_QUEUE;
                    self.q[qi].count -= 1;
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

    /// THE WIRE, CAPTURED (byte-identical to the stock JSON; the capture
    /// READER belongs to the ageharness tier and is not ported here —
    /// see NOTES).  Times are written relative to `now_us`.
    pub fn iccmodel_dump(&self, now_us: f64, present: u32) -> String {
        let mut s = String::new();
        s.push_str("{\n  \"buses\": [\n");
        for b in ICC_BUS_FIRST..=ICC_BUS_LAST {
            if b != ICC_BUS_FIRST {
                s.push_str(",\n");
            }
            s.push_str(&format!("    {{\n      \"bus\": {b},\n"));
            s.push_str(&format!(
                "      \"seqNow\": {},\n      \"posNow\": {},\n",
                self.seq_now[b as usize], self.pos_now[b as usize]
            ));
            let join = |vals: &[u32]| -> String {
                vals.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            s.push_str(&format!("      \"lenOf\": [{}],\n", join(&self.len_of[b as usize])));
            s.push_str(&format!("      \"wantSeq\": [{}],\n", join(&self.want_seq[b as usize])));
            let hw = (0..64)
                .map(|k| if self.have_want[b as usize][k] { "1" } else { "0" })
                .collect::<Vec<_>>()
                .join(",");
            s.push_str(&format!("      \"haveWant\": [{hw}],\n"));
            let sent = (0..64)
                .map(|k| {
                    let v = self.sent_at[b as usize][k];
                    format!("{:.3}", if v > 0.0 { v - now_us } else { 0.0 })
                })
                .collect::<Vec<_>>()
                .join(",");
            s.push_str(&format!("      \"sentAt\": [{sent}],\n"));
            s.push_str("      \"queues\": [\n");
            let mut qs: Vec<String> = Vec::new();
            for g in 1..=5u32 {
                // ONLY WHAT IS THERE; a machine not in this vehicle never
                // drains, and is not part of this capture.
                if present != 0 && (present & (1 << g)) == 0 {
                    continue;
                }
                let q = &self.q[Self::idx(b, g as i32)];
                if q.count == 0 && !q.have_last {
                    continue;
                }
                let mut words = String::new();
                for i in 0..q.count {
                    let k = (q.head + i) % ICC_QUEUE;
                    let at = q.at[k];
                    if i > 0 {
                        words.push(',');
                    }
                    words.push_str(&format!(
                        "[{},{},{:.3}]",
                        q.w[k],
                        q.tag[k],
                        if at >= 0.0 { at - now_us } else { -1.0 }
                    ));
                }
                qs.push(format!(
                    "        {{\"gpc\": {}, \"lastTag\": {}, \"haveLast\": {}, \"words\": [{}]}}",
                    g,
                    q.last_tag,
                    if q.have_last { 1 } else { 0 },
                    words
                ));
            }
            s.push_str(&qs.join(",\n"));
            s.push_str("\n      ]\n    }");
        }
        s.push_str("\n  ]\n}\n");
        s
    }
}
