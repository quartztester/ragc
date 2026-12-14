//! Private port of the yaGPC2 truth-physics module (src/physics.c/h, stock
//! sibling tier).  vehdyn.c is built on phys_step's rigid-body RK4, the
//! EGM96 4x4 gravity, the turning-Earth drag and the Earth orientation, so
//! the tier cannot be ported without it; the logic here is the stock C
//! translated expression-for-expression for bit-identical doubles.

pub const PHYS_MU_EARTH: f64 = 3.986004418e14; // m^3/s^2, EGM96/WGS84
pub const PHYS_GRAV_NMAX: usize = 4;
const PHYS_RE_GRAV: f64 = 6378136.3; // m, EGM96 reference radius
const PHYS_OMEGA_EARTH: f64 = 7.2921158553e-5; // rad/s, sidereal

#[derive(Clone, Copy)]
pub struct PhysState {
    pub t: f64,
    pub r: [f64; 3],
    pub v: [f64; 3],
    pub q: [f64; 4],
    pub w: [f64; 3],
    pub mass: f64,
    pub I: [[f64; 3]; 3],
}

impl Default for PhysState {
    fn default() -> Self {
        PhysState { t: 0.0, r: [0.0; 3], v: [0.0; 3], q: [0.0; 4], w: [0.0; 3], mass: 0.0, I: [[0.0; 3]; 3] }
    }
}

const CBAR: [[f64; 5]; 5] = [
    [1.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0],
    [-4.84165371736e-4, -1.86987635955e-10, 2.43914352398e-6, 0.0, 0.0],
    [9.57254173792e-7, 2.02998882184e-6, 9.04627768605e-7, 7.21072657057e-7, 0.0],
    [5.39873863789e-7, -5.36321616971e-7, 3.50694105785e-7, 9.90771803829e-7, -1.88560802735e-7],
];
const SBAR: [[f64; 5]; 5] = [
    [0.0; 5],
    [0.0; 5],
    [0.0, 1.19528012031e-9, -1.40016683654e-6, 0.0, 0.0],
    [0.0, 2.48513158716e-7, -6.19025944205e-7, 1.41435626958e-6, 0.0],
    [0.0, -4.73440265853e-7, 6.62671572540e-7, -2.00928369177e-7, 3.08853169333e-7],
];

pub struct PhysEnv {
    c: [[f64; 5]; 5], // unnormalised
    s: [[f64; 5]; 5],
    n: usize,
    m: usize,
    p: [[f64; 3]; 3], // M50 -> equator of date
    theta0: f64,
    t0: f64,
    rate: f64,
    cd: f64,
    area: [f64; 3],
}

impl PhysEnv {
    pub fn new() -> Self {
        let mut e = PhysEnv {
            c: [[0.0; 5]; 5],
            s: [[0.0; 5]; 5],
            n: PHYS_GRAV_NMAX,
            m: PHYS_GRAV_NMAX,
            p: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            theta0: 0.0,
            t0: 0.0,
            rate: PHYS_OMEGA_EARTH,
            cd: 2.2,
            area: [40.0, 220.0, 360.0],
        };
        for n in 0..=PHYS_GRAV_NMAX {
            for m in 0..=n {
                // Cbar = C / N, N = sqrt((n+m)! / ((2 - d0m)(2n+1)(n-m)!))
                let mut f = if m == 0 { 1.0 } else { 2.0 } * (2 * n + 1) as f64;
                let mut k = n as i64 - m as i64 + 1;
                while k <= n as i64 + m as i64 {
                    f /= k as f64;
                    k += 1;
                }
                e.c[n][m] = CBAR[n][m] * f.sqrt();
                e.s[n][m] = SBAR[n][m] * f.sqrt();
            }
        }
        e
    }

    pub fn set_drag(&mut self, cd: f64, ax: f64, ay: f64, az: f64) {
        self.cd = cd;
        self.area[0] = ax;
        self.area[1] = ay;
        self.area[2] = az;
    }

    pub fn set_earth(&mut self, p: [[f64; 3]; 3], theta0: f64, t0: f64, rate: f64) {
        self.p = p;
        self.theta0 = theta0;
        self.t0 = t0;
        self.rate = if rate > 0.0 { rate } else { PHYS_OMEGA_EARTH };
    }

