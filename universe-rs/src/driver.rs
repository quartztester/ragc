//! Verbatim port of `yaUniverse.c` main(): arg parsing, body table,
//! `--ephem-read` / `--ephem-int` drivers, exact printf formats.
//!
//! The build-dependent banner (`NVER`, `__DATE__`) is NOT emitted here;
//! the binary prints its own banner and goldens exclude it (4 lines).
//!
//! Stock quirks preserved:
//!   * `--ephem-read`/`--ephem-int` force `MissionName = "Apollo8"`, so the
//!     command-line `--mission=` value is dead in the test paths.
//!   * The fetch chain attempts ALL 15 bodies every run (the `&& NumBodies>k`
//!     gates sit on the right of `&&`, never shorting the fetch), but only
//!     the first `NumBodies` bodies enter the state vector.
//!   * `--timestep` must divide or multiply EPH_STEP (3600).

use crate::ephemeris::{fetch_ephemeris_planet, Ephemeris};
use crate::fmt_c::{pct_2f, pct_le};
use crate::timestep::{ts_alloc, ts_step, Tss};
use std::fmt::Write as _;
use std::path::Path;

pub const MAX_HOURS: usize = 15 * 24;

// GM values, `yaUniverse.h`.
pub const GM_SUN: f64 = 1.3271243994E20;
pub const GM_EARTH: f64 = 398600.440E9;
pub const GM_MOON: f64 = 4902.798E9;
pub const GM_JUPITER: f64 = 126686537.0E9;
pub const GM_SATURN: f64 = 37931284.5E9;
pub const GM_VENUS: f64 = 324858.63E9;
pub const GM_MARS: f64 = 42828.3E9;
pub const GM_GANYMEDE: f64 = 9888.8E9;
pub const GM_IO: f64 = 5960.6E9;
pub const GM_EUROPA: f64 = 3200.8E9;
pub const GM_CALLISTO: f64 = 7179.7E9;
pub const GM_TITAN: f64 = 8978.03E9;
pub const GM_TETHYS: f64 = 41.21E9;
pub const GM_DIONE: f64 = 73.13E9;
pub const GM_RHEA: f64 = 154.59E9;

// Stock `main` constants.
pub const EPH_STEP: usize = 3600;
pub const DEFAULT_TIMESTEP: i64 = 21600;

/// Stock globals set by argv parsing.
#[derive(Clone, Debug)]
pub struct Args {
    pub mission: String,
    pub ephem_read: bool,
    pub ephem_int: bool,
    pub runge_kutta_order: i32,
    pub num_bodies: usize,
    pub timestep: i64,
    pub timestep_inc: usize,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            mission: "Apollo8".to_string(),
            ephem_read: false,
            ephem_int: false,
            runge_kutta_order: 4,
            num_bodies: 7,
            timestep: DEFAULT_TIMESTEP,
            timestep_inc: (DEFAULT_TIMESTEP / EPH_STEP as i64) as usize,
        }
    }
}

/// sscanf("%d") semantics: parse the leading integer prefix, if any.
fn sscanf_i64(s: &str) -> Option<i64> {
    let end = s
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    s[..end].parse().ok()
}

/// Stock argv loop. Returns `Err(usage)` for unrecognized arguments (stock
/// prints its usage page and exits 0; the page is inert for the goldens) or
/// for `--mission=` longer than 32 chars (stock prints an error, exit 1 —
/// message text reproduced in `run` is unreachable here, see NOTES).
pub fn parse_args(argv: &[String]) -> Result<Args, ()> {
    let mut a = Args::default();
    for arg in argv {
        if let Some(m) = arg.strip_prefix("--mission=") {
            if m.len() >= 33 {
                return Err(());
            }
            a.mission = m.to_string();
        } else if arg == "--ephem-read" {
            a.ephem_read = true;
        } else if arg == "--ephem-int" {
            a.ephem_int = true;
        } else if let Some(v) = arg.strip_prefix("--runge-kutta=") {
            if let Some(j) = sscanf_i64(v) {
                if j == 2 || j == 4 {
                    a.runge_kutta_order = j as i32;
                }
            }
        } else if let Some(v) = arg.strip_prefix("--planets=") {
            if let Some(j) = sscanf_i64(v) {
                if (3..=15).contains(&j) {
                    a.num_bodies = j as usize;
                }
            }
        } else if let Some(v) = arg.strip_prefix("--timestep=") {
            if let Some(j) = sscanf_i64(v) {
                if j >= 1 && (EPH_STEP as i64 % j == 0 || j % EPH_STEP as i64 == 0) {
                    a.timestep = j;
                    a.timestep_inc = (j / EPH_STEP as i64).max(1) as usize;
                }
            }
        } else {
            return Err(());
        }
    }
    if a.ephem_read || a.ephem_int {
        a.mission = "Apollo8".to_string(); // stock forces it
    }
    Ok(a)
}

