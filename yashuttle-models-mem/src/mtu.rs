//! Rust port of yaGPC2 `mtumodel.c` — the in-process Master Timing Unit
//! (ragc #48 row 13, batch sw-150).
//!
//! One model instance owns all state; stock's process-wide statics (env
//! caches, wire ring, census, `mtuTheModel`) are per-instance here. The
//! port is single-threaded: stock's pthread mutex, `__atomic` counters and
//! `__thread` scalars collapse to plain fields (`tl_*` keeps the same
//! set/read discipline), which is byte-identical for any sequential caller.
//!
//! Scope delegated to other tier crates / skipped (see NOTES):
//! * device models behind the MDMs (mdmdev/valve/eiu/mec/lps reply paths):
//!   never reached by any fixture command; the hooks are explicit `false`
//!   returns (`Devices` below) matching stock's default-environment answers.
//! * `YAGPC_MTU_RING` event ring + `mtumodel_dump_ring`: a diagnostic ring
//!   with no feedback into model state; omitted with a reachability note.

use crate::fcbustable::{FC_BUS_COMMANDS, FC_BUS_READS};

pub const CMD_SYNC: u32 = 0x8000_0000; // busword.h YAGPC_BUSWORD_CMD_SYNC

const MTU_IUA: u32 = 10;
const MTU_READ_CMD: u32 = 0x024C26;
const MTU_BUS_FIRST: i32 = 10;
const MTU_BUS_LAST: i32 = 23;
const MTU_SYNC_FIRST: i32 = 12;
const MTU_WORDS: usize = 7;
const MTU_BUS_WORD_US_DEFAULT: f64 = 33.0;
const FF_NSP1_PWR: u32 = 0x132;
const FF_REPLY_MAX: usize = 64;
const FF_BITE_WORDS: usize = 4;
const FF_BITE_REPLY: [u16; FF_BITE_WORDS] = [0x3200, 0x0000, 0xCE00, 0x0000];
const MTU_READERS: usize = 6;
const MTU_NBUS: usize = (MTU_BUS_LAST - MTU_BUS_FIRST + 1) as usize; // 14
const MTU_CARRY_MAX: usize = 2 * FF_REPLY_MAX + 8;
const MTU_LISTENING_US: f64 = 1000.0;
const MTU_WL: usize = 2048;
const MTU_WL_CONTINUE_US: f64 = 100.0;
const MTU_ECHO_MARGIN_US: f64 = 200.0;

pub const XMIT_WORD: u8 = 0;
pub const XMIT_CMD: u8 = 1;
pub const RECV_WORD: u8 = 2;
pub const RECV_POLL: u8 = 3;

#[derive(Default, Clone, Copy)]
pub struct Out {
    pub xmit_ok: bool,
    pub poll_available: bool,
    pub recv_available: bool,
    pub recv_word: u32,
}

/* --------------------------------------------------------------------- *
 * ENV switches — stock reads each once at first use and caches it for
 * the process; here "first use" is per model (fixtures set ENV before any
 * model call, so the two coincide).
 * --------------------------------------------------------------------- */
fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}
fn is_set(name: &str) -> bool {
    getenv(name).is_some()
}

#[derive(Default)]
struct Env {
    atomic: Option<bool>,
    word_us: Option<f64>,
    sensors: Option<bool>,
    ff_mdm_off: Option<bool>,
    any_iua: Option<bool>,
    answer_unnamed: Option<bool>,
    diag: Option<bool>,
    echo_expire: Option<bool>,
    census: Option<bool>,
    iuar_local: Option<bool>,
    wirelog: Option<bool>,
    locked: Option<bool>,
    echo_stale_us: Option<f64>,
    skew_us: Option<f64>,
    skew_after_us: Option<f64>,
    met_epoch: Option<f64>,
    fc_check: Option<bool>,
    fc_check_said: i64,
}

fn env_default_on(name: &str) -> bool {
    match getenv(name) {
        None => true,
        Some(v) => {
            let l = v.to_ascii_lowercase();
            !(l == "0" || l == "off" || l == "no" || l == "false")
        }
    }
}

impl Env {
    fn atomic(&mut self) -> bool {
        self.atomic.get_or_insert_with(|| is_set("YAGPC_MTU_ATOMIC")).to_owned()
    }
    fn word_us(&mut self) -> f64 {
        if self.word_us.is_none() {
            let mut us = MTU_BUS_WORD_US_DEFAULT;
            if let Some(e) = getenv("YAGPC_MTU_WORD_US") {
                if let Some(v) = atof(&e) {
                    if v > 0.0 {
                        us = v;
                    }
                }
            }
            self.word_us = Some(us);
        }
        self.word_us.unwrap()
    }
    fn sensors(&mut self) -> bool {
        if self.sensors.is_none() {
            let v = env_default_on("YAGPC_FC_SENSORS");
            self.sensors = Some(v);
        }
        self.sensors.unwrap()
    }
    fn ff_mdm_off(&mut self) -> bool {
        if self.ff_mdm_off.is_none() {
            let v = !env_default_on("YAGPC_FC_MDM");
            self.ff_mdm_off = Some(v);
        }
        self.ff_mdm_off.unwrap()
    }
    fn any_iua(&mut self) -> bool {
        if self.any_iua.is_none() {
            let v = env_default_on("YAGPC_FC_ANY_IUA");
            self.any_iua = Some(v);
        }
        self.any_iua.unwrap()
    }
    fn answer_unnamed(&mut self) -> bool {
        if self.answer_unnamed.is_none() {
            let v = env_default_on("YAGPC_FC_ANSWER_UNNAMED");
            self.answer_unnamed = Some(v);
        }
        self.answer_unnamed.unwrap()
    }
    fn diag(&mut self) -> bool {
        if self.diag.is_none() {
            let v = match getenv("YAGPC_MTU_DIAG") {
                Some(e) => !e.is_empty() && e != "0" && e != "off",
                None => false,
            };
            self.diag = Some(v);
        }
        self.diag.unwrap()
    }
    fn echo_expire(&mut self) -> bool {
        if self.echo_expire.is_none() {
            let v = env_default_on("YAGPC_MTU_ECHO_EXPIRE");
            self.echo_expire = Some(v);
        }
        self.echo_expire.unwrap()
    }
    fn census(&mut self) -> bool {
        self.census.get_or_insert_with(|| is_set("YAGPC_MTU_CENSUS")).to_owned()
    }
    fn iuar_local(&mut self) -> bool {
        self.iuar_local.get_or_insert_with(|| is_set("YAGPC_MTU_IUAR")).to_owned()
    }
    fn wirelog(&mut self) -> bool {
        if self.wirelog.is_none() {
            let v = env_default_on("YAGPC_MTU_WIRELOG");
            self.wirelog = Some(v);
        }
        self.wirelog.unwrap()
    }
    fn locked(&mut self) -> bool {
        if self.locked.is_none() {
            let v = env_default_on("YAGPC_MTU_LOCKED");
            self.locked = Some(v);
        }
        self.locked.unwrap()
    }
    fn echo_stale_us(&mut self) -> f64 {
        if self.echo_stale_us.is_none() {
            let mut us = 5000.0;
            if let Some(e) = getenv("YAGPC_MTU_ECHO_STALE_US") {
                if let Some(v) = atof(&e) {
                    if v >= 0.0 {
                        us = v;
                    }
                }
            }
            self.echo_stale_us = Some(us);
        }
        self.echo_stale_us.unwrap()
    }
    fn skew(&mut self) -> (f64, f64) {
        if self.skew_us.is_none() {
            let skew = getenv("YAGPC_MTU_SKEW").and_then(|e| atof(&e)).unwrap_or(0.0) * 1.0e6;
            let after = getenv("YAGPC_MTU_SKEW_AT")
                .and_then(|e| atof(&e))
                .unwrap_or(0.0)
                * 1.0e6;
            self.skew_us = Some(skew);
            self.skew_after_us = Some(after);
        }
        (self.skew_us.unwrap(), self.skew_after_us.unwrap())
    }
    fn met_epoch(&mut self) -> f64 {
        if self.met_epoch.is_none() {
            let mut met = -1.0;
            if let Some(e) = getenv("YAGPC_MTU_MET_EPOCH") {
                if !e.is_empty() {
                    if let Some(v) = atof(&e) {
                        met = v;
                    }
                }
            }
            self.met_epoch = Some(met);
        }
        self.met_epoch.unwrap()
    }
    fn fc_check_on(&mut self) -> bool {
        self.fc_check.get_or_insert_with(|| is_set("YAGPC_FC_CHECK")).to_owned()
    }
}

