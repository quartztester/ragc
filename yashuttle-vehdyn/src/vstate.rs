//! Core state for the yashuttle-vehdyn port: the stock vehdyn.c module
//! globals become fields of `VehDyn`; constants, the jet table and the
//! ascent tables are transcribed verbatim; the geometry, flight-parameter
//! and atmosphere helpers live here.

use crate::eatables;
use crate::eiu::Eiu;
use crate::mec::Mec;
use crate::phys::{PhysEnv, PhysState};
use std::collections::BTreeMap;

pub const VEHDYN_NJETS: usize = 44;
pub const NMOD: usize = 5;

pub(crate) const LBF_N: f64 = 4.4482216152605;
pub(crate) const JET_PRI_N: f64 = 870.0 * LBF_N;
pub(crate) const JET_VER_N: f64 = 24.0 * LBF_N;
pub(crate) const ISP_PRI_S: f64 = 280.0;
pub(crate) const ISP_VER_S: f64 = 228.0;
pub(crate) const G0: f64 = 9.80665;
pub(crate) const IN_M: f64 = 0.0254;
// NOTES: vehdyn.c:126 `#define VD_PI` — stock literal, not consts::PI (transcription risk).
#[allow(clippy::approx_constant)]
pub(crate) const VD_PI: f64 = 3.14159265358979323846;
pub(crate) const DRY_MASS_KG: f64 = 100000.0;
pub(crate) const DRY_CG_XO: f64 = 1100.0;
pub(crate) const DRY_CG_ZO: f64 = 375.0;
pub(crate) const DRY_IXX: f64 = 1.29e6;
pub(crate) const DRY_IYY: f64 = 9.68e6;
pub(crate) const DRY_IZZ: f64 = 1.01e7;
pub(crate) const RCS_LOAD_LB: [f64; 3] = [1178.5 + 728.1, 1525.0 + 961.6, 1523.7 + 961.8];
pub(crate) const RCS_GAUGE_PCT0: [f64; 3] = [69.9, 100.7, 100.6];
pub(crate) const LB_KG: f64 = 0.45359237;
pub(crate) const OMS_LOAD_LB: [f64; 2] = [7701.0 + 4660.0, 7707.0 + 4640.0];
pub(crate) const OMS_GAUGE_FULL_LB: f64 = 12950.0;
pub(crate) const OMS_THRUST_N: f64 = 6087.0 * LBF_N;
pub(crate) const OMS_ISP_S: f64 = 10136.8 * 0.3048 / G0;
pub(crate) const OMS_SLEW_DEG_S: f64 = 5.0;
pub(crate) const OMS_CANT_P: f64 = 0.276053;
pub(crate) const OMS_CANT_Y: f64 = 0.113446;
pub(crate) const OMS_TAILOFF_S: f64 = 2.0 * 0.398;
pub(crate) const OMS_XYZ: [[f64; 3]; 2] = [[1518.0, -88.0, 492.0], [1518.0, 88.0, 492.0]];

// The pad, the ET and the SRBs (vehdyn.c THE ASCENT).
pub(crate) const PAD_LAT_RAD_DEFAULT: f64 = 0.49931150;
pub(crate) const PAD_LON_RAD_DEFAULT: f64 = -1.4068068;
pub(crate) const PAD_ALT_M_DEFAULT: f64 = 62.0;
pub(crate) const PAD_AZ_DEG_DEFAULT: f64 = 0.0;
pub(crate) const NB_XO: f64 = 404.5;
pub(crate) const NB_YO: f64 = -0.8;
pub(crate) const NB_ZO: f64 = 422.6;
pub(crate) const ET_AXIS_ZO: f64 = 63.5;
pub(crate) const ET_INERT_XO: f64 = 525.0;
pub(crate) const ET_LO2_XO: f64 = 59.0;
pub(crate) const ET_LH2_XO: f64 = 869.0;
pub(crate) const ET_RADIUS_M: f64 = 4.2;
pub(crate) const SRB_YO: f64 = 250.5;
pub(crate) const SRB_AXIS_ZO: f64 = 63.5;
pub(crate) const SRB_XO: f64 = 975.0;
pub(crate) const SRB_NOZ_XO: f64 = 1669.5;
pub(crate) const SRB_AE_M2: f64 = 16660.0 * IN_M * IN_M;
pub(crate) const SRB_RADIUS_M: f64 = 1.85;
pub(crate) const ME_XYZ: [[f64; 3]; 3] = [[1445.0, 0.0, 443.0], [1468.17, -53.0, 342.64], [1468.17, 53.0, 342.64]];
pub(crate) const ME_CANT_P: [f64; 3] = [16.0, 10.0, 10.0];
pub(crate) const ME_CANT_Y: [f64; 3] = [0.0, 3.5, -3.5];
pub(crate) const ME_TVAC_N: f64 = 470000.0 * LBF_N;
pub(crate) const ME_AE_M2: f64 = 6461.0 * IN_M * IN_M;
pub(crate) const ME_LIM_P: f64 = 10.5;
pub(crate) const ME_LIM_Y: f64 = 8.5;
pub(crate) const SRB_LIM: f64 = 5.0;
pub(crate) const TVC_RATE_DEG_S: f64 = 10.0;
pub(crate) const ASC_SREF_M2: f64 = 2690.0 * 0.09290304;
pub const ASC_NONE: i32 = 0;
pub const ASC_PAD: i32 = 1;
pub const ASC_STACK: i32 = 2;
pub const ASC_ORB_ET: i32 = 3;

pub(crate) const APU_ASCENT_LB: f64 = 3.0 * 49.0 * 858.0 / (287.0 + 858.0);
pub(crate) const WSB_ASCENT_LB: f64 = 3.6 + 2.8 + 4.2;
pub(crate) const ASCENT_END_S: f64 = 858.0;
pub(crate) const WSB_START_S: f64 = 539.0;
pub(crate) const STEP_S: f64 = 0.005;

// aerosurfaces
pub const SURF_N: usize = 6;
pub(crate) const SURF_RATE: [f64; SURF_N] = [20.0, 20.0, 20.0, 20.0, 10.0, 14.0];
pub(crate) const SURF_MIN: [f64; SURF_N] = [-35.0, -35.0, -35.0, -35.0, 0.0, -27.1];
pub(crate) const SURF_MAX: [f64; SURF_N] = [20.0, 20.0, 20.0, 20.0, 98.6, 27.1];
pub(crate) const BF_RATE_DEG_S: f64 = 1.3;
pub(crate) const BF_MIN: f64 = -11.7;
pub(crate) const BF_MAX: f64 = 22.5;
pub(crate) const EA_ALT_M: f64 = 130000.0;
pub(crate) const CYB_FRAC: f64 = 0.4;
pub(crate) const EA_CREF_M: f64 = 474.8 * IN_M;
pub(crate) const EA_BREF_M: f64 = 936.68 * IN_M;

// landing gear, ground, chute
pub(crate) const GEAR_N: usize = 3;
#[derive(Clone, Copy)]
pub struct GearPt {
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
    pub k: f64,
    pub c: f64,
    pub stroke: f64,
}
pub(crate) const GEAR: [GearPt; GEAR_N] = [
    GearPt { xo: 1157.9, yo: -135.0, zo: 153.7, k: 11000.0 * LBF_N / IN_M, c: 20000.0 * LBF_N / 0.3048, stroke: 16.0 * IN_M },
    GearPt { xo: 1157.9, yo: 135.0, zo: 153.7, k: 11000.0 * LBF_N / IN_M, c: 20000.0 * LBF_N / 0.3048, stroke: 16.0 * IN_M },
    GearPt { xo: 410.0, yo: 0.0, zo: 180.0, k: 3750.0 * LBF_N / IN_M, c: 6500.0 * LBF_N / 0.3048, stroke: 22.0 * IN_M },
];
pub(crate) const MU_ROLL: f64 = 0.025;
pub(crate) const MU_BRAKE: f64 = 0.25;
pub(crate) const MU_SIDE: f64 = 0.5;
pub(crate) const SLIP_MS: f64 = 0.5;
pub(crate) const CHUTE_REEF_FT2: f64 = 90.0;
pub(crate) const CHUTE_FULL_FT2: f64 = 550.0;
pub(crate) const CHUTE_XO: f64 = 1600.0;
pub(crate) const CHUTE_ZO: f64 = 550.0;
pub(crate) const PROBE_TRAVEL_S: f64 = 10.0;
pub(crate) const GEAR_DEPLOY_S: f64 = 6.0;
pub(crate) const HW_GEAR_ARM: u32 = 0x8000;
pub(crate) const HW_GEAR_DN: u32 = 0x4000;
pub(crate) const HW_CHUTE_ARM: u32 = 0x2000;
pub(crate) const HW_CHUTE_DPY: u32 = 0x1000;
pub(crate) const HW_CHUTE_JETT: u32 = 0x0800;
pub(crate) const HW_BRAKES_ON: u32 = 0x0400;
pub(crate) const HW_BRAKES_OFF: u32 = 0x0200;
pub(crate) const HW_ADP_L_DEPLOY: u32 = 0x0100;
pub(crate) const HW_ADP_R_DEPLOY: u32 = 0x0080;
pub(crate) const HW_ADP_L_STOW: u32 = 0x0040;
pub(crate) const HW_ADP_R_STOW: u32 = 0x0020;

