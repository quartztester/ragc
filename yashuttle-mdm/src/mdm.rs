//! Rust port of stock `yaGPC2/src/mdmdev.c` + `mdmdev.h` (the MDM device
//! model), headless tier: everything reachable without the vehdyn vehicle
//! model, byte-differentially tested against the stock C in `tests/co_run.rs`.
//!
//! Deviations (full list in NOTES.md): the wall clock is the instance's
//! `pc_now_us`/sharedUs, sockets are [`crate::discretes::Bus`], and every
//! sibling yaGPC2 module is a private stub pinned to the same headless
//! answer the oracle probe links.  C file-statics become `Mdm` fields
//! (one instance == one process).

use crate::discretes::Bus;

// ---- the command word (BCEEQU.asm:36-57) ----
pub fn cmd_iua(c: u32) -> u32 { (c >> 19) & 0x1f }
pub fn cmd_mode(c: u32) -> u32 { (c >> 14) & 0xf }
pub fn cmd_card(c: u32) -> u32 { (c >> 10) & 0xf }
pub fn cmd_chan(c: u32) -> u32 { (c >> 5) & 0x1f }
pub fn cmd_words(c: u32) -> u32 { (c & 0x1f) + 1 }

pub const IUA_FF: u32 = 10;
pub const IUA_FA: u32 = 12;

pub fn ff_unit(bus_id: i32) -> i32 { if (20..=23).contains(&bus_id) { bus_id - 19 } else { 0 } }
pub fn fa_unit(bus_id: i32) -> i32 { if (14..=17).contains(&bus_id) { bus_id - 13 } else { 0 } }

/// Stock `mdmdev_enabled()`'s env parse. The C memoises a static; Rust
/// parses once via [`Mdm::from_env`].
pub fn enabled_from_env(v: Option<&str>) -> bool {
    match v {
        None => false,
        Some(s) => {
            let l = s.to_ascii_lowercase();
            !s.is_empty() && s != "0" && l != "off" && l != "no" && l != "false"
        }
    }
}

/// Stock `mdmdev_fc_relay()`'s env parse (on unless exactly "0").
pub fn fc_relay_from_env(v: Option<&str>) -> bool {
    !(v == Some("0"))
}

// ---- command-word identities ----
const IMU_READ: u32 = 0x24C0D;
const IMU_DSCRT: u32 = 0x27C00;
const TACAN_WRITE: u32 = 0x200C1;
const IMU_WRITE: u32 = 0x20C01;
const STU_READ: u32 = 0x24C42;
const STU_WRITE: u32 = 0x20C40;
const HFE_FA_READ: u32 = 0x0836E;
const HFE_FF_READ: u32 = 0x082E8;
const MFE_FA_READ: u32 = 0x082A5;
const MFE_FF_READ: u32 = 0x082C5;
const NSP_DATA_READ: u32 = 0x26C7F;
const NSP1_POWER: u32 = 0x26420;
const NSP2_POWER: u32 = 0x27020;
const NSP_DISCRETE: u32 = 0x25000;
const ADTA_READ: u32 = 0x26C05;
const MLS_READ: u32 = 0x26C22;
const TACAN_RA_READ: u32 = 0x24006;
const GPS_READ: u32 = 0x26C5F;
const GPS_WRITE: u32 = 0x22C5F;
const PC_FA_READ: u32 = 0x25A40;

const IMU_BITE_GOOD: u16 = 0x8000;
const IMU_BITE_D1D8: u16 = 0x0010;
const IMU_CMD2_HIGAIN: u16 = 0x8000;
const IMU_DSCRT_ALL_GOOD: u16 = 0xFC00;

const INJ_WARM: u16 = 20000;
const INJ_VERN: u16 = 21120;
const RCS_TANK_P: u16 = 20000;
const RCS_HE_P: u16 = 24000;
const RCS_PRP_T: u16 = 14000;
const RCS_HE_T: u16 = 18560;
const OMS_PC_BURNING: u16 = 20000;

const PC_ON_LAG_US: f64 = 20000.0;
const PC_OFF_LAG_US: f64 = 40000.0;

const CREW_NFF: usize = 4;
const CREW_NUNIT: usize = 8;
const CREW_NCHAN: usize = 3;
const CREW_PORT_OFFSET: i32 = 100;
const CREW_TYPE_AID: u32 = 6;
const CREW_TYPE_STU: u32 = 7;
const CREW_TYPE_HW: u32 = 8;
const CREW_TYPE_KU: u32 = 9;
const CREW_TYPE_APDS: u32 = 11;
const CREW_TYPE_BRK: u32 = 12;

const UPLINK_OFFSET: i32 = 99;
const UPLINK_QMAX: usize = 64;
const DOWNLINK_OFFSET: i32 = 88;
const DL_MAX: usize = 128;
const FC_INSTR_OFFSET: i32 = 97;
const FC_INSTR_MAGIC: u16 = 0xFC01;
const FC_INSTR_REFRESH_US: f64 = 500000.0;
const FC_INSTR_SLOTS: usize = 16;

// ---- private sibling stubs: the headless answers the oracle probe links ----
fn vehdyn_enabled() -> bool { false } // vehicle-model tier: not this crate
fn startrk_unit(_k: i32) -> i32 { 0 } // no trackers wired
fn mec_armed() -> bool { false }      // no MEC in a headless run

#[derive(Clone, Copy)]
struct Imu { cmd1: u16, cmd2: u16, have_cmd: bool, reads: i64, writes: i64 }
#[derive(Clone, Copy)]
struct Gps { have_cmd: bool, mode: u32, done: u16, reads: i64, writes: i64 }
#[derive(Clone, Copy)]
struct FcSlot { cmd: u32, n: i32, w: [u16; 32], sent_us: f64, sent_calls: i64 }
#[derive(Clone, Copy)]
struct Dl { w: [u16; DL_MAX], at: i32, left: i32, tb: i32, hi: i32 }

