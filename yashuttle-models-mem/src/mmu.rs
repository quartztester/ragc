//! Rust port of yaGPC2 `mmumodel.c` — the in-process MMU-2F mass memory
//! (ragc #48 row 13, batch sw-150).
//!
//! Conventions (see NOTES): one instance owns all state; stock's
//! process-global env caches become per-model caches (one model per
//! stream, so the first-use caching coincides); single-threaded, so the
//! port needs no locks.  `mmumodel_publish_ready`/`set_discretes` are NOT
//! ported: they drive the Discretes register and `yagpc_monotonic_seconds`
//! (wall clock), no fixture or headless probe caller exists for them, and
//! the reachability argument is in NOTES.  Volume loading is the plain-
//! file branch of stock's `load_volume`; encrypted archives ride
//! volsource/7z, out of this deterministic tier.

use crate::json;

const TRACKS: i32 = 8;
const SUBFILES: i32 = 8;
const BLOCKS_PER_SUBFILE: i32 = 32;
const HALFWORDS_PER_BLOCK: usize = 512;
const BLOCKS_PER_TRACK: i32 = SUBFILES * BLOCKS_PER_SUBFILE; // 256
const BLOCKS_TOTAL: usize = (SUBFILES * TRACKS * SUBFILES * BLOCKS_PER_SUBFILE) as usize;
const IUA: u32 = 11;
const QUEUE_HW: usize = 256 * HALFWORDS_PER_BLOCK;

const STAT_A_WRITE_PROTECT: u16 = 0x1000;
const STAT_A_INVALID_COMMAND: u16 = 0x0800;
const STAT_B_EOF_BLOCK_COUNT: u16 = 0x2000;
const STAT_B_NOT_READY: u16 = 0x8000;

const BUS_WORD_US: f64 = 33.0;
const SLOT_UNPACED: u32 = 0xffff_ffff;

pub const CMD_SYNC: u32 = 0x8000_0000; // busword.h YAGPC_BUSWORD_CMD_SYNC

const OP_POSITION: u32 = 0x0;
const OP_BITE_STATUS: u32 = 0x1;
const OP_POSITION_REQ: u32 = 0x2;
const OP_EXTENDED_BLOCK: u32 = 0x3;
const OP_WRITE: u32 = 0x8;
const OP_READ: u32 = 0x9;
const OP_WRITE_ENABLE: u32 = 0xA;

pub const XMIT_WORD: u8 = 0;
pub const XMIT_CMD: u8 = 1;
pub const RECV_WORD: u8 = 2;
pub const RECV_POLL: u8 = 3;

use crate::mtu::Out;

fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}
fn c_atoi(s: &str) -> i32 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut end = 0usize;
    if !b.is_empty() && (b[0] == b'+' || b[0] == b'-') {
        end = 1;
    }
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    t[..end].parse::<i32>().unwrap_or(0)
}

#[derive(Default)]
struct EnvCache {
    gtg_iua: Option<u32>,
    gtg_on: Option<bool>,
    block_gap: Option<u32>,
    read_lat: Option<u32>,
}

impl EnvCache {
    /// YAGPC_GTG_IUA, default and clamp-back to 5.
    fn gtg_iua(&mut self) -> u32 {
        if self.gtg_iua.is_none() {
            let e = getenv("YAGPC_GTG_IUA").unwrap_or_default();
            let mut v = if e.is_empty() { 5 } else { c_atoi(&e) };
            if !(0..=31).contains(&v) {
                v = 5;
            }
            self.gtg_iua = Some(v as u32);
        }
        self.gtg_iua.unwrap()
    }
    fn gtg_on(&mut self) -> bool {
        *self.gtg_on.get_or_insert_with(|| match getenv("YAGPC_GTG") {
            Some(e) => !e.starts_with('0'),
            None => true,
        })
    }
    /// YAGPC_MMU_BLOCK_GAP, word times, default 256.
    fn block_gap(&mut self) -> u32 {
        if self.block_gap.is_none() {
            let mut v: i64 = 256;
            if let Some(e) = getenv("YAGPC_MMU_BLOCK_GAP") {
                if !e.is_empty() {
                    if let Ok(n) = e.trim().parse::<i64>() {
                        if (0..100_000).contains(&n) {
                            v = n;
                        }
                    }
                }
            }
            self.block_gap = Some(v as u32);
        }
        self.block_gap.unwrap()
    }
    /// YAGPC_MMU_READ_LATENCY_US in whole word times, default 31.
    fn read_latency(&mut self) -> u32 {
        if self.read_lat.is_none() {
            let mut v: u32 = 31;
            if let Some(e) = getenv("YAGPC_MMU_READ_LATENCY_US") {
                if !e.is_empty() {
                    if let Some(us) = crate::json_atof(&e) {
                        if (0.0..1e7).contains(&us) {
                            v = ((us + BUS_WORD_US - 1.0) / BUS_WORD_US) as u32;
                        }
                    }
                }
            }
            self.read_lat = Some(v);
        }
        self.read_lat.unwrap()
    }
}

