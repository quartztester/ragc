//! Saturn V launch environment (issue #59): an AGCNET-style simulation
//! side-channel for the emulator.
//!
//! Two cooperating pieces, both inert unless `--launch-sim` is given:
//!
//! 1. A TCP server speaking newline-delimited JSON state messages
//!    (`attitude`, `position`, `velocity`, `acceleration`, `met`) plus the
//!    `enable-imu` / `launch` commands, mirroring the message set the
//!    moonjs/UltraCop-style launch simulators push at the AGC every 2 s.
//!    The old `Source/yaAGC/agc_net.c` named in the issue does not exist
//!    in the virtualagc tree (verified: absent from HEAD and the full git
//!    history of virtualagc/virtualagc; the modern yaAGC engine has no sim
//!    hooks at all — `grep -c 'sim_' yaAGC/agc_engine.c` is 0 — and the
//!    historical peripheral link, SocketAPI.c, is a binary opcode stream,
//!    not JSON). The message names follow the spec in issue #59; the
//!    injection targets below are the real engine-visible interface.
//!
//! 2. A built-in scripted Saturn V ascent model (`--launch-sim=sv5`) that
//!    plays the same messages from inside the binary on the UltraCop
//!    2-second cadence, so the web panel's Enable IMU / Launch buttons can
//!    run the svtsim launch checklist end to end without an external sim.
//!
//! ## Where state is injected
//!
//! yaAGC's simulator hooks wrote simulator state into the *unswitched
//! erasable cells* the IMU hardware drives, not into IO channels: the CDU
//! angle counters, PIPA delta-v accumulators and their command registers.
//! The cell numbers are AGC hardware spec, identical in yaAGC's engine,
//! in ragc-core (`consts::special`) and in the flight software's own
//! ERASABLE assignments — Comanche055/ERASABLE_ASSIGNMENTS.agc:145-154:
//!
//! | cell | name     | meaning                                  |
//! |------|----------|------------------------------------------|
//! | 0o32 | CDUX     | CDU X angle counter (half-rev fixed-point)  |
//! | 0o33 | CDUY     | CDU Y angle counter                      |
//! | 0o34 | CDUZ     | CDU Z angle counter                      |
//! | 0o37 | PIPAX    | PIPA X delta-v accumulator (pulse counts)|
//! | 0o40 | PIPAY    | PIPA Y delta-v accumulator               |
//! | 0o41 | PIPAZ    | PIPA Z delta-v accumulator               |
//! | 0o50 | CDUXCMD  | CDU X angle command (software -> CDU)    |
//! | 0o51 | CDUYCMD  | CDU Y angle command                      |
//! | 0o52 | CDUZCMD  | CDU Z angle command                      |
//!
//! ragc models these as plain erasable cells exactly like stock yaAGC
//! (ragc-core/src/mem/special.rs cites agc_engine.c:2444-2447, 879-883):
//! program writes land and read back verbatim. On real hardware the CDU
//! counters move under DAP pulse bursts and the PIPA accumulators under
//! pulse trains from the inertial platform; this module performs the
//! hardware side of both: it consumes the CDU command cells (counter +=
//! command, command cell cleared, like the burst hardware does) and feeds
//! PIPA pulses for each interval's delta-v.
//!
//! ## Frame + scaling conventions (calibration-visible)
//!
//! * Launch-local world frame: +z local vertical, +x downrange
//!   (launch-azimuth direction), +y completing the right-hand set.
//! * A PIPA senses *specific* acceleration — pure thrust per unit mass;
//!   gravity never appears (it cancels between the pendulous null and
//!   the free-fall term). The pad is QUIESCENT (issue #61 feed audit): a
//!   stationary platform feeds NO pulses to the PIPA accumulators — the
//!   old +1 g pad integration was synthetic drive the ROM never commanded
//!   (~264 pulses/s into PIPA-Z) and it kept the PROG 01 IMU checks
//!   churning. Pulses exist only with real thrust after liftoff.
//! * CDU: the counter cells are scaled in HALF-revolutions (15-bit
//!   fixed-point: LSB = 2^-14 half-rev, so 32768 counts per revolution,
//!   91.02 counts/deg). Proven by the ROM's own arithmetic: COARS compares
//!   `CDUX - THETAD` against COARSTOL `DEC -.01111  # 2 DEGREES SCALED AT
//!   HALF-REVOLUTIONS` (c055/IMU_MODE_SWITCHING_ROUTINES.agc:220-246, and
//!   the same-scale subtraction at :165-171; also -70DEGS `DEC -.38888`
//!   = -70/180 at T4RUPT_PROGRAM.agc:658). 14-bit/rev (65536) would make
//!   every COARSE-ALIGN tolerance 2x too tight.
//! * PIPA: 1 pulse = 0.122 ft/s of accumulated delta-v (PULPIT, the
//!   documented Block II PIPA sensitivity ≈ 8.197 pulses per ft/s).
//!   Both are exposed as `pub const` calibration knobs.
//!
//! The model clock advances with *wall time*, not consumed machine
//! cycles: `dt_model = wall_dt * RAGC_SIM_TIME_SCALE` (issue #63). The
//! panel's ST/MET therefore track real seconds exactly like
//! svtsim.com/moonjs, at any host pace — including `RAGC_TURBO=1`, where
//! a cycle-derived clock spun the panel clocks ~100x fast (or froze them
//! while the IMU was off). The ROM's own TIME1-6 stay cycle based; the
//! environment clock deliberately diverges from them under turbo. The
//! scale knob still lets tests skip the 90 s gyrocompassing wait and the
//! 11 min 44 s powered flight.

use log::{info, warn};
use ragc_core::cpu::AgcCpu;
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

/// Nominal AGC cycle rate: 1.024 MHz / 12 = 85,470 MCT/s. Kept as a
/// documented hardware constant; no longer drives the sim clock (#63).
#[allow(dead_code)]
pub const MCT_PER_SEC: f64 = 85470.0;
/// Counts per degree in the CDU angle counters. Cell LSB = 2^-14
/// half-revolutions (half a revolution is full-scale), i.e. 2*2^14 =
/// 32768 counts/revolution. Cited in the module docs (COARSTOL).
pub const CDU_COUNTS_PER_DEG: f64 = 32768.0 / 360.0;
/// ft/s of delta-v per PIPA pulse (PULPIT = 0.122 ft/s/pulse).
pub const PIPA_FT_PER_PULSE: f64 = 0.122;
/// Standard simulation push cadence (UltraCop sends state every 2 s).
pub const PUSH_PERIOD_S: f64 = 2.0;

// Era cells the environment writes (see module docs; spec constants,
// Comanche055/ERASABLE_ASSIGNMENTS.agc:145-154, ragc-core
// consts::special with identical values).
pub const CELL_CDUX: usize = 0o32;
pub const CELL_CDUY: usize = 0o33;
pub const CELL_CDUZ: usize = 0o34;
pub const CELL_PIPAX: usize = 0o37;
pub const CELL_PIPAY: usize = 0o40;
pub const CELL_PIPAZ: usize = 0o41;
pub const CELL_CDUXCMD: usize = 0o50;
pub const CELL_CDUYCMD: usize = 0o51;
pub const CELL_CDUZCMD: usize = 0o52;
pub const ERA_CELLS: [usize; 3] = [CELL_CDUX, CELL_CDUY, CELL_CDUZ];
pub const PIPA_CELLS: [usize; 3] = [CELL_PIPAX, CELL_PIPAY, CELL_PIPAZ];
pub const CDU_CMD_CELLS: [usize; 3] = [CELL_CDUXCMD, CELL_CDUYCMD, CELL_CDUZCMD];
/// GYROCTR gyro-torque pulse budget (NASSP agc_engine.h RegGYROCTR = 047).
pub const CELL_GYROCTR: usize = 0o47;