#[derive(Clone)]
pub struct Mdm {
    pub enabled: bool,
    ff_out: [[[u16; 16]; 16]; 5],
    ff_aod8: [[i16; 16]; 5],
    fa_out: [[[u16; 16]; 16]; 5],
    fa_aod: [[[i16; 16]; 16]; 5],
    fa_aod_seen: [bool; 5],
    imu: [Imu; 4],
    gps: [Gps; 4],
    pc_now_us: f64,
    pc_on_us: [[[f64; 16]; 5]; 2],
    pc_off_us: [[[f64; 16]; 5]; 2],
    pc_prev_b: [[u16; 5]; 2],
    crew_in: [[[u16; CREW_NCHAN]; 16]; 9],
    crew_aid: [[[i16; 8]; 16]; 5],
    crew_aid_heard: bool,
    crew_open: bool,
    crew_heard: bool,
    crew_port_base: i32,
    crew_out_sent: [[[u16; 16]; 16]; 9],
    crew_out_ever: [[[bool; 16]; 16]; 9],
    crew_out_writes: [i64; 9],
    uplink_heard: bool,
    uplink_q: [[u16; 31]; UPLINK_QMAX],
    uplink_head: usize,
    uplink_count: usize,
    uplink_buffers: i64,
    uplink_words: i64,
    uplink_opened: bool,
    ff_reads: i64, fa_reads: i64, ff_writes: i64, fa_writes: i64,
    fc_last: [[FcSlot; FC_INSTR_SLOTS]; 5],
    fc_calls: i64, fc_sent: i64,
    dl: [Dl; 6],
    dl_frames: i64,
}

impl Mdm {
    pub fn new(enabled: bool) -> Self {
        let neg = -1e30;
        Self {
            enabled,
            ff_out: [[[0; 16]; 16]; 5],
            ff_aod8: [[0; 16]; 5],
            fa_out: [[[0; 16]; 16]; 5],
            fa_aod: [[[0; 16]; 16]; 5],
            fa_aod_seen: [false; 5],
            imu: [Imu { cmd1: 0, cmd2: 0, have_cmd: false, reads: 0, writes: 0 }; 4],
            gps: [Gps { have_cmd: false, mode: 0, done: 0, reads: 0, writes: 0 }; 4],
            pc_now_us: 0.0,
            pc_on_us: [[[neg; 16]; 5]; 2],
            pc_off_us: [[[neg; 16]; 5]; 2],
            pc_prev_b: [[0; 5]; 2],
            crew_in: [[[0; CREW_NCHAN]; 16]; 9],
            crew_aid: [[[0; 8]; 16]; 5],
            crew_aid_heard: false,
            crew_open: false,
            crew_heard: false,
            crew_port_base: 0,
            crew_out_sent: [[[0; 16]; 16]; 9],
            crew_out_ever: [[[false; 16]; 16]; 9],
            crew_out_writes: [0; 9],
            uplink_heard: false,
            uplink_q: [[0; 31]; UPLINK_QMAX],
            uplink_head: 0,
            uplink_count: 0,
            uplink_buffers: 0,
            uplink_words: 0,
            uplink_opened: false,
            ff_reads: 0, fa_reads: 0, ff_writes: 0, fa_writes: 0,
            fc_last: [[FcSlot { cmd: 0, n: 0, w: [0; 32], sent_us: 0.0, sent_calls: 0 };
                       FC_INSTR_SLOTS]; 5],
            fc_calls: 0, fc_sent: 0,
            dl: [Dl { w: [0; DL_MAX], at: 0, left: 0, tb: 0, hi: 0 }; 6],
            dl_frames: 0,
        }
    }
    pub fn from_env() -> Self {
        Mdm::new(enabled_from_env(std::env::var("YAGPC_MDM_DEVICES").ok().as_deref()))
    }
    pub fn capturing(&self) -> bool { self.enabled || self.crew_open }
    /// The stock test hook `mdmdev_test_clock_us`.
    pub fn test_clock_us(&mut self, us: f64) { self.pc_clock(us); }
    pub fn pc_now(&self) -> f64 { self.pc_now_us }

    fn pc_clock(&mut self, shared_us: f64) {
        if shared_us >= 0.0 && shared_us > self.pc_now_us { self.pc_now_us = shared_us; }
    }

    fn discrete_write(&mut self, fa: bool, unit: usize, cmd: u32, w: &[u16], n: usize) {
        let card = cmd_card(cmd) as usize;
        let mut ch = cmd_chan(cmd);
        let set = (ch & 0x10) != 0;
        ch &= 0x0f;
        for i in 0..n {
            if ch as usize + i >= 16 { break; }
            let bit = w[i];
            let s = if fa { &mut self.fa_out[unit][card][ch as usize + i] }
                    else { &mut self.ff_out[unit][card][ch as usize + i] };
            if set { *s |= bit; } else { *s &= !bit; }
        }
    }

    fn ff_jets_b(&self, k: usize) -> u16 { self.ff_out[k][13][0] & 0xF000 }
    fn fa_jet_mask(k: usize) -> u16 { if k <= 2 { 0xFF00 } else { 0xFC00 } }
    fn fa_jets_b(&self, k: usize) -> u16 { self.fa_out[k][10][0] & Self::fa_jet_mask(k) }

