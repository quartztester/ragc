//! `yashuttle-mdm` — Rust port of the yaShuttle/yaGPC2 **MDM device-model
//! tier**: stock `mdmdev.c`/`mdmdev.h` (the MDMs' devices: IMUs, RCS jets and
//! propellant system, crew contacts, NSP uplink, flight-instrument relay,
//! PCMMU downlink) and `discretes.c`/`discretes.h` (the GPC discrete-input
//! multicast bus).  Std-only, `forbid(unsafe_code)`; byte-differentially
//! tested against the stock C oracle (`oracle/`, goldens in `tests/golden`).
//! Deviations and stock quirks: `NOTES.md`.
#![forbid(unsafe_code)]

pub mod discretes;
pub mod mdm;

pub use discretes::{Bus, Discretes};
pub use mdm::Mdm;
