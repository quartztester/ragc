//! Private minimal port of the yaGPC2 Master Events Controller model
//! (src/mecmodel.c, a sibling tier).  vehdyn.c's ascent asks only
//! `mec_fired_at(event)`; the FCBus decode is reduced to a direct
//! arm/fire word note (the bus tier owns the wire format).

pub const MEC_SRM_IGN: usize = 1;
pub const MEC_SRB_SEP: usize = 2;
pub const MEC_ET_SEP: usize = 4;
pub const MEC_NEVENTS: usize = 5;

#[derive(Default)]
pub struct Mec {
    fired: [f64; MEC_NEVENTS],
    armed: [bool; MEC_NEVENTS],
}

impl Mec {
    pub fn new() -> Self {
        Mec { fired: [-1.0; MEC_NEVENTS], armed: [false; MEC_NEVENTS] }
    }
    pub fn fire(&mut self, e: usize, t: f64) {
        if e < MEC_NEVENTS && self.fired[e] < 0.0 {
            self.fired[e] = t;
            self.armed[e] = true;
        }
    }
    /// The time the event fired, or -1.
    pub fn fired_at(&self, e: usize) -> f64 {
        if e < MEC_NEVENTS {
            self.fired[e]
        } else {
            -1.0
        }
    }
}
