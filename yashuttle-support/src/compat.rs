//! Small portability shims (stock `yaGPC2/src/compat.c`).
//!
//! * `yagpc_strdup` is NOT ported — Rust owns its strings; use `.to_vec()`
//!   / `.to_owned()`. Recorded here so the port map stays honest.
//! * `yagpc_monotonic_seconds` keeps the "monotonic, NTP-immune, deltas
//!   only" contract via `std::time::Instant` (std-only, so no raw
//!   CLOCK_MONOTONIC); the absolute origin differs from C's, and per the
//!   stock header nothing may depend on it but differences.
//! * `yagpc_strcasecmp` is ported byte-exact, C-locale `tolower` included.

use std::sync::OnceLock;
use std::time::Instant;

fn anchor() -> &'static Instant {
    static A: OnceLock<Instant> = OnceLock::new();
    A.get_or_init(Instant::now)
}

/// Monotonic wall-clock seconds since first call (see module note).
pub fn yagpc_monotonic_seconds() -> f64 {
    anchor().elapsed().as_secs_f64()
}

/// Sleeps for `seconds`; a no-op if seconds <= 0 (or NaN, where C's
/// `nanosleep` would EINVAL out of the same <= 0 gate path).
pub fn yagpc_sleep_seconds(seconds: f64) {
    if !(seconds > 0.0) {
        return;
    }
    // from_secs_f64 panics on non-finite; stock's cast of those into
    // timespec is UB — skip sleeping instead of mirroring UB.
    if seconds.is_finite() {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    }
}

/// C `tolower` in the C locale: A-Z only.
fn c_tolower(c: u8) -> u8 {
    if c.is_ascii_uppercase() {
        c + 32
    } else {
        c
    }
}

/// C `strcasecmp` over C strings (bytes up to NUL), C locale: compares
/// lowercased bytes, returns the first difference, 0 on equality. High
/// bytes (>= 0x80) never fold, matching the C-locale `tolower`.
pub fn yagpc_strcasecmp(a: &[u8], b: &[u8]) -> i32 {
    let a = cstr(a);
    let b = cstr(b);
    let mut i = 0usize;
    loop {
        let ca = if i < a.len() { a[i] } else { 0 };
        let cb = if i < b.len() { b[i] } else { 0 };
        i += 1;
        let da = c_tolower(ca) as i32;
        let db = c_tolower(cb) as i32;
        if da != db {
            return da - db;
        }
        if ca == 0 {
            return 0;
        }
    }
}

fn cstr(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(i) => &s[..i],
        None => s,
    }
}