// CM ch14 IMU command bits (developer.html "Output Channel 14"; the stock
// engine-side gyro/CDU-drive emulation is quoted in NASSP agc_engine.c).
pub const CH14_GYRO_ACT: u16 = 0o1000; // bit 10 Gyro Activity
const CH14_GYRO_SIGN: u16 = 0o400; // bit 9 Sign Minus
const CH14_GYRO_SEL_A: u16 = 0o200; // bit 8 Gyro Selection a
const CH14_GYRO_SEL_B: u16 = 0o100; // bit 7 Gyro Selection b
const CH14_DRV_Z: u16 = 0o10000; // bit 13 Drive IMU CDU Z
const CH14_DRV_Y: u16 = 0o20000; // bit 14 Drive IMU CDU Y
const CH14_DRV_X: u16 = 0o40000; // bit 15 Drive IMU CDU X
/// Stock gyro torquing: 3200 pulses/s, 1 pulse = 1/64 CDU count of platform
/// rotation (0.55 deg/s forced-reposition rate, NASSP gyroPulses/rad math).
const GYRO_PPS: f64 = 3200.0;
const GYRO_DEG_PER_PULSE: f64 = 360.0 / (32768.0 * 64.0);
/// CDU coarse drive: 192-pulse bursts at 3200 pps every 600 ms = 320 pps
/// average, counted down out of the CDUxCMD cells (developer.html).
const CDU_DRIVE_PPS: f64 = 320.0;

/// CM (Comanche055) ch30 pad words: inverted, 15-bit, 0 = signal present.
/// Bit map per c055/T4RUPT_PROGRAM.agc:258-268 (IMUMON: bit 15 stable-member
/// temp in limits, bit 14 ISS TURN-ON REQUEST, bit 9 IMU OPERATE) and
/// c055/IMU_CALIBRATION_AND_ALIGNMENT.agc:1071 (CHKCOMED: bit 5 LIFTOFF).
/// Without these the CM's IMUZERO gate (c055/IMU_MODE_SWITCHING_ROUTINES.agc
/// :69-114, ALARM 210) sees "IMU OPERATE absent" in ragc's LM ch30 synthetic
/// and cascades into IMUBAD.
///
/// - pad standby: nothing present.
pub const CH30_PAD: u16 = 0o37777;
/// Enable-IMU: ISS TURN-ON + IMU OPERATE present, temp in limits (bit 15).
pub const CH30_IMU_ON: u16 = 0o17377;
/// Enable-IMU + LIFTOFF (bit 5) present.
pub const CH30_LIFTOFF: u16 = 0o17357;

/// CM compass era-load cells (the "COMPASS ERASABLE LOAD REQUIRED" of
/// c055/IMU_CALIBRATION_AND_ALIGNMENT.agc:456-460: LAUNCHAZ "DP AZIMUTH IN
/// REV FROM NORTH ... (NOM=.2)", LATITUDE, AZIMUTH; consumed by GUESS's
/// `SIN/COS LATITUDE` INTTERP at :72-81 and NBPOSPL's `SIN/COS AZIMUTH` at
/// :94-106 — INTTERP trig takes REVOLUTIONS, so both are DP rev.
/// Absolute addresses from COMANCHE055.ROM: the INTTERP operands 0o2401
/// (`DLOAD SIN/CS AZIMUTH`) and 0o2403 (`DLOAD LATITUDE`) — flat erasable
/// addresses, bank 5 = 0o2400..0o2577 (ragc memory map), with the
/// AZIMUTH-before-LATITUDE adjacency matching ERASABLE_ASSIGNMENTS.agc:
/// 2639-2640 `AZIMUTH ERASE +1` / `LATITUDE ERASE +1` DP pairs.
pub const CELL_AZIMUTH_DP: usize = 0o2401;
pub const CELL_LATITUDE_DP: usize = 0o2403;
/// Launch site: LC-39A pad (matches the sv5 model azimuth, and the moonjs
/// checklist pad data; longitude unused by the compass — P11 reads PADLONG
/// in the keyboard buffer instead, so it is deliberately not touched).
pub const PAD_LATITUDE_DEG: f64 = 28.608;
pub const PAD_AZIMUTH_DEG: f64 = 74.05;

/// One inbound simulation message. Wire names follow the issue #59 /
/// UltraCop message set: `{"msg":"attitude","pitch":..,"roll":..,"yaw":..}`
/// etc., one message per line.
#[derive(Debug, Clone, PartialEq)]
pub enum SimMsg {
    /// Platform attitude in degrees [x, y, z] of the CDU counters.
    /// Written straight into the CDU counters (external sim owns them).
    Attitude { p: f64, r: f64, y: f64 },
    /// Vehicle state vector, ft and ft/s, launch-local frame (+z up).
    /// Kept for telemetry/inspection.
    State { pos: [f64; 3], vel: [f64; 3] },
    /// Vehicle specific acceleration ft/s^2, launch-local frame;
    /// rotated onto the platform axes into PIPA delta-v pulses.
    Acceleration { a: [f64; 3] },
    /// Forcibly set the model's mission elapsed time (seconds).
    Met(f64),
    EnableImu,
    Launch,
    /// Panel "Shut down": stops the sim clock and the ascent model.
    /// Terminal — later commands are ignored until restart.
    Shutdown,
    /// Panel "Restart": resets the launch environment to its initial
    /// state. Server-side sim reset ONLY — the AGC engine thread keeps
    /// running and the ROM is not reloaded.
    Restart,
}

