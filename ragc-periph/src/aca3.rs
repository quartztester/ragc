//! yaACA3 (LM rotational hand-controller) channel-emitter core.
//!
//! Literal transcription of the deterministic (non-SDL, non-socket) core of
//! the pinned stock `yaACA3/yaACA3.c` (VirtualAGC baseline).  Transport and
//! SDL hardware access are modeled as inputs/outputs: the caller scripts raw
//! axis readings and receives the `(channel, value)` IO packets the stock
//! program would send to yaAGC plus its local display events.
//!
//! Stock provenance (pinned HEAD):
//! - `Translate()`          — raw reading → −57..+57 adjusted reading
//! - `UpdateJoystick()`     — change detection + translate dispatch
//! - `PrintJoy()`           — ch31 status word, ch170/166/167 emission,
//!                            ch431 mask packet, local display line
//! - `OutputTranslated()`   — 1's-complement encoding of negatives
//! - `ServiceJoystick_sdl()` state machine (initialization / attach / axis
//!   parameter derivation) with the SDL calls turned into arguments.
//!
//! Differential goldens: `tests/golden/aca3_basic.*` vs the stock-linked
//! oracle in `oracle/aca3_probe.c`.

/// Maximum number of physical joystick axes supported (stock `NUM_AXES`).
pub const NUM_AXES: usize = 10;
/// Stock `PULSE_INTERVAL` = `UPDATE_INTERVAL` = 7 on non-Apple builds.
pub const PULSE_INTERVAL: i32 = 7;

/// Stock `pAxis_t`: physical-axis info; SDL drivers always use the same
/// derived parameters, kept variable as in stock.
#[derive(Clone, Copy)]
pub struct PAxis {
    pub has: bool,
    pub minimum: i32,
    pub maximum: i32,
    pub current_raw_reading: i32,
    pub midpoint: i32,
    pub deadzone: i32,
    pub divisor: i32,
}

/// Stock `Translate()` core math, shared with `aca1`/`aca2` (yaACA and
/// yaACA2 run byte-identical translate arithmetic on their joystick axes):
/// subtract midpoint, flip polarity if `!positive_sense`, clamp out of the
/// ±`deadzone` band, integer-divide by `divisor` (C truncates toward zero,
/// same as Rust), then clamp to ±57.
pub fn translate_reading(
    raw: i32,
    midpoint: i32,
    deadzone: i32,
    divisor: i32,
    positive_sense: bool,
) -> i32 {
    let mut i = raw - midpoint;
    if !positive_sense {
        i = -i;
    }
    if i > 0 {
        i -= deadzone;
        if i < 0 {
            i = 0;
        }
    } else if i < 0 {
        i += deadzone;
        if i > 0 {
            i = 0;
        }
    }
    i /= divisor;
    if i > 57 {
        57
    } else if i < -57 {
        -57
    } else {
        i
    }
}

/// Stock `PrintJoy()` ch31 status-word masks (shared by aca1/aca2/aca3):
/// roll −/+ clear 0o40040/0o40020, yaw −/+ clear 0o40010/0o40004, pitch
/// −/+ clear 0o40002/0o40001 from the all-ones 15-bit word.
pub fn status31_mask(roll: i32, pitch: i32, yaw: i32) -> i32 {
    let mut new31: i32 = 0o77777;
    if roll < 0 {
        new31 &= !0o40040;
    } else if roll > 0 {
        new31 &= !0o40020;
    }
    if yaw < 0 {
        new31 &= !0o40010;
    } else if yaw > 0 {
        new31 &= !0o40004;
    }
    if pitch < 0 {
        new31 &= !0o40002;
    } else if pitch > 0 {
        new31 &= !0o40001;
    }
    new31
}

impl PAxis {
    fn new() -> Self {
        PAxis {
            has: false,
            minimum: 0,
            maximum: 0,
            current_raw_reading: 0,
            midpoint: 0,
            deadzone: 0,
            divisor: 0,
        }
    }
}