// docking
pub const DOCK_FREE: i32 = 0;
pub const DOCK_CAPTURED: i32 = 1;
pub(crate) const ODS_XO: f64 = 649.0;
pub(crate) const ODS_ZO_READY: f64 = 475.75;
pub(crate) const ODS_ZO_MATED: f64 = 460.0;
pub(crate) const CATCH_M: f64 = 0.50;
pub(crate) const DOCK_NEAR_M: f64 = 5.0;
pub(crate) const CLOSE_MAX_FPS: f64 = 0.20;
pub(crate) const CLOSE_SPEC_FPS: f64 = 0.13;
pub(crate) const LAT_MAX_IN: f64 = 4.2;
pub(crate) const ANG_LIM_DEG: f64 = 4.0;
pub(crate) const APDS_ZO_FORWARD: f64 = 480.0;
pub(crate) const APDS_ZO_INITIAL: f64 = ODS_ZO_READY;
pub(crate) const APDS_ZO_HOOK: f64 = 461.0;
pub(crate) const APDS_ZO_FINAL: f64 = ODS_ZO_MATED;
pub(crate) const APDS_RING_IPS: f64 = (APDS_ZO_INITIAL - APDS_ZO_HOOK) / 195.0;
pub(crate) const APDS_PB_HOLD_S: f64 = 1.0;
pub(crate) const APDS_HOOK_S: f64 = 140.0;
pub(crate) const APDS_SEAL_S: f64 = 90.0;
pub(crate) const APDS_UNHOOK_S: f64 = 127.0;
pub(crate) const APDS_UNHOOK_REL_S: f64 = 10.0;
pub(crate) const APDS_DAMP_DELAY_S: f64 = 5.0;
pub(crate) const APDS_DAMP_MAX_S: f64 = 300.0;
pub(crate) const APDS_ALIGN_TAU_S: f64 = 15.0;
pub const APDS_SW_CPP: u16 = 0xe000;
pub const APDS_SW_DS: u16 = 0x0380;
pub(crate) const HOOKS_OPEN: i32 = 0;
pub(crate) const HOOKS_CLOSING: i32 = 1;
pub(crate) const HOOKS_CLOSED: i32 = 2;
pub(crate) const HOOKS_OPENING: i32 = 3;

// targets
pub(crate) const TGT_MAX: usize = 8;
pub(crate) const TGT_STEP_S: f64 = 10.0;
pub(crate) const TGT_EPOCH_SPAN_S: f64 = 30.0 * 86400.0;
pub(crate) const PASS_EARTH_RATE: f64 = 0.729211514646e-4;
pub(crate) const SAVE_VERSION: f64 = 1.0;
pub(crate) const SND_MAX: usize = 400;
pub(crate) const SND_RANGE_M: f64 = 500000.0;
pub(crate) const HIST_N: usize = 256;

#[derive(Clone, Copy)]
pub struct Jet {
    pub name: &'static str,
    pub mdm: u8, // 'F' forward, 'A' aft
    pub unit: usize,
    pub bit: u16,
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
    pub vernier: bool,
    pub estimated: bool,
    pub fx: f64,
    pub fy: f64,
    pub fz: f64,
}

macro_rules! jet {
    ($n:literal, $m:literal, $u:literal, $b:literal, $xo:literal, $yo:literal, $zo:literal, $v:literal, $e:literal, $fx:literal, $fy:literal, $fz:literal) => {
        Jet { name: $n, mdm: $m as u8, unit: $u, bit: $b, xo: $xo, yo: $yo, zo: $zo, vernier: $v, estimated: $e, fx: $fx, fy: $fy, fz: $fz }
    };
}

pub const JETS: [Jet; VEHDYN_NJETS] = [
    jet!("F1F", 'F', 1, 0x8000, 325.1, -14.0, 390.6, false, true, -875.12, 0.00, 150.87),
    jet!("F1L", 'F', 1, 0x4000, 363.7, -69.6, 366.3, false, false, -20.98, 870.34, 0.52),
    jet!("F1U", 'F', 1, 0x2000, 350.9, -14.1, 413.3, false, false, -31.90, 0.00, 873.49),
    jet!("F1D", 'F', 1, 0x1000, 341.5, -64.6, 357.5, false, false, -24.80, 612.53, -639.37),
    jet!("F2F", 'F', 2, 0x8000, 325.1, 14.0, 390.6, false, true, -875.12, 0.00, 150.87),
    jet!("F2R", 'F', 2, 0x4000, 363.7, 69.6, 366.3, false, true, -20.98, -870.34, 0.52),
    jet!("F2U", 'F', 2, 0x2000, 350.9, 14.1, 413.3, false, false, -31.90, 0.00, 873.49),
    jet!("F2D", 'F', 2, 0x1000, 341.5, 64.6, 357.5, false, false, -24.80, -612.53, -639.37),
    jet!("F4R", 'F', 3, 0x8000, 365.7, 71.5, 352.2, false, true, -20.98, -870.34, 0.52),
    jet!("F4D", 'F', 3, 0x4000, 355.5, 68.7, 358.4, false, false, -24.80, -612.53, -639.37),
    jet!("F5L", 'F', 3, 0x2000, 328.1, -61.5, 348.4, true, true, -0.80, 17.01, -17.61),
    jet!("F5R", 'F', 3, 0x1000, 328.1, 61.5, 348.4, true, true, -0.80, -17.01, -17.61),
    jet!("F3F", 'F', 4, 0x8000, 325.1, 0.0, 392.6, false, true, -875.12, 0.00, 150.87),
    jet!("F3L", 'F', 4, 0x4000, 365.7, -71.5, 352.2, false, false, -20.98, 870.34, 0.52),
    jet!("F3U", 'F', 4, 0x2000, 350.9, 0.0, 414.2, false, false, -31.90, 0.00, 873.49),
    jet!("F3D", 'F', 4, 0x1000, 355.5, -68.7, 358.4, false, false, -24.80, 612.53, -639.37),
    jet!("L1A", 'A', 1, 0x8000, 1564.6, -137.0, 482.2, false, true, 856.78, 0.00, 151.12),
    jet!("L1L", 'A', 1, 0x4000, 1574.3, -149.5, 456.5, false, true, 1.30, 869.81, -11.74),
    jet!("L1U", 'A', 1, 0x2000, 1555.2, -123.9, 498.9, false, false, 0.00, 39.33, 871.13),
    jet!("R1A", 'A', 1, 0x1000, 1564.6, 137.0, 482.2, false, true, 856.78, 0.00, 151.12),
    jet!("R1R", 'A', 1, 0x0800, 1561.3, 149.5, 456.5, false, true, 1.30, -869.81, -11.74),
    jet!("R1U", 'A', 1, 0x0400, 1555.2, 123.9, 498.9, false, false, 0.00, -39.33, 871.13),
    jet!("L5D", 'A', 1, 0x0200, 1568.8, -109.1, 419.7, true, true, 3.91, 4.34, -13.05),
    jet!("L5L", 'A', 1, 0x0100, 1565.0, -149.9, 459.0, true, true, 0.00, 23.99, -0.60),
    jet!("L3A", 'A', 2, 0x8000, 1564.6, -137.0, 467.2, false, true, 856.78, 0.00, 151.12),
    jet!("L3L", 'A', 2, 0x4000, 1561.3, -149.5, 456.5, false, false, 1.30, 869.81, -11.74),
    jet!("L3D", 'A', 2, 0x2000, 1558.0, -113.0, 434.5, false, false, 196.01, 305.11, -588.66),
    jet!("R3A", 'A', 2, 0x1000, 1564.6, 137.0, 467.2, false, true, 856.78, 0.00, 151.12),
    jet!("R3R", 'A', 2, 0x0800, 1548.3, 149.5, 456.5, false, false, 1.30, -869.81, -11.74),
    jet!("R3D", 'A', 2, 0x0400, 1558.0, 113.0, 434.5, false, false, 196.01, -305.11, -588.66),
    jet!("R5R", 'A', 2, 0x0200, 1565.0, 149.9, 459.0, true, true, 0.00, -23.99, -0.60),
    jet!("R5D", 'A', 2, 0x0100, 1568.8, 109.1, 419.7, true, true, 3.91, -4.34, -13.05),
    jet!("L2L", 'A', 3, 0x8000, 1548.3, -149.5, 456.5, false, false, 1.30, 869.81, -11.74),
    jet!("L2U", 'A', 3, 0x4000, 1542.2, -123.9, 498.9, false, false, 0.00, 39.33, 871.13),
    jet!("L2D", 'A', 3, 0x2000, 1544.9, -113.9, 456.1, false, false, 196.01, 305.11, -588.66),
    jet!("R2R", 'A', 3, 0x1000, 1535.4, 149.5, 456.5, false, false, 1.30, -869.81, -11.74),
    jet!("R2U", 'A', 3, 0x0800, 1542.2, 123.9, 498.9, false, false, 0.00, -39.33, 871.13),
    jet!("R2D", 'A', 3, 0x0400, 1544.9, 113.9, 456.1, false, false, 196.01, -305.11, -588.66),
    jet!("L4L", 'A', 4, 0x8000, 1535.3, -149.5, 456.5, false, false, 1.30, 869.81, -11.74),
    jet!("L4U", 'A', 4, 0x4000, 1529.2, -123.9, 498.9, false, false, 0.00, 39.33, 871.13),
    jet!("L4D", 'A', 4, 0x2000, 1532.0, -114.5, 429.3, false, false, 196.01, 305.11, -588.66),
    jet!("R4R", 'A', 4, 0x1000, 1522.3, 149.5, 456.5, false, false, 1.30, -869.81, -11.74),
    jet!("R4U", 'A', 4, 0x0800, 1529.2, 123.9, 498.9, false, false, 0.00, -39.33, 871.13),
    jet!("R4D", 'A', 4, 0x0400, 1532.0, 114.5, 429.3, false, false, 196.01, 305.11, -588.66),
];