    fn pc_track(&mut self) {
        for m in 0..2 {
            for k in 1..=4 {
                let now = if m != 0 { self.fa_jets_b(k) } else { self.ff_jets_b(k) };
                let chg = now ^ self.pc_prev_b[m][k];
                for b in 0..16 {
                    let bit = 0x8000u16 >> b;
                    if chg & bit == 0 { continue; }
                    if now & bit != 0 { self.pc_on_us[m][k][b] = self.pc_now_us; }
                    else { self.pc_off_us[m][k][b] = self.pc_now_us; }
                }
                self.pc_prev_b[m][k] = now;
            }
        }
    }

    fn pc_word(&self, m: usize, k: usize) -> u16 {
        let cmd = if m != 0 { self.fa_jets_b(k) } else { self.ff_jets_b(k) };
        let mut pc = 0u16;
        for b in 0..16 {
            let bit = 0x8000u16 >> b;
            if cmd & bit != 0 {
                if self.pc_now_us - self.pc_on_us[m][k][b] >= PC_ON_LAG_US { pc |= bit; }
            } else if self.pc_now_us - self.pc_off_us[m][k][b] < PC_OFF_LAG_US {
                pc |= bit;
            }
        }
        pc
    }

    // ---- crew contacts ----
    /// Stock `mdmdev_crew_open`: idempotent; binds the eight hardware-side
    /// crew buses and the uplink on the bus.
    pub fn crew_open(&mut self, bus: &mut Bus, port_base: i32) {
        if self.crew_open { return; }
        self.crew_open = true;
        self.crew_port_base = port_base;
        for k in 1..=CREW_NUNIT {
            bus.bind(port_base + CREW_PORT_OFFSET + k as i32 - 1);
        }
        bus.bind(port_base + UPLINK_OFFSET);
        self.uplink_opened = true;
    }

    fn crew_apply(&mut self, k: usize, buf: &[u8]) {
        let len = buf.len();
        if len < 8 { return; }
        let op = ((buf[0] as u32) << 8) | buf[1] as u32;
        let rtype = ((buf[2] as u32) << 8) | buf[3] as u32;
        let card = buf[4] as usize;
        let ch = buf[5] as usize;
        let mut cnt = (((buf[6] as i32) << 8) | buf[7] as i32) as usize;
        if rtype == CREW_TYPE_STU {
            let st = if k <= CREW_NFF { startrk_unit(k as i32) } else { 0 };
            if op != 4 || st == 0 || cnt < 1 || len < 10 { return; }
            // startrk_hardware: the sibling's bookkeeping, headless-invisible
            self.crew_heard = true;
            return;
        }
        if rtype == CREW_TYPE_KU {
            if op != 4 || k != 3 || cnt < 1 || len < 10 { return; }
            self.crew_heard = true;
            return;
        }
        if rtype == CREW_TYPE_APDS {
            if op != 4 || cnt < 2 || len < 12 { return; }
            self.crew_heard = true;
            return;
        }
        if rtype == CREW_TYPE_BRK {
            if op != 4 || cnt < 2 || len < 12 { return; }
            self.crew_heard = true;
            return;
        }
        if rtype == CREW_TYPE_HW {
            if op != 4 || cnt < 1 || len < 10 { return; }
            self.crew_heard = true;
            return;
        }
        if rtype == CREW_TYPE_AID {
            if op != 4 || k > CREW_NFF { return; }
            if cnt > (len - 8) / 2 { cnt = (len - 8) / 2; }
            for i in 0..cnt {
                let c = ch + i;
                if card >= 16 || c >= 8 { break; }
                self.crew_aid[k][card][c] =
                    (((buf[8 + 2 * i] as u16) << 8 | buf[9 + 2 * i] as u16) as i16) as i16;
            }
            self.crew_aid_heard = true;
            self.crew_heard = true;
            return;
        }
        if op != 1 && op != 2 && op != 4 { return; }
        if rtype != 1 && rtype != 2 { return; } // only DIL and DIH are contacts
        if cnt > (len - 8) / 2 { cnt = (len - 8) / 2; }
        for i in 0..cnt {
            let c = ch + i;
            if card >= 16 || c >= CREW_NCHAN { break; }
            let w = ((buf[8 + 2 * i] as u16) << 8) | buf[9 + 2 * i] as u16;
            let was = self.crew_in[k][card][c];
            let now = if op == 1 { was | w } else if op == 2 { was & !w } else { w };
            self.crew_in[k][card][c] = now;
            // O7 TACAN MODE reaches landaids.c; the stub is in-process silent.
        }
        self.crew_heard = true;
    }

    fn crew_send_out(&self, bus: &mut Bus, k: usize, card: usize, ch: usize, w: u16) {
        if !self.crew_open || self.crew_port_base <= 0 { return; }
        let b: [u8; 10] = [0, 4, 0, 4, card as u8, ch as u8, 0, 1, (w >> 8) as u8, w as u8];
        bus.sendto(self.crew_port_base + CREW_PORT_OFFSET + k as i32 - 1, &b);
    }

    fn crew_publish_out(&mut self, bus: &mut Bus, k: usize, cmd: u32, n: usize) {
        if !self.crew_open || k < 1 || k > CREW_NUNIT { return; }
        let card = cmd_card(cmd) as usize;
        let ch0 = (cmd_chan(cmd) & 0x0f) as usize;
        self.crew_out_writes[k] += 1;
        let refresh = self.crew_out_writes[k] % 64 == 0;
        for i in 0..n {
            if ch0 + i >= 16 { break; }
            let ch = ch0 + i;
            let w = self.ff_out[k][card][ch];
            if refresh || !self.crew_out_ever[k][card][ch] || self.crew_out_sent[k][card][ch] != w {
                self.crew_send_out(bus, k, card, ch, w);
                self.crew_out_sent[k][card][ch] = w;
                self.crew_out_ever[k][card][ch] = true;
            }
        }
    }