/// Stock `Axis_t`: logical axis (Pitch, Roll, Yaw).
#[derive(Clone, Copy, Default)]
pub struct Axis {
    pub axis: usize,
    pub positive_sense: bool,
    pub current_adjusted_reading: i32,
    pub last_raw_reading: i32,
}

/// Events the stock program emits (stdout lines / socket packets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aca3Event {
    /// A stock stdout line (without the shim-duplicated lines — see test).
    Log(&'static str),
    /// stdout `"Joystick controller model:  %s\n"` (name injected by caller).
    JoyModel(&'static str),
    /// stdout `"Joystick axes are: #0 #1 ... \n"` flattened to one event.
    JoyAxes(u8),
    /// A 4-byte IO packet `FormIoPacket(channel, value)` to the server.
    Io { channel: u16, value: u16 },
    /// Local display refresh `\rRoll=%+03d\tPitch=%+03d\tYaw=%+03d`.
    Display { roll: i32, pitch: i32, yaw: i32 },
    /// stdout `"\nConnection to server established on socket %d\n"`.
    Connected(i32),
}

/// Port of the stock yaACA3 client state machine.
pub struct Aca3 {
    pub axes: [PAxis; NUM_AXES],
    pub initialization: i32,
    pub roll: Axis,
    pub pitch: Axis,
    pub yaw: Axis,
    num_axes: i32,
    joystick_connection_timeout: i32,
    last_roll: i32,
    last_pitch: i32,
    last_yaw: i32,
    first: bool,
    last31: i32,
    server_socket: i32,
    startup_delay: i32,
}

impl Default for Aca3 {
    fn default() -> Self {
        let mut m = Aca3 {
            axes: [PAxis::new(); NUM_AXES],
            initialization: 0,
            roll: Axis::default(),
            pitch: Axis::default(),
            yaw: Axis::default(),
            num_axes: 0,
            joystick_connection_timeout: 0,
            last_roll: 1000,
            last_pitch: 1000,
            last_yaw: 1000,
            first: true,
            last31: 0,
            server_socket: -1,
            startup_delay: 0, // stock: 0 on non-WIN32
        };
        m.default_parameters();
        // main(): all adjusted readings and raw stamps start at zero.
        m.roll.current_adjusted_reading = 0;
        m.roll.last_raw_reading = 0;
        m.pitch.current_adjusted_reading = 0;
        m.pitch.last_raw_reading = 0;
        m.yaw.current_adjusted_reading = 0;
        m.yaw.last_raw_reading = 0;
        m
    }
}

impl Aca3 {
    /// Stock `DefaultParameters()` (non-WIN32 branch: yaw on axis 2,
    /// negative sense).
    pub fn default_parameters(&mut self) {
        self.roll.axis = 0;
        self.roll.positive_sense = true;
        self.pitch.axis = 1;
        self.pitch.positive_sense = true;
        self.yaw.axis = 2;
        self.yaw.positive_sense = false;
    }

    /// Stock `Translate()` — converts `Axis::last_raw_reading` to the
    /// adjusted −57..+57 reading.  C integer division truncates toward
    /// zero, same as Rust.
    pub fn translate(&mut self, which: usize) {
        let init = self.initialization;
        let mut i: i32;
        if init < 2 {
            i = 0;
        } else {
            let axis = match which {
                0 => self.roll.axis,
                1 => self.pitch.axis,
                _ => self.yaw.axis,
            };
            let positive_sense = match which {
                0 => self.roll.positive_sense,
                1 => self.pitch.positive_sense,
                _ => self.yaw.positive_sense,
            };
            i = match which {
                0 => self.roll.last_raw_reading,
                1 => self.pitch.last_raw_reading,
                _ => self.yaw.last_raw_reading,
            };
            i = translate_reading(
                i,
                self.axes[axis].midpoint,
                self.axes[axis].deadzone,
                self.axes[axis].divisor,
                positive_sense,
            );
        }
        match which {
            0 => self.roll.current_adjusted_reading = i,
            1 => self.pitch.current_adjusted_reading = i,
            _ => self.yaw.current_adjusted_reading = i,
        }
    }

    /// Stock `ServiceJoystick_sdl()` with the SDL calls supplied as
    /// arguments (`num_joysticks`, `num_axes` from the driver, `raw` the
    /// current `SDL_JoystickGetAxis` readings for logical axes
    /// (roll, pitch, yaw) in physical-axis order).
    ///
    /// `sdl_init_ok`: `SDL_Init(SDL_INIT_JOYSTICK) == 0`.
    /// `open_ok`: `SDL_JoystickOpen() != NULL`.
    pub fn service_joystick_sdl<F: FnMut(Aca3Event)>(
        &mut self,
        sdl_init_ok: bool,
        num_joysticks: i32,
        open_ok: bool,
        num_axes: i32,
        joy_name: &'static str,
        raw: &[i32; 3],
        mut ev: F,
    ) {
        if self.initialization < 1 {
            if self.initialization == -1 {
                return; // permanent error
            }
            self.initialization = if sdl_init_ok { 0 } else { -1 };
            if self.initialization == 0 {
                self.initialization = 1;
                ev(Aca3Event::Log("SDL library initialized."));
            } else {
                self.initialization = -1;
                ev(Aca3Event::Log("Cannot initialize joystick driver."));
                return;
            }
        }

        if self.initialization < 2 {
            if self.joystick_connection_timeout <= 0 {
                self.joystick_connection_timeout = 1000;
                if num_joysticks > 0 /* ControllerNumber == 0 */ {
                    ev(Aca3Event::Log("Checking if can talk to joystick."));
                    if !open_ok {
                        ev(Aca3Event::Log("... Cannot, trying again later."));
                        return;
                    }
                    ev(Aca3Event::JoyModel(joy_name));
                    self.num_axes = if num_axes > NUM_AXES as i32 {
                        NUM_AXES as i32
                    } else {
                        num_axes
                    };
                    if self.num_axes < 2 {
                        ev(Aca3Event::Log(
                            "Not enough axes on this joystick, retrying later.",
                        ));
                        return;
                    }
                    self.initialization = 2;
                    ev(Aca3Event::JoyAxes(self.num_axes as u8));
                    // Stock sets Has/Minimum/Maximum/CurrentRaw for k in
                    // 0..NumAxes, then derives parameters for ALL NUM_AXES.
                    for k in 0..self.num_axes as usize {
                        self.axes[k].has = true;
                        self.axes[k].minimum = -32768;
                        self.axes[k].maximum = 32767;
                        self.axes[k].current_raw_reading = 0;
                    }
                    for a in self.axes.iter_mut() {
                        a.midpoint = (a.minimum + a.maximum) / 2;
                        a.deadzone = (a.maximum - a.minimum) / 20;
                        a.divisor =
                            ((a.maximum - a.minimum) * 9 + 10 * 57) / (20 * 57);
                    }
                    self.roll.last_raw_reading = 100000;
                    self.pitch.last_raw_reading = 100000;
                    self.yaw.last_raw_reading = 100000;
                } else {
                    ev(Aca3Event::Log(
                        "Not enough joystick controllers attached, trying later.",
                    ));
                    // stock SDL_Quit() + Initialization = 0
                    self.initialization = 0;
                }
            } else {
                self.joystick_connection_timeout -= PULSE_INTERVAL;
            }
        }

        if self.initialization == 2 {
            self.axes[self.roll.axis].current_raw_reading = raw[0];
            self.axes[self.pitch.axis].current_raw_reading = raw[1];
            self.axes[self.yaw.axis].current_raw_reading = raw[2];
        }
    }

    /// Stock `UpdateJoystick()`.
    pub fn update_joystick(&mut self) {
        if self.roll.last_raw_reading != self.axes[self.roll.axis].current_raw_reading {
            self.roll.last_raw_reading = self.axes[self.roll.axis].current_raw_reading;
            self.translate(0);
        }
        if self.pitch.last_raw_reading != self.axes[self.pitch.axis].current_raw_reading {
            self.pitch.last_raw_reading = self.axes[self.pitch.axis].current_raw_reading;
            self.translate(1);
        }
        if self.num_axes >= 3
            && self.yaw.last_raw_reading != self.axes[self.yaw.axis].current_raw_reading
        {
            self.yaw.last_raw_reading = self.axes[self.yaw.axis].current_raw_reading;
            self.translate(2);
        }
    }

    /// Stock `OutputTranslated()` value encoding: negative readings go out
    /// as 1's complement within 15 bits.
    pub fn ones_complement(value: i32) -> u16 {
        if value < 0 {
            (0o77777 & !(-value)) as u16
        } else {
            value as u16
        }
    }

    /// Stock `PrintJoy()` — emits the ch31 status word (with its ch431
    /// mask packet) and changed ch170/166/167 axis values, then the local
    /// display line.  Only called by the driver when `initialization >= 2`
    /// (stock main-loop guard).
    pub fn print_joy<F: FnMut(Aca3Event)>(&mut self, mut ev: F) {
        let mut changed = false;
        let new31 = status31_mask(
            self.roll.current_adjusted_reading,
            self.pitch.current_adjusted_reading,
            self.yaw.current_adjusted_reading,
        );
        if self.server_socket != -1 && (new31 != self.last31 || self.first) {
            self.last31 = new31;
            // Stock sends the ch431 mask packet and the ch31 word inside
            // one 8-byte write; both decode as `O 0031 ...` because the
            // stock 8-bit ParseIoPacket view aliases 0o431 onto 0o31.
            ev(Aca3Event::Io {
                channel: 0o431,
                value: 0o40077,
            });
            ev(Aca3Event::Io {
                channel: 0o031,
                value: new31 as u16,
            });
        }
        if self.roll.current_adjusted_reading != self.last_roll || self.first {
            if self.server_socket != -1 {
                ev(Aca3Event::Io {
                    channel: 0o170,
                    value: Self::ones_complement(self.roll.current_adjusted_reading),
                });
            }
            changed = true;
        }
        if self.pitch.current_adjusted_reading != self.last_pitch || self.first {
            if self.server_socket != -1 {
                ev(Aca3Event::Io {
                    channel: 0o166,
                    value: Self::ones_complement(self.pitch.current_adjusted_reading),
                });
            }
            changed = true;
        }
        if self.yaw.current_adjusted_reading != self.last_yaw || self.first {
            if self.server_socket != -1 {
                ev(Aca3Event::Io {
                    channel: 0o167,
                    value: Self::ones_complement(self.yaw.current_adjusted_reading),
                });
            }
            changed = true;
        }
        if changed {
            ev(Aca3Event::Display {
                roll: self.roll.current_adjusted_reading,
                pitch: self.pitch.current_adjusted_reading,
                yaw: self.yaw.current_adjusted_reading,
            });
            self.last_roll = self.roll.current_adjusted_reading;
            self.last_pitch = self.pitch.current_adjusted_reading;
            self.last_yaw = self.yaw.current_adjusted_reading;
            self.first = false;
        }
    }

    /// Stock `PulseACA()` connection management (recv loop is a no-op: the
    /// probe's recv shim reports EAGAIN/0/9-style "no data" every time).
    /// `call_socket` returns the new fd or -1.
    pub fn pulse_aca<F: FnMut(Aca3Event)>(&mut self, mut call_socket: impl FnMut() -> i32, mut ev: F) {
        if self.startup_delay > 0 {
            self.startup_delay -= PULSE_INTERVAL;
            return;
        }
        if self.server_socket == -1 {
            self.server_socket = call_socket();
            if self.server_socket != -1 {
                ev(Aca3Event::Connected(self.server_socket));
            } else {
                self.startup_delay = 1000;
            }
        }
    }

    /// Expose the socket fd for the driver (stock `ServerSocket`).
    pub fn set_server_socket(&mut self, fd: i32) {
        self.server_socket = fd;
    }

    pub fn server_socket(&self) -> i32 {
        self.server_socket
    }
}
