//! THE MASTER EVENTS CONTROLLERS — port of mecmodel.c.
//! MEC1/MEC2 (IUAs 18/20) on FC5-8 (buses 14-17): the GPCs arm and fire
//! the pyrotechnics through them (SRB ignition, T-0 umbilical, SRB sep,
//! ET umbilical, ET sep).  Commands only; nothing is read back.
//!
//! AN EVENT IS ARMED when its ARM word stands in a critical slot, and
//! FIRES when its FIRE1 and FIRE2 words stand there together with its
//! FIRE3 non-critical bit set.  Stock keeps this in file globals; the
//! thread-local mirrors them, [`reset`] restoring a fresh process.

use std::cell::RefCell;

pub const MEC_NEVENTS: usize = 5;
pub const MEC_T0_UMB: usize = 0;
pub const MEC_SRM_IGN: usize = 1;
pub const MEC_SRB_SEP: usize = 2;
pub const MEC_ET_UMB: usize = 3;
pub const MEC_ET_SEP: usize = 4;

const MEC_CRIT: u32 = 0x60003;
const MEC_NCSET: u32 = 0x22C00;
const MEC_NCRST: u32 = 0x21C00;
const MEC_MRST: u32 = 0x2C000;

struct Ev {
    arm: u16,
    fire1: u16,
    fire2: u16,
    fire3: u16,
}

/// The command table (Sequencers 4.8.1, GPYMEC, GSRRSL/GSESRB/GSTETS).
const EV: [Ev; MEC_NEVENTS] = [
    Ev { arm: 0xCEDC, fire1: 0xCE6A, fire2: 0xCE9A, fire3: 0x0800 }, // T-0 UMBILICAL
    Ev { arm: 0x3EAC, fire1: 0x3E6A, fire2: 0x3E42, fire3: 0x1000 }, // SRM IGNITION
    Ev { arm: 0x3154, fire1: 0x316A, fire2: 0x319B, fire3: 0x0100 }, // SRB SEPARATION
    Ev { arm: 0xC121, fire1: 0xC162, fire2: 0xC193, fire3: 0x0080 }, // ET UMBILICAL UNLATCH
    Ev { arm: 0xE117, fire1: 0xE168, fire2: 0xE199, fire3: 0x0001 }, // ET SEPARATION
];

#[derive(Clone, Copy)]
struct MecState {
    slot: [[u16; 4]; 3], // [MEC 1-2][slot]
    ncset: [u16; 3],
    armed: [bool; MEC_NEVENTS],
    fired: [f64; MEC_NEVENTS],
}

impl Default for MecState {
    fn default() -> Self {
        MecState {
            slot: [[0; 4]; 3],
            ncset: [0; 3],
            armed: [false; MEC_NEVENTS],
            fired: [-1.0; MEC_NEVENTS],
        }
    }
}

thread_local! {
    static ST: RefCell<MecState> = RefCell::new(MecState::default());
}

/// Restore the fresh-process state (for tests).
pub fn reset() {
    ST.with(|s| *s.borrow_mut() = MecState::default());
}

pub fn mec_owns(bus_id: i32, cmd: u32) -> bool {
    let iua = (cmd >> 19) & 0x1f;
    (14..=17).contains(&bus_id) && (iua == 18 || iua == 20)
}

pub fn mec_words(cmd: u32) -> i32 {
    let f = cmd & 0x7ffff;
    if f == MEC_CRIT {
        4
    } else if f == MEC_NCSET || f == MEC_NCRST {
        1
    } else {
        0
    }
}

fn mec_no(cmd: u32) -> usize {
    if ((cmd >> 19) & 0x1f) == 18 {
        1
    } else {
        2
    }
}

fn in_slots(st: &MecState, m: usize, v: u16) -> bool {
    st.slot[m].iter().any(|&x| x == v)
}

fn evaluate(st: &mut MecState, m: usize, _t: f64) {
    for e in 0..MEC_NEVENTS {
        if !st.armed[e] && in_slots(st, m, EV[e].arm) {
            st.armed[e] = true;
        }
        if st.fired[e] < 0.0
            && in_slots(st, m, EV[e].fire1)
            && in_slots(st, m, EV[e].fire2)
            && (st.ncset[m] & EV[e].fire3) != 0
        {
            st.fired[e] = _t;
        }
    }
}

/// Every command to a MEC as it goes out (only the master reset carries
/// no words; everything else reaches [`mec_command`]).
pub fn mec_note_command(bus_id: i32, cmd: u32, _t: f64) {
    if !mec_owns(bus_id, cmd) || (cmd & 0x7ffff) != MEC_MRST {
        return;
    }
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        let m = mec_no(cmd);
        st.slot[m] = [0; 4];
        // a master reset leaves nothing armed
        if st.armed.iter().any(|&a| a) {
            st.armed = [false; MEC_NEVENTS];
        }
    });
}

pub fn mec_command(bus_id: i32, cmd: u32, w: &[u16], n: usize, t: f64) {
    if !mec_owns(bus_id, cmd) {
        return;
    }
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        let m = mec_no(cmd);
        let f = cmd & 0x7ffff;
        if f == MEC_CRIT {
            for i in 0..4.min(n) {
                st.slot[m][i] = w[i];
            }
            evaluate(st, m, t);
        } else if f == MEC_NCSET && n >= 1 {
            st.ncset[m] = w[0];
        }
    });
}

pub fn mec_armed(e: usize) -> bool {
    e < MEC_NEVENTS && ST.with(|s| s.borrow().armed[e])
}

pub fn mec_fired_at(e: usize) -> f64 {
    if e < MEC_NEVENTS {
        ST.with(|s| s.borrow().fired[e])
    } else {
        -1.0
    }
}

pub fn mec_save(b: &mut [f64]) -> usize {
    ST.with(|cell| {
        let st = cell.borrow();
        let mut n = 0;
        for e in 0..MEC_NEVENTS {
            if n < b.len() {
                b[n] = st.armed[e] as i32 as f64;
            }
            n += 1; // counted past max: the size a caller needs
            if n < b.len() {
                b[n] = st.fired[e];
            }
            n += 1;
        }
        n
    })
}

pub fn mec_load(b: &[f64], n: usize, t_cap: f64) {
    if n != 2 * MEC_NEVENTS {
        return;
    }
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        let mut j = 0;
        for e in 0..MEC_NEVENTS {
            st.armed[e] = b[j] != 0.0;
            j += 1;
            let f = b[j];
            j += 1;
            st.fired[e] = if f < 0.0 { -1.0 } else { f - t_cap };
        }
    });
}
