//! Byte co-run: replay the committed scenario scripts through the Rust port
//! and diff against the stock-C goldens in tests/golden/.  The interpreter is
//! a line-for-line mirror of oracle/probe.c's dispatch; the scripts are the
//! same committed fixtures both sides read.  Goldens are raw IEEE-754 bits,
//! so any 1-ulp divergence shows up as a byte diff.
use std::collections::BTreeMap;
use yashuttle_sensors::env::Env;
use yashuttle_sensors::kuradar::KuRadar;
use yashuttle_sensors::landaids::LandAids;
use yashuttle_sensors::startrk::StarTrackers;
use yashuttle_sensors::veh::{PhysState, Target, Vehicle};

fn pd(d: &[f64], out: &mut String) {
    for v in d {
        out.push_str(&format!(" {:016x}", v.to_bits()));
    }
}

fn run(script: &str, navpath: &str) -> String {
    let mut veh = Vehicle::default();
    let env = Env {
        vars: [(String::from("YAGPC_NAVAIDS"), String::from(navpath))]
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
    };
    let mut ku = KuRadar::new(&env);
    let mut la = LandAids::new(env.clone());
    let mut st = StarTrackers::new(&env);
    let mut ku_save: Vec<f64> = Vec::new();
    let mut st_save: Vec<f64> = Vec::new();
    let mut out = String::new();
    for raw in script.lines() {
        let tk: Vec<&str> = raw.split_whitespace().collect();
        if tk.is_empty() || tk[0].starts_with('#') {
            continue;
        }
        let n = |i: usize| -> f64 { tk.get(i).map_or(0.0, |s| s.parse().unwrap()) };
        let v3 = |i: usize| -> [f64; 3] { [n(i), n(i + 1), n(i + 2)] };
        let v4 = |i: usize| -> [f64; 4] { [n(i), n(i + 1), n(i + 2), n(i + 3)] };
        match tk[0] {
            "ENABLE" => veh.enabled = n(1) != 0.0,
            "STATE" => {
                veh.state = PhysState {
                    t: n(1),
                    r: v3(2),
                    v: v3(5),
                    q: v4(8),
                    w: v3(12),
                };
            }
            "GMT" => veh.gmt0 = n(1),
            "TGT" => veh.targets.push(Target {
                norad: n(1) as i32,
                r: v3(2),
                v: v3(5),
                q: v4(8),
            }),
            "CLEARTGT" => veh.targets.clear(),
            "CG" => veh.cg = v3(1),
            "AIR" => {
                veh.air_psf = n(1);
                veh.air_mach = n(2);
            }
            "NOISELESS" => ku.set_noiseless(n(1) != 0.0),
            "KUPANEL" => ku.panel_word(n(1) as u16, n(2)),
            "KUREAD" => {
                let w = ku.read(&veh, n(1));
                let tr = ku.truth();
                out.push('K');
                for x in w.iter() {
                    out.push_str(&format!(" {:04x}", x));
                }
                pd(
                    &[tr.range_ft, tr.rdot_fps, tr.u[0], tr.u[1], tr.u[2]],
                    &mut out,
                );
                out.push_str(&format!(
                    " {} {}\n",
                    tr.locked as i32,
                    tr.visible as i32
                ));
            }
            "KUSAVE" => {
                ku_save = ku.save();
                out.push_str(&format!("S {}", ku_save.len()));
                pd(&ku_save, &mut out);
                out.push('\n');
            }
            "KULOAD" => ku.load(&ku_save, n(1)),
            "NOVA" => {
                la.load(navpath);
            }
            "MLS" => {
                let w = la.mls_read(&veh);
                out.push_str(&format!("M {:04x} {:04x} {:04x}\n", w[0], w[1], w[2]));
            }
            "RADA" => {
                let w = la.tacan_ra(n(1) as usize, &veh);
                out.push('R');
                for x in w.iter() {
                    out.push_str(&format!(" {:04x}", x));
                }
                out.push('\n');
            }
            "TCMD" => la.tacan_command(n(1) as usize, n(2) as u16, n(3) as u16, &veh),
            "TGPC" => la.tacan_gpc(n(1) as usize, n(2) as i32),
            "TGLITCH" => la.tacan_glitch(n(1) as usize, n(2), n(3)),
            "GROUND" => {
                let d = la.ground_ft(n(1), &veh);
                out.push('G');
                pd(&[d], &mut out);
                out.push('\n');
            }
            "GPROV" => out.push_str(&format!("P {}\n", la.ground_provider_registered as i32)),
            "STHW" => st.hardware(n(1) as usize, n(2) != 0.0, n(3) != 0.0, n(4), &veh),
            "STCMD" => st.command(n(1) as usize, n(2) as u16, n(3), &veh),
            "STREAD" => {
                if let Some(w) = st.read(n(1) as usize, n(2), &veh) {
                    out.push_str(&format!(
                        "T {:04x} {:04x} {:04x} {}\n",
                        w[0],
                        w[1],
                        w[2],
                        st.test_locked(n(1) as usize)
                    ));
                }
            }
            "STSAVE" => {
                st_save = st.save();
                out.push_str(&format!("S {}", st_save.len()));
                pd(&st_save, &mut out);
                out.push('\n');
            }
            "STLOAD" => st.load(&st_save, n(1)),
            "SUN" => {
                let u = StarTrackers::test_sun(n(1), &veh);
                out.push('U');
                pd(&u, &mut out);
                out.push('\n');
            }
            "TTGT" => {
                let (id, h, vv, mag, rng, ph) = st.test_target(n(1) as usize, n(2), &veh);
                if id == 0 {
                    out.push_str("N 0\n");
                } else {
                    out.push_str(&format!("N {}", id));
                    pd(&[h, vv, mag, rng, ph], &mut out);
                    out.push('\n');
                }
            }
            "CENT" => {
                let c = StarTrackers::test_centroid(n(1));
                out.push('C');
                pd(&[c], &mut out);
                out.push('\n');
            }
            "MOUNT" => {
                let m = st.test_mount(n(1) as usize);
                out.push('A');
                pd(&m.iter().flatten().copied().collect::<Vec<f64>>(), &mut out);
                out.push('\n');
            }
            "REPORT" => {
                for l in ku.report().lines().chain(st.report().lines()) {
                    out.push('!');
                    out.push_str(l);
                    out.push('\n');
                }
            }
            other => panic!("unknown command {other}"),
        }
    }
    out
}