    fn crew_poll(&mut self, bus: &mut Bus) {
        if !self.crew_open { return; }
        for k in 1..=CREW_NUNIT {
            let port = self.crew_port_base + CREW_PORT_OFFSET + k as i32 - 1;
            while let Some(b) = bus.recv(port) {
                self.crew_apply(k, &b);
            }
        }
    }

    fn crew_dscrt(&self, k: usize, d: &mut [u16; 13]) {
        const CARD: [usize; 13] = [4, 4, 4, 6, 6, 9, 9, 9, 12, 12, 12, 15, 15];
        const CHAN: [usize; 13] = [0, 1, 2, 0, 1, 0, 1, 2, 0, 1, 2, 0, 1];
        if k < 1 || k > CREW_NFF { return; }
        for i in 0..13 { d[i] |= self.crew_in[k][CARD[i]][CHAN[i]]; }
    }

    fn crew_fa_hfe(&self, k: usize, b: &mut [u16], nb: usize) {
        const CARD: [usize; 8] = [3, 3, 3, 5, 8, 11, 11, 11];
        const CHAN: [usize; 8] = [0, 1, 2, 0, 0, 0, 1, 2];
        if k < 1 || k > CREW_NFF { return; }
        for i in 0..8 {
            if 18 + i >= nb { break; }
            b[18 + i] |= self.crew_in[CREW_NFF + k][CARD[i]][CHAN[i]];
        }
    }

    fn crew_aid_hfe(&self, k: usize, b: &mut [u16], nb: usize) {
        if k < 1 || k > CREW_NFF || !self.crew_aid_heard { return; }
        for c in 0..8 {
            if 21 + c >= nb { break; }
            b[21 + c] = self.crew_aid[k][1][c] as u16;
        }
        for c in 0..7 {
            if 29 + c >= nb { break; }
            b[29 + c] = self.crew_aid[k][14][c] as u16;
        }
    }

    // ---- the NSP uplink ----
    fn uplink_poll(&mut self, bus: &mut Bus) {
        if !self.uplink_opened { return; }
        let port = self.crew_port_base + UPLINK_OFFSET;
        while let Some(b) = bus.recv(port) {
            let r = b.len();
            if r < 6 || &b[0..4] != b"UPL1" { continue; }
            let n = ((b[4] as i32) << 8) | b[5] as i32;
            if !(0..=10).contains(&n) || r < (6 + 6 * n) as usize { continue; }
            self.uplink_heard = true;
            if n == 0 { continue; } // a ground saying hello
            if self.uplink_count >= UPLINK_QMAX { continue; } // queue full: dropped
            let slot = (self.uplink_head + self.uplink_count) % UPLINK_QMAX;
            let q = &mut self.uplink_q[slot];
            *q = [0; 31];
            for i in 0..(3 * n as usize) {
                q[i] = ((b[6 + 2 * i] as u16) << 8) | b[7 + 2 * i] as u16;
            }
            for i in 0..n as usize { q[30] |= 0x8000u16 >> i; }
            self.uplink_count += 1;
        }
    }

    fn nsp_reply(&mut self, bus: &mut Bus, bus_id: i32, cmd: u32, n: usize, out: &mut [u16]) -> bool {
        if cmd_iua(cmd) != IUA_FF { return false; }
        let u = ff_unit(bus_id);
        let f = cmd & 0x3ffff;
        if f != NSP_DATA_READ && f != NSP1_POWER && f != NSP2_POWER && f != NSP_DISCRETE {
            return false;
        }
        self.uplink_poll(bus);
        if !self.uplink_heard { return false; }
        for i in 0..n { out[i] = 0; }
        if f == NSP1_POWER { if u == 1 { out[0] = 0x8000; } return true; }
        if f == NSP2_POWER || f == NSP_DISCRETE { return true; } // NSP2 off; no block
        if u != 1 { return true; } // NSP2: no data
        if self.uplink_count > 0 {
            let head = self.uplink_head;
            let q = self.uplink_q[head];
            out[0] = 0x8000; // DATA READY
            for i in 0..31 {
                if 1 + i >= n { break; }
                out[1 + i] = q[i];
            }
            for i in 0..10 { if q[30] & (0x8000u16 >> i) != 0 { self.uplink_words += 1; } }
            self.uplink_head = (self.uplink_head + 1) % UPLINK_QMAX;
            self.uplink_count -= 1;
            self.uplink_buffers += 1;
        }
        true
    }

    // ---- the IMU (headless: BITE and command echoes only) ----
    fn imu_in_operate(&self) -> bool { true } // imu_by_command() is false headless
    fn imu_discretes(&self) -> u16 {
        if self.imu_in_operate() { IMU_DSCRT_ALL_GOOD } else { 0x7C00 }
    }
    fn imu_read(&mut self, n: usize, out: &mut [u16], words: usize) {
        let mut w = [0u16; 14];
        let cmd2 = self.imu[n].cmd2;
        w[0] = IMU_BITE_GOOD | if cmd2 & IMU_CMD2_HIGAIN != 0 { IMU_BITE_D1D8 } else { 0 };
        if vehdyn_enabled() { /* imu_dynamic: the vehicle-model tier */ }
        w[12] = self.imu[n].cmd1; // echoes: GMBIMU compares both every cycle
        w[13] = cmd2;
        for i in 0..words { out[i] = if i < 14 { w[i] } else { 0 }; }
        self.imu[n].reads += 1;
    }

    // ---- frames ----
    fn ff_discretes(&self, k: usize) -> [u16; 13] {
        let mut d = [0u16; 13];
        d[0] = 0x0100;
        d[8] = 0x0100;
        if k == 3 { d[0] |= 0x0010; d[8] |= 0x0010; }
        d[3] = self.pc_word(0, k);
        d[5] = self.ff_jets_b(k);
        if k <= 3 { d[11] = self.imu_discretes(); }
        // valve_inputs/gear/adta: vehdyn-tier, headless-invisible
        self.crew_dscrt(k, &mut d); // the crew's contacts come LAST
        d
    }