    pub fn earth_angle(&self, t: f64) -> f64 {
        self.theta0 + self.rate * (t - self.t0)
    }
    pub fn earth_rate(&self) -> f64 {
        self.rate
    }
    pub fn earth_pole(&self) -> [f64; 3] {
        [self.p[2][0], self.p[2][1], self.p[2][2]]
    }
    pub fn inertial_to_earth(&self, t: f64) -> [[f64; 3]; 3] {
        let th = self.earth_angle(t);
        let (c, s) = (th.cos(), th.sin());
        let mut m = [[0.0; 3]; 3];
        for j in 0..3 {
            m[0][j] = c * self.p[0][j] + s * self.p[1][j];
            m[1][j] = -s * self.p[0][j] + c * self.p[1][j];
            m[2][j] = self.p[2][j];
        }
        m
    }

    /// Gravitational acceleration at inertial r and time t (phys_gravity).
    pub fn gravity(&self, t: f64, r: &[f64; 3], a: &mut [f64; 3]) {
        let rr = dot(r, r).sqrt();
        if rr <= 0.0 {
            *a = [0.0; 3];
            return;
        }
        if self.n < 2 {
            // a point mass: the closed form
            let g = -PHYS_MU_EARTH / (rr * rr * rr);
            for i in 0..3 {
                a[i] = g * r[i];
            }
            return;
        }
        let m = self.inertial_to_earth(t);
        let x = matvec(&m, r);
        let (v, w) = harmonics(&x, self.n);
        let (mut ax, mut ay, mut az) = (0.0, 0.0, 0.0);
        for mm in 0..=self.m {
            for n in mm..=self.n {
                let (c, s) = (self.c[n][mm], self.s[n][mm]);
                if mm == 0 {
                    ax -= c * v[n + 1][1];
                    ay -= c * w[n + 1][1];
                    az -= (n + 1) as f64 * c * v[n + 1][0];
                } else {
                    let fac = 0.5 * (n - mm + 1) as f64 * (n - mm + 2) as f64;
                    ax += 0.5 * (-c * v[n + 1][mm + 1] - s * w[n + 1][mm + 1])
                        + fac * (c * v[n + 1][mm - 1] + s * w[n + 1][mm - 1]);
                    ay += 0.5 * (-c * w[n + 1][mm + 1] + s * v[n + 1][mm + 1])
                        + fac * (-c * w[n + 1][mm - 1] + s * v[n + 1][mm - 1]);
                    az += (n - mm + 1) as f64 * (-c * v[n + 1][mm] - s * w[n + 1][mm]);
                }
            }
        }
        let k = PHYS_MU_EARTH / (PHYS_RE_GRAV * PHYS_RE_GRAV);
        let ae = [k * ax, k * ay, k * az];
        for i in 0..3 {
            // back to inertial: M transposed
            a[i] = m[0][i] * ae[0] + m[1][i] * ae[1] + m[2][i] * ae[2];
        }
    }

    /// Vallado table 8-4 exponential atmosphere (phys_air_density).
    pub fn air_density(alt_m: f64) -> f64 {
        const ATMOS: [[f64; 3]; 28] = [
            [0.0, 1.225, 7.249],
            [25.0, 3.899e-2, 6.349],
            [30.0, 1.774e-2, 6.682],
            [40.0, 3.972e-3, 7.554],
            [50.0, 1.057e-3, 8.382],
            [60.0, 3.206e-4, 7.714],
            [70.0, 8.770e-5, 6.549],
            [80.0, 1.905e-5, 5.799],
            [90.0, 3.396e-6, 5.382],
            [100.0, 5.297e-7, 5.877],
            [110.0, 9.661e-8, 7.263],
            [120.0, 2.438e-8, 9.473],
            [130.0, 8.484e-9, 12.636],
            [140.0, 3.845e-9, 16.149],
            [150.0, 2.070e-9, 22.523],
            [180.0, 5.464e-10, 29.740],
            [200.0, 2.789e-10, 37.105],
            [250.0, 7.248e-11, 45.546],
            [300.0, 2.418e-11, 53.628],
            [350.0, 9.518e-12, 53.298],
            [400.0, 3.725e-12, 58.515],
            [450.0, 1.585e-12, 60.828],
            [500.0, 6.967e-13, 63.822],
            [600.0, 1.454e-13, 71.835],
            [700.0, 3.614e-14, 88.667],
            [800.0, 1.170e-14, 124.64],
            [900.0, 5.245e-15, 181.05],
            [1000.0, 3.019e-15, 268.00],
        ];
        let mut h = alt_m / 1000.0;
        if h < 0.0 {
            h = 0.0;
        }
        let mut k = ATMOS.len() - 1;
        while k > 0 && h < ATMOS[k][0] {
            k -= 1;
        }
        ATMOS[k][1] * (-(h - ATMOS[k][0]) / ATMOS[k][2]).exp()
    }

