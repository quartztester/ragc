//! Verbatim port of `FetchEphemerisPlanet.c` (+ `rfopen.c` lookup order).

use crate::driver::MAX_HOURS;
use std::path::Path;

pub const METERS_PER_AU: f64 = 149597870691.0;
pub const SECONDS_PER_DAY: f64 = 24.0 * 3600.0;

#[derive(Clone, Copy, Default)]
pub struct Position {
    // From solar-system barycenter, meters.
    pub x_meters: f64,
    pub y_meters: f64,
    pub z_meters: f64,
    // Meters/second.
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
}

pub struct Ephemeris {
    pub num_positions: usize,
    pub positions: Vec<Position>, // length num_positions, <= MAX_HOURS
}

impl Ephemeris {
    pub fn new() -> Self {
        Ephemeris {
            num_positions: 0,
            positions: Vec::new(),
        }
    }
}

/// `rfopen`: plain `fopen` first (cwd), then `INSTALLDIR`-style fallback.
/// The fallback directory is the fixture directory here.
pub fn rfopen(dir: &Path, filename: &str) -> std::io::Result<String> {
    // Stock tries the name as-given (absolute or cwd-relative) first.
    let direct = Path::new(filename);
    let data = std::fs::read(direct).or_else(|_| std::fs::read(dir.join(filename)));
    match data {
        Ok(d) => String::from_utf8(d)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        Err(e) => Err(e),
    }
}

/// `FetchEphemerisPlanet`: returns Ok(num_positions); Err(msg) carries the
/// exact stock `printf` text (without trailing newline).
pub fn fetch_ephemeris_planet(
    dir: &Path,
    body: &str,
    mission: &str,
    ephemeris_num_positions: &mut i32,
) -> Result<Ephemeris, String> {
    let ephemeris_name = format!("Ephemeris-{}-{}.txt", body, mission);
    let text = match rfopen(dir, &ephemeris_name) {
        Ok(t) => t,
        Err(_) => return Err(format!("Cannot find the file \"{}\".", ephemeris_name)),
    };

    let mut eph = Ephemeris::new();
    let mut in_data: i64 = -1; // stock `InData`, -1 = preamble
    for line in text.lines() {
        if line.starts_with("$$SOE") {
            in_data = 0;
            continue;
        }
        if line.starts_with("$$EOE") {
            break;
        }
        if in_data < 0 {
            continue;
        }
        // stock: switch (InData++ & 3)
        let phase = in_data & 3;
        in_data += 1;
        match phase {
            0 => {
                // Timestamp: ignore.
                if eph.num_positions >= MAX_HOURS {
                    return Err(format!("Too many data points in \"{}\".", ephemeris_name));
                }
            }
            1 => {
                // Position data, AU.
                let nums = parse3(line);
                match nums {
                    Some([x, y, z]) => {
                        eph.positions.push(Position {
                            x_meters: x * METERS_PER_AU,
                            y_meters: y * METERS_PER_AU,
                            z_meters: z * METERS_PER_AU,
                            ..Default::default()
                        });
                    }
                    None => {
                        return Err(format!(
                            "Malformed position data in \"{}\".",
                            ephemeris_name
                        ))
                    }
                }
            }
            2 => {
                // Velocity data, AU/day.
                let nums = parse3(line);
                match nums {
                    Some([vx, vy, vz]) => {
                        let p = eph.positions.last_mut().unwrap();
                        p.vx = vx * METERS_PER_AU / SECONDS_PER_DAY;
                        p.vy = vy * METERS_PER_AU / SECONDS_PER_DAY;
                        p.vz = vz * METERS_PER_AU / SECONDS_PER_DAY;
                    }
                    None => {
                        return Err(format!(
                            "Malformed velocity data in \"{}\".",
                            ephemeris_name
                        ))
                    }
                }
            }
            _ => {
                // Range data: ignore; datapoint complete.
                eph.num_positions += 1;
            }
        }
    }

    if *ephemeris_num_positions < 0
        || (eph.num_positions as i32) < *ephemeris_num_positions
    {
        *ephemeris_num_positions = eph.num_positions as i32;
    }
    Ok(eph)
}

/// `3 == sscanf (line, "%lf%lf%lf", ...)`: three leading whitespace-
/// separated doubles, else None.
fn parse3(line: &str) -> Option<[f64; 3]> {
    let mut it = line.split_whitespace();
    let a = it.next()?.parse::<f64>().ok()?;
    let b = it.next()?.parse::<f64>().ok()?;
    let c = it.next()?.parse::<f64>().ok()?;
    Some([a, b, c])
}