    fn ff_hfe(&self, k: usize) -> [u16; 36] {
        let mut b = [0u16; 36];
        let d = self.ff_discretes(k);
        b[..13].copy_from_slice(&d);
        for i in 13..=20 { b[i] = INJ_WARM; }
        if k == 3 { b[15] = INJ_VERN; b[16] = INJ_VERN; b[19] = INJ_VERN; b[20] = INJ_VERN; }
        self.crew_aid_hfe(k, &mut b, 36);
        // words 34-35 accelerometer assembly: vehdyn-tier, zero headless
        b
    }

    fn ff_mfe(&self, k: usize) -> [u16; 21] {
        let mut b = [0u16; 21];
        match k {
            1 => { b[0] = RCS_HE_T; b[1] = RCS_HE_P; b[2] = RCS_PRP_T; b[3] = RCS_HE_P;
                   b[4] = RCS_TANK_P; b[5] = RCS_TANK_P; }
            2 => { b[0] = RCS_HE_P; b[1] = RCS_HE_P; b[2] = RCS_HE_T; }
            3 => { b[0] = RCS_PRP_T; b[1] = RCS_HE_P; b[2] = RCS_HE_T; b[3] = RCS_TANK_P;
                   b[4] = RCS_TANK_P; b[5] = RCS_HE_P; }
            4 => { b[0] = RCS_TANK_P; b[1] = RCS_TANK_P; b[2] = RCS_PRP_T; }
            _ => {}
        }
        let d = self.ff_discretes(k);
        b[8..21].copy_from_slice(&d);
        b
    }

    fn fa_hfe(&self, k: usize) -> [u16; 54] {
        let mut b = [0u16; 54];
        for i in 2..=17 {
            let vern = i == 8 || i == 9 || i == 16 || i == 17;
            if k <= 2 { b[i] = if vern { INJ_VERN } else { INJ_WARM }; }
            else if !vern { b[i] = INJ_WARM; }
        }
        b[20] = 0xA000;
        b[25] = 0xA000;
        if k == 2 { b[20] |= 0x000C; }
        if k == 1 { b[25] |= 0x000C; }
        // ET low-level sensors: vehdyn-tier, wet headless
        b[21] = self.pc_word(1, k) | 0x00E0; // Pc + rate-gyro spin detectors
        b[22] = self.fa_jets_b(k);
        // words 0-1 OMS gimbals: vehdyn-tier, zero headless
        if k <= 2 {
            // PIC cap: charged only when SRM ignition is armed and un-fired
            let pic = if mec_armed() { 30000u16 } else { 0u16 };
            b[33] = pic;
            b[35] = pic;
        }
        if k <= 3 {
            // SRB Pc at pad ambient: 14.7 psia (vehdyn off), K per GPXSRB
            const K5: [f64; 3] = [-14.07, -15.47, -14.99];
            const K4: [f64; 3] = [-15.09, -9.52, -14.09];
            let pc = if vehdyn_enabled() { 0.0 } else { 14.7 };
            let k5 = K5[k - 1]; let k4 = K4[k - 1];
            // C lround: half away from zero == Rust round
            b[32] = if pc < 0.0 { 0u16 } else { ((pc - k5) / 0.0313211).round() as u16 };
            b[34] = if pc < 0.0 { 0u16 } else { ((pc - k4) / 0.0313211).round() as u16 };
        }
        // valve inputs, rate gyros, aerosurf feedback: vehdyn-tier
        self.crew_fa_hfe(k, &mut b, 54);
        b
    }

    fn fa_mfe(&self, k: usize) -> [u16; 34] {
        let mut b = [0u16; 34];
        macro_rules! seg2 { ($nn:expr) => { b[4 + $nn] } }
        if k <= 2 {
            seg2!(4) = RCS_TANK_P; seg2!(23) = RCS_TANK_P;
            seg2!(2) = RCS_HE_P;   seg2!(21) = RCS_HE_P;
            seg2!(3) = RCS_PRP_T;  seg2!(22) = RCS_PRP_T;
            seg2!(20) = RCS_HE_T;
            seg2!(11) = 20000; seg2!(7) = 20000; // OMS tank pressures
            seg2!(16) = 23000; seg2!(14) = 16000;
        } else {
            seg2!(4) = RCS_TANK_P; seg2!(6) = RCS_TANK_P;
            seg2!(2) = RCS_HE_P;   seg2!(5) = RCS_HE_P;
            seg2!(3) = RCS_PRP_T;
            seg2!(1) = RCS_HE_T;
            seg2!(10) = 16000; // OMS
            seg2!(11) = (OMS_PC_BURNING as f64 * 0.0 /* vehdyn_oms_thrust stub */) as u16;
        }
        b
    }

    // ---- the GPS: writes act, nothing is reported without vehdyn ----
    fn gps_write(&mut self, u: usize, w: &[u16], n: usize) {
        self.gps[u].writes += 1;
        if n < 2 || w[0] != 0xAAAA { return; } // Message 2 or 3: nothing to act on
        self.gps[u].have_cmd = true;
        self.gps[u].mode = ((w[1] >> 14) & 3) as u32;
        self.gps[u].done = 0;
        if w[1] & 0x2000 != 0 { self.gps[u].done |= 0x8000; }
        if w[1] & 0x0080 != 0 { self.gps[u].done |= 0x4000; }
        if w[1] & 0x0001 != 0 { self.gps[u].done |= 0x1000; }
    }

