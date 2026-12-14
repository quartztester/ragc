//! universe-rs: Rust port of yaUniverse (agc-tools-virtualagc fork).
//!
//! Verbatim translation of the deterministic surface:
//!   * `FetchEphemerisPlanet.c` — JPL ephemeris `$$SOE/$$EOE` block parser
//!     (4 lines per datapoint: timestamp / position AU / velocity AU/day / range).
//!   * `TimeStep.c` — `TsAlloc`/`TsStep` (RK2/RK4) + `GravAndThrust` N-body.
//!   * `yaUniverse.c` main driver's `--ephem-read` / `--ephem-int` paths,
//!     including the exact `printf` formatting (`%-8s`, `%+lE`, `%7.2f`).
//!
//! The inert `--help` usage-text block and the "Not implemented yet" tail
//! are reproduced; `__DATE__`/`NVER` banner lines are NOT part of `run()`
//! (they are build-dependent; the binary prints them separately and the
//! goldens exclude them, mirroring the pultorak oracle banner strip).

#![forbid(unsafe_code)]

pub mod fmt_c;
pub mod ephemeris;
pub mod timestep;
pub mod driver;

pub use driver::{parse_args, run, Args};
