//! `comanche055-rs` — Rust rewrite of the Comanche 55 AGC software
//! (the CM Fixed Display Dual-purpose Digital Implementation assembled as
//! Luminary 099, the Apollo 11 Guidance Computer program).
//!
//! Status: scaffold. Ported routines land here one PAL label at a time
//! under the conventions in `docs/SOFTWARE_REWRITE.md`; routines identical
//! across Luminaries live in `agc-sw-support`.
//!
//! Source of record: `agc-tools-virtualagc/Comanche055/`.

/// Re-export of the shared ported routines (same source in Comanche and
/// Luminary builds, e.g. the LODSAMPT uptime sampler).
pub use agc_sw_support::{lodsampt, LodsamptOut};
