//! yaACA2 (wxWidgets ACA client) core.
//!
//! Literal transcription of the deterministic (non-wx, non-socket) core of
//! the pinned stock `yaACA2/yaACA2.cpp`.  yaACA2 is the wxWidgets rewrite
//! of yaACA3: `Translate()` and the ch31 status-bit layout are
//! byte-identical to the yaACA3 sources, so this module *reuses*
//! [`crate::aca3::translate_reading`] and [`crate::aca3::status31_mask`]
//! instead of duplicating them.  Everything the two ports genuinely differ
//! in lives here:
//!
//! - `ServiceJoystick_wxWidgets()`: wxJoystick axis enumeration (X/Y/Z/U/V/
//!   Rudder/POV with `HasZ/HasU/HasV/HasRudder/HasPOVCTS`; POV is
//!   0..35999 and never read back), and the absent-axis fallback
//!   `Midpoint=0, Deadzone=13, Divisor=2` (stock lines 783-795) — yaACA3
//!   derives all params from SDL min/max instead.
//! - `UpdateJoystick()` (stock lines 862-934): `Last31` is a static
//!   initialized to **-1** with no `First` flag, and the ch170/166/167
//!   `LastAdjusted*` statics start at 1000 with no `First` flag — so the
//!   first connected tick emits the ch31 pair plus three zero-value axis
//!   packets (0 != 1000) even when nothing was ever moved.  yaACA3 gates
//!   the same emission on `First` and never runs before `initialization
//!   >= 2`.  Pinned by the golden.
//! - `TimerClass::Notify()` (stock lines 653-691): no 1000 ms retry
//!   backoff on connect failure (unlike yaACA3/yaACA `PulseACA`), and a
//!   `LastServerSocket` status-label transition instead of an attach log.
//! - `GetParameters()`: wxTextFile cfg dialect — `Roll.Axis` /
//!   `Roll.PositiveSense` (inverted sense: value 0 means positive!) — no
//!   factor/offset at all (yaACA's lineage died with the Allegro build).
//! - `PULSE_INTERVAL` is 100 ms, not 7.
//!
//! Differential golden: `tests/golden/aca2_basic.*` vs the stock-linked
//! oracle in `oracle/aca2_probe.cpp` (fake wx headers — wxWidgets dev
//! packages absent on this machine — same shim precedent as fake SDL.h).

use crate::aca3::{status31_mask, translate_reading};

/// Stock `OutputTranslated` 1's-complement encoding (same rule aca3 uses).
fn ones_complement(value: i32) -> u16 {
    if value < 0 {
        (0o77777 & !(-value)) as u16
    } else {
        value as u16
    }
}

/// Stock `PULSE_INTERVAL` (yaACA2.cpp line 59).
pub const PULSE_INTERVAL: i32 = 100;
/// Stock `NUM_AXES` (yaACA2.h enum: X, Y, Z, U, V, RUDDER, POV).
pub const NUM_AXES: usize = 7;
/// Stock `AXIS_Z` — the Linux default yaw axis (stock lines 108-114).
pub const AXIS_Z: usize = 2;

/// Stock `jAxis_t`.
#[derive(Clone, Copy, Default)]
pub struct JAxis {
    pub has: bool,
    pub maximum: i32,
    pub minimum: i32,
    pub current_raw_reading: i32,
    pub midpoint: i32,
    pub deadzone: i32,
    pub divisor: i32,
}

/// Stock `Axis_t` (per logical degree of freedom).
#[derive(Clone, Copy)]
pub struct Axis {
    pub axis: usize,
    pub positive_sense: bool,
    pub current_adjusted_reading: i32,
    pub last_raw_reading: i32,
}

/// wxJoystick presence/extent spec supplied by the caller per attach
/// attempt (models `wxJoystick::IsOk/Get*Min/Max/Has*`).
#[derive(Clone, Copy)]
pub struct JoySpec {
    pub ok: bool,
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    pub has_z: bool,
    pub z_min: i32,
    pub z_max: i32,
    pub has_u: bool,
    pub u_min: i32,
    pub u_max: i32,
    pub has_v: bool,
    pub v_min: i32,
    pub v_max: i32,
    pub has_rudder: bool,
    pub r_min: i32,
    pub r_max: i32,
    pub has_pov: bool,
}