/// C `atof` on a whole token: parses a prefix, returns None for no digits.
pub(crate) fn atof(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let mut end = t.len();
    while end > 0 {
        if let Ok(v) = t[..end].parse::<f64>() {
            if !v.is_nan() && !v.is_infinite() {
                return Some(v);
            }
        }
        end -= 1;
    }
    None
}
fn atoi(s: &str) -> i32 {
    // C atoi: leading ws, optional sign, digits, stop.
    let t = s.trim_start();
    let mut chars = t.char_indices().peekable();
    let mut end = 0;
    if let Some((_, c)) = chars.peek() {
        if *c == '+' || *c == '-' {
            end = 1;
        }
    }
    for (i, c) in chars {
        if i < end || !c.is_ascii_digit() {
            break;
        }
        end = i + c.len_utf8();
    }
    t[..end].parse::<i32>().unwrap_or(0)
}

/* --------------------------------------------------------------------- *
 * Survey names/lengths — fc_sym()
 * --------------------------------------------------------------------- */
fn fc_sym(cmd: u32) -> Option<(&'static str, i32)> {
    let cmd = cmd & 0xff_ffff;
    for (c, w, s) in FC_BUS_READS {
        if *c == cmd {
            return Some((s, *w));
        }
    }
    for (c, s) in FC_BUS_COMMANDS {
        if *c == cmd {
            return Some((s, 0)); // a command, not a read
        }
    }
    None
}

fn ff_bite4_named(cmd: u32) -> bool {
    const NAMED: [u32; 4] = [
        (10 << 19) | 0x1_C581,
        (10 << 19) | 0x1_F981,
        (12 << 19) | 0x1_D9E1,
        (12 << 19) | 0x1_F9E1,
    ];
    NAMED.iter().any(|n| *n == (cmd & 0xff_ffff))
}

const FF_MDM_READS: [(u32, i32); 6] = [
    (0x5082c5, 21),
    (0x508543, 4),
    (0x531555, 1),
    (0x6082a5, 34),
    (0x608545, 6),
    (0x631555, 1),
];

fn cmd_iua(c: u32) -> u32 {
    (c >> 19) & 0x1f
}
fn cmd_field(c: u32) -> u32 {
    c & 0x7_ffff
}

/// gmtime_r(): (year, tm_yday 0-based, hour, min, sec) from Unix seconds.
pub(crate) fn gmtime(sec: i64) -> (i64, u32, u32, u32, u32) {
    let days = sec.div_euclid(86_400);
    let sod = sec.rem_euclid(86_400);
    let (y, _, _) = civil_from_days(days);
    let yday = days - days_from_civil(y, 1, 1);
    (
        y,
        yday as u32,
        (sod / 3600) as u32,
        ((sod % 3600) / 60) as u32,
        (sod % 60) as u32,
    )
}

/// Howard Hinnant's civil_from_days (proleptic Gregorian, days since 1970).
fn civil_from_days(z0: i64) -> (i64, u32, u32) {
    let z = z0 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0,399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0,365]
    let mp = (5 * doy + 2) / 153; // [0,11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1,31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// days_from_civil, the exact inverse of civil_from_days.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/* --------------------------------------------------------------------- *
 * Devices behind the MDMs.  Their own models live in their own tier
 * crates; none of this crate's fixtures commands them, so the stock
 * default-environment answers are the correct answers here.
 * --------------------------------------------------------------------- */
pub(crate) struct Devices;

impl Devices {
    fn lps_owns(&self, bus_id: i32, cmd: u32) -> bool {
        // lpsmodel.c: launch data buses LB1/LB2, ground IUA 17.
        (bus_id == 12 || bus_id == 13) && cmd_iua(cmd) == 17
    }
    fn lps_read_words(&self, _cmd: u32, _armed: i32) -> i32 {
        0
    }
    fn lps_is_transmit(&self, _cmd: u32) -> bool {
        false
    }
    fn lps_transmit_words(&self, _cmd: u32) -> i32 {
        0
    }
    fn eiu_engine(&self, bus_id: i32, cmd: u32) -> i32 {
        // eiumodel.c: engines 1..3 behind buses 14-17 at IUAs 17/23/24.
        if bus_id < 14 || bus_id > 17 {
            return 0;
        }
        match cmd_iua(cmd) {
            17 => 1,
            23 => 2,
            24 => 3,
            _ => 0,
        }
    }
    fn eiu_is_command(&self, _cmd: u32) -> bool {
        false
    }
    fn eiu_read_words(&self, _bus_id: i32, _cmd: u32, _armed: i32) -> i32 {
        0
    }
    fn mec_owns(&self, bus_id: i32, cmd: u32) -> bool {
        // mecmodel.c: MEC1/MEC2 at IUA 18/20 on FC buses.
        (14..=17).contains(&bus_id) && matches!(cmd_iua(cmd), 18 | 20)
    }
    fn mec_words(&self, _cmd: u32) -> i32 {
        0
    }
    fn mdmdev_reply(&self, _bus_id: i32, _cmd: u32, _n: usize, _t_us: f64) -> Option<Vec<u16>> {
        None // stock: no YAGPC_MDM_DEVICES, no crew panel => false
    }
    fn mdmdev_capturing(&self) -> bool {
        false
    }
    fn mdmdev_fc_relay(&self) -> bool {
        false
    }
    fn vehdyn_set_gmt_zero(&self, _unix_at_zero: f64) {}
}

#[derive(Default, Clone, Copy)]
struct WireEnt {
    us: f64,
    word: u32,
    issuer: i32,
}

pub struct MtuModel {
    /* caller-supplied scalars (stock held pointers; values are copied) */
    clock_us: Option<f64>,
    epoch_sec: Option<f64>,
    offset_us: Option<f64>,
    shared_us: f64,
    base_us: f64,
    have_base: bool,
    armed_words: i32,

    reply: [[[u16; FF_REPLY_MAX]; MTU_READERS]; MTU_NBUS],
    head: [[i32; MTU_READERS]; MTU_NBUS],
    count: [[i32; MTU_READERS]; MTU_NBUS],
    sent: [[i32; MTU_READERS]; MTU_NBUS],
    carry: [[[u32; MTU_CARRY_MAX]; MTU_READERS]; MTU_NBUS],
    carry_left: [[i32; MTU_READERS]; MTU_NBUS],
    carry_head: [[i32; MTU_READERS]; MTU_NBUS],
    carry_us: [[f64; MTU_READERS]; MTU_NBUS],
    last_look_us: [[f64; MTU_READERS]; MTU_NBUS],
    issuer: i32,

    wl: [Vec<WireEnt>; MTU_NBUS],
    wl_n: [u64; MTU_NBUS],
    wl_cur: [[u64; MTU_READERS]; MTU_NBUS],
    wl_arm_us: [[f64; MTU_READERS]; MTU_NBUS],
    wl_taken_us: [[f64; MTU_READERS]; MTU_NBUS],
    wl_look_us: [[f64; MTU_READERS]; MTU_NBUS],
    wl_put: i64,
    wl_taken: i64,
    wl_before_arm: i64,
    wl_overrun: i64,
    wl_cut: i64,
    wl_fresh: i64,
    wl_continued: i64,
    wl_late_max_us: f64,
    carried: i64,
    carry_dropped: i64,
    carried_cmds: i64,
    carry_expired: i64,
    mdm: [[i32; MTU_READERS]; MTU_NBUS],
    bite: [[[u16; FF_BITE_WORDS]; MTU_READERS]; MTU_NBUS],
    bite_left: [[i32; MTU_READERS]; MTU_NBUS],
    mdm_data: [[u16; FF_REPLY_MAX]; MTU_NBUS],
    mdm_total: [i32; MTU_NBUS],
    mdm_has_data: [bool; MTU_NBUS],
    out_cmd: [u32; MTU_NBUS],
    out_want: [i32; MTU_NBUS],
    out_have: [i32; MTU_NBUS],
    out_issuer: [i32; MTU_NBUS],
    out_buf: [[u16; 32]; MTU_NBUS],
    echo_pending: [[bool; MTU_READERS]; MTU_NBUS],
    echo_cmd: [u32; MTU_NBUS],
    wire_us: [f64; MTU_NBUS],
    xfer_words: [i32; MTU_NBUS],
    cut_cmdr: [u64; MTU_NBUS],
    cut_listeners: [u64; MTU_NBUS],
    cut_both: [u64; MTU_NBUS],
    cut_hist: [[u64; 6]; MTU_NBUS],
    commander: [i32; MTU_NBUS],
    last_bus: usize,
    commands: i64,
    reads: i64,
    words_out: i64,
    listener_words: i64,
    nsp_reads: i64,
    bite_reads: i64,
    rtwd_reads: i64,
    race_shared: u64,
    race_armed: u64,
    race_checks: u64,
    iuar_local: u64,
    echo_expired: u64,
    cmd_seen: Vec<u32>,
    cmd_count: Vec<u64>,
    mdmrt_armed: [u64; 6],
    mdmrt_unnamed: u64,

