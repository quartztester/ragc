#![forbid(unsafe_code)]
//! Rust port of yaGPC2's BCENet tier: `src/bcenet_transport.c/h` (layer 3,
//! per-bus UDP framing + paced FIFO) and `src/bcenet_framer.c/h` (layer 2,
//! GPC servicer state machine). See NOTES.md for the port map, pinned stock
//! quirks, and the stock-oracle golden recipe. Stock source is READ-ONLY;
//! goldens under tests/golden/ were generated from the verbatim stock C via
//! oracle/probe.c.

pub mod framer;
pub mod transport;

pub use framer::{Framer, ServiceInput, ServiceNumber, ServiceOutput};
pub use transport::{Backend, Transport, Wire};

/// stock busword.h: sync type riding the top bit of a received word.
pub const BUSWORD_CMD_SYNC: u32 = 0x8000_0000;
