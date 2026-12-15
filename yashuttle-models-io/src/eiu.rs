//! THE MAIN ENGINES BEHIND THEIR EIUs — port of eiumodel.c.
//! SSME EIU1/2/3 (IUAs 17/23/24) on the flight-critical buses FC5-8
//! (buses 14-17); the engine phase machine, chamber-pressure model and
//! command protocol the flight software holds the engines to.
//!
//! Stock keeps this state in file globals; it is mirrored here in a
//! thread-local, reset by [`reset`] (which a fresh stock process also is).
//! The stock stderr trace/report lines are not ported (observability
//! only; see NOTES).

use std::cell::RefCell;

const PH_PREP: i32 = 2;
const PH_START: i32 = 3;
const PH_MAIN: i32 = 4;
const PH_SHUT: i32 = 5;
const PH_POST: i32 = 6;

const EIU_READ_HFE: u32 = 0x04005;
const EIU_READ_MFE: u32 = 0x0401F;
const EIU_COMMAND: u32 = 0x4C001;

/// CGPS_CPRESS, % per count (CGCUN1.hal:945-963), engines 1-3.
const CPRESS: [f64; 4] = [0.0, 0.0041474997, 0.0041537471, 0.0041524991];

#[derive(Clone, Copy)]
struct Eng {
    phase: i32,
    mode: i32,
    phase_t: f64,
    pc: f64,
    pc_at: f64,
    target: f64,
    start_t: f64,
    shut_t: f64,
    shut_pc: f64,
    limit_on: bool,
    start_en: bool,
    shut_en: bool,
    started: bool,
    last_cmd: u32,
    pend: [i32; 2],
    pend_t: f64,
}

impl Default for Eng {
    fn default() -> Self {
        Eng {
            phase: 0,
            mode: 0,
            phase_t: 0.0,
            pc: 0.0,
            pc_at: 0.0,
            target: 0.0,
            start_t: 0.0,
            shut_t: 0.0,
            shut_pc: 0.0,
            limit_on: false,
            start_en: false,
            shut_en: false,
            started: false,
            last_cmd: 0,
            pend: [0; 2],
            pend_t: 0.0,
        }
    }
}

struct EiuState {
    eng: [Eng; 4],
    inited: bool,
    fail_at: [f64; 4],
    fail_done: [bool; 4],
    fail_parsed: bool,
    lag_init: bool,
    lag_sec: f64,
    k104: f64,
}

impl Default for EiuState {
    fn default() -> Self {
        EiuState {
            eng: [Eng::default(); 4],
            inited: false,
            fail_at: [-1.0; 4],
            fail_done: [false; 4],
            fail_parsed: false,
            lag_init: false,
            lag_sec: 0.020,
            k104: -1.0,
        }
    }
}

thread_local! {
    static ST: RefCell<EiuState> = RefCell::new(EiuState::default());
}

/// Restore the fresh-process state the stock model starts in (for tests).
pub fn reset() {
    ST.with(|s| *s.borrow_mut() = EiuState::default());
}

fn fail_parse(st: &mut EiuState) {
    if st.fail_parsed {
        return;
    }
    st.fail_parsed = true;
    let Some(mut p) = crate::getenv("YAGPC_SSME_FAIL") else {
        return;
    };
    while !p.is_empty() {
        // sscanf(p, "%d@%lf") == 2: int, a literal '@', a double.
        let mut ok = false;
        if let Some((e, o1)) = crate::scan_i32(&p) {
            if p.as_bytes().get(o1) == Some(&b'@') {
                if let Some((at, _)) = crate::scan_f64(&p[o1 + 1..]) {
                    if (1..=3).contains(&e) && at >= 0.0 {
                        st.fail_at[e as usize] = at;
                    }
                    ok = true; // sscanf parsed; range errors only warn
                    let _ = at;
                }
            }
        }
        if !ok {
            // entry not understood: warn (stock), no state change
        }
        p = match p.find(',') {
            Some(i) => p[i + 1..].to_string(),
            None => String::new(),
        };
    }
}

/// SRB ignition: the first engine's start plus 6.6 s, or a huge negative
/// number when no engine has started.
fn srb_ignition(st: &EiuState) -> f64 {
    let mut t0 = 1e300;
    for e in 1..=3 {
        if st.eng[e].started && st.eng[e].start_t < t0 {
            t0 = st.eng[e].start_t;
        }
    }
    if t0 < 1e299 {
        t0 + 6.6
    } else {
        -1e300
    }
}