pub struct Body {
    pub name: &'static str,
    pub gm: f64,
    pub eph: Ephemeris,
}

// Stock fetch chain order (alphabetical, as the `||`-chain lists them).
pub const BODIES: [(&str, f64); 15] = [
    ("Earth", GM_EARTH),
    ("Moon", GM_MOON),
    ("Sun", GM_SUN),
    ("Jupiter", GM_JUPITER),
    ("Saturn", GM_SATURN),
    ("Venus", GM_VENUS),
    ("Mars", GM_MARS),
    ("Ganymede", GM_GANYMEDE),
    ("Io", GM_IO),
    ("Europa", GM_EUROPA),
    ("Callisto", GM_CALLISTO),
    ("Titan", GM_TITAN),
    ("Tethys", GM_TETHYS),
    ("Rhea", GM_RHEA),
    ("Dione", GM_DIONE),
];

/// `PrintEphemerisLine`. Stock prints -i (negative) for every body except
/// Earth; `-0 == 0` takes the numbered gutter, as C. FMT = " %+lE".
fn print_ephemeris_line(out: &mut String, eph: &Ephemeris, number: i64, name: &str) {
    let i: usize;
    if number < 0 {
        out.push_str("         ");
        i = (-number) as usize;
    } else {
        let _ = write!(out, "{:03} hrs: ", number);
        i = number as usize;
    }
    let p = &eph.positions[i];
    let f = [
        pct_le(p.x_meters),
        pct_le(p.y_meters),
        pct_le(p.z_meters),
        pct_le(p.vx),
        pct_le(p.vy),
        pct_le(p.vz),
    ];
    // Stock literal join: "%-8s " FMT FMT FMT " " FMT FMT FMT "\n",
    // FMT = " %+lE". Measured golden gaps: name->x 2, fields 1, z->vx 2.
    let _ = write!(
        out,
        "{:<8}  {} {} {}  {} {} {}\n",
        name, f[0], f[1], f[2], f[3], f[4], f[5]
    );
}

/// Stock `InitialData` call order — the state-vector slot layout, which is
/// NOT the alphabetical fetch order (Earth, Moon, Sun, then Jupiter...).
pub const LOAD_ORDER: [&str; 15] = [
    "Earth", "Moon", "Sun", "Jupiter", "Saturn", "Venus", "Mars",
    "Ganymede", "Io", "Europa", "Callisto", "Titan", "Tethys", "Rhea", "Dione",
];

/// `PrintNumError` against the live state vector (offset = 7 * load slot).
fn print_num_error(out: &mut String, sv: &[f64], eph_index: usize, b: &Body) {
    let offset = 7 * LOAD_ORDER.iter().position(|n| *n == b.name).expect("body");
    let dx = sv[offset] - b.eph.positions[eph_index].x_meters;
    let dy = sv[offset + 1] - b.eph.positions[eph_index].y_meters;
    let dz = sv[offset + 2] - b.eph.positions[eph_index].z_meters;
    let error = (dx * dx + dy * dy + dz * dz).sqrt() / 1000.0;
    let _ = write!(out, "   {:<9}{:>7}", b.name, pct_2f(error));
}

