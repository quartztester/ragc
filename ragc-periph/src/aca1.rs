//! yaACA (Allegro, 2005/2009 lineage) channel-emitter core.
//!
//! Literal transcription of the deterministic (non-Allegro, non-socket)
//! core of the pinned stock `yaACA/yaACA.c` (VirtualAGC baseline), the
//! predecessor of `aca3` (yaACA3).  Joystick hardware, sockets and the
//! wall clock are arguments/events, exactly as in [`crate::aca3`].
//!
//! Stock provenance (pinned HEAD, `yaACA/yaACA.c`):
//! - `DefaultParameters()` / `GetParameters()` — Logitech 3D Pro defaults
//!   and the `yaACA-N.cfg` parser (Roll/Pitch/Yaw `.Stick/.Axis/.Offset/
//!   .Factor` keys; `WriteParameters` is env plumbing, not ported).
//! - `OutputTranslated()` — |v| clamp to 127, |13 detent, (v-13)/2
//!   scaling, 1's-complement encoding of negatives (lines 280-317).
//! - `PrintJoy()` — ch31 status word from the *scaled* (not translated)
//!   readings with `DETENT=13` thresholds, ch431 mask packet,
//!   ch170/166/167 change dispatch, local display line (lines 319-393).
//! - `PulseACA()` — connection manager (lines 401-461; recv drain is a
//!   no-op, stock parses nothing from yaAGC).
//!
//! Stock quirks pinned by the golden: `LastPitch`/`LastYaw` start at 0
//! while `LastRoll` starts at 1000 (line 138); the ch431 mask packet
//! aliases onto ch31 in the stock `ParseIoPacket` view; the display
//! prints the scaled reading with the *persisted* translated value.
//!
//! Differential golden: `tests/golden/aca1_basic.*` vs the stock-linked
//! oracle in `oracle/aca1_probe.c`.

/// Stock `DETENT`.
pub const DETENT: i32 = 13;
/// Stock `UPDATE_INTERVAL` on non-Apple builds.
pub const UPDATE_INTERVAL: i32 = 7;
/// Stock default `sPortnum`.
pub const DEFAULT_PORT: u16 = 19803;

/// Stock `joy[Controller].stick[s].axis[a].pos` readings consumed via the
/// resolved Roll/Pitch/Yaw pointers (2 sticks x 4 axes per stick, like the
/// Allegro `JOYSTICK_INFO` layout the fake-allegro oracle uses).
#[derive(Clone, Copy)]
pub struct JoyPos {
    pub pos: [[i32; 4]; 2],
}

impl Default for JoyPos {
    fn default() -> Self {
        JoyPos { pos: [[0; 4]; 2] }
    }
}

/// Events the stock program emits (stdout lines / socket packets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aca1Event {
    /// A 4- or 8-byte IO packet write to the server (already split into
    /// its packets, like the oracle's `send` shim decodes them).
    Io { channel: u16, value: u16 },
    /// Local display refresh `\rRoll=%+04d (%+03d) ...` (scaled values +
    /// persisted translated values).
    Display {
        s_roll: i32,
        s_pitch: i32,
        s_yaw: i32,
        t_roll: i32,
        t_pitch: i32,
        t_yaw: i32,
    },
    /// stdout "\nConnection to server established on socket %d\n".
    Connected(i32),
}

/// Port of the stock yaACA client state machine.
pub struct Aca1 {
    // cfg-driven axis mapping (stock Roll/Pitch/YawStick/Axis/Offset/Factor)
    pub roll_stick: usize,
    pub roll_axis: usize,
    pub pitch_stick: usize,
    pub pitch_axis: usize,
    pub yaw_stick: usize,
    pub yaw_axis: usize,
    pub roll_factor: f32,
    pub pitch_factor: f32,
    pub yaw_factor: f32,
    pub roll_offset: i32,
    pub pitch_offset: i32,
    pub yaw_offset: i32,
    // PrintJoy() statics
    last_roll: i32,
    last_pitch: i32,
    last_yaw: i32,
    first: bool,
    last31: i32,
    trans_roll: i32,
    trans_pitch: i32,
    trans_yaw: i32,
    server_socket: i32,
    startup_delay: i32,
}