pub(crate) const TANK_XYZ: [[f64; 3]; NMOD] = [
    [375.0, 0.0, 400.0],
    [1510.0, -105.0, 465.0],
    [1510.0, 105.0, 465.0],
    [1400.0, -88.0, 480.0],
    [1400.0, 88.0, 480.0],
];

// SRB thrust-time table (s, Mlbf), the RSRM population nominal at 60 F.
pub(crate) const SRB_T: [[f64; 2]; 52] = [
    [0.0, 0.0], [0.3, 3.132], [1.0, 3.134], [3.0, 3.145], [5.0, 3.199], [7.0, 3.251],
    [10.0, 3.282], [15.0, 3.294], [20.0, 3.312], [21.0, 3.312], [22.0, 3.289], [25.0, 3.125],
    [30.0, 2.925], [35.0, 2.764], [40.0, 2.618], [45.0, 2.507], [48.0, 2.441], [50.0, 2.382],
    [52.0, 2.363], [55.0, 2.382], [60.0, 2.447], [65.0, 2.503], [70.0, 2.553], [75.0, 2.575],
    [77.0, 2.576], [78.0, 2.572], [80.0, 2.524], [85.0, 2.388], [88.0, 2.281], [90.0, 2.207],
    [92.0, 2.183], [95.0, 2.115], [100.0, 1.980], [105.0, 1.803], [108.0, 1.718], [110.0, 1.652],
    [111.0, 1.566], [112.0, 1.435], [113.0, 1.257], [114.0, 1.033], [115.0, 0.824],
    [116.0, 0.660], [117.0, 0.537], [118.0, 0.433], [119.0, 0.350], [120.0, 0.272],
    [121.0, 0.200], [122.0, 0.146], [123.0, 0.103], [124.0, 0.074], [125.0, 0.049],
    [127.0, 0.0],
];

pub(crate) const CA_TAB: [[f64; 2]; 23] = [
    [0.0, 0.085], [0.3, 0.100], [0.4, 0.111], [0.6, 0.113], [0.74, 0.122],
    [0.83, 0.137], [0.89, 0.151], [0.95, 0.171], [0.97, 0.209], [1.03, 0.239],
    [1.08, 0.255], [1.15, 0.268], [1.21, 0.286], [1.3, 0.290], [1.7, 0.293],
    [2.0, 0.287], [2.2, 0.258], [2.42, 0.252], [2.7, 0.239], [3.0, 0.231],
    [3.35, 0.217], [3.6, 0.211], [10.0, 0.211],
];
pub(crate) const CAB_TAB: [[f64; 2]; 24] = [
    [0.0, 0.23], [0.3, 0.23], [0.41, 0.180], [0.53, 0.162], [0.62, 0.153],
    [0.74, 0.151], [0.83, 0.161], [0.89, 0.206], [0.95, 0.195], [0.97, 0.168],
    [1.03, 0.140], [1.15, 0.118], [1.3, 0.081], [1.43, 0.064], [1.61, 0.040],
    [1.86, 0.026], [2.0, 0.021], [2.23, 0.010], [2.42, -0.004], [2.7, -0.013],
    [3.0, -0.017], [3.35, -0.025], [3.7, -0.036], [10.0, -0.036],
];
pub(crate) const CABF_TAB: [[f64; 2]; 21] = [
    [0.0, 0.094], [10000.0, 0.087], [15000.0, 0.074], [20000.0, 0.067], [25000.0, 0.080], [30000.0, 0.061],
    [35000.0, 0.039], [40000.0, 0.022], [45000.0, 0.006], [50000.0, -0.006], [60000.0, -0.024],
    [70000.0, -0.039], [80000.0, -0.050], [90000.0, -0.060], [100000.0, -0.072], [110000.0, -0.092],
    [120000.0, -0.120], [130000.0, -0.153], [140000.0, -0.198], [150000.0, -0.283], [160000.0, -0.387],
];
pub(crate) const CNA_TAB: [[f64; 2]; 8] = [
    [0.0, 0.059], [0.6, 0.059], [1.0, 0.066], [1.3, 0.066],
    [2.0, 0.055], [3.0, 0.045], [4.0, 0.040], [10.0, 0.040],
];
pub(crate) const AL0_TAB: [[f64; 2]; 11] = [
    [0.0, -0.8], [0.8, -0.8], [0.95, -0.4], [1.05, 0.2],
    [1.4, 0.2], [1.8, 0.8], [2.1, 0.9], [2.5, 2.2],
    [3.0, 2.6], [3.6, 2.95], [10.0, 2.95],
];

// The 1963 Patrick AFB reference atmosphere (JSC-08964 App. A, IOP 5).
pub(crate) const PAT_H: [f64; 55] = [
    0.0, 250.0, 500.0, 750.0, 1000.0, 1250.0, 1500.0, 1750.0, 2000.0, 2250.0, 2500.0, 2750.0, 3000.0, 3500.0, 4000.0, 4500.0,
    5000.0, 6000.0, 7000.0, 8000.0, 9000.0, 10000.0, 11000.0, 12000.0, 13000.0, 14000.0, 15000.0, 16000.0, 17000.0,
    18000.0, 19000.0, 20000.0, 22000.0, 24000.0, 26000.0, 28000.0, 30000.0, 32000.0, 34000.0, 36000.0, 38000.0, 40000.0,
    42000.0, 44000.0, 46000.0, 48000.0, 50000.0, 52000.0, 54000.0, 56000.0, 58000.0, 60000.0, 62000.0, 64000.0, 66000.0,
];
pub(crate) const PAT_P: [f64; 55] = [
    1017.0147, 988.29373, 960.22651, 932.80664, 906.03418, 879.89596, 854.38573, 829.49430,
    805.21168, 781.52728, 758.43002, 735.90840, 713.95065, 671.67869, 631.51745, 593.37050,
    557.14348, 490.09912, 429.67959, 375.32040, 326.49869, 282.77555, 243.73144, 209.09281,
    178.61068, 151.99026, 128.92856, 109.11841, 92.252642, 78.097365, 66.260092, 56.315652,
    40.899191, 29.918759, 22.038159, 16.327363, 12.146273, 9.0905080, 6.8429914, 5.1807184,
    3.9447995, 3.0209180, 2.3262411, 1.8004513, 1.3994781, 1.0910568, 0.85180215, 0.66393197,
    0.51553130, 0.39852059, 0.30651143, 0.23442082, 0.17818466, 0.13454170, 0.10086976,
];
pub(crate) const PAT_RHO: [f64; 55] = [
    1.1835467, 1.1573534, 1.1312045, 1.1051789, 1.0793462, 1.0537666, 1.0284922, 1.0035670,
    0.97902601, 0.95490, 0.93122447, 0.90800345, 0.88525681, 0.84122243, 0.79915662,
    0.75904647, 0.72084275, 0.64983435, 0.58535153, 0.52651817, 0.47249382, 0.42255460,
    0.37638429, 0.33302120, 0.29232218, 0.25432637, 0.21920326, 0.18717685, 0.15845601,
    0.13239218, 0.11096236, 0.093193799, 0.066193250, 0.047478898, 0.034382489, 0.025119029,
    0.018334060, 0.013457797, 0.0099301028, 0.0073654170, 0.0054934199, 0.0041220200,
    0.0031134715, 0.0023684559, 0.0018151546, 0.0014015768, 0.0010965534, 0.00086526723,
    0.00068253221, 0.00053756684, 0.00042227457, 0.00033048920, 0.00025745233, 0.00019944483,
    0.00015352539,
];