#[derive(Default)]
struct Tap {
    w: Option<Vec<u32>>, // None until this computer is seen on the bus
    due: Vec<f64>,
    paced: Vec<u8>,
    head: usize,
    count: usize,
}

pub struct MmuModel {
    unit: i32,
    bus_id: i32,
    verbose: bool,

    blocks: Vec<Option<Vec<u16>>>,
    dirty: Vec<bool>,
    write_protect: bool,

    track: i32,
    file: i32,
    subfile: i32,
    bof: i32,
    eof: i32,
    status_a: u16,
    status_b: u16,
    write_enabled_track: i32,
    extended_count: i32,

    write_active: bool,
    write_first: i32,
    write_done: i32,
    write_total: i32,
    write_n: i32,
    write_start: [i32; 4],
    write_buf: [u16; HALFWORDS_PER_BLOCK],

    queue: Vec<u16>,
    slot: Vec<u32>,
    queue_head: usize,
    queue_count: usize,

    clock_us: Option<f64>,
    burst_start_us: f64,
    next_slot: u32,
    burst_primed: bool,

    stats: Stats,

    tap: [Tap; 6],
    owner: i32,
    gtg: bool,
    gtg_words: i64,
    owner_offset_us: f64,
    reply_wire_us: f64,
    have_offset: bool,
    listener_words: i64,
    listener_lost: i64,

    env: EnvCache,
    pub stderr_lines: Vec<String>,
}

#[derive(Default, Clone, Copy)]
struct Stats {
    commands: i64,
    blocks_read: i64,
    blocks_written: i64,
    words_out: i64,
    words_in: i64,
    words_taken: i64,
    words_lost: i64,
}

impl MmuModel {
    /// Stock `mmumodel_create`: Err carries the stderr line stock printed
    /// before returning NULL (the driver logs it and prints OPEN NULL).
    pub fn create(unit: i32, volume_path: Option<&str>) -> Result<Box<MmuModel>, String> {
        if unit != 1 && unit != 2 {
            return Err("mmu: unit must be 1 or 2\n".to_string());
        }
        let mut m = Box::new(MmuModel {
            unit,
            bus_id: if unit == 1 { 18 } else { 19 },
            verbose: getenv("YAGPC_MMUTRACE").is_some(),
            blocks: vec![None; BLOCKS_TOTAL],
            dirty: vec![false; BLOCKS_TOTAL],
            write_protect: false,
            track: 0,
            file: 0,
            subfile: 0,
            bof: 1,
            eof: 0,
            status_a: 0,
            status_b: 0,
            write_enabled_track: -1,
            extended_count: -1,
            write_active: false,
            write_first: 0,
            write_done: 0,
            write_total: 0,
            write_n: 0,
            write_start: [0; 4],
            write_buf: [0; HALFWORDS_PER_BLOCK],
            queue: vec![0; QUEUE_HW],
            slot: vec![0; QUEUE_HW],
            queue_head: 0,
            queue_count: 0,
            clock_us: None,
            burst_start_us: 0.0,
            next_slot: 0,
            burst_primed: false,
            stats: Stats::default(),
            tap: Default::default(),
            owner: 0,
            gtg: false,
            gtg_words: 0,
            owner_offset_us: 0.0,
            reply_wire_us: -1.0,
            have_offset: false,
            listener_words: 0,
            listener_lost: 0,
            env: EnvCache::default(),
            stderr_lines: Vec::new(),
        });
        match volume_path {
            Some(p) if !p.is_empty() => {
                if let Err(msg) = m.load_volume(p) {
                    return Err(msg);
                }
            }
            _ => {
                let line = format!("mmu{}: blank tape\n", m.unit);
                m.stderr_lines.push(line);
            }
        }
        Ok(m)
    }

    pub fn set_clock(&mut self, v: Option<f64>) {
        self.clock_us = v;
    }
    pub fn bus(&self) -> i32 {
        self.bus_id
    }
    pub fn in_transfer(&self) -> bool {
        self.queue_count > self.queue_head
    }

    fn e(&mut self, s: String) {
        self.stderr_lines.push(s);
    }
    fn now(&self) -> f64 {
        self.clock_us.unwrap_or(0.0)
    }
    fn mm_log(&mut self, msg: String) {
        if !self.verbose {
            return;
        }
        // Timestamped: every question about this unit is a WHEN question.
        self.e(format!("mmu{}: {}  t={:.1}\n", self.unit, msg, self.now()));
    }
    fn fault(&mut self, reg: char, bit: u16, why: &str) {
        if reg == 'A' {
            self.status_a |= bit;
        } else {
            self.status_b |= bit;
        }
        self.mm_log(format!("fault {} 0x{:04x}: {}", reg, bit, why));
    }

    fn block_index(&self, track: i32, file: i32, subfile: i32, block: i32) -> usize {
        ((((file & 7) * TRACKS + (track & 7)) * SUBFILES + (subfile & 7))
            * BLOCKS_PER_SUBFILE
            + (block & 0x1f)) as usize
    }

