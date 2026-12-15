//! THE KU-BAND RENDEZVOUS RADAR — port of stock `kuradar.c` (see the stock
//! file in `oracle/stock/` for the full source commentary).
use crate::veh::Vehicle;
use crate::Env;

pub const KU_PWR_ON: u16 = 0x8000;
pub const KU_MODE_MASK: u16 = 0x0003;
#[allow(dead_code)]
pub const KU_MODE_COMM: u16 = 0x0000;
#[allow(dead_code)]
pub const KU_MODE_PASSIVE: u16 = 0x0001;
pub const KU_MODE_COOP: u16 = 0x0002;
pub const KU_SEL_MASK: u16 = 0x000C;
pub const KU_SEL_GPC: u16 = 0x0000;
pub const KU_SEL_DESIG: u16 = 0x0004;
pub const KU_SEL_AUTO: u16 = 0x0008;
pub const KU_SEL_SLEW: u16 = 0x000C;
pub const KU_OUT_HIGH: u16 = 0x0010;
pub const KU_SELF_TEST: u16 = 0x0020;

// NOTES: kuradar.c:87 `#define PI` — stock literal, not consts::PI (transcription risk).
#[allow(clippy::approx_constant)]
const PI: f64 = 3.14159265358979323846;
const D2R: f64 = PI / 180.0;
const R2D: f64 = 180.0 / PI;
const FT: f64 = 0.3048;
const ANG_LSB_DEG: f64 = 0.0878906;
const RATE_LSB: f64 = 0.017453293; // CGIK_DEG_RAD: mrad/s a count
const RNG_LSB_KFT: f64 = 0.005 / 16.0;
const RDOT_LSB: f64 = 0.05;
const K_COS: f64 = 0.3907311;
const K_SIN: f64 = 0.9205048;

const M_BODY_TO_RR: [[f64; 3]; 3] = [
    [0.3907311, 0.9205048, 0.0],
    [-0.9205048, 0.3907311, 0.0],
    [0.0, 0.0, 1.0],
];
const ANT_BODY_FT: [f64; 3] = [45.738, 11.13, -5.79]; // GLR_R_OFFSET_BODY as flown

/// The truth the last read measured (kuradar.h KuTruth).
#[derive(Clone, Copy, Debug, Default)]
pub struct KuTruth {
    pub range_ft: f64,
    pub rdot_fps: f64,
    pub u: [f64; 3],
    pub locked: bool,
    pub visible: bool,
}

#[derive(Clone, Debug)]
pub struct KuRadar {
    panel: u16,
    panel_heard: bool,
    locked: bool,
    search_start: f64,
    search_need: f64,
    wander: [f64; 2],
    wander_t: f64,
    last_t: f64,
    last_roll: f64,
    last_pitch: f64,
    have_last: bool,
    rng: u64,
    reads: i64,
    locks: i64,
    losses: i64,
    truth: KuTruth,
    noiseless: bool,
    acq_ft: f64, // cached YAGPC_KU_ACQ_KFT * 1000 (acq_ft()'s acqFt)
    wander_m: f64, // cached YAGPC_KU_WANDER_M
}

