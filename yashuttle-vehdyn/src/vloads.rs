//! Force and torque loads: ascent, entry, ground, mass properties, the
//! effectors (TVC, OMS, aerosurfaces, gear, probes) and the pad/ascent
//! state machine — ports of the same-named statics in vehdyn.c.

use crate::eatables::*;
use crate::mec::{MEC_ET_SEP, MEC_SRB_SEP, MEC_SRM_IGN};
use crate::vstate::*;

impl VehDyn {
    // ---- effectors ----

    pub fn set_tvc(&mut self, cmd: &[[f64; 2]; 5]) {
        self.tvc_cmd = *cmd;
    }

    pub fn specific_force(&self) -> [f64; 3] {
        self.sf_b
    }

    pub fn ascent_phase(&self) -> i32 {
        self.asc
    }

    pub fn set_aerosurf(&mut self, cmd: &[f64; SURF_N], body_flap_drive: i32) {
        self.surf_cmd = *cmd;
        self.bf_drive = body_flap_drive;
    }

    pub fn aerosurf_pos(&self) -> [f64; 7] {
        let mut p = [0.0; 7];
        p[..SURF_N].copy_from_slice(&self.surf_pos);
        p[6] = self.bf_pos;
        p
    }

    pub fn set_nws(&mut self, deg: f64) {
        let mut deg = deg;
        if deg > 10.0 {
            deg = 10.0;
        }
        if deg < -10.0 {
            deg = -10.0;
        }
        self.nws_deg = deg;
    }

    pub fn nws(&self) -> f64 {
        self.nws_deg
    }

    /// The toe brakes, proportional per side.  Until a pedal moves, the
    /// latched BRAKES button works; once a pedal moves, the button is ignored.
    pub fn set_brakes(&mut self, left: f64, right: f64) {
        let mut left = left;
        let mut right = right;
        if left < 0.0 {
            left = 0.0;
        }
        if right < 0.0 {
            right = 0.0;
        }
        if left > 1.0 {
            left = 1.0;
        }
        if right > 1.0 {
            right = 1.0;
        }
        if !self.toe_used && (left > 0.0 || right > 0.0) {
            self.toe_used = true;
        }
        self.toe_l = left;
        self.toe_r = right;
    }

    pub fn hardwired(&mut self, w: u32) {
        for sd in 0..2 {
            let dep = if sd != 0 { HW_ADP_R_DEPLOY } else { HW_ADP_L_DEPLOY };
            let sto = if sd != 0 { HW_ADP_R_STOW } else { HW_ADP_L_STOW };
            self.probe_drive[sd] = if w & dep != 0 {
                1
            } else if w & sto != 0 {
                -1
            } else {
                0
            };
        }
        if w & HW_GEAR_ARM != 0 {
            self.gear_armed = true;
        }
        if (w & HW_GEAR_DN != 0) && self.gear_armed && !self.gear_deploying {
            self.gear_deploying = true;
        }
        if w & HW_CHUTE_ARM != 0 {
            self.chute_armed = true;
        }
        if (w & HW_CHUTE_DPY != 0) && self.chute_armed && !self.chute_out && !self.chute_gone {
            self.chute_out = true;
            self.chute_out_t = self.st.t;
        }
        if (w & HW_BRAKES_ON != 0) && !self.brakes_on {
            self.brakes_on = true;
        }
        if (w & HW_BRAKES_OFF != 0) && self.brakes_on {
            self.brakes_on = false;
        }
        if (w & HW_CHUTE_JETT != 0) && self.chute_armed {
            if self.chute_out && !self.chute_gone {
                self.chute_gone = true;
            } else if !self.chute_out && !self.chute_gone {
                self.chute_jett_early = true;
            }
        }
    }

    /// w[0] the latched command lights, w[1] the gear position talkbacks.
    pub fn landing_status(&self) -> [u16; 2] {
        let w0 = ((self.gear_armed as u16) << 15)
            | ((self.gear_deploying as u16) << 14)
            | ((self.chute_armed as u16) << 13)
            | (((self.chute_out || self.chute_gone) as u16) << 12)
            | (((self.chute_gone || self.chute_jett_early) as u16) << 11);
        let up = if self.gear_pos <= 0.0 { 1u16 } else { 0 };
        let dn = if self.gear_pos >= 1.0 { 1u16 } else { 0 };
        let w1 = (up * (0x8000 | 0x2000 | 0x0800)) | (dn * (0x4000 | 0x1000 | 0x0400));
        [w0, w1]
    }

    pub fn gear(&self) -> (f64, [i32; 3]) {
        (self.gear_pos, [self.wow_main[0], self.wow_main[1], self.wow_nose])
    }

    pub fn probes(&self) -> [f64; 2] {
        self.probe_pos
    }

    pub(crate) fn tvc_slew(&mut self, dt: f64) {
        for a in 0..5 {
            for x in 0..2 {
                let lim = if a < 3 {
                    if x == 0 {
                        ME_LIM_P
                    } else {
                        ME_LIM_Y
                    }
                } else {
                    SRB_LIM
                };
                let mut want = self.tvc_cmd[a][x];
                if want > lim {
                    want = lim;
                }
                if want < -lim {
                    want = -lim;
                }
                let d = want - self.tvc_pos[a][x];
                let mx = TVC_RATE_DEG_S * dt;
                self.tvc_pos[a][x] += if d > mx {
                    mx
                } else if d < -mx {
                    -mx
                } else {
                    d
                };
            }
        }
    }

    pub(crate) fn surf_slew(&mut self, dt: f64) {
        for i in 0..SURF_N {
            let mut want = self.surf_cmd[i];
            if want > SURF_MAX[i] {
                want = SURF_MAX[i];
            }
            if want < SURF_MIN[i] {
                want = SURF_MIN[i];
            }
            let d = want - self.surf_pos[i];
            let mx = SURF_RATE[i] * dt;
            self.surf_pos[i] += if d > mx {
                mx
            } else if d < -mx {
                -mx
            } else {
                d
            };
        }
        self.bf_pos += self.bf_drive as f64 * BF_RATE_DEG_S * dt;
        if self.bf_pos > BF_MAX {
            self.bf_pos = BF_MAX;
        }
        if self.bf_pos < BF_MIN {
            self.bf_pos = BF_MIN;
        }
    }

