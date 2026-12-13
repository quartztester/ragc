//! yayul-rs: Rust port of yaYUL (VirtualAGC PAL assembler), Block 2 / AGC target.
//!
//! Port discipline: literal translation of the stock yaYUL C sources at
//! `/home/erik/workspace/agc-tools-virtualagc/yaYUL/` (read-only oracle).
//! Differential tests in `tests/` compare full-rope object images against the
//! pinned .ROM files and the stock yaYUL binary output.

mod pasm;
mod tables;

pub use pasm::{
    assemble, assemble_with, AsmResult, BuggerEvent, Diag, EmitOpts, StdoutEvent,
};

/// Object-code bank index for a .bin file slot. yaYUL writes banks in the
/// order produced by `for (BankRaw = 0; BankRaw < 044; BankRaw++) { Bank =
/// BankRaw; if (Bank < 4 && !Hardware && !Block1) Bank ^= 2; ... }`
/// (yaYUL.c) — i.e. file slot 0.. = raw banks 2,3,0,1,4,5,...,043.
pub fn bin_slot_of_bank(bank: usize) -> usize {
    if bank < 4 {
        bank ^ 2
    } else {
        bank
    }
}

/// Raw fixed bank -> file slot (inverse of the above).
pub fn bank_of_bin_slot(slot: usize) -> usize {
    if slot < 4 {
        slot ^ 2
    } else {
        slot
    }
}