pub(crate) const J2000_TO_M50: [[f64; 3]; 3] = [
    [0.9999256782, 0.0111820610, 0.0048579479],
    [-0.0111820611, 0.9999374784, -0.0000271474],
    [-0.0048579477, -0.0000271765, 0.9999881997],
];

#[derive(Clone, Copy)]
pub struct Oms {
    pub fire: bool,
    pub powered: bool,
    pub cmd: [f64; 2],
    pub pos: [f64; 2],
    pub on_sec: f64,
    pub tail: f64,
}

#[derive(Clone, Copy, Default)]
pub struct Hist {
    pub t: f64,
    pub r: [f64; 3],
    pub v: [f64; 3],
}

#[derive(Clone, Copy)]
pub struct Dock {
    pub state: i32,
    pub k: i32,
    pub t0: f64,
    pub p_cap: [f64; 3],
    pub q_cap: [f64; 4],
    pub q_hm: [f64; 4],
    pub touching: bool,
    pub mated: bool,
    pub p_prev: [f64; 3],
    pub q_prev: [f64; 4],
    pub t_prev: f64,
    pub contacts: i32,
    pub away: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Apds {
    pub sw: u16,
    pub pb_down: u16,
    pub pb_t: [f64; 16],
    pub on: bool,
    pub circ_prot_off: bool,
    pub pyro_prot_off: bool,
    pub ring: f64,
    pub drive: i32,
    pub drive_stop_t: f64,
    pub fixers_off: bool,
    pub dampers: bool,
    pub damp_t0: f64,
    pub latch_t: f64,
    pub latches_open: bool,
    pub hooks: i32,
    pub hook_t0: f64,
    pub contact_t: f64,
    pub capture_t: f64,
    pub alpha: f64,
    pub undock_complete: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Tgt {
    pub norad: i32,
    pub rel: bool,
    pub off: [f64; 3],
    pub lvlh: bool,
    pub q: [f64; 4],
    pub bc: f64,
    pub epoch: f64,
    pub r: [f64; 3],
    pub v: [f64; 3],
    pub t: f64,
    pub placed: bool,
    pub port: bool,
    pub port_b: [f64; 3],
    pub port_ax: [f64; 3],
    pub port_up: [f64; 3],
}

/// The environment, read once at construction (the stock envcache latches
/// every answer at its first use; the environment never changes).
#[derive(Default)]
pub struct Env {
    pub vars: BTreeMap<String, String>,
}

impl Env {
    pub fn from_process() -> Env {
        Env { vars: std::env::vars().collect() }
    }
    pub(crate) fn get(&self, k: &str) -> Option<&str> {
        self.vars.get(k).map(|s| s.as_str())
    }
}

pub struct VehDyn {
    // physics
    pub st: PhysState,
    pub(crate) phys: PhysEnv,
    pub(crate) eiu: Eiu,
    pub(crate) mec: Mec,
    pub(crate) env: Env,
    pub enabled: bool,
    // clock
    pub gmt_zero: f64,
    pub unix_zero: f64,
    pub restored_gmt: f64,
    pub have_time: bool,
    pub fire_changes: i64,
    // recent past
    pub hist: [Hist; HIST_N],
    pub hist_head: usize,
    pub hist_count: usize,
    // propellant and mass
    pub prop: [f64; NMOD],
    pub cg_b: [f64; 3],
    pub dry_kg: f64,
    // jets
    pub on: [bool; VEHDYN_NJETS],
    pub on_sec: [f64; VEHDYN_NJETS],
    pub jet_age: [f64; VEHDYN_NJETS],
    pub jet_delay: f64,
    pub aft_from_oms: [[bool; 2]; 2],
    pub sensed_dv: [f64; 3],
    // OMS
    pub oms: [Oms; 2],
    // ascent
    pub asc: i32,
    pub et_lo2: f64,
    pub et_lh2: f64,
    pub srb_prop: f64,
    pub srb_ign_t: f64,
    pub tvc_cmd: [[f64; 2]; 5],
    pub tvc_pos: [[f64; 2]; 5],
    pub tvc_sign: [f64; 4],
    pub pad_az: f64,
    pub pad_r: [f64; 3],
    pub pad_cbe: [[f64; 3]; 3],
    pub pad_lat_rad: f64,
    pub pad_lon_rad: f64,
    pub pad_alt_m: f64,
    pub sf_b: [f64; 3],
    pub aero_al: f64,
    pub aero_be: f64,
    pub aero_q: f64,
    pub aero_fb: [f64; 3],
    pub bud_thrust: f64,
    pub bud_thrust_along: f64,
    pub bud_drag: f64,
    pub bud_grav: f64,
    pub fl: FltParams,
    pub fl_done: bool,
    pub base_ofp: i32,
    pub cna_scale: f64,
    pub delh_m: f64,
    pub delh_init: bool,
    // aerosurfaces / entry
    pub surf_cmd: [f64; SURF_N],
    pub surf_pos: [f64; SURF_N],
    pub bf_pos: f64,
    pub bf_drive: i32,
    pub aero_on: bool,
    pub ea_mach: f64,
    pub ea_cn: f64,
    pub ea_ca: f64,
    pub ea_cm: f64,
    pub pat_use: i32,
    pub pat_ratio: f64,
    // landing
    pub gear_armed: bool,
    pub gear_deploying: bool,
    pub chute_armed: bool,
    pub chute_out: bool,
    pub chute_gone: bool,
    pub chute_jett_early: bool,
    pub gear_pos: f64,
    pub chute_out_t: f64,
    pub wow_main: [i32; 2],
    pub wow_nose: i32,
    pub nws_deg: f64,
    pub brakes_on: bool,
    pub toe_l: f64,
    pub toe_r: f64,
    pub toe_used: bool,
    pub probe_pos: [f64; 2],
    pub probe_drive: [i32; 2],
    pub ground_ft: f64,
    pub ground_provider: Option<fn(f64) -> f64>,
    pub belly_warned: bool,
    // docking and the APDS
    pub dock: Dock,
    pub apds: Apds,
    // targets
    pub tgt: [Tgt; TGT_MAX],
    pub tgt_n: i32,
    pub start_rel_pending: bool,
    pub start_rel_norad: i32,
    pub start_rel: [f64; 6],
    pub start_rel_unix: f64,
    pub start_rel_keep_att: bool,
    // sounding
    pub snd_n: i32,
    pub snd_z: Vec<f64>,
    pub snd_lnp: Vec<f64>,
    pub snd_tv: Vec<f64>,
    pub snd_we: Vec<f64>,
    pub snd_wn: Vec<f64>,
    pub snd_stn: [f64; 3],
    pub snd_stn_known: bool,
    pub snd_t_was: f64,
    pub snd_was: bool,
}

#[derive(Clone, Copy)]
pub struct FltParams {
    pub et_lo2_lb: f64,
    pub et_lh2_lb: f64,
    pub srb_inert_lb: f64,
    pub pc50: f64,
    pub isp: f64,
    pub et_inert_lb: f64,
    pub srb_isp: f64,
    pub srb_imp: f64,
    pub srb_gate: [f64; 3],
}

impl Default for FltParams {
    fn default() -> Self {
        FltParams {
            et_lo2_lb: 1381587.0,
            et_lh2_lb: 231218.0,
            srb_inert_lb: 189069.0,
            pc50: 120.13,
            isp: 452.07,
            et_inert_lb: 58500.0,
            srb_isp: 268.4,
            srb_imp: 1.0,
            srb_gate: [1.0, 1.0, 1.0],
        }
    }
}

/// strtod's leading-number semantics over a &str (the goldens use plain
/// decimals; "inf"/hex forms would need more of strtod).
/// shortcut: decimal-only; upgrade if a flight file ever feeds hex floats.
pub(crate) fn atof(s: &str) -> f64 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut end = 0;
    if end < b.len() && (b[end] == b'+' || b[end] == b'-') {
        end += 1;
    }
    let d = end;
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    if end < b.len() && b[end] == b'.' {
        end += 1;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
    }
    if end == d {
        return 0.0;
    }
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut e2 = end + 1;
        if e2 < b.len() && (b[e2] == b'+' || b[e2] == b'-') {
            e2 += 1;
        }
        let e0 = e2;
        while e2 < b.len() && b[e2].is_ascii_digit() {
            e2 += 1;
        }
        if e2 != e0 {
            end = e2;
        }
    }
    t[..end].parse::<f64>().unwrap_or(0.0)
}