    pub(crate) fn gear_slew(&mut self, dt: f64) {
        for sd in 0..2 {
            self.probe_pos[sd] += self.probe_drive[sd] as f64 * dt / PROBE_TRAVEL_S;
            if self.probe_pos[sd] > 1.0 {
                self.probe_pos[sd] = 1.0;
            }
            if self.probe_pos[sd] < 0.0 {
                self.probe_pos[sd] = 0.0;
            }
        }
        if self.gear_deploying && self.gear_pos < 1.0 {
            self.gear_pos += dt / GEAR_DEPLOY_S;
            if self.gear_pos >= 1.0 {
                self.gear_pos = 1.0;
            }
        }
    }

    pub(crate) fn step_effectors(&mut self, dt: f64) {
        self.tvc_slew(dt);
        self.oms_slew(dt);
        self.surf_slew(dt);
        self.gear_slew(dt);
    }

    // ---- mass ----

    fn consumables_kg(&self) -> f64 {
        if self.srb_ign_t < 0.0 {
            return 0.0;
        }
        let tau = self.st.t - self.srb_ign_t;
        let a = if tau <= 0.0 {
            0.0
        } else if tau >= ASCENT_END_S {
            1.0
        } else {
            tau / ASCENT_END_S
        };
        let w = if tau <= WSB_START_S {
            0.0
        } else if tau >= ASCENT_END_S {
            1.0
        } else {
            (tau - WSB_START_S) / (ASCENT_END_S - WSB_START_S)
        };
        (APU_ASCENT_LB * a + WSB_ASCENT_LB * w) * LB_KG
    }

    pub(crate) fn et_inert_kg(&self) -> f64 {
        self.fl.et_inert_lb * LB_KG
    }

    pub(crate) fn srb_inert_kg(&self) -> f64 {
        self.fl.srb_inert_lb * LB_KG
    }

    pub(crate) fn mass_properties(&mut self) {
        self.flight_params();
        let dry = self.dry_kg - self.consumables_kg();
        let mut m = dry;
        let mut c = [0.0; 3];
        let mut tank = [[0.0; 3]; NMOD];
        for k in 0..NMOD {
            tank[k] = self.to_body(TANK_XYZ[k][0], TANK_XYZ[k][1], TANK_XYZ[k][2]);
            m += self.prop[k];
            for i in 0..3 {
                c[i] += self.prop[k] * tank[k][i];
            }
        }
        let mut part = [[0.0; 4]; 6];
        let mut np = 0usize;
        if self.asc != ASC_NONE {
            let mut b = self.to_body(ET_INERT_XO, 0.0, ET_AXIS_ZO);
            part[np] = [b[0], b[1], b[2], self.et_inert_kg()];
            np += 1;
            b = self.to_body(ET_LO2_XO, 0.0, ET_AXIS_ZO);
            part[np] = [b[0], b[1], b[2], self.et_lo2];
            np += 1;
            b = self.to_body(ET_LH2_XO, 0.0, ET_AXIS_ZO);
            part[np] = [b[0], b[1], b[2], self.et_lh2];
            np += 1;
            if self.asc == ASC_PAD || self.asc == ASC_STACK {
                for k in 0..2 {
                    b = self.to_body(SRB_XO, if k != 0 { SRB_YO } else { -SRB_YO }, SRB_AXIS_ZO);
                    part[np] = [b[0], b[1], b[2], self.srb_inert_kg() + self.srb_prop];
                    np += 1;
                }
            }
        }
        for k in 0..np {
            m += part[k][3];
            for i in 0..3 {
                c[i] += part[k][3] * part[k][i];
            }
        }
        for i in 0..3 {
            c[i] /= m;
        }
        let mut i_mat = [[0.0; 3]; 3];
        i_mat[0][0] = DRY_IXX;
        i_mat[1][1] = DRY_IYY;
        i_mat[2][2] = DRY_IZZ;
        for k in 0..np {
            let p = [part[k][0] - c[0], part[k][1] - c[1], part[k][2] - c[2]];
            let pp = p[0] * p[0] + p[1] * p[1] + p[2] * p[2];
            let mk = part[k][3];
            let rad = if k < 3 { ET_RADIUS_M } else { SRB_RADIUS_M };
            let len = if k < 3 { 15.0 } else { 45.0 };
            let ia = 0.5 * mk * rad * rad;
            let it = mk * (3.0 * rad * rad + len * len) / 12.0;
            i_mat[0][0] += ia;
            i_mat[1][1] += it;
            i_mat[2][2] += it;
            for i in 0..3 {
                for j in 0..3 {
                    i_mat[i][j] += mk * ((if i == j { pp } else { 0.0 }) - p[i] * p[j]);
                }
            }
        }
        let d = [-c[0], -c[1], -c[2]];
        let dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        for i in 0..3 {
            for j in 0..3 {
                i_mat[i][j] += dry * ((if i == j { dd } else { 0.0 }) - d[i] * d[j]);
            }
        }
        for k in 0..NMOD {
            let p = [tank[k][0] - c[0], tank[k][1] - c[1], tank[k][2] - c[2]];
            let pp = p[0] * p[0] + p[1] * p[1] + p[2] * p[2];
            for i in 0..3 {
                for j in 0..3 {
                    i_mat[i][j] += self.prop[k] * ((if i == j { pp } else { 0.0 }) - p[i] * p[j]);
                }
            }
        }
        self.st.mass = m;
        self.st.I = i_mat;
        self.cg_b = c;
    }

    fn oms_fraction(&self, e: usize) -> f64 {
        if e >= 2 || self.prop[3 + e] <= 0.0 {
            return 0.0;
        }
        if self.oms[e].fire {
            return 1.0;
        }
        if self.oms[e].tail > 0.0 {
            self.oms[e].tail / OMS_TAILOFF_S
        } else {
            0.0
        }
    }

    /// An engine's thrust as a fraction of full (tail-off included).
    pub fn oms_thrust(&self, e: usize) -> f64 {
        self.oms_fraction(e)
    }

