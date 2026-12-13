//! `luminary116-rs` — Rust rewrite of the Luminary 116 AGC software
//! (the Lunar Module guidance program flown on Apollo 12).
//!
//! Status: scaffold. Ported routines land here one PAL label at a time
//! under the conventions in `docs/SOFTWARE_REWRITE.md`; routines identical
//! across Luminaries live in `agc-sw-support`.
//!
//! Source of record: `agc-tools-virtualagc/Luminary116/`.

/// Re-export of the shared ported routines (same source in the other
/// Luminary builds; e.g. the LODSAMPT uptime sampler).
pub use agc_sw_support::{lodsampt, LodsamptOut};
