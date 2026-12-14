//! yashuttle-timing — std-only Rust port of the yaGPC2 (yaShuttle)
//! timing + schedule tier (stock C: src/timing.c/h, src/schedule.c/h).
//!
//! * `timing` — AP-101S per-instruction execution-time models (POO s.17
//!   default, HAL/S-FC PASS2 compiler estimate).
//! * `schedule` — the HAL/S TASK/SCHEDULE/WAIT task executive yaGPC2
//!   substitutes for FCOS.
//! * `seam` — the minimal private port of the sibling-module surface the
//!   tier links against (mcm/regmem/PSW/expand); deliberately NOT a public
//!   contract for other tiers' crates.
//!
//! All time is the injected `Cpu::elapsed_time_us` virtual counter; this
//! crate reads no clock and is fully deterministic. Byte-goldens against
//! the stock C oracle live in tests/ (oracle/probe.c regenerates them).
#![forbid(unsafe_code)]

pub mod schedule;
pub mod seam;
pub mod tables;
pub mod timing;