    pub(crate) fn jet_loads(&mut self, f: &mut [f64; 3], tau: &mut [f64; 3], mdot: &mut [f64; NMOD]) {
        *f = [0.0; 3];
        *tau = [0.0; 3];
        for m in mdot.iter_mut() {
            *m = 0.0;
        }
        let delay = self.jet_delay_s();
        for k in 0..VEHDYN_NJETS {
            if !self.on[k] {
                continue;
            }
            if self.jet_age[k] < delay {
                continue;
            }
            let j = &JETS[k];
            let mod_i = self.jet_module(j);
            if self.prop[mod_i] <= 0.0 {
                continue;
            }
            let u = self.jet_axis(j);
            let pb = self.to_body(j.xo, j.yo, j.zo);
            let thrust = self.jet_thrust(j);
            let r = [pb[0] - self.cg_b[0], pb[1] - self.cg_b[1], pb[2] - self.cg_b[2]];
            let fk = [thrust * u[0], thrust * u[1], thrust * u[2]];
            let t = [
                r[1] * fk[2] - r[2] * fk[1],
                r[2] * fk[0] - r[0] * fk[2],
                r[0] * fk[1] - r[1] * fk[0],
            ];
            for i in 0..3 {
                f[i] += fk[i];
                tau[i] += t[i];
            }
            mdot[mod_i] += self.jet_mdot(j);
        }
        for e in 0..2 {
            let frac = self.oms_fraction(e);
            if frac <= 0.0 {
                continue;
            }
            let p = OMS_CANT_P - self.oms[e].pos[0] * VD_PI / 180.0;
            let y = self.oms[e].pos[1] * VD_PI / 180.0 + if e == 0 { OMS_CANT_Y } else { -OMS_CANT_Y };
            let u = [p.cos() * y.cos(), y.sin(), p.sin() * y.cos()];
            let pb = self.to_body(OMS_XYZ[e][0], OMS_XYZ[e][1], OMS_XYZ[e][2]);
            let r = [pb[0] - self.cg_b[0], pb[1] - self.cg_b[1], pb[2] - self.cg_b[2]];
            let fk = [
                frac * OMS_THRUST_N * u[0],
                frac * OMS_THRUST_N * u[1],
                frac * OMS_THRUST_N * u[2],
            ];
            tau[0] += r[1] * fk[2] - r[2] * fk[1];
            tau[1] += r[2] * fk[0] - r[0] * fk[2];
            tau[2] += r[0] * fk[1] - r[1] * fk[0];
            for i in 0..3 {
                f[i] += fk[i];
            }
            mdot[3 + e] += frac * OMS_THRUST_N / (OMS_ISP_S * G0);
        }
    }

    pub(crate) fn oms_slew(&mut self, dt: f64) {
        for e in 0..2 {
            self.oms[e].tail -= dt;
            if self.oms[e].tail < 0.0 {
                self.oms[e].tail = 0.0;
            }
        }
        const LIM: [f64; 2] = [7.0, 8.0];
        for e in 0..2 {
            if !self.oms[e].powered {
                continue;
            }
            for a in 0..2 {
                let mut want = self.oms[e].cmd[a];
                if want > LIM[a] {
                    want = LIM[a];
                }
                if want < -LIM[a] {
                    want = -LIM[a];
                }
                let d = want - self.oms[e].pos[a];
                let mx = OMS_SLEW_DEG_S * dt;
                self.oms[e].pos[a] += if d > mx {
                    mx
                } else if d < -mx {
                    -mx
                } else {
                    d
                };
            }
        }
    }

    // ---- ascent ----

    pub(crate) fn ascent_loads(&mut self, f: &mut [f64; 3], tau: &mut [f64; 3], mdot_et: &mut f64, mdot_srb: &mut f64) {
        self.flight_params();
        *mdot_et = 0.0;
        *mdot_srb = 0.0;
        if self.asc == ASC_NONE {
            return;
        }
        let rr = self.st.r;
        let h = self.height_msl_m(&rr);
        let mut rho = 0.0;
        let mut temp = 0.0;
        self.us1976(h, &mut rho, &mut temp);
        let pamb = rho * 287.05 * temp;
        if self.et_lo2 > 0.0 && self.et_lh2 > 0.0 {
            for e in 0..3 {
                let pc = self.eiu.pc_percent(e + 1, self.st.t) / 100.0;
                if pc <= 0.0 {
                    continue;
                }
                let mut thr = pc * ME_TVAC_N - pamb * ME_AE_M2;
                if thr < 0.0 {
                    thr = 0.0;
                }
                let mut u = [1.0, 0.0, 0.0];
                Self::deflect(
                    &mut u,
                    ME_CANT_P[e] + self.tvc_sign[0] * self.tvc_pos[e][0],
                    ME_CANT_Y[e] + self.tvc_sign[1] * self.tvc_pos[e][1],
                );
                let pb = self.to_body(ME_XYZ[e][0], ME_XYZ[e][1], ME_XYZ[e][2]);
                let fk = [thr * u[0], thr * u[1], thr * u[2]];
                self.add_force(f, tau, &fk, &pb);
                *mdot_et += pc * ME_TVAC_N / (self.fl.isp * G0);
            }
        }
        if self.asc == ASC_STACK && self.srb_ign_t >= 0.0 && self.srb_prop > 0.0 {
            for b in 0..2 {
                let tv = self.srb_thrust_vac(self.st.t - self.srb_ign_t);
                if tv <= 0.0 {
                    continue;
                }
                let mut thr = tv - pamb * SRB_AE_M2;
                if thr < 0.0 {
                    thr = 0.0;
                }
                let rk = self.tvc_pos[3 + b][0];
                let tl = self.tvc_pos[3 + b][1];
                let (pd, yd);
                if b == 0 {
                    pd = (rk - tl) / 2.0f64.sqrt();
                    yd = -(rk + tl) / 2.0f64.sqrt();
                } else {
                    pd = (tl - rk) / 2.0f64.sqrt();
                    yd = (tl + rk) / 2.0f64.sqrt();
                }
                let mut u = [1.0, 0.0, 0.0];
                Self::deflect(&mut u, self.tvc_sign[2] * pd, self.tvc_sign[3] * yd);
                let pb = self.to_body(SRB_NOZ_XO, if b == 0 { -SRB_YO } else { SRB_YO }, SRB_AXIS_ZO);
                let fk = [thr * u[0], thr * u[1], thr * u[2]];
                self.add_force(f, tau, &fk, &pb);
                *mdot_srb += tv / (self.fl.srb_isp * G0);
            }
        }
        self.aero_fb = [0.0; 3];
        {
            let mut va = [0.0; 3];
            self.air_velocity(&mut va);
            let sp = (va[0] * va[0] + va[1] * va[1] + va[2] * va[2]).sqrt();
            if sp > 1.0 && rho > 0.0 {
                let mach = sp / (1.4 * 287.05 * temp).sqrt();
                if self.base_ofp < 0 {
                    self.base_ofp = match self.var("YAGPC_VEHDYN_BASE") {
                        Some(e) if e == "ofp" => 1,
                        _ => 0,
                    };
                }
                let cab = if self.base_ofp != 0 {
                    Self::interp(&CAB_TAB, mach)
                } else {
                    let rr2 = self.st.r;
                    Self::interp(&CABF_TAB, self.geodetic_h_ft(&rr2))
                };
                let q = 0.5 * rho * sp * sp;
                let d = q * ASC_SREF_M2 * (Self::interp(&CA_TAB, mach) + cab);
                let r = qmat_body(&self.st.q);
                let mut db = [0.0; 3];
                for i in 0..3 {
                    db[i] = -d * (r[0][i] * va[0] + r[1][i] * va[1] + r[2][i] * va[2]) / sp;
                }
                for i in 0..3 {
                    f[i] += db[i];
                }
                self.aero_fb = db;
                let mut vb = [0.0; 3];
                for i in 0..3 {
                    vb[i] = r[0][i] * va[0] + r[1][i] * va[1] + r[2][i] * va[2];
                }
                let d2 = 180.0 / VD_PI;
                let mut al = vb[2].atan2(vb[0]) * d2;
                let mut be = (vb[1] / sp).asin() * d2;
                self.aero_al = al;
                self.aero_be = be;
                self.aero_q = q;
                if al > 10.0 {
                    al = 10.0;
                }
                if al < -10.0 {
                    al = -10.0;
                }
                if be > 10.0 {
                    be = 10.0;
                }
                if be < -10.0 {
                    be = -10.0;
                }
                if self.cna_scale < 0.0 {
                    self.cna_scale = self.var("YAGPC_VEHDYN_CNA_SCALE").map_or(1.0, atof);
                }
                let qsc = q * ASC_SREF_M2 * Self::interp(&CNA_TAB, mach) * self.cna_scale;
                let cnal = al - Self::interp(&AL0_TAB, mach);
                f[2] -= qsc * cnal;
                f[1] -= CYB_FRAC * qsc * be;
                self.aero_fb[2] -= qsc * cnal;
                self.aero_fb[1] -= CYB_FRAC * qsc * be;
            }
        }
    }