fn init(st: &mut EiuState) {
    if st.inited {
        return;
    }
    st.inited = true;
    for e in 1..=3 {
        st.eng[e] = Eng::default();
        st.eng[e].phase = PH_PREP;
        st.eng[e].mode = 6; // ENGINE READY: the purges are the ground's
        st.eng[e].target = 100.0;
    }
}

fn engine_of_iua(iua: u32) -> i32 {
    match iua {
        17 => 1,
        23 => 2,
        24 => 3,
        _ => 0,
    }
}

fn primary_bus(e: i32) -> i32 {
    13 + e // 14, 15, 16
}

pub fn eiu_engine(bus_id: i32, cmd: u32) -> i32 {
    if bus_id < 14 || bus_id > 17 {
        return 0;
    }
    engine_of_iua((cmd >> 19) & 0x1f)
}

pub fn eiu_is_command(cmd: u32) -> bool {
    (cmd & 0x7ffff) == EIU_COMMAND
}

fn set_phase(s: &mut Eng, phase: i32, mode: i32, t: f64) {
    if phase != s.phase {
        s.phase_t = t;
    }
    s.phase = phase;
    s.mode = mode;
}

/// Bring engine e up to time t (the stock update()).
fn update(st: &mut EiuState, e: usize, t: f64) {
    {
        let s = &mut st.eng[e];
        if s.phase == PH_START || s.phase == PH_MAIN {
            let tau = t - s.start_t;
            if s.phase == PH_START {
                if tau >= 2.4 {
                    set_phase(s, PH_MAIN, 1, s.start_t + 2.4);
                } else if tau >= 1.5 {
                    s.mode = 2; // thrust buildup
                }
            }
            if tau < 3.5 {
                // START: nothing for half a second, then a smooth rise to
                // the commanded level by 3.5 s.
                // NOTES: eiumodel.c:159 rise curve verbatim; 3.14159265358979 is stock's own literal.
                #[allow(clippy::approx_constant)]
                let f = if tau < 0.5 {
                    0.0
                } else {
                    0.5 - 0.5 * (3.14159265358979f64 * (tau - 0.5) / 3.0).cos()
                };
                s.pc = s.target * f;
            } else {
                // MAINSTAGE: slew toward the commanded throttle at 10%/s.
                let mut dt = t - s.pc_at;
                if dt < 0.0 {
                    dt = 0.0;
                }
                let step = 10.0 * dt;
                if s.pc < s.target {
                    s.pc = s.target.min(s.pc + step);
                } else {
                    s.pc = s.target.max(s.pc - step);
                }
            }
        } else if s.phase == PH_SHUT || s.phase == PH_POST {
            // SHUTDOWN: decay with PASS's own tail-off time constant,
            // 0.958 s (CGGS_T_TAILOFF).
            let tau = t - s.shut_t;
            s.pc = s.shut_pc * (-tau / 0.958).exp();
            if s.pc < 0.5 {
                s.pc = 0.0;
            }
            if s.phase == PH_SHUT {
                s.mode = if tau < 0.1 {
                    1
                } else if tau < 0.8 {
                    2
                } else {
                    3
                };
                if tau >= 2.0 {
                    set_phase(s, PH_POST, 1, s.shut_t + 2.0);
                }
            }
        } else {
            s.pc = 0.0;
        }
    }
    // YAGPC_SSME_FAIL: the engine shuts itself down, at the chamber
    // pressure it had just reached.
    fail_parse(st);
    let fail_now = st.fail_at[e] >= 0.0
        && !st.fail_done[e]
        && (st.eng[e].phase == PH_START || st.eng[e].phase == PH_MAIN);
    if fail_now {
        let t0 = srb_ignition(st);
        if t0 > -1e299 && t >= t0 + st.fail_at[e] {
            st.fail_done[e] = true;
            let s = &mut st.eng[e];
            s.shut_t = t;
            s.shut_pc = s.pc;
            set_phase(s, PH_SHUT, 1, t);
        }
    }
    st.eng[e].pc_at = t;
}

