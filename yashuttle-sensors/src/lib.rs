//! yashuttle-sensors — the yaGPC2 sensor tier in Rust (RAGC #48 row 13).
//!
//! Ports of `kuradar.c` (Ku-band rendezvous radar), `landaids.c` (MSBLS,
//! TACAN, radar altimeters) and `startrk.c` (the -Z/-Y image-dissector star
//! trackers), verbatim in behaviour against the stock C (see `oracle/` and
//! NOTES.md).  All three read the truth vehicle through the `vehdyn` seam
//! defined here in `veh` — the stock modules call `vehdyn_*`; this port is
//! handed a `Vehicle` instead, which the co-run goldens drive identically.
#![forbid(unsafe_code)]

pub mod env;
pub mod kuradar;
pub mod landaids;
pub mod startrk;
pub mod startable;
pub mod veh;

pub use env::Env;
pub use kuradar::{KuRadar, KuTruth, KU_MODE_COOP, KU_MODE_MASK, KU_OUT_HIGH, KU_PWR_ON,
                  KU_SEL_AUTO, KU_SEL_DESIG, KU_SEL_GPC, KU_SEL_MASK, KU_SEL_SLEW,
                  KU_SELF_TEST};
pub use landaids::{LandAids, Mls, Runway, Tacan};
pub use startrk::{StarTrackers, STARTRK_LOCKED_TARGET};
pub use startable::{Star, STAR_TABLE, STAR_TABLE_N};
pub use veh::{PhysState, Target, Vehicle};
