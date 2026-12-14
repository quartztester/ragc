#![forbid(unsafe_code)]
//! pultorak-rs — Rust port of John Pultorak's AGC4 (Block I) simulator
//! `Pultorak-Simulator-1.16` (Virtual AGC Contributed tree, tracker #48
//! row 12). Pulse-level engine: CPM control-pulse matrix + CLK dispatch +
//! 41-register synchronous core, goldens co-run against the stock C++
//! built with g++ (see `oracle/`).

pub mod dump;
pub mod eprom;
pub mod machine;
pub mod regs;
pub mod runner;
pub mod subsystems;

pub use machine::Machine;
pub use runner::{Event, Kind};
