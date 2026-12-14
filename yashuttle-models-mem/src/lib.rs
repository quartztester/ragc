//! yashuttle-models-mem — Rust port of the yaGPC2 in-process memory-unit
//! device models (ragc #48 row 13, batch sw-150):
//!
//! * [`mmu::MmuModel`] — mmumodel.c, the MMU-2F mass memory (bus 18/19,
//!   IUA 11): positioning, paced block reads, streamed writes, listener
//!   taps, capture/restore.
//! * [`mtu::MtuModel`] — mtumodel.c, the Master Timing Unit (IUA 10 on FC
//!   buses 10..23): time replies, BITE/MDM/NSP read answering, command
//!   echo, backlog carry, wire-log pacing.
//! * [`driver`] — the Rust twin of oracle/probe.c; the goldens are its
//!   stdout byte-diffs against the stock C oracle.
//!
//! std-only, no unsafe.  Determinism contract: time enters only through
//! the injected clocks (set_clock / set_shared_us / set_clock_offset /
//! set_epoch); no sockets, threads, or wall clock in the ported core.
#![forbid(unsafe_code)]

pub mod driver;
pub mod fcbustable;
pub mod json;
pub mod mmu;
pub mod mtu;

pub(crate) use mtu::atof as json_atof;
