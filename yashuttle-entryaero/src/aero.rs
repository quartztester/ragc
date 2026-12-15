//! Air-data table lookup logic — port of the entry-aero accessors in stock
//! `vehdyn.c` (defines 1219–1235; `ea_brk`/`EA_TAB`/`ea_coeffs` 1650–1690;
//! `entry_aero` 1695–1779) over the generated `tables.rs`.
//!
//! The vehdyn-coupled reads (atmosphere rho/T, air-relative velocity, wheel
//! height, gear deployment, surfaces, body rates, c.g. offset) are lifted to
//! arguments of `entry_aero` exactly as the adta tier lifted its `vehdyn_*`
//! seam to `AirData`; the oracle probe passes the same values to the stock
//! expressions.  Float association is copied digit-for-digit so f64 results
//! are bit-identical (log/atan2/asin/sin/cos/sqrt all go to the same glibc).

use crate::tables as t;

const EA_NM: usize = 24;
const EA_NA: usize = 26;
const EA_NE: usize = 10;
const EA_NBF: usize = 5;
const EA_NSB: usize = 7;
const IN_M: f64 = 0.0254;
// NOTES: vehdyn.c:126 `#define VD_PI` — stock literal, not consts::PI (transcription risk).
#[allow(clippy::approx_constant)]
const VD_PI: f64 = 3.14159265358979323846;
const EA_CREF_M: f64 = 474.8 * IN_M;
const EA_BREF_M: f64 = 936.68 * IN_M;
const EA_ALT_M: f64 = 130000.0; // below this the tables, above the cannonball
const ASC_SREF_M2: f64 = 2690.0 * 0.09290304;

/// Index and fraction of v in x[0..n-1], clamped to the ends. (stock `ea_brk`)
pub fn ea_brk(x: &[f64], n: usize, v: f64) -> (usize, f64) {
    if v <= x[0] {
        return (0, 0.0);
    }
    if v >= x[n - 1] {
        return (n - 2, 1.0);
    }
    let mut i = 0usize;
    while i < n - 2 && v > x[i + 1] {
        i += 1;
    }
    (i, (v - x[i]) / (x[i + 1] - x[i]))
}

fn log_of(x: &[f64], n: usize) -> Vec<f64> {
    (0..n).map(|i| x[i].ln()).collect()
}

/// One table at (Mach, alpha, deflection index d with fraction fd), added to
/// `c` — the stock `EA_TAB` macro unfolded (it closes over the caller's fm/fa);
/// association copied digit-for-digit.
fn ea_tab<const ND: usize>(
    tab: &[[[[f32; 3]; ND]; EA_NA]; EA_NM],
    d: usize,
    fd: f64,
    im: usize,
    ia: usize,
    fm: f64,
    fa: f64,
    c: &mut [f64; 3],
) {
    let d1 = d + if ND > 1 { 1 } else { 0 };
    for j in 0..3 {
        let a0 = tab[im][ia][d][j] as f64 + fd * (tab[im][ia][d1][j] as f64 - tab[im][ia][d][j] as f64);
        let a1 = tab[im][ia + 1][d][j] as f64
            + fd * (tab[im][ia + 1][d1][j] as f64 - tab[im][ia + 1][d][j] as f64);
        let b0 = tab[im + 1][ia][d][j] as f64
            + fd * (tab[im + 1][ia][d1][j] as f64 - tab[im + 1][ia][d][j] as f64);
        let b1 = tab[im + 1][ia + 1][d][j] as f64
            + fd * (tab[im + 1][ia + 1][d1][j] as f64 - tab[im + 1][ia + 1][d][j] as f64);
        let m0 = a0 + fa * (a1 - a0);
        let m1 = b0 + fa * (b1 - b0);
        c[j] += m0 + fm * (m1 - m0);
    }
}