pub fn eiu_read_words(bus_id: i32, cmd: u32, armed: i32) -> i32 {
    let e = eiu_engine(bus_id, cmd);
    if e == 0 {
        return 0;
    }
    let f = cmd & 0x7ffff;
    if f == EIU_READ_HFE && (bus_id == primary_bus(e) || bus_id == 17) {
        return if armed > 0 { armed } else { 6 };
    }
    if f == EIU_READ_MFE && bus_id == primary_bus(e) {
        return if armed > 0 { armed } else { 32 };
    }
    0
}

pub fn eiu_reply(bus_id: i32, cmd: u32, n: usize, out: &mut [u16], t: f64) -> bool {
    let e = eiu_engine(bus_id, cmd) as usize;
    if e == 0 {
        return false;
    }
    ST.with(|cell| {
        let stc = cell;
        let st = &mut *stc.borrow_mut();
        init(st);
        update(st, e, t);
        if !st.lag_init {
            st.lag_init = true;
            if let Some(v) = crate::getenv("YAGPC_EIU_STATUS_LAG_MS") {
                // stock atof(): a non-parsing value is 0
                st.lag_sec = crate::scan_f64(&v).map(|(v, _)| v).unwrap_or(0.0) / 1000.0;
            }
        }
        let lag_sec = st.lag_sec;
        let s = &mut st.eng[e];
        let path = if bus_id == 17 { 1 } else { 0 };
        for o in out.iter_mut().take(n) {
            *o = 0;
        }
        let id = (0x0E00u32 | e as u32) as u16;
        let mut stat: u32 = 0;
        if s.pend[path] != 0 && t - s.pend_t >= lag_sec {
            stat = (s.pend[path] as u32) << 13;
            s.pend[path] = 0;
        }
        stat |= (if s.limit_on { 0x0100 } else { 0 })
            | (((s.phase & 7) as u32) << 5)
            | (((s.mode & 7) as u32) << 2)
            | 1;
        let mut tc = (t - s.phase_t) / 0.020;
        if tc < 0.0 {
            tc = 0.0;
        }
        // (uint16_t)((unsigned long)tc & 0xffff): truncate toward zero.
        let tcu = if tc > u32::MAX as f64 { 0u64 } else { tc as u64 };
        let mut pcc = (s.pc / CPRESS[e]).round() as i64; // pc >= 0: lround == round
        if pcc > 32767 {
            pcc = 32767;
        }
        let w: [u16; 6] = [
            id,
            !id,
            stat as u16,
            (tcu & 0xffff) as u16,
            0,
            pcc as u16,
        ];
        for i in 0..n.min(6) {
            out[i] = w[i];
        }
        true
    })
}

pub fn eiu_command(bus_id: i32, cmd: u32, w: &[u16], n: usize, t: f64) {
    let e = eiu_engine(bus_id, cmd) as usize;
    if e == 0 || n < 1 {
        return;
    }
    ST.with(|cell| {
        let stc = cell;
        let st = &mut *stc.borrow_mut();
        init(st);
        let word = ((w[0] as u32) << 16) | if n > 1 { w[1] as u32 } else { 0 };
        // The same command again, on any port: not new.  A zero word is no
        // command at all, but it ends the last one.
        if word == st.eng[e].last_cmd {
            return;
        }
        st.eng[e].last_cmd = word;
        if w[0] == 0 {
            return;
        }
        update(st, e, t);
        let c = (w[0] & 0xff00) as u32;
        // The throttle branch reads its knob before touching the engine.
        let throttle = if (0x4700..=0x7300).contains(&c) {
            if st.k104 < 0.0 {
                st.k104 = match crate::getenv("YAGPC_SSME_K104")
                    .and_then(|v| crate::scan_f64(&v).map(|(x, _)| x))
                {
                    Some(v) if (100.0..=109.0).contains(&v) => v,
                    _ => 104.5,
                };
            }
            let k = (c >> 8) as i32 - 6;
            Some(if k == 104 {
                st.k104
            } else if k < 67 {
                67.0
            } else {
                k as f64
            })
        } else {
            None
        };
        let s = &mut st.eng[e];
        let mut ok: i32 = 3; // 11 accepted; 2 = 10 not allowed now
        if let Some(target) = throttle {
            // throttle: (K + 6) << 8, K 65..109 — THE BLOCK II/IIA
            // CONTROLLER'S OWN LEVELS: the 104 command runs at 104.5%
            // from STS-89 (YAGPC_SSME_K104 for earlier flights), every
            // other command at face value, and nothing below the 67%
            // minimum power level.
            s.target = target;
        } else {
            match c {
                0x8F00 => s.start_en = true,                   // start enable
                0x8100 => {                                    // start
                    if s.start_en && s.phase == PH_PREP {
                        s.started = true;
                        s.start_t = t;
                        set_phase(s, PH_START, 1, t);
                    } else {
                        ok = 2;
                    }
                }
                0x8A00 => s.shut_en = true,                    // shutdown enable
                0x9C00 => {                                    // shutdown
                    if s.phase == PH_SHUT || s.phase == PH_POST {
                        // again: fine — counts as accepted (stock falls
                        // through the switch with ok == 3)
                    } else if s.shut_en && (s.phase == PH_START || s.phase == PH_MAIN) {
                        s.shut_t = t;
                        s.shut_pc = s.pc;
                        set_phase(s, PH_SHUT, 1, t);
                    } else if !s.shut_en {
                        ok = 2;
                    }
                }
                0x8900 => s.limit_on = true,                   // limit enable
                0x8800 => s.limit_on = false,                  // limit inhibit
                0x9B00 => {}                                   // DCU switch
                0x9100 => {
                    if s.phase == PH_POST {
                        s.mode = 2
                    } else {
                        ok = 2
                    }
                } // LO2 dump
                0x9200 => {
                    if s.phase == PH_POST {
                        s.mode = 3
                    } else {
                        ok = 2
                    }
                } // LH2 dump
                0x9000 => {
                    if s.phase == PH_POST {
                        s.mode = 7
                    }
                } // terminate sequence
                _ => ok = 2,
            }
        }
        // stock: if (ok == 3) accepted++; else rejected++; — counters are
        // report-only, only the owed status is state.
        s.pend = [ok; 2];
        s.pend_t = t;
    });
}