    fn pack_position(&self) -> u16 {
        let mut w = (((self.track & 7) << 11)
            | ((self.file & 7) << 8)
            | ((self.subfile & 7) << 5)) as u16;
        if self.bof != 0 {
            w |= 0x0010;
        }
        if self.eof != 0 {
            w |= 0x0008;
        }
        w
    }

    fn transfer_blocks(&mut self, cmd_count: i32) -> i32 {
        let n = (if self.extended_count >= 0 {
            self.extended_count
        } else {
            cmd_count
        }) + 1;
        self.extended_count = -1;
        n
    }

    fn position_after(&mut self, start_track: i32, start_file: i32, start_subfile: i32, start_block: i32, n: i32) {
        let end_idx = self.block_index(start_track, start_file, start_subfile, start_block) as i32
            + n - 1;
        let end_subfile = (end_idx / BLOCKS_PER_SUBFILE) % SUBFILES;
        let subfile = end_subfile + 1;
        self.track = start_track;
        // file is wherever the transport was last positioned; a transfer
        // command carries no file.
        self.subfile = if subfile >= SUBFILES { 0 } else { subfile };
        self.bof = 0;
        self.eof = if subfile >= SUBFILES { 1 } else { 0 };
    }

    /* ---- listener taps ---- */
    fn tap_push(&mut self, r: usize, w: u32, due: f64, paced: bool) {
        let t = &mut self.tap[r];
        if t.w.is_none() {
            return;
        }
        if t.head > 0 && t.count + 1 > QUEUE_HW {
            let keep = t.count - t.head;
            if let Some(v) = t.w.as_mut() {
                v.copy_within(t.head..t.head + keep, 0);
            }
            t.due.copy_within(t.head..t.head + keep, 0);
            t.paced.copy_within(t.head..t.head + keep, 0);
            t.count = keep;
            t.head = 0;
        }
        if t.count >= QUEUE_HW {
            self.listener_lost += 1;
            return;
        }
        if let Some(v) = t.w.as_mut() {
            if t.count == v.len() {
                v.push(w);
            } else {
                v[t.count] = w;
            }
        }
        let duev = if t.count == t.due.len() { Some(due) } else { { t.due[t.count] = due; None } };
        if let Some(d) = duev {
            t.due.push(d);
        }
        let pv = if t.count == t.paced.len() { Some(paced as u8) } else { { t.paced[t.count] = paced as u8; None } };
        if let Some(p) = pv {
            t.paced.push(p);
        }
        t.count += 1;
    }

    /// A new command ends a stream: streamed words not yet on the wire
    /// never will be; due words and replies stay in wire order.
    fn tap_end_stream(&mut self, r: usize, now_shared: f64) {
        let t = &mut self.tap[r];
        if t.w.is_none() {
            return;
        }
        let mut j = t.head;
        let (w, due, paced) = (t.w.as_mut().unwrap(), &mut t.due, &mut t.paced);
        let mut lost = 0i64;
        for i in t.head..t.count {
            if paced[i] != 0 && due[i] > now_shared {
                lost += 1;
                continue;
            }
            w[j] = w[i];
            due[j] = due[i];
            paced[j] = paced[i];
            j += 1;
        }
        t.count = j;
        self.listener_lost += lost;
    }

    fn tap_word(&mut self, r: usize, now_shared: f64) -> Option<u32> {
        let gap = self.env.block_gap() as f64 * BUS_WORD_US;
        let t = &mut self.tap[r];
        if t.w.is_none() {
            return None;
        }
        let mut lost = 0i64;
        let mut out = None;
        loop {
            if t.head >= t.count {
                break;
            }
            let d = t.due[t.head];
            if d < 0.0 {
                break;
            }
            if now_shared < d {
                return None;
            }
            if now_shared <= d + gap {
                break;
            }
            t.head += 1;
            lost += 1;
        }
        self.listener_lost += lost;
        if t.head >= t.count {
            t.head = 0;
            t.count = 0;
            return None;
        }
        if let Some(w) = &t.w {
            out = Some(w[t.head]);
        }
        out
    }

    /* ---- commander's queue ---- */
    fn queue_words_paced(&mut self, w: &[u16], paced: bool) {
        let n = w.len();
        if self.queue_head > 0 && self.queue_count + n > QUEUE_HW {
            let keep = self.queue_count - self.queue_head;
            self.queue.copy_within(self.queue_head..self.queue_head + keep, 0);
            self.slot.copy_within(self.queue_head..self.queue_head + keep, 0);
            self.queue_count = keep;
            self.queue_head = 0;
        }
        if self.queue_count + n > QUEUE_HW {
            self.e(format!(
                "mmu{}: reply queue full, dropping {} words\n",
                self.unit, n
            ));
            return;
        }
        // An idle bus starts the clock again.
        if self.queue_head >= self.queue_count && !self.burst_primed {
            self.burst_start_us = self.now();
            self.next_slot = 0;
        }
        self.burst_primed = false;
        for i in 0..n {
            self.slot[self.queue_count + i] = if paced {
                let s = self.next_slot;
                self.next_slot += 1;
                s
            } else {
                SLOT_UNPACED
            };
        }
        self.queue[self.queue_count..self.queue_count + n].copy_from_slice(w);
        let first = self.queue_count;
        self.queue_count += n;
        self.stats.words_out += n as i64;
        if self.owner >= 1 && self.have_offset {
            let now_shared = self.now() + self.owner_offset_us;
            for i in 0..n {
                let sl = self.slot[first + i];
                let word_paced = sl != SLOT_UNPACED;
                let due;
                if !word_paced {
                    let base = if self.reply_wire_us > now_shared {
                        self.reply_wire_us
                    } else {
                        now_shared
                    };
                    due = base + BUS_WORD_US;
                    self.reply_wire_us = due;
                } else {
                    due = self.burst_start_us + sl as f64 * BUS_WORD_US + self.owner_offset_us;
                }
                for r in 1..=5 {
                    if r == self.owner as usize || self.tap[r].w.is_none() {
                        continue;
                    }
                    self.tap_push(r, w[i] as u32, due, word_paced);
                }
            }
        }
    }