    /* stock __thread scalars: single-threaded port keeps them as fields */
    tl_shared: f64,
    tl_armed: i32,
    tl_set: i32,

    /* stock fprintf(stderr,...) sinks, drained by the driver as REPORT */
    pub stderr_lines: Vec<String>,

    env: Env,
    dev: Devices,
    mtutrace_cap: Option<i64>,
    mtutrace_n: i64,
    declined_seen: Vec<u32>,
    unanswered_said: Vec<u32>,
}

// stock's __thread initial values
const TL_INIT: f64 = -2.0;

impl MtuModel {
    pub fn create() -> Box<MtuModel> {
        let m = MtuModel {
            clock_us: None,
            epoch_sec: None,
            offset_us: None,
            shared_us: -1.0,
            base_us: 0.0,
            have_base: false,
            armed_words: -1,
            reply: [[[0; FF_REPLY_MAX]; MTU_READERS]; MTU_NBUS],
            head: [[0; MTU_READERS]; MTU_NBUS],
            count: [[0; MTU_READERS]; MTU_NBUS],
            sent: [[0; MTU_READERS]; MTU_NBUS],
            carry: [[[0; MTU_CARRY_MAX]; MTU_READERS]; MTU_NBUS],
            carry_left: [[0; MTU_READERS]; MTU_NBUS],
            carry_head: [[0; MTU_READERS]; MTU_NBUS],
            carry_us: [[0.0; MTU_READERS]; MTU_NBUS],
            last_look_us: [[0.0; MTU_READERS]; MTU_NBUS],
            issuer: 0,
            wl: std::array::from_fn(|_| Vec::new()),
            wl_n: [0; MTU_NBUS],
            wl_cur: [[0; MTU_READERS]; MTU_NBUS],
            wl_arm_us: [[0.0; MTU_READERS]; MTU_NBUS],
            wl_taken_us: [[0.0; MTU_READERS]; MTU_NBUS],
            wl_look_us: [[0.0; MTU_READERS]; MTU_NBUS],
            wl_put: 0,
            wl_taken: 0,
            wl_before_arm: 0,
            wl_overrun: 0,
            wl_cut: 0,
            wl_fresh: 0,
            wl_continued: 0,
            wl_late_max_us: 0.0,
            carried: 0,
            carry_dropped: 0,
            carried_cmds: 0,
            carry_expired: 0,
            mdm: [[0; MTU_READERS]; MTU_NBUS],
            bite: [[[0; FF_BITE_WORDS]; MTU_READERS]; MTU_NBUS],
            bite_left: [[0; MTU_READERS]; MTU_NBUS],
            mdm_data: [[0; FF_REPLY_MAX]; MTU_NBUS],
            mdm_total: [0; MTU_NBUS],
            mdm_has_data: [false; MTU_NBUS],
            out_cmd: [0; MTU_NBUS],
            out_want: [0; MTU_NBUS],
            out_have: [0; MTU_NBUS],
            out_issuer: [0; MTU_NBUS],
            out_buf: [[0; 32]; MTU_NBUS],
            echo_pending: [[false; MTU_READERS]; MTU_NBUS],
            echo_cmd: [0; MTU_NBUS],
            wire_us: [-1.0; MTU_NBUS],
            xfer_words: [0; MTU_NBUS],
            cut_cmdr: [0; MTU_NBUS],
            cut_listeners: [0; MTU_NBUS],
            cut_both: [0; MTU_NBUS],
            cut_hist: [[0; 6]; MTU_NBUS],
            commander: [0; MTU_NBUS],
            last_bus: 0,
            commands: 0,
            reads: 0,
            words_out: 0,
            listener_words: 0,
            nsp_reads: 0,
            bite_reads: 0,
            rtwd_reads: 0,
            race_shared: 0,
            race_armed: 0,
            race_checks: 0,
            iuar_local: 0,
            echo_expired: 0,
            cmd_seen: Vec::new(),
            cmd_count: Vec::new(),
            mdmrt_armed: [0; 6],
            mdmrt_unnamed: 0,
            tl_shared: TL_INIT,
            tl_armed: -2,
            tl_set: 0,
            stderr_lines: Vec::new(),
            env: Env::default(),
            dev: Devices,
            mtutrace_cap: None,
            mtutrace_n: 0,
            declined_seen: Vec::new(),
            unanswered_said: Vec::new(),
        };
        Box::new(m)
    }

    fn e(&mut self, s: String) {
        self.stderr_lines.push(s);
    }

    pub fn set_clock(&mut self, v: Option<f64>) {
        self.clock_us = v;
    }
    pub fn set_epoch(&mut self, v: Option<f64>) {
        self.epoch_sec = v;
    }
    pub fn set_clock_offset(&mut self, v: Option<f64>) {
        self.offset_us = v;
    }
    pub fn set_shared_us(&mut self, shared_us: f64) {
        self.shared_us = shared_us;
        self.tl_shared = shared_us;
        self.tl_set |= 1;
    }
    pub fn set_armed_words(&mut self, words: i32) {
        self.armed_words = words;
        self.tl_armed = words;
        self.tl_set |= 2;
    }
    pub fn locked_mode(&mut self) -> bool {
        self.env.locked()
    }
    pub fn bus_mask(&mut self) -> u32 {
        let mut mask = 0u32;
        let (first, last) = if self.env.ff_mdm_off() {
            (20, 22)
        } else {
            (MTU_SYNC_FIRST, MTU_BUS_LAST)
        };
        let mut b = first;
        while b <= last && b < 32 {
            mask |= 1 << (b as u32);
            b += 1;
        }
        mask
    }
    pub fn owns_bus(bus_id: i32) -> bool {
        if bus_id == 18 || bus_id == 19 {
            return false; // mass memory
        }
        (MTU_BUS_FIRST..=MTU_BUS_LAST).contains(&bus_id)
    }

    pub fn unix_now(&mut self) -> f64 {
        let epoch = match self.epoch_sec {
            Some(e) if e > 0.0 => e,
            _ => return -1.0,
        };
        let off = self.offset_us.unwrap_or(0.0);
        let epoch_us = if !self.env.ff_mdm_off() && self.shared_us >= 0.0 {
            self.shared_us + if self.have_base { self.base_us } else { off }
        } else {
            self.clock_us.unwrap_or(0.0) + off
        };
        epoch + epoch_us / 1e6
    }

    pub fn unix_at(&mut self, shared_us: f64) -> f64 {
        let epoch = match self.epoch_sec {
            Some(e) if e > 0.0 => e,
            _ => return -1.0,
        };
        if shared_us < 0.0 || self.env.ff_mdm_off() {
            return self.unix_now();
        }
        let epoch_us =
            shared_us + if self.have_base { self.base_us } else { self.offset_us.unwrap_or(0.0) };
        epoch + epoch_us / 1e6
    }

    fn mdm_time_us(&self) -> f64 {
        if self.shared_us >= 0.0 {
            self.shared_us
        } else {
            self.clock_us.unwrap_or(-1.0)
        }
    }

    /* ---- time word layout ---- */
    fn bcd_pack(value: u32, tens_bits: u32, ones_bits: u32, shift: &mut u32) -> u32 {
        let tens = (value / 10) & ((1u32 << tens_bits) - 1);
        let ones = (value % 10) & ((1u32 << ones_bits) - 1);
        *shift -= tens_bits;
        let mut out = tens << *shift;
        *shift -= ones_bits;
        out |= ones << *shift;
        out
    }

    fn mtu_time_words(days: u32, hr: u32, min: u32, sec: u32, eighths: u32) -> [u16; 3] {
        let mut shift = 16u32;
        let mut dyhr = 0u32;
        shift -= 2;
        dyhr |= ((days / 100) & 0x3) << shift;
        shift -= 4;
        dyhr |= (((days / 10) % 10) & 0xf) << shift;
        shift -= 4;
        dyhr |= ((days % 10) & 0xf) << shift;
        shift -= 2;
        dyhr |= ((hr / 10) & 0x3) << shift;
        shift -= 4;
        dyhr |= ((hr % 10) & 0xf) << shift;
        let mut s2 = 16u32;
        let mut mnsc = 0u32;
        mnsc |= Self::bcd_pack(min, 3, 4, &mut s2);
        mnsc |= Self::bcd_pack(sec, 3, 4, &mut s2);
        [dyhr as u16, mnsc as u16, (eighths & 0x1fff) as u16]
    }