impl Default for JoySpec {
    fn default() -> Self {
        JoySpec {
            ok: true,
            x_min: -1000,
            x_max: 1000,
            y_min: -1000,
            y_max: 1000,
            has_z: true,
            z_min: -1000,
            z_max: 1000,
            has_u: false,
            u_min: 0,
            u_max: 0,
            has_v: false,
            v_min: 0,
            v_max: 0,
            has_rudder: false,
            r_min: 0,
            r_max: 0,
            has_pov: false,
        }
    }
}

/// Events (wx labels / socket writes / stdout).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aca2Event {
    /// A widget `SetLabel` the oracle captures (`L <text>`), for the
    /// three readout labels and the status label.
    RollLabel(i32),
    PitchLabel(i32),
    YawLabel(i32),
    /// Attach path `ControllerModelLabel->SetLabel(GetProductName())`.
    ModelLabel(&'static str),
    /// `StatusLabel->SetLabel("Connected to yaAGC" / waiting)`.
    StatusConnected,
    StatusWaiting,
    /// stdout `yaACA2 is connected, socket=%d.`
    Connected(i32),
    /// 4- or 8-byte IO packet write, split like the oracle's send shim.
    Io { channel: u16, value: u16 },
}

/// Port of the stock yaACA2 state machine.
pub struct Aca2 {
    pub axes: [JAxis; NUM_AXES],
    pub roll: Axis,
    pub pitch: Axis,
    pub yaw: Axis,
    pub initialization: i32,
    joystick_connection_timeout: i32,
    attached: bool,
    // UpdateJoystick() statics (stock lines 865-866)
    last_adjusted_roll: i32,
    last_adjusted_pitch: i32,
    last_adjusted_yaw: i32,
    last31: i32,
    // Notify()/file statics
    server_socket: i32,
    last_server_socket: i32,
    startup_delay: i32,
}

impl Default for Aca2 {
    fn default() -> Self {
        let mut m = Aca2 {
            axes: [JAxis::default(); NUM_AXES],
            roll: Axis {
                axis: 0,
                positive_sense: true,
                current_adjusted_reading: 0,
                last_raw_reading: 0,
            },
            pitch: Axis {
                axis: 1,
                positive_sense: true,
                current_adjusted_reading: 0,
                last_raw_reading: 0,
            },
            yaw: Axis {
                axis: AXIS_Z,
                positive_sense: false,
                current_adjusted_reading: 0,
                last_raw_reading: 0,
            },
            initialization: 0,
            joystick_connection_timeout: 0,
            attached: false,
            last_adjusted_roll: 1000,
            last_adjusted_pitch: 1000,
            last_adjusted_yaw: 1000,
            last31: -1, // stock: static int Last31 = -1 (line 866)
            server_socket: -1,
            last_server_socket: -1,
            startup_delay: 0, // non-WIN32
        };
        m
    }
}

impl Aca2 {
    /// Stock `GetParameters()` cfg dialect (wxTextFile lines, exact keys;
    /// `ToLong` failure ⇒ 0, and note the INVERTED sense convention:
    /// `PositiveSense = (iValue == 0)`).
    pub fn load_cfg(&mut self, text: &[u8]) {
        for line in text.split(|b| *b == b'\n') {
            let s = match core::str::from_utf8(line) {
                Ok(s) => s.trim_end_matches('\r'),
                Err(_) => continue,
            };
            // wxWidgets splits at the LAST '='; keys never contain '='.
            let (name, value) = match s.rsplit_once('=') {
                Some((n, v)) => (n, v),
                None => continue,
            };
            let ivalue = value.trim().parse::<i32>().unwrap_or(0);
            if name == "Roll.Axis" {
                self.roll.axis = ivalue as usize;
            } else if name == "Roll.PositiveSense" {
                self.roll.positive_sense = ivalue == 0;
            } else if name == "Pitch.Axis" {
                self.pitch.axis = ivalue as usize;
            } else if name == "Pitch.PositiveSense" {
                self.pitch.positive_sense = ivalue == 0;
            } else if name == "Yaw.Axis" {
                self.yaw.axis = ivalue as usize;
            } else if name == "Yaw.PositiveSense" {
                self.yaw.positive_sense = ivalue == 0;
            }
        }
    }