    fn gps_words(&self, _u: usize) -> bool {
        // Stock reports the truth state; headless there is nothing to say
        // and the read stays unanswered (mode blank on SPEC 55). The
        // solution frame itself is the vehdyn tier's, not ported here.
        vehdyn_enabled()
    }

    // ---- the flight instruments' relay ----
    fn fc_output(&mut self, bus: &mut Bus, bus_id: i32, cmd: u32, words: &[u16],
                 n: usize, shared_us: f64) {
        let fc = bus_id - 19;
        // NOTES: mdmdev.c:1814 guard `fc < 1 || fc > 4 || n <= 0 || n > 32` verbatim
        // (n is int in C; usize here makes n <= 0 fold to n == 0).
        #[allow(clippy::absurd_extreme_comparisons)]
        if !(1..=4).contains(&fc) || n <= 0 || n > 32 || !self.crew_open { return; }
        self.fc_calls += 1;
        let fcu = fc as usize;
        let mut slot = -1i32;
        for i in 0..FC_INSTR_SLOTS {
            if self.fc_last[fcu][i].cmd == cmd { slot = i as i32; break; }
            if self.fc_last[fcu][i].cmd == 0 && slot < 0 { slot = i as i32; }
        }
        if slot < 0 { return; }
        let s = slot as usize;
        let e = &self.fc_last[fcu][s];
        let same = e.cmd == cmd && e.n as usize == n && e.w[..n] == words[..n];
        let due = if shared_us >= 0.0 {
            shared_us - e.sent_us >= FC_INSTR_REFRESH_US
        } else {
            self.fc_calls - e.sent_calls >= 50
        };
        if same && !due && e.cmd != 0 { return; }
        self.fc_last[fcu][s].cmd = cmd;
        self.fc_last[fcu][s].n = n as i32;
        self.fc_last[fcu][s].w[..n].copy_from_slice(&words[..n]);
        self.fc_last[fcu][s].sent_us = shared_us;
        self.fc_last[fcu][s].sent_calls = self.fc_calls;
        let mut b: Vec<u8> = Vec::with_capacity(2 * (5 + n));
        let h: [u16; 5] = [FC_INSTR_MAGIC, fc as u16, ((cmd >> 16) & 0xff) as u16,
                           (cmd & 0xffff) as u16, n as u16];
        for x in h { b.push((x >> 8) as u8); b.push(x as u8); }
        for i in 0..n { b.push((words[i] >> 8) as u8); b.push(words[i] as u8); }
        bus.sendto(self.crew_port_base + FC_INSTR_OFFSET, &b);
        self.fc_sent += 1;
    }

    // ---- the PCMMU downlink tap ----
    pub fn downlist_tap(&mut self, bus: &mut Bus, gpc_id: i32, svc: i32, word: u32,
                        shared_us: f64) {
        if !self.crew_open || !(1..=5).contains(&gpc_id) { return; }
        let g = gpc_id as usize;
        if svc == 1 {
            let c = word & 0xffffff;
            self.dl[g].left = 0;
            if ((c >> 21) & 7) != 3 { return; } // not the PCMMU
            let op = (c >> 17) & 0xf;
            let field = (c >> 5) & 0xfff;
            let tb = (field >> 9) as i32;
            let off = (field & 0x1ff) as i32;
            if op == 0x5 {
                if off == 0 { self.dl[g].hi = 0; }
                self.dl[g].tb = tb;
                self.dl[g].at = off;
                self.dl[g].left = (c & 0x1f) as i32 + 1;
            } else if (op & 0xe) == 0xe {
                let mut n = off + 1;
                if n > self.dl[g].hi { n = self.dl[g].hi; }
                if n <= 0 || n as usize > DL_MAX { return; }
                let mut b: Vec<u8> = vec![0; 18 + 2 * n as usize];
                b[..4].copy_from_slice(b"DNL1");
                let h: [u16; 3] = [gpc_id as u16, self.dl[g].tb as u16, n as u16];
                for i in 0..3 {
                    b[4 + 2 * i] = (h[i] >> 8) as u8;
                    b[5 + 2 * i] = h[i] as u8;
                }
                b[10..18].copy_from_slice(&shared_us.to_bits().to_be_bytes());
                for i in 0..n as usize {
                    b[18 + 2 * i] = (self.dl[g].w[i] >> 8) as u8;
                    b[19 + 2 * i] = self.dl[g].w[i] as u8;
                }
                bus.sendto(self.crew_port_base + DOWNLINK_OFFSET, &b);
                self.dl_frames += 1;
            }
        } else if svc == 0 && self.dl[g].left > 0 {
            if self.dl[g].at >= 0 && (self.dl[g].at as usize) < DL_MAX {
                let at = self.dl[g].at as usize;
                self.dl[g].w[at] = (word & 0xffff) as u16;
                if self.dl[g].at + 1 > self.dl[g].hi { self.dl[g].hi = self.dl[g].at + 1; }
            }
            self.dl[g].at += 1;
            self.dl[g].left -= 1;
        }
    }