    fn skew_us(&mut self) -> f64 {
        let (skew, after) = self.env.skew();
        if skew == 0.0 {
            return 0.0;
        }
        let now = if self.shared_us >= 0.0 {
            self.shared_us
        } else {
            self.clock_us.unwrap_or(0.0)
        };
        if now >= after {
            skew
        } else {
            0.0
        }
    }

    fn mtu_fill_time(&mut self, b: usize) {
        let ff_off = self.env.ff_mdm_off();
        let (us, epoch_us);
        if !ff_off && self.shared_us >= 0.0 {
            if !self.have_base {
                self.base_us = self.offset_us.unwrap_or(0.0);
                self.have_base = true;
            }
            us = self.shared_us + self.base_us;
            epoch_us = us;
        } else {
            let u = self.clock_us.unwrap_or(0.0);
            us = u;
            epoch_us = u + self.offset_us.unwrap_or(0.0);
        }
        let mtu_epoch_us = self.mdm_time_us();
        if let Some(ep) = self.epoch_sec {
            if ep > 0.0 && mtu_epoch_us >= 0.0 {
                self.dev.vehdyn_set_gmt_zero(ep + (epoch_us - mtu_epoch_us) / 1e6);
            }
        }
        let mut us = us + self.skew_us();
        let epoch_us = epoch_us + self.skew_us();
        if us < 0.0 {
            us = 0.0;
        }
        let (eighths, sec, min, hr, days);
        let mut unix_now = -1.0;
        let epoch_on = matches!(self.epoch_sec, Some(e) if e > 0.0);
        if epoch_on {
            let ep = self.epoch_sec.unwrap();
            let t = ep + epoch_us / 1e6;
            unix_now = t;
            let whole = t.floor();
            let (_, yday, h, mi, s) = gmtime(whole as i64);
            eighths = ((t - whole) * 8000.0) as u32 % 8000;
            sec = s % 60; // a leap second reads as :59
            min = mi;
            hr = h;
            days = (yday + 1) as u32;
        } else {
            let total_eighths = (us / 125.0) as u64;
            eighths = (total_eighths % 8000) as u32;
            let total_sec = total_eighths / 8000;
            sec = (total_sec % 60) as u32;
            let total_min = total_sec / 60;
            min = (total_min % 60) as u32;
            let total_hr = total_min / 60;
            hr = (total_hr % 24) as u32;
            days = ((total_hr / 24) % 400) as u32;
        }
        let gmt_w = Self::mtu_time_words(days, hr, min, sec, eighths);
        let mut met_w = [0u16; 3];
        {
            let met_epoch = self.env.met_epoch();
            if met_epoch > 0.0 && unix_now >= met_epoch {
                let met = unix_now - met_epoch;
                let total_eighths = (met * 8000.0) as u64;
                let total_sec = total_eighths / 8000;
                met_w = Self::mtu_time_words(
                    (total_sec / 86_400) as u32,
                    (total_sec / 3600 % 24) as u32,
                    (total_sec / 60 % 60) as u32,
                    (total_sec % 60) as u32,
                    (total_eighths % 8000) as u32,
                );
            }
        }
        for r in 0..MTU_READERS {
            self.reply[b][r] = [0; FF_REPLY_MAX];
        }
        for r in 0..MTU_READERS {
            self.mtu_carry_take(b, r);
        }
        for r in 0..MTU_READERS {
            for k in 0..3 {
                self.reply[b][r][k] = gmt_w[k];
                self.reply[b][r][3 + k] = met_w[k];
            }
            self.head[b][r] = 0;
            self.sent[b][r] = 0;
            self.count[b][r] = MTU_WORDS as i32;
            self.mdm[b][r] = 0;
            self.bite_left[b][r] = 0;
        }
        self.last_bus = b;
        self.reads += 1;
    }

    /* ---- carry / backlog ---- */
    fn mdm_word(&self, b: usize, r: usize) -> u16 {
        if !self.mdm_has_data[b] {
            return 0;
        }
        let i = self.mdm_total[b] - self.mdm[b][r];
        if (0..FF_REPLY_MAX as i32).contains(&i) {
            self.mdm_data[b][i as usize]
        } else {
            0
        }
    }

    fn mtu_carry_take(&mut self, b: usize, r: usize) {
        if self.env.ff_mdm_off() {
            return;
        }
        if r == 0 || r as i32 == self.commander[b] || r as i32 == self.issuer {
            return;
        }
        let mut n: usize = 0;
        if self.carry_left[b][r] > 0 {
            if self.carry_head[b][r] > 0 {
                let (h, l) = (self.carry_head[b][r] as usize, self.carry_left[b][r] as usize);
                self.carry[b][r].copy_within(h..h + l, 0);
            }
            n = self.carry_left[b][r] as usize;
        }
        let mut had = n;
        let want = (if self.echo_pending[b][r] { 1 } else { 0 })
            + self.count[b][r]
            + self.bite_left[b][r]
            + self.mdm[b][r];
        if self.echo_pending[b][r] {
            let stale = self.env.echo_stale_us();
            let listening = self.shared_us >= 0.0
                && self.wire_us[b] >= 0.0
                && self.last_look_us[b][r] > 0.0
                && self.wire_us[b] - self.last_look_us[b][r] <= MTU_LISTENING_US
                && self.shared_us - self.wire_us[b] <= stale;
            if !listening {
                return;
            }
        }
        if want <= 0 {
            return;
        }
        if n + want as usize > MTU_CARRY_MAX {
            self.carry_dropped += 1;
            n = 0;
            had = 0;
        }
        if self.echo_pending[b][r] {
            self.carry[b][r][n] = self.echo_cmd[b] | CMD_SYNC;
            n += 1;
            self.echo_pending[b][r] = false;
            self.carried_cmds += 1;
        }
        while self.count[b][r] > 0 && n < MTU_CARRY_MAX {
            self.carry[b][r][n] = self.reply[b][r][self.head[b][r] as usize] as u32;
            self.head[b][r] += 1;
            self.count[b][r] -= 1;
            n += 1;
        }
        while self.bite_left[b][r] > 0 && n < MTU_CARRY_MAX {
            self.carry[b][r][n] = self.bite[b][r][FF_BITE_WORDS - self.bite_left[b][r] as usize] as u32;
            self.bite_left[b][r] -= 1;
            n += 1;
        }
        while self.mdm[b][r] > 0 && n < MTU_CARRY_MAX {
            self.carry[b][r][n] = self.mdm_word(b, r) as u32;
            self.mdm[b][r] -= 1;
            n += 1;
        }
        if n == had {
            return;
        }
        self.carry_us[b][r] = self.shared_us;
        self.carry_left[b][r] = n as i32;
        self.carry_head[b][r] = 0;
        self.carried += 1;
    }

    /* ---- echo expiry, looks, wire log ---- */
    fn mtu_expire_echo(&mut self, b: usize, g: usize) {
        if !self.env.echo_expire() || self.env.ff_mdm_off() {
            return;
        }
        if !self.echo_pending[b][g]
            || self.wire_us[b] < 0.0
            || (self.tl_set & 1) == 0
            || self.tl_shared < 0.0
        {
            return;
        }
        let w = self.env.word_us();
        let mut gone = self.wire_us[b]
            + (1 + self.xfer_words[b].max(0)) as f64 * w
            + MTU_ECHO_MARGIN_US;
        let stale = self.env.echo_stale_us();
        if gone < self.wire_us[b] + stale {
            gone = self.wire_us[b] + stale;
        }
        if self.tl_shared <= gone {
            return;
        }
        self.echo_pending[b][g] = false;
        self.count[b][g] = 0;
        self.bite_left[b][g] = 0;
        self.mdm[b][g] = 0;
        self.echo_expired += 1;
        if self.env.diag() {
            self.e(format!(
                "ECHOX gpc={} bus={} cmd={:06x} late={:.1} us t={:.1}",
                g,
                b as i32 + MTU_BUS_FIRST,
                self.echo_cmd[b],
                self.tl_shared - self.wire_us[b],
                self.tl_shared
            ));
        }
    }

    fn mtu_note_look(&mut self, b: usize, g: usize) {
        if self.env.ff_mdm_off() || (self.tl_set & 1) == 0 || self.tl_shared < 0.0 {
            return;
        }
        if self.carry_left[b][g] > 0
            && self.tl_shared - self.carry_us[b][g] > self.env.echo_stale_us()
        {
            self.carry_left[b][g] = 0;
            self.carry_head[b][g] = 0;
            self.carry_expired += 1;
        }
        self.last_look_us[b][g] = self.tl_shared;
    }