impl VehDyn {
    pub fn new() -> VehDyn {
        Self::with_env(Env::from_process())
    }
    pub fn with_env(env: Env) -> VehDyn {
        let e = env.get("YAGPC_VEHDYN").unwrap_or("");
        let enabled = !e.is_empty()
            && e != "0"
            && !e.eq_ignore_ascii_case("off")
            && !e.eq_ignore_ascii_case("no")
            && !e.eq_ignore_ascii_case("false");
        let mut v = VehDyn {
            st: PhysState::default(),
            phys: PhysEnv::new(),
            eiu: Eiu::default(),
            mec: Mec::new(),
            env,
            enabled,
            gmt_zero: -1.0,
            unix_zero: -1.0,
            restored_gmt: -1.0,
            have_time: false,
            fire_changes: 0,
            hist: [Hist::default(); HIST_N],
            hist_head: 0,
            hist_count: 0,
            prop: [0.0; NMOD],
            cg_b: [0.0; 3],
            dry_kg: DRY_MASS_KG,
            on: [false; VEHDYN_NJETS],
            on_sec: [0.0; VEHDYN_NJETS],
            jet_age: [0.0; VEHDYN_NJETS],
            jet_delay: -1.0,
            aft_from_oms: [[false; 2]; 2],
            sensed_dv: [0.0; 3],
            oms: [Oms { fire: false, powered: false, cmd: [0.0; 2], pos: [0.0; 2], on_sec: 0.0, tail: 0.0 }; 2],
            asc: ASC_NONE,
            et_lo2: 0.0,
            et_lh2: 0.0,
            srb_prop: 0.0,
            srb_ign_t: -1.0,
            tvc_cmd: [[0.0; 2]; 5],
            tvc_pos: [[0.0; 2]; 5],
            tvc_sign: [-1.0, 1.0, -1.0, 1.0],
            pad_az: PAD_AZ_DEG_DEFAULT,
            pad_r: [0.0; 3],
            pad_cbe: [[0.0; 3]; 3],
            pad_lat_rad: PAD_LAT_RAD_DEFAULT,
            pad_lon_rad: PAD_LON_RAD_DEFAULT,
            pad_alt_m: PAD_ALT_M_DEFAULT,
            sf_b: [0.0; 3],
            aero_al: 0.0,
            aero_be: 0.0,
            aero_q: 0.0,
            aero_fb: [0.0; 3],
            bud_thrust: 0.0,
            bud_thrust_along: 0.0,
            bud_drag: 0.0,
            bud_grav: 0.0,
            fl: FltParams::default(),
            fl_done: false,
            base_ofp: -1,
            cna_scale: -1.0,
            delh_m: 0.0,
            delh_init: false,
            surf_cmd: [0.0; SURF_N],
            surf_pos: [0.0; SURF_N],
            bf_pos: 0.0,
            bf_drive: 0,
            aero_on: false,
            ea_mach: 0.0,
            ea_cn: 0.0,
            ea_ca: 0.0,
            ea_cm: 0.0,
            pat_use: -1,
            pat_ratio: 0.0,
            gear_armed: false,
            gear_deploying: false,
            chute_armed: false,
            chute_out: false,
            chute_gone: false,
            chute_jett_early: false,
            gear_pos: 0.0,
            chute_out_t: -1.0,
            wow_main: [0; 2],
            wow_nose: 0,
            nws_deg: 0.0,
            brakes_on: false,
            toe_l: 0.0,
            toe_r: 0.0,
            toe_used: false,
            probe_pos: [0.0; 2],
            probe_drive: [0; 2],
            ground_ft: -1e9,
            ground_provider: None,
            belly_warned: false,
            dock: Dock {
                state: DOCK_FREE,
                k: 0,
                t0: 0.0,
                p_cap: [0.0; 3],
                q_cap: [0.0; 4],
                q_hm: [0.0; 4],
                touching: false,
                mated: false,
                p_prev: [0.0; 3],
                q_prev: [0.0; 4],
                t_prev: -1.0,
                contacts: 0,
                away: false,
            },
            apds: Apds {
                sw: 0,
                pb_down: 0,
                pb_t: [0.0; 16],
                on: false,
                circ_prot_off: false,
                pyro_prot_off: false,
                ring: 0.0,
                drive: 0,
                drive_stop_t: 0.0,
                fixers_off: false,
                dampers: false,
                damp_t0: 0.0,
                latch_t: 0.0,
                latches_open: false,
                hooks: 0,
                hook_t0: 0.0,
                contact_t: 0.0,
                capture_t: 0.0,
                alpha: 0.0,
                undock_complete: false,
            },
            tgt: [Tgt::default(); TGT_MAX],
            tgt_n: -1,
            start_rel_pending: false,
            start_rel_norad: 0,
            start_rel: [0.0; 6],
            start_rel_unix: 0.0,
            start_rel_keep_att: false,
            snd_n: -1,
            snd_z: Vec::new(),
            snd_lnp: Vec::new(),
            snd_tv: Vec::new(),
            snd_we: Vec::new(),
            snd_wn: Vec::new(),
            snd_stn: [0.0; 3],
            snd_stn_known: false,
            snd_t_was: -1e300,
            snd_was: true,
        };
        v.dock_reset();
        // tvc_signs(): "read once"; the instance reads at construction.
        if let Some(sg) = v.env.get("YAGPC_VEHDYN_TVC_SIGNS").map(|s| s.to_string()) {
            for (i, part) in sg.split(',').take(4).enumerate() {
                v.tvc_sign[i] = atof(part);
            }
        }
        v
    }

    pub(crate) fn var(&self, k: &str) -> Option<&str> {
        self.env.get(k)
    }

    // ---- small helpers ----

    /// Orbiter structural inches -> body metres relative to the DRY CG.
    pub(crate) fn to_body(&self, xo: f64, yo: f64, zo: f64) -> [f64; 3] {
        [-(xo - DRY_CG_XO) * IN_M, yo * IN_M, -(zo - DRY_CG_ZO) * IN_M]
    }

    pub(crate) fn jet_axis(&self, j: &Jet) -> [f64; 3] {
        let m = (j.fx * j.fx + j.fy * j.fy + j.fz * j.fz).sqrt();
        [j.fx / m, j.fy / m, j.fz / m]
    }

    pub fn set_aft_rcs_feed(&mut self, pod: i32, group: i32, from_oms: bool) {
        if (0..=1).contains(&pod) && (0..=1).contains(&group) {
            self.aft_from_oms[pod as usize][group as usize] = from_oms;
        }
    }

    pub(crate) fn jet_module(&self, j: &Jet) -> usize {
        if j.mdm == b'F' {
            return 0;
        }
        let pod = if j.name.as_bytes()[0] == b'L' { 0 } else { 1 };
        let group = if j.name.as_bytes()[1] >= b'3' { 1 } else { 0 };
        if self.aft_from_oms[pod][group] {
            // both OMS pods, tied by the crossfeed line: drawn from the fuller
            return if self.prop[3] >= self.prop[4] { 3 } else { 4 };
        }
        1 + pod
    }

    /// The force on the vehicle, PASS's effective magnitude (N).
    pub(crate) fn jet_thrust(&self, j: &Jet) -> f64 {
        (j.fx * j.fx + j.fy * j.fy + j.fz * j.fz).sqrt() * LBF_N
    }
    /// Propellant flow from the NOMINAL thrust.
    pub(crate) fn jet_mdot(&self, j: &Jet) -> f64 {
        let tn = if j.vernier { JET_VER_N } else { JET_PRI_N };
        let isp = if j.vernier { ISP_VER_S } else { ISP_PRI_S };
        tn / (isp * G0)
    }

    pub(crate) fn jet_delay_s(&mut self) -> f64 {
        if self.jet_delay < 0.0 {
            self.jet_delay = self.var("YAGPC_VEHDYN_JET_DELAY_MS").map_or(0.0, |e| atof(e) / 1000.0);
            if self.jet_delay < 0.0 {
                self.jet_delay = 0.0;
            }
        }
        self.jet_delay
    }

    pub(crate) fn hist_push(&mut self) {
        self.hist_head = (self.hist_head + 1) % HIST_N;
        self.hist[self.hist_head].t = self.st.t;
        self.hist[self.hist_head].r = self.st.r;
        self.hist[self.hist_head].v = self.st.v;
        if self.hist_count < HIST_N {
            self.hist_count += 1;
        }
    }

    pub(crate) fn interp(tab: &[[f64; 2]], x: f64) -> f64 {
        if x <= tab[0][0] {
            return tab[0][1];
        }
        for i in 1..tab.len() {
            if x <= tab[i][0] {
                return tab[i - 1][1]
                    + (tab[i][1] - tab[i - 1][1]) * (x - tab[i - 1][0]) / (tab[i][0] - tab[i - 1][0]);
            }
        }
        tab[tab.len() - 1][1]
    }