    fn queue_words(&mut self, w: &[u16]) {
        self.queue_words_paced(w, false);
    }

    /// True with the word if the queue head has reached its word time.
    fn bus_word(&mut self) -> Option<u16> {
        let now = self.now();
        let clock = self.clock_us.is_some();
        let gap = self.env.block_gap() as f64 * BUS_WORD_US;
        loop {
            if self.queue_head >= self.queue_count {
                break;
            }
            let s = self.slot[self.queue_head];
            if s == SLOT_UNPACED || !clock {
                break;
            }
            let due = self.burst_start_us + s as f64 * BUS_WORD_US;
            if now < due {
                return None; // not on the bus yet
            }
            if now <= due + gap {
                break; // within the grace: an armed receive still takes it
            }
            self.queue_head += 1;
            self.stats.words_lost += 1;
        }
        if self.queue_head >= self.queue_count {
            return None;
        }
        Some(self.queue[self.queue_head])
    }

    /* ---- transfers ---- */
    fn do_read(&mut self, track: i32, subfile: i32, block: i32, count: i32) {
        let mut n = self.transfer_blocks(count);
        let first = self.block_index(track, self.file, subfile, block) as i32;
        // A transfer may run on through subfiles but not off the end of
        // the file it started in.
        let file_end = (first / BLOCKS_PER_TRACK + 1) * BLOCKS_PER_TRACK;
        if first + n > file_end {
            self.fault('B', STAT_B_EOF_BLOCK_COUNT, "blocks run past the file");
            n = file_end - first;
            if n <= 0 {
                return;
            }
        }
        self.mm_log(format!(
            "read {} block(s) from {}/{}/{}/{}",
            n, track, self.file, subfile, block
        ));
        if self.queue_head >= self.queue_count {
            self.burst_start_us = self.now();
            self.next_slot = 0;
        }
        let since_us = self.now() - self.burst_start_us;
        let now_slot: u32 = if since_us > 0.0 {
            ((since_us + BUS_WORD_US - 1.0) / BUS_WORD_US) as u32
        } else {
            0
        };
        let lat = self.env.read_latency();
        if self.next_slot < now_slot + lat {
            self.next_slot = now_slot + lat;
        }
        self.burst_primed = true;
        let gap = self.env.block_gap();
        for i in 0..n {
            let idx = (first + i) as usize;
            let block_data: Vec<u16> = match self.blocks.get(idx).and_then(|b| b.clone()) {
                Some(b) => b,
                None => vec![0; HALFWORDS_PER_BLOCK],
            };
            self.queue_words_paced(&block_data, true);
            if i + 1 < n {
                self.next_slot += gap;
            }
            self.stats.blocks_read += 1;
        }
        let file = self.file;
        self.position_after(track, file, subfile, block, n);
    }

    fn write_block_done(&mut self) {
        let idx = self.write_first + self.write_done;
        if self.write_protect {
            self.fault('A', STAT_A_WRITE_PROTECT, "volume is write protected");
            self.write_active = false;
            return;
        }
        if (0..BLOCKS_TOTAL as i32).contains(&idx) {
            let i = idx as usize;
            if self.blocks[i].is_none() {
                self.blocks[i] = Some(vec![0; HALFWORDS_PER_BLOCK]);
            }
            if let Some(b) = self.blocks[i].as_mut() {
                b.copy_from_slice(&self.write_buf);
                self.dirty[i] = true;
            }
        }
        self.stats.blocks_written += 1;
        self.write_done += 1;
        self.write_n = 0;
        let [st, sf, ss, sb] = self.write_start;
        let done = self.write_done;
        self.position_after(st, sf, ss, sb, done);
        let pos = self.pack_position();
        if self.write_done >= self.write_total {
            self.write_active = false;
            self.queue_words(&[pos]);
        } else {
            // Block complete, then the search-complete word for the next.
            self.queue_words(&[pos]);
            self.queue_words(&[pos]);
        }
    }