    // ---- the bus entry points ----
    pub fn output(&mut self, bus: &mut Bus, bus_id: i32, cmd: u32, words: &[u16],
                  n: usize, shared_us: f64) {
        // NOTES: mdmdev.c:2121 `if (n <= 0) return;` verbatim (int n in C).
        #[allow(clippy::absurd_extreme_comparisons)]
        if n <= 0 { return; }
        // lps/eiu/mec own other addresses; their headless owns() are false.
        self.pc_clock(shared_us);
        if (cmd & 0x40000) != 0 && cmd_iua(cmd) != IUA_FF && cmd_iua(cmd) != IUA_FA {
            self.fc_output(bus, bus_id, cmd, words, n, shared_us); // DDU and MEDS
            return;
        }
        if !self.enabled {
            // No device model, but a panel: record and forward FF discrete
            // outputs -- its lamps -- and nothing else.
            if self.crew_open && cmd_iua(cmd) == IUA_FF && ff_unit(bus_id) > 0
                && cmd_mode(cmd) == 8 {
                let u = ff_unit(bus_id) as usize;
                self.discrete_write(false, u, cmd, words, n);
                self.crew_publish_out(bus, u, cmd, n);
            }
            return;
        }
        let iua = cmd_iua(cmd);
        let f = cmd & 0x3ffff;
        if iua == IUA_FF && ff_unit(bus_id) > 0 {
            let u = ff_unit(bus_id) as usize;
            self.ff_writes += 1;
            if f == GPS_WRITE && u <= 3 { self.gps_write(u, words, n); return; }
            if f == TACAN_WRITE && u <= 3 { return; } // landaids stub: silent
            if f == STU_WRITE && startrk_unit(u as i32) != 0 { return; }
            if f == IMU_WRITE && u <= 3 {
                self.imu[u].cmd1 = words[0];
                if n > 1 { self.imu[u].cmd2 = words[1]; }
                self.imu[u].have_cmd = true;
                self.imu[u].writes += 1;
                return;
            }
            if cmd_mode(cmd) == 8 {
                if cmd_card(cmd) == 8 && u <= 3 {
                    // analog values, not discrete bits: kept as written
                    let c0 = (cmd_chan(cmd) & 0x0f) as usize;
                    for i in 0..n {
                        if c0 + i >= 16 { break; }
                        self.ff_aod8[u][c0 + i] = words[i] as i16;
                    }
                    // push_nws: vehdyn-tier
                }
                self.discrete_write(false, u, cmd, words, n);
                self.crew_publish_out(bus, u, cmd, n);
                if cmd_card(cmd) == 13 { self.pc_track(); /* push_fire: vehdyn */ }
                // card 2 push_oms: vehdyn-tier
            }
        } else if iua == IUA_FA && fa_unit(bus_id) > 0 {
            let u = fa_unit(bus_id) as usize;
            self.fa_writes += 1;
            if cmd_mode(cmd) == 8 && (cmd_card(cmd) == 4 || cmd_card(cmd) == 0) {
                // AOD: values, kept as written (not as reset words)
                let card = cmd_card(cmd) as usize;
                let ch = (cmd_chan(cmd) & 0x0f) as usize;
                for i in 0..n {
                    if ch + i >= 16 { break; }
                    self.fa_aod[u][card][ch + i] = words[i] as i16;
                    self.fa_aod_seen[u] = true;
                }
                // push_oms/tvc/aerosurf: vehdyn-tier
            } else if cmd_mode(cmd) == 8 {
                self.discrete_write(true, u, cmd, words, n);
                if cmd_card(cmd) == 10 { self.pc_track(); /* push_fire: vehdyn */ }
                // push_aerosurf/oms: vehdyn-tier
            }
        }
    }

    pub fn reply(&mut self, bus: &mut Bus, bus_id: i32, cmd: u32, n: usize,
                 shared_us: f64) -> Option<Vec<u16>> {
        // NOTES: mdmdev.c:2288 `if (n <= 0) return false;` verbatim (int n in C).
        #[allow(clippy::absurd_extreme_comparisons)]
        if n <= 0 { return None; }
        let mut out = vec![0u16; n];
        // valve_update/aft_rcs_feed: valve/vehdyn-tier, headless no-ops
        self.pc_clock(shared_us);
        self.crew_poll(bus);
        if self.nsp_reply(bus, bus_id, cmd, n, &mut out) { return Some(out); }
        if !self.enabled {
            // No device model: zeros, as ever, plus whatever crew contacts
            // the panel is driving -- and only once it has driven some.
            if !self.crew_heard { return None; }
            let f = cmd & 0x3ffff;
            if cmd_iua(cmd) == IUA_FA {
                let u = fa_unit(bus_id);
                if u < 1 || f != HFE_FA_READ { return None; }
                let mut b = [0u16; 54];
                self.crew_fa_hfe(u as usize, &mut b, 54);
                for i in 0..n { out[i] = if i < 54 { b[i] } else { 0 }; }
                return Some(out);
            }
            if cmd_iua(cmd) != IUA_FF { return None; }
            let u = ff_unit(bus_id);
            let at: i32 = if f == HFE_FF_READ { 0 } else if f == MFE_FF_READ { 8 } else { -1 };
            if u < 1 || at < 0 { return None; }
            let mut d = [0u16; 13];
            self.crew_dscrt(u as usize, &mut d);
            for i in 0..n {
                out[i] = if (i as i32) >= at && (i as i32) < at + 13 { d[i - at as usize] } else { 0 };
            }
            if at == 0 {
                let mut b = [0u16; 36];
                self.crew_aid_hfe(u as usize, &mut b, 36);
                for i in 21..n { if i < 36 { out[i] = b[i]; } }
            }
            return Some(out);
        }
        // landaids_init/vehdyn_advance/publish: vehdyn-tier
        let iua = cmd_iua(cmd);
        let f = cmd & 0x3ffff;
        if iua == IUA_FF {
            let u = ff_unit(bus_id);
            if (1..=3).contains(&u) && f == IMU_READ {
                self.imu_read(u as usize, &mut out, n);
                self.ff_reads += 1;
                return Some(out);
            }
            if (1..=4).contains(&u) && f == ADTA_READ {
                // adta_words headless: six zeros
                self.ff_reads += 1;
                return Some(out);
            }
            if (1..=3).contains(&u) && f == MLS_READ {
                // landaids_mls headless: three zeros
                self.ff_reads += 1;
                return Some(out);
            }
            if (1..=3).contains(&u) && f == TACAN_RA_READ {
                // landaids_tacan_ra headless: seven zeros
                self.ff_reads += 1;
                return Some(out);
            }
            if (1..=3).contains(&u) && f == GPS_READ {
                self.gps[u as usize].reads += 1;
                if !self.gps_words(u as usize) { return None; }
                self.ff_reads += 1;
                return Some(out);
            }
            if f == STU_READ && startrk_unit(u) != 0 && n >= 3 {
                self.ff_reads += 1;
                return Some(out);
            }
            // FF3's Ku radar read needs a target list: vehdyn-tier, never headless
            if (1..=3).contains(&u) && f == IMU_DSCRT {
                for i in 0..n { out[i] = if i == 0 { self.imu_discretes() } else { 0 }; }
                self.ff_reads += 1;
                return Some(out);
            }
            if u >= 1 {
                if self.readback(false, u as usize, f, n, &mut out) {
                    self.ff_reads += 1;
                    return Some(out);
                }
                if f == HFE_FF_READ {
                    let b = self.ff_hfe(u as usize);
                    for i in 0..n { out[i] = if i < 36 { b[i] } else { 0 }; }
                    self.ff_reads += 1;
                    return Some(out);
                }
                if f == MFE_FF_READ {
                    let b = self.ff_mfe(u as usize);
                    for i in 0..n { out[i] = if i < 21 { b[i] } else { 0 }; }
                    self.ff_reads += 1;
                    return Some(out);
                }
            }
        } else if iua == IUA_FA {
            let u = fa_unit(bus_id);
            if u >= 1 {
                if self.readback(true, u as usize, f, n, &mut out) {
                    self.fa_reads += 1;
                    return Some(out);
                }
                if f == HFE_FA_READ {
                    let b = self.fa_hfe(u as usize);
                    for i in 0..n { out[i] = if i < 54 { b[i] } else { 0 }; }
                    self.fa_reads += 1;
                    return Some(out);
                }
                if f == MFE_FA_READ {
                    let b = self.fa_mfe(u as usize);
                    for i in 0..n { out[i] = if i < 34 { b[i] } else { 0 }; }
                    self.fa_reads += 1;
                    return Some(out);
                }
            }
            if u >= 3 && f == PC_FA_READ {
                out[0] = (OMS_PC_BURNING as f64 * 0.0 /* vehdyn_oms_thrust */) as u16;
                self.fa_reads += 1;
                return Some(out);
            }
        }
        None
    }

