//! The advance loop and the computer-facing commands — ports of
//! vehdyn_advance, vehdyn_set_fire_words, vehdyn_set_oms and the clock in
//! vehdyn.c.

use crate::phys::{PhysEnv, PhysState};
use crate::vstate::*;

const STEP_S: f64 = 0.005;

impl VehDyn {
    /// vehdyn_reset + everything the dock does at rest (no target is ever
    /// set here; see NOTES.md on the docking scope).
    pub(crate) fn dock_reset(&mut self) {
        self.dock = Dock {
            state: DOCK_FREE,
            k: -1,
            t0: 0.0,
            p_cap: [0.0; 3],
            q_cap: [0.0; 4],
            q_hm: [0.0; 4],
            touching: false,
            mated: false,
            p_prev: [0.0; 3],
            q_prev: [0.0; 4],
            t_prev: 0.0,
            contacts: 0,
            away: false,
        };
        self.apds = Apds::default();
    }

    /// The APDS only moves when it is powered; without a targets file no
    /// vehicle can be captured.  Those state machines are out of this port's
    /// scope (NOTES.md), and in the default state the stock code is idle
    /// exactly here.
    fn apds_step(&mut self, _dt: f64) {
        if !self.apds.on {
            return;
        }
    }

    pub fn docked(&self) -> bool {
        self.dock.state == DOCK_CAPTURED
    }

    pub fn dock_contacts(&self) -> i32 {
        self.dock.contacts
    }

    pub fn apds_ring(&self) -> f64 {
        self.apds.ring
    }

    pub fn target_count(&self) -> i32 {
        if self.tgt_n < 0 {
            0
        } else {
            self.tgt_n
        }
    }