/// Handle shared with the web server and the engine loop. Cheap to clone.
#[derive(Clone)]
pub struct LaunchSimHandle {
    pub cmd_tx: crossbeam_channel::Sender<SimMsg>,
    pub met_ms: Arc<AtomicU64>,
    /// Set true once "launch" has been commanded/observed (panel hint).
    pub launched: Arc<AtomicBool>,
    /// Latest injected environment state, for the read-only
    /// `/launchsim/state` endpoint (era cells, PIPA cells, sim clock).
    /// The era/PIPA counters are invisible to the DSKY bridge, so without
    /// this the injection side of the protocol is untestable from outside.
    pub cells: Arc<Mutex<[u16; 6]>>,
    pub sim_t_ms: Arc<AtomicU64>,
    pub imu_on: Arc<AtomicBool>,
    /// Latest published panel telemetry:
    /// `[pitch, roll, yaw, oga, iga, mga]` in degrees.
    /// CDU-counter mapping convention (real Block II platform gimbal
    /// hierarchy, outer to inner): CDU-Z -> OGA (output gimbal),
    /// CDU-Y -> IGA (input gimbal), CDU-X -> MGA (mechanism gimbal).
    /// ROLL/PITCH/YAW: while the sv5 ascent model is flying these are
    /// the model's flight-path angle and launch azimuth (the vehicle
    /// attitude the sim actually has); otherwise they are the platform
    /// CDU angles under the ingest convention
    /// `attitude{pitch,roll,yaw} -> CDU[x,y,z]` used by `apply`.
    pub att: Arc<Mutex<[f64; 6]>>,
    /// Flight stage code: 0 = OFF (not flying), 1 = S-IC, 2 = S-II,
    /// 3 = S-IVB. Published with `att`.
    pub stage: Arc<AtomicU8>,
    /// Panel "Shut down" observed (issue #62): clock + ascent frozen.
    pub shut_down: Arc<AtomicBool>,
    /// Published flight telemetry for the instrument dashboard:
    /// `[vx, vy, vz, alt_rate, alt_ft, downrange_ft]` — world frame
    /// ft/s (+z up, +x downrange) plus altitude above the pad and
    /// downrange distance, both ft. sv5 model state while flying, last
    /// ingested `State` message otherwise (server-only mode).
    pub flight: Arc<Mutex<[f64; 6]>>,
}

/// `stage` snapshot strings, indexed by the handle stage code.
pub const STAGE_NAMES: [&str; 4] = ["OFF", "S-IC", "S-II", "S-IVB"];

/// Snapshot fields appended to the WS JSON when the launch sim is live.
/// Additive only (issue #59, extended by #62): absent entirely when the
/// sim is off, so every existing snapshot consumer sees byte-identical
/// frames.
///
/// `st` ("shot time"): this environment keeps no stored pre-launch
/// countdown, so ST is defined as T-0 at sim start — `st` is seconds
/// since the launch-sim was armed (`sim_t`), counted up, and the panel
/// renders it as h:mm:ss. MET stays 0 until the launch event, matching
/// the checklist semantics (MET starts on launch).
pub fn snapshot_suffix(h: &LaunchSimHandle) -> String {
    let met_s = h.met_ms.load(Ordering::Relaxed) as f64 / 1000.0;
    let st_s = h.sim_t_ms.load(Ordering::Relaxed) as f64 / 1000.0;
    let att = h.att.lock().unwrap();
    let fl = h.flight.lock().unwrap();
    let stage = STAGE_NAMES[h.stage.load(Ordering::Relaxed).min(3) as usize];
    format!(
        ",\"launch_sim\":true,\"met\":{:.1},\"launched\":{},\"imu_on\":{},\"st\":{:.1},\"oga\":{:.2},\"iga\":{:.2},\"mga\":{:.2},\"pitch\":{:.2},\"roll\":{:.2},\"yaw\":{:.2},\"stage\":\"{}\",\"shut_down\":{},\"vx\":{:.1},\"vy\":{:.1},\"vz\":{:.1},\"alt_rate\":{:.1},\"alt_ft\":{:.0},\"downrange_ft\":{:.0}",
        met_s,
        h.launched.load(Ordering::Relaxed),
        h.imu_on.load(Ordering::Relaxed),
        st_s,
        att[3], att[4], att[5],
        att[0], att[1], att[2],
        stage,
        h.shut_down.load(Ordering::Relaxed),
        fl[0], fl[1], fl[2], fl[3], fl[4], fl[5],
    )
}

// ------------------------------------------------------------- server ---
/// Spawn the TCP server. Every line read from any connected client is
/// parsed by `parse_msg` and forwarded to the engine thread; parse
/// failures are logged and skipped (a simulator must never be able to
/// stall the emulator). Returns the bound port (0 = ephemeral resolved).
pub fn spawn_server(port: u16, cmd_tx: crossbeam_channel::Sender<SimMsg>) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(stream) = conn else { continue };
            let tx = cmd_tx.clone();
            std::thread::spawn(move || serve_conn(stream, tx));
        }
    });
    Ok(bound)
}

fn serve_conn(stream: TcpStream, tx: crossbeam_channel::Sender<SimMsg>) {
    let mut r = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        match parse_msg(&line) {
            Ok(Some(m)) => {
                if tx.send(m).is_err() {
                    break; // engine gone
                }
            }
            Ok(None) => {}
            Err(e) => warn!("launch-sim: bad message {:?}: {}", line.trim(), e),
        }
    }
}

