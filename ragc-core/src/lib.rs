#![no_std]

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod cpu;
pub mod disasm;
pub mod instr;
pub mod mem;
pub mod utils;
pub mod consts;