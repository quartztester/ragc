//! Private minimal port of the yaGPC2 SSME controller model
//! (src/eiumodel.c, a sibling tier).  vehdyn.c's ascent asks only
//! `eiu_pc_percent(e, t)` and needs the engine's start/throttle/shutdown
//! state machine to answer it; the FCBus word plumbing (eiu_reply,
//! eiu_read_words, eiu_save/load) lives in the bus tier and is not
//! reproduced here.  Stock stderr logging is dropped.

const PH_PREP: i32 = 2;
const PH_START: i32 = 3;
const PH_MAIN: i32 = 4;
const PH_SHUT: i32 = 5;
const PH_POST: i32 = 6;

#[derive(Clone, Copy, Default)]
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
}

pub struct Eiu {
    eng: [Eng; 4],
    fail_at: [f64; 4],
    fail_done: [bool; 4],
}

impl Default for Eiu {
    fn default() -> Self {
        let mut e = Eiu { eng: [Eng::default(); 4], fail_at: [-1.0; 4], fail_done: [false; 4] };
        for en in 1..=3 {
            e.eng[en].phase = PH_PREP;
            e.eng[en].mode = 6; // ENGINE READY: the purges are the ground's
            e.eng[en].target = 100.0;
        }
        e
    }
}

impl Eiu {
    /// YAGPC_SSME_FAIL: per engine, seconds after SRB ignition (< 0: none).
    pub fn set_fail(&mut self, engine: usize, at: f64) {
        if (1..=3).contains(&engine) && at >= 0.0 {
            self.fail_at[engine] = at;
        }
    }

    /// SRB ignition: the first engine's start plus 6.6 s, or a huge negative
    /// number when no engine has started.
    fn srb_ignition(&self) -> f64 {
        let mut t0 = 1e300f64;
        for e in 1..=3 {
            if self.eng[e].started && self.eng[e].start_t < t0 {
                t0 = self.eng[e].start_t;
            }
        }
        if t0 < 1e299 {
            t0 + 6.6
        } else {
            -1e300
        }
    }

    pub fn started(&self) -> bool {
        (1..=3).any(|e| self.eng[e].started)
    }

    fn set_phase(&mut self, e: usize, phase: i32, mode: i32, t: f64) {
        if phase != self.eng[e].phase {
            self.eng[e].phase_t = t;
        }
        self.eng[e].phase = phase;
        self.eng[e].mode = mode;
    }

    /// Bring engine e up to time t (eiumodel.c update()).
    fn update(&mut self, e: usize, t: f64) {
        let (phase, start_t, target, pc_at, shut_t, shut_pc) = (
            self.eng[e].phase,
            self.eng[e].start_t,
            self.eng[e].target,
            self.eng[e].pc_at,
            self.eng[e].shut_t,
            self.eng[e].shut_pc,
        );
        if phase == PH_START || phase == PH_MAIN {
            let tau = t - start_t;
            let mut phase = phase;
            let mut mode = self.eng[e].mode;
            if phase == PH_START {
                if tau >= 2.4 {
                    phase = PH_MAIN;
                    mode = 1;
                    self.eng[e].phase_t = start_t + 2.4;
                } else if tau >= 1.5 {
                    mode = 2; // thrust buildup
                }
                self.eng[e].phase = phase;
                self.eng[e].mode = mode;
            }
            if tau < 3.5 {
                // START: nothing for half a second, then a smooth rise to the
                // commanded level by 3.5 s.
                // NOTES: eiumodel.c:159 rise curve verbatim; 3.14159265358979 is stock's own literal.
                #[allow(clippy::approx_constant)]
                let f = if tau < 0.5 {
                    0.0
                } else {
                    0.5 - 0.5 * (3.14159265358979f64 * (tau - 0.5) / 3.0).cos()
                };
                self.eng[e].pc = target * f;
            } else {
                // MAINSTAGE: slew toward the commanded throttle at 10%/s
                let mut dt = t - pc_at;
                if dt < 0.0 {
                    dt = 0.0;
                }
                let step = 10.0 * dt;
                let pc = self.eng[e].pc;
                self.eng[e].pc = if pc < target {
                    target.min(pc + step)
                } else {
                    target.max(pc - step)
                };
            }
        } else if phase == PH_SHUT || phase == PH_POST {
            // SHUTDOWN: decay with PASS's own 0.958 s tail-off time constant.
            let tau = t - shut_t;
            self.eng[e].pc = shut_pc * (-tau / 0.958f64).exp();
            if self.eng[e].pc < 0.5 {
                self.eng[e].pc = 0.0;
            }
            if phase == PH_SHUT {
                self.eng[e].mode = if tau < 0.1 { 1 } else if tau < 0.8 { 2 } else { 3 };
                if tau >= 2.0 {
                    self.set_phase(e, PH_POST, 1, shut_t + 2.0);
                }
            }
        } else {
            self.eng[e].pc = 0.0;
        }
        // YAGPC_SSME_FAIL: the engine shuts itself down at the Pc it just reached
        if self.fail_at[e] >= 0.0 && !self.fail_done[e] && (self.eng[e].phase == PH_START || self.eng[e].phase == PH_MAIN) {
            let t0 = self.srb_ignition();
            if t0 > -1e299 && t >= t0 + self.fail_at[e] {
                self.fail_done[e] = true;
                self.eng[e].shut_t = t;
                self.eng[e].shut_pc = self.eng[e].pc;
                self.set_phase(e, PH_SHUT, 1, t);
            }
        }
        self.eng[e].pc_at = t;
    }

    /// The controller's chamber-pressure percent, brought up to time t.
    pub fn pc_percent(&mut self, e: usize, t: f64) -> f64 {
        if e < 1 || e > 3 {
            return 0.0;
        }
        self.update(e, t);
        self.eng[e].pc
    }

    /// A start command from the flight software (eiu_command's START path).
    pub fn start_enable(&mut self, e: usize) {
        self.eng[e].start_en = true;
    }
    pub fn start(&mut self, e: usize, t: f64) -> bool {
        self.update(e, t);
        if self.eng[e].start_en && self.eng[e].phase == PH_PREP {
            self.eng[e].started = true;
            self.eng[e].start_t = t;
            self.set_phase(e, PH_START, 1, t);
            true
        } else {
            false
        }
    }
    /// The throttle command: K = (word >> 8) - 6, the Block II/IIA levels
    /// (104 -> 104.5, < 67 -> 67).
    pub fn throttle(&mut self, e: usize, k: i32) {
        self.eng[e].target = if k == 104 { 104.5 } else if k < 67 { 67.0 } else { k as f64 };
    }
    pub fn shutdown_enable(&mut self, e: usize) {
        self.eng[e].shut_en = true;
    }
    pub fn shutdown(&mut self, e: usize, t: f64) {
        self.update(e, t);
        let ph = self.eng[e].phase;
        if ph == PH_SHUT || ph == PH_POST {
            return;
        }
        if self.eng[e].shut_en && (ph == PH_START || ph == PH_MAIN) {
            self.eng[e].shut_t = t;
            self.eng[e].shut_pc = self.eng[e].pc;
            self.set_phase(e, PH_SHUT, 1, t);
        }
    }
}