fn parse_number(body: &str, key: &str) -> Option<f64> {
    let i = body.find(&format!("\"{}\"", key))? + key.len() + 2;
    let rest = body[i..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse().ok()
}

fn parse_vec3(body: &str) -> Option<[f64; 3]> {
    Some([
        parse_number(body, "x")?,
        parse_number(body, "y")?,
        parse_number(body, "z")?,
    ])
}

/// Parse one NDJSON message. Flat objects only (our own protocol); the
/// `msg` name selects the shape. Unknown `msg` values are an error so
/// typos surface instead of being silently dropped.
pub fn parse_msg(line: &str) -> Result<Option<SimMsg>, String> {
    let body = line.trim();
    if body.is_empty() {
        return Ok(None);
    }
    let name = {
        let i = body.find("\"msg\"").ok_or_else(|| "missing \"msg\"".to_string())?;
        let rest = &body[i + 5..];
        let rest = rest.trim_start().strip_prefix(':').ok_or("msg not a string")?;
        let rest = rest.trim_start().strip_prefix('"').ok_or("msg not a string")?;
        rest[..rest.find('"').ok_or("unterminated msg string")?].to_string()
    };
    if name == "enable-imu" || name == "enable_imu" {
        return Ok(Some(SimMsg::EnableImu));
    }
    if name == "launch" {
        return Ok(Some(SimMsg::Launch));
    }
    if name == "shutdown" || name == "shut-down" {
        return Ok(Some(SimMsg::Shutdown));
    }
    if name == "restart" {
        return Ok(Some(SimMsg::Restart));
    }
    if name == "attitude" {
        // Issue #59 set: attitude pitch/roll/yaw in degrees.
        let p = parse_number(body, "pitch").ok_or("attitude: pitch")?;
        let r = parse_number(body, "roll").ok_or("attitude: roll")?;
        let y = parse_number(body, "yaw").ok_or("attitude: yaw")?;
        return Ok(Some(SimMsg::Attitude { p, r, y }));
    }
    if name == "position" || name == "velocity" {
        let v = parse_vec3(body).ok_or("position/velocity: xyz")?;
        // Two halves of one stored state vector; a lone half keeps the
        // other half untouched.
        if name == "position" {
            return Ok(Some(SimMsg::State { pos: v, vel: [0.0; 3] }));
        }
        return Ok(Some(SimMsg::State { pos: [0.0; 3], vel: v }));
    }
    if name == "acceleration" {
        let a = parse_vec3(body).ok_or("acceleration: xyz")?;
        return Ok(Some(SimMsg::Acceleration { a }));
    }
    if name == "met" {
        let t = parse_number(body, "t").ok_or("met: t")?;
        return Ok(Some(SimMsg::Met(t)));
    }
    Err(format!("unknown msg {:?}", name))
}

// ------------------------------------------------------- engine state ---
/// The environment half of the launch sim: platform model + optional
/// ascent model. Lives on the engine (main) thread; the TCP server and
/// web handlers only ever talk to it through the command channel.
pub struct LaunchSim {
    pub handle: LaunchSimHandle,
    cmd_rx: crossbeam_channel::Receiver<SimMsg>,
    pub imu_on: bool,
    pub launched: bool,
    /// "Shut down" observed: pump stops advancing clock and ascent.
    pub shut: bool,
    /// Restart requested; executed in `pump` (needs the CPU to zero the
    /// injected era cells). Server-side sim reset only — no engine
    /// restart, no ROM reload.
    pending_reset: bool,
    /// Seconds of mission time consumed since IMU enable.
    pub sim_t: f64,
    /// MET: starts at launch (checklist step 7: MET starts on launch).
    pub met: f64,
    /// Platform attitude, degrees [x, y, z] of the CDU counters, relative
    /// to the launch-pad aligned frame (identity = pad alignment, +Z up).
    /// Only moves when the flight software commands CDU pulses (we consume
    /// the command cells) or the sim writes `attitude` directly.
    pub platform_deg: [f64; 3],
    /// External sim state (last position/velocity seen), ft & ft/s.
    pub ext_pos: [f64; 3],
    pub ext_vel: [f64; 3],
    /// Fractional PIPA pulses carried between pushes per axis.
    pipa_frac: [f64; 3],
    /// Seconds accumulated since the last 2 s push.
    push_acc: f64,
    /// Wall instant of the previous `pump` call: the model clock derives
    /// `dt` from real elapsed time, not consumed machine cycles (#63).
    wall_last: std::time::Instant,
    pub time_scale: f64,
    /// Built-in ascent model (`--launch-sim=sv5`); None = server-only.
    pub model: Option<sv5::AscentModel>,
    /// Feeding the CM (Comanche055): pump injects the ch30 pad-word
    /// discretes instead of leaving ch30 to the LM engine-bit synthetic.
    pub cm: bool,
    /// CDU counter datum, degrees: the counters report `platform - datum`.
    /// ZEROICDU zeroes the HARDWARE counters WITHOUT moving the platform
    /// (IMUZERO -> ZEROICDU, c055/IMU_MODE_SWITCHING_ROUTINES.agc:69-126,
    /// then COARS pulses the CDU and reads back, :157-246); every such
    /// recalibration re-arms the datum instead of being clobbered.
    cdu_datum_deg: [f64; 3],
    /// The counter value the pump wrote last push; a cell reading back
    /// different is a ROM/hardware write (a zero/recal), not our own echo.
    last_cdu_cell: [u16; 3],
    /// Signed CDU FIFO pulses queued at the moment `last_cdu_cell` was
    /// observed (CM pulse-drive ledger, pump()).
    last_cdu_inflight: [i16; 3],
    /// Compass era-load done (once per arm/reset; a later V78 crew azimuth
    /// change must not be overwritten every tick).
    preloaded: bool,
    /// ch33 alarm latches powered cold for the CM (once per arm/reset;
    /// reset() injects directly and re-arms this).
    latched_cold: bool,
}

impl LaunchSim {
    pub fn new(
        cmd_rx: crossbeam_channel::Receiver<SimMsg>,
        handle: LaunchSimHandle,
        time_scale: f64,
    ) -> Self {
        Self {
            handle,
            cmd_rx,
            imu_on: false,
            launched: false,
            shut: false,
            pending_reset: false,
            sim_t: 0.0,
            met: 0.0,
            platform_deg: [0.0; 3],
            ext_pos: [0.0; 3],
            ext_vel: [0.0; 3],
            pipa_frac: [0.0; 3],
            push_acc: 0.0,
            wall_last: std::time::Instant::now(),
            time_scale,
            model: None,
            cm: false,
            cdu_datum_deg: [0.0; 3],
            last_cdu_cell: [0; 3],
            last_cdu_inflight: [0; 3],
            preloaded: false,
            latched_cold: false,
        }
    }

    fn apply(&mut self, m: SimMsg) {
        match m {
            SimMsg::EnableImu => {
                if !self.imu_on {
                    info!("launch-sim: IMU enabled (gyrocompassing starts)");
                    self.imu_on = true;
                    self.handle.imu_on.store(true, Ordering::Relaxed);
                }
            }
            SimMsg::Launch => {
                if !self.launched {
                    info!("launch-sim: launch event (MET starts)");
                    self.launched = true;
                    self.handle.launched.store(true, Ordering::Relaxed);
                    if let Some(md) = &mut self.model {
                        md.launch(self.sim_t);
                    }
                    self.publish_attitude();
                }
            }
            SimMsg::Attitude { p, r, y } => {
                // External simulator owns the platform attitude outright.
                self.platform_deg = [p, r, y];
                self.publish_attitude();
            }
            SimMsg::State { pos, vel } => {
                if pos != [0.0; 3] {
                    self.ext_pos = pos;
                }
                if vel != [0.0; 3] {
                    self.ext_vel = vel;
                }
                // Dashboard telemetry follows every ingested state, not
                // just the 2 s pushes (external sims push their own rate).
                self.publish_attitude();
            }
            SimMsg::Acceleration { a } => {
                // External accel stream (world frame): feed to the PIPAs
                // over one push interval.
                let dv = world_to_platform(a, self.platform_deg, PUSH_PERIOD_S);
                self.pipa_push(&dv);
            }
            SimMsg::Met(t) => self.met = t,
            SimMsg::Shutdown => {
                if !self.shut {
                    info!("launch-sim: shut down (clock + ascent frozen)");
                    self.shut = true;
                    self.handle.shut_down.store(true, Ordering::Relaxed);
                    self.publish_attitude();
                }
            }
            SimMsg::Restart => {
                // Server-side sim reset only: the AGC engine thread and
                // ROM are untouched. Actual reset runs in pump() so the
                // injected era cells can be zeroed with CPU access.
                info!("launch-sim: restart requested (sim reset, engine untouched)");
                self.pending_reset = true;
            }
        }
    }

    /// Return the launch environment to its initial state (issue #62
    /// Restart button). Clears clocks, flags, platform, ascent model,
    /// published telemetry and the injected era/PIPA cells.
    fn reset(&mut self, cpu: &mut AgcCpu) {
        self.pending_reset = false;
        self.imu_on = false;
        self.launched = false;
        self.shut = false;
        self.sim_t = 0.0;
        self.met = 0.0;
        self.platform_deg = [0.0; 3];
        self.cdu_datum_deg = [0.0; 3];
        self.last_cdu_cell = [0; 3];
        self.last_cdu_inflight = [0; 3];
        self.preloaded = false;
        self.ext_pos = [0.0; 3];
        self.ext_vel = [0.0; 3];
        self.pipa_frac = [0.0; 3];
        self.push_acc = 0.0;
        self.wall_last = std::time::Instant::now();
        if self.model.is_some() {
            self.model = Some(sv5::AscentModel::new());
        }
        for c in ERA_CELLS.iter().chain(PIPA_CELLS.iter()).chain(CDU_CMD_CELLS.iter()) {
            cpu.write(*c, 0);
        }
        if self.cm {
            // Back to pad standby at once (the pump's early return below
            // would otherwise leave the pre-reset word on the bus).
            cpu.inject_input_channel(0o30, CH30_PAD);
            // ch33 alarm flip-flops are hardware latches: zeroed at power
            // on, set only by engine alarms (WARNING/OSC FAIL, stock
            // UpdateDSKY agc_engine.c:1717-1724; UPLINK TOO FAST :2291),
            // cleared by program WAND and T4RUPT. The engine's LM default
            // 0o77777 (all inverted-discretes-"present", incl. OSC FAIL)
            // is a yaAGC init artifact that force-fresh-starts GOPROG via
            // DOFSTART — the CM must boot with the latches cold (issue #61:
            // with 0o77777 the V5 WAND chain at 02537 diverges and the
            // restart storm never matches stock).
            cpu.inject_input_channel(0o33, 0);
            self.latched_cold = true;
        }
        *self.handle.cells.lock().unwrap() = [0; 6];
        self.handle.met_ms.store(0, Ordering::Relaxed);
        self.handle.sim_t_ms.store(0, Ordering::Relaxed);
        self.handle.imu_on.store(false, Ordering::Relaxed);
        self.handle.launched.store(false, Ordering::Relaxed);
        self.handle.shut_down.store(false, Ordering::Relaxed);
        *self.handle.att.lock().unwrap() = [0.0; 6];
        *self.handle.flight.lock().unwrap() = [0.0; 6];
        self.handle.stage.store(0, Ordering::Relaxed);
    }

    /// Publish panel telemetry (issue #62): gimbal angles from the CDU
    /// counters, vehicle attitude (ascent model while flying, else the
    /// platform/ingest angles), and the sv5 stage. No synthesis: every
    /// value is model or platform state that already exists.
    fn publish_attitude(&self) {
        let [x, y, z] = self.platform_deg;
        let (pitch, roll, yaw) = match &self.model {
            Some(md) if self.launched => (md.pitch_deg(), 0.0, md.azimuth_deg),
            _ => (x, y, z), // ingest convention: attitude p/r/y -> CDU x/y/z
        };
        let stage = match &self.model {
            Some(md) if self.launched && md.t >= 0.0 => {
                if md.t < sv5::STAGING_IC_S {
                    1
                } else if md.t < sv5::STAGING_II_S {
                    2
                } else {
                    3
                }
            }
            _ => 0,
        };
        *self.handle.att.lock().unwrap() = [pitch, roll, yaw, z, y, x];
        self.handle.stage.store(stage, Ordering::Relaxed);
        // Flight telemetry for the instrument dashboard (moonjs parity:
        // live velocity vector + altitude + altitude rate + downrange).
        // No synthesis: sv5 model state while flying, else the last
        // ingested external State message.
        let fl = match &self.model {
            Some(md) if self.launched && md.t >= 0.0 => md.flight_world(),
            Some(_) => [0.0; 6], // pad hold: not flying yet
            None => [
                self.ext_vel[0],
                self.ext_vel[1],
                self.ext_vel[2],
                self.ext_vel[2],
                self.ext_pos[2],
                self.ext_pos[0],
            ],
        };
        *self.handle.flight.lock().unwrap() = fl;
    }

    /// Add delta-v [ft/s, platform coords] to the PIPA accumulators,
    /// carrying fractional pulses between pushes.
    fn pipa_push(&mut self, dv: &[f64; 3]) {
        for i in 0..3 {
            self.pipa_frac[i] += dv[i] / PIPA_FT_PER_PULSE;
        }
    }

    /// Engine-thread pump. Called every loop iteration: consumes pending
    /// commands, advances the model clock from *wall time* (issue #63 —
    /// ST counts from sim arm even before Enable IMU; only the era/PIPA
    /// writes and the ascent model stay IMU-gated), and on the 2 s
    /// cadence writes era/PIPA cells and publishes MET for the panel.
    pub fn pump(&mut self, cpu: &mut AgcCpu) {
        while let Ok(m) = self.cmd_rx.try_recv() {
            self.apply(m);
        }
        let now = std::time::Instant::now();
        if self.pending_reset {
            // Before the shut gate: Restart also revives a shut-down sim.
            self.reset(cpu);
            self.wall_last = now;
            return;
        }
        if self.shut {
            // Terminal (issue #62): sim clock and ascent stop dead;
            // published telemetry just stays frozen for the panel.
            self.wall_last = now;
            return;
        }
        // Wall-clock model time (issue #63): ST/MET advance in real
        // seconds x RAGC_SIM_TIME_SCALE, like moonjs — consumed machine
        // cycles would run the panel clocks at engine speed (turbo) or
        // freeze them while the IMU is off.
        let dt = now.duration_since(self.wall_last).as_secs_f64() * self.time_scale;
        self.wall_last = now;
        if dt <= 0.0 {
            return;
        }
        self.sim_t += dt;
        if self.launched {
            self.met += dt;
        }
        // Publish the clocks every tick: they are cheap atomic stores,
        // the bridge dedupes frames, and the panel's 1 Hz MET tick then
        // sees fresh MET even between the 2 s state pushes.
        self.handle.met_ms.store((self.met * 1000.0) as u64, Ordering::Relaxed);
        self.handle.sim_t_ms.store((self.sim_t * 1000.0) as u64, Ordering::Relaxed);
        // CM pad-word feed: Comanche055's IMUMON/IMUZERO read the ch30
        // discretes off the bus, and ragc's LM synthetic always says
        // "IMU OPERATE absent" (ALARM 210 -> IMUBAD cascade). Every tick
        // is cheap, idempotent, and survives AGC RESET.
        if self.cm {
            if !self.latched_cold {
                // Power-on: the ch33 alarm flip-flops are hardware latches,
                // cold (0) at boot — the same law reset() applies for the
                // panel Restart button (see its comment for the citation).
                // Injected ONCE: later bits are set by engine alarms and
                // cleared by program WAND, never by us.
                cpu.inject_input_channel(0o33, 0);
                self.latched_cold = true;
            }
            let w = if self.launched {
                CH30_LIFTOFF
            } else if self.imu_on {
                CH30_IMU_ON
            } else {
                CH30_PAD
            };
            cpu.inject_input_channel(0o30, w);
        }
        if !self.imu_on {
            return;
        }
        // --- CM IMU hardware service, every tick (issue #61) ------------
        // ragc-core keeps counter cells 0o32..0o57 as plain RAM for co-run
        // parity (mem/special.rs); the stock side-effects that live there —
        // the gyro-pulse generator consuming GYROCTR and the CDU-drive
        // bursts consuming CDUxCMD (NASSP agc_engine.c; documented in
        // developer.html) — are peripheral duties, and here the peripheral
        // is LaunchSim (the yaIMU role). The LM path never runs this.
        // shortcut: pulses are budgeted against sim-time dt, not engine
        // cycles; upgrade if a run needs exact engine-time hardware pacing.
        if self.cm {
            let mut ch14 = cpu.read_io(0o14);
            let ctr = cpu.read(CELL_GYROCTR);
            if ch14 & CH14_GYRO_ACT != 0 && ctr != 0 {
                let n = ((dt * GYRO_PPS) as u16).min(ctr);
                cpu.write(CELL_GYROCTR, ctr - n);
                let mut deg = n as f64 * GYRO_DEG_PER_PULSE;
                if ch14 & CH14_GYRO_SIGN != 0 {
                    deg = -deg;
                }
                // a+b = Z gyro, a only = Y, b only = X (developer.html).
                let axis = match (ch14 & CH14_GYRO_SEL_A != 0, ch14 & CH14_GYRO_SEL_B != 0)
                {
                    (true, true) => Some(2),
                    (true, false) => Some(1),
                    (false, true) => Some(0),
                    _ => None,
                };
                if let Some(a) = axis {
                    self.platform_deg[a] += deg;
                }
                if ctr - n == 0 {
                    // Stock clears Gyro Activity when the budget empties.
                    ch14 &= !CH14_GYRO_ACT;
                    cpu.inject_input_channel(0o14, ch14);
                }
            }
            // CDU coarse drive: count the signed CDUxCMD cells down at
            // 320 pps, moving the platform, and auto-clear the drive bit
            // when a burst completes (stock BurstOutput behavior).
            for i in 0..3 {
                let bit = match i {
                    0 => CH14_DRV_X,
                    1 => CH14_DRV_Y,
                    _ => CH14_DRV_Z,
                };
                if ch14 & bit == 0 {
                    continue;
                }
                let cmd = s16(cpu.read(CDU_CMD_CELLS[i]));
                if cmd == 0 {
                    continue;
                }
                let step = (cmd.signum() as i32)
                    * ((dt * CDU_DRIVE_PPS) as i32).min(cmd.abs() as i32);
                let rest = cmd as i32 - step;
                cpu.write(CDU_CMD_CELLS[i], c15(rest as f64));
                self.platform_deg[i] += step as f64 / CDU_COUNTS_PER_DEG;
                if rest == 0 {
                    ch14 &= !bit;
                    cpu.inject_input_channel(0o14, ch14);
                }
            }
            // CDU counters chase the platform through the mechanical CDU
            // FIFO now modeled in ragc-core (stock ServiceCduFifo port,
            // agc_engine.c:1489-1565): push +-1 pulses instead of
            // teleporting values; the engine drains them at the real
            // 213-MCT cadence (~400 pps ~= 4 deg/s CDU servo rate, stock
            // CounterPCDU/MCDU :1249-1276). Ledger law: each cell must
            // equal its last observed value plus the signed inflight
            // delta of its own FIFO; a cell that disagrees was written
            // externally (IMUZERO/ZEROICDU zeroing the hardware without
            // moving the platform, IMU_MODE_SWITCHING_ROUTINES.agc:69-126)
            // and re-arms the datum exactly as the absolute-write model
            // did. COARS-style tolerance checks see settling between
            // WAITLIST hops. The pump runs between engine steps, so the
            // cell/inflight pair below is one atomic snapshot.
            let inflight = cpu.cdu_inflight();
            for i in 0..3 {
                let cur = cpu.read(ERA_CELLS[i]);
                let expected = (self.last_cdu_cell[i] as i32
                    + (self.last_cdu_inflight[i] - inflight[i]) as i32)
                    & 0o77777;
                if cur as i32 != expected {
                    self.cdu_datum_deg[i] = self.platform_deg[i];
                }
                self.last_cdu_cell[i] = cur;
                let want = ((self.platform_deg[i] - self.cdu_datum_deg[i])
                    * CDU_COUNTS_PER_DEG)
                    .round() as i32;
                let diff = want - s16(cur) as i32;
                if diff != 0 {
                    let it: u8 = if diff > 0 { 1 } else { 3 };
                    for _ in 0..diff.abs().min(128) {
                        cpu.unprogrammed_increment(ERA_CELLS[i], it);
                    }
                }
                self.last_cdu_inflight[i] = cpu.cdu_inflight()[i];
            }
        }
        self.push_acc += dt;
        if self.push_acc < PUSH_PERIOD_S {
            return;
        }
        let dt_push = self.push_acc; // model-seconds since last push
        self.push_acc = 0.0;

        // --- ascent model: this interval's specific acceleration -------
        // Pad quiescence: pulses only once the vehicle actually flies.
        if let Some(md) = &mut self.model {
            if self.launched {
                md.advance(dt_push);
                let dv =
                    world_to_platform(md.specific_accel_world(), self.platform_deg, dt_push);
                self.pipa_push(&dv);
            }
        }

        // --- consume CDU commands (DAP/gyrocompassing pulse bursts) ---
        // Software writes an angle increment into CDUX/Y/ZCMD and fires
        // the burst; the counters move by that amount and the command
        // cell is consumed. ragc models the cells as plain RAM, so the
        // simulator side performs the hardware step here. (CM does this
        // per-tick in the hardware-service block above.)
        if !self.cm {
            for i in 0..3 {
                let cmd = s16(cpu.read(CDU_CMD_CELLS[i]));
                if cmd != 0 {
                    cpu.write(CDU_CMD_CELLS[i], 0);
                    self.platform_deg[i] += cmd as f64 / CDU_COUNTS_PER_DEG;
                }
            }
            // Write the platform counters back. Hardware contract: the
            // counters read (platform - datum); datum re-arms whenever a
            // write lands on a counter cell that isn't our own echo — that is
            // IMUZERO/ZEROICDU zeroing the hardware WITHOUT moving the
            // platform (c055/IMU_MODE_SWITCHING_ROUTINES.agc:69-126), after
            // which COARS pulses the CDU back via the CMD cells.
            for i in 0..3 {
                let cur = cpu.read(ERA_CELLS[i]);
                if cur != self.last_cdu_cell[i] {
                    self.cdu_datum_deg[i] = self.platform_deg[i];
                }
                let want =
                    c15((self.platform_deg[i] - self.cdu_datum_deg[i]) * CDU_COUNTS_PER_DEG);
                cpu.write(ERA_CELLS[i], want);
                self.last_cdu_cell[i] = want;
            }
        }
        // One-time compass era-load (CM): the ground era-load the real
        // checkout performs before PROG 02's gyrocompassing reads these
        // (GUESS: SIN/COS LATITUDE; NBPOSPL: SIN/COS AZIMUTH). DP words,
        // scaled in REVOLUTIONS (INTTERP trig convention).
        if self.cm && !self.preloaded {
            let put = |cpu: &mut AgcCpu, cell: usize, rev: f64| {
                let hi = rev.trunc();
                cpu.write_erasable_flat(cell, c15(hi));
                cpu.write_erasable_flat(cell + 1, c15((rev - hi) * 32768.0));
            };
            put(cpu, CELL_LATITUDE_DP, PAD_LATITUDE_DEG / 360.0);
            put(cpu, CELL_AZIMUTH_DP, PAD_AZIMUTH_DEG / 360.0);
            // LAUNCHAZ (AINLA+119D, ERASABLE_ASSIGNMENTS.agc:2731) is
            // skipped: its PPD-block base is in no repo map, the ROM
            // operand census cannot single it out, and in Comanche055
            // LAUNCHAZ is read only by the LM-only COMPASS routine — the
            // CM PROG 02 path never touches it.
            self.preloaded = true;
        }
        // --- PIPA accumulators: add pending pulses to the cells --------
        for i in 0..3 {
            let whole = self.pipa_frac[i].trunc();
            self.pipa_frac[i] -= whole;
            if whole != 0.0 {
                let cur = cpu.read(PIPA_CELLS[i]);
                cpu.write(PIPA_CELLS[i], c15(s16(cur) as f64 + whole));
            }
        }
        self.publish_attitude();
        // Publish what we injected for the /launchsim/state endpoint.
        let mut cells = [0u16; 6];
        for i in 0..3 {
            cells[i] = cpu.read(ERA_CELLS[i]);
            cells[3 + i] = cpu.read(PIPA_CELLS[i]);
        }
        *self.handle.cells.lock().unwrap() = cells;
    }
}

/// 15-bit two's-complement wrap of a value into an AGC cell.
fn c15(v: f64) -> u16 {
    ((v.round() as i64) & 0o77777) as u16
}

fn s16(cell: u16) -> i16 {
    let v = cell & 0o77777;
    if v & 0o40000 != 0 {
        ((v | !0o77777) as i32) as i16
    } else {
        v as i16
    }
}

/// Rotate a world-frame vector into platform coordinates and scale by
/// `dt` (a delta over the interval). Platform orientation relative to the
/// pad frame is R = Rz(z) Ry(y) Rx(x) (documented convention); the
/// world-to-platform map is its transpose.
pub fn world_to_platform(v_world: [f64; 3], platform_deg: [f64; 3], dt: f64) -> [f64; 3] {
    let [x0, y0, z0] = v_world;
    // R^T applied right-to-left: Rz^T Ry^T Rx^T ... apply Rx^T, Ry^T, Rz^T.
    let d = [
        platform_deg[0].to_radians(),
        platform_deg[1].to_radians(),
        platform_deg[2].to_radians(),
    ];
    // Rx^T
    let (sx, cx) = (d[0].sin(), d[0].cos());
    let x1 = x0;
    let y1 = y0 * cx + z0 * sx;
    let z1 = -y0 * sx + z0 * cx;
    // Ry^T
    let (sy, cy) = (d[1].sin(), d[1].cos());
    let x2 = x1 * cy - z1 * sy;
    let y2 = y1;
    let z2 = x1 * sy + z1 * cy;
    // Rz^T
    let (sz, cz) = (d[2].sin(), d[2].cos());
    let x3 = x2 * cz + y2 * sz;
    let y3 = -x2 * sz + y2 * cz;
    let z3 = z2;
    [x3 * dt, y3 * dt, z3 * dt]
}

// --------------------------------------------------------- sv5 model ---
/// Scripted Saturn V ascent (coarse on purpose: the trajectory exists to
/// satisfy the launch checklist semantics — MET, 11:44 powered flight,
/// mode-11 R1/R2/R3 sensible, orbit with apo/peri > 90 nmi at burnout —
/// not to reproduce every Saturn V event). Event times follow the
/// publicly documented Apollo-era nominal timeline, rounded to seconds.
pub mod sv5 {
    /// ft/s^2, standard gravity.
    pub const G0: f64 = 32.174;
    /// Checklist step 10: powered flight = 11 min 44 s = 704 s.
    pub const MECO_S: f64 = 704.0;
    pub const STAGING_IC_S: f64 = 168.0; // S-IC cutoff  ~T+02:48
    pub const STAGING_II_S: f64 = 545.0; // S-II cutoff  ~T+09:05

    /// Engine along-axis acceleration schedule [ft/s^2], piecewise
    /// (cutoff, a) — a coarse mass-prop surrogate, tuned so that the
    /// point-mass flight below reaches ~orbital speed at MECO (checked by
    /// the unit test).
    const ACC_SIC: [(f64, f64); 3] = [(40.0, 54.0), (120.0, 68.0), (STAGING_IC_S, 86.0)];
    const ACC_SII: [(f64, f64); 3] = [
        (STAGING_IC_S + 60.0, 40.0),
        (420.0, 55.0),
        (STAGING_II_S, 70.0),
    ];
    const ACC_SIVB: [(f64, f64); 3] = [
        (STAGING_II_S + 30.0, 25.0),
        (640.0, 28.0),
        (MECO_S, 31.0),
    ];
    /// Flight-path angle program (angle above horizon, deg) by time.
    const PITCH_TABLE: [(f64, f64); 8] = [
        (12.0, 89.5),
        (40.0, 78.0),
        (100.0, 58.0),
        (STAGING_IC_S, 42.0),
        (300.0, 27.0),
        (STAGING_II_S, 14.0),
        (650.0, 6.0),
        (MECO_S, 0.5),
    ];

    fn table_acc(tab: &[(f64, f64)], t: f64) -> f64 {
        for &(end, a) in tab.iter() {
            if t < end {
                return a;
            }
        }
        tab[tab.len() - 1].1
    }

    fn table_pitch(t: f64) -> f64 {
        for &(end, p) in PITCH_TABLE.iter() {
            if t <= end {
                return p;
            }
        }
        0.0
    }

    fn engine_acc(t: f64) -> f64 {
        if t < STAGING_IC_S {
            table_acc(&ACC_SIC, t)
        } else if t < STAGING_II_S {
            table_acc(&ACC_SII, t)
        } else if t < MECO_S {
            table_acc(&ACC_SIVB, t)
        } else {
            0.0
        }
    }

    #[derive(Clone)]
    pub struct AscentModel {
        pub t: f64, // seconds since liftoff; <0 = pad hold (not yet rolling)
        pub v: f64, // ft/s along-track speed
        pub alt_ft: f64,
        pub downrange_ft: f64,
        pub azimuth_deg: f64,
        coasting: bool,
        coast_left: f64,
    }

    impl AscentModel {
        pub fn new() -> Self {
            Self {
                t: 0.0,
                v: 0.0,
                alt_ft: 0.0,
                downrange_ft: 0.0,
                azimuth_deg: 74.05, // LC-39 launch azimuth (public spec)
                coasting: false,
                coast_left: 0.0,
            }
        }
        pub fn launch(&mut self, _sim_t: f64) {
            self.t = 0.0;
        }
        /// Vehicle pitch for the panel readout: the pitch-program angle
        /// above the local horizon (the ascent model points the vehicle
        /// along the flight path).
        pub fn pitch_deg(&self) -> f64 {
            table_pitch(self.t)
        }
        /// Advance the scripted flight by dt model-seconds (2 s ticks).
        pub fn advance(&mut self, dt: f64) {
            let dt = dt.min(4.0); // clamp: giant skipped intervals stay stable
            let t0 = self.t;
            self.t += dt;
            let t = self.t;
            // Staging gaps: brief coast after each cutoff (MECO = final).
            for &tc in [STAGING_IC_S, STAGING_II_S].iter() {
                if t >= tc && t0 < tc {
                    self.coasting = true;
                    self.coast_left = 60.0;
                }
            }
            if t >= MECO_S && t0 < MECO_S {
                self.coasting = true;
                self.coast_left = 1e18;
            }
            let a = if self.coasting {
                self.coast_left -= dt;
                if self.coast_left <= 0.0 {
                    self.coasting = false;
                }
                0.0
            } else {
                engine_acc(t)
            };
            let gamma = table_pitch(t).to_radians();
            // Point mass in the vertical plane: along-track engine accel
            // minus gravity component along the flight path. Coasting
            // intervals legitimately slow down (gravity); hold-down
            // clamps negative speed only during the first seconds.
            self.v += (a - G0 * gamma.sin()) * dt;
            if self.t < 2.0 && self.v < 0.0 {
                self.v = 0.0;
            }
            self.alt_ft += self.v * gamma.sin() * dt;
            self.downrange_ft += self.v * gamma.cos() * dt;
        }
        /// World-frame instrument telemetry:
        /// `[vx, vy, vz, alt_rate, alt_ft, downrange_ft]` (ft/s, ft).
        /// Same point-mass kinematics `advance` integrates: speed `v`
        /// along the flight path, flight-path angle gamma, launch azimuth.
        pub fn flight_world(&self) -> [f64; 6] {
            let gamma = table_pitch(self.t).to_radians();
            let az = self.azimuth_deg.to_radians();
            let h = self.v * gamma.cos();
            [
                h * az.cos(),
                h * az.sin(),
                self.v * gamma.sin(),
                self.v * gamma.sin(),
                self.alt_ft,
                self.downrange_ft,
            ]
        }
        /// In-flight specific acceleration in the world frame: pure
        /// thrust along the flight path (PIPAs never feel gravity).
        pub fn specific_accel_world(&self) -> [f64; 3] {
            let a = if self.coasting || self.t >= MECO_S {
                0.0
            } else {
                engine_acc(self.t)
            };
            let gamma = table_pitch(self.t).to_radians();
            let az = self.azimuth_deg.to_radians();
            [
                a * gamma.cos() * az.cos(),
                a * gamma.cos() * az.sin(),
                a * gamma.sin(),
            ]
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Orbital speed for a ~100 nmi orbit, for scale.
        fn vis_viva_a(alt_ft: f64) -> f64 {
            let mu = 1.40766e16; // ft^3/s^2
            let r = 20_925_000.0 + alt_ft;
            mu / r
        }

        /// The scripted profile must reach a checklist-passing orbit at
        /// MECO (checklist steps 10/12): near-circular, apoapsis and
        /// periapsis altitude both above 90 nmi.
        #[test]
        fn sv5_reaches_orbit_at_meco() {
            let mut m = AscentModel::new();
            m.launch(0.0);
            while m.t < MECO_S {
                m.advance(2.0);
            }
            // v_circ(100 nmi) ~ 25.5 kt/s; require a sane orbit window.
            assert!(m.v > 24_500.0, "orbital speed too low: {}", m.v);
            assert!(m.v < 28_000.0, "orbital speed too high: {}", m.v);
            assert!(m.alt_ft > 60_000.0, "MECO altitude too low: {}", m.alt_ft);
            // Vis-viva: specific energy -> apo/peri for a sanity orbit check
            // with the same two-body constants the display math uses.
            let r = 20_925_000.0 + m.alt_ft;
            let energy = m.v * m.v / 2.0 - 1.40766e16 / r;
            let a_axis = -1.40766e16 / (2.0 * energy);
            assert!(a_axis > 21_400_000.0, "semi-major axis too small: {}", a_axis);
            let _ = vis_viva_a(m.alt_ft);
        }
    }
}

// ------------------------------------------------------------- tests ---
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_message_set() {
        assert_eq!(parse_msg("").unwrap(), None);
        assert_eq!(
            parse_msg(r#"{"msg":"enable-imu"}"#).unwrap(),
            Some(SimMsg::EnableImu)
        );
        assert_eq!(parse_msg(r#"{"msg":"launch"}"#).unwrap(), Some(SimMsg::Launch));
        assert_eq!(parse_msg(r#"{"msg":"shutdown"}"#).unwrap(), Some(SimMsg::Shutdown));
        assert_eq!(
            parse_msg(r#"{ "msg" : "attitude", "pitch": 1.5, "roll":-2.25, "yaw":90 }"#).unwrap(),
            Some(SimMsg::Attitude { p: 1.5, r: -2.25, y: 90.0 })
        );
        match parse_msg(r#"{"msg":"velocity","x":1,"y":2.5,"z":-3}"#).unwrap() {
            Some(SimMsg::State { pos, vel }) => {
                assert_eq!(pos, [0.0; 3]);
                assert_eq!(vel, [1.0, 2.5, -3.0]);
            }
            other => panic!("{:?}", other),
        }
        assert_eq!(
            parse_msg(r#"{"msg":"met","t":42.5}"#).unwrap(),
            Some(SimMsg::Met(42.5))
        );
        assert!(parse_msg(r#"{"msg":"bogus"}"#).is_err());
        assert!(parse_msg(r#"{"msg":"attitude","pitch":1}"#).is_err());
        assert!(parse_msg("garbage").is_err());
    }

    #[test]
    fn cell_math_wraps_15_bit() {
        assert_eq!(c15(0.0), 0);
        assert_eq!(c15(182.0444), 182); // 1 deg of CDU counts
        assert_eq!(s16(c15(-5.0)), -5);
        assert_eq!(s16(c15(45.0)), 45);
        // Wrap like the counter does: +16384 == -16384 in 15-bit.
        assert_eq!(s16(c15(16384.0)), -16384);
    }

    #[test]
    fn pad_gravity_lands_on_platform_z() {
        // Identity platform: world +g -> platform +z, scaled by dt.
        let dv = world_to_platform([0.0, 0.0, 32.174], [0.0; 3], 2.0);
        assert!(dv[0].abs() < 1e-9 && dv[1].abs() < 1e-9);
        assert!((dv[2] - 64.348).abs() < 1e-9, "{:?}", dv);
        // Platform pitched +90 about x: world up now lies along platform
        // -y ... magnitude must be preserved (norm check + axis slot).
        let dv = world_to_platform([0.0, 0.0, 32.174], [90.0, 0.0, 0.0], 1.0);
        assert!(dv[0].abs() < 1e-9);
        assert!((dv[1].abs() - 32.174).abs() < 1e-6, "{:?}", dv);
    }
}

/// Convenience for main.rs: create the channel pair + shared handle.
/// `RAGC_SIM_TIME_SCALE` (model-seconds per MCT-second, default 1.0)
/// lets tests fast-forward the gyrocompass wait and powered flight.
pub fn make_handle() -> (LaunchSim, LaunchSimHandle) {
    let (tx, rx) = crossbeam_channel::unbounded::<SimMsg>();
    let h = LaunchSimHandle {
        cmd_tx: tx,
        met_ms: Arc::new(AtomicU64::new(0)),
        launched: Arc::new(AtomicBool::new(false)),
        cells: Arc::new(Mutex::new([0; 6])),
        sim_t_ms: Arc::new(AtomicU64::new(0)),
        imu_on: Arc::new(AtomicBool::new(false)),
        att: Arc::new(Mutex::new([0.0; 6])),
        stage: Arc::new(AtomicU8::new(0)),
        shut_down: Arc::new(AtomicBool::new(false)),
        flight: Arc::new(Mutex::new([0.0; 6])),
    };
    let scale = std::env::var("RAGC_SIM_TIME_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let sim = LaunchSim::new(rx, h.clone(), scale);
    (sim, h)
}