    fn on_command(&mut self, cmd24: u32) {
        let cmd = cmd24 & 0x00ff_ffff;
        let iua = (cmd >> 19) & 0x1f;
        if iua != IUA {
            return; // not ours
        }
        let opcode = (cmd >> 15) & 0x0f;
        self.stats.commands += 1;
        const OP_NAME: [&str; 16] = [
            "POSITION", "BITE STATUS", "POSITION REQ", "EXTENDED BLOCK",
            "?4", "?5", "?6", "?7", "WRITE", "READ", "WRITE ENABLE",
            "?B", "?C", "?D", "?E", "?F",
        ];
        // A new command ends the last transfer; whatever it was still
        // streaming is gone.  Only streamed words go — an uncollected
        // REPLY is not something the unit would have thrown away.
        while self.queue_head < self.queue_count && self.slot[self.queue_head] != SLOT_UNPACED {
            self.queue_head += 1;
            self.stats.words_lost += 1;
        }
        self.mm_log(format!(
            "cmd {:06x}  {:<14}  pending {}",
            cmd,
            OP_NAME[opcode as usize],
            self.queue_count - self.queue_head
        ));
        // A command mid-transfer is an error in its own right.
        if self.write_active {
            self.fault('B', STAT_B_NOT_READY, "command during a write transfer");
            self.write_active = false;
        }
        match opcode {
            OP_POSITION => {
                self.track = ((cmd >> 12) & 7) as i32;
                self.subfile = ((cmd >> 9) & 7) as i32;
                self.bof = ((cmd >> 7) & 1) as i32;
                self.eof = ((cmd >> 6) & 1) as i32;
                self.file = ((cmd >> 1) & 7) as i32;
                self.mm_log(format!(
                    "position -> {}/{}/{}",
                    self.track, self.file, self.subfile
                ));
            }
            OP_BITE_STATUS => {
                let w = [self.status_a, self.status_b];
                self.status_a = 0;
                self.status_b = 0; // the read clears the latch
                self.queue_words(&w);
            }
            OP_POSITION_REQ => {
                let w = self.pack_position();
                self.queue_words(&[w]);
            }
            OP_EXTENDED_BLOCK => {
                self.extended_count = (cmd & 0xff) as i32;
            }
            OP_WRITE_ENABLE => {
                if self.write_protect {
                    self.fault('A', STAT_A_WRITE_PROTECT, "volume is write protected");
                } else {
                    self.write_enabled_track = ((cmd >> 12) & 7) as i32;
                }
            }
            OP_READ => {
                self.do_read(
                    ((cmd >> 12) & 7) as i32,
                    ((cmd >> 9) & 7) as i32,
                    ((cmd >> 4) & 0x1f) as i32,
                    (cmd & 0x0f) as i32,
                );
            }
            OP_WRITE => {
                let track = ((cmd >> 12) & 7) as i32;
                let subfile = ((cmd >> 9) & 7) as i32;
                let block = ((cmd >> 4) & 0x1f) as i32;
                let n = self.transfer_blocks((cmd & 0x0f) as i32);
                if self.write_protect {
                    self.fault('A', STAT_A_WRITE_PROTECT, "volume is write protected");
                    return;
                }
                if self.write_enabled_track != track {
                    self.fault('A', STAT_A_WRITE_PROTECT, "track is not write enabled");
                    return;
                }
                self.write_active = true;
                let file = self.file;
                self.write_first = self.block_index(track, file, subfile, block) as i32;
                self.write_start = [track, file, subfile, block];
                self.write_done = 0;
                self.write_total = n;
                self.write_n = 0;
                // The search complete word: the head is over the block.
                let pos = self.pack_position();
                self.queue_words(&[pos]);
            }
            _ => {
                self.fault('A', STAT_A_INVALID_COMMAND, "unknown opcode");
            }
        }
    }

    fn on_data(&mut self, hw: u16) {
        if !self.write_active {
            self.fault('B', STAT_B_NOT_READY, "data word with no transfer in progress");
            return;
        }
        self.stats.words_in += 1;
        self.write_buf[self.write_n as usize] = hw;
        self.write_n += 1;
        if self.write_n as usize == HALFWORDS_PER_BLOCK {
            self.write_block_done();
        }
    }

    /* ---- service ---- */
    fn service_base(&mut self, svc: u8, bus: i32, in_word: u32, out: &mut Out) {
        if bus != self.bus_id {
            // Another bus: nothing is listening, which is the truth.
            match svc {
                XMIT_CMD | XMIT_WORD => out.xmit_ok = true,
                RECV_POLL => out.poll_available = false,
                RECV_WORD => out.recv_available = false,
                _ => {}
            }
            return;
        }
        match svc {
            XMIT_CMD => {
                self.on_command(in_word);
                out.xmit_ok = true;
            }
            XMIT_WORD => {
                self.on_data((in_word & 0xffff) as u16);
                out.xmit_ok = true;
            }
            RECV_POLL => {
                out.poll_available = self.bus_word().is_some();
            }
            RECV_WORD => {
                if let Some(w) = self.bus_word() {
                    out.recv_word = w as u32;
                    out.recv_available = true;
                    self.queue_head += 1;
                    self.stats.words_taken += 1;
                    if self.queue_head == self.queue_count {
                        self.queue_head = 0;
                        self.queue_count = 0;
                    }
                } else {
                    out.recv_available = false;
                }
            }
            _ => {}
        }
    }

