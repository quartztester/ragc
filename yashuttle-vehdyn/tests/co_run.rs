//! Co-run tests: yashuttle-vehdyn vs the stock-C oracle goldens
//! (tests/golden/*.out, regenerated with oracle/build.sh).  Every double is
//! compared as raw IEEE-754 bits printed in 16 hex digits, so a single
//! last-bit difference fails the byte compare.

use std::collections::BTreeMap;
use yashuttle_vehdyn::phys::PhysEnv;
use yashuttle_vehdyn::{Env, VehDyn};

fn d(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn line(tag: &str, vals: &[f64]) -> String {
    let mut s = String::from(tag);
    for v in vals {
        s.push(' ');
        s.push_str(&d(*v));
    }
    s.push('\n');
    s
}

fn pstate(v: &VehDyn, tag: &str) -> String {
    let s = v.state();
    let mut vals = vec![s.t];
    vals.extend_from_slice(&s.r);
    vals.extend_from_slice(&s.v);
    vals.extend_from_slice(&s.q);
    vals.extend_from_slice(&s.w);
    vals.push(s.mass);
    line(tag, &vals)
}

fn veh(env: &[(&str, &str)]) -> VehDyn {
    let vars: BTreeMap<String, String> =
        env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    VehDyn::with_env(Env { vars })
}

fn golden(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/golden/{name}.out",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("golden exists (oracle/build.sh)")
}

fn check(name: &str, out: &str) {
    let want = golden(name);
    if out != want {
        let mut shown = 0;
        for (i, (a, b)) in out.lines().zip(want.lines()).enumerate() {
            if a != b {
                eprintln!("line {}:\n rust: {a}\n  c:    {b}", i + 1);
                shown += 1;
                if shown == 3 {
                    break;
                }
            }
        }
        panic!(
            "{name}: rust {} lines vs golden {} lines",
            out.lines().count(),
            want.lines().count()
        );
    }
}

#[test]
fn co_run_coast() {
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    for k in 1..=30 {
        v.advance_us((k as f64) * 20e6);
        out.push_str(&pstate(&v, "S"));
    }
    check("coast", &out);
}

#[test]
fn co_run_jets() {
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    for k in 1..=60 {
        let t = k as f64 * 0.5;
        let mut ff = [0u16; 5];
        let mut fa = [0u16; 5];
        if t >= 10.0 && t < 11.0 {
            ff[1] |= 0x2000;
        }
        if t >= 20.0 && t < 21.0 {
            fa[3] |= 0x4000;
        }
        v.set_fire_words(&ff, &fa, t * 1e6);
        v.advance_us(t * 1e6);
        if k % 10 == 0 {
            out.push_str(&pstate(&v, "S"));
        }
    }
    let mut vals: Vec<f64> = v.state().r.to_vec();
    for m in 0..5 {
        vals.push(v.propellant(m));
    }
    vals.push(v.jet_on_seconds(VehDyn::jet_index("F1U") as usize));
    out.push_str(&line("T", &vals));
    let dv = v.sensed_dv();
    let mut vals = vec![v.jet_on_seconds(VehDyn::jet_index("L2U") as usize)];
    vals.extend_from_slice(&dv);
    out.push_str(&line("U", &vals));
    check("jets", &out);
}

#[test]
fn co_run_oms() {
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    for k in 1..=50 {
        let t = k as f64 * 0.5;
        let fire = t >= 5.0 && t < 8.0;
        v.set_oms(1, fire, true, 1.5, -2.0, t * 1e6);
        v.advance_us(t * 1e6);
        if k % 10 == 0 {
            out.push_str(&pstate(&v, "S"));
        }
    }
    let vals = vec![
        v.oms_gimbal(1, 0),
        v.oms_gimbal(1, 1),
        v.oms_on_seconds(1),
        if v.oms_burning(1) { 1.0 } else { 0.0 },
        v.propellant(3),
        v.propellant(4),
    ];
    out.push_str(&line("T", &vals));
    check("oms", &out);
}

#[test]
fn co_run_ascent() {
    if !cfg!(target_os = "linux") {
        // goldens are glibc IEEE-bit captures; other libms (e.g. the Windows
        // CRT) misround 1-5% of transcendental inputs by 1 ulp, which
        // compounds through the ascent integration. Bit-exact co-run is
        // asserted where the oracle lives: Linux CI.
        eprintln!("SKIP co_run_ascent: bit-exact glibc oracle (linux-only)");
        return;
    }
    let mut v = veh(&[("YAGPC_VEHDYN", "1"), ("YAGPC_VEHDYN_PAD", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    // SSME start, engine 3, 2, 1, 120 ms apart (test_eiumodel.c sequence)
    let tstart = [0.0, 0.24, 0.12, 0.0];
    for e in (1..=3).rev() {
        v.eiu().start_enable(e);
        v.eiu().start(e, tstart[e]);
    }
    // The MEC events fire when the stock word machine would have fired
    // them (SRM ignition 6.5, SRB separation 125.5); vehdyn only reads
    // mec_fired_at, so the word cadence itself is out of this tier.
    const SRM_IGN: usize = 1;
    const SRB_SEP: usize = 2;
    let step = 0.5;
    let tvc_on = [[2.0, 1.0], [2.0, 1.0], [2.0, -1.0], [0.5, 0.0], [0.5, 0.0]];
    let tvc_off = [[0.0, 0.0]; 5];
    for k in 1..=(460.0 / step) as i32 {
        let t = k as f64 * step;
        if t == 30.0 {
            v.set_tvc(&tvc_on);
        }
        if t == 100.0 {
            v.set_tvc(&tvc_off);
        }
        if t == 6.5 {
            v.mec_fire(SRM_IGN, t);
        }
        if t == 125.5 {
            v.mec_fire(SRB_SEP, t);
        }
        v.advance_us(t * 1e6);
        if k % 50 == 0 {
            out.push_str(&pstate(&v, "A"));
            let mut vals = vec![v.ascent_phase() as f64];
            let (lo2, lh2) = v.et_propellant().unwrap_or((0.0, 0.0));
            vals.push(lo2);
            vals.push(lh2);
            vals.push(v.srb_ignition_t());
            vals.push(v.srb_pc_psia());
            vals.extend_from_slice(&v.specific_force());
            match v.air_data() {
                Some((p, m, _, _, q)) => {
                    vals.push(p);
                    vals.push(m);
                    vals.push(q);
                }
                None => vals.extend_from_slice(&[-1.0, -1.0, -1.0]),
            }
            vals.push(v.propellant(0));
            vals.push(v.propellant(3));
            out.push_str(&line("B", &vals));
        }
    }
    check("ascent", &out);
}

#[test]
fn co_run_entry() {
    if !cfg!(target_os = "linux") {
        // bit-exact glibc oracle; see co_run_ascent for the libm-ulp reason
        eprintln!("SKIP co_run_entry: bit-exact glibc oracle (linux-only)");
        return;
    }
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    v.set_rv(&[6518137.0, 0.0, 0.0], &[-200.0, 7495.0, 40.0]);
    for k in 1..=400 {
        let t = k as f64;
        v.advance_us(t * 1e6);
        if k % 10 == 0 {
            out.push_str(&pstate(&v, "E"));
            let vals = match v.air_data() {
                Some((p, m, a, _, q)) => vec![p, m, a, q],
                None => vec![-1.0, -1.0, -1.0, -1.0],
            };
            out.push_str(&line("F", &vals));
        }
    }
    check("entry", &out);
}

/// The probe's fake ground provider: the surface 20 ft below the default plane.
fn land_prov(_: f64) -> f64 {
    8.3 - 20.0
}

#[test]
fn co_run_land() {
    if !cfg!(target_os = "linux") {
        // bit-exact glibc oracle; see co_run_ascent for the libm-ulp reason
        eprintln!("SKIP co_run_land: bit-exact glibc oracle (linux-only)");
        return;
    }
    // mirrors probe.c sc_land / test_vehdyn.c's runway block, then the probe
    // registers the fake ground provider (stock's vehdyn_set_ground_provider).
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    v.hardwired(0x8000); // ARM
    v.hardwired(0x4000); // DN
    v.advance_us(12e6);
    let pi = 3.14159265358979323846;
    let (lat, lon, aft): (f64, f64, f64) = (28.6 * pi / 180.0, -80.7 * pi / 180.0, 20925741.4698);
    let f = 1.0 / 298.3;
    let dd = (1.0 - f) * (1.0 - f);
    let (c, sn) = (lat.cos(), lat.sin());
    let nn = aft / (c * c + sn * sn * dd).sqrt();
    let hft = 8.3 + 18.4 + 1.5;
    let ref0 = [
        (nn + hft) * c * lon.cos() * 0.3048,
        (nn + hft) * c * lon.sin() * 0.3048,
        (dd * nn + hft) * sn * 0.3048,
    ];
    let pe = PhysEnv::new();
    let me = pe.inertial_to_earth(12.0);
    let pole = pe.earth_pole();
    let we = pe.earth_rate();
    let mut r = [0.0; 3];
    let mut iv = [0.0; 3];
    for i in 0..3 {
        r[i] = me[0][i] * ref0[0] + me[1][i] * ref0[1] + me[2][i] * ref0[2];
    }
    iv[0] = we * (pole[1] * r[2] - pole[2] * r[1]);
    iv[1] = we * (pole[2] * r[0] - pole[0] * r[2]);
    iv[2] = we * (pole[0] * r[1] - pole[1] * r[0]);
    v.set_rv(&r, &iv);
    let nf = [-sn * lon.cos(), -sn * lon.sin(), c];
    let ef = [-lon.sin(), lon.cos(), 0.0];
    let df = [-c * lon.cos(), -c * lon.sin(), -sn];
    let mut rm = [[0.0; 3]; 3];
    for i in 0..3 {
        rm[i][0] = me[0][i] * nf[0] + me[1][i] * nf[1] + me[2][i] * nf[2];
        rm[i][1] = me[0][i] * ef[0] + me[1][i] * ef[1] + me[2][i] * ef[2];
        rm[i][2] = me[0][i] * df[0] + me[1][i] * df[1] + me[2][i] * df[2];
    }
    let qw = 0.5 * (1.0 + rm[0][0] + rm[1][1] + rm[2][2]).sqrt();
    let q = [
        qw,
        (rm[2][1] - rm[1][2]) / (4.0 * qw),
        (rm[0][2] - rm[2][0]) / (4.0 * qw),
        (rm[1][0] - rm[0][1]) / (4.0 * qw),
    ];
    v.set_attitude(&q, &[0.0, 0.0, 0.0]);
    v.advance_us(12e6 + 4e6);
    out.push_str(&pstate(&v, "L"));
    let (pos, wow) = v.gear();
    let (wf, gs) = v.ground_state();
    out.push_str(&line(
        "M",
        &[pos, wow[0] as f64, wow[1] as f64, wow[2] as f64, wf, gs],
    ));
    v.set_ground_provider(Some(land_prov));
    v.advance_us(12e6 + 12e6);
    out.push_str(&pstate(&v, "L"));
    let (wf, gs) = v.ground_state();
    out.push_str(&line("N", &[wf, gs]));
    check("land", &out);
}

#[test]
fn co_run_geoid() {
    if !cfg!(target_os = "linux") {
        // bit-exact glibc oracle; see co_run_ascent for the libm-ulp reason
        eprintln!("SKIP co_run_geoid: bit-exact glibc oracle (linux-only)");
        return;
    }
    // probe.c sc_geoid: the atmosphere reads DELH ft lower than the ellipsoid.
    let mut v = veh(&[("YAGPC_VEHDYN", "1"), ("YAGPC_GEOID_DELH_FT", "1840.0")]);
    let mut out = String::new();
    v.advance_us(0.0);
    v.set_rv(&[6438137.0, 0.0, 0.0], &[-400.0, 1500.0, 0.0]);
    for k in 1..=40 {
        let t = k as f64;
        v.advance_us(t * 1e6);
        if k % 4 == 0 {
            out.push_str(&pstate(&v, "G"));
            let vals = match v.air_data() {
                Some((p, m, a, _, q)) => vec![p, m, a, q],
                None => vec![-1.0, -1.0, -1.0, -1.0],
            };
            out.push_str(&line("H", &vals));
        }
    }
    check("geoid", &out);
}

#[test]
fn co_run_taxi() {
    if !cfg!(target_os = "linux") {
        // bit-exact glibc oracle; see co_run_ascent for the libm-ulp reason
        eprintln!("SKIP co_run_taxi: bit-exact glibc oracle (linux-only)");
        return;
    }
    // probe.c sc_taxi: 60 m/s east over the EDW table ground (provider at
    // 2250 ft), gear down — the entry-aero ground-effect strip at real q.
    let mut v = veh(&[("YAGPC_VEHDYN", "1")]);
    let mut out = String::new();
    v.advance_us(0.0);
    v.hardwired(0x8000);
    v.hardwired(0x4000);
    v.advance_us(12e6);
    let (lat, lon, aft): (f64, f64, f64) = (0.609225, -2.049762, 20925741.4698);
    let f = 1.0 / 298.3;
    let dd = (1.0 - f) * (1.0 - f);
    let (c, sn) = (lat.cos(), lat.sin());
    let nn = aft / (c * c + sn * sn * dd).sqrt();
    let hft = 2250.0 + 18.4 + 1.5;
    let ref0 = [
        (nn + hft) * c * lon.cos() * 0.3048,
        (nn + hft) * c * lon.sin() * 0.3048,
        (dd * nn + hft) * sn * 0.3048,
    ];
    let pe = PhysEnv::new();
    let me = pe.inertial_to_earth(12.0);
    let pole = pe.earth_pole();
    let we = pe.earth_rate();
    let mut r = [0.0; 3];
    let mut iv = [0.0; 3];
    for i in 0..3 {
        r[i] = me[0][i] * ref0[0] + me[1][i] * ref0[1] + me[2][i] * ref0[2];
    }
    let ef = [-lon.sin(), lon.cos(), 0.0];
    let wxr = [
        pole[1] * r[2] - pole[2] * r[1],
        pole[2] * r[0] - pole[0] * r[2],
        pole[0] * r[1] - pole[1] * r[0],
    ];
    let mut east_i = [0.0; 3];
    for i in 0..3 {
        east_i[i] = me[0][i] * ef[0] + me[1][i] * ef[1] + me[2][i] * ef[2];
    }
    for i in 0..3 {
        iv[i] = we * wxr[i] + 60.0 * east_i[i];
    }
    v.set_rv(&r, &iv);
    let nf = [-sn * lon.cos(), -sn * lon.sin(), c];
    let df = [-c * lon.cos(), -c * lon.sin(), -sn];
    let mut rm = [[0.0; 3]; 3];
    for i in 0..3 {
        rm[i][0] = me[0][i] * ef[0] + me[1][i] * ef[1] + me[2][i] * ef[2];
        rm[i][1] = -(me[0][i] * nf[0] + me[1][i] * nf[1] + me[2][i] * nf[2]);
        rm[i][2] = -(me[0][i] * df[0] + me[1][i] * df[1] + me[2][i] * df[2]);
    }
    let qw = 0.5 * (1.0 + rm[0][0] + rm[1][1] + rm[2][2]).sqrt();
    let q = [
        qw,
        (rm[2][1] - rm[1][2]) / (4.0 * qw),
        (rm[0][2] - rm[2][0]) / (4.0 * qw),
        (rm[1][0] - rm[0][1]) / (4.0 * qw),
    ];
    v.set_attitude(&q, &[0.0, 0.0, 0.0]);
    v.set_ground_provider(Some(taxi_ground));
    for k in 1..=120 {
        v.advance_us((12.0 + 0.1 * k as f64) * 1e6);
        if k % 20 == 0 {
            out.push_str(&pstate(&v, "T"));
            let (pos, wow) = v.gear();
            let (wf, gs) = v.ground_state();
            out.push_str(&line(
                "U",
                &[pos, wow[0] as f64, wow[1] as f64, wow[2] as f64, wf, gs],
            ));
        }
    }
    check("taxi", &out);
}

fn taxi_ground(_: f64) -> f64 {
    2250.0
}
