//! THE LANDING AIDS — port of stock `landaids.c` (MSBLS, TACAN, radar
//! altimeters; see `oracle/stock/landaids.c` for the full source commentary).

use crate::veh::Vehicle;
use crate::Env;

const FT_M: f64 = 0.3048;
const PASS_A_FT: f64 = 20925741.4698;
const PASS_F: f64 = 1.0 / 298.3;
const MLS_RANGE_FT_PER_COUNT: f64 = 10.36 / 4096.0 * 6076.1155;
const MLS_DEG_PER_COUNT: f64 = 16.0 / 4096.0;
const MLS_MAX_COUNT: i64 = 0x1FFF;
const MLS_AZ_COVER_DEG: f64 = 15.0;
const MLS_EL_MIN_DEG: f64 = 0.0;
const MLS_EL_MAX_DEG: f64 = 30.0;
const RA_MAX_FT: f64 = 5000.0;
const RA_ANT_FT: f64 = 12.915;
const RA_ANT_RAD: f64 = 2.005;
const RW_MAX: usize = 90;
const MLS_MAX: usize = 15;
// NOTES: landaids.c:74 `#define LA_PI` — stock literal, not consts::PI (transcription risk).
#[allow(clippy::approx_constant)]
const LA_PI: f64 = 3.14159265358979323846;
const TACAN_MAX: usize = 90;
const TACAN_MAX_NMI: f64 = 400.0;
const NMI_FT: f64 = 6076.1155;
const RW_BLEND_FT: f64 = 40000.0;

#[derive(Clone, Debug)]
pub struct Runway {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub az: f64,
    pub id: String, // "" marks an empty slot (stock id[0] == 0)
}

#[derive(Clone, Debug)]
pub struct Mls {
    pub rw: i32,
    pub raz: [f64; 3],
    pub el: [f64; 3],
    pub mraz: [[f64; 3]; 3],
    pub mel: [[f64; 3]; 3],
}

#[derive(Clone, Debug)]
pub struct Tacan {
    pub slot: i32,
    pub channel: i32,
    pub y: bool,
    pub dme: bool,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub magvar: f64,
    pub ef: [f64; 3],
    pub m: [[f64; 3]; 3],
    pub id: String,
}

#[derive(Clone, Debug)]
struct Tun {
    ctrl: u16,
    ant: u16,
    have: bool,
    t_lock: f64,
    t_last: f64,
    g_end: f64,
    g_sign: f64,
}

#[derive(Clone, Debug)]
pub struct LandAids {
    rws: Vec<Runway>, // by slot - 1
    mls: Vec<Mls>,
    tac: Vec<Tacan>,
    n_rw: usize,
    n_mls: usize,
    n_tac: usize,
    dither: u32,
    tun: [Tun; 4],
    gpc_mode: [i32; 4], // O7 rotary: 1 GPC, 0 not, -1 no panel heard: GPC
    seed: [u32; 4],
    tac_last_t: [f64; 4], // stock's static lastT[4] inside tacan_measure
    env: Env,
    pub ground_provider_registered: bool, // vehdyn_set_ground_provider(nRw>0)
}

fn geodetic_to_ef(lat: f64, lon: f64, alt: f64, r: &mut [f64; 3]) {
    let c = lat.cos();
    let s = lat.sin();
    let d = (1.0 - PASS_F) * (1.0 - PASS_F);
    let n = PASS_A_FT / (c * c + s * s * d).sqrt();
    let eq = (n + alt) * c;
    r[0] = eq * lon.cos();
    r[1] = eq * lon.sin();
    r[2] = (d * n + alt) * s;
}

/// GNM_EF_TO_SCANNER: rows X along the bearing, Y left, Z up.
fn ef_to_scanner(lat: f64, lon: f64, az: f64, m: &mut [[f64; 3]; 3]) {
    let (sl, cl) = (lat.sin(), lat.cos());
    let (so, co) = (lon.sin(), lon.cos());
    let n = [-sl * co, -sl * so, cl];
    let e = [-so, co, 0.0];
    let dn = [-cl * co, -cl * so, -sl];
    let (ca, sa) = (az.cos(), az.sin());
    for j in 0..3 {
        m[0][j] = ca * n[j] + sa * e[j];
        m[1][j] = -(ca * e[j] - sa * n[j]);
        m[2][j] = -dn[j];
    }
}