    /// Stock `TimerClass::ServiceJoystick_wxWidgets()` (lines 694-837),
    /// with `spec` = the wxJoystick hardware report and `raw` the current
    /// (x, y, z, u, v, rudder) readings.
    pub fn service_joystick_wx<F: FnMut(Aca2Event)>(&mut self, spec: Option<JoySpec>, raw: [i32; 6], mut ev: F) {
        if !self.attached {
            if self.joystick_connection_timeout <= 0 {
                self.joystick_connection_timeout = 1000;
                if let Some(j) = spec.filter(|s| s.ok) {
                    // Attach: model label (stock line 723).
                    ev(Aca2Event::ModelLabel("ProbeJoy"));
                    // Enumerate axes (lines 722-781).
                    self.axes[0] = JAxis { has: true, minimum: j.x_min, maximum: j.x_max, ..JAxis::default() };
                    self.axes[1] = JAxis { has: true, minimum: j.y_min, maximum: j.y_max, ..JAxis::default() };
                    self.axes[2] = JAxis { has: j.has_z, minimum: j.z_min, maximum: j.z_max, ..JAxis::default() };
                    self.axes[3] = JAxis { has: j.has_u, minimum: j.u_min, maximum: j.u_max, ..JAxis::default() };
                    self.axes[4] = JAxis { has: j.has_v, minimum: j.v_min, maximum: j.v_max, ..JAxis::default() };
                    self.axes[5] = JAxis { has: j.has_rudder, minimum: j.r_min, maximum: j.r_max, ..JAxis::default() };
                    // POVCTS axis: 0..35999 when present (lines 773-779).
                    self.axes[6] = JAxis { has: j.has_pov, minimum: 0, maximum: 35999, ..JAxis::default() };
                    // Derived parameters, with the absent-axis fallback
                    // Midpoint=0 / Deadzone=13 / Divisor=2 (lines 783-795).
                    for a in self.axes.iter_mut() {
                        if a.has {
                            a.midpoint = (a.minimum + a.maximum) / 2;
                            a.deadzone = (a.maximum - a.minimum) / 20;
                            a.divisor = ((a.maximum - a.minimum) * 9 + 10 * 57) / (20 * 57);
                        } else {
                            a.midpoint = 0;
                            a.deadzone = 13;
                            a.divisor = 2;
                        }
                    }
                    self.roll.last_raw_reading = 100000;
                    self.pitch.last_raw_reading = 100000;
                    self.yaw.last_raw_reading = 100000;
                    self.initialization = 2;
                    self.attached = true;
                }
            } else {
                self.joystick_connection_timeout -= PULSE_INTERVAL;
            }
        }
        if self.attached {
            // Read all axes (lines 819-836); POV is never read back.
            self.axes[0].current_raw_reading = raw[0];
            self.axes[1].current_raw_reading = raw[1];
            if self.axes[2].has {
                self.axes[2].current_raw_reading = raw[2];
            }
            if self.axes[3].has {
                self.axes[3].current_raw_reading = raw[3];
            }
            if self.axes[4].has {
                self.axes[4].current_raw_reading = raw[4];
            }
            if self.axes[5].has {
                self.axes[5].current_raw_reading = raw[5];
            }
        }
    }

    /// Stock `TimerClass::Translate()`, sharing the verbatim math with
    /// yaACA3 via [`translate_reading`].
    fn translate(&mut self, which: usize) {
        let (axis, pos_sense, raw) = match which {
            0 => (self.roll.axis, self.roll.positive_sense, self.roll.last_raw_reading),
            1 => (self.pitch.axis, self.pitch.positive_sense, self.pitch.last_raw_reading),
            _ => (self.yaw.axis, self.yaw.positive_sense, self.yaw.last_raw_reading),
        };
        let a = &self.axes[axis];
        let i = if self.initialization < 2 {
            0
        } else {
            translate_reading(raw, a.midpoint, a.deadzone, a.divisor, pos_sense)
        };
        match which {
            0 => self.roll.current_adjusted_reading = i,
            1 => self.pitch.current_adjusted_reading = i,
            _ => self.yaw.current_adjusted_reading = i,
        }
    }