impl Default for Aca1 {
    fn default() -> Self {
        let mut m = Aca1 {
            roll_stick: 0,
            roll_axis: 0,
            pitch_stick: 0,
            pitch_axis: 1, // non-Apple default (stock lines 159-162)
            yaw_stick: 1,  // non-Apple: YawStick = 1 (lines 163-167)
            yaw_axis: 0,
            roll_factor: 1.0,
            pitch_factor: 1.0,
            yaw_factor: -1.0, // stock line 171
            roll_offset: 0,
            pitch_offset: 0,
            yaw_offset: 0, // non-WIN32 default (stock lines 174-178)
            // Stock statics: LastRoll = 1000 but LastPitch/LastYaw = 0
            // (line 138) — an asymmetry the golden pins.
            last_roll: 1000,
            last_pitch: 0,
            last_yaw: 0,
            first: true,
            last31: 0,
            trans_roll: 0,
            trans_pitch: 0,
            trans_yaw: 0,
            server_socket: -1,
            startup_delay: 0, // non-WIN32
        };
        m
    }
}

impl Aca1 {
    /// Stock `GetParameters()` cfg parse (the `yaACA-N.cfg` lines, exact
    /// keys; factors use C `sscanf %f`, replicated by an f32 parse).
    /// Unknown/malformed lines are ignored, exactly like the stock
    /// `sscanf` chain.
    pub fn load_cfg(&mut self, text: &[u8]) {
        for line in text.split(|b| *b == b'\n') {
            let s = match core::str::from_utf8(line) {
                Ok(s) => s.trim_end_matches('\r'),
                Err(_) => continue,
            };
            if let Some(v) = int_after(s, "Roll.Stick=") {
                self.roll_stick = v as usize;
            } else if let Some(v) = int_after(s, "Roll.Axis=") {
                self.roll_axis = v as usize;
            } else if let Some(v) = int_after(s, "Roll.Offset=") {
                self.roll_offset = v;
            } else if let Some(f) = float_after(s, "Roll.Factor=") {
                self.roll_factor = f;
            } else if let Some(v) = int_after(s, "Pitch.Stick=") {
                self.pitch_stick = v as usize;
            } else if let Some(v) = int_after(s, "Pitch.Axis=") {
                self.pitch_axis = v as usize;
            } else if let Some(v) = int_after(s, "Pitch.Offset=") {
                self.pitch_offset = v;
            } else if let Some(f) = float_after(s, "Pitch.Factor=") {
                self.pitch_factor = f;
            } else if let Some(v) = int_after(s, "Yaw.Stick=") {
                self.yaw_stick = v as usize;
            } else if let Some(v) = int_after(s, "Yaw.Axis=") {
                self.yaw_axis = v as usize;
            } else if let Some(v) = int_after(s, "Yaw.Offset=") {
                self.yaw_offset = v;
            } else if let Some(f) = float_after(s, "Yaw.Factor=") {
                self.yaw_factor = f;
            }
        }
    }

    fn scaled(&self, joy: &JoyPos) -> (i32, i32, i32) {
        // Stock lines 329-331: int = int * float + int — f32 multiply,
        // f32 add, then C truncation toward zero.
        let r = joy.pos[self.roll_stick][self.roll_axis] as f32 * self.roll_factor
            + self.roll_offset as f32;
        let p = joy.pos[self.pitch_stick][self.pitch_axis] as f32 * self.pitch_factor
            + self.pitch_offset as f32;
        let y = joy.pos[self.yaw_stick][self.yaw_axis] as f32 * self.yaw_factor
            + self.yaw_offset as f32;
        (r as i32, p as i32, y as i32)
    }

