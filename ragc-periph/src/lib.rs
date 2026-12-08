#![no_std]

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "vagc-periph")]
pub mod vagc;

#[cfg(feature = "vagc-periph")]
pub use vagc::*;

mod utils;