    pub fn service(&mut self, svc: u8, bus: i32, in_word: u32) -> Out {
        let mut out = Out::default();
        self.service_base(svc, bus, in_word, &mut out);
        out
    }

    pub fn service_as(&mut self, gpc_id: i32, shared_us: f64, svc: u8, bus: i32, in_word: u32) -> Out {
        let mut out = Out::default();
        let g = if (1..=5).contains(&gpc_id) { gpc_id as usize } else { 0 };
        if g != 0 && shared_us >= 0.0 && bus == self.bus_id {
            if self.tap[g].w.is_none() {
                self.tap[g].w = Some(Vec::new());
                self.tap[g].due = Vec::new();
                self.tap[g].paced = Vec::new();
            }
            match svc {
                XMIT_CMD => {
                    // Only the commander's transmitter gets here; a new
                    // commander starts every listener afresh.
                    if g != self.owner as usize {
                        for r in 1..=5usize {
                            self.tap[r].head = 0;
                            self.tap[r].count = 0;
                        }
                        self.owner = g as i32;
                    }
                    self.owner_offset_us = shared_us - self.now();
                    self.have_offset = true;
                    let cmd = in_word & 0x00ff_ffff;
                    let echo_due = if self.reply_wire_us > shared_us {
                        self.reply_wire_us
                    } else {
                        shared_us
                    } + BUS_WORD_US;
                    let cmd_iua = (cmd >> 19) & 0x1f;
                    let gtg_on = self.env.gtg_on();
                    let gtg_i = self.env.gtg_iua();
                    self.gtg = gtg_on && cmd_iua == gtg_i;
                    if cmd_iua != IUA && !self.gtg {
                        // break: the unit itself still sees it below
                    } else {
                        self.reply_wire_us = echo_due;
                        for r in 1..=5usize {
                            if r == g || self.tap[r].w.is_none() {
                                continue;
                            }
                            self.tap_end_stream(r, shared_us);
                            let due = if self.gtg { -1.0 } else { echo_due };
                            self.tap_push(r, cmd | CMD_SYNC, due, false);
                        }
                    }
                }
                XMIT_WORD => {
                    if g == self.owner as usize {
                        self.owner_offset_us = shared_us - self.now();
                        self.have_offset = true;
                    }
                    // Words of a GPC-to-GPC transfer: nothing to this unit,
                    // but they are on the wire and every other computer's
                    // receiver must have them.
                    if self.gtg && g == self.owner as usize {
                        let w = in_word & 0xffff;
                        for r in 1..=5usize {
                            if r == g || self.tap[r].w.is_none() {
                                continue;
                            }
                            // Ready at once and never aged out (due < 0).
                            self.tap_push(r, w, -1.0, false);
                        }
                        self.gtg_words += 1;
                        return out; // not this unit's business
                    }
                }
                RECV_POLL => {
                    if self.owner != 0 && g != self.owner as usize {
                        out.poll_available = self.tap_word(g, shared_us).is_some();
                        return out;
                    }
                }
                RECV_WORD => {
                    if self.owner != 0 && g != self.owner as usize {
                        if let Some(w) = self.tap_word(g, shared_us) {
                            out.recv_word = w;
                            out.recv_available = true;
                            let t = &mut self.tap[g];
                            t.head += 1;
                            if t.head == t.count {
                                t.head = 0;
                                t.count = 0;
                            }
                            self.listener_words += 1;
                        } else {
                            out.recv_available = false;
                        }
                        return out;
                    }
                }
                _ => {}
            }
        }
        self.service_base(svc, bus, in_word, &mut out);
        out
    }