fn co_run(tag: &str) {
    let dir = env!("CARGO_MANIFEST_DIR");
    let script = std::fs::read_to_string(format!("{dir}/tests/fixtures/script_{tag}.txt")).unwrap();
    let want = std::fs::read_to_string(format!("{dir}/tests/golden/{tag}.out")).unwrap();
    let got = run(&script, &format!("{dir}/tests/fixtures/navaids.txt"));
    if got != want {
        let g: Vec<&str> = got.lines().collect();
        let w: Vec<&str> = want.lines().collect();
        for i in 0..g.len().max(w.len()) {
            if g.get(i) != w.get(i) {
                eprintln!("line {}\n  rust: {:?}\n  gold: {:?}", i + 1, g.get(i), w.get(i));
            }
        }
    }
    assert_eq!(got, want, "{tag} mismatch (lines printed above)");
}

#[test]
fn ku_matches_stock() {
    co_run("ku");
}
#[test]
fn la_matches_stock() {
    co_run("la");
}
#[test]
fn st_matches_stock() {
    if !cfg!(target_os = "linux") {
        // goldens are glibc IEEE-bit captures; the Windows CRT misrounds
        // transcendental inputs by 1 ulp (~1-5%), and the star-tracker
        // kinematics amplify it. Bit-exact co-run is a Linux-CI check.
        eprintln!("SKIP st_matches_stock: bit-exact glibc oracle (linux-only)");
        return;
    }
    co_run("st");
}