    /// Stock `OutputTranslated()` — returns the translated reading and
    /// (when connected) emits the ch170/166/167 packet with negatives as
    /// 1's complement within 15 bits.
    pub fn output_translated<F: FnMut(Aca1Event)>(channel: u16, value: i32, socket: i32, ev: &mut F) -> i32 {
        let mut v = value;
        let sign = v < 0;
        if sign {
            v = -v;
        }
        if v > 127 {
            v = 127;
        }
        v = if v < 13 { 0 } else { (v - 13) / 2 };
        let translated = if sign { -v } else { v };
        if socket != -1 {
            let wire = if sign { (0o77777 & !v) as u16 } else { v as u16 };
            ev(Aca1Event::Io {
                channel,
                value: wire,
            });
        }
        translated
    }

    /// Stock `PrintJoy()` (lines 319-393).
    pub fn print_joy<F: FnMut(Aca1Event)>(&mut self, joy: &JoyPos, mut ev: F) {
        let (sr, sp, sy) = self.scaled(joy);
        // Report to yaAGC: status word from the SCALED readings.
        let mut new31: i32 = 0o77777;
        if sr <= -DETENT {
            new31 &= !0o40040;
        } else if sr >= DETENT {
            new31 &= !0o40020;
        }
        if sy <= -DETENT {
            new31 &= !0o40010;
        } else if sy >= DETENT {
            new31 &= !0o40004;
        }
        if sp <= -DETENT {
            new31 &= !0o40002;
        } else if sp >= DETENT {
            new31 &= !0o40001;
        }
        if self.server_socket != -1 && (new31 != self.last31 || self.first) {
            // 8-byte write: ch431 mask + ch31 word; the oracle decodes
            // both, the ch431 aliasing onto ch31 (stock 8-bit view).
            self.last31 = new31;
            ev(Aca1Event::Io {
                channel: 0o431,
                value: 0o40077,
            });
            ev(Aca1Event::Io {
                channel: 0o031,
                value: new31 as u16,
            });
        }
        let mut changed = false;
        if sr != self.last_roll || self.first {
            self.trans_roll = Self::output_translated(0o170, sr, self.server_socket, &mut ev);
            changed = true;
        }
        if sp != self.last_pitch || self.first {
            self.trans_pitch = Self::output_translated(0o166, sp, self.server_socket, &mut ev);
            changed = true;
        }
        if sy != self.last_yaw || self.first {
            self.trans_yaw = Self::output_translated(0o167, sy, self.server_socket, &mut ev);
            changed = true;
        }
        if changed {
            ev(Aca1Event::Display {
                s_roll: sr,
                s_pitch: sp,
                s_yaw: sy,
                t_roll: self.trans_roll,
                t_pitch: self.trans_pitch,
                t_yaw: self.trans_yaw,
            });
            self.last_roll = sr;
            self.last_pitch = sp;
            self.last_yaw = sy;
            self.first = false;
        }
    }

    /// Stock `PulseACA()` (lines 401-461); the recv drain is a no-op
    /// (the oracle's recv shim reports "no data", stock parses nothing).
    pub fn pulse_aca<F: FnMut(Aca1Event)>(
        &mut self,
        mut call_socket: impl FnMut() -> i32,
        mut ev: F,
    ) {
        if self.startup_delay > 0 {
            self.startup_delay -= UPDATE_INTERVAL;
            return;
        }
        if self.server_socket == -1 {
            self.server_socket = call_socket();
            if self.server_socket != -1 {
                ev(Aca1Event::Connected(self.server_socket));
            } else {
                self.startup_delay = 1000;
            }
        }
    }

    pub fn set_server_socket(&mut self, fd: i32) {
        self.server_socket = fd;
    }

    pub fn server_socket(&self) -> i32 {
        self.server_socket
    }
}

fn int_after(s: &str, key: &str) -> Option<i32> {
    s.strip_prefix(key).and_then(|v| v.trim().parse::<i32>().ok())
}

fn float_after(s: &str, key: &str) -> Option<f32> {
    s.strip_prefix(key).and_then(|v| v.trim().parse::<f32>().ok())
}