    pub(crate) fn budget_report(&mut self, _when: &str) {
        // stderr only in the stock; the goldens compare stdout.
    }

    // ---- entry aero ----

    pub(crate) fn ea_brk(x: &[f64], v: f64) -> (usize, f64) {
        let n = x.len();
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

    pub(crate) fn ea_tab<const ND: usize>(
        t: &[[[[f32; 3]; ND]; 26]; 24],
        im: usize,
        ia: usize,
        fa: f64,
        fm: f64,
        d: usize,
        fd: f64,
        out: &mut [f64; 3],
    ) {
        let d1 = if ND > 1 { d + 1 } else { 0 };
        for j in 0..3 {
            let a0 = t[im][ia][d][j] as f64 + fd * (t[im][ia][d1][j] as f64 - t[im][ia][d][j] as f64);
            let a1 = t[im][ia + 1][d][j] as f64 + fd * (t[im][ia + 1][d1][j] as f64 - t[im][ia + 1][d][j] as f64);
            let b0 = t[im + 1][ia][d][j] as f64 + fd * (t[im + 1][ia][d1][j] as f64 - t[im + 1][ia][d][j] as f64);
            let b1 = t[im + 1][ia + 1][d][j] as f64
                + fd * (t[im + 1][ia + 1][d1][j] as f64 - t[im + 1][ia + 1][d][j] as f64);
            let m0 = a0 + fa * (a1 - a0);
            let m1 = b0 + fa * (b1 - b0);
            out[j] += m0 + fm * (m1 - m0);
        }
    }

    pub(crate) fn ea_coeffs(&self, mach: f64, alpha: f64, de: f64, dbf: f64, dsb: f64, c: &mut [f64; 3]) {
        let logm: Vec<f64> = EA_MACH.iter().map(|m| m.ln()).collect();
        let (im, fm) = Self::ea_brk(&logm, (if mach > 0.05 { mach } else { 0.05 }).ln());
        let (ia, fa) = Self::ea_brk(&EA_ALPHA, alpha);
        let (ie, fe) = Self::ea_brk(&EA_DE, de);
        let (ib, fb) = Self::ea_brk(&EA_DBF, dbf);
        let (is, fs) = Self::ea_brk(&EA_DSB, dsb);
        *c = [0.0; 3];
        Self::ea_tab(&EA_BASE, im, ia, fa, fm, 0, 0.0, c);
        Self::ea_tab(&EA_D_ELEVON, im, ia, fa, fm, ie, fe, c);
        Self::ea_tab(&EA_D_BODYFLAP, im, ia, fa, fm, ib, fb, c);
        Self::ea_tab(&EA_D_SPEEDBRAKE, im, ia, fa, fm, is, fs, c);
    }

    pub fn aero_coeffs(&self, mach: f64, alpha: f64, de: f64, dbf: f64, dsb: f64) -> [f64; 3] {
        let mut c = [0.0; 3];
        self.ea_coeffs(mach, alpha, de, dbf, dsb, &mut c);
        c
    }

    /// The air's force and moment on the orbiter alone.  False above
    /// EA_ALT_M, where physics.c's cannonball drag stands in.
    pub(crate) fn entry_aero(&mut self, f: &mut [f64; 3], tau: &mut [f64; 3]) -> bool {
        let rr = self.st.r;
        let h = self.height_msl_m(&rr);
        if h > EA_ALT_M {
            return false;
        }
        let mut rho = 0.0;
        let mut temp = 0.0;
        self.us1976(h, &mut rho, &mut temp);
        let mut va = [0.0; 3];
        self.air_velocity(&mut va);
        let sp = (va[0] * va[0] + va[1] * va[1] + va[2] * va[2]).sqrt();
        if sp < 1.0 {
            return true;
        }
        let r = qmat_body(&self.st.q);
        let mut vb = [0.0; 3];
        for i in 0..3 {
            vb[i] = r[0][i] * va[0] + r[1][i] * va[1] + r[2][i] * va[2];
        }
        let d2 = 180.0 / VD_PI;
        let al = vb[2].atan2(vb[0]) * d2;
        let be = (vb[1] / sp).asin() * d2;
        let mach = sp / (1.4 * 287.05 * temp).sqrt();
        let q = 0.5 * rho * sp * sp;
        let de = 0.25 * (self.surf_pos[0] + self.surf_pos[1] + self.surf_pos[2] + self.surf_pos[3]);
        let mut c = [0.0; 3];
        self.ea_coeffs(mach, al, de, self.bf_pos, self.surf_pos[4], &mut c);
        c[1] += 0.010 * self.gear_pos; // the gear's drag (FPH-ALR fig 4-14)
        {
            const HB: [f64; 8] = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.8, 1.0];
            const DCL: [f64; 8] = [0.150, 0.082, 0.037, 0.021, 0.014, 0.010, 0.003, 0.0];
            const DCD: [f64; 8] = [-0.0125, -0.0087, -0.0059, -0.0036, -0.0017, 0.0, 0.0, 0.0];
            let rr3 = self.st.r;
            let mut hw = self.geodetic_h_ft(&rr3) - self.ground_here() - 16.0;
            if hw < 0.0 {
                hw = 0.0;
            }
            let x = hw / 78.06;
            if x < 1.0 {
                let mut i = 0usize;
                while i < 6 && x > HB[i + 1] {
                    i += 1;
                }
                let fr = (x - HB[i]) / (HB[i + 1] - HB[i]);
                let dl = DCL[i] + fr * (DCL[i + 1] - DCL[i]);
                let dd = DCD[i] + fr * (DCD[i + 1] - DCD[i]);
                let rad = al / d2;
                c[0] += dl * rad.cos() + dd * rad.sin();
                c[1] += -dl * rad.sin() + dd * rad.cos();
            }
        }
        let qs = q * ASC_SREF_M2;
        let mut lat = [0.0; 9];
        {
            let logl: Vec<f64> = EA_LAT_MACH.iter().map(|m| m.ln()).collect();
            let (i, frac) = Self::ea_brk(&logl, (if mach > 0.05 { mach } else { 0.05 }).ln());
            for k in 0..9 {
                lat[k] = EA_LAT[i][k] + frac * (EA_LAT[i + 1][k] - EA_LAT[i][k]);
            }
        }
        let da = 0.25 * ((self.surf_pos[0] + self.surf_pos[1]) - (self.surf_pos[2] + self.surf_pos[3]));
        let dr = self.surf_pos[5];
        let cy = lat[0] * be + lat[3] * da + lat[6] * dr;
        let mut cn = lat[1] * be + lat[4] * da + lat[7] * dr;
        let mut cl = lat[2] * be + lat[5] * da + lat[8] * dr;
        let mut dmp = [0.0; 5];
        {
            let (i, fd) = Self::ea_brk(&EA_DAMP_ALPHA, al);
            for k in 0..5 {
                dmp[k] = EA_DAMP[i][k] + fd * (EA_DAMP[i + 1][k] - EA_DAMP[i][k]);
            }
        }
        let bs = EA_BREF_M / (2.0 * sp);
        let cs = EA_CREF_M / (2.0 * sp);
        let cm = c[2] + dmp[0] * self.st.w[1] * cs;
        cl += bs * (dmp[1] * self.st.w[0] + dmp[2] * self.st.w[2]);
        cn += bs * (dmp[3] * self.st.w[0] + dmp[4] * self.st.w[2]);
        let fk = [-c[1] * qs, cy * qs, -c[0] * qs];
        let pb = self.to_body(1076.7, 0.0, 375.0);
        self.add_force(f, tau, &fk, &pb);
        tau[0] += cl * qs * EA_BREF_M;
        tau[1] += cm * qs * EA_CREF_M;
        tau[2] += cn * qs * EA_BREF_M;
        for i in 0..3 {
            self.aero_fb[i] = fk[i];
        }
        self.aero_al = al;
        self.aero_be = be;
        self.aero_q = q;
        self.ea_mach = mach;
        self.ea_cn = c[0];
        self.ea_ca = c[1];
        self.ea_cm = cm;
        true
    }

