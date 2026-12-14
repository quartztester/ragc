//! # yashuttle-vehdyn
//!
//! A faithful Rust port of the yaGPC2 vehicle-dynamics truth model,
//! `yaShuttle/yaGPC2/src/vehdyn.c` (+ its `physics.c`/`eiumodel.c`/
//! `mecmodel.c` siblings, re-ported privately in-crate as `phys`, `eiu`,
//! `mec`).  The 44 RCS jets, the two OMS engines, the stack (SSMEs, ET,
//! SRBs), the entry aero tables, the landing gear and the pad fly the same
//! state the stock C does: every expression is ported with the stock
//! association so the doubles land bit-for-bit (verified against a
//! stock-compiled oracle in `tests/`; see NOTES.md).
//!
//! `#![forbid(unsafe_code)]`, std only.
#![forbid(unsafe_code)]

pub mod eatables;
pub mod eiu;
pub mod mec;
pub mod phys;
mod vloads;
mod vstate;
mod vstep;

pub use eatables::*;
pub use eiu::Eiu;
pub use mec::Mec;
pub use phys::{PhysEnv, PhysState};
pub use vstate::{
    Env, Jet, Oms, VehDyn, APDS_SW_CPP, APDS_SW_DS, ASC_NONE, ASC_ORB_ET, ASC_PAD, ASC_STACK,
    DOCK_CAPTURED, DOCK_FREE, JETS, NMOD, SURF_N, VEHDYN_NJETS,
};
