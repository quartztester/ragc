//! yashuttle-env — yaGPC2 `rtpacer` tier, stock-C-oracle Rust port (ragc #48 row 13, batch sw-150).
//!
//! Real-time pacing of the AP-101S wait state: converts elapsed wall time
//! into simulated time (capped per pass), sleeps off a lead, tracks the
//! `YAGPC_RATE_FILE` pause/rate knob, and accounts the wall-clock spend for
//! `YAGPC_PACETRACE`.  `oracle/stock/rtpacer.c` is the verbatim oracle;
//! `tests/golden/` are its byte transcripts (driven by `oracle/probe.c`
//! with scripted fake clock + CPU stubs) reproduced by this port in
//! `tests/golden.rs`.
//!
//! `envcache` (the memoised `yagpc_getenv`) is owned by `yashuttle-support`;
//! this crate only re-implements its observable contract (memoised answers,
//! NULL included) per-instance for the four knobs `rtpacer` reads.
//!
//! Wall clock and CPU are injected (`PacerHost` / `PacedCpu`) — stock reads
//! `CLOCK_MONOTONIC` through `compat.c` and pokes `struct CPU` directly;
//! neither is byte-deterministic, so the goldens run against the same
//! scripted fake timeline on both sides.

#![forbid(unsafe_code)]

pub mod cfmt;
pub mod cparse;
pub mod rtpacer;