    /// The bank angle (deg, + right wing down), as entry guidance measures it.
    pub(crate) fn bank_deg(&mut self) -> f64 {
        let mut va = [0.0; 3];
        self.air_velocity(&mut va);
        let r = qmat_body(&self.st.q);
        let mut rn = 0.0;
        let mut vn = 0.0;
        for i in 0..3 {
            rn += self.st.r[i] * self.st.r[i];
            vn += va[i] * va[i];
        }
        rn = rn.sqrt();
        vn = vn.sqrt();
        if vn < 1.0 {
            return 0.0;
        }
        let mut v = [0.0; 3];
        let mut u = [0.0; 3];
        let mut zb = [0.0; 3];
        let mut uv = 0.0;
        let mut zv = 0.0;
        for i in 0..3 {
            v[i] = va[i] / vn;
            u[i] = self.st.r[i] / rn;
            zb[i] = -r[i][2];
        }
        for i in 0..3 {
            uv += u[i] * v[i];
            zv += zb[i] * v[i];
        }
        let mut l0 = [0.0; 3];
        let mut zp = [0.0; 3];
        let rt = [
            v[1] * u[2] - v[2] * u[1],
            v[2] * u[0] - v[0] * u[2],
            v[0] * u[1] - v[1] * u[0],
        ];
        for i in 0..3 {
            l0[i] = u[i] - uv * v[i];
            zp[i] = zb[i] - zv * v[i];
        }
        let mut c = 0.0;
        let mut s = 0.0;
        for i in 0..3 {
            c += zp[i] * l0[i];
            s += zp[i] * rt[i];
        }
        s.atan2(c) * 180.0 / VD_PI
    }

    // ---- ground and landing ----

    pub fn set_ground_provider(&mut self, f: Option<fn(f64) -> f64>) {
        self.ground_provider = f;
    }

    fn ground_here(&mut self) -> f64 {
        self.ground_init();
        let d = if self.ground_ft < -1e8 { 8.3 } else { self.ground_ft };
        match self.ground_provider {
            Some(f) => f(d),
            None => d,
        }
    }