pub fn eiu_pc_percent(e: i32, t: f64) -> f64 {
    if e < 1 || e > 3 {
        return 0.0;
    }
    ST.with(|cell| {
        let stc = cell;
        let st = &mut *stc.borrow_mut();
        init(st);
        update(st, e as usize, t);
        st.eng[e as usize].pc
    })
}

const SAVE_PER: usize = 16;

pub fn eiu_save(b: &mut [f64]) -> usize {
    ST.with(|cell| {
        let stc = cell;
        let st = &mut *stc.borrow_mut();
        init(st);
        let mut n = 0;
        for e in 1..=3 {
            let s = &st.eng[e];
            let v: [f64; SAVE_PER] = [
                s.phase as f64,
                s.mode as f64,
                s.phase_t,
                s.pc,
                s.pc_at,
                s.target,
                s.start_t,
                s.shut_t,
                s.shut_pc,
                s.limit_on as i32 as f64,
                s.start_en as i32 as f64,
                s.shut_en as i32 as f64,
                s.started as i32 as f64,
                s.last_cmd as f64,
                s.pend[0] as f64,
                s.pend[1] as f64,
            ];
            for x in v {
                if n < b.len() {
                    b[n] = x;
                }
                n += 1;
            }
        }
        n
    })
}

pub fn eiu_load(b: &[f64], n: usize, t_cap: f64) {
    if n != 3 * SAVE_PER {
        return;
    }
    ST.with(|cell| {
        let stc = cell;
        let st = &mut *stc.borrow_mut();
        init(st);
        let mut j = 0;
        for e in 1..=3 {
            let s = &mut st.eng[e];
            s.phase = b[j] as i32;
            j += 1;
            s.mode = b[j] as i32;
            j += 1;
            s.phase_t = b[j] - t_cap;
            j += 1;
            s.pc = b[j];
            j += 1;
            s.pc_at = b[j] - t_cap;
            j += 1;
            s.target = b[j];
            j += 1;
            s.start_t = b[j] - t_cap;
            j += 1;
            s.shut_t = b[j] - t_cap;
            j += 1;
            s.shut_pc = b[j];
            j += 1;
            s.limit_on = b[j] != 0.0;
            j += 1;
            s.start_en = b[j] != 0.0;
            j += 1;
            s.shut_en = b[j] != 0.0;
            j += 1;
            s.started = b[j] != 0.0;
            j += 1;
            s.last_cmd = b[j] as u32;
            j += 1;
            s.pend[0] = b[j] as i32;
            j += 1;
            s.pend[1] = b[j] as i32;
            j += 1;
        }
    });
}
