#![forbid(unsafe_code)]
pub mod pyfmt;
pub mod errors;
pub mod lex;
pub mod expr;
pub mod preprocess;
pub mod state;
pub mod discover;
pub mod emit;
pub mod html;
pub mod tables;
pub mod ibm;