    pub(crate) fn flight_params(&mut self) {
        if self.fl_done {
            return;
        }
        self.fl_done = true;
        let mut et_lb = 1657445.0f64;
        let mut bias = 954.0f64;
        if let Some(e) = self.var("YAGPC_VEHDYN_ET_LB").map(|s| s.to_string()) {
            et_lb = atof(&e);
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_FUEL_BIAS_LB").map(|s| s.to_string()) {
            bias = atof(&e);
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_ET_INERT_LB").map(|s| s.to_string()) {
            self.fl.et_inert_lb = atof(&e);
        }
        let loaded = et_lb - self.fl.et_inert_lb + 13860.0;
        self.fl.et_lh2_lb = (loaded - bias) / 7.0 + bias;
        self.fl.et_lo2_lb = (loaded - bias) * 6.0 / 7.0;
        if let Some(e) = self.var("YAGPC_VEHDYN_SRB_LB").map(|s| s.to_string()) {
            self.fl.srb_inert_lb = atof(&e) - 1110000.0;
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_SRB_PC50_S").map(|s| s.to_string()) {
            self.fl.pc50 = atof(&e);
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_SSME_ISP").map(|s| s.to_string()) {
            self.fl.isp = atof(&e);
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_SRB_ISP").map(|s| s.to_string()) {
            if atof(&e) > 200.0 {
                self.fl.srb_isp = atof(&e);
            }
        }
        if let Some(e) = self.var("YAGPC_VEHDYN_SRB_IAT").map(|s| s.to_string()) {
            if atof(&e) > 200.0 {
                // a flight's measured total impulse per motor, Mlbf s
                let mut imp = 0.0f64;
                for i in 1..SRB_T.len() {
                    imp += 0.5 * (SRB_T[i][1] + SRB_T[i - 1][1]) * (SRB_T[i][0] - SRB_T[i - 1][0]);
                }
                self.fl.srb_imp = atof(&e) / imp;
                // AND ITS IMPULSE GATES, if given.
                let e20 = self.var("YAGPC_VEHDYN_SRB_I20").map(|s| s.to_string());
                let e60 = self.var("YAGPC_VEHDYN_SRB_I60").map(|s| s.to_string());
                if let (Some(a20), Some(a60)) = (e20, e60) {
                    if atof(&a20) > 10.0 && atof(&a60) > atof(&a20) && atof(&e) > atof(&a60) {
                        let mut i3 = [0.0f64; 3];
                        let dt = 0.01f64;
                        let ts = self.fl.pc50 / 121.0;
                        let mut t = 0.0f64;
                        while t < 140.0 {
                            let f = Self::interp(&SRB_T, t / ts) / ts * dt;
                            i3[if t < 20.0 { 0 } else if t < 60.0 { 1 } else { 2 }] += f;
                            t += dt;
                        }
                        self.fl.srb_gate[0] = atof(&a20) / i3[0];
                        self.fl.srb_gate[1] = (atof(&a60) - atof(&a20)) / i3[1];
                        self.fl.srb_gate[2] = (atof(&e) - atof(&a60)) / i3[2];
                        self.fl.srb_imp = 1.0;
                    }
                }
            }
        }
    }

    pub(crate) fn srb_scale(&self) -> f64 {
        self.fl.srb_imp
    }
    pub(crate) fn srb_tscale(&self) -> f64 {
        self.fl.pc50 / 121.0
    }

    /// An SRB thrust, vacuum, N, at time tau from ignition.
    pub(crate) fn srb_thrust_vac(&self, tau: f64) -> f64 {
        if tau < 0.0 {
            return 0.0;
        }
        let g = self.fl.srb_gate[if tau < 20.0 { 0 } else if tau < 60.0 { 1 } else { 2 }];
        Self::interp(&SRB_T, tau / self.srb_tscale()) * 1e6 * LBF_N * self.srb_scale() * g / self.srb_tscale()
    }

    // ---- heights ----

    pub(crate) fn height_msl_m(&mut self, r: &[f64; 3]) -> f64 {
        if !self.delh_init {
            if let Some(e) = self.var("YAGPC_GEOID_DELH_FT").map(|s| s.to_string()) {
                self.delh_m = atof(&e) * 0.3048;
            }
            self.delh_init = true;
        }
        self.height_m(r) - self.delh_m
    }

    pub(crate) fn height_m(&mut self, r: &[f64; 3]) -> f64 {
        self.geodetic_h_ft(r) * 0.3048
    }

    /// Geodetic height above PASS's ellipsoid, feet (GNKGEO's, f = 1/298.3).
    pub(crate) fn geodetic_h_ft(&mut self, r: &[f64; 3]) -> f64 {
        let p = self.phys.earth_pole();
        let a = 20925741.4698 * 0.3048;
        let f = 1.0 / 298.3;
        let e2 = f * (2.0 - f);
        let z = r[0] * p[0] + r[1] * p[1] + r[2] * p[2];
        let rr = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
        let w = (if rr > z * z { rr - z * z } else { 0.0 }).sqrt();
        let mut lat = z.atan2(w * (1.0 - e2));
        let mut h = 0.0f64;
        for _ in 0..4 {
            let sl = lat.sin();
            let n = a / (1.0 - e2 * sl * sl).sqrt();
            h = w / lat.cos() - n;
            lat = z.atan2(w * (1.0 - e2 * n / (n + h)));
        }
        h / 0.3048
    }

    /// Vertical speed along the geodetic normal of PASS's ellipsoid.
    pub(crate) fn geodetic_up_speed(&self, r: &[f64; 3], vr: &[f64; 3]) -> f64 {
        let p = self.phys.earth_pole();
        let a = 20925741.4698 * 0.3048;
        let b = a * (1.0 - 1.0 / 298.3);
        let k2 = a * a / (b * b) - 1.0;
        let z = r[0] * p[0] + r[1] * p[1] + r[2] * p[2];
        let mut n = [0.0f64; 3];
        let mut nn = 0.0f64;
        let mut vu = 0.0f64;
        for i in 0..3 {
            n[i] = r[i] + k2 * z * p[i];
            nn += n[i] * n[i];
        }
        nn = nn.sqrt();
        for i in 0..3 {
            vu += vr[i] * n[i] / nn;
        }
        vu
    }

    // ---- the atmosphere ----

    pub(crate) fn sounding_load(&mut self) {
        if self.snd_n >= 0 {
            return;
        }
        self.snd_n = 0;
        let path = match self.var("YAGPC_VEHDYN_SOUNDING") {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => return,
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => return,
        };
        let mut last_we = 0.0f64;
        let mut last_wn = 0.0f64;
        for line in text.lines() {
            if (self.snd_n as usize) >= SND_MAX {
                break;
            }
            let fields: Vec<&str> = line.split(|c| c == ',' || c == '\n').collect();
            if fields.len() < 13 {
                continue;
            }
            let (p, zg, t) = (atof(fields[3]), atof(fields[4]), atof(fields[5]));
            // the header or a gap has no leading number
            if !num_start(fields[3]) || !num_start(fields[4]) || !num_start(fields[5]) {
                continue;
            }
            if !self.snd_stn_known {
                let (ea, eb) = (fields[1], fields[2]);
                if num_start(ea) && num_start(eb) {
                    let lon = atof(ea) * VD_PI / 180.0;
                    let lat = atof(eb) * VD_PI / 180.0;
                    self.snd_stn = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
                    self.snd_stn_known = true;
                }
            }
            let w = if num_start(fields[10]) { atof(fields[10]) } else { 0.0 };
            let tv = (t + 273.15) * (1.0 + 0.61 * w / 1000.0);
            let (mut we, mut wn) = (last_we, last_wn);
            if num_start(fields[11]) && num_start(fields[12]) {
                // toward = from + 180
                let dir = atof(fields[11]);
                let spd = atof(fields[12]);
                we = -spd * (dir * VD_PI / 180.0).sin();
                wn = -spd * (dir * VD_PI / 180.0).cos();
                last_we = we;
                last_wn = wn;
            }
            let z = 6356766.0 * zg / (6356766.0 - zg);
            if self.snd_n > 0 && z <= self.snd_z[(self.snd_n - 1) as usize] {
                continue;
            }
            self.snd_z.push(z);
            self.snd_lnp.push((p * 100.0).ln());
            self.snd_tv.push(tv);
            self.snd_we.push(we);
            self.snd_wn.push(wn);
            self.snd_n += 1;
        }
    }

    pub(crate) fn sounding_in_range(&mut self) -> bool {
        if !self.snd_stn_known {
            return true;
        }
        if self.st.t == self.snd_t_was {
            return self.snd_was;
        }
        let m = self.phys.inertial_to_earth(self.st.t);
        let rn = (self.st.r[0] * self.st.r[0] + self.st.r[1] * self.st.r[1] + self.st.r[2] * self.st.r[2]).sqrt();
        if rn <= 0.0 {
            return true;
        }
        let mut c = 0.0f64;
        for i in 0..3 {
            c += self.snd_stn[i] * (m[i][0] * self.st.r[0] + m[i][1] * self.st.r[1] + m[i][2] * self.st.r[2]) / rn;
        }
        self.snd_t_was = self.st.t;
        self.snd_was = (if c > 1.0 { 1.0 } else if c < -1.0 { -1.0 } else { c }).acos() * 6371000.0 <= SND_RANGE_M;
        self.snd_was
    }