    fn wl_active(&mut self, g: usize) -> bool {
        self.env.wirelog()
            && !self.env.ff_mdm_off()
            && g >= 1
            && self.shared_us >= 0.0
            && (self.tl_set & 1) != 0
            && self.tl_shared >= 0.0
    }

    fn wl_put(&mut self, b: usize, us: f64, word: u32, issuer: i32) {
        let e = WireEnt { us, word, issuer };
        let n = (self.wl_n[b] % MTU_WL as u64) as usize;
        if self.wl[b].len() < MTU_WL {
            self.wl[b].push(e);
        } else {
            self.wl[b][n] = e;
        }
        self.wl_n[b] += 1;
        self.wl_put += 1;
    }

    fn wl_next(&mut self, b: usize, g: usize) -> Option<WireEnt> {
        let mut cur = self.wl_cur[b][g];
        if cur > self.wl_n[b] {
            cur = self.wl_n[b];
        }
        if self.wl_n[b].wrapping_sub(cur) > MTU_WL as u64 {
            let skip = self.wl_n[b] - MTU_WL as u64 - cur;
            let oldest = self.wl[b]
                [((self.wl_n[b] - MTU_WL as u64) % MTU_WL as u64) as usize]
                .us;
            self.e(format!(
                "WLOVERRUN bus={} gpc={} skipped={} cur={} lastlook={:.1} arm={:.1} oldest-kept={:.1} now={:.1} -- {}",
                b as i32 + MTU_BUS_FIRST, g, skip, cur,
                self.wl_look_us[b][g], self.wl_arm_us[b][g], oldest, self.tl_shared,
                if self.wl_arm_us[b][g] > oldest { "none of it was for this reader" } else { "SOME MAY HAVE BEEN WANTED" }
            ));
            cur = self.wl_n[b] - MTU_WL as u64;
            self.wl_overrun += 1;
        }
        while cur < self.wl_n[b] {
            let idx = (cur % MTU_WL as u64) as usize;
            let ent = self.wl[b][idx];
            if ent.issuer == g as i32 {
                cur += 1;
                continue;
            }
            if ent.us < self.wl_arm_us[b][g] {
                cur += 1;
                self.wl_before_arm += 1;
                continue;
            }
            self.wl_cur[b][g] = cur;
            return Some(ent);
        }
        self.wl_cur[b][g] = cur;
        None
    }

    pub fn note_arm(&mut self, gpc_id: i32, bus_id: i32, listen: bool, shared_us: f64) {
        if !self.env.wirelog() || !Self::owns_bus(bus_id) {
            return;
        }
        if gpc_id < 1 || gpc_id as usize >= MTU_READERS || !listen {
            return;
        }
        let b = (bus_id - MTU_BUS_FIRST) as usize;
        let g = gpc_id as usize;
        if self.wl_look_us[b][g] > 0.0
            && shared_us - self.wl_look_us[b][g] <= MTU_WL_CONTINUE_US
        {
            self.wl_continued += 1;
        } else {
            self.wl_arm_us[b][g] = shared_us;
            self.wl_fresh += 1;
            let mut c = self.wl_n[b];
            let lo = if c > MTU_WL as u64 { c - MTU_WL as u64 } else { 0 };
            while c > lo {
                let idx = ((c - 1) % MTU_WL as u64) as usize;
                if self.wl[b][idx].us >= shared_us {
                    c -= 1;
                } else {
                    break;
                }
            }
            if self.wl_cur[b][g] < c {
                self.wl_cur[b][g] = c;
            }
        }
        self.wl_look_us[b][g] = shared_us;
    }

    /* ---- decline / answer-length logic ---- */
    fn fc_check(&mut self, cmd: u32, armed: i32) {
        if !self.env.fc_check_on() || armed < 0 {
            return;
        }
        let (sym, want) = match fc_sym(cmd) {
            Some(s) => s,
            None => return,
        };
        if want < 0 || want == armed {
            return;
        }
        if self.env.fc_check_said < 40 {
            self.env.fc_check_said += 1;
            self.e(format!(
                "mtu: FCCHECK cmd={:06x} {:<9} armed {}, bus program arms {}",
                cmd & 0xff_ffff,
                sym,
                armed,
                want
            ));
        }
    }

    fn mtu_declined(&mut self, cmd: u32, armed: i32, why: &str) {
        if armed <= 0 || !self.env.diag() {
            return;
        }
        let key = (cmd & 0xff_ffff) ^ ((why.as_bytes()[0] as u32) << 24);
        if self.declined_seen.contains(&key) {
            return;
        }
        if self.declined_seen.len() < 128 {
            self.declined_seen.push(key);
        }
        let (sym, sv) = match fc_sym(cmd) {
            Some((s, w)) => (s, w),
            None => ("-", -1),
        };
        self.e(format!(
            "DECLINED cmd={:06x} iua={} armed={} sym={} surveyed={} -- {}",
            cmd & 0xff_ffff,
            cmd_iua(cmd),
            armed,
            sym,
            sv,
            why
        ));
    }

    fn ff_sensors_ours(&mut self, sym: &str) -> bool {
        if self.env.sensors() {
            return true;
        }
        const EXACT: [&str; 10] = [
            "FIOMTURD", "FIOMDMRT", "FIOBFC01", "FIOBFC14", "FIOBAC06", "FIOBAC14",
            "FIONSP1P", "FIONSP2P", "FIONSPDR", "FIONSPRD",
        ];
        const PREFIX: [&str; 4] = ["FIOHI1C", "FIOFFIC", "FIOFAIC", "FIOINP"];
        EXACT.iter().any(|e| *e == sym)
            || PREFIX.iter().any(|p| sym.starts_with(p))
    }

    /// How many words this model answers the command with, 0 = not ours.
    fn ff_nsp_words(&mut self, cmd: u32, m_armed: i32) -> i32 {
        if self.env.ff_mdm_off() {
            return 0;
        }
        for (c, w) in FF_MDM_READS {
            if c == (cmd & 0xff_ffff) {
                return w;
            }
        }
        if ff_bite4_named(cmd) {
            return FF_BITE_WORDS as i32;
        }
        let iua = cmd_iua(cmd);
        if iua != MTU_IUA && iua != 12 && !self.env.any_iua() {
            return 0;
        }
        let (sym, surveyed) = match fc_sym(cmd) {
            Some((s, w)) => (Some(s), w),
            None => (None, -1),
        };
        if sym.is_none() && m_armed > 0 {
            let key = cmd & 0xff_ffff;
            let known = self.unanswered_said.contains(&key);
            if self.env.diag() && !known && self.unanswered_said.len() < 64 {
                self.unanswered_said.push(key);
                self.e(format!(
                    "UNANSWERED cmd={:06x} iua={} armed={} -- no survey name",
                    cmd & 0xff_ffff,
                    iua,
                    m_armed
                ));
            }
            if self.env.answer_unnamed() && (iua == MTU_IUA || iua == 12) {
                return m_armed;
            }
        }
        if self.env.any_iua()
            && surveyed == 0
            && m_armed > 0
            && sym == Some("FIOMDMRT")
        {
            return m_armed.min(FF_REPLY_MAX as i32);
        }
        let sym_owned = match sym {
            None => {
                self.mtu_declined(cmd, m_armed, "no survey name");
                return 0;
            }
            Some(s) => s,
        };
        if surveyed == 0 || !self.ff_sensors_ours(sym_owned) {
            self.mtu_declined(
                cmd,
                m_armed,
                if surveyed == 0 { "survey says no receive" } else { "not ours" },
            );
            return 0;
        }
        self.fc_check(cmd, m_armed);
        let n = if m_armed >= 0 { m_armed } else { surveyed };
        if n <= 0 {
            self.mtu_declined(cmd, m_armed, "zero length");
            return 0;
        }
        n.min(FF_REPLY_MAX as i32)
    }

    fn mdm_rtwd_pattern(&mut self, cmd: u32) -> bool {
        if !crate::mtu::env_default_on("YAGPC_MDM_RTWD") {
            return false;
        }
        let iua = cmd_iua(cmd);
        let f = cmd & 0x3_ffff;
        (iua == MTU_IUA || iua == 12) && (f == 0x3_2AAA || f == 0x3_1555)
    }