impl Default for LandAids {
    fn default() -> Self {
        Self::new(Env::default())
    }
}

impl LandAids {
    pub fn new(env: Env) -> Self {
        LandAids {
            rws: (0..RW_MAX)
                .map(|_| Runway { lat: 0.0, lon: 0.0, alt: 0.0, az: 0.0, id: String::new() })
                .collect(),
            mls: (0..MLS_MAX)
                .map(|_| Mls { rw: 0, raz: [0.0; 3], el: [0.0; 3], mraz: [[0.0; 3]; 3], mel: [[0.0; 3]; 3] })
                .collect(),
            tac: (0..TACAN_MAX)
                .map(|_| Tacan {
                    slot: 0, channel: 0, y: false, dme: false,
                    lat: 0.0, lon: 0.0, alt: 0.0, magvar: 0.0,
                    ef: [0.0; 3], m: [[0.0; 3]; 3], id: String::new(),
                })
                .collect(),
            n_rw: 0,
            n_mls: 0,
            n_tac: 0,
            dither: 0,
            tun: core::array::from_fn(|_| Tun {
                ctrl: 0, ant: 0, have: false, t_lock: -1.0, t_last: 0.0, g_end: 0.0, g_sign: 0.0,
            }),
            gpc_mode: [-1; 4],
            seed: [0, 12345, 67890, 24680],
            tac_last_t: [-1.0; 4],
            env,
            ground_provider_registered: false,
        }
    }

    /// The stock lazy `load()` of the YAGPC_NAVAIDS file.  The Rust entry
    /// point takes the path directly (the probe's envcache value == the
    /// driver's fixture path); returns false if the file could not be read.
    pub fn load(&mut self, path: &str) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else {
            // stock prints "cannot read YAGPC_NAVAIDS %s" to stderr; the
            // probe's operational stderr is not goldened.
            return false;
        };
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.is_empty() {
                continue;
            }
            if f[0] == "runway" && line.starts_with("runway ") && f.len() >= 7 {
                let slot = f[1].parse::<i32>().unwrap_or(0);
                if let (true, (Some(lat), Some(lon), Some(alt), Some(az))) = (
                    (1..=RW_MAX as i32).contains(&slot),
                    (f[3].parse::<f64>().ok(), f[4].parse::<f64>().ok(),
                     f[5].parse::<f64>().ok(), f[6].parse::<f64>().ok()),
                ) {
                    let r = &mut self.rws[(slot - 1) as usize];
                    r.lat = lat;
                    r.lon = lon;
                    r.alt = alt;
                    r.az = az;
                    r.id = f[2].chars().take(7).collect(); // PASS ids are six characters
                    self.n_rw = self.n_rw.max(slot as usize);
                }
            } else if f[0] == "tacan" && line.starts_with("tacan ") && f.len() >= 9 {
                let slot = f[1].parse::<i32>().unwrap_or(0);
                let ch = f[3].parse::<i32>().unwrap_or(0);
                let q = (f[5].parse::<f64>().ok(), f[6].parse::<f64>().ok(),
                         f[7].parse::<f64>().ok(), f[8].parse::<f64>().ok());
                if let (true, (Some(lat), Some(lon), Some(alt), Some(magvar))) =
                    ((1..=TACAN_MAX as i32).contains(&slot), q)
                {
                    let md = f[4].as_bytes();
                    let t = &mut self.tac[(slot - 1) as usize];
                    t.slot = slot;
                    t.channel = ch;
                    t.y = !md.is_empty() && (md[0] == b'Y' || md[0] == b'y');
                    t.lat = lat;
                    t.lon = lon;
                    t.alt = alt;
                    t.magvar = magvar;
                    // a trailing "DME" token marks a range-only station
                    t.dme = f.get(9).is_some_and(|s| *s == "DME");
                    t.id = f[2].chars().take(7).collect();
                    let mut ef = [0.0; 3];
                    geodetic_to_ef(t.lat, t.lon, t.alt, &mut ef);
                    t.ef = ef;
                    // GNG_EF_TO_TOPDET: rows north, east, down
                    let (sl, cl) = (t.lat.sin(), t.lat.cos());
                    let (so, co) = (t.lon.sin(), t.lon.cos());
                    t.m = [
                        [-sl * co, -sl * so, cl],
                        [-so, co, 0.0],
                        [-cl * co, -cl * so, -sl],
                    ];
                    self.n_tac = self.n_tac.max(slot as usize);
                }
            } else if f[0] == "mls" && line.starts_with("mls ") && f.len() >= 11 {
                let slot = f[1].parse::<i32>().unwrap_or(0);
                let rw = f[2].parse::<i32>().unwrap_or(0);
                let v: Option<Vec<f64>> = f[3..11].iter().map(|s| s.parse::<f64>().ok()).collect();
                if let (true, Some(v)) = ((1..=MLS_MAX as i32).contains(&slot), v) {
                    let m = &mut self.mls[(slot - 1) as usize];
                    m.rw = rw;
                    geodetic_to_ef(v[0], v[1], v[2], &mut m.raz);
                    ef_to_scanner(v[0], v[1], v[3], &mut m.mraz);
                    geodetic_to_ef(v[4], v[5], v[6], &mut m.el);
                    ef_to_scanner(v[4], v[5], v[7], &mut m.mel);
                    self.n_mls = self.n_mls.max(slot as usize);
                }
            }
        }
        self.ground_provider_registered = self.n_rw > 0;
        true
    }

    fn envd(&self, n: &str, dflt: f64) -> f64 {
        self.env.f64_d(n, dflt)
    }

    fn mag_word(counts: f64, sign: bool) -> u16 {
        let mut c = counts.abs().round() as i64; // lround
        if c > MLS_MAX_COUNT {
            c = MLS_MAX_COUNT;
        }
        (((c as u32) << 2) | (if sign && counts < 0.0 { 0x8000 } else { 0 })) as u16
    }

    /// MSBLS unit 1-3's three words (azimuth, elevation, range).
    pub fn mls_read(&mut self, veh: &Vehicle) -> [u16; 3] {
        let mut w = [0x0001u16; 3];
        if !veh.enabled() || self.n_mls == 0 {
            return w;
        }
        let (rm, _vm, _c) = veh.navbase_ef();
        let r = [rm[0] / FT_M, rm[1] / FT_M, rm[2] / FT_M];
        let mut best = -1i32;
        let (mut best_az, mut az, mut el, mut rng) = (1e9f64, 0.0, 0.0, 0.0);
        for k in 0..self.n_mls {
            let (raz, mraz, mel, rw) = {
                let m = &self.mls[k];
                (m.raz, m.mraz, m.mel, m.rw)
            };
            if rw == 0 {
                continue;
            }
            let mut d = [0.0; 3];
            let mut sa = [0.0; 3];
            for i in 0..3 {
                d[i] = r[i] - raz[i];
            }
            for i in 0..3 {
                sa[i] = mraz[i][0] * d[0] + mraz[i][1] * d[1] + mraz[i][2] * d[2];
            }
            if sa[0] <= 0.0 {
                continue; // behind the azimuth scanner
            }
            let a = (sa[1] / sa[0]).atan() * 180.0 / LA_PI;
            let rr = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if a.abs() > MLS_AZ_COVER_DEG || rr / MLS_RANGE_FT_PER_COUNT > MLS_MAX_COUNT as f64 {
                continue;
            }
            let mut se = [0.0; 3];
            for i in 0..3 {
                d[i] = r[i] - self.mls[k].el[i];
            }
            for i in 0..3 {
                se[i] = mel[i][0] * d[0] + mel[i][1] * d[1] + mel[i][2] * d[2];
            }
            let e = if se[0] > 0.0 { (se[2] / se[0]).atan() * 180.0 / LA_PI } else { -90.0 };
            if a.abs() < best_az {
                best_az = a.abs();
                best = k as i32;
                az = a;
                el = e;
                rng = rr;
            }
        }
        if best < 0 {
            return w;
        }
        self.dither = self.dither.wrapping_add(1);
        let dj = if self.dither & 1 == 1 { 0.5 } else { -0.5 }; // a count's worth of motion
        w[0] = Self::mag_word(az / MLS_DEG_PER_COUNT + dj, true);
        if el >= MLS_EL_MIN_DEG && el <= MLS_EL_MAX_DEG {
            w[1] = Self::mag_word(el / MLS_DEG_PER_COUNT - dj, false);
        }
        w[2] = Self::mag_word(rng / MLS_RANGE_FT_PER_COUNT + dj, false);
        w
    }

    /// Height of a point above PASS's ellipsoid, ft (the standard iteration).
    fn ellipsoid_height_ft(r: &[f64; 3]) -> f64 {
        let e2 = PASS_F * (2.0 - PASS_F);
        let p = (r[0] * r[0] + r[1] * r[1]).sqrt();
        let mut lat = (r[2]).atan2(p * (1.0 - e2));
        let mut h = 0.0f64;
        for _ in 0..5 {
            let s = lat.sin();
            let n = PASS_A_FT / (1.0 - e2 * s * s).sqrt();
            h = p / lat.cos() - n;
            lat = r[2].atan2(p * (1.0 - e2 * n / (n + h)));
        }
        h
    }

    /// a channel's control-register bits, 0x2000 for Y (GVQSIT.hal:393-401)
    fn channel_word(ch: i32, y: bool) -> u16 {
        let v = if ch < 0 { -ch } else { ch };
        let a = (v + 6 * (v / 10)) as u32;
        let mut w = 0u16;
        for k in 0..8 {
            if a & (1u32 << k) != 0 {
                w |= 0x0100u16 >> k;
            }
        }
        w | (if y { 0x2000 } else { 0 })
    }

    fn gauss(st: &mut u32) -> f64 {
        *st = st.wrapping_mul(1664525).wrapping_add(1013904223);
        let u1 = ((*st >> 8) as f64 + 1.0) / 16777217.0;
        *st = st.wrapping_mul(1664525).wrapping_add(1013904223);
        let u2 = ((*st >> 8) as f64 + 1.0) / 16777217.0;
        (-2.0 * u1.ln()).sqrt() * (2.0 * LA_PI * u2).cos()
    }

    pub fn tacan_glitch(&mut self, unit: usize, deg: f64, until: f64) {
        if unit < 1 || unit > 3 {
            return;
        }
        self.tun[unit].g_sign = deg;
        self.tun[unit].g_end = until;
    }

    pub fn tacan_gpc(&mut self, unit: usize, gpc: i32) {
        if unit >= 1 && unit <= 3 {
            self.gpc_mode[unit] = if gpc != 0 { 1 } else { 0 };
        }
    }

    /// The GPC's write to the TACAN control register and antenna word.
    pub fn tacan_command(&mut self, unit: usize, ctrl: u16, ant: u16, veh: &Vehicle) {
        if unit < 1 || unit > 3 {
            return;
        }
        if !self.tun[unit].have || self.tun[unit].ctrl != ctrl {
            // stock also stores tTuned here and never reads it — omitted.
            self.tun[unit].t_lock = -1.0;
        }
        self.tun[unit].ctrl = ctrl;
        self.tun[unit].ant = ant;
        self.tun[unit].have = true;
        let _ = veh;
    }

    /// the measurement for a unit: Some((rng_nmi, brg_deg, brg_ok)) when locked
    fn tacan_measure(
        &mut self,
        unit: usize,
        r: &[f64; 3],
        v: &[f64; 3],
        c: &[[f64; 3]; 3],
        veh: &Vehicle,
    ) -> Option<(f64, f64, bool)> {
        let cw = self.tun[unit].ctrl & 0x21FE;
        // SEVERAL STATIONS MAY SHARE A CHANNEL: take the NEAREST to the
        // vehicle, not the first in the file (ledger #380).
        let mut st: Option<usize> = None;
        {
            let mut best = 1.0e300f64;
            for k in 0..self.n_tac {
                if self.tac[k].slot == 0 || Self::channel_word(self.tac[k].channel, self.tac[k].y) != cw {
                    continue;
                }
                let mut dd = 0.0;
                for i in 0..3 {
                    dd += (r[i] - self.tac[k].ef[i]) * (r[i] - self.tac[k].ef[i]);
                }
                if dd < best {
                    best = dd;
                    st = Some(k);
                }
            }
        }
        let sk = st?;
        let t = if veh.enabled() { veh.state().t } else { 0.0 };
        let mut rb = [0.0; 3];
        let d: [f64; 3];
        let rn: f64;
        let h_veh: f64;
        for i in 0..3 {
            rb[i] = r[i] - v[i] * 0.029; // the 29 ms PASS takes back
        }
        // the selected antenna's place: bit 0x0400 clear = lower (belly), set = upper
        let upper = (self.tun[unit].ant & 0x0400) != 0;
        let mut off = [if upper { -2.0 } else { 6.0 }, 0.0, if upper { -4.0 } else { 2.5 }];
        if let Some(e) = self.env.get(if upper { "YAGPC_TACAN_ANT_UPPER" } else { "YAGPC_TACAN_ANT_LOWER" }) {
            // sscanf("%lf,%lf,%lf") overwrites only the fields it parses
            for (i, part) in e.split(',').take(3).enumerate() {
                if let Ok(x) = part.trim().parse::<f64>() {
                    off[i] = x;
                }
            }
        }
        let mut ant = [0.0; 3];
        for i in 0..3 {
            ant[i] = rb[i] + (c[i][0] * off[0] + c[i][1] * off[1] + c[i][2] * off[2]) / FT_M * FT_M;
        }
        let mut dd = [0.0; 3];
        for i in 0..3 {
            dd[i] = ant[i] - self.tac[sk].ef[i];
        }
        d = dd;
        rn = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        h_veh = Self::ellipsoid_height_ft(&rb);
        let nmi = rn / NMI_FT;
        self.tun[unit].t_last = t;
        if nmi > TACAN_MAX_NMI {
            self.tun[unit].t_lock = -1.0;
            return None;
        }
        let hv = if h_veh > 0.0 { h_veh } else { 0.0 };
        let hs = if self.tac[sk].alt > 0.0 { self.tac[sk].alt } else { 0.0 };
        if nmi > 1.23 * (hv.sqrt() + hs.sqrt()) {
            // beyond the radio horizon
            self.tun[unit].t_lock = -1.0;
            return None;
        }
        if h_veh > self.envd("YAGPC_TACAN_LOCK_ALT_FT", 1.0e9) {
            self.tun[unit].t_lock = -1.0;
            return None;
        }
        {
            // the plasma blackout ends at the lock Mach
            let (_ap, am) = veh.air_data();
            if am > self.envd("YAGPC_TACAN_LOCK_MACH", 9.6) {
                self.tun[unit].t_lock = -1.0;
                return None;
            }
        }
        // the station in the antenna's hemisphere: +Z is the belly
        let dv = [-d[0], -d[1], -d[2]];
        let mut bz = 0.0;
        for i in 0..3 {
            bz += c[i][2] * dv[i];
        }
        bz /= rn;
        if (upper && bz > 0.17) || (!upper && bz < -0.17) {
            self.tun[unit].t_lock = -1.0;
            return None;
        }
        if self.tun[unit].t_lock < 0.0 {
            self.tun[unit].t_lock = t; // the conditions now hold: the search starts
        }
        if t - self.tun[unit].t_lock < self.envd("YAGPC_TACAN_ACQ_S", 10.0) {
            return None;
        }
        let (m0, m1, m2, magvar, dme) = (
            self.tac[sk].m[0], self.tac[sk].m[1], self.tac[sk].m[2],
            self.tac[sk].magvar, self.tac[sk].dme,
        );
        let n_ = m0[0] * d[0] + m0[1] * d[1] + m0[2] * d[2];
        let e_ = m1[0] * d[0] + m1[1] * d[1] + m1[2] * d[2];
        let u_ = -(m2[0] * d[0] + m2[1] * d[1] + m2[2] * d[2]);
        let elev = u_.atan2((n_ * n_ + e_ * e_).sqrt()) * 180.0 / LA_PI; // vehicle elevation at the station
        let mut q = e_.atan2(n_) - magvar + LA_PI;
        q = q % (2.0 * LA_PI); // fmod
        if q < 0.0 {
            q += 2.0 * LA_PI;
        }
        let bias = (if unit == 2 { 1.0 } else if unit == 3 { -1.0 } else { 0.0 })
            * self.envd("YAGPC_TACAN_BRG_BIAS_DEG", 0.5);
        let sig = self.envd("YAGPC_TACAN_BRG_SIGMA_DEG", 0.3) * (if elev > 45.0 { 10.0 } else { 1.0 });
        // the 40 degree glitch: a Poisson event, then +/-40 deg until its end
        {
            let rate = self.envd("YAGPC_TACAN_GLITCH_PER_S", 1.0 / 900.0);
            let step = if self.tac_last_t[unit] < 0.0 { 0.0 } else { t - self.tac_last_t[unit] };
            self.tac_last_t[unit] = t;
            self.seed[unit] = self.seed[unit].wrapping_mul(1664525).wrapping_add(1013904223);
            let u = ((self.seed[unit] >> 8) as f64 + 0.5) / 16777216.0;
            if t >= self.tun[unit].g_end && step > 0.0 && step < 30.0 && u < rate * step {
                self.seed[unit] = self.seed[unit].wrapping_mul(1664525).wrapping_add(1013904223);
                let u2 = ((self.seed[unit] >> 8) as f64 + 0.5) / 16777216.0;
                self.tun[unit].g_end = t + 5.0 + 25.0 * u2;
                self.tun[unit].g_sign = if self.seed[unit] & 0x100 != 0 { 40.0 } else { -40.0 };
            }
        }
        let glitch = if t < self.tun[unit].g_end { self.tun[unit].g_sign } else { 0.0 };
        let mut brg_deg = q * 180.0 / LA_PI + bias + glitch + Self::gauss(&mut self.seed[unit]) * sig;
        let mut rng_nmi = nmi + Self::gauss(&mut self.seed[unit]) * self.envd("YAGPC_TACAN_RNG_SIGMA_NMI", 0.03);
        if rng_nmi < 0.0 {
            rng_nmi = 0.0;
        }
        brg_deg = (brg_deg + 720.0) % 360.0;
        let brg_ok = elev <= 70.0 && !dme; // a range-only (DME) station gives no bearing
        Some((rng_nmi, brg_deg, brg_ok))
    }

    fn odd_parity(v: u16) -> u16 {
        if v.count_ones() & 1 == 0 {
            v | 0x0001
        } else {
            v
        }
    }

    /// THE RUNWAY TABLE'S GROUND at a point (EF, ft), inverse-square blended.
    fn runway_ground_ft(&self, r: &[f64; 3], dflt: f64) -> f64 {
        let (mut sw, mut sa) = (0.0, 0.0);
        let (mut near, mut near_alt) = (1e30f64, dflt);
        for k in 0..self.n_rw {
            let rw = &self.rws[k];
            if rw.id.is_empty() {
                continue; // a slot the file left empty
            }
            let mut p = [0.0; 3];
            geodetic_to_ef(rw.lat, rw.lon, rw.alt, &mut p);
            let d2 = (r[0] - p[0]) * (r[0] - p[0]) + (r[1] - p[1]) * (r[1] - p[1]) + (r[2] - p[2]) * (r[2] - p[2]);
            if d2 < near {
                near = d2;
                near_alt = rw.alt;
            }
            if d2 < RW_BLEND_FT * RW_BLEND_FT {
                let w = (if d2 > 1.0 { 1.0 / d2 } else { 1.0 }) - 1.0 / (RW_BLEND_FT * RW_BLEND_FT);
                sw += w;
                sa += w * rw.alt;
            }
        }
        if sw > 0.0 { sa / sw } else { near_alt }
    }

    /// THE GROUND UNDER THE VEHICLE, ft above PASS's ellipsoid.
    pub fn ground_ft(&self, dflt: f64, veh: &Vehicle) -> f64 {
        if self.n_rw == 0 || !veh.enabled() {
            return dflt;
        }
        let (rm, _vm, _c) = veh.navbase_ef();
        let r = [rm[0] / FT_M, rm[1] / FT_M, rm[2] / FT_M];
        self.runway_ground_ft(&r, dflt)
    }

    /// FF unit 1-3's seven-word TACAN/RA read.
    pub fn tacan_ra(&mut self, unit: usize, veh: &Vehicle) -> [u16; 7] {
        let mut w = [0u16; 7];
        if unit < 1 || unit > 3 || !veh.enabled() {
            return w;
        }
        let (rm, vm, c) = veh.navbase_ef();
        let r = [rm[0] / FT_M, rm[1] / FT_M, rm[2] / FT_M];
        let vf = [vm[0] / FT_M, vm[1] / FT_M, vm[2] / FT_M];
        if self.n_tac > 0 && self.gpc_mode[unit] != 0 {
            // the TACAN: in GPC mode, powered, tuned by the GPC's command
            w[5] |= 0x5000; // power on, test status good
            w[6] = if self.tun[unit].have { self.tun[unit].ctrl } else { 0 };
            w[0] = 0x4000;
            w[1] = 0x0001;
            w[2] = 0x8000;
            w[3] = 0x0089; // no data, until locked
            if self.tun[unit].have {
                if let Some((rng, brg, bok)) = self.tacan_measure(unit, &r, &vf, &c, veh) {
                    let tb = brg / (90.0 / 2048.0);
                    let mut tb = tb.round() as i64;
                    if tb > 8191 {
                        tb -= 8192;
                    }
                    if bok {
                        w[0] = ((if tb >= 4096 { 0x6000u32 } else { 0 }) | (((tb as u32) & 0xFFF) << 1)) as u16;
                    }
                    let mut h = (rng * 100.0).round() as i64;
                    if h > 39999 {
                        h = 39999;
                    }
                    w[2] = ((((h / 10000) % 10) as u32) << 12
                        | (((h / 1000) % 10) as u32) << 8
                        | (((h / 100) % 10) as u32) << 4
                        | ((h / 10) % 10) as u32) as u16;
                    w[3] = ((((h % 10) as u32) << 12) | 0x0089) as u16;
                }
            }
        }
        if unit > 2 {
            return w; // only RA 1 and 2
        }
        w[5] |= 0x0400; // RA power on
        let ground = if self.n_rw > 0 { self.runway_ground_ft(&r, 0.0) } else { 0.0 };
        // pitch: the body X axis above the local horizontal
        let rn = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        let sinth = (c[0][0] * r[0] + c[1][0] * r[1] + c[2][0] * r[2]) / rn;
        let th = (if sinth < -1.0 { -1.0 } else if sinth > 1.0 { 1.0 } else { sinth }).asin();
        let mut ra = Self::ellipsoid_height_ft(&r) - ground - RA_ANT_FT * (RA_ANT_RAD - th).sin();
        if ra < 0.0 {
            ra = 0.0;
        }
        if ra > RA_MAX_FT {
            return w; // beyond range: not valid
        }
        w[4] = Self::odd_parity((((ra.round() as u32) & 0x1FFF) << 2 | 0x0002) as u16);
        w
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        (self.n_rw, self.n_mls, self.n_tac)
    }
}
