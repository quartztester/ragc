//! The vehicle seam: what the stock sensors ask `vehdyn.h` for, as data.
//!
//! The stock modules call `vehdyn_enabled/state/target/target_count/unix/
//! navbase_ef/air_data/cg_offset`.  This tier owns no dynamics — the oracle
//! links the stock sensors against `oracle/vehstub.c`, whose setters the
//! scenario scripts drive; this struct is the same seam, filled by the test
//! driver.  `navbase_ef` mirrors the stub: nav-base place = state r/v, C =
//! qmat(q) (M50 standing in for Earth-fixed; only the stub's own convention,
//! the stock sensors just consume the triple).

/// The truth state the sensors read (physics.h PhysState, the used fields).
#[derive(Clone, Debug)]
pub struct PhysState {
    pub t: f64,          // s, the vehicle's simulated time
    pub r: [f64; 3],     // m, inertial
    pub v: [f64; 3],     // m/s, inertial
    pub q: [f64; 4],     // body -> inertial [w x y z]
    pub w: [f64; 3],     // rad/s, body
}

/// One rendezvous target (vehdyn_target's out-arguments).
#[derive(Clone, Debug)]
pub struct Target {
    pub norad: i32,
    pub r: [f64; 3],
    pub v: [f64; 3],
    pub q: [f64; 4],
}

#[derive(Clone, Debug)]
pub struct Vehicle {
    pub enabled: bool,
    pub state: PhysState,
    pub targets: Vec<Target>,
    pub gmt0: f64,        // vehdyn_unix(t) = gmt0 + t when > 0, else 0
    pub air_psf: f64,     // vehdyn_air_data's pressure/rate, mach
    pub air_mach: f64,
    pub cg: [f64; 3],     // vehdyn_cg_offset, body m
}

impl Default for Vehicle {
    fn default() -> Self {
        Vehicle {
            enabled: false,
            state: PhysState { t: 0.0, r: [0.0; 3], v: [0.0; 3], q: [1.0, 0.0, 0.0, 0.0], w: [0.0; 3] },
            targets: Vec::new(),
            gmt0: 0.0,
            air_psf: 0.0,
            air_mach: 0.0,
            cg: [0.0; 3],
        }
    }
}

impl Vehicle {
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn state(&self) -> &PhysState {
        &self.state
    }
    pub fn target_count(&self) -> usize {
        self.targets.len()
    }
    pub fn target(&self, k: usize) -> Option<&Target> {
        self.targets.get(k)
    }
    pub fn unix(&self, t: f64) -> f64 {
        if self.gmt0 > 0.0 { self.gmt0 + t } else { 0.0 }
    }
    pub fn air_data(&self) -> (f64, f64) {
        (self.air_psf, self.air_mach)
    }
    pub fn cg_offset(&self) -> [f64; 3] {
        self.cg
    }
    /// vehdyn_navbase_ef: place m, velocity m/s, Cbe body->EF (stub: qmat).
    pub fn navbase_ef(&self) -> ([f64; 3], [f64; 3], [[f64; 3]; 3]) {
        (self.state.r, self.state.v, qmat(&self.state.q))
    }
}

/// body -> inertial from the unit quaternion, digit-for-digit with the stock qmat.
pub fn qmat(q: &[f64; 4]) -> [[f64; 3]; 3] {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}