    fn mtutrace(&mut self, cmd: u32, bus_id: i32) {
        let w = match getenv("YAGPC_MTUTRACE") {
            Some(v) => v,
            None => return,
        };
        if self.mtutrace_cap.is_none() {
            let v = atoi(&w) as i64;
            self.mtutrace_cap = Some(if v > 0 { v } else { -1 });
        }
        let cap = self.mtutrace_cap.unwrap_or(-1);
        if cap < 0 || self.mtutrace_n < cap {
            self.mtutrace_n += 1;
            self.e(format!(
                "MTUCMD t={:.3} bus={} cmd={:06x} iua={} func={:03x} words={}",
                self.clock_us.unwrap_or(0.0) / 1e6,
                bus_id,
                cmd,
                cmd_iua(cmd),
                (cmd >> 9) & 0x3ff,
                (cmd & 0x1ff) + 1
            ));
        }
    }

    /* ---- the service entry points ---- */
    pub fn service(&mut self, svc: u8, bus: i32, word: u32) -> Out {
        // An unnamed caller is a single machine: no shared clock.
        let armed = self.armed_words;
        self.service_locked(0, -1.0, armed, svc, bus, word)
    }

    pub fn service_locked(
        &mut self,
        gpc_id: i32,
        shared_us: f64,
        armed_words: i32,
        svc: u8,
        bus: i32,
        word: u32,
    ) -> Out {
        self.shared_us = shared_us;
        self.armed_words = armed_words;
        self.tl_shared = shared_us;
        self.tl_armed = armed_words;
        self.tl_set = 3;
        self.service_as(gpc_id, svc, bus, word)
    }

    pub fn service_as(&mut self, gpc_id: i32, svc: u8, bus_id: i32, in_word: u32) -> Out {
        let mut out = Out::default();
        let g = if (0..(MTU_READERS as i32)).contains(&gpc_id) {
            gpc_id as usize
        } else {
            0
        };
        let mut b = (bus_id - MTU_BUS_FIRST) as i64;
        if g >= 1 && self.tl_set == 3 {
            self.race_checks += 1;
            if self.shared_us != self.tl_shared {
                self.race_shared += 1;
            }
            if svc == XMIT_CMD && self.armed_words != self.tl_armed {
                self.race_armed += 1;
            }
        }
        if b < 0 || b >= MTU_NBUS as i64 {
            b = 0;
        }
        let b = b as usize;

        match svc {
            XMIT_CMD => {
                let cmd = in_word & 0x00ff_ffff;
                self.commands += 1;
                self.issuer = g as i32;
                if self.env.census() {
                    let n = self.cmd_seen.len().min(1024);
                    let mut k = 0;
                    while k < n {
                        if self.cmd_seen[k] == cmd {
                            break;
                        }
                        k += 1;
                    }
                    if k == n && n < 1024 {
                        self.cmd_seen.push(cmd);
                        self.cmd_count.push(0);
                    }
                    if k < 1024 && k < self.cmd_count.len() {
                        self.cmd_count[k] += 1;
                    }
                }
                if self.env.census() {
                    let (sy, _) = match fc_sym(cmd) {
                        Some(s) => (Some(s.0), s.1),
                        None => (None, -1),
                    };
                    if sy == Some("FIOMDMRT") {
                        let k = if (self.tl_set & 2) == 0 {
                            0
                        } else if self.tl_armed == 0 {
                            1
                        } else if self.tl_armed == 1 {
                            2
                        } else if (2..=7).contains(&self.tl_armed) {
                            3
                        } else if self.tl_armed >= 8 {
                            4
                        } else {
                            5
                        };
                        self.mdmrt_armed[k] += 1;
                    } else if cmd_iua(cmd) == 8 {
                        self.mdmrt_unnamed += 1;
                    }
                }
                if self.env.iuar_local()
                    && (self.tl_set & 2) != 0
                    && self.tl_armed <= 0
                    && fc_sym(cmd).map(|(s, _)| s) == Some("FIOMDMRT")
                {
                    self.iuar_local += 1;
                    out.xmit_ok = true;
                    return out;
                }
                self.mtutrace(cmd, bus_id);
                if cmd_iua(cmd) != MTU_IUA || cmd_field(cmd) != MTU_READ_CMD {
                    let cu = cmd_iua(cmd);
                    let lps = self.dev.lps_owns(bus_id, cmd);
                    let eiu_e = self.dev.eiu_engine(bus_id, cmd);
                    let nsp = if lps {
                        self.dev.lps_read_words(cmd, self.armed_words)
                    } else if eiu_e != 0 {
                        self.dev.eiu_read_words(bus_id, cmd, self.armed_words)
                    } else if cu == MTU_IUA || cu == 12 || self.env.any_iua() {
                        self.ff_nsp_words(cmd, self.armed_words)
                    } else {
                        0
                    };
                    if cu != MTU_IUA && cu != 12 && !self.env.ff_mdm_off() && !self.env.any_iua() {
                        self.mtu_declined(cmd, self.armed_words, "IUA not 10 or 12");
                    }
                    let bite = nsp > 0 && ff_bite4_named(cmd);
                    let mut dev_words: Vec<u16> = vec![0; FF_REPLY_MAX];
                    let t_us = self.mdm_time_us();
                    let mut dev = nsp > 0
                        && !bite
                        && (nsp as usize) <= FF_REPLY_MAX
                        && self.dev.mdmdev_reply(bus_id, cmd, nsp as usize, t_us).is_some();
                    if let Some(w) = self.dev.mdmdev_reply(bus_id, cmd, nsp.max(0) as usize, t_us) {
                        dev_words[..w.len()].copy_from_slice(&w);
                    }
                    if !dev && nsp > 0 && !bite && self.mdm_rtwd_pattern(cmd) {
                        dev_words = vec![0; FF_REPLY_MAX];
                        dev_words[0] = ((cmd & 0x3fff) << 2) as u16;
                        dev = true;
                        self.rtwd_reads += 1;
                    }
                    for r in 0..MTU_READERS {
                        self.mtu_carry_take(b, r);
                    }
                    self.mdm_has_data[b] = dev;
                    self.mdm_total[b] = if dev { nsp } else { 0 };
                    if dev {
                        let n = nsp.max(0) as usize;
                        self.mdm_data[b][..n].copy_from_slice(&dev_words[..n]);
                    }
                    for r in 0..MTU_READERS {
                        self.count[b][r] = 0;
                        self.head[b][r] = 0;
                        self.sent[b][r] = 0;
                        self.bite_left[b][r] = 0;
                        self.mdm[b][r] = nsp;
                        if bite {
                            self.bite[b][r] = FF_BITE_REPLY;
                            self.bite_left[b][r] = FF_BITE_WORDS as i32;
                            self.mdm[b][r] =
                                if nsp > FF_BITE_WORDS as i32 { nsp - FF_BITE_WORDS as i32 } else { 0 };
                        }
                    }
                    self.xfer_words[b] = nsp;
                    if nsp > 0 {
                        self.nsp_reads += 1;
                    }
                    if bite {
                        self.bite_reads += 1;
                    }
                } else {
                    self.mtu_fill_time(b);
                    self.mdm_has_data[b] = false;
                    self.xfer_words[b] = MTU_WORDS as i32;
                }
                self.out_want[b] = 0;
                if lps_owned_and_transmit(&self.dev, bus_id, cmd) {
                    self.out_cmd[b] = cmd;
                    self.out_want[b] = self.dev.lps_transmit_words(cmd);
                    self.out_have[b] = 0;
                    self.out_issuer[b] = g as i32;
                } else if (self.dev.eiu_engine(bus_id, cmd) != 0 && self.dev.eiu_is_command(cmd))
                    || (self.dev.mec_owns(bus_id, cmd) && self.dev.mec_words(cmd) > 0)
                {
                    self.out_cmd[b] = cmd;
                    self.out_want[b] = if self.dev.eiu_is_command(cmd) {
                        2
                    } else {
                        self.dev.mec_words(cmd)
                    };
                    self.out_have[b] = 0;
                    self.out_issuer[b] = g as i32;
                } else if self.dev.mdmdev_capturing()
                    && (cmd_iua(cmd) == MTU_IUA || cmd_iua(cmd) == 12)
                    && ((cmd >> 14) & 0xf) == 8
                {
                    self.out_cmd[b] = cmd;
                    self.out_want[b] = ((cmd & 0x1f) + 1) as i32;
                    self.out_have[b] = 0;
                    self.out_issuer[b] = g as i32;
                } else if self.dev.mdmdev_fc_relay()
                    && (cmd & 0x4_0000) != 0
                    && matches!(cmd_iua(cmd), 6 | 9 | 15)
                    && (cmd & 0x1f) != 0
                {
                    self.out_cmd[b] = cmd;
                    self.out_want[b] = (cmd & 0x1f) as i32;
                    self.out_have[b] = 0;
                    self.out_issuer[b] = g as i32;
                }
                {
                    let mut n_cut = 0;
                    let mut cmdr_cut = false;
                    let mut lis_cut = false;
                    for r in 1..MTU_READERS {
                        if self.count[b][r] + self.bite_left[b][r] + self.mdm[b][r]
                            + self.carry_left[b][r]
                            <= 0
                        {
                            continue;
                        }
                        n_cut += 1;
                        if r as i32 == self.commander[b] {
                            cmdr_cut = true;
                        } else {
                            lis_cut = true;
                        }
                    }
                    if n_cut > 0 {
                        if cmdr_cut && lis_cut {
                            self.cut_both[b] += 1;
                        } else if cmdr_cut {
                            self.cut_cmdr[b] += 1;
                        } else {
                            self.cut_listeners[b] += 1;
                        }
                        self.cut_hist[b][if n_cut < 6 { n_cut } else { 5 }] += 1;
                    }
                }
                self.commander[b] = g as i32;
                self.echo_cmd[b] = cmd;
                self.wire_us[b] = self.shared_us;
                let ff_off = self.env.ff_mdm_off();
                for r in 0..MTU_READERS {
                    self.echo_pending[b][r] = if ff_off {
                        g >= 1 && r >= 1 && r != g && self.count[b][r] == 0
                    } else {
                        g >= 1 && r >= 1 && r != g
                    };
                }
                if self.wl_active(g) {
                    let t = self.shared_us;
                    let w = self.env.word_us();
                    while self.wl_n[b] > 0 {
                        let idx = ((self.wl_n[b] - 1) % MTU_WL as u64) as usize;
                        let last = self.wl[b][idx];
                        if last.issuer >= 0 || last.us <= t {
                            break;
                        }
                        self.wl_n[b] -= 1;
                        self.wl_cut += 1;
                    }
                    self.wl_put(b, t, cmd | CMD_SYNC, g as i32);
                    let first = self.wl_n[b];
                    let mut k: i64 = 0;
                    for i in 0..self.count[b][g] {
                        k += 1;
                        let idx = (self.head[b][g] + i) as usize;
                        let w2 = self.reply[b][g][idx];
                        self.wl_put(b, t + k as f64 * w, w2 as u32, -1);
                    }
                    for i in (FF_BITE_WORDS - self.bite_left[b][g] as usize)..FF_BITE_WORDS {
                        k += 1;
                        let w2 = self.bite[b][g][i];
                        self.wl_put(b, t + k as f64 * w, w2 as u32, -1);
                    }
                    for i in 0..self.mdm[b][g] {
                        k += 1;
                        let w2 = if self.mdm_has_data[b] {
                            let idx = self.mdm_total[b] - self.mdm[b][g] + i;
                            self.mdm_data[b][idx as usize]
                        } else {
                            0
                        };
                        self.wl_put(b, t + k as f64 * w, w2 as u32, -1);
                    }
                    for r in 0..MTU_READERS {
                        self.count[b][r] = 0;
                        self.bite_left[b][r] = 0;
                        self.mdm[b][r] = 0;
                        self.echo_pending[b][r] = false;
                        self.carry_left[b][r] = 0;
                        self.carry_head[b][r] = 0;
                    }
                    self.wl_cur[b][g] = first;
                    self.wl_arm_us[b][g] = t;
                    self.wl_look_us[b][g] = t;
                }
                out.xmit_ok = true;
            }
            XMIT_WORD => {
                if self.out_want[b] > 0 && g as i32 == self.out_issuer[b] {
                    if (self.out_have[b] as usize) < 32 {
                        self.out_buf[b][self.out_have[b] as usize] = (in_word & 0xffff) as u16;
                    }
                    self.out_have[b] += 1;
                    if self.out_have[b] >= self.out_want[b] {
                        self.out_want[b] = 0; // mdmdev_output: delegated, no-op
                    }
                }
                out.xmit_ok = true;
            }
            RECV_POLL => {
                if self.wl_active(g) {
                    let e = self.wl_next(b, g);
                    self.wl_look_us[b][g] = self.tl_shared;
                    out.poll_available = matches!(&e, Some(e) if e.us <= self.tl_shared);
                    return out;
                }
                self.mtu_note_look(b, g);
                self.mtu_expire_echo(b, g);
                let mut ready = true;
                let ff_off = self.env.ff_mdm_off();
                if !ff_off && self.wire_us[b] >= 0.0 && self.shared_us >= 0.0 {
                    let k = if self.env.atomic() {
                        if self.echo_pending[b][g] {
                            0
                        } else {
                            self.xfer_words[b].max(1)
                        }
                    } else if self.echo_pending[b][g] {
                        0
                    } else {
                        self.sent[b][g] + 1
                    };
                    ready = self.shared_us >= self.wire_us[b] + k as f64 * self.env.word_us();
                }
                out.poll_available = self.carry_left[b][g] > 0
                    || (ready
                        && (self.echo_pending[b][g]
                            || self.count[b][g] > 0
                            || self.bite_left[b][g] > 0
                            || self.mdm[b][g] > 0));
            }
            RECV_WORD => {
                if self.wl_active(g) {
                    let e = self.wl_next(b, g);
                    self.wl_look_us[b][g] = self.tl_shared;
                    match &e {
                        None => {}
                        Some(e) if e.us > self.tl_shared => {}
                        Some(e) => {
                            out.recv_available = true;
                            out.recv_word = e.word;
                            self.wl_cur[b][g] += 1;
                            self.wl_taken_us[b][g] = e.us;
                            self.wl_taken += 1;
                            if self.tl_shared - e.us > self.wl_late_max_us {
                                self.wl_late_max_us = self.tl_shared - e.us;
                            }
                            if e.issuer < 0 {
                                if g as i32 == self.commander[b] {
                                    self.words_out += 1;
                                } else {
                                    self.listener_words += 1;
                                }
                            }
                        }
                    }
                    return out;
                }
                self.mtu_note_look(b, g);
                self.mtu_expire_echo(b, g);
                if self.carry_left[b][g] > 0 {
                    out.recv_available = true;
                    out.recv_word = self.carry[b][g][self.carry_head[b][g] as usize];
                    self.carry_head[b][g] += 1;
                    self.carry_left[b][g] -= 1;
                    if g as i32 == self.commander[b] || g == 0 {
                        self.words_out += 1;
                    } else {
                        self.listener_words += 1;
                    }
                } else if self.echo_pending[b][g] {
                    self.echo_pending[b][g] = false;
                    out.recv_available = true;
                    out.recv_word = self.echo_cmd[b] | CMD_SYNC;
                } else if self.count[b][g] > 0 {
                    out.recv_available = true;
                    out.recv_word = self.reply[b][g][self.head[b][g] as usize] as u32;
                    self.head[b][g] += 1;
                    self.count[b][g] -= 1;
                    self.sent[b][g] += 1;
                    if g as i32 == self.commander[b] || g == 0 {
                        self.words_out += 1;
                    } else {
                        self.listener_words += 1;
                    }
                } else if self.bite_left[b][g] > 0 {
                    let idx = FF_BITE_WORDS - self.bite_left[b][g] as usize;
                    self.bite_left[b][g] -= 1;
                    self.sent[b][g] += 1;
                    out.recv_available = true;
                    out.recv_word = self.bite[b][g][idx] as u32;
                } else if self.mdm[b][g] > 0 {
                    let v = self.mdm_word(b, g);
                    self.mdm[b][g] -= 1;
                    self.sent[b][g] += 1;
                    out.recv_available = true;
                    out.recv_word = v as u32;
                }
            }
            _ => {}
        }
        out
    }

