#![forbid(unsafe_code)]
//! yashuttle-halmat-loader — Rust port of the yaHALMAT2 H1 loader/format
//! tier (ragc #48 row 15, batch sw-151): HALMAT binary loader, opcode
//! table/lookup/disassembler, litfile + COMMON memory-image literal
//! tables, COMMON*.out symbol tables, pass1.rpt source maps, and the
//! YHLA linked-archive container, with an std-only inflate/deflate codec
//! standing in for the stock zlib seam.
//!
//! Goldens vs the stock C oracle: see oracle/ + tests/golden/.

pub mod container;
pub mod disasm;
pub mod ebcdic;
mod hmatrix;
pub mod halmat;
pub mod interp;
pub mod literal;
pub mod loader;
pub mod opcode;
pub mod scalar;
pub mod srcmap;
pub mod symtab;
pub mod taskctx;
pub mod zlib;

pub use container::{halmat_container_read, halmat_container_sniff, halmat_container_write, Container, ContainerUnit, ContainerUnitView};
pub use disasm::{halmat_disasm_instr, halmat_disasm_program};
pub use literal::{halmat_literal_load, halmat_literal_load_from_buffer, HalmatLiteral, HalmatLiteralTable, LitType};
pub use halmat::{HalmatInstr, HalmatOperand, HalmatProgram};
pub use loader::{halmat_load, halmat_load_from_buffer, halmat_qual_name};
pub use interp::{Interp, Value as InterpValue};
pub use opcode::{opcode_lookup, OpcodeDesc, OPCODE_TABLE};
pub use srcmap::{halmat_srcmap_load, Srcmap, SrcmapLine};
pub use symtab::{halmat_symtab_load, halmat_symtab_load_from_buffer, SymShape, Symtab, SymtabEntry};
