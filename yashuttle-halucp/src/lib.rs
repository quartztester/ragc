//! yashuttle-halucp — std-only Rust port of yaGPC2's halucp.c + gpcops.c
//! (HAL/S User Control Program I/O trap layer + engine-adapter status
//! logic). Byte-golden-verified against the stock C oracle (oracle/).
//!
//! Scope: the deterministic, headless-testable core of the tier — the
//! OUTRAP/CNTRAP/INTRAP trap protocol (IOINIT/WRITE/READ/control
//! statements, field formatting, per-channel line buffering, paged/
//! unpaged device model), the READ-side field extraction/positioning,
//! the SVC subset that needs no scheduler/timer state (HALT, SEND
//! ERROR + ON ERROR dispatch, ERRGRP/ERRNUM, SIGNAL/SET/RESET,
//! RUNTIME), and gpcops.c's engine-status priority + default channel
//! IO. See NOTES.md for the full port map and exclusions.
#![forbid(unsafe_code)]

pub mod cpu;
pub mod ebcdic;
pub mod floatibm;
pub mod gpcops;
pub mod halucp;
pub mod stream;

pub use halucp::{HalEvent, HalUcp};
