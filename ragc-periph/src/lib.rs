#![no_std]

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "vagc-periph")]
pub mod vagc;

#[cfg(feature = "vagc-periph")]
pub use vagc::*;

// Stock-peripheral protocol cores (tracker #47 row 'yaACA3 / yaDEDA /
// yaUplinkBlock1'): pure state machines, no_std-safe, no feature gate so
// CI's plain `cargo test --workspace` compiles and diffs them.
pub mod aca1;
pub mod aca2;
pub mod aca3;
pub mod deda;
pub mod telemetry;
pub mod uplink_b1;

mod utils;