    /// Stock `yaAcaFrameClass::UpdateJoystick()` (lines 862-934).
    pub fn update_joystick<F: FnMut(Aca2Event)>(&mut self, mut ev: F) {
        if self.roll.last_raw_reading != self.axes[self.roll.axis].current_raw_reading {
            self.roll.last_raw_reading = self.axes[self.roll.axis].current_raw_reading;
            self.translate(0);
            ev(Aca2Event::RollLabel(self.roll.current_adjusted_reading));
        }
        if self.pitch.last_raw_reading != self.axes[self.pitch.axis].current_raw_reading {
            self.pitch.last_raw_reading = self.axes[self.pitch.axis].current_raw_reading;
            self.translate(1);
            ev(Aca2Event::PitchLabel(self.pitch.current_adjusted_reading));
        }
        if self.yaw.last_raw_reading != self.axes[self.yaw.axis].current_raw_reading {
            self.yaw.last_raw_reading = self.axes[self.yaw.axis].current_raw_reading;
            self.translate(2);
            ev(Aca2Event::YawLabel(self.yaw.current_adjusted_reading));
        }
        let new31 = status31_mask(
            self.roll.current_adjusted_reading,
            self.pitch.current_adjusted_reading,
            self.yaw.current_adjusted_reading,
        );
        if self.server_socket != -1 && new31 != self.last31 {
            self.last31 = new31;
            ev(Aca2Event::Io {
                channel: 0o431,
                value: 0o40077,
            });
            ev(Aca2Event::Io {
                channel: 0o031,
                value: new31 as u16,
            });
        }
        if self.roll.current_adjusted_reading != self.last_adjusted_roll {
            self.last_adjusted_roll = self.roll.current_adjusted_reading;
            self.output_translated(0o170, self.last_adjusted_roll, &mut ev);
        }
        if self.pitch.current_adjusted_reading != self.last_adjusted_pitch {
            self.last_adjusted_pitch = self.pitch.current_adjusted_reading;
            self.output_translated(0o166, self.last_adjusted_pitch, &mut ev);
        }
        if self.yaw.current_adjusted_reading != self.last_adjusted_yaw {
            self.last_adjusted_yaw = self.yaw.current_adjusted_reading;
            self.output_translated(0o167, self.last_adjusted_yaw, &mut ev);
        }
    }

    /// Stock file-static `OutputTranslated()` (lines 841-858).
    fn output_translated<F: FnMut(Aca2Event)>(&mut self, channel: u16, value: i32, ev: &mut F) {
        if self.server_socket == -1 {
            return;
        }
        ev(Aca2Event::Io {
            channel,
            value: ones_complement(value),
        });
    }

    /// Stock `TimerClass::Notify()` (lines 653-691): joystick, update,
    /// then connection management WITHOUT retry backoff.
    pub fn notify<F: FnMut(Aca2Event)>(
        &mut self,
        spec: Option<JoySpec>,
        raw: [i32; 6],
        mut call_socket: impl FnMut() -> i32,
        mut ev: F,
    ) {
        self.service_joystick_wx(spec, raw, &mut ev);
        self.update_joystick(&mut ev);
        if self.startup_delay > 0 {
            self.startup_delay -= PULSE_INTERVAL;
            return;
        }
        if self.server_socket == -1 {
            self.server_socket = call_socket();
            if self.server_socket != -1 {
                ev(Aca2Event::Connected(self.server_socket));
            }
        }
        if self.server_socket != self.last_server_socket {
            if self.server_socket == -1 {
                ev(Aca2Event::StatusWaiting);
            } else {
                ev(Aca2Event::StatusConnected);
            }
            self.last_server_socket = self.server_socket;
        }
    }

    pub fn set_server_socket(&mut self, fd: i32) {
        self.server_socket = fd;
    }
}
