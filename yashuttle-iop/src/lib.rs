//! yashuttle-iop — Rust port of the yaGPC2 I/O Processor tier:
//! iop.c/h (IOP engine, local store, MIA, DMA queue, RM/watchdog, CPU link),
//! iop_bce_instr.c (BCE instruction set), iop_msc_instr.c (MSC instruction
//! set) and iohost.c/h (I/O host line reader).
//!
//! Verified byte-for-byte against a stock-C oracle (oracle/) over the
//! scenarios in tests/golden/. See NOTES.md for the port map and the pinned
//! stock quirks.
#![forbid(unsafe_code)]

pub mod pb;
pub mod regmem;
pub mod mcm;
pub mod instr;
pub mod cpu;
pub mod iop;
pub mod msc;
pub mod bce;
pub mod iohost;
pub mod runner;

pub use runner::run;