    pub(crate) fn sounding_seg(&mut self, mut h: f64, f: &mut f64) -> i32 {
        self.sounding_load();
        if self.snd_n < 2 || h >= self.snd_z[(self.snd_n - 1) as usize] {
            return -1;
        }
        if !self.sounding_in_range() {
            return -1;
        }
        if h < self.snd_z[0] {
            h = self.snd_z[0];
        }
        let mut i = 0usize;
        while i < self.snd_n as usize - 2 && h > self.snd_z[i + 1] {
            i += 1;
        }
        *f = (h - self.snd_z[i]) / (self.snd_z[i + 1] - self.snd_z[i]);
        i as i32
    }

    pub(crate) fn sounding(&mut self, h: f64, rho: &mut f64, temp: &mut f64) -> bool {
        let mut f = 0.0f64;
        let i = self.sounding_seg(h, &mut f) as usize;
        if i == usize::MAX {
            return false;
        }
        let p = (self.snd_lnp[i] + f * (self.snd_lnp[i + 1] - self.snd_lnp[i])).exp();
        *temp = self.snd_tv[i] + f * (self.snd_tv[i + 1] - self.snd_tv[i]);
        *rho = p / (287.05 * *temp);
        true
    }

    pub(crate) fn sounding_wind(&mut self, h: f64, we: &mut f64, wn: &mut f64) {
        let mut f = 0.0f64;
        let i = self.sounding_seg(h, &mut f);
        if i < 0 {
            *we = 0.0;
            *wn = 0.0;
            return;
        }
        let i = i as usize;
        *we = self.snd_we[i] + f * (self.snd_we[i + 1] - self.snd_we[i]);
        *wn = self.snd_wn[i] + f * (self.snd_wn[i + 1] - self.snd_wn[i]);
    }

    pub(crate) fn patrick_use(&mut self) -> bool {
        if self.pat_use < 0 {
            self.pat_use = if self.var("YAGPC_VEHDYN_ATMOS") == Some("us1976") { 0 } else { 1 };
        }
        self.pat_use != 0
    }

    pub(crate) fn patrick(&mut self, mut h: f64, rho: &mut f64, temp: &mut f64) -> bool {
        if !self.patrick_use() || h >= PAT_H[PAT_H.len() - 1] {
            return false;
        }
        if h < 0.0 {
            h = 0.0;
        }
        let mut i = 0usize;
        while i < PAT_H.len() - 2 && h > PAT_H[i + 1] {
            i += 1;
        }
        let f = (h - PAT_H[i]) / (PAT_H[i + 1] - PAT_H[i]);
        let p = ((PAT_P[i]).ln() + f * (PAT_P[i + 1].ln() - PAT_P[i].ln())).exp() * 100.0;
        *rho = (PAT_RHO[i].ln() + f * (PAT_RHO[i + 1].ln() - PAT_RHO[i].ln())).exp();
        *temp = p / (*rho * 287.05);
        true
    }

    pub(crate) fn patrick_in_use(&mut self) -> bool {
        let (mut r, mut t) = (0.0f64, 0.0f64);
        self.patrick(0.0, &mut r, &mut t) // the table answers at 0 m exactly when in use
    }

    /// The model atmosphere: us1976() — the sounding, the Patrick table to
    /// 66 km, the 1976 standard above, blended.
    pub(crate) fn us1976(&mut self, mut h: f64, rho: &mut f64, temp: &mut f64) {
        if self.sounding(h, rho, temp) {
            return;
        }
        if self.patrick(h, rho, temp) {
            return;
        }
        Self::us1976_standard(h, rho, temp);
        if h >= PAT_H[PAT_H.len() - 1] && self.patrick_in_use() {
            if self.pat_ratio == 0.0 {
                let (mut rp, mut tp, mut rs, mut ts) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                self.patrick(PAT_H[PAT_H.len() - 1] - 0.01, &mut rp, &mut tp);
                Self::us1976_standard(PAT_H[PAT_H.len() - 1], &mut rs, &mut ts);
                self.pat_ratio = rp / rs;
            }
            *rho *= 1.0 + (self.pat_ratio - 1.0) * (-(h - PAT_H[PAT_H.len() - 1]) / 8000.0f64).exp();
        }
    }

    /// The vehdyn.h entry point: density at geometric height, kg/m^3.
    pub fn air_density(&mut self, h_m: f64) -> f64 {
        let (mut rho, mut t) = (0.0f64, 0.0f64);
        self.us1976(h_m, &mut rho, &mut t);
        rho
    }

    pub(crate) fn us1976_standard(h: f64, rho: &mut f64, temp: &mut f64) {
        const HB: [f64; 8] = [0.0, 11000.0, 20000.0, 32000.0, 47000.0, 51000.0, 71000.0, 86000.0];
        const LB: [f64; 7] = [-0.0065, 0.0, 0.001, 0.0028, 0.0, -0.0028, -0.002];
        const PB: [f64; 7] = [101325.0, 22632.06, 5474.889, 868.0187, 110.9063, 66.93887, 3.956420];
        const TB: [f64; 7] = [288.15, 216.65, 216.65, 228.65, 270.65, 270.65, 214.65];
        let mut h = h;
        if h < 0.0 {
            h = 0.0;
        }
        if h >= 86000.0 {
            *temp = 186.87;
            *rho = PhysEnv::air_density(h);
            return;
        }
        // layer bases are GEOPOTENTIAL heights; h is geometric
        h = 6356766.0 * h / (6356766.0 + h);
        let mut i = 0usize;
        while i < 6 && h >= HB[i + 1] {
            i += 1;
        }
        let t = TB[i] + LB[i] * (h - HB[i]);
        let p = if LB[i] == 0.0 {
            PB[i] * (-9.80665 * 0.0289644 * (h - HB[i]) / (8.3144598 * TB[i])).exp()
        } else {
            PB[i] * (TB[i] / t).powf(9.80665 * 0.0289644 / (8.3144598 * LB[i]))
        };
        *temp = t;
        *rho = p / (287.053 * t);
    }

    pub fn et_propellant(&self) -> Option<(f64, f64)> {
        if self.asc != ASC_PAD && self.asc != ASC_STACK && self.asc != ASC_ORB_ET {
            return None;
        }
        Some((self.et_lo2, self.et_lh2))
    }

    pub fn srb_ignition_t(&self) -> f64 {
        self.srb_ign_t
    }

    pub fn srb_pc_psia(&mut self) -> f64 {
        if self.asc == ASC_PAD || (self.asc == ASC_STACK && self.srb_ign_t < 0.0) {
            return 14.7;
        }
        if self.asc != ASC_STACK {
            return -1.0;
        }
        let tau = self.st.t - self.srb_ign_t;
        let end = 121.0 * self.srb_tscale();
        let k0 = 914.0 / 3.312e6;
        let k1 = 50.0 / 0.2e6;
        let kk = k0 + (k1 - k0) * (if tau > end { 1.0 } else if tau < 0.0 { 0.0 } else { tau / end });
        let pc = kk * self.srb_thrust_vac(tau) / LBF_N;
        let rr = self.st.r;
        let h = self.height_msl_m(&rr);
        let (mut rho, mut t) = (0.0f64, 0.0f64);
        self.us1976(h, &mut rho, &mut t);
        let pamb = rho * 287.05 * t / 6894.757;
        if pc > pamb {
            pc
        } else {
            pamb
        }
    }

    /// Rotate unit vector u (body) by pitch (toward +Z) and yaw (toward +Y), deg.
    pub(crate) fn deflect(u: &mut [f64; 3], pitch_deg: f64, yaw_deg: f64) {
        let p = pitch_deg * VD_PI / 180.0;
        let y = yaw_deg * VD_PI / 180.0;
        let v = [u[0] - p * u[2] - y * u[1], u[1] + y * u[0], u[2] + p * u[0]];
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        for i in 0..3 {
            u[i] = v[i] / n;
        }
    }

    pub(crate) fn add_force(&self, f: &mut [f64; 3], tau: &mut [f64; 3], fk: &[f64; 3], pb: &[f64; 3]) {
        let r = [pb[0] - self.cg_b[0], pb[1] - self.cg_b[1], pb[2] - self.cg_b[2]];
        tau[0] += r[1] * fk[2] - r[2] * fk[1];
        tau[1] += r[2] * fk[0] - r[0] * fk[2];
        tau[2] += r[0] * fk[1] - r[1] * fk[0];
        for i in 0..3 {
            f[i] += fk[i];
        }
    }

