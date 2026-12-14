//! # yashuttle-age
//!
//! Rust port of the yaGPC2 AGEHarness snapshot codec (`ageharness.c`,
//! stock-as-oracle, ragc #48 row 13, batch sw-150): the `--dump-state` /
//! `--state` save/restore JSON codec, register snapshot/diff, and
//! `set_entry_point`. Cross-tier orchestration (`init`,
//! `configure_from_opts`, `firmware_ipl`, `reset`) is deferred to the CPU/
//! IOP/halUCP/symtab tier ports — see NOTES.md.
#![forbid(unsafe_code)]

pub mod dump;
pub mod json;
pub mod load;
pub mod machine;
pub mod psw;
pub mod regs;
pub mod scenario;

pub use dump::dump_state;
pub use load::load_state;
pub use machine::Machine;