/// (CN, CA, CM) at (Mach, alpha, elevon, body flap, speed brake), deg.
/// (stock `ea_coeffs`, the body of the public `vehdyn_aero_coeffs`)
pub fn ea_coeffs(mach: f64, alpha: f64, de: f64, dbf: f64, dsb: f64) -> [f64; 3] {
    let logm = log_of(&t::EA_MACH, EA_NM);
    let m = if mach > 0.05 { mach } else { 0.05 };
    let (im, fm) = ea_brk(&logm, EA_NM, m.ln());
    let (ia, fa) = ea_brk(&t::EA_ALPHA, EA_NA, alpha);
    let (ie, fe) = ea_brk(&t::EA_DE, EA_NE, de);
    let (ib, fb) = ea_brk(&t::EA_DBF, EA_NBF, dbf);
    let (is, fs) = ea_brk(&t::EA_DSB, EA_NSB, dsb);
    let mut c = [0.0; 3];
    ea_tab::<1>(&t::EA_BASE, 0, 0.0, im, ia, fm, fa, &mut c);
    ea_tab::<EA_NE>(&t::EA_D_ELEVON, ie, fe, im, ia, fm, fa, &mut c);
    ea_tab::<EA_NBF>(&t::EA_D_BODYFLAP, ib, fb, im, ia, fm, fa, &mut c);
    ea_tab::<EA_NSB>(&t::EA_D_SPEEDBRAKE, is, fs, im, ia, fm, fa, &mut c);
    c
}

/// Lateral-directional derivatives (9) interpolated at this Mach (log).
/// (the lat[] build inside stock `entry_aero`)
pub fn lat_coeffs(mach: f64) -> [f64; 9] {
    let nl = t::EA_LAT_MACH.len();
    let logl = log_of(&t::EA_LAT_MACH, nl);
    let m = if mach > 0.05 { mach } else { 0.05 };
    let (i, frac) = ea_brk(&logl, nl, m.ln());
    let mut lat = [0.0; 9];
    for k in 0..9 {
        lat[k] = t::EA_LAT[i][k] + frac * (t::EA_LAT[i + 1][k] - t::EA_LAT[i][k]);
    }
    lat
}

/// Damping derivatives (5) interpolated against alpha. (the dmp[] build)
pub fn damp_coeffs(al: f64) -> [f64; 5] {
    let nd = t::EA_DAMP_ALPHA.len();
    let (i, fd) = ea_brk(&t::EA_DAMP_ALPHA, nd, al);
    let mut dmp = [0.0; 5];
    for k in 0..5 {
        dmp[k] = t::EA_DAMP[i][k] + fd * (t::EA_DAMP[i + 1][k] - t::EA_DAMP[i][k]);
    }
    dmp
}

/// Debug/telemetry outputs of stock `entry_aero` (eaMach, eaCN, eaCA, eaCM).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AeroDbg {
    pub mach: f64,
    pub cn: f64,
    pub ca: f64,
    pub cm: f64,
}

