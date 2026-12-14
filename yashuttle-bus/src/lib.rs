//! yashuttle-bus — Rust port of the yaGPC2 shared-memory backbone:
//! mcm.c (EPCM core memory), membus.c (AP-101S memory bus + PSA protect
//! rules), regmem.c (Register/RegisterFile/PSW) and util.c (PackedBits).
//! Stock C is the oracle; see NOTES.md and tests/golden/ for the byte
//! contract. std-only, no unsafe.

#![forbid(unsafe_code)]

pub mod mcm;
pub mod membus;
pub mod pb;
pub mod regmem;
