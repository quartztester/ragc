//! yaobc-rs: Rust ports of two VirtualAGC Gemini periphery modules,
//! differential-verified against the pinned stock C/C++ sources:
//!
//! * [`obc`] — the yaOBC CPU emulator core (Block-I-era OBC: 16-opcode
//!   instruction set over a 8x16x3x256 halfword memory), plus its
//!   snapshot/.io file formats and the CPU-side PRO/CLD event queue.
//! * [`halsock`] — the "enet host" wire-message grammars + event
//!   parsing shared between yaOBC (yaOBC.c HalSock*) and yaPanel
//!   (Send*).  Transport rides the existing enet-rs crate (batch 114);
//!   nothing here reimplements enet framing.
//! * [`panel`] — the yaPanel ENet decoder core (P%02o %d %lu
//!   channel->widget routing, MDIU latches, SendD/SendP encoders,
//!   widget action machines, yaPanel.coordinates parser).
//!
//! See NOTES.md for the per-tier verdicts, goldens, and the
//! document-skipped GUI/debugger/timing evidence.

pub mod halsock;
pub mod obc;
pub mod panel;