/// The air's force and moment on the orbiter alone (body N and N·m about the
/// c.g.) plus the aero debug words; `None` above EA_ALT_M, where physics.c's
/// drag (the cannonball) stands in — stock `entry_aero`.  All vehdyn reads are
/// lifted to arguments: `rho`/`temp` from the atmosphere model at `h_msl_m`;
/// `vb` the air-relative velocity rotated to body axes (the caller owns the
/// quaternion rotation); `hw_ft` the wheel height above ground; `w` the body
/// rates (rad/s); `surf` = [LIB, LOB, RIB, ROB, SB, RUD] deg; `bf_pos` the
/// body-flap position; `gear_pos` the gear deployment fraction; `cg_b` the
/// current c.g. offset from the dry c.g. (body m).
///
/// shortcut: unlike stock, no `sp < 1` early-return here — that guard reads
/// only arguments and lives in the caller; upgrade when a caller needs it.
#[allow(clippy::too_many_arguments)]
pub fn entry_aero(
    h_msl_m: f64,
    rho: f64,
    temp: f64,
    vb: &[f64; 3],
    cg_b: &[f64; 3],
    gear_pos: f64,
    hw_ft: f64,
    w: &[f64; 3],
    surf: &[f64; 6],
    bf_pos: f64,
) -> Option<([f64; 3], [f64; 3], AeroDbg)> {
    if h_msl_m > EA_ALT_M {
        return None;
    }
    let sp = (vb[0] * vb[0] + vb[1] * vb[1] + vb[2] * vb[2]).sqrt();
    let d2 = 180.0 / VD_PI;
    let al = vb[2].atan2(vb[0]) * d2;
    let be = (vb[1] / sp).asin() * d2;
    let mach = sp / (1.4 * 287.05 * temp).sqrt();
    let q = 0.5 * rho * sp * sp;
    let de = 0.25 * (surf[0] + surf[1] + surf[2] + surf[3]);
    let mut c = ea_coeffs(mach, al, de, bf_pos, surf[4]);
    // gear drag: CD +0.010 at full deployment (FPH-ALR fig 4-14), rides travel
    c[1] += 0.010 * gear_pos;
    // ground effect: TM-81371 fig 24(c) increments against wheel height/span
    {
        const HB: [f64; 8] = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.8, 1.0];
        const DCL: [f64; 8] = [0.150, 0.082, 0.037, 0.021, 0.014, 0.010, 0.003, 0.0];
        const DCD: [f64; 8] = [-0.0125, -0.0087, -0.0059, -0.0036, -0.0017, 0.0, 0.0, 0.0];
        let mut hw = hw_ft;
        if hw < 0.0 {
            hw = 0.0;
        }
        let x = hw / 78.06;
        if x < 1.0 {
            let mut i = 0usize;
            while i < 6 && x > HB[i + 1] {
                i += 1;
            }
            let f = (x - HB[i]) / (HB[i + 1] - HB[i]);
            let dl = DCL[i] + f * (DCL[i + 1] - DCL[i]);
            let dd = DCD[i] + f * (DCD[i + 1] - DCD[i]);
            let r = al / d2;
            c[0] += dl * r.cos() + dd * r.sin();
            c[1] += -dl * r.sin() + dd * r.cos();
        }
    }
    let qs = q * ASC_SREF_M2;
    // lateral-directional, per degree, at this Mach (log interpolation)
    let lat = lat_coeffs(mach);
    let da = 0.25 * ((surf[0] + surf[1]) - (surf[2] + surf[3]));
    let dr = surf[5];
    let cy = lat[0] * be + lat[3] * da + lat[6] * dr;
    let mut cn = lat[1] * be + lat[4] * da + lat[7] * dr;
    let mut cl = lat[2] * be + lat[5] * da + lat[8] * dr;
    // damping, per radian, on rate x length / 2V (TP-1634, against alpha)
    let dmp = damp_coeffs(al);
    let bs = EA_BREF_M / (2.0 * sp);
    let cs = EA_CREF_M / (2.0 * sp);
    let mut cm = c[2] + dmp[0] * w[1] * cs;
    cl += bs * (dmp[1] * w[0] + dmp[2] * w[2]);
    cn += bs * (dmp[3] * w[0] + dmp[4] * w[2]);
    let fk = [-c[1] * qs, cy * qs, -c[0] * qs]; // CA aft, CY right, CN up (-Z)
    // to_body(1076.7, 0, 375.0), DRY_CG_XO 1100.0 / DRY_CG_ZO 375.0
    // NOTES: to_body(1076.7, 0, 375.0) inlined from vehdyn.c:1770 + to_body at 347-349;
    // the z-term is zo - DRY_CG_ZO = 375.0 - 375.0 (DRY_CG_ZO, vehdyn.c:147).
    #[allow(clippy::eq_op)]
    let pb = [-(1076.7 - 1100.0) * IN_M, 0.0 * IN_M, -(375.0 - 375.0) * IN_M];
    let mut f = [0.0; 3];
    let mut tau = [0.0; 3];
    let r = [pb[0] - cg_b[0], pb[1] - cg_b[1], pb[2] - cg_b[2]];
    tau[0] += r[1] * fk[2] - r[2] * fk[1];
    tau[1] += r[2] * fk[0] - r[0] * fk[2];
    tau[2] += r[0] * fk[1] - r[1] * fk[0];
    for i in 0..3 {
        f[i] += fk[i];
    }
    tau[0] += cl * qs * EA_BREF_M; // + right wing down
    tau[1] += cm * qs * EA_CREF_M; // + nose up
    tau[2] += cn * qs * EA_BREF_M; // + nose right
    Some((
        f,
        tau,
        AeroDbg {
            mach,
            cn: c[0],
            ca: c[1],
            cm,
        },
    ))
}
