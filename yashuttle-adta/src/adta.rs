//! Port of stock `adtaair.c` (RAGC #48 row 13, batch sw-150).
//!
//! The stock module reads the vehicle truth-state through vehdyn.h
//! (`vehdyn_air_data`/`ground_state`/`gear`/`probes`) and picks its tables via
//! `YAGPC_ADTA_RELEASE`.  The port keeps the arithmetic identical and lifts
//! those reads to function inputs, so the crate stays std-only and the same
//! oracle probe drives both sides (the probe feeds the stock side through a
//! stub `vehdyn.c`; see oracle/).

use crate::tables as t;

/// Which correction-table release PASS's encoder must carry (stock
/// `tab_in_use()`: `YAGPC_ADTA_RELEASE=oi30` selects OI-30.17's tables,
/// anything else the OI-340600 default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Oi34,
    Oi30,
}

impl Release {
    /// Stock reads the env var once, memoised; a process cannot change it.
    pub fn from_env() -> Release {
        if std::env::var("YAGPC_ADTA_RELEASE").as_deref() == Ok("oi30") {
            Release::Oi30
        } else {
            Release::Oi34
        }
    }
}

/// What `vehdyn_air_data`/`ground_state`/`gear` hand the stock encoder.
/// `beta` and `q` are read by stock but unused; kept for interface parity.
#[derive(Clone, Copy, Debug)]
pub struct AirData {
    pub p_psf: f64,
    pub mach: f64,
    pub alpha_deg: f64,
    pub beta_deg: f64,
    pub q_psf: f64,
    pub wheel_ft: f64,
    pub gear_pos: f64,
}

const PSF_INHG: f64 = 29.921 / 2116.2;
const SF_PS: f64 = 1.0987e-3;
const SF_PA: f64 = 1.5870e-3;

struct Tables {
    mb_aoa: &'static [f64; 11],
    mb_pt: &'static [f64; 15],
    mb_sp: &'static [f64; 18],
    ks: &'static [[f64; 5]; 19],
    kp: &'static [[f64; 5]; 16],
    ka: &'static [[f64; 4]; 12],
}

const fn tab(rel: Release) -> Tables {
    match rel {
        Release::Oi34 => Tables {
            mb_aoa: &t::ADT_MB_AOA,
            mb_pt: &t::ADT_MB_PT,
            mb_sp: &t::ADT_MB_SP,
            ks: &t::ADT_KS,
            kp: &t::ADT_KP,
            ka: &t::ADT_KA,
        },
        Release::Oi30 => Tables {
            mb_aoa: &t::ADT30_MB_AOA,
            mb_pt: &t::ADT30_MB_PT,
            mb_sp: &t::ADT30_MB_SP,
            ks: &t::ADT30_KS,
            kp: &t::ADT30_KP,
            ka: &t::ADT30_KA,
        },
    }
}

/// GYE_MACH_RANGE: segment index (0-based) + ratio within it.  Stock `seg`.
fn seg(b: &[f64], m: f64) -> (usize, f64) {
    let n = b.len();
    let mut m = m;
    if m < b[0] {
        m = b[0];
    }
    if m > b[n - 1] {
        m = b[n - 1];
    }
    let mut i = 0usize;
    while i < n - 2 && m > b[i + 1] {
        i += 1;
    }
    (i, (m - b[i]) / (b[i + 1] - b[i]))
}

fn quartic(k: &[f64], a: f64) -> f64 {
    k[0] + a * (k[1] + a * (k[2] + a * (k[3] + a * k[4])))
}

/// GYE_PRESS_C: Cps (ADT_KS, gear row 18) or Cpt (ADT_KP, gear row 15).
fn press_c(tb: &Tables, k: &[[f64; 5]], gear_row: usize, b: &[f64], m: f64, alpha: f64, gear: bool) -> f64 {
    let (i, r) = seg(b, m);
    let mut c = quartic(&k[i], alpha) + r * (quartic(&k[i + 1], alpha) - quartic(&k[i], alpha));
    if gear {
        c += quartic(&k[gear_row], alpha);
    }
    c
}

fn alpha_of_r(tb: &Tables, r_in: f64, m: f64, gear: bool) -> f64 {
    let (i, r) = seg(tb.mb_aoa, m);
    let (a, b) = (&tb.ka[i], &tb.ka[i + 1]);
    let ai = a[0] + r_in * (a[1] + r_in * (a[2] + r_in * a[3]));
    let aj = b[0] + r_in * (b[1] + r_in * (b[2] + r_in * b[3]));
    let mut al = ai + r * (aj - ai);
    if gear {
        let g = &tb.ka[11];
        al += g[0] + r_in * (g[1] + r_in * (g[2] + r_in * g[3]));
    }
    al
}

fn cnt(v: f64, sf: f64) -> u16 {
    let mut c = (v / sf + 0.5).floor();
    if c > 32767.0 {
        c = 32767.0;
    }
    if c < -32768.0 {
        c = -32768.0;
    }
    (c as i16) as u16
}

/// The six ADTA words (FF card 11 ch 0), stock `adta_words`.  `None` input is
/// the stock early-return (`vehdyn` off or no air data): six zero words.
pub fn adta_words(rel: Release, air: Option<&AirData>) -> [u16; 6] {
    let Some(a) = air else {
        return [0; 6];
    };
    // PASS's CGRB_GEAR_DOWN switches on at gear DEPLOYMENT (ledger #386).
    let gear = a.wheel_ft <= 5000.0 && a.gear_pos > 0.0;
    let mut mach = a.mach;
    if mach < 0.1 {
        mach = 0.1;
    }
    if mach > 3.5 {
        mach = 3.5;
    }
    let mut alpha = a.alpha_deg;
    if alpha < -4.0 {
        alpha = -4.0;
    }
    if alpha > 20.0 {
        alpha = 20.0;
    }
    let tb = tab(rel);
    let p = a.p_psf * PSF_INHG;
    let ptc = p * (1.0 + 0.2 * mach * mach).powf(3.5);
    let cps = press_c(&tb, tb.ks, 18, tb.mb_sp, mach, alpha, gear);
    let cpt = press_c(&tb, tb.kp, 15, tb.mb_pt, mach, alpha, gear);
    let dd = (ptc - p) / (1.0 + cps - cpt);
    let ps = p + cps * dd;
    let pac = ps + dd;
    // the port ratio PASS's cubic maps to this alpha: increasing in R
    let mut lo = -2.25;
    let mut hi = 1.75;
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if alpha_of_r(&tb, mid, mach, gear) < alpha {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let r = 0.5 * (lo + hi);
    let mut d = 0.1 * dd;
    if d < 0.02 {
        d = 0.02;
    }
    let pal = pac - d + r * d / 2.0;
    let pau = pac - d - r * d / 2.0;
    [
        0x8000u16,
        cnt(ps, SF_PS),
        cnt(pac, SF_PA),
        0,
        cnt(pal, SF_PA),
        cnt(pau, SF_PA),
    ]
}

/// FF n's DSCRT8 probe bits (stock `adta_probe_bits`): units 1,3 ride the
/// LEFT probe (pos[0]), 2,4 the RIGHT (pos[1]); >=1 deployed, <=0 stowed.
pub fn adta_probe_bits(unit: i32, probes: [f64; 2]) -> u16 {
    let p = probes[if unit == 2 || unit == 4 { 1 } else { 0 }];
    if p >= 1.0 {
        0x0020
    } else if p <= 0.0 {
        0x0010
    } else {
        0
    }
}