    /* ---- report (stock fprintf(stderr,...) lines) ---- */
    pub fn report_lines(&mut self) -> Vec<String> {
        let mut v = Vec::new();
        let r = self.reply[self.last_bus][0];
        v.push(format!(
            "mtu: {{\"commands\":{},\"timeReads\":{},\"wordsOut\":{},\"lastTime\":\"{:04x} {:04x} {:04x}\"}}",
            self.commands, self.reads, self.words_out, r[0], r[1], r[2]
        ));
        if self.nsp_reads > 0 {
            v.push(format!(
                "mtu: {} NSP read(s) answered by the forward MDM (the NSP is not powered in this vehicle)",
                self.nsp_reads
            ));
        }
        if self.rtwd_reads > 0 {
            v.push(format!(
                "mtu: {} MDM return-word pattern read(s) answered with the pattern shifted left two (AAA8/5554)",
                self.rtwd_reads
            ));
        }
        if self.bite_reads > 0 {
            v.push(format!(
                "mtu: {} MDM A/D BITE 4 read(s) answered with the reference voltages (+2.00 V 3200, -2.00 V ce00)",
                self.bite_reads
            ));
        }
        if self.wl_put > 0 {
            v.push(format!(
                "mtu: wire log -- {} word(s) put on the buses, {} taken (the latest {:.1} us after its time), {} passed before the reader armed, {} cut off by a following command, {} lost to a reader more than {} behind; {} fresh arm(s), {} continued",
                self.wl_put, self.wl_taken, self.wl_late_max_us, self.wl_before_arm,
                self.wl_cut, self.wl_overrun, MTU_WL, self.wl_fresh, self.wl_continued
            ));
        }
        if self.carried > 0 {
            v.push(format!(
                "mtu: {} transfer(s) carried over a following command for a reader still taking them, {} dropped as a second; {} untaken command(s) carried with them for a listener that had not yet looked, {} backlog(s) dropped as stale",
                self.carried, self.carry_dropped, self.carried_cmds, self.carry_expired
            ));
        }
        {
            let (mut tc, mut tl, mut tb) = (0u64, 0u64, 0u64);
            let mut th = [0u64; 6];
            for b in 0..MTU_NBUS {
                tc += self.cut_cmdr[b];
                tl += self.cut_listeners[b];
                tb += self.cut_both[b];
                for k in 0..6 {
                    th[k] += self.cut_hist[b][k];
                }
            }
            if tc + tl + tb > 0 {
                v.push(format!(
                    "mtu: a new command landed on a reader still owed words {} time(s): the COMMANDER alone {}, LISTENERS only {}, both {}; readers at once 1={} 2={} 3={} 4={} 5+={} -- only a count of ONE is fatal (FIOGPCWE)",
                    tc + tl + tb, tc, tl, tb, th[1], th[2], th[3], th[4], th[5]
                ));
            }
        }
        if self.env.census() {
            v.push(format!(
                "mtu: FIOMDMRT commands by the issuer's armed count: unset {}, 0 {}, 1 {}, 2-7 {}, 8+ {}, negative {}; IUA-8 listen commands {}",
                self.mdmrt_armed[0], self.mdmrt_armed[1], self.mdmrt_armed[2],
                self.mdmrt_armed[3], self.mdmrt_armed[4], self.mdmrt_armed[5],
                self.mdmrt_unnamed
            ));
        }
        if !self.cmd_seen.is_empty() {
            let mut line =
                format!("mtu: {} distinct command code(s); IUA 10/12 ones:", self.cmd_seen.len());
            for k in 0..self.cmd_seen.len().min(1024) {
                let iua = cmd_iua(self.cmd_seen[k]);
                if iua == 10 || iua == 12 {
                    match fc_sym(self.cmd_seen[k]) {
                        Some((sy, _)) => line.push_str(&format!(
                            " {:06x}:{}={}",
                            self.cmd_seen[k], sy, self.cmd_count[k]
                        )),
                        None => line.push_str(&format!(" {:06x}={}", self.cmd_seen[k], self.cmd_count[k])),
                    }
                }
            }
            v.push(line);
        }
        if self.echo_expired > 0 {
            v.push(format!(
                "mtu: {} stale command echo(es) withdrawn from readers that were not listening when the command passed (YAGPC_MTU_ECHO_EXPIRE)",
                self.echo_expired
            ));
        }
        if self.iuar_local > 0 {
            v.push(format!(
                "mtu: {} listener IUAR-setting command(s) kept off the wire (YAGPC_MTU_IUAR)",
                self.iuar_local
            ));
        }
        if self.race_checks > 0 {
            v.push(format!(
                "mtu: {} call(s) checked; another computer had changed the shared clock underneath {} of them and the armed count under {} command(s) -- a floor, collisions mid-call are not seen{}",
                self.race_checks, self.race_shared, self.race_armed,
                if self.env.locked() { " (YAGPC_MTU_LOCKED: should be 0)" } else { "" }
            ));
        }
        if self.listener_words > 0 {
            v.push(format!(
                "mtu: {} word(s) delivered to listening computers",
                self.listener_words
            ));
        }
        v // stock additionally calls mdmdev_report(): delegated, see NOTES
    }