/// Port of `main` after argument parsing. `out` receives everything the
/// stock program prints after the 4-line banner. Returns the stock exit code.
pub fn run(args: &Args, fixtures: &Path, out: &mut String) -> i32 {
    let mut ephemeris_num_positions: i32 = -1;
    let mut bodies: Vec<Body> = Vec::new();
    // Stock chain attempts every body every time.
    for (idx, b) in BODIES.iter().enumerate() {
        let (name, gm) = *b;
        match fetch_ephemeris_planet(fixtures, name, &args.mission, &mut ephemeris_num_positions) {
            Ok(eph) => bodies.push(Body { name, gm, eph }),
            Err(msg) => {
                out.push_str(&msg); // stock printf inside FetchEphemerisPlanet
                out.push('\n');
                let gated = idx < 2 || idx < args.num_bodies;
                if gated {
                    return 1;
                }
                // Ungated failure: chain term is false, execution continues.
                // Push a placeholder so slots stay aligned; never loaded.
                bodies.push(Body {
                    name,
                    gm,
                    eph: Ephemeris::new(),
                });
            }
        }
    }
    if ephemeris_num_positions <= 0 {
        out.push_str("The ephemeris data is bad.\n");
        return 1;
    }
    let _ = write!(out, "Ephemeris data loaded for {}.\n", args.mission);

    // `InitialData` for the gated bodies only.
    let mut sv: Vec<f64> = Vec::with_capacity(7 * args.num_bodies);
    for slot in 0..args.num_bodies {
        let b = bodies
            .iter()
            .find(|b| b.name == LOAD_ORDER[slot])
            .expect("gated body fetched");
        if sv.len() >= 7 * args.num_bodies {
            out.push_str("State vector unexpectedly filled up.\n");
            continue; // stock prints and returns from InitialData
        }
        let p = &b.eph.positions[0];
        sv.extend([p.x_meters, p.y_meters, p.z_meters, p.vx, p.vy, p.vz, b.gm]);
    }
    if sv.len() < 7 * args.num_bodies {
        out.push_str("Not enough initialization data for state vector.\n");
        return 1;
    }

    if args.ephem_read {
        out.push_str("Ephemeris data, scaled to MKS units:\n");
        let n = bodies[0].eph.num_positions;
        for i in 0..n {
            print_ephemeris_line(out, &bodies[0].eph, i as i64, "Earth");
            for b in bodies.iter().skip(1).take(args.num_bodies - 1) {
                print_ephemeris_line(out, &b.eph, -(i as i64), b.name);
            }
        }
        return 0;
    }

    if args.ephem_int {
        let mut st: Tss = ts_alloc(args.num_bodies);
        out.push_str("Error (km.) in positioning:\n");
        let n = bodies[1].eph.num_positions; // MoonEphemeris.NumPositions
        let mut i: usize = 0;
        while i < n {
            let _ = write!(out, "{:05} hours: ", i);
            // Stock break lines (13 spaces) before Jupiter, Mars, Europa,
            // Tethys (gates NumBodies>3, >6, >9, >12).
            print_num_error(out, &sv, i, &bodies[0]);
            print_num_error(out, &sv, i, &bodies[1]);
            if args.num_bodies > 2 {
                print_num_error(out, &sv, i, &bodies[2]);
            }
            if args.num_bodies > 3 {
                out.push('\n');
                out.push_str("             ");
                print_num_error(out, &sv, i, &bodies[3]);
            }
            if args.num_bodies > 4 {
                print_num_error(out, &sv, i, &bodies[4]);
            }
            if args.num_bodies > 5 {
                print_num_error(out, &sv, i, &bodies[5]);
            }
            if args.num_bodies > 6 {
                out.push('\n');
                out.push_str("             ");
                print_num_error(out, &sv, i, &bodies[6]);
            }
            for k in 7..args.num_bodies {
                if k == 9 || k == 12 {
                    out.push('\n');
                    out.push_str("             ");
                }
                print_num_error(out, &sv, i, &bodies[k]);
            }
            out.push('\n');
            // Integrate for the TimeStep seconds.
            let mut j: i64 = 0;
            while (j as usize) < EPH_STEP {
                ts_step(
                    &mut st,
                    args.timestep as f64,
                    (i * EPH_STEP) as f64 + j as f64,
                    &mut sv,
                    args.runge_kutta_order,
                );
                j += args.timestep;
            }
            i += args.timestep_inc;
        }
        return 0;
    }

    out.push_str("Not implemented yet.  Use --ephem-read or --ephem-int, with --mission=Test.\n");
    0
}