    /// The velocity relative to the air, inertial, m/s.
    pub(crate) fn air_velocity(&mut self, va: &mut [f64; 3]) {
        let mut we = self.phys.earth_pole();
        let rate = self.phys.earth_rate();
        for i in 0..3 {
            we[i] *= rate;
        }
        va[0] = self.st.v[0] - (we[1] * self.st.r[2] - we[2] * self.st.r[1]);
        va[1] = self.st.v[1] - (we[2] * self.st.r[0] - we[0] * self.st.r[2]);
        va[2] = self.st.v[2] - (we[0] * self.st.r[1] - we[1] * self.st.r[0]);
        let mut we_w = 0.0f64;
        let mut wn_w = 0.0f64;
        let rr = self.st.r;
        let h = self.height_msl_m(&rr);
        self.sounding_wind(h, &mut we_w, &mut wn_w);
        if we_w == 0.0 && wn_w == 0.0 {
            return;
        }
        let pole = self.phys.earth_pole();
        let rn = (self.st.r[0] * self.st.r[0] + self.st.r[1] * self.st.r[1] + self.st.r[2] * self.st.r[2]).sqrt();
        let up = [self.st.r[0] / rn, self.st.r[1] / rn, self.st.r[2] / rn];
        let mut e = [
            pole[1] * up[2] - pole[2] * up[1],
            pole[2] * up[0] - pole[0] * up[2],
            pole[0] * up[1] - pole[1] * up[0],
        ];
        let en = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
        for k in 0..3 {
            e[k] /= en;
        }
        let n = [up[1] * e[2] - up[2] * e[1], up[2] * e[0] - up[0] * e[2], up[0] * e[1] - up[1] * e[0]];
        for k in 0..3 {
            va[k] -= we_w * e[k] + wn_w * n[k];
        }
    }

    /// vehdyn_reset(): start over at time t with full tanks, a 400 km
    /// circular orbit and the vehicle at rest.
    pub fn reset(&mut self, t: f64) {
        self.flight_params();
        self.st = PhysState::default();
        self.dock_reset();
        for k in 0..3 {
            self.prop[k] = RCS_LOAD_LB[k] * LB_KG;
        }
        self.prop[3] = OMS_LOAD_LB[0] * LB_KG;
        self.prop[4] = OMS_LOAD_LB[1] * LB_KG;
        {
            let kg = self.var("YAGPC_VEHDYN_ORBITER_KG").map_or(0.0, |e| atof(e));
            let mut p = 0.0f64;
            for k in 0..NMOD {
                p += self.prop[k];
            }
            self.dry_kg = if kg > p + 50000.0 { kg - p } else { DRY_MASS_KG };
        }
        self.propellant_used("YAGPC_VEHDYN_OMS_USED_LB", 3, 2);
        self.propellant_used("YAGPC_VEHDYN_RCS_USED_LB", 0, 3);
        self.oms = [Oms { fire: false, powered: false, cmd: [0.0; 2], pos: [0.0; 2], on_sec: 0.0, tail: 0.0 }; 2];
        self.on = [false; VEHDYN_NJETS];
        self.on_sec = [0.0; VEHDYN_NJETS];
        self.sensed_dv = [0.0; 3];
        self.mass_properties();
        PhysEnv::init_circular(&mut self.st, 6378137.0, 400e3, 51.6 * VD_PI / 180.0, 0.0, 0.0, t);
        {
            // YAGPC_VEHDYN_ORBIT: 4 numbers a circular orbit, 6 any orbit.
            let n = self.var("YAGPC_VEHDYN_ORBIT").map(|e| nums(e, 6)).unwrap_or(0);
            let x = self.var("YAGPC_VEHDYN_ORBIT").map(|e| numvec(e, 6)).unwrap_or([0.0; 8]);
            const D: f64 = VD_PI / 180.0;
            if n == 4 {
                PhysEnv::init_circular(&mut self.st, 6378137.0, x[0] * 1e3, x[1] * D, x[2] * D, x[3] * D, t);
            } else if n == 6 {
                PhysEnv::init_elements(
                    &mut self.st, 6378137.0, x[0] * 1e3, x[1] * 1e3, x[2] * D, x[3] * D, x[4] * D, x[5] * D, t,
                );
            }
        }
        {
            // YAGPC_VEHDYN_ATT=roll,pitch,yaw (deg, yaw-pitch-roll from M50)
            // and YAGPC_VEHDYN_RATE=p,q,r (deg/s).
            let e = self.var("YAGPC_VEHDYN_ATT").map(|s| s.to_string());
            if let Some(s) = &e {
                let x = numvec(s, 3);
                let cnt = nums(s, 3).max(1);
                let (r, p, y) = (x[0], x[1], x[2]);
                let _ = cnt;
                let cr = ((r * VD_PI / 360.0).cos(), (r * VD_PI / 360.0).sin());
                let cp = ((p * VD_PI / 360.0).cos(), (p * VD_PI / 360.0).sin());
                let cy = ((y * VD_PI / 360.0).cos(), (y * VD_PI / 360.0).sin());
                // q = qz(yaw) * qy(pitch) * qx(roll)
                self.st.q[0] = cy.0 * cp.0 * cr.0 + cy.1 * cp.1 * cr.1;
                self.st.q[1] = cy.0 * cp.0 * cr.1 - cy.1 * cp.1 * cr.0;
                self.st.q[2] = cy.0 * cp.1 * cr.0 + cy.1 * cp.0 * cr.1;
                self.st.q[3] = cy.1 * cp.0 * cr.0 - cy.0 * cp.1 * cr.1;
            }
            if let Some(w) = self.var("YAGPC_VEHDYN_RATE").map(|s| s.to_string()) {
                if nums(&w, 3) >= 1 {
                    let x = numvec(&w, 3);
                    self.st.w[0] = x[0] * VD_PI / 180.0;
                    self.st.w[1] = x[1] * VD_PI / 180.0;
                    self.st.w[2] = x[2] * VD_PI / 180.0;
                }
            }
            self.start_rel_keep_att = e.is_some();
        }
        {
            // YAGPC_VEHDYN_START_REL=NORAD,X,Y,Z,XD,YD,ZD[,UNIX]
            self.start_rel_pending = false;
            if let Some(s) = self.var("YAGPC_VEHDYN_START_REL").map(|x| x.to_string()) {
                if !s.is_empty() {
                    let n = nums(&s, 8);
                    if n == 7 || n == 8 {
                        let x = numvec(&s, 8);
                        self.start_rel_pending = true;
                        self.start_rel_norad = x[0] as i32;
                        self.start_rel.copy_from_slice(&x[1..7]);
                        self.start_rel_unix = if n == 8 { x[7] } else { -1.0 };
                    }
                }
            }
        }
        self.asc = ASC_NONE;
        self.phys.set_drag(2.2, 40.0, 220.0, 360.0);
        if let Some(pad) = self.var("YAGPC_VEHDYN_PAD").map(|s| s.to_string()) {
            if !pad.is_empty() && pad != "0" {
                self.pad_init(t);
            }
        }
        self.have_time = true;
        self.fire_changes = 0;
        self.hist_count = 0;
        self.hist_push();
    }

    /// Depletion before a resumed mission segment (lb used, comma list).
    pub(crate) fn propellant_used(&mut self, name: &str, first: usize, count: usize) {
        let text = match self.var(name).map(|s| s.to_string()) {
            Some(t) if !t.is_empty() => t,
            _ => return,
        };
        let mut used = vec![0.0f64; count];
        let mut rest = text.as_str();
        for k in 0..count {
            match parse_lb_list(rest) {
                Some((v, tail)) => {
                    if !v.is_finite() || v < 0.0 || v * LB_KG > self.prop[first + k] {
                        return; // invalid: propellant unchanged
                    }
                    used[k] = v;
                    let mut tail = tail.trim_start_matches(|c| c == ' ' || c == '\t');
                    if k + 1 < count {
                        if !tail.starts_with(',') {
                            return;
                        }
                        tail = &tail[1..];
                    } else if !tail.is_empty() {
                        return;
                    }
                    rest = tail;
                }
                None => return,
            }
        }
        for k in 0..count {
            self.prop[first + k] -= used[k] * LB_KG;
        }
    }
}

/// strtod-like: a leading number and the rest, or None if none starts.
pub(crate) fn parse_lb_list(s: &str) -> Option<(f64, &str)> {
    if !num_start(s) {
        return None;
    }
    Some((atof(s), skip_num(s)))
}

pub(crate) fn num_start(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    i < b.len() && b[i].is_ascii_digit()
}

pub(crate) fn skip_num(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let e0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j != e0 {
            i = j;
        }
    }
    &s[i..]
}

/// sscanf("%lf,%lf,...") style: how many comma-separated numbers parse.
pub(crate) fn nums(s: &str, max: usize) -> usize {
    let mut n = 0;
    let mut rest = s;
    for _ in 0..max {
        match parse_lb_list(rest) {
            Some((_, tail)) => {
                n += 1;
                if tail.is_empty() {
                    break;
                }
                if !tail.starts_with(',') {
                    break;
                }
                rest = &tail[1..];
            }
            None => break,
        }
    }
    n
}

pub(crate) fn numvec(s: &str, n: usize) -> [f64; 8] {
    let mut x = [0.0f64; 8];
    let mut rest = s;
    for slot in x.iter_mut().take(n) {
        match parse_lb_list(rest) {
            Some((v, tail)) => {
                *slot = v;
                rest = if tail.starts_with(',') { &tail[1..] } else { tail };
            }
            None => break,
        }
    }
    x
}

/// q = body -> inertial matrix (physics's qrot basis, vehdyn's qmat_body).
pub fn qmat_body(q: &[f64; 4]) -> [[f64; 3]; 3] {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}