    /// vehdyn_advance(sharedUs): bring the state up to the shared clock.
    pub fn advance_us(&mut self, shared_us: f64) {
        if shared_us < 0.0 {
            return;
        }
        let t = shared_us / 1e6;
        if !self.have_time {
            self.reset(t);
            return;
        }
        if t <= self.st.t {
            return;
        }
        while self.st.t < t {
            self.ascent_events();
            if self.asc == ASC_PAD {
                let mut dt = t - self.st.t;
                if dt > 0.02 {
                    dt = 0.02;
                }
                if dt < 1e-9 {
                    self.st.t = t;
                    break;
                }
                let v0 = self.st.v;
                self.tvc_slew(dt);
                let tp = self.st.t + dt;
                self.pad_state(tp);
                let mut g = [0.0; 3];
                self.phys.gravity(self.st.t, &self.st.r, &mut g);
                let mut a = [0.0; 3];
                for i in 0..3 {
                    a[i] = (self.st.v[i] - v0[i]) / dt - g[i];
                    self.sensed_dv[i] += a[i] * dt;
                }
                let r = qmat_body(&self.st.q);
                for i in 0..3 {
                    self.sf_b[i] = r[0][i] * a[0] + r[1][i] * a[1] + r[2][i] * a[2];
                }
                {
                    let mut fp = [0.0; 3];
                    let mut tp2 = [0.0; 3];
                    let mut me = 0.0;
                    let mut ms = 0.0;
                    self.ascent_loads(&mut fp, &mut tp2, &mut me, &mut ms);
                    if me > 0.0 {
                        self.et_lo2 -= me * dt * 6.0 / 7.0;
                        self.et_lh2 -= me * dt / 7.0;
                        if self.et_lo2 < 0.0 {
                            self.et_lo2 = 0.0;
                        }
                        if self.et_lh2 < 0.0 {
                            self.et_lh2 = 0.0;
                        }
                        self.mass_properties();
                    }
                }
                self.hist_push();
                continue;
            }
            let mut f = [0.0; 3];
            let mut tau = [0.0; 3];
            let mut mdot = [0.0; NMOD];
            let mut mdot_et = 0.0;
            let mut mdot_srb = 0.0;
            self.jet_loads(&mut f, &mut tau, &mut mdot);
            self.ascent_loads(&mut f, &mut tau, &mut mdot_et, &mut mdot_srb);
            if self.asc == ASC_NONE {
                let was = self.aero_on;
                self.aero_on = self.entry_aero(&mut f, &mut tau);
                let was_wow = self.wow_main;
                let was_nose = self.wow_nose;
                self.ground_forces_body(&mut f, &mut tau);
                let _ = (was_wow, was_nose);
                if self.aero_on != was {
                    let (cd, ax, ay, az) = if self.aero_on { (0.0, 40.0, 220.0, 360.0) } else { (2.2, 40.0, 220.0, 360.0) };
                    self.phys.set_drag(cd, ax, ay, az);
                }
            }
            let mut any_on = false;
            for k in 0..VEHDYN_NJETS {
                if self.on[k] && self.jet_delay_s() > 0.0 {
                    any_on = true;
                    break;
                }
            }
            let firing = (mdot[0] + mdot[1] + mdot[2] + mdot[3] + mdot[4]) > 0.0
                || self.asc != ASC_NONE
                || self.aero_on
                || any_on;
            let mut dt = t - self.st.t;
            let max_dt = if firing { STEP_S } else { 1.0 };
            if dt > max_dt {
                dt = max_dt;
            }
            if dt < 1e-9 {
                self.st.t = t;
                break;
            }
            self.oms_slew(dt);
            self.tvc_slew(dt);
            self.surf_slew(dt);
            self.gear_slew(dt);
            let mut ad0 = [0.0; 3];
            let mut ad1 = [0.0; 3];
            self.phys.drag_accel(&self.st, &mut ad0);
            self.phys
                .step(&mut self.st, dt, if firing { Some(&f) } else { None }, if firing { Some(&tau) } else { None });
            self.apds_step(dt);
            let docked = self.dock.state == DOCK_CAPTURED;
            if docked {
                // docked to a target: out of scope here, never entered.
            } else if self.tgt_n > 0 {
                // dock_check(): no targets without a targets file.
            }
            self.phys.drag_accel(&self.st, &mut ad1);
            self.hist_push();
            for i in 0..3 {
                self.sensed_dv[i] += 0.5 * (ad0[i] + ad1[i]) * dt;
            }
            if firing {
                let fi = PhysEnv::body_to_inertial(&self.st, &f);
                if !docked {
                    for i in 0..3 {
                        self.sensed_dv[i] += fi[i] / self.st.mass * dt;
                    }
                }
                for k in 0..VEHDYN_NJETS {
                    if self.on[k] && self.prop[self.jet_module(&JETS[k])] > 0.0 {
                        self.on_sec[k] += dt;
                    }
                }
                for k in 0..VEHDYN_NJETS {
                    if self.on[k] {
                        self.jet_age[k] += dt;
                    }
                }
                for e in 0..2 {
                    if self.oms[e].fire && self.prop[3 + e] > 0.0 {
                        self.oms[e].on_sec += dt;
                    }
                }
                for m in 0..NMOD {
                    self.prop[m] -= mdot[m] * dt;
                    if self.prop[m] < 0.0 {
                        self.prop[m] = 0.0;
                    }
                }
                if self.asc == ASC_STACK || self.asc == ASC_ORB_ET {
                    let vn = (self.st.v[0] * self.st.v[0] + self.st.v[1] * self.st.v[1] + self.st.v[2] * self.st.v[2]).sqrt();
                    let rn = (self.st.r[0] * self.st.r[0] + self.st.r[1] * self.st.r[1] + self.st.r[2] * self.st.r[2]).sqrt();
                    let ai = PhysEnv::body_to_inertial(&self.st, &self.aero_fb);
                    let mut ti = [0.0; 3];
                    let mut tn = 0.0;
                    let mut ta = 0.0;
                    let mut da = 0.0;
                    let mut ga = 0.0;
                    for i in 0..3 {
                        ti[i] = fi[i] - ai[i];
                        tn += ti[i] * ti[i];
                        ta += ti[i] * self.st.v[i] / vn;
                        da -= ai[i] * self.st.v[i] / vn;
                        ga += 3.986004418e14 / (rn * rn) * (self.st.r[i] / rn) * self.st.v[i] / vn;
                    }
                    self.bud_thrust += tn.sqrt() / self.st.mass * dt;
                    self.bud_thrust_along += ta / self.st.mass * dt;
                    self.bud_drag += da / self.st.mass * dt;
                    self.bud_grav += ga * dt;
                }
                if self.asc != ASC_NONE {
                    self.et_lo2 -= mdot_et * dt * 6.0 / 7.0;
                    self.et_lh2 -= mdot_et * dt / 7.0;
                    self.srb_prop -= 0.5 * mdot_srb * dt;
                    if self.et_lo2 < 0.0 {
                        self.et_lo2 = 0.0;
                    }
                    if self.et_lh2 < 0.0 {
                        self.et_lh2 = 0.0;
                    }
                    if self.srb_prop < 0.0 {
                        self.srb_prop = 0.0;
                    }
                    for i in 0..3 {
                        self.sf_b[i] = f[i] / self.st.mass;
                    }
                }
                self.mass_properties();
            }
            if self.asc == ASC_NONE {
                let mut a = [0.0; 3];
                for i in 0..3 {
                    a[i] = 0.5 * (ad0[i] + ad1[i]);
                }
                if firing && !docked {
                    let fi = PhysEnv::body_to_inertial(&self.st, &f);
                    for i in 0..3 {
                        a[i] += fi[i] / self.st.mass;
                    }
                }
                let r = qmat_body(&self.st.q);
                for i in 0..3 {
                    self.sf_b[i] = r[0][i] * a[0] + r[1][i] * a[1] + r[2][i] * a[2];
                }
            }
        }
        // targets_advance(): no targets without a targets file.
    }

