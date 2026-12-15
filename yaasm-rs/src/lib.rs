//! yaasm-rs — Rust port of the Gemini OBC assembler yaASM.c
//! (stock: virtualagc `yaASM/yaASM.c` + `yaASM.h`, GPL-2.0-or-later,
//! Ronald S. Burkey). Verbatim-semantic port: same CLI, same listing
//! bytes, same yaASM.bin tape. Verified byte-for-byte against a
//! stock-C oracle (see oracle/, ragc #48 row F, batch sw-152).

#![forbid(unsafe_code)]

pub mod asm;

pub use asm::{run, Outcome};

/// ctime(3) replica ("%a %b %e %H:%M:%S %Y\n"), UTC. Stock prints local
/// time via ctime(); the listing line carrying it is the ONE nondeterministic
/// line in the whole output, so goldens normalize it (see tests/goldens.rs).
/// shortcut: UTC-only (std has no localtime); upgrade if a TZ-sensitive
/// golden is ever committed.
pub fn ctime_utc(secs: i64) -> String {
    const DOW: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = secs.div_euclid(86400);
    let tod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{} {} {:2} {:02}:{:02}:{:02} {}\n",
        DOW[days.rem_euclid(7) as usize],
        MON[m],
        d,
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60,
        y
    )
}

/// Howard Hinnant civil_from_days (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, usize, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as usize;
    (if m <= 2 { y + 1 } else { y }, m - 1, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctime_matches_stock_format() {
        // 2026-12-15 01:21:45 UTC, the timestamp of a recorded stock run
        assert_eq!(ctime_utc(1797297705), "Tue Dec 15 01:21:45 2026\n");
        assert_eq!(ctime_utc(0), "Thu Jan  1 00:00:00 1970\n");
    }

    #[test]
    fn lround_matches_c_ties_away_from_zero() {
        assert_eq!(asm::clib::lround(0.5), 1);
        assert_eq!(asm::clib::lround(-0.5), -1);
        assert_eq!(asm::clib::lround(2.4999999999999996), 2);
        assert_eq!(asm::clib::lround(16777215.5), 16777216);
    }
}