    pub(crate) fn ground_init(&mut self) {
        if self.ground_ft < -1e8 {
            self.ground_ft = match self.var("YAGPC_GROUND_ALT_FT") {
                Some(e) if !e.is_empty() => atof(e),
                _ => 8.3,
            };
        }
    }

    pub(crate) fn ground_forces_body(&mut self, f: &mut [f64; 3], tau: &mut [f64; 3]) {
        self.ground_init();
        self.wow_main = [0; 2];
        self.wow_nose = 0;
        let rr = self.st.r;
        let h0 = self.geodetic_h_ft(&rr);
        if h0 > self.ground_here() + 200.0 && !self.chute_out {
            return;
        }
        let rb = qmat_body(&self.st.q);
        let we = self.phys.earth_rate();
        let p = self.phys.earth_pole();
        let a = 20925741.4698 * 0.3048;
        let b = a * (1.0 - 1.0 / 298.3);
        let k2 = a * a / (b * b) - 1.0;
        let down = self.gear_pos >= 1.0;
        if !down && h0 < self.ground_here() + 30.0 && !self.belly_warned {
            self.belly_warned = true;
        }
        for g in 0..GEAR_N {
            let pt = &GEAR[g];
            let bb = self.to_body(pt.xo, pt.yo, pt.zo + if down { 0.0 } else { 60.0 });
            let d = [bb[0] - self.cg_b[0], bb[1] - self.cg_b[1], bb[2] - self.cg_b[2]];
            let wd = [
                self.st.w[1] * d[2] - self.st.w[2] * d[1],
                self.st.w[2] * d[0] - self.st.w[0] * d[2],
                self.st.w[0] * d[1] - self.st.w[1] * d[0],
            ];
            let mut rp = [0.0; 3];
            let mut vp = [0.0; 3];
            for i in 0..3 {
                let di = rb[i][0] * d[0] + rb[i][1] * d[1] + rb[i][2] * d[2];
                let wdi = rb[i][0] * wd[0] + rb[i][1] * wd[1] + rb[i][2] * wd[2];
                rp[i] = self.st.r[i] + di;
                vp[i] = self.st.v[i] + wdi;
            }
            let mut pen = (self.ground_here() - self.geodetic_h_ft(&rp)) * 0.3048;
            if pen <= 0.0 {
                continue;
            }
            if g < 2 {
                self.wow_main[g] = 1;
            } else {
                self.wow_nose = 1;
            }
            let zp = rp[0] * p[0] + rp[1] * p[1] + rp[2] * p[2];
            let mut n = [0.0; 3];
            let mut nn = 0.0;
            for i in 0..3 {
                n[i] = rp[i] + k2 * zp * p[i];
                nn += n[i] * n[i];
            }
            nn = nn.sqrt();
            for i in 0..3 {
                n[i] /= nn;
            }
            let vg = [
                we * (p[1] * rp[2] - p[2] * rp[1]),
                we * (p[2] * rp[0] - p[0] * rp[2]),
                we * (p[0] * rp[1] - p[1] * rp[0]),
            ];
            let mut vr = [0.0; 3];
            let mut vn = 0.0;
            for i in 0..3 {
                vr[i] = vp[i] - vg[i];
                vn += vr[i] * n[i];
            }
            let mut fn_ = pt.k * pen - pt.c * vn;
            if pen > pt.stroke {
                fn_ += 20.0 * pt.k * (pen - pt.stroke);
            }
            if fn_ < 0.0 {
                fn_ = 0.0;
            }
            let mut xh = [rb[0][0], rb[1][0], rb[2][0]];
            let xd = xh[0] * n[0] + xh[1] * n[1] + xh[2] * n[2];
            let mut xn = 0.0;
            for i in 0..3 {
                xh[i] -= xd * n[i];
                xn += xh[i] * xh[i];
            }
            xn = xn.sqrt();
            for i in 0..3 {
                xh[i] /= xn;
            }
            let mut yh = [
                n[1] * xh[2] - n[2] * xh[1],
                n[2] * xh[0] - n[0] * xh[2],
                n[0] * xh[1] - n[1] * xh[0],
            ];
            if g == GEAR_N - 1 && self.nws_deg != 0.0 {
                let d2 = self.nws_deg * VD_PI / 180.0;
                let (c, sn) = (d2.cos(), d2.sin());
                let mut x2 = [0.0; 3];
                let mut y2 = [0.0; 3];
                for i in 0..3 {
                    x2[i] = c * xh[i] - sn * yh[i];
                    y2[i] = c * yh[i] + sn * xh[i];
                }
                for i in 0..3 {
                    xh[i] = x2[i];
                    yh[i] = y2[i];
                }
            }
            let mut vl = 0.0;
            let mut vs = 0.0;
            for i in 0..3 {
                vl += vr[i] * xh[i];
                vs += vr[i] * yh[i];
            }
            let sat = if vl.abs() < SLIP_MS {
                vl / SLIP_MS
            } else if vl > 0.0 {
                1.0
            } else {
                -1.0
            };
            let brk = if g < 2 && down {
                if self.toe_used {
                    if g == 0 {
                        self.toe_l
                    } else {
                        self.toe_r
                    }
                } else if self.brakes_on {
                    1.0
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let mu = (if down { MU_ROLL } else { 0.5 }) + MU_BRAKE * brk;
            let f_roll = -mu * fn_ * sat;
            let mut ss = vs / SLIP_MS;
            if ss > 1.0 {
                ss = 1.0;
            }
            if ss < -1.0 {
                ss = -1.0;
            }
            let fs = -MU_SIDE * fn_ * ss;
            let f0 = fn_ * n[0] + f_roll * xh[0] + fs * yh[0];
            let f1 = fn_ * n[1] + f_roll * xh[1] + fs * yh[1];
            let f2 = fn_ * n[2] + f_roll * xh[2] + fs * yh[2];
            let mut fb = [0.0; 3];
            for i in 0..3 {
                fb[i] = rb[0][i] * f0 + rb[1][i] * f1 + rb[2][i] * f2;
            }
            for i in 0..3 {
                f[i] += fb[i];
            }
            tau[0] += d[1] * fb[2] - d[2] * fb[1];
            tau[1] += d[2] * fb[0] - d[0] * fb[2];
            tau[2] += d[0] * fb[1] - d[1] * fb[0];
            let _ = &mut pen;
        }
        if self.chute_out && !self.chute_gone {
            let mut since = self.st.t - self.chute_out_t;
            if since < 0.0 {
                since = 0.0;
            }
            let area = if since < 1.0 {
                CHUTE_REEF_FT2 * since
            } else if since < 3.5 {
                CHUTE_REEF_FT2
            } else if since < 6.3 {
                CHUTE_REEF_FT2 + (CHUTE_FULL_FT2 - CHUTE_REEF_FT2) * (since - 3.5) / 2.8
            } else {
                CHUTE_FULL_FT2
            };
            let mut va = [0.0; 3];
            self.air_velocity(&mut va);
            let rr2 = self.st.r;
            let h = self.height_msl_m(&rr2);
            let mut rho = 0.0;
            let mut temp = 0.0;
            self.us1976(h, &mut rho, &mut temp);
            let sp = (va[0] * va[0] + va[1] * va[1] + va[2] * va[2]).sqrt();
            if sp > 1.0 {
                let q = 0.5 * rho * sp * sp;
                let ff = q * area * 0.092903;
                let mut vb = [0.0; 3];
                for i in 0..3 {
                    vb[i] = rb[0][i] * va[0] + rb[1][i] * va[1] + rb[2][i] * va[2];
                }
                let fb = [-ff * vb[0] / sp, -ff * vb[1] / sp, -ff * vb[2] / sp];
                let bb = self.to_body(CHUTE_XO, 0.0, CHUTE_ZO);
                let d = [bb[0] - self.cg_b[0], bb[1] - self.cg_b[1], bb[2] - self.cg_b[2]];
                for i in 0..3 {
                    f[i] += fb[i];
                }
                tau[0] += d[1] * fb[2] - d[2] * fb[1];
                tau[1] += d[2] * fb[0] - d[0] * fb[2];
                tau[2] += d[0] * fb[1] - d[1] * fb[0];
            }
        }
    }

    /// The lower main wheel's height above the runway (ft) and the c.g.'s
    /// ground speed (kt).
    pub fn ground_state(&mut self) -> (f64, f64) {
        self.ground_init();
        let rb = qmat_body(&self.st.q);
        let mut low = 1e30;
        for g in 0..2 {
            let pt = &GEAR[g];
            let bb = self.to_body(pt.xo, pt.yo, pt.zo);
            let d = [bb[0] - self.cg_b[0], bb[1] - self.cg_b[1], bb[2] - self.cg_b[2]];
            let mut rp = [0.0; 3];
            for i in 0..3 {
                rp[i] = self.st.r[i] + rb[i][0] * d[0] + rb[i][1] * d[1] + rb[i][2] * d[2];
            }
            let h = self.geodetic_h_ft(&rp) - self.ground_here();
            if h < low {
                low = h;
            }
        }
        let we = self.phys.earth_rate();
        let p = self.phys.earth_pole();
        let vr = [
            self.st.v[0] - we * (p[1] * self.st.r[2] - p[2] * self.st.r[1]),
            self.st.v[1] - we * (p[2] * self.st.r[0] - p[0] * self.st.r[2]),
            self.st.v[2] - we * (p[0] * self.st.r[1] - p[1] * self.st.r[0]),
        ];
        let mut rn = 0.0;
        for i in 0..3 {
            rn += self.st.r[i] * self.st.r[i];
        }
        rn = rn.sqrt();
        let mut vu = 0.0;
        let mut vv = 0.0;
        for i in 0..3 {
            vu += vr[i] * self.st.r[i] / rn;
            vv += vr[i] * vr[i];
        }
        (
            low,
            (if vv > vu * vu { vv - vu * vu } else { 0.0 }).sqrt() / 0.514444,
        )
    }

    /// Air data: free-stream static pressure (psf), Mach, alpha, beta (deg)
    /// and qbar (psf).  None above the tables' altitude.
    pub fn air_data(&mut self) -> Option<(f64, f64, f64, f64, f64)> {
        let rr = self.st.r;
        let h = self.height_msl_m(&rr);
        if h > EA_ALT_M {
            return None;
        }
        let mut rho = 0.0;
        let mut temp = 0.0;
        self.us1976(h, &mut rho, &mut temp);
        let mut va = [0.0; 3];
        self.air_velocity(&mut va);
        let mut sp = (va[0] * va[0] + va[1] * va[1] + va[2] * va[2]).sqrt();
        if sp < 1.0 {
            sp = 1.0;
        }
        let rb = qmat_body(&self.st.q);
        let mut vb = [0.0; 3];
        for i in 0..3 {
            vb[i] = rb[0][i] * va[0] + rb[1][i] * va[1] + rb[2][i] * va[2];
        }
        const D2: f64 = 180.0 / VD_PI;
        const PA_PSF: f64 = 0.0208854342;
        Some((
            rho * 287.05 * temp * PA_PSF,
            sp / (1.4 * 287.05 * temp).sqrt(),
            vb[2].atan2(vb[0]) * D2,
            (vb[1] / sp).asin() * D2,
            0.5 * rho * sp * sp * PA_PSF,
        ))
    }

    // ---- the pad and the ascent events ----

    pub(crate) fn pad_state(&mut self, t: f64) {
        let m = self.phys.inertial_to_earth(t);
        let mut rbi = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rbi[i][j] = m[0][i] * self.pad_cbe[0][j] + m[1][i] * self.pad_cbe[1][j] + m[2][i] * self.pad_cbe[2][j];
            }
        }
        let nb = self.to_body(NB_XO, NB_YO, NB_ZO);
        let mut d = [0.0; 3];
        let mut def = [0.0; 3];
        for i in 0..3 {
            d[i] = nb[i] - self.cg_b[i];
        }
        for i in 0..3 {
            def[i] = self.pad_cbe[i][0] * d[0] + self.pad_cbe[i][1] * d[1] + self.pad_cbe[i][2] * d[2];
        }
        let ref_ef = [
            self.pad_r[0] - def[0],
            self.pad_r[1] - def[1],
            self.pad_r[2] - def[2],
        ];
        for i in 0..3 {
            self.st.r[i] = m[0][i] * ref_ef[0] + m[1][i] * ref_ef[1] + m[2][i] * ref_ef[2];
        }
        let w = self.phys.earth_rate();
        let pole = self.phys.earth_pole();
        let wv = [w * pole[0], w * pole[1], w * pole[2]];
        self.st.v[0] = wv[1] * self.st.r[2] - wv[2] * self.st.r[1];
        self.st.v[1] = wv[2] * self.st.r[0] - wv[0] * self.st.r[2];
        self.st.v[2] = wv[0] * self.st.r[1] - wv[1] * self.st.r[0];
        let tr = rbi[0][0] + rbi[1][1] + rbi[2][2];
        let mut q = [0.0; 4];
        if tr > 0.0 {
            let s4 = (tr + 1.0).sqrt() * 2.0;
            q = [
                0.25 * s4,
                (rbi[2][1] - rbi[1][2]) / s4,
                (rbi[0][2] - rbi[2][0]) / s4,
                (rbi[1][0] - rbi[0][1]) / s4,
            ];
        } else if rbi[0][0] > rbi[1][1] && rbi[0][0] > rbi[2][2] {
            let s4 = (1.0 + rbi[0][0] - rbi[1][1] - rbi[2][2]).sqrt() * 2.0;
            q = [
                (rbi[2][1] - rbi[1][2]) / s4,
                0.25 * s4,
                (rbi[0][1] + rbi[1][0]) / s4,
                (rbi[0][2] + rbi[2][0]) / s4,
            ];
        } else if rbi[1][1] > rbi[2][2] {
            let s4 = (1.0 + rbi[1][1] - rbi[0][0] - rbi[2][2]).sqrt() * 2.0;
            q = [
                (rbi[0][2] - rbi[2][0]) / s4,
                (rbi[0][1] + rbi[1][0]) / s4,
                0.25 * s4,
                (rbi[1][2] + rbi[2][1]) / s4,
            ];
        } else {
            let s4 = (1.0 + rbi[2][2] - rbi[0][0] - rbi[1][1]).sqrt() * 2.0;
            q = [
                (rbi[1][0] - rbi[0][1]) / s4,
                (rbi[0][2] + rbi[2][0]) / s4,
                (rbi[1][2] + rbi[2][1]) / s4,
                0.25 * s4,
            ];
        }
        self.st.q = q;
        for i in 0..3 {
            self.st.w[i] = rbi[0][i] * wv[0] + rbi[1][i] * wv[1] + rbi[2][i] * wv[2];
        }
        self.st.t = t;
    }