    /// vehdyn_set_fire_words: the MDM B words, from the shared clock on.
    pub fn set_fire_words(&mut self, ff: &[u16; 5], fa: &[u16; 5], shared_us: f64) {
        if !self.enabled {
            return;
        }
        self.advance_us(shared_us);
        for k in 0..VEHDYN_NJETS {
            let j = &JETS[k];
            let w = if j.mdm == b'F' { ff[j.unit] } else { fa[j.unit] };
            let now = (w & j.bit) != 0;
            if now && !self.on[k] {
                self.jet_age[k] = 0.0;
            }
            self.on[k] = now;
        }
    }

    /// vehdyn_set_oms.
    pub fn set_oms(&mut self, e: usize, fire: bool, powered: bool, pitch_deg: f64, yaw_deg: f64, shared_us: f64) {
        if !self.enabled || e > 1 {
            return;
        }
        self.advance_us(shared_us);
        if self.oms[e].fire && !fire {
            self.oms[e].tail = OMS_TAILOFF_S;
        }
        if fire {
            self.oms[e].tail = 0.0;
        }
        self.oms[e].fire = fire;
        self.oms[e].powered = powered;
        if powered {
            self.oms[e].cmd[0] = pitch_deg;
            self.oms[e].cmd[1] = yaw_deg;
        }
    }

    pub fn oms_burning(&self, e: usize) -> bool {
        e <= 1 && self.oms[e].fire && self.prop[3 + e] > 0.0
    }

    pub fn oms_gimbal(&self, e: usize, axis: usize) -> f64 {
        if e <= 1 && axis <= 1 {
            self.oms[e].pos[axis]
        } else {
            0.0
        }
    }

    pub fn oms_on_seconds(&self, e: usize) -> f64 {
        if e <= 1 {
            self.oms[e].on_sec
        } else {
            0.0
        }
    }

    pub fn propellant(&self, module: usize) -> f64 {
        if module < NMOD {
            self.prop[module]
        } else {
            0.0
        }
    }

    pub fn set_propellant(&mut self, module: usize, kg: f64) {
        if module >= NMOD {
            return;
        }
        self.prop[module] = if kg > 0.0 { kg } else { 0.0 };
        self.mass_properties();
    }

    pub fn oms_load_kg(e: usize) -> f64 {
        if e <= 1 {
            OMS_LOAD_LB[e] * LB_KG
        } else {
            0.0
        }
    }

    pub fn oms_gauge_full_kg() -> f64 {
        OMS_GAUGE_FULL_LB * LB_KG
    }

    pub fn rcs_load_kg(k: usize) -> f64 {
        if k < 3 {
            RCS_LOAD_LB[k] * LB_KG
        } else {
            0.0
        }
    }