impl KuRadar {
    /// The stock `static Radar rr` initializers: searchStart -1, the splitmix
    /// seed; the env caches are filled lazily like stock's (same values).
    pub fn new(env: &Env) -> Self {
        KuRadar {
            panel: 0,
            panel_heard: false,
            locked: false,
            search_start: -1.0,
            search_need: 0.0,
            wander: [0.0; 2],
            wander_t: 0.0,
            last_t: 0.0,
            last_roll: 0.0,
            last_pitch: 0.0,
            have_last: false,
            rng: 0x9E3779B97F4A7C15,
            reads: 0,
            locks: 0,
            losses: 0,
            truth: KuTruth::default(),
            noiseless: false,
            acq_ft: {
                let k = env.get("YAGPC_KU_ACQ_KFT").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                (if k > 0.0 { k } else { 150.0 }) * 1000.0
            },
            wander_m: env.get("YAGPC_KU_WANDER_M").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.3),
        }
    }

    fn uniform(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        ((self.rng >> 11) as f64 + 0.5) / 9007199254740992.0
    }

    fn gauss(&mut self) -> f64 {
        if self.noiseless {
            return 0.0;
        }
        let a = self.uniform();
        let b = self.uniform();
        (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos()
    }

    pub fn panel_word(&mut self, word: u16, _t: f64) {
        let was = self.panel;
        self.panel = word;
        self.panel_heard = true;
        // a change of power, mode or steering starts the acquisition over
        if (was ^ word) & (KU_PWR_ON | KU_MODE_MASK | KU_SEL_MASK) != 0 {
            if self.locked {
                self.losses += 1;
            }
            self.locked = false;
            self.search_start = -1.0;
        }
    }

    fn radar_on(&self) -> bool {
        (self.panel & KU_PWR_ON) != 0 && (self.panel & KU_MODE_MASK) != KU_MODE_COMM
    }

    /// The geometry at the current vehicle state: None without a target.
    fn geometry(&self, veh: &Vehicle) -> Option<KuTruth> {
        if !veh.enabled() || veh.target_count() < 1 {
            return None;
        }
        let tg = veh.target(0)?;
        let s = veh.state();
        let r = crate::veh::qmat(&s.q); // body -> M50
        let d = [ANT_BODY_FT[0] * FT, ANT_BODY_FT[1] * FT, ANT_BODY_FT[2] * FT];
        let wxd = [
            s.w[1] * d[2] - s.w[2] * d[1],
            s.w[2] * d[0] - s.w[0] * d[2],
            s.w[0] * d[1] - s.w[1] * d[0],
        ];
        let mut pa = [0.0; 3];
        let mut va = [0.0; 3];
        for i in 0..3 {
            pa[i] = s.r[i] + r[i][0] * d[0] + r[i][1] * d[1] + r[i][2] * d[2];
            va[i] = s.v[i] + r[i][0] * wxd[0] + r[i][1] * wxd[1] + r[i][2] * wxd[2];
        }
        let mut rel = [0.0; 3];
        let mut vrel = [0.0; 3];
        for i in 0..3 {
            rel[i] = tg.r[i] - pa[i];
            vrel[i] = tg.v[i] - va[i];
        }
        let rn = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
        if rn < 1.0 {
            return None;
        }
        let mut ub = [0.0; 3];
        for i in 0..3 {
            ub[i] = (r[0][i] * rel[0] + r[1][i] * rel[1] + r[2][i] * rel[2]) / rn;
        }
        let mut o = KuTruth::default();
        for i in 0..3 {
            o.u[i] = M_BODY_TO_RR[i][0] * ub[0] + M_BODY_TO_RR[i][1] * ub[1] + M_BODY_TO_RR[i][2] * ub[2];
        }
        o.range_ft = rn / FT;
        o.rdot_fps = (rel[0] * vrel[0] + rel[1] * vrel[1] + rel[2] * vrel[2]) / rn / FT;
        // behind the body: more than 30 deg below the X-Y plane (+Z down)
        o.visible = ub[2] < (30.0 * D2R).sin();
        Some(o)
    }

    /// Roll and pitch (deg) for a line of sight in sensor axes: GLBRRA inverted.
    fn roll_pitch(u: &[f64; 3], roll: &mut f64, pitch: &mut f64) {
        let (w1, w2, w3) = (-u[0], u[1], -u[2]);
        let mut a = -(K_COS * w1 + K_SIN * w2);
        let b = K_SIN * w1 - K_COS * w2;
        a = if a > 1.0 { 1.0 } else if a < -1.0 { -1.0 } else { a };
        *pitch = a.asin() * R2D;
        *roll = b.atan2(w3) * R2D;
    }

    fn sign_mag(x: f64, lsb: f64, bits: u32, shift: u32) -> u16 {
        let mut m = (x.abs() / lsb + 0.5).floor();
        let mx = ((1u32 << bits) - 1) as f64;
        if m > mx {
            m = mx;
        }
        ((if x < 0.0 { 0x8000u32 } else { 0 }) | ((m as u32) << shift)) as u16
    }

    /// The ten data words, at vehicle time t (s).
    pub fn read(&mut self, veh: &Vehicle, t: f64) -> [u16; 10] {
        let mut w = [0u16; 10];
        self.reads += 1;
        let geo = self.geometry(veh);
        let have = geo.is_some();
        let mut g = geo.unwrap_or_default();
        g.locked = false;
        if !self.radar_on() {
            self.locked = false;
            self.search_start = -1.0;
            self.have_last = false;
            self.truth = g;
            return w;
        }
        let sel = self.panel & KU_SEL_MASK;
        w[0] = 0x8000;
        if sel == KU_SEL_AUTO {
            w[0] |= 0x4000;
        } else if sel == KU_SEL_DESIG {
            w[0] |= 0x2000;
        } else if sel == KU_SEL_GPC {
            w[0] |= 0x1000;
        }
        if self.panel & KU_SELF_TEST != 0 {
            w[0] |= 0x0040;
            self.truth = g;
            return w;
        }
        let acq = self.acq_ft;
        let reach = have && g.visible && g.range_ft >= 30.0;
        if self.locked && !(reach && g.range_ft <= 1.1 * acq) {
            self.locked = false;
            self.losses += 1;
            self.search_start = -1.0;
        }
        if !self.locked && sel != KU_SEL_SLEW && reach && g.range_ft <= acq {
            if self.search_start < 0.0 || t < self.search_start {
                self.search_start = t;
                self.search_need = 8.0 + 12.0 * self.uniform();
            } else if t - self.search_start >= self.search_need {
                self.locked = true;
                self.locks += 1;
                self.have_last = false;
                self.wander = [0.0; 2];
                self.wander_t = t;
            }
        } else if !self.locked {
            self.search_start = -1.0;
        }
        g.locked = self.locked;
        self.truth = g;
        if !self.locked {
            return w;
        }

        // the measurements
        let rng = g.range_ft;
        let (mut roll, mut pitch) = (0.0, 0.0);
        Self::roll_pitch(&g.u, &mut roll, &mut pitch);
        if rng < 3000.0 {
            let dt = t - self.wander_t;
            let tau = 30.0;
            let sg = (self.wander_m / (rng * FT)).atan() * R2D;
            let k = if dt > 0.0 { (-dt / tau).exp() } else { 1.0 };
            for i in 0..2 {
                self.wander[i] = self.wander[i] * k + sg * (1.0 - k * k).sqrt() * self.gauss();
            }
            roll += self.wander[0];
            pitch += self.wander[1];
        }
        self.wander_t = t;
        roll += 0.08 * self.gauss();
        pitch += 0.08 * self.gauss();
        let rm = rng + (15.0 * 15.0 + (0.0015 * rng) * (0.0015 * rng)).sqrt() * self.gauss();
        let rdm = g.rdot_fps + 0.3 * self.gauss();
        let rng_good = !((self.panel & KU_OUT_HIGH) != 0 && rng < 300.0);
        w[0] |= 3u16 << 7; // A = 4: angles and their rates good
        w[1] = 0x2000 | if rng_good { 3 } else { 0 }; // TRACK; R = 4 or 1
        w[2] = Self::sign_mag(roll, ANG_LSB_DEG, 12, 3);
        w[3] = Self::sign_mag(pitch, ANG_LSB_DEG, 11, 4);
        if rng_good {
            w[4] = Self::sign_mag(rdm, RDOT_LSB, 15, 0);
            let mut c = ((if rm < 0.0 { 0.0 } else { rm }) / 1000.0 / RNG_LSB_KFT + 0.5).floor();
            if c > 8388607.0 {
                c = 8388607.0;
            }
            let n = c as u32;
            w[6] = (n >> 7) as u16;
            w[7] = ((n & 0x7F) << 9) as u16;
        }
        if self.have_last && t > self.last_t {
            let mut dr = roll - self.last_roll;
            if dr > 180.0 {
                dr -= 360.0;
            }
            if dr < -180.0 {
                dr += 360.0;
            }
            w[8] = Self::sign_mag(dr * D2R * 1000.0 / (t - self.last_t), RATE_LSB, 14, 1);
            w[9] = Self::sign_mag((pitch - self.last_pitch) * D2R * 1000.0 / (t - self.last_t), RATE_LSB, 14, 1);
        }
        self.last_t = t;
        self.last_roll = roll;
        self.last_pitch = pitch;
        self.have_last = true;
        w
    }

    /// A session capture (kuradar_save): format, panel, lock, search, rng low 48.
    pub fn save(&self) -> Vec<f64> {
        vec![
            1.0,
            if self.panel_heard { self.panel as f64 } else { -1.0 },
            if self.locked { 1.0 } else { 0.0 },
            self.search_start,
            self.search_need,
            (self.rng & 0x0000_FFFF_FFFF_FFFF) as f64,
        ]
    }

    pub fn load(&mut self, b: &[f64], t_cap: f64) {
        if b.len() < 6 || b[0] != 1.0 {
            return;
        }
        self.panel_heard = b[1] >= 0.0;
        self.panel = if self.panel_heard { b[1] as u16 } else { 0 };
        self.locked = b[2] != 0.0;
        self.search_start = if b[3] >= 0.0 { b[3] - t_cap } else { -1.0 };
        self.search_need = b[4];
        let s = b[5] as u64;
        self.rng = if s != 0 { s } else { 0x9E3779B97F4A7C15 };
        self.have_last = false;
    }

    /// kuradar_report, as text (the probe goldens it through captured stderr).
    pub fn report(&self) -> String {
        if self.reads == 0 {
            return String::new();
        }
        format!(
            "kuradar: {} reads, panel {:04x}, {} locks, {} losses, {}\n",
            self.reads, self.panel, self.locks, self.losses,
            if self.locked { "locked" } else { "not locked" }
        )
    }

    pub fn truth(&self) -> KuTruth {
        self.truth
    }

    pub fn set_noiseless(&mut self, off: bool) {
        self.noiseless = off;
    }
}