    /* ---- report (stock fprintf(stderr,...)) ---- */
    pub fn report_lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "mmu{}: {{\"commands\":{},\"blocksRead\":{},\"blocksWritten\":{},\"wordsOut\":{},\"wordsTaken\":{},\"wordsLost\":{},\"wordsIn\":{},\"position\":\"{}/{}/{}\"}}",
            self.unit, self.stats.commands, self.stats.blocks_read,
            self.stats.blocks_written, self.stats.words_out, self.stats.words_taken,
            self.stats.words_lost, self.stats.words_in, self.track, self.file, self.subfile
        )];
        if self.listener_words > 0 || self.listener_lost > 0 {
            v.push(format!(
                "mmu{} listeners: {} word(s) delivered, {} gone past unread",
                self.unit, self.listener_words, self.listener_lost
            ));
        }
        if self.gtg_words > 0 {
            v.push(format!(
                "mmu{} bus: {} word(s) carried GPC-to-GPC",
                self.unit, self.gtg_words
            ));
        }
        v
    }

    /* ---- capture / restore ---- */
    fn paths(&self, dir: &str) -> (String, String) {
        (
            format!("{}/mmu{}.json", dir, self.unit),
            format!("{}/mmu{}.blocks.bin", dir, self.unit),
        )
    }

    pub fn dump(&mut self, dir: &str, now_us: f64) -> bool {
        let (js, bin) = self.paths(dir);
        // The written blocks FIRST, so the JSON count is known to agree.
        let written: usize = (0..BLOCKS_TOTAL)
            .filter(|&i| self.dirty[i] && self.blocks[i].is_some())
            .count();
        if written > 0 {
            let mut data: Vec<u8> = Vec::new();
            for i in 0..BLOCKS_TOTAL {
                if !self.dirty[i] || self.blocks[i].is_none() {
                    continue;
                }
                data.extend_from_slice(&(i as u32).to_be_bytes());
                for &h in self.blocks[i].as_ref().unwrap() {
                    data.extend_from_slice(&h.to_be_bytes());
                }
            }
            if std::fs::write(&bin, &data).is_err() {
                self.e(format!("mmu{}: cannot write {}\n", self.unit, bin));
                return false;
            }
        }
        let mut s = String::new();
        s.push_str(&format!("{{\n  \"unit\": {},\n  \"writtenBlocks\": {},\n", self.unit, written));
        s.push_str(&format!(
            "  \"track\": {},\n  \"file\": {},\n  \"subfile\": {},\n",
            self.track, self.file, self.subfile
        ));
        s.push_str(&format!("  \"bof\": {},\n  \"eof\": {},\n", self.bof, self.eof));
        s.push_str(&format!(
            "  \"statusA\": {},\n  \"statusB\": {},\n",
            self.status_a, self.status_b
        ));
        s.push_str(&format!(
            "  \"writeEnabledTrack\": {},\n  \"extendedCount\": {},\n",
            self.write_enabled_track, self.extended_count
        ));
        s.push_str(&format!("  \"owner\": {},\n", self.owner));
        s.push_str("  \"queue\": [");
        for i in 0..self.queue_count {
            s.push_str(&format!(
                "{}{}",
                if i != 0 { "," } else { "" },
                self.queue[(self.queue_head + i) % QUEUE_HW]
            ));
        }
        s.push_str("],\n  \"slots\": [");
        for i in 0..self.queue_count {
            s.push_str(&format!(
                "{}{}",
                if i != 0 { "," } else { "" },
                self.slot[(self.queue_head + i) % QUEUE_HW]
            ));
        }
        s.push_str("],\n");
        s.push_str(&format!(
            "  \"burstStart\": {:.3},\n  \"nextSlot\": {},\n  \"burstPrimed\": {},\n",
            if self.burst_primed { self.burst_start_us - now_us } else { 0.0 },
            self.next_slot,
            if self.burst_primed { 1 } else { 0 }
        ));
        s.push_str(&format!(
            "  \"writeActive\": {},\n  \"writeFirst\": {},\n  \"writeDone\": {},\n  \"writeTotal\": {},\n  \"writeN\": {},\n",
            self.write_active as i32, self.write_first, self.write_done,
            self.write_total, self.write_n
        ));
        s.push_str(&format!(
            "  \"writeStart\": [{},{},{},{}]\n}}\n",
            self.write_start[0], self.write_start[1], self.write_start[2], self.write_start[3]
        ));
        if std::fs::write(&js, &s).is_err() {
            self.e(format!("mmu{}: cannot write {}\n", self.unit, js));
            return false;
        }
        self.e(format!(
            "mmu{}: captured at {}/{}/{}, {} written block(s)\n",
            self.unit, self.track, self.file, self.subfile, written
        ));
        true
    }

    pub fn load(&mut self, dir: &str, now_us: f64) -> bool {
        let (js, bin) = self.paths(dir);
        let Ok(text) = std::fs::read_to_string(&js) else {
            return false; // a capture from before this
        };
        let Some(root) = json::parse(&text) else {
            self.e(format!("mmu{}: {} is not JSON\n", self.unit, js));
            return false;
        };
        let num = |k: &str, d: f64| json::as_num(json::obj_get(&root, k), d);
        self.track = num("track", self.track as f64) as i32;
        self.file = num("file", self.file as f64) as i32;
        self.subfile = num("subfile", self.subfile as f64) as i32;
        self.bof = num("bof", self.bof as f64) as i32;
        self.eof = num("eof", self.eof as f64) as i32;
        self.status_a = num("statusA", 0.0) as u16;
        self.status_b = num("statusB", 0.0) as u16;
        self.write_enabled_track = num("writeEnabledTrack", -1.0) as i32;
        self.extended_count = num("extendedCount", -1.0) as i32;
        self.owner = num("owner", 0.0) as i32;
        self.have_offset = false; // recomputed against the new clock
        let cnt = (json::arr_count(json::obj_get(&root, "queue")).max(0) as usize).min(QUEUE_HW);
        self.queue_head = 0;
        self.queue_count = cnt;
        for i in 0..cnt {
            self.queue[i] = json::as_num(json::arr_get(json::obj_get(&root, "queue"), i), 0.0) as u16;
            self.slot[i] = json::as_num(json::arr_get(json::obj_get(&root, "slots"), i), 0.0) as u32;
        }
        self.burst_primed = num("burstPrimed", 0.0) != 0.0;
        self.burst_start_us = if self.burst_primed {
            now_us + num("burstStart", 0.0)
        } else {
            0.0
        };
        self.next_slot = num("nextSlot", 0.0) as u32;
        self.write_active = num("writeActive", 0.0) != 0.0;
        self.write_first = num("writeFirst", 0.0) as i32;
        self.write_done = num("writeDone", 0.0) as i32;
        self.write_total = num("writeTotal", 0.0) as i32;
        self.write_n = num("writeN", 0.0) as i32;
        if json::arr_count(json::obj_get(&root, "writeStart")) == 4 {
            for k in 0..4 {
                self.write_start[k] =
                    json::as_num(json::arr_get(json::obj_get(&root, "writeStart"), k), 0.0) as i32;
            }
        }
        let want = num("writtenBlocks", 0.0) as u32;
        let mut got: u32 = 0;
        if want > 0 {
            let Ok(data) = std::fs::read(&bin) else {
                self.e(format!(
                    "mmu{}: {} says {} written block(s) but {} is missing -- REFUSING, a mass memory missing what the software wrote is not the one captured\n",
                    self.unit, js, want, bin
                ));
                return false;
            };
            let mut off = 0usize;
            for _ in 0..want {
                if off + 4 > data.len() {
                    break;
                }
                let idx = u32::from_be_bytes(data[off..off + 4].try_into().unwrap());
                off += 4;
                let mut buf = [0u16; HALFWORDS_PER_BLOCK];
                let mut short_read = false;
                for h in 0..HALFWORDS_PER_BLOCK {
                    if off + 2 > data.len() {
                        short_read = true;
                        break;
                    }
                    buf[h] = u16::from_be_bytes(data[off..off + 2].try_into().unwrap());
                    off += 2;
                }
                if short_read {
                    break;
                }
                let i = idx as usize;
                if i >= BLOCKS_TOTAL {
                    continue;
                }
                if self.blocks[i].is_none() {
                    self.blocks[i] = Some(vec![0; HALFWORDS_PER_BLOCK]);
                }
                if let Some(b) = self.blocks[i].as_mut() {
                    b.copy_from_slice(&buf);
                }
                self.dirty[i] = true;
                got += 1;
            }
            if got != want {
                self.e(format!(
                    "mmu{}: {} holds {} of the {} written block(s) it should -- REFUSING\n",
                    self.unit, bin, got, want
                ));
                return false;
            }
        }
        self.e(format!(
            "mmu{}: restored at {}/{}/{}, {} written block(s)\n",
            self.unit, self.track, self.file, self.subfile, got
        ));
        true
    }

    /// Its LISTENER tap only: a commander's reply queue is the unit's own
    /// state and the IPL drains it for the bootstrap.
    pub fn clear_input(&mut self, gpc_id: i32) -> usize {
        if !(1..=5).contains(&gpc_id) {
            return 0;
        }
        let t = &mut self.tap[gpc_id as usize];
        let n = t.count;
        t.head = 0;
        t.count = 0;
        n
    }

    /* ---- volume (plain-file branch of stock load_volume) ---- */
    fn load_volume(&mut self, path: &str) -> Result<(), String> {
        let Ok(data) = std::fs::read(path) else {
            return Err(format!("mmu: cannot open {}\n", path));
        };
        let g32 = |off: usize| -> Option<u32> {
            if off + 4 > data.len() {
                return None;
            }
            Some(u32::from_be_bytes(data[off..off + 4].try_into().unwrap()))
        };
        let bad = |why: String| Err(why);
        if data.len() < 32 || &data[0..8] != b"MMUVOL01" {
            return bad(format!("mmu: {} is not an MMUVOL01 volume\n", path));
        }
        let hw_per_block = g32(8).unwrap_or(0);
        let entries = g32(12).unwrap_or(0);
        let flags = g32(16).unwrap_or(0);
        if hw_per_block as usize != HALFWORDS_PER_BLOCK {
            return bad(format!(
                "mmu: {} has {} halfwords per block, expected {}\n",
                path, hw_per_block, HALFWORDS_PER_BLOCK
            ));
        }
        self.write_protect = (flags & 1) != 0;
        let mut dir: Vec<u32> = Vec::with_capacity(entries as usize);
        let mut off = 32usize;
        for _ in 0..entries {
            let Some(v) = g32(off) else {
                return bad(format!("mmu: {}: short directory\n", path));
            };
            dir.push(v);
            off += 4;
        }
        for &idx in &dir {
            let end = off + HALFWORDS_PER_BLOCK * 2;
            if end > data.len() {
                return bad(format!("mmu: {}: short block data\n", path));
            }
            let mut blk = vec![0u16; HALFWORDS_PER_BLOCK];
            for (h, w) in blk.iter_mut().enumerate() {
                *w = u16::from_be_bytes(data[off + 2 * h..off + 2 * h + 2].try_into().unwrap());
            }
            off = end;
            if (idx as usize) < BLOCKS_TOTAL {
                self.blocks[idx as usize] = Some(blk);
            }
        }
        self.e(format!(
            "mmu{}: {} block(s) from {}{}\n",
            self.unit,
            entries,
            path,
            if self.write_protect { " (write protected)" } else { "" }
        ));
        Ok(())
    }
}