    pub fn rcs_gauge_pct0(k: usize) -> f64 {
        if k < 3 {
            RCS_GAUGE_PCT0[k]
        } else {
            0.0
        }
    }

    pub fn sensed_dv(&self) -> [f64; 3] {
        self.sensed_dv
    }

    pub fn jet_on_seconds(&self, k: usize) -> f64 {
        if k < VEHDYN_NJETS {
            self.on_sec[k]
        } else {
            0.0
        }
    }

    pub fn jet_name(k: usize) -> &'static str {
        if k < VEHDYN_NJETS {
            JETS[k].name
        } else {
            "?"
        }
    }

    pub fn jet_index(name: &str) -> i32 {
        for k in 0..VEHDYN_NJETS {
            if JETS[k].name == name {
                return k as i32;
            }
        }
        -1
    }

    pub fn set_attitude(&mut self, q: &[f64; 4], w: &[f64; 3]) {
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        if n > 0.0 {
            for i in 0..4 {
                self.st.q[i] = q[i] / n;
            }
        } else {
            self.st.q = [1.0, 0.0, 0.0, 0.0];
        }
        self.st.w = *w;
    }

    pub fn set_rv(&mut self, r: &[f64; 3], v: &[f64; 3]) {
        self.st.r = *r;
        self.st.v = *v;
    }

    /// The MEC events the flight software fires (mecmodel.c's answers,
    /// which vehdyn reads every step).  Arming and the three-word fire
    /// interlock are the model's; here the events simply fire at t.
    pub fn mec_fire(&mut self, e: usize, t: f64) {
        self.mec.fire(e, t);
    }

    pub fn mec_fired_at(&self, e: usize) -> f64 {
        self.mec.fired_at(e)
    }

    pub fn eiu(&mut self) -> &mut crate::eiu::Eiu {
        &mut self.eiu
    }

    pub fn pass_rnp(year: i32, day: i32) -> [[f64; 3]; 3] {
        // NOTES: vehdyn.c:3665 pass_rnp local PI verbatim (transcription risk).
        #[allow(clippy::approx_constant)]
        const PI: f64 = 3.14159265358979323846;
        let jday = day as f64 + (365.25 * (year as f64 + 4799.0)).trunc() - 31790.5;
        let ut1 = jday - 2459579.5;
        let et = ut1 + 63.18 / 86400.0;
        let at = et * PI * 1e-4;
        let (sa, ca) = at.sin_cos();
        let ss = sa * sa;
        let cc = 1.0 - ss;
        let (s2, c2) = (2.0 * ca * sa, cc - ss);
        let s3 = sa * (3.0 * cc - ss);
        let c3 = ca * (cc - 3.0 * ss);
        let x = 4.086914938e-5
            + 3.30570821156e-9 * et
            + 5.3101057542e-13 * et * et
            + 1.91701187619e-5 * ca
            + 6.84908162624e-6 * sa
            - 6.07687147621e-6 * c2
            - 5.08608200417e-6 * s2
            - 2.0912057236e-5 * c3
            - 3.61848835411e-5 * s3;
        let y = 7.00499683245e-3
            + 2.67922724381e-7 * et
            - 3.72836339327e-13 * et * et
            - 1.08609567896e-5 * ca
            - 1.23753947146e-5 * sa
            - 8.83842901467e-7 * c2
            + 6.05983470459e-6 * s2
            - 2.73258319638e-5 * c3
            + 1.48249685562e-5 * s3;
        let z = (1.72302078155 + 6.30038748669 * ut1 - 2.30211679566e-15 * ut1 * ut1) % (2.0 * PI);
        let (cx, sx) = x.sin_cos();
        let (cy, sy) = y.sin_cos();
        let (cz, sz) = z.sin_cos();
        [
            [cy * cz, cx * sz + sx * sy * cz, sx * sz - cx * sy * cz],
            [-cy * sz, cx * cz - sx * sy * sz, sx * cz + cx * sy * sz],
            [sy, -sx * cy, cx * cy],
        ]
    }

    /// vehdyn_set_gmt_zero (minus the restored-capture coast, which needs a
    /// restored capture; see NOTES.md).
    pub fn set_gmt_zero(&mut self, unix_at_zero: f64) {
        self.unix_zero = unix_at_zero;
        let whole = unix_at_zero.floor();
        let secs = whole as i64;
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        let (yy, mm, dd) = civil_from_days(days);
        let _ = (yy, mm);
        let yday = day_of_year(yy, mm, dd);
        let hh = rem / 3600;
        let mi = (rem % 3600) / 60;
        let sc = rem % 60;
        let z = (yday as i64 + 1) as f64 * 86400.0 + (hh as f64) * 3600.0 + (mi as f64) * 60.0 + sc as f64 + (unix_at_zero - whole);
        if (z - self.gmt_zero).abs() < 1e-3 {
            return;
        }
        self.gmt_zero = z;
        let (year, day) = match self.var("YAGPC_RNP").map(|s| s.to_string()) {
            Some(s) => {
                let mut it = s.split(',');
                let y = it.next().and_then(|t| parse_int_prefix(t)).unwrap_or(2000);
                let d = it.next().and_then(|t| parse_int_prefix(t)).unwrap_or(75);
                (y, d)
            }
            None => (2000, 75),
        };
        const PASS_EARTH_RATE: f64 = 0.729211514646e-4;
        let a = Self::pass_rnp(year, day);
        self.phys.set_earth(a, 0.0, day as f64 * 86400.0 - self.gmt_zero, PASS_EARTH_RATE);
    }

    pub fn gmt(&self, t: f64) -> f64 {
        if self.gmt_zero >= 0.0 {
            self.gmt_zero + t
        } else {
            -1.0
        }
    }

    pub fn unix(&self, t: f64) -> f64 {
        if self.unix_zero >= 0.0 {
            self.unix_zero + t
        } else {
            -1.0
        }
    }

    /// vehdyn_state_at: cubic-Hermite through the ring history.
    pub fn state_at(&self, t: f64) -> Option<([f64; 3], [f64; 3])> {
        if self.hist_count == 0 {
            return None;
        }
        let mut k = self.hist_head;
        let mut newer: i32 = -1;
        for n in 0..self.hist_count {
            if self.hist[k].t <= t {
                break;
            }
            newer = k as i32;
            k = (k + HIST_N - 1) % HIST_N;
            if n == self.hist_count - 1 {
                return None;
            }
        }
        if newer < 0 {
            if t - self.hist[k].t > 1e-9 {
                return None;
            }
            return Some((self.hist[k].r, self.hist[k].v));
        }
        let nk = newer as usize;
        let (t0, h) = (self.hist[k].t, self.hist[nk].t - self.hist[k].t);
        let s = (t - t0) / h;
        let s2 = s * s;
        let s3 = s2 * s;
        let (h00, h10, h01, h11) = (2.0 * s3 - 3.0 * s2 + 1.0, s3 - 2.0 * s2 + s, -2.0 * s3 + 3.0 * s2, s3 - s2);
        let (d00, d10, d01, d11) = (
            (6.0 * s2 - 6.0 * s) / h,
            3.0 * s2 - 4.0 * s + 1.0,
            (-6.0 * s2 + 6.0 * s) / h,
            3.0 * s2 - 2.0 * s,
        );
        let mut r = [0.0; 3];
        let mut v = [0.0; 3];
        for i in 0..3 {
            let (r0, v0) = (self.hist[k].r[i], self.hist[k].v[i]);
            let (r1, v1) = (self.hist[nk].r[i], self.hist[nk].v[i]);
            r[i] = h00 * r0 + h10 * h * v0 + h01 * r1 + h11 * h * v1;
            v[i] = d00 * r0 + d10 * v0 + d01 * r1 + d11 * v1;
        }
        Some((r, v))
    }

    pub fn state(&self) -> &PhysState {
        &self.st
    }

    pub fn budget(&self) -> (f64, f64, f64, f64) {
        (self.bud_thrust, self.bud_thrust_along, self.bud_drag, self.bud_grav)
    }
}

fn parse_int_prefix(s: &str) -> Option<i32> {
    let s = s.trim_start();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '+')).unwrap_or(s.len());
    s[..end].parse::<i32>().ok()
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn day_of_year(y: i64, m: u32, d: u32) -> u32 {
    const CUM: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    CUM[(m - 1) as usize] + d + if leap && m > 2 { 1 } else { 0 }
}