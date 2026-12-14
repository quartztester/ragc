#![forbid(unsafe_code)]
//! yashuttle-symtab — Rust port of the yaGPC2 **symtab tier**
//! (`symboltable.c`, `sourcemap.c`, `trace.c`) plus the pure-parse seam
//! of `debugger.c`, verified byte-exact against a stock-C oracle
//! (ragc #48 row 13, batch sw-150). See NOTES.md.

pub mod dbg;
pub mod json;
pub mod sourcemap;
pub mod strfmt;
pub mod strnum;
pub mod symtab;
pub mod trace;

pub use sourcemap::SourceMap;
pub use symtab::SymbolTable;
pub use trace::{RegChange, TraceColors, TraceLineOpts};