    /// Put the stack on the pad (YAGPC_VEHDYN_PAD), at time t.
    pub(crate) fn pad_init(&mut self, t: f64) {
        self.flight_params();
        if let Some(az) = self.var("YAGPC_VEHDYN_PAD_AZ") {
            self.pad_az = atof(az);
        }
        if let Some(alt) = self.var("YAGPC_VEHDYN_PAD_ALT") {
            self.pad_alt_m = atof(alt);
        }
        let plat = self.var("YAGPC_VEHDYN_PAD_LAT").map(|s| s.to_string());
        let plon = self.var("YAGPC_VEHDYN_PAD_LON").map(|s| s.to_string());
        if let (Some(plat), Some(plon)) = (plat, plon) {
            self.pad_lat_rad = atof(&plat) * VD_PI / 180.0;
            self.pad_lon_rad = atof(&plon) * VD_PI / 180.0;
        } else {
            self.pad_lat_rad = PAD_LAT_RAD_DEFAULT;
            self.pad_lon_rad = PAD_LON_RAD_DEFAULT;
        }
        let a = 20925741.4698 * 0.3048;
        let f = 1.0 / 298.3;
        let e2 = f * (2.0 - f);
        let sl = self.pad_lat_rad.sin();
        let cl = self.pad_lat_rad.cos();
        let so = self.pad_lon_rad.sin();
        let co = self.pad_lon_rad.cos();
        let nn = a / (1.0 - e2 * sl * sl).sqrt();
        self.pad_r[0] = (nn + self.pad_alt_m) * cl * co;
        self.pad_r[1] = (nn + self.pad_alt_m) * cl * so;
        self.pad_r[2] = (nn * (1.0 - e2) + self.pad_alt_m) * sl;
        let up = [cl * co, cl * so, sl];
        let east = [-so, co, 0.0];
        let north = [-sl * co, -sl * so, cl];
        let am = self.pad_az * VD_PI / 180.0;
        let mut zb = [0.0; 3];
        for i in 0..3 {
            zb[i] = am.cos() * north[i] + am.sin() * east[i];
        }
        let yb = [
            zb[1] * up[2] - zb[2] * up[1],
            zb[2] * up[0] - zb[0] * up[2],
            zb[0] * up[1] - zb[1] * up[0],
        ];
        for i in 0..3 {
            self.pad_cbe[i][0] = up[i];
            self.pad_cbe[i][1] = yb[i];
            self.pad_cbe[i][2] = zb[i];
        }
        self.asc = ASC_PAD;
        self.et_lo2 = self.fl.et_lo2_lb * LB_KG;
        self.et_lh2 = self.fl.et_lh2_lb * LB_KG;
        self.srb_prop = 1110000.0 * LB_KG;
        self.srb_ign_t = -1.0;
        self.tvc_pos = [[0.0; 2]; 5];
        self.phys.set_drag(0.0, 0.0, 0.0, 0.0);
        self.mass_properties();
        self.pad_state(t);
    }

    /// The events that change what the vehicle is, as the MECs fire them.
    pub(crate) fn ascent_events(&mut self) {
        if self.asc == ASC_PAD {
            let ig = self.mec.fired_at(MEC_SRM_IGN);
            if ig >= 0.0 && self.st.t >= ig {
                self.asc = ASC_STACK;
                self.srb_ign_t = ig;
            }
        } else if self.asc == ASC_STACK {
            let sep = self.mec.fired_at(MEC_SRB_SEP);
            if sep >= 0.0 && self.st.t >= sep {
                self.asc = ASC_ORB_ET;
                self.budget_report("SRB separation");
                self.srb_prop = 0.0;
                self.mass_properties();
            }
        } else if self.asc == ASC_ORB_ET {
            let sep = self.mec.fired_at(MEC_ET_SEP);
            if sep >= 0.0 && self.st.t >= sep {
                self.asc = ASC_NONE;
                self.budget_report("ET separation");
                self.phys.set_drag(2.2, 40.0, 220.0, 360.0);
                self.mass_properties();
            }
        }
    }
}
