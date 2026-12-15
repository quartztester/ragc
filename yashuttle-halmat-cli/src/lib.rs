#![forbid(unsafe_code)]
//! yashuttle-halmat-cli — Rust port of the yaHALMAT2 H4 tier (ragc #48
//! row 15, batch sw-151): the main.c CLI (option parsing, companion-file
//! auto-discovery, @list / linked-archive dispatch, --disasm,
//! --link-only) plus debug.c's color-name parser. The debugger REPL is
//! document-skipped per the recon verdict (jWiz precedent); execution
//! hand-off (interp_run/debug_run) lands with the H3 executor tier.
//!
//! Co-run byte goldens vs the stock yaHALMAT2 binary: see oracle/ +
//! tests/golden/.

pub mod args;
pub mod ces;
pub mod cli;
pub mod color;
pub mod companion;
pub mod listfile;
pub mod start_time;
pub mod unit;