    /* ---- capture / restore ---- */
    pub fn dump(&mut self, path: &str) -> bool {
        let mut s = String::from("{\n  \"buses\": [\n");
        for b in 0..MTU_NBUS {
            s.push_str(if b != 0 { ",\n" } else { "" });
            s.push_str(&format!(
                "    {{\"bus\": {}, \"commander\": {}, \"echoCmd\": {},\n",
                MTU_BUS_FIRST + b as i32,
                self.commander[b],
                self.echo_cmd[b]
            ));
            s.push_str("     \"reply\": [");
            for w in 0..MTU_WORDS {
                s.push_str(&format!("{}{}", if w != 0 { "," } else { "" }, self.reply[b][0][w]));
            }
            s.push_str("],\n     \"readers\": [");
            for r in 0..MTU_READERS {
                s.push_str(&format!(
                    "{}[{},{},{}]",
                    if r != 0 { "," } else { "" },
                    self.head[b][r],
                    self.count[b][r],
                    if self.echo_pending[b][r] { 1 } else { 0 }
                ));
            }
            s.push_str("]}");
        }
        s.push_str(&format!("\n  ],\n  \"lastBus\": {}\n}}\n", self.last_bus));
        std::fs::write(path, s).is_ok()
    }

    pub fn load(&mut self, path: &str) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false; // a capture from before this
        };
        let Ok(text) = String::from_utf8(bytes) else {
            self.e(format!("mtu: {} is not JSON", path));
            return false;
        };
        let Some(root) = crate::json::parse(&text) else {
            self.e(format!("mtu: {} is not JSON", path));
            return false;
        };
        use crate::json::Json as J;
        if let Some(J::Arr(buses)) = crate::json::obj_get(&root, "buses") {
            for bv in buses {
                let bus = crate::json::as_num(crate::json::obj_get(bv, "bus"), -1.0) as i32;
                let b = bus - MTU_BUS_FIRST;
                if b < 0 || b as usize >= MTU_NBUS {
                    continue;
                }
                let b = b as usize;
                self.commander[b] =
                    crate::json::as_num(crate::json::obj_get(bv, "commander"), 0.0) as i32;
                self.echo_cmd[b] =
                    crate::json::as_num(crate::json::obj_get(bv, "echoCmd"), 0.0) as u32;
                if let Some(J::Arr(rep)) = crate::json::obj_get(bv, "reply") {
                    for w in 0..MTU_WORDS.min(rep.len()) {
                        let v = crate::json::as_num(Some(&rep[w]), 0.0) as u16;
                        for r in 0..MTU_READERS {
                            self.reply[b][r][w] = v;
                        }
                    }
                }
                if let Some(J::Arr(rs)) = crate::json::obj_get(bv, "readers") {
                    for r in 0..MTU_READERS.min(rs.len()) {
                        if let J::Arr(e) = &rs[r] {
                            self.head[b][r] = crate::json::as_num(e.first(), 0.0) as i32;
                            self.count[b][r] = crate::json::as_num(e.get(1), 0.0) as i32;
                            self.echo_pending[b][r] =
                                crate::json::as_num(e.get(2), 0.0) != 0.0;
                        }
                    }
                }
            }
        }
        if let Some(J::Num(n)) = crate::json::obj_get(&root, "lastBus").cloned() {
            self.last_bus = (n as i64).clamp(0, MTU_NBUS as i64 - 1) as usize;
        }
        self.base_us = 0.0;
        self.have_base = true;
        self.e("mtu: pending replies restored".to_string());
        true
    }

    pub fn clear_input(&mut self, gpc_id: i32) -> usize {
        if gpc_id < 1 || gpc_id as usize >= MTU_READERS {
            return 0;
        }
        let g = gpc_id as usize;
        let mut n = 0usize;
        for b in 0..MTU_NBUS {
            n += (self.count[b][g]
                + self.bite_left[b][g]
                + self.mdm[b][g]
                + self.carry_left[b][g]
                + if self.echo_pending[b][g] { 1 } else { 0 }) as usize;
            if self.wl_n[b] > self.wl_cur[b][g] {
                n += (self.wl_n[b] - self.wl_cur[b][g]) as usize;
            }
            self.count[b][g] = 0;
            self.bite_left[b][g] = 0;
            self.mdm[b][g] = 0;
            self.carry_left[b][g] = 0;
            self.carry_head[b][g] = 0;
            self.echo_pending[b][g] = false;
            self.sent[b][g] = 0;
            self.wl_cur[b][g] = self.wl_n[b];
            self.wl_look_us[b][g] = 0.0;
        }
        n
    }
}

fn lps_owned_and_transmit(dev: &Devices, bus_id: i32, cmd: u32) -> bool {
    dev.lps_owns(bus_id, cmd) && dev.lps_is_transmit(cmd)
}