    /// Height above the WGS-84 ellipsoid, first order in the flattening.
    fn altitude(&self, t: f64, r: &[f64; 3]) -> f64 {
        let m = self.inertial_to_earth(t);
        let x = matvec(&m, r);
        let rr = dot(&x, &x).sqrt();
        let sl = x[2] / rr;
        rr - 6378137.0 * (1.0 - (1.0 / 298.257223563) * sl * sl)
    }

    /// Drag acceleration, inertial (physics.c drag()).
    pub fn drag(&self, s: &PhysState, t: f64, r: &[f64; 3], v: &[f64; 3], q: &[f64; 4], a: &mut [f64; 3]) {
        *a = [0.0; 3];
        if self.cd <= 0.0 || s.mass <= 0.0 {
            return;
        }
        let rho = Self::air_density(self.altitude(t, r));
        if rho < 1e-18 {
            return;
        }
        // the air turns with the Earth, about the pole of date
        let pole = self.earth_pole();
        let mut wxr = [0.0; 3];
        cross(&pole, r, &mut wxr);
        let mut vr = [0.0; 3];
        for i in 0..3 {
            vr[i] = v[i] - self.rate * wxr[i];
        }
        let sp = dot(&vr, &vr).sqrt();
        if sp <= 0.0 {
            return;
        }
        let qc = [q[0], -q[1], -q[2], -q[3]];
        let vb = qrot(&qc, &vr); // the wind's direction in the body
        let areav = (self.area[0] * vb[0].abs() + self.area[1] * vb[1].abs() + self.area[2] * vb[2].abs()) / sp;
        let k = -0.5 * rho * self.cd * areav * sp / s.mass;
        for i in 0..3 {
            a[i] = k * vr[i];
        }
    }

    /// The 13-element derivative (physics.c deriv()).
    fn deriv(
        &self,
        s: &PhysState,
        t: f64,
        r: &[f64; 3],
        v: &[f64; 3],
        q: &[f64; 4],
        w: &[f64; 3],
        f: Option<&[f64; 3]>,
        tau: Option<&[f64; 3]>,
    ) -> Deriv {
        let mut d = Deriv::default();
        let mut g = [0.0; 3];
        let mut ad = [0.0; 3];
        self.gravity(t, r, &mut g);
        self.drag(s, t, r, v, q, &mut ad);
        let mut fi = [0.0; 3];
        if let Some(fb) = f {
            if s.mass > 0.0 {
                fi = qrot(q, fb);
                for i in 0..3 {
                    fi[i] /= s.mass;
                }
            }
        }
        for i in 0..3 {
            d.r[i] = v[i];
            d.v[i] = g[i] + ad[i] + fi[i];
        }
        d.q[0] = 0.5 * (-q[1] * w[0] - q[2] * w[1] - q[3] * w[2]);
        d.q[1] = 0.5 * (q[0] * w[0] + q[2] * w[2] - q[3] * w[1]);
        d.q[2] = 0.5 * (q[0] * w[1] + q[3] * w[0] - q[1] * w[2]);
        d.q[3] = 0.5 * (q[0] * w[2] + q[1] * w[1] - q[2] * w[0]);
        let mut iw = [0.0; 3];
        let mut wxiw = [0.0; 3];
        let mut rhs = [0.0; 3];
        iw = matvec(&s.I, w);
        cross(w, &iw, &mut wxiw);
        for i in 0..3 {
            rhs[i] = tau.map_or(0.0, |t0| t0[i]) - wxiw[i];
        }
        d.w = solve3(&s.I, &rhs);
        d
    }