    /// BITE 4 ("the output read-back at an OPS transition", FIOGNIPG.asm):
    /// each frame returns the latched SET state of the channels CGBOBF reads.
    fn readback(&self, fa: bool, k: usize, f: u32, n: usize, out: &mut [u16]) -> bool {
        let o = if fa { &self.fa_out[k] } else { &self.ff_out[k] };
        let w: Vec<u16> = if !fa {
            match f {
                0x08543 => vec![o[5][0], 0, o[13][0], 0],
                0x08583 => vec![o[13][0], 0, o[2][0], 0],
                0x085C3 => vec![o[2][0], 0, o[10][0], 0],
                0x08601 => vec![o[10][0]],
                0x083EA => vec![o[2][1], o[2][2], o[2][1], o[2][2], o[5][1], 0, o[5][1], 0,
                                o[10][1], o[10][2], o[10][1], o[10][2]],
                _ => return false,
            }
        } else {
            match f {
                0x08545 => vec![o[2][0], o[2][1], 0, 0, o[7][0], o[7][1]],
                0x085CB => vec![o[7][0], o[7][1], o[7][2], 0, 0, 0, o[10][0], o[10][1], 0, 0,
                                o[12][0], o[12][1]],
                0x08707 => vec![o[12][0], o[12][1], o[12][2], 0, 0, 0, o[15][0], o[15][1]],
                0x087C3 => vec![o[15][0], o[15][1], o[15][2], 0],
                _ => return false,
            }
        };
        for i in 0..n { out[i] = if i < w.len() { w[i] } else { 0 }; }
        true
    }

    /// Stock `mdmdev_report()`'s stderr lines (the sibling reports print
    /// nothing headless; the IMU-platform lines need vehdyn).
    pub fn report_lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.dl_frames > 0 {
            v.push(format!("mdmdev: {} downlist frame(s) sent to the ground", self.dl_frames));
        }
        if self.uplink_heard {
            v.push(format!(
                "mdmdev: NSP1 uplink -- {} buffer(s), {} command word(s) delivered, {} still queued",
                self.uplink_buffers, self.uplink_words, self.uplink_count));
        }
        if self.fc_calls > 0 {
            v.push(format!(
                "mdmdev: {} flight-instrument message(s) heard on FC1-4, {} sent to the displays",
                self.fc_calls, self.fc_sent));
        }
        if !self.enabled { return v; }
        v.push(format!(
            "mdmdev: healthy vehicle at rest -- {} forward and {} aft MDM read(s) answered, \
             {} and {} write(s) taken; IMU reads {}/{}/{}, commands {}/{}/{}; \
             GPS reads {}/{}/{}, writes {}/{}/{}",
            self.ff_reads, self.fa_reads, self.ff_writes, self.fa_writes,
            self.imu[1].reads, self.imu[2].reads, self.imu[3].reads,
            self.imu[1].writes, self.imu[2].writes, self.imu[3].writes,
            self.gps[1].reads, self.gps[2].reads, self.gps[3].reads,
            self.gps[1].writes, self.gps[2].writes, self.gps[3].writes));
        v
    }
}

// `downlist_tap` cannot hold &mut Bus during frame assembly without a split
// borrow; the frame goes through this side channel, drained by the caller's