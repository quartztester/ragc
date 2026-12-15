//! THE STAR TRACKERS — port of stock `startrk.c` (the -Z/-Y image-dissector
//! trackers; see `oracle/stock/startrk.c` for the full source commentary).

use crate::startable::{STAR_TABLE, STAR_TABLE_N};
use crate::veh::{qmat, Vehicle};
use crate::Env;
use std::sync::OnceLock;

pub const STARTRK_LOCKED_TARGET: i32 = -2;

// NOTES: startrk.c:128-129 `#define D2R/R2D` — stock literal, not consts::PI (transcription risk).
#[allow(clippy::approx_constant)]
const D2R: f64 = 3.14159265358979323846 / 180.0;
#[allow(clippy::approx_constant)] // NOTES: startrk.c:129 verbatim.
const R2D: f64 = 180.0 / 3.14159265358979323846;
const LSB_DEG: f64 = 0.0025390625;
const OFFSET_STEP_DEG: f64 = 0.306452;
const FIELD_DEG: f64 = 5.0;
const FULL_RASTER_S: f64 = 10.0;
const OFFSET_RASTER_S: f64 = 1.0;
const OFFSET_HALF_DEG: f64 = 0.5;
const LED_H_DEG: f64 = 4.25;
const LED_V_DEG: f64 = -4.25;
const NOISE_ARCSEC: f64 = 20.0;
const RATE_DEGRADE_DEGS: f64 = 0.2;
const RATE_LOSE_DEGS: f64 = 0.5;
const RE_M: f64 = 6378137.0;
const ATMOS_M: f64 = 50000.0;
const C_MS: f64 = 299792458.0;
const ABER_RAD: f64 = 9.935105e-5;

const THRESHOLD_MAG: [f64; 4] = [3.5, 2.4, 2.0, 1.0];

// The rendezvous target.
const IN_M: f64 = 0.0254;
const NB_XO: f64 = 404.5; // the navigation base, vehdyn.c
const NB_YO: f64 = -0.8;
const NB_ZO: f64 = 422.6;
const DRY_CG_XO: f64 = 1100.0; // the body origin vehdyn_cg_offset is from
const DRY_CG_ZO: f64 = 375.0;
const TGT_STD_MAG: f64 = -2.0; // the ISS: 1000 km, phase 90 deg
const TGT_RADIUS_M: f64 = 44.6; // the photometric sphere: sqrt(109 x 73) / 2
const SUN_HALF_DEG: f64 = 0.267;
const TGT_MAXN: usize = 8;
const LOCK_TARGET0: i32 = -10; // locked: -10 - k for vehdyn target k

/// CGYS_TNBST (nav base -> tracker) as in memory on this tape.
const TNBST_TAPE: [[[f64; 3]; 3]; 3] = [
    [[0.0; 3]; 3],
    [
        [-0.00651344657, 0.999492586, -0.0311769098],
        [0.989126801, 0.00185892172, -0.147052646],
        [-0.146920085, -0.0314957425, -0.98863709],
    ],
    [
        [-0.965746284, -0.184594095, 0.182370245],
        [-0.186074317, 0.00279755401, -0.982531488],
        [0.180859327, -0.982810736, -0.0370500423],
    ],
];
/// STS-134's CGYS_TNBST, DASS_G2.ASC (YAGPC_STARTRK_MOUNT=flown).
const TNBST_FLOWN: [[[f64; 3]; 3]; 3] = [
    [[0.0; 3]; 3],
    [
        [-0.003824408, 0.99936384, -0.035458326],
        [0.989167929, -0.001422535, -0.146781087],
        [-0.146738112, -0.035635591, -0.988533258],
    ],
    [
        [-0.966022253, -0.183148861, 0.182366192],
        [-0.18538624, -0.00064284, -0.982665479],
        [0.180091262, -0.983084977, -0.033332285],
    ],
];
/// CGMS_TNBBODY (nav base -> body), as in memory on this tape.
const TNBBODY: [[f64; 3]; 3] = [
    [0.98293535, 0.0, -0.18395135],
    [0.0, 1.0, 0.0],
    [0.18395135, 0.0, 0.98293535],
];

const MODE_FULL: i32 = 0;
const MODE_OFFSET: i32 = 1;
const MODE_SELFTEST: i32 = 2;