    /// phys_step: fixed-step RK4 under constant applied force/torque.
    pub fn step(&self, s: &mut PhysState, dt: f64, f_body: Option<&[f64; 3]>, t_body: Option<&[f64; 3]>) {
        let mut k = [Deriv::default(); 4];
        let cc = [0.0f64, 0.5, 0.5, 1.0];
        for n in 0..4 {
            let mut r = [0.0; 3];
            let mut v = [0.0; 3];
            let mut w = [0.0; 3];
            let mut q = [0.0; 4];
            for i in 0..3 {
                let h = if n == 0 { 0.0 } else { cc[n] * dt };
                r[i] = s.r[i] + if n != 0 { h * k[n - 1].r[i] } else { 0.0 };
                v[i] = s.v[i] + if n != 0 { h * k[n - 1].v[i] } else { 0.0 };
                w[i] = s.w[i] + if n != 0 { h * k[n - 1].w[i] } else { 0.0 };
            }
            for i in 0..4 {
                q[i] = s.q[i] + if n != 0 { cc[n] * dt * k[n - 1].q[i] } else { 0.0 };
            }
            k[n] = self.deriv(s, s.t + cc[n] * dt, &r, &v, &q, &w, f_body, t_body);
        }
        for i in 0..3 {
            s.r[i] += dt / 6.0 * (k[0].r[i] + 2.0 * k[1].r[i] + 2.0 * k[2].r[i] + k[3].r[i]);
            s.v[i] += dt / 6.0 * (k[0].v[i] + 2.0 * k[1].v[i] + 2.0 * k[2].v[i] + k[3].v[i]);
            s.w[i] += dt / 6.0 * (k[0].w[i] + 2.0 * k[1].w[i] + 2.0 * k[2].w[i] + k[3].w[i]);
        }
        let mut qn = 0.0;
        for i in 0..4 {
            s.q[i] += dt / 6.0 * (k[0].q[i] + 2.0 * k[1].q[i] + 2.0 * k[2].q[i] + k[3].q[i]);
            qn += s.q[i] * s.q[i];
        }
        qn = qn.sqrt(); // keep it a rotation
        if qn > 0.0 {
            for i in 0..4 {
                s.q[i] /= qn;
            }
        }
        s.t += dt;
    }

    /// phys_advance_to: steps of at most maxDt with constant loads.
    pub fn advance_to(&self, s: &mut PhysState, t: f64, max_dt: f64, f_body: Option<&[f64; 3]>, t_body: Option<&[f64; 3]>) {
        let mut max_dt = max_dt;
        if max_dt <= 0.0 {
            max_dt = 0.01;
        }
        while s.t < t {
            let mut dt = t - s.t;
            if dt > max_dt {
                dt = max_dt;
            }
            if dt < 1e-12 {
                s.t = t;
                break;
            }
            self.step(s, dt, f_body, t_body);
        }
    }

    /// phys_init_circular
    pub fn init_circular(s: &mut PhysState, re: f64, alt: f64, incl: f64, raan: f64, arglat: f64, t: f64) {
        let a = re + alt;
        let vc = (PHYS_MU_EARTH / a).sqrt();
        let (cu, su) = (arglat.cos(), arglat.sin());
        let (ci, si) = (incl.cos(), incl.sin());
        let (co, so) = (raan.cos(), raan.sin());
        let rp = [co * cu - so * su * ci, so * cu + co * su * ci, su * si];
        let vp = [-co * su - so * cu * ci, -so * su + co * cu * ci, cu * si];
        for i in 0..3 {
            s.r[i] = a * rp[i];
            s.v[i] = vc * vp[i];
        }
        s.q = [1.0, 0.0, 0.0, 0.0];
        s.w = [0.0; 3];
        s.t = t;
    }

    /// phys_init_elements
    pub fn init_elements(s: &mut PhysState, re: f64, ha: f64, hp: f64, incl: f64, raan: f64, argp: f64, nu: f64, t: f64) {
        let mut ra = re + ha;
        let mut rp = re + hp;
        if ra < rp {
            std::mem::swap(&mut ra, &mut rp);
        }
        let a = 0.5 * (ra + rp);
        let e = (ra - rp) / (ra + rp);
        let p = a * (1.0 - e * e);
        let mu = PHYS_MU_EARTH;
        let r = p / (1.0 + e * nu.cos());
        let xp = r * nu.cos();
        let yp = r * nu.sin();
        let vxp = -(mu / p).sqrt() * nu.sin();
        let vyp = (mu / p).sqrt() * (e + nu.cos());
        let (co, so) = (raan.cos(), raan.sin());
        let (ci, si) = (incl.cos(), incl.sin());
        let (cw, sw) = (argp.cos(), argp.sin());
        let pv = [co * cw - so * sw * ci, so * cw + co * sw * ci, sw * si];
        let qv = [-co * sw - so * cw * ci, -so * sw + co * cw * ci, cw * si];
        for i in 0..3 {
            s.r[i] = xp * pv[i] + yp * qv[i];
            s.v[i] = vxp * pv[i] + vyp * qv[i];
        }
        s.q = [1.0, 0.0, 0.0, 0.0];
        s.w = [0.0; 3];
        s.t = t;
    }

    /// phys_body_to_inertial
    /// phys_drag_accel: the cannonball drag of the state, inertial.
    pub fn drag_accel(&self, s: &PhysState, a: &mut [f64; 3]) {
        self.drag(s, s.t, &s.r, &s.v, &s.q, a);
    }

