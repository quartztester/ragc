#![forbid(unsafe_code)]
//! yashuttle-cpuea — Rust port of the yaGPC2 (AP-101 CPU) effective-address
//! and decoded-operand exec path: cpu_g_ea / cpu_g_ea_16 / g_EXPAND(_DSE) /
//! g_SHIFT_CNT / computeCC* plus the g/s_eaf/eah operand accessors.
//! Goldens are byte-for-byte traces of the stock C oracle (oracle/stock/,
//! verbatim) driven by the committed stock fixture table; see NOTES.md.

pub mod cpu;
pub mod mem;
pub mod pb;
pub mod regmem;
pub mod trace;
