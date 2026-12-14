//! Verbatim port of `TimeStep.c` (RK2/RK4 integrator + N-body rates).
//!
//! `ts_t` in stock is `double`; all float ops keep the stock expression
//! order (associativity matters for bit-exactness).

/// `Ephemeris.h` gravitational constant.
pub const G: f64 = 6.67259E-11;

pub struct Tss {
    pub num_bodies: usize,
    pub dim: usize, // = 7 * num_bodies
    // Dummy arrays (Rate, TempV, k1..k4); stock calloc's Dim doubles each.
    pub rate: Vec<f64>,
    pub temp_v: Vec<f64>,
    pub k1: Vec<f64>,
    pub k2: Vec<f64>,
    pub k3: Vec<f64>,
    pub k4: Vec<f64>,
    // Stock `Thrust` is NULL in the yaUniverse driver's test paths; kept as
    // Option so the (dead there) thrust branch translates verbatim.
    pub thrust: Option<Vec<f64>>,
}

/// `TsAlloc`.
pub fn ts_alloc(num_bodies: usize) -> Tss {
    let dim = 7 * num_bodies;
    Tss {
        num_bodies,
        dim,
        rate: vec![0.0; dim],
        temp_v: vec![0.0; dim],
        k1: vec![0.0; dim],
        k2: vec![0.0; dim],
        k3: vec![0.0; dim],
        k4: vec![0.0; dim],
        thrust: None,
    }
}

/// `GravAndThrust`: `vector` packs 7 doubles per body
/// (x, y, z, vx, vy, vz, gm); thrust entries 3..5 are force (N), entry 6 is
/// dM/dt; masses are stored as GM, hence the `/ gmi` with explicit `G`.
/// Called with disjoint field borrows of `Tss` from `ts_step`.
pub fn grav_and_thrust(
    num_bodies: usize,
    thrust: Option<&[f64]>,
    vector: &[f64],
    rate: &mut [f64],
) {
    // First, initialize Rate in a reasonable way.
    for i in 0..num_bodies {
        let b = 7 * i;
        rate[b] = vector[b + 3]; // rate of change of x
        rate[b + 1] = vector[b + 4];
        rate[b + 2] = vector[b + 5];
        rate[b + 3] = 0.0; // accelerations, computed below
        rate[b + 4] = 0.0;
        rate[b + 5] = 0.0;
        rate[b + 6] = 0.0; // change of mass, usually 0
    }

    // Gravitational attraction, pairwise, action = -reaction.
    for i in 1..num_bodies {
        let bi = 7 * i;
        for j in 0..i {
            let bj = 7 * j;
            let dx = vector[bi] - vector[bj];
            let dy = vector[bi + 1] - vector[bj + 1];
            let dz = vector[bi + 2] - vector[bj + 2];
            let r = (dx * dx + dy * dy + dz * dz).sqrt();
            let a = 1.0 / (r * r * r);
            let gmj = vector[bj + 6];
            let gmi = vector[bi + 6];
            rate[bi + 3] -= a * gmj * dx;
            rate[bj + 3] += a * gmi * dx;
            rate[bi + 4] -= a * gmj * dy;
            rate[bj + 4] += a * gmi * dy;
            rate[bi + 5] -= a * gmj * dz;
            rate[bj + 5] += a * gmi * dz;
        }
    }

    // Now compute thrust.
    if let Some(thrust) = thrust {
        for i in 0..num_bodies {
            let b = 7 * i;
            rate[b + 3] += thrust[b + 3] * G / vector[b + 6];
            rate[b + 4] += thrust[b + 4] * G / vector[b + 6];
            rate[b + 5] += thrust[b + 5] * G / vector[b + 6];
            rate[b + 6] = thrust[b + 6];
        }
    }
}

/// `TsStep`: naive 4th- or 2nd-order Runge-Kutta, integrating `vector`
/// in place from `start_time` to `start_time + h`.
/// `runge_kutta_order` is the stock global `RungeKuttaOrder` (2 or 4).
pub fn ts_step(
    st: &mut Tss,
    h: f64,
    start_time: f64,
    vector: &mut [f64],
    runge_kutta_order: i32,
) {
    let n = st.dim;
    if runge_kutta_order == 4 {
        // Compute k1.
        grav_and_thrust(st.num_bodies, st.thrust.as_deref(), vector, &mut st.rate);
        for i in 0..n {
            st.k1[i] = h * st.rate[i];
        }

        // Compute k2.
        for i in 0..n {
            st.temp_v[i] = vector[i] + st.k1[i] / 2.0;
        }
        grav_and_thrust(
            st.num_bodies,
            st.thrust.as_deref(),
            &st.temp_v,
            &mut st.rate,
        );
        for i in 0..n {
            st.k2[i] = h * st.rate[i];
        }

        // Compute k3.
        for i in 0..n {
            st.temp_v[i] = vector[i] + st.k2[i] / 2.0;
        }
        grav_and_thrust(
            st.num_bodies,
            st.thrust.as_deref(),
            &st.temp_v,
            &mut st.rate,
        );
        for i in 0..n {
            st.k3[i] = h * st.rate[i];
        }

        // Compute k4.
        for i in 0..n {
            st.temp_v[i] = vector[i] + st.k3[i];
        }
        grav_and_thrust(
            st.num_bodies,
            st.thrust.as_deref(),
            &st.temp_v,
            &mut st.rate,
        );
        for i in 0..n {
            st.k4[i] = h * st.rate[i];
        }

        // Estimate the output.
        for i in 0..n {
            vector[i] += (st.k1[i] + st.k4[i]) / 6.0 + (st.k2[i] + st.k3[i]) / 3.0;
        }
    } else if runge_kutta_order == 2 {
        // Compute k1.
        grav_and_thrust(st.num_bodies, st.thrust.as_deref(), vector, &mut st.rate);
        for i in 0..n {
            st.k1[i] = h * st.rate[i];
        }

        // Compute k2.
        for i in 0..n {
            st.temp_v[i] = vector[i] + st.k1[i] / 2.0;
        }
        grav_and_thrust(
            st.num_bodies,
            st.thrust.as_deref(),
            &st.temp_v,
            &mut st.rate,
        );
        for i in 0..n {
            st.k2[i] = h * st.rate[i];
        }

        // Estimate the output.
        for i in 0..n {
            vector[i] += st.k2[i];
        }
    }
}