    pub fn body_to_inertial(s: &PhysState, b: &[f64; 3]) -> [f64; 3] {
        qrot(&s.q, b)
    }
}

#[derive(Clone, Copy, Default)]
struct Deriv {
    r: [f64; 3],
    v: [f64; 3],
    q: [f64; 4],
    w: [f64; 3],
}

pub fn cross(a: &[f64; 3], b: &[f64; 3], o: &mut [f64; 3]) {
    o[0] = a[1] * b[2] - a[2] * b[1];
    o[1] = a[2] * b[0] - a[0] * b[2];
    o[2] = a[0] * b[1] - a[1] * b[0];
}

pub fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn matvec(m: &[[f64; 3]; 3], v: &[f64; 3]) -> [f64; 3] {
    let mut o = [0.0; 3];
    for i in 0..3 {
        o[i] = m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2];
    }
    o
}

/// Solve I x = b by Cramer's rule (physics.c solve3).
fn solve3(m: &[[f64; 3]; 3], b: &[f64; 3]) -> [f64; 3] {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if det == 0.0 {
        return [0.0; 3];
    }
    let mut x = [0.0; 3];
    for c in 0..3 {
        let mut t = *m;
        for r in 0..3 {
            t[r][c] = b[r];
        }
        x[c] = (t[0][0] * (t[1][1] * t[2][2] - t[1][2] * t[2][1])
            - t[0][1] * (t[1][0] * t[2][2] - t[1][2] * t[2][0])
            + t[0][2] * (t[1][0] * t[2][1] - t[1][1] * t[2][0]))
            / det;
    }
    x
}

/// q * v * q^-1 for a unit quaternion q = [w x y z].
pub fn qrot(q: &[f64; 4], v: &[f64; 3]) -> [f64; 3] {
    let u = [q[1], q[2], q[3]];
    let mut t = [0.0; 3];
    cross(&u, v, &mut t);
    for i in 0..3 {
        t[i] *= 2.0;
    }
    let mut c = [0.0; 3];
    cross(&u, &t, &mut c);
    let mut o = [0.0; 3];
    for i in 0..3 {
        o[i] = v[i] + q[0] * t[i] + c[i];
    }
    o
}

/// V and W, the solid harmonics, to degree nmax+1 (physics.c harmonics).
fn harmonics(x: &[f64; 3], nmax: usize) -> ([[f64; 6]; 6], [[f64; 6]; 6]) {
    const VW_N: usize = 6; // PHYS_GRAV_NMAX + 2
    let mut v = [[0.0f64; 6]; 6];
    let mut w = [[0.0f64; 6]; 6];
    let r2 = dot(x, x);
    let r = PHYS_RE_GRAV;
    let x0 = r * x[0] / r2;
    let y0 = r * x[1] / r2;
    let z0 = r * x[2] / r2;
    let rho = r * r / r2;
    v[0][0] = r / r2.sqrt();
    w[0][0] = 0.0;
    v[1][0] = z0 * v[0][0];
    w[1][0] = 0.0;
    let mut n = 2usize;
    while n <= nmax + 1 {
        v[n][0] = ((2 * n - 1) as f64 * z0 * v[n - 1][0] - (n - 1) as f64 * rho * v[n - 2][0]) / n as f64;
        w[n][0] = 0.0;
        n += 1;
    }
    let mut m = 1usize;
    while m <= nmax + 1 {
        v[m][m] = (2 * m - 1) as f64 * (x0 * v[m - 1][m - 1] - y0 * w[m - 1][m - 1]);
        w[m][m] = (2 * m - 1) as f64 * (x0 * w[m - 1][m - 1] + y0 * v[m - 1][m - 1]);
        if m <= nmax {
            v[m + 1][m] = (2 * m + 1) as f64 * z0 * v[m][m];
            w[m + 1][m] = (2 * m + 1) as f64 * z0 * w[m][m];
        }
        let mut n = m + 2;
        while n <= nmax + 1 {
            v[n][m] = ((2 * n - 1) as f64 * z0 * v[n - 1][m] - (n + m - 1) as f64 * rho * v[n - 2][m])
                / (n - m) as f64;
            w[n][m] = ((2 * n - 1) as f64 * z0 * w[n - 1][m] - (n + m - 1) as f64 * rho * w[n - 2][m])
                / (n - m) as f64;
            n += 1;
        }
        m += 1;
    }
    let _ = VW_N;
    (v, w)
}