#[derive(Clone, Debug)]
struct Trk {
    started: bool,
    powered: bool,
    door_open: bool,
    cmd: u16,
    mode: i32,
    t0: f64,
    last_t: f64,
    p_prev: f64, // the search's start, the last update, the raster's place
    locked: i32, // catalog index + 1, -1 the self-test light, 0 none, LOCK_TARGET0-k target k
    excl: [u8; STAR_TABLE_N],
    excl_tgt: u32, // targets left out by break track, a bit each
    shutter_closed: bool,
    sun_a: bool,
    hor_a: bool,
    moon_a: bool,
    alert: bool,
    st_fail: bool,
    st_ang_err: bool,
    st_start: f64,
    rng: u32,
    h: f64,
    v: f64,
    reads: i64,
    acquisitions: i64,
    breaks: i64,
    closes: i64,
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: &[f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
fn unit3(a: &mut [f64; 3]) {
    let n = norm(a);
    if n > 0.0 {
        a[0] /= n;
        a[1] /= n;
        a[2] /= n;
    }
}
fn angle_deg(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    let c = dot(a, b) / (norm(a) * norm(b));
    (if c > 1.0 { 1.0 } else if c < -1.0 { -1.0 } else { c }).acos() * R2D
}

/// The Sun's/Moon's equatorial-of-date -> M50 precession rotation.
const J2000_TO_B1950: [[f64; 3]; 3] = [
    [0.9999256782, 0.0111820610, 0.0048579479],
    [-0.0111820611, 0.9999374784, -0.0000271474],
    [-0.0048579477, -0.0000271765, 0.9999881997],
];
fn to_m50(v: &mut [f64; 3]) {
    let o = [
        J2000_TO_B1950[0][0] * v[0] + J2000_TO_B1950[0][1] * v[1] + J2000_TO_B1950[0][2] * v[2],
        J2000_TO_B1950[1][0] * v[0] + J2000_TO_B1950[1][1] * v[1] + J2000_TO_B1950[1][2] * v[2],
        J2000_TO_B1950[2][0] * v[0] + J2000_TO_B1950[2][1] * v[1] + J2000_TO_B1950[2][2] * v[2],
    ];
    *v = o;
}

/// The Sun's direction, and its ecliptic longitude and the obliquity (rad).
fn sun_dir(unix_t: f64) -> ([f64; 3], f64, f64) {
    let n = unix_t / 86400.0 + 2440587.5 - 2451545.0;
    let l = (280.460 + 0.9856474 * n) % 360.0 * D2R;
    let g = (357.528 + 0.9856003 * n) % 360.0 * D2R;
    let lam = l + (1.915 * g.sin() + 0.020 * (2.0 * g).sin()) * D2R;
    let eps = (23.439 - 0.0000004 * n) * D2R;
    let mut u = [lam.cos(), (eps.cos() * lam.sin()), (eps.sin() * lam.sin())];
    to_m50(&mut u);
    (u, lam, eps)
}

/// The Moon's geocentric position, m.
fn moon_pos(unix_t: f64) -> [f64; 3] {
    let t = (unix_t / 86400.0 + 2440587.5 - 2451545.0) / 36525.0;
    macro_rules! s {
        ($a:expr, $b:expr) => {
            (($a + $b * t) * D2R).sin()
        };
    }
    macro_rules! c {
        ($a:expr, $b:expr) => {
            (($a + $b * t) * D2R).cos()
        };
    }
    let lam = 218.32 + 481267.881 * t + 6.29 * s!(134.9, 477198.85) - 1.27 * s!(259.2, -413335.38)
        + 0.66 * s!(235.7, 890534.23) + 0.21 * s!(269.9, 954397.70) - 0.19 * s!(357.5, 35999.05)
        - 0.11 * s!(186.6, 966404.05);
    let bet = 5.13 * s!(93.3, 483202.03) + 0.28 * s!(228.2, 960400.87) - 0.28 * s!(318.3, 6003.18)
        - 0.17 * s!(217.6, -407332.20);
    let par = 0.9508 + 0.0518 * c!(134.9, 477198.85) + 0.0095 * c!(259.2, -413335.38)
        + 0.0078 * c!(235.7, 890534.23) + 0.0028 * c!(269.9, 954397.70);
    let dist = RE_M / (par * D2R).sin();
    let eps = 23.439 * D2R;
    let l = lam * D2R;
    let b = bet * D2R;
    let (x, y, z) = (b.cos() * l.cos(), b.cos() * l.sin(), b.sin());
    let mut r = [
        dist * x,
        dist * (eps.cos() * y - eps.sin() * z),
        dist * (eps.sin() * y + eps.cos() * z),
    ];
    to_m50(&mut r);
    r
}

// NOTES: startrk.c:326 gauss() Box-Muller literal verbatim (transcription risk).
#[allow(clippy::approx_constant)]
fn gauss(s: &mut Trk) -> f64 {
    s.rng = s.rng.wrapping_mul(1103515245).wrapping_add(12345);
    let u1 = ((s.rng >> 8) as f64 + 1.0) / 16777217.0;
    s.rng = s.rng.wrapping_mul(1103515245).wrapping_add(12345);
    let u2 = (s.rng >> 8) as f64 / 16777216.0;
    (-2.0 * u1.ln()).sqrt() * (2.0 * 3.14159265358979323846 * u2).cos()
}

#[derive(Clone, Copy, Debug)]
struct Sky {
    ok: bool,
    m: [[f64; 3]; 3],
    r: [f64; 3],
    v: [f64; 3],
    e: [f64; 3],
    rho: f64,
    rho_atm: f64,
    corr: [f64; 3],
    limit: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct TgtView {
    h: f64,
    v: f64,
    mag: f64,
    range: f64,
    #[allow(dead_code)] // mirrored from the stock TgtView; nothing here reads it
    lit: f64,
    phase_deg: f64,
    norad: i32,
}

#[derive(Clone, Debug)]
pub struct StarTrackers {
    trk: [Trk; 3],
    mount_flown: bool, // YAGPC_STARTRK_MOUNT=flown
}

impl Default for StarTrackers {
    fn default() -> Self {
        Self::new(&Env::default())
    }
}

impl StarTrackers {
    pub fn new(env: &Env) -> Self {
        StarTrackers {
            trk: core::array::from_fn(|_| Trk {
                started: false, powered: false, door_open: false, cmd: 0, mode: MODE_FULL,
                t0: 0.0, last_t: 0.0, p_prev: 0.0, locked: 0,
                excl: [0; STAR_TABLE_N], excl_tgt: 0,
                shutter_closed: false, sun_a: false, hor_a: false, moon_a: false, alert: false,
                st_fail: false, st_ang_err: false, st_start: 0.0, rng: 0, h: 0.0, v: 0.0,
                reads: 0, acquisitions: 0, breaks: 0, closes: 0,
            }),
            mount_flown: env.get("YAGPC_STARTRK_MOUNT") == Some("flown"),
        }
    }

    pub fn unit(ff_unit: i32) -> i32 {
        if ff_unit == 1 { 1 } else if ff_unit == 3 { 2 } else { 0 }
    }

    fn tnbst(&self) -> &[[[f64; 3]; 3]; 3] {
        if self.mount_flown { &TNBST_FLOWN } else { &TNBST_TAPE }
    }

    /// C(tracker k <- M50) at the truth attitude.
    fn c_st_m50(&self, k: usize, veh: &Vehicle) -> [[f64; 3]; 3] {
        let r = qmat(&veh.state().q); // body -> M50
        let tn = self.tnbst();
        let mut a = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] = tn[k][i][0] * TNBBODY[j][0] + tn[k][i][1] * TNBBODY[j][1]
                    + tn[k][i][2] * TNBBODY[j][2];
            }
        }
        let mut m = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = a[i][0] * r[j][0] + a[i][1] * r[j][1] + a[i][2] * r[j][2];
            }
        }
        m
    }

    fn sky_setup(&self, k: usize, veh: &Vehicle, t: f64) -> Sky {
        let mut sk = Sky {
            ok: false, m: [[0.0; 3]; 3], r: [0.0; 3], v: [0.0; 3], e: [0.0; 3],
            rho: 0.0, rho_atm: 0.0, corr: [0.0; 3], limit: 0.0,
        };
        if !veh.enabled() {
            return sk;
        }
        sk.m = self.c_st_m50(k, veh);
        sk.r = veh.state().r;
        sk.v = veh.state().v;
        let rn = norm(&sk.r);
        for i in 0..3 {
            sk.e[i] = -sk.r[i] / rn;
        }
        sk.rho = (if RE_M / rn > 1.0 { 1.0 } else { RE_M / rn }).asin() * R2D;
        sk.rho_atm = (if (RE_M + ATMOS_M) / rn > 1.0 { 1.0 } else { (RE_M + ATMOS_M) / rn }).asin() * R2D;
        for i in 0..3 {
            sk.corr[i] = sk.v[i] / C_MS;
        }
        let ux = veh.unix(t);
        if ux > 0.0 {
            let (su, lam, eps) = sun_dir(ux);
            let _ = su;
            let mut a = [lam.sin(), -(eps.cos() * lam.cos()), -(eps.sin() * lam.cos())];
            to_m50(&mut a);
            for i in 0..3 {
                sk.corr[i] += ABER_RAD * a[i];
            }
        }
        sk.limit = THRESHOLD_MAG[((self.trk[k].cmd >> 10) & 3) as usize];
        sk.ok = true;
        sk
    }

    /// Where catalog star i appears to the tracker: H, V (deg); None when it
    /// is not in front of the tracker, behind the Earth.
    fn star_hv(sk: &Sky, i: usize) -> Option<(f64, f64)> {
        let su = STAR_TABLE[i].u;
        let mut u = [su[0] + sk.corr[0], su[1] + sk.corr[1], su[2] + sk.corr[2]];
        unit3(&mut u);
        if angle_deg(&u, &sk.e) < sk.rho_atm {
            return None; // behind the Earth
        }
        let v0 = dot(&sk.m[0], &u);
        let v1 = dot(&sk.m[1], &u);
        let v2 = dot(&sk.m[2], &u);
        if v2 <= 0.0 {
            return None;
        }
        Some((v1.atan2(v2) * R2D, (-v0).atan2(v2) * R2D))
    }

    /// THE TARGET'S LIGHT.  A Lambert sphere seen at phase angle a: the
    /// centroid of its light in radii (the stock 60x60 lit-disc sum).
    fn photo_centroid(a_deg: f64) -> f64 {
        static TAB: OnceLock<[f64; 181]> = OnceLock::new();
        let tab = TAB.get_or_init(|| {
            const N: i32 = 60;
            let mut t = [0.0f64; 181];
            for d in 0..=180 {
                let a = d as f64 * D2R;
                let (sx, sz) = (a.sin(), a.cos());
                let (mut sum, mut sum_x) = (0.0, 0.0);
                for i in 0..N {
                    for j in 0..N {
                        let x = -1.0 + (i as f64 + 0.5) * 2.0 / N as f64;
                        let y = -1.0 + (j as f64 + 0.5) * 2.0 / N as f64;
                        let rr = x * x + y * y;
                        if rr >= 1.0 {
                            continue;
                        }
                        let ns = x * sx + (1.0 - rr).sqrt() * sz;
                        if ns <= 0.0 {
                            continue;
                        }
                        sum += ns;
                        sum_x += x * ns;
                    }
                }
                t[d] = if sum > 0.0 { sum_x / sum } else { 1.0 };
            }
            t
        });
        if a_deg <= 0.0 {
            return 0.0;
        }
        if a_deg >= 180.0 {
            return tab[180];
        }
        let i = a_deg as usize;
        tab[i] + (a_deg - i as f64) * (tab[i + 1] - tab[i])
    }

    /// The tracker's place, M50 m: the navigation base, from the truth c.g.
    fn tracker_pos(veh: &Vehicle) -> [f64; 3] {
        let s = veh.state();
        let cg = veh.cg_offset();
        let d = [
            -(NB_XO - DRY_CG_XO) * IN_M - cg[0],
            NB_YO * IN_M - cg[1],
            -(NB_ZO - DRY_CG_ZO) * IN_M - cg[2],
        ];
        let r = qmat(&s.q);
        [
            s.r[0] + r[0][0] * d[0] + r[0][1] * d[1] + r[0][2] * d[2],
            s.r[1] + r[1][0] * d[0] + r[1][1] * d[1] + r[1][2] * d[2],
            s.r[2] + r[2][0] * d[0] + r[2][1] * d[1] + r[2][2] * d[2],
        ]
    }

    /// Where vehdyn's target j appears to tracker k.
    fn target_view(&self, sk: &Sky, j: usize, t: f64, veh: &Vehicle) -> Option<TgtView> {
        let ux = veh.unix(t);
        if !sk.ok || ux <= 0.0 || j >= TGT_MAXN {
            return None;
        }
        let tg = veh.target(j)?;
        let (rt, id) = (tg.r, tg.norad);
        let p = Self::tracker_pos(veh);
        let mut d = [rt[0] - p[0], rt[1] - p[1], rt[2] - p[2]];
        let rr = norm(&d);
        if rr < 1.0 {
            return None;
        }
        // behind the Earth and its air: the sight line's nearest point
        let tc = -dot(&p, &d) / (rr * rr);
        if tc > 0.0 && tc < 1.0 {
            let cq = [p[0] + tc * d[0], p[1] + tc * d[1], p[2] + tc * d[2]];
            if norm(&cq) < RE_M + ATMOS_M {
                return None;
            }
        }
        // sunlight at the target: the Sun's disc against the Earth's limb
        let (sun, _lam, _eps) = sun_dir(ux);
        let rtn = norm(&rt);
        let e = [-rt[0] / rtn, -rt[1] / rtn, -rt[2] / rtn];
        let rho = (if RE_M / rtn > 1.0 { 1.0 } else { RE_M / rtn }).asin() * R2D;
        let mut lit = (angle_deg(&sun, &e) - rho + SUN_HALF_DEG) / (2.0 * SUN_HALF_DEG);
        lit = if lit > 1.0 { 1.0 } else { lit };
        if lit <= 0.0 {
            return None;
        }
        // phase: the Sun as seen from the target against the tracker
        let back = [-d[0], -d[1], -d[2]];
        let a = angle_deg(&sun, &back) * D2R;
        // NOTES: startrk.c:454 phase formula literal verbatim (transcription risk).
        #[allow(clippy::approx_constant)]
        let phase = (a.sin() + (3.14159265358979323846 - a) * a.cos()) / 3.14159265358979323846;
        if phase <= 1e-6 {
            return None;
        }
        // NOTES: startrk.c:456 magnitude formula literal verbatim (transcription risk).
        #[allow(clippy::approx_constant)]
        let mag = TGT_STD_MAG + 5.0 * (rr / 1.0e6).log10()
            - 2.5 * (phase * 3.14159265358979323846).log10()
            - 2.5 * lit.log10();
        // the light's centroid: toward the Sun, across the sight line
        let u = [d[0] / rr, d[1] / rr, d[2] / rr];
        let su = dot(&sun, &u);
        let sp = [sun[0] - su * u[0], sun[1] - su * u[1], sun[2] - su * u[2]];
        let spn = norm(&sp);
        let shift = TGT_RADIUS_M * Self::photo_centroid(a * R2D);
        if spn > 1e-9 {
            for i in 0..3 {
                d[i] += shift * sp[i] / spn;
            }
        }
        let v0 = dot(&sk.m[0], &d);
        let v1 = dot(&sk.m[1], &d);
        let v2 = dot(&sk.m[2], &d);
        if v2 <= 0.0 {
            return None;
        }
        Some(TgtView {
            h: v1.atan2(v2) * R2D,
            v: (-v0).atan2(v2) * R2D,
            mag,
            range: rr,
            lit,
            phase_deg: a * R2D,
            norad: id,
        })
    }

    fn target_count(veh: &Vehicle) -> usize {
        let n = if veh.enabled() { veh.target_count() } else { 0 };
        if n > TGT_MAXN { TGT_MAXN } else { n }
    }

    /// The bright object sensor, with its hysteresis.
    fn bos(&mut self, k: usize, sk: &Sky, veh: &Vehicle, t: f64) {
        let s = &mut self.trk[k];
        let ux = veh.unix(t);
        if !sk.ok || ux <= 0.0 || !s.door_open {
            s.sun_a = false;
            s.hor_a = false;
            s.moon_a = false;
            s.alert = false;
            return;
        }
        let b = sk.m[2]; // the boresight, M50
        let (sun, _lam, _eps) = sun_dir(ux);
        // the Sun, unless the Earth hides it
        let sun_up = angle_deg(&sun, &sk.e) > sk.rho;
        let as_ = angle_deg(&b, &sun);
        s.sun_a = sun_up && (if s.sun_a { as_ < 29.0 } else { as_ < 23.0 });
        // the sunlit Earth: the point of it nearest the boresight
        let rn = norm(&sk.r);
        let th = angle_deg(&b, &sk.e);
        let mut p = [0.0; 3];
        if th < sk.rho {
            let rb = dot(&sk.r, &b);
            let dpt = -rb - (rb * rb - (rn * rn - RE_M * RE_M)).sqrt();
            for i in 0..3 {
                p[i] = sk.r[i] + dpt * b[i];
            }
            s.hor_a = dot(&p, &sun) > 0.0;
        } else {
            let be = dot(&b, &sk.e);
            let l = (rn * rn - RE_M * RE_M).sqrt();
            let mut n = [b[0] - be * sk.e[0], b[1] - be * sk.e[1], b[2] - be * sk.e[2]];
            unit3(&mut n);
            let (cr, sr) = ((sk.rho * D2R).cos(), (sk.rho * D2R).sin());
            for i in 0..3 {
                p[i] = sk.r[i] + l * (cr * sk.e[i] + sr * n[i]);
            }
            let dl = th - sk.rho;
            s.hor_a = dot(&p, &sun) > 0.0 && (if s.hor_a { dl < 19.0 } else { dl < 16.0 });
        }
        // a Moon past first quarter
        let rm = moon_pos(ux);
        let dm = [rm[0] - sk.r[0], rm[1] - sk.r[1], rm[2] - sk.r[2]];
        let bright = angle_deg(&rm, &sun) > 90.0 && angle_deg(&dm, &sk.e) > sk.rho;
        let am = angle_deg(&b, &dm);
        s.moon_a = bright && (if s.moon_a { am < 11.0 } else { am < 9.0 });
        s.alert = s.sun_a || s.hor_a || s.moon_a;
    }

    fn new_search(s: &mut Trk, t: f64) {
        s.locked = 0;
        s.excl = [0; STAR_TABLE_N];
        s.excl_tgt = 0;
        s.t0 = t;
        s.p_prev = 0.0;
    }

    fn power_on(s: &mut Trk, t: f64) {
        s.cmd = 0;
        s.mode = MODE_FULL;
        s.shutter_closed = true; // the spring closed it
        s.st_fail = false;
        s.st_ang_err = false;
        s.sun_a = false;
        s.hor_a = false;
        s.moon_a = false;
        s.alert = false;
        Self::new_search(s, t);
    }

    fn start(&mut self, k: usize, t: f64) {
        let s = &mut self.trk[k];
        if s.started {
            return;
        }
        s.started = true;
        s.powered = true;
        s.door_open = true;
        Self::power_on(s, t);
        s.shutter_closed = false; // a tracker that has been running
        s.last_t = t;
        s.rng = 0x5A17 + k as u32;
    }

    fn manual_open(s: &Trk) -> bool {
        (s.cmd & 0x1000) != 0
    }

    /// Bring tracker k up to vehicle time t: the shutter, the search, the track.
    fn update(&mut self, k: usize, t: f64, veh: &Vehicle) {
        self.start(k, t);
        if !self.trk[k].powered {
            self.trk[k].last_t = t;
            return;
        }
        let sk = self.sky_setup(k, veh, t);
        self.bos(k, &sk, veh, t);
        if Self::manual_open(&self.trk[k]) {
            self.trk[k].shutter_closed = false;
        } else if self.trk[k].alert {
            if !self.trk[k].shutter_closed {
                self.trk[k].closes += 1;
            }
            self.trk[k].shutter_closed = true;
        }
        let rate = if sk.ok { norm(&veh.state().w) * R2D } else { 0.0 };
        if self.trk[k].mode == MODE_SELFTEST {
            let offset = (self.trk[k].cmd & 0x8000) != 0;
            let hc = (((self.trk[k].cmd >> 5) & 31) as f64 - 15.5) * OFFSET_STEP_DEG;
            let vc = ((self.trk[k].cmd & 31) as f64 - 15.5) * OFFSET_STEP_DEG;
            let in_area = !offset
                || ((LED_H_DEG - hc).abs() <= OFFSET_HALF_DEG + 0.25
                    && (LED_V_DEG - vc).abs() <= OFFSET_HALF_DEG + 0.25);
            let find_t = if offset { 0.5 } else { 3.0 };
            let fail_t = if offset { 2.0 } else { FULL_RASTER_S + 1.0 };
            if self.trk[k].locked == 0 && !self.trk[k].st_fail {
                if in_area && t - self.trk[k].st_start >= find_t {
                    self.trk[k].locked = -1;
                    self.trk[k].acquisitions += 1;
                } else if !in_area && t - self.trk[k].st_start >= fail_t {
                    self.trk[k].st_fail = true;
                    self.trk[k].st_ang_err = true;
                }
            }
            self.trk[k].last_t = t;
            return;
        }
        let can_see = sk.ok && self.trk[k].door_open && !self.trk[k].shutter_closed && rate <= RATE_LOSE_DEGS;
        // THE TRACK
        if self.trk[k].locked > 0 || self.trk[k].locked <= LOCK_TARGET0 {
            let (mut h, mut vv, mut mag) = (0.0, 0.0, 99.0);
            let mut seen = false;
            if self.trk[k].locked > 0 {
                let i = (self.trk[k].locked - 1) as usize;
                seen = can_see && Self::star_hv(&sk, i).is_some();
                if let Some((hh, vvv)) = Self::star_hv(&sk, i) {
                    h = hh;
                    vv = vvv;
                }
                mag = STAR_TABLE[i].mag;
            } else {
                let j = (LOCK_TARGET0 - self.trk[k].locked) as usize;
                if can_see {
                    if let Some(tv) = self.target_view(&sk, j, t, veh) {
                        seen = true;
                        h = tv.h;
                        vv = tv.v;
                        mag = tv.mag;
                    }
                }
            }
            if !seen || h.abs() > FIELD_DEG || vv.abs() > FIELD_DEG || mag > sk.limit {
                if self.trk[k].locked <= LOCK_TARGET0 {
                    // stock logs the loss to stderr (not goldened here)
                }
                self.trk[k].locked = 0; // lost: search on from here
                let raster = if self.trk[k].mode == MODE_OFFSET { OFFSET_RASTER_S } else { FULL_RASTER_S };
                self.trk[k].p_prev = ((t - self.trk[k].t0) / raster) % 1.0; // fmod
            }
        }
        // THE SEARCH: the raster sweeps the area top to bottom; the first
        // star it crosses is the one it locks.
        if self.trk[k].locked == 0 && can_see {
            let offset = self.trk[k].mode == MODE_OFFSET;
            let raster = if offset { OFFSET_RASTER_S } else { FULL_RASTER_S };
            let (mut hc, mut vc, mut half) = (0.0, 0.0, FIELD_DEG);
            if offset {
                half = OFFSET_HALF_DEG;
                hc = (((self.trk[k].cmd >> 5) & 31) as f64 - 15.5) * OFFSET_STEP_DEG;
                vc = ((self.trk[k].cmd & 31) as f64 - 15.5) * OFFSET_STEP_DEG;
                let lim = FIELD_DEG - OFFSET_HALF_DEG;
                hc = if hc > lim { lim } else if hc < -lim { -lim } else { hc };
                vc = if vc > lim { lim } else if vc < -lim { -lim } else { vc };
            }
            let swept = (t - self.trk[k].t0) / raster;
            let p = swept % 1.0;
            let from = self.trk[k].p_prev;
            let whole = (t - self.trk[k].last_t) >= raster;
            let mut best = 0i32;
            let mut best_key = 2.0f64;
            let n_tgt = Self::target_count(veh);
            let excl = self.trk[k].excl;
            let excl_tgt = self.trk[k].excl_tgt;
            // the catalog's stars, then the other vehicles: candidates alike
            for i in 0..STAR_TABLE_N + n_tgt {
                let (h, vv);
                if i < STAR_TABLE_N {
                    if excl[i] != 0 || STAR_TABLE[i].mag > sk.limit {
                        continue;
                    }
                    match Self::star_hv(&sk, i) {
                        Some((hh, vvv)) => {
                            h = hh;
                            vv = vvv;
                        }
                        None => continue,
                    }
                } else {
                    let j = i - STAR_TABLE_N;
                    if (excl_tgt >> j) & 1 != 0 {
                        continue;
                    }
                    match self.target_view(&sk, j, t, veh) {
                        Some(tv) if tv.mag <= sk.limit => {
                            h = tv.h;
                            vv = tv.v;
                        }
                        _ => continue,
                    }
                }
                if (h - hc).abs() > half || (vv - vc).abs() > half {
                    continue;
                }
                let f = (vc + half - vv) / (2.0 * half); // 0 at the top
                let key;
                if whole {
                    key = f;
                } else if p >= from {
                    if f <= from || f > p {
                        continue;
                    }
                    key = f - from;
                } else {
                    if f > p && f <= from {
                        continue;
                    }
                    key = if f > from { f - from } else { f + 1.0 - from };
                }
                if key < best_key {
                    best_key = key;
                    best = if i < STAR_TABLE_N { i as i32 + 1 } else { LOCK_TARGET0 - (i - STAR_TABLE_N) as i32 };
                }
            }
            if best != 0 {
                self.trk[k].locked = best;
                self.trk[k].acquisitions += 1;
            }
            self.trk[k].p_prev = p;
        }
        self.trk[k].last_t = t;
    }

    /// The three data words, at vehicle time t (s).  None for a bad unit.
    pub fn read(&mut self, k: usize, t: f64, veh: &Vehicle) -> Option<[u16; 3]> {
        if k < 1 || k > 2 {
            return None;
        }
        self.update(k, t, veh);
        self.trk[k].reads += 1;
        if !self.trk[k].powered {
            return Some([0, 0, 0]); // nothing of its own: zeros
        }
        let st = self.trk[k].mode == MODE_SELFTEST;
        let (mut h, mut vv, mut mag, mut present) = (0.0, 0.0, 9.0, false);
        if self.trk[k].locked == -1 {
            let n = NOISE_ARCSEC / 3600.0;
            h = LED_H_DEG + n * gauss(&mut self.trk[k]);
            vv = LED_V_DEG + n * gauss(&mut self.trk[k]);
            mag = 2.0;
            present = true;
        } else if self.trk[k].locked > 0 {
            let sk = self.sky_setup(k, veh, t);
            let i = (self.trk[k].locked - 1) as usize;
            if let Some((hh, vvv)) = Self::star_hv(&sk, i) {
                let rate = norm(&veh.state().w) * R2D;
                let n = NOISE_ARCSEC / 3600.0
                    * (if rate > RATE_DEGRADE_DEGS {
                        1.0 + 4.0 * (rate - RATE_DEGRADE_DEGS) / 0.3
                    } else {
                        1.0
                    });
                h = hh + n * gauss(&mut self.trk[k]);
                vv = vvv + n * gauss(&mut self.trk[k]);
                mag = STAR_TABLE[i].mag;
                present = true;
            }
        } else if self.trk[k].locked <= LOCK_TARGET0 {
            let sk = self.sky_setup(k, veh, t);
            let j = (LOCK_TARGET0 - self.trk[k].locked) as usize;
            if let Some(tv) = self.target_view(&sk, j, t, veh) {
                let rate = norm(&veh.state().w) * R2D;
                let n = NOISE_ARCSEC / 3600.0
                    * (if rate > RATE_DEGRADE_DEGS {
                        1.0 + 4.0 * (rate - RATE_DEGRADE_DEGS) / 0.3
                    } else {
                        1.0
                    });
                h = tv.h + n * gauss(&mut self.trk[k]);
                vv = tv.v + n * gauss(&mut self.trk[k]);
                mag = tv.mag;
                present = true;
            }
        }
        self.trk[k].h = h;
        self.trk[k].v = vv;
        let mut hc = (h / LSB_DEG).round() as i64; // lround
        let mut vc = (vv / LSB_DEG).round() as i64;
        hc = if hc > 2047 { 2047 } else if hc < -2048 { -2048 } else { hc };
        vc = if vc > 2047 { 2047 } else if vc < -2048 { -2048 } else { vc };
        let mut inten = if present { (120.0 - 20.0 * mag).round() as i64 } else { 0 };
        inten = if inten < 0 { 0 } else if inten > 255 { 255 } else { inten };
        let shutter = st || self.trk[k].shutter_closed;
        let alert_shown = if st {
            true
        } else if Self::manual_open(&self.trk[k]) {
            false
        } else {
            self.trk[k].alert
        };
        let w0 = (if self.trk[k].st_fail { 0u32 } else { 0x8000 }
            | 0x2000
            | (if shutter { 0x1000 } else { 0 })
            | (if st { 0x0800 } else { 0 })
            | (if present { 0x0400 } else { 0 })
            | 0x0200
            | inten as u32) as u16;
        let w1 = ((((hc as u32) & 0xFFF) << 4)) as u16;
        let w2 = ((((vc as u32) & 0xFFF) << 4)
            | (if self.trk[k].st_ang_err { 0x0008 } else { 0 })
            | 0x0002
            | (if alert_shown { 0 } else { 0x0001 })) as u16;
        Some([w0, w1, w2])
    }

    /// The command word, as the computers wrote it, at vehicle time t.
    pub fn command(&mut self, k: usize, cmd: u16, t: f64, veh: &Vehicle) {
        if k < 1 || k > 2 {
            return;
        }
        self.update(k, t, veh); // what ran until now ran under the old word
        let old = self.trk[k].cmd;
        self.trk[k].cmd = cmd;
        if !self.trk[k].powered {
            return;
        }
        let st_new = (cmd & 0x4000) != 0;
        let st_old = (old & 0x4000) != 0;
        if st_new && !st_old {
            self.trk[k].mode = MODE_SELFTEST;
            self.trk[k].locked = 0;
            self.trk[k].st_fail = false;
            self.trk[k].st_ang_err = false;
            self.trk[k].st_start = t;
        } else if st_old && !st_new {
            self.trk[k].st_fail = false;
            self.trk[k].st_ang_err = false;
            self.trk[k].shutter_closed = true; // latched, as the test left it
            self.trk[k].mode = if (cmd & 0x8000) != 0 { MODE_OFFSET } else { MODE_FULL };
            Self::new_search(&mut self.trk[k], t);
        } else if st_new {
            // a new offset during the test starts it looking again
            if (cmd & 0x83FF) != (old & 0x83FF) {
                self.trk[k].locked = 0;
                self.trk[k].st_fail = false;
                self.trk[k].st_ang_err = false;
                self.trk[k].st_start = t;
            }
        } else {
            let mode = if (cmd & 0x8000) != 0 { MODE_OFFSET } else { MODE_FULL };
            if mode != self.trk[k].mode || (mode == MODE_OFFSET && (cmd & 0x03FF) != (old & 0x03FF)) {
                self.trk[k].mode = mode;
                Self::new_search(&mut self.trk[k], t);
            }
            if (cmd & 0x2000) != 0 && (old & 0x2000) == 0 {
                // break track
                if self.trk[k].locked > 0 {
                    self.trk[k].excl[(self.trk[k].locked - 1) as usize] = 1;
                }
                if self.trk[k].locked <= LOCK_TARGET0 {
                    self.trk[k].excl_tgt |= 1 << (LOCK_TARGET0 - self.trk[k].locked);
                }
                self.trk[k].locked = 0;
                self.trk[k].breaks += 1;
            }
        }
        if (cmd & 0x1000) != 0 && (old & 0x1000) == 0 {
            self.trk[k].shutter_closed = false; // the unlatch pulse
        }
    }

    /// The hardwired side, from the panel (panel O6).
    pub fn hardware(&mut self, k: usize, powered: bool, door_open: bool, t: f64, veh: &Vehicle) {
        if k < 1 || k > 2 {
            return;
        }
        self.update(k, t, veh);
        if powered && !self.trk[k].powered {
            Self::power_on(&mut self.trk[k], t);
        }
        if !powered && self.trk[k].powered {
            self.trk[k].locked = 0;
            self.trk[k].shutter_closed = true;
        }
        self.trk[k].powered = powered;
        self.trk[k].door_open = door_open;
    }

    /// A capture: per tracker 21 numbers and the catalog's break-track marks,
    /// then each tracker's targets left out.
    pub fn save(&self) -> Vec<f64> {
        const SAVE_PER: usize = 21 + STAR_TABLE_N;
        let max = 2 * SAVE_PER + 2;
        let mut b = Vec::new();
        let mut n = 0usize;
        for k in 1..=2 {
            let s = &self.trk[k];
            let v: [f64; 21] = [
                Self::b2f(s.started), Self::b2f(s.powered), Self::b2f(s.door_open), s.cmd as f64, s.mode as f64,
                s.t0, s.last_t, s.p_prev, s.locked as f64, Self::b2f(s.shutter_closed),
                Self::b2f(s.sun_a), Self::b2f(s.hor_a), Self::b2f(s.moon_a), Self::b2f(s.alert),
                Self::b2f(s.st_fail), Self::b2f(s.st_ang_err), s.st_start, s.rng as f64,
                s.h, s.v, s.acquisitions as f64,
            ];
            for x in v {
                if n < max {
                    b.push(x);
                }
                n += 1;
            }
            for i in 0..STAR_TABLE_N {
                if n < max {
                    b.push(s.excl[i] as f64);
                }
                n += 1;
            }
        }
        for k in 1..=2 {
            if n < max {
                b.push(self.trk[k].excl_tgt as f64);
            }
            n += 1;
        }
        let _ = n;
        b
    }

    pub fn load(&mut self, b: &[f64], t_cap: f64) {
        const SAVE_PER: usize = 21 + STAR_TABLE_N;
        let n = b.len();
        if n != 2 * SAVE_PER && n != 2 * SAVE_PER + 2 {
            return;
        }
        let mut j = 0usize;
        let mut gb = || {
            let x = b[j];
            j += 1;
            x
        };
        for k in 1..=2 {
            let s = &mut self.trk[k];
            s.started = gb() != 0.0;
            s.powered = gb() != 0.0;
            s.door_open = gb() != 0.0;
            s.cmd = gb() as u16;
            s.mode = gb() as i32;
            s.t0 = gb() - t_cap;
            s.last_t = gb() - t_cap;
            s.p_prev = gb();
            s.locked = gb() as i32;
            s.shutter_closed = gb() != 0.0;
            s.sun_a = gb() != 0.0;
            s.hor_a = gb() != 0.0;
            s.moon_a = gb() != 0.0;
            s.alert = gb() != 0.0;
            s.st_fail = gb() != 0.0;
            s.st_ang_err = gb() != 0.0;
            s.st_start = gb() - t_cap;
            s.rng = gb() as u32;
            s.h = gb();
            s.v = gb();
            s.acquisitions = gb() as i64;
            for i in 0..STAR_TABLE_N {
                s.excl[i] = if gb() != 0.0 { 1 } else { 0 };
            }
            s.excl_tgt = 0;
        }
        if n == 2 * SAVE_PER + 2 {
            for k in 1..=2 {
                self.trk[k].excl_tgt = gb() as u32;
            }
        }
    }

    fn b2f(x: bool) -> f64 {
        if x { 1.0 } else { 0.0 }
    }

    /// startrk_report, as text (the probe goldens it through captured stderr).
    pub fn report(&self) -> String {
        let mut out = String::new();
        const NAME: [&str; 3] = ["", "-Z", "-Y"];
        for k in 1..=2 {
            let s = &self.trk[k];
            if !s.started || s.reads == 0 {
                continue;
            }
            let now = if s.locked > 0 {
                STAR_TABLE[(s.locked - 1) as usize].name
            } else if s.locked <= LOCK_TARGET0 {
                "on the rendezvous target"
            } else if s.locked < 0 {
                "on the self-test light"
            } else {
                "searching"
            };
            out.push_str(&format!(
                "startrk: {} tracker {}, door {}; {} read(s), {} acquisition(s), {} break track(s), shutter closed by bright objects {} time(s); now {}\n",
                NAME[k],
                if s.powered { "on" } else { "OFF" },
                if s.door_open { "open" } else { "NOT OPEN" },
                s.reads, s.acquisitions, s.breaks, s.closes, now
            ));
        }
        out
    }

    /// tracker k locked on: catalog id, 0 none, -1 self-test light,
    /// STARTRK_LOCKED_TARGET the rendezvous target.
    pub fn test_locked(&self, k: usize) -> i32 {
        if k < 1 || k > 2 {
            return 0;
        }
        let l = self.trk[k].locked;
        if l > 0 {
            STAR_TABLE[(l - 1) as usize].id
        } else if l <= LOCK_TARGET0 {
            STARTRK_LOCKED_TARGET
        } else {
            l
        }
    }

    /// where tracker k sees vehdyn's target 0: (norad, H, V, mag, range m,
    /// phase deg); norad 0 when it is not to be seen.
    pub fn test_target(&self, k: usize, t: f64, veh: &Vehicle) -> (i32, f64, f64, f64, f64, f64) {
        if k < 1 || k > 2 {
            return (0, 0.0, 0.0, 0.0, 0.0, 0.0);
        }
        let sk = self.sky_setup(k, veh, t);
        match self.target_view(&sk, 0, t, veh) {
            Some(tv) => (tv.norad, tv.h, tv.v, tv.mag, tv.range, tv.phase_deg),
            None => (0, 0.0, 0.0, 0.0, 0.0, 0.0),
        }
    }

    pub fn test_centroid(phase_deg: f64) -> f64 {
        Self::photo_centroid(phase_deg)
    }

    /// tracker k's axes in body (row i = tracker axis i), as mounted.
    pub fn test_mount(&self, k: usize) -> [[f64; 3]; 3] {
        let tn = self.tnbst();
        let mut m = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = tn[k][i][0] * TNBBODY[j][0] + tn[k][i][1] * TNBBODY[j][1]
                    + tn[k][i][2] * TNBBODY[j][2];
            }
        }
        m
    }

    /// the Sun's M50 unit vector at vehicle time t (zeros when no GMT).
    pub fn test_sun(t: f64, veh: &Vehicle) -> [f64; 3] {
        let ux = veh.unix(t);
        if ux <= 0.0 {
            return [0.0; 3];
        }
        sun_dir(ux).0
    }
}
