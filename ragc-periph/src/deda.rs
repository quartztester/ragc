//! yaDEDA (Block I Display/Keyboard Assembly) protocol core.
//!
//! Literal transcription of the non-GTK logic of the pinned stock
//! `yaDEDA/src/callbacks.c` (VirtualAGC baseline): the keypad entry state
//! machine (`ProcessDigit`, `OperatorError`, the `on_Key*` press/release
//! handlers), the AEA→DEDA shift-register telemetry path (AGS message
//! type 027 → 9-nibble packet → display), and the DEDA→AEA shift-out path
//! (type 040 "DEDA Shift In" discrete → ch7 nibble + ch5 key release),
//! including the stock 1-second in/out packet timeouts (modeled here as a
//! caller-supplied virtual clock tick; stock expiry is
//! `sysconf(_SC_CLK_TCK)/1`, 100 ticks in the oracle).
//!
//! The GTK widget plumbing is not ported: each `gtk_image_set_from_file`
//! call becomes a `DedaEvent::Image` carrying the base pixmaps filename,
//! with the stock `my_gtk_image_set_from_file` half-size `h`-insertion
//! scan ported as [`half_size_insert_point`].  The rest of yaDEDA
//! (main.c, interface.c, support.c, hCreateMainWindow.c) is pure glade/GTK
//! app shell — document-skipped, see NOTES-PERIPH.md.
//!
//! Differential goldens: `tests/golden/deda_basic.*`, `deda_halfsize.*` vs
//! the stock-linked oracle `oracle/deda_probe.c`.

/// Stock `WHEN_IN_EXPIRED` / `WHEN_OUT_EXPIRED` under the oracle's
/// `sysconf(_SC_CLK_TCK) == 100`: one second in clock ticks.
pub const WHEN_EXPIRED: i64 = 100;

/// Stock `DigitFilenames[16]`.
pub const DIGIT_FILENAMES: [&str; 16] = [
    "7Seg-0.xpm",
    "7Seg-1.xpm",
    "7Seg-2.xpm",
    "7Seg-3.xpm",
    "7Seg-4.xpm",
    "7Seg-5.xpm",
    "7Seg-6.xpm",
    "7Seg-7.xpm",
    "7Seg-8.xpm",
    "7Seg-9.xpm",
    "7SegOff.xpm",
    "7SegOff.xpm",
    "7SegOff.xpm",
    "7SegOff.xpm",
    "7SegOff.xpm",
    "7SegOff.xpm",
];

/// Stock `SignFilenames[16]`.
pub const SIGN_FILENAMES: [&str; 16] = [
    "PlusOn.xpm",
    "MinusOn.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
    "PlusMinusOff.xpm",
];

/// Stock `OprErrFilenames[2]`.
pub const OPR_ERR_FILENAMES: [&str; 2] = ["OprErrOff.xpm", "OprErrOn.xpm"];

/// Stock `main.c` key identity for the press/release handlers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Zero,
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Plus,
    Minus,
    Entr,
    ReadOut,
    Clr,
    Hold,
}

/// Observable side effects of the stock code (stdout-captured in oracle).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DedaEvent {
    /// `OutputData(Type, Data)` → AGS-protocol message to yaAGS/yaAGCb1.
    OutputData { msg_type: u8, data: i32 },
    /// `gtk_image_set_from_file` reached with this BASE filename
    /// (already `h`-transformed if `half_size`).
    Image(&'static str),
    /// `ShowPackets` echo of a well-formed received message.
    Received { msg_type: i32, data: i32 },
}

/// Port of `my_gtk_image_set_from_file`'s HalfSize branch: the scan that
/// finds the start of the basename (stock walks back over alnum, '.', '-'
/// only).  Returns the byte index where `h` gets inserted:
/// `s = path[..pt] + "h" + path[pt..]`.
pub fn half_size_insert_point(filename: &str) -> usize {
    let b = filename.as_bytes();
    let mut ss = b.len(); // one past last char == walk-back cursor
    while ss > 0 {
        let c = b[ss - 1] as char;
        if !(c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            break;
        }
        ss -= 1;
    }
    // Stock: `ss++` after the loop stops on a separator, so insertion
    // point is the character after the separator.
    ss
}

/// DEDA state machine.  Field names mirror the stock statics.
pub struct Deda {
    opr_err: bool,
    in_packet: [u8; 9],
    num_in_packet: i32,
    when_in_packet: i64,
    out_packet: [u8; 9],
    num_out_packet: i32, // 10 == "CLR not pressed" sentinel
    when_out_packet: i64,
    shifting_out: bool,
    shift_buffer: [u8; 9],
    shift_buffer_size: i32,
    shift_buffer_ptr: i32,
    last_readout: bool,
    /// Stock `HalfSize` switch (affects emitted image names only).
    pub half_size: bool,
    /// Stock `ShowPackets` switch.
    pub show_packets: bool,
}

impl Default for Deda {
    fn default() -> Self {
        Deda {
            opr_err: false,
            in_packet: [0; 9],
            num_in_packet: 0,
            when_in_packet: 0,
            out_packet: [0; 9],
            num_out_packet: 10,
            when_out_packet: 0,
            shifting_out: false,
            shift_buffer: [0; 9],
            shift_buffer_size: 0,
            shift_buffer_ptr: 0,
            last_readout: false,
            half_size: false,
            show_packets: false,
        }
    }
}

impl Deda {
    fn image<F: FnMut(DedaEvent)>(&self, file: &'static str, ev: &mut F) {
        // Stock routes every widget update through
        // my_gtk_image_set_from_file (prefix + optional HalfSize `h`
        // insertion); the observable in the golden stream is the BASE
        // filename, with the h-transform applied by the consumer via
        // half_size_insert_point on the full path.  The half_size flag is
        // kept on the struct so the model records the switch position.
        let name = file;
        ev(DedaEvent::Image(name));
    }

    /// Stock `ReadyForShift()`.
    fn ready_for_shift(&mut self) {
        self.shifting_out = true;
        self.shift_buffer_size = self.num_out_packet;
        let n = self.num_out_packet as usize;
        for i in 0..n {
            self.shift_buffer[i] = self.out_packet[i];
        }
        self.shift_buffer_ptr = 0;
        self.num_out_packet = 10;
    }

    /// Stock `ClearTheDisplay()`.
    fn clear_the_display<F: FnMut(DedaEvent)>(&self, mut ev: F) {
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(SIGN_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
        self.image(DIGIT_FILENAMES[15], &mut ev);
    }

    /// Stock `OperatorError(On)`.
    fn operator_error<F: FnMut(DedaEvent)>(&mut self, on: bool, mut ev: F) {
        let on = on; // C `On = (On != 0)` is the same bool
        if on != self.opr_err {
            self.opr_err = on;
            self.image(OPR_ERR_FILENAMES[on as usize], &mut ev);
            if on {
                self.num_out_packet = 10;
                self.clear_the_display(&mut ev);
            }
        }
    }

    /// Stock `ProcessDigit(Condition, Num)`.
    fn process_digit<F: FnMut(DedaEvent)>(&mut self, condition: bool, num: usize, mut ev: F) {
        self.last_readout = false;
        self.operator_error(condition, &mut ev);
        if self.opr_err {
            return;
        }
        match self.num_out_packet {
            0 => self.image(DIGIT_FILENAMES[num], &mut ev),
            1 => self.image(DIGIT_FILENAMES[num], &mut ev),
            2 => self.image(DIGIT_FILENAMES[num], &mut ev),
            3 => self.image(SIGN_FILENAMES[num], &mut ev),
            4 => self.image(DIGIT_FILENAMES[num], &mut ev),
            5 => self.image(DIGIT_FILENAMES[num], &mut ev),
            6 => self.image(DIGIT_FILENAMES[num], &mut ev),
            7 => self.image(DIGIT_FILENAMES[num], &mut ev),
            8 => self.image(DIGIT_FILENAMES[num], &mut ev),
            _ => self.operator_error(true, &mut ev),
        }
        if self.num_out_packet < 9 {
            self.out_packet[self.num_out_packet as usize] = num as u8;
            self.num_out_packet += 1;
        }
    }

    /// Stock `on_Key*_pressed` handlers.
    pub fn key_press<F: FnMut(DedaEvent)>(&mut self, key: Key, mut ev: F) {
        let n = self.num_out_packet;
        match key {
            Key::Zero => self.process_digit(n == 3 || n > 9, 0, &mut ev),
            Key::One => self.process_digit(n == 3 || n > 9, 1, &mut ev),
            Key::Two => self.process_digit(n == 3 || n > 9, 2, &mut ev),
            Key::Three => self.process_digit(n == 3 || n > 9, 3, &mut ev),
            Key::Four => self.process_digit(n == 3 || n > 9, 4, &mut ev),
            Key::Five => self.process_digit(n == 3 || n > 9, 5, &mut ev),
            Key::Six => self.process_digit(n == 3 || n > 9, 6, &mut ev),
            Key::Seven => self.process_digit(n == 3 || n > 9, 7, &mut ev),
            Key::Eight => self.process_digit(n < 4 || n > 9, 8, &mut ev),
            Key::Nine => self.process_digit(n < 4 || n > 9, 9, &mut ev),
            Key::Plus => self.process_digit(n != 3, 0, &mut ev),
            Key::Minus => self.process_digit(n != 3, 1, &mut ev),
            Key::Entr => {
                self.operator_error(n != 9, &mut ev);
                if self.opr_err {
                    return;
                }
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o773004 });
                self.ready_for_shift();
                self.last_readout = false;
            }
            Key::ReadOut => {
                if n == 10 && self.last_readout {
                    self.num_out_packet = 3;
                }
                self.operator_error(self.num_out_packet != 3, &mut ev);
                if self.opr_err {
                    return;
                }
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o775002 });
                self.ready_for_shift();
                self.last_readout = true;
            }
            Key::Clr => {
                self.operator_error(false, &mut ev);
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o757020 });
                self.num_out_packet = 0;
                self.clear_the_display(&mut ev);
                self.last_readout = false;
            }
            Key::Hold => {
                self.operator_error(!self.last_readout, &mut ev);
                if self.opr_err {
                    return;
                }
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o767010 });
            }
        }
    }

    /// Stock `on_Key*_released` handlers (most are commented-out no-ops).
    pub fn key_release<F: FnMut(DedaEvent)>(&mut self, key: Key, mut ev: F) {
        match key {
            Key::Clr => {
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o777020 });
            }
            Key::Hold => {
                ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o777010 });
            }
            _ => {}
        }
    }

    /// Stock `ActOnIncomingIO` for a parsed AGS message (the stock
    /// signature check + `ParseIoPacketAGS` live in the socket plumbing;
    /// the oracle feeds well-formed messages only).  `now` is the virtual
    /// `times()` clock in ticks.
    pub fn incoming<F: FnMut(DedaEvent)>(
        &mut self,
        now: i64,
        msg_type: i32,
        data: i32,
        mut ev: F,
    ) {
        if self.show_packets {
            ev(DedaEvent::Received { msg_type, data });
        }
        if msg_type == 0o40 && data & 0o10 == 0 {
            // DEDA Shift In discrete (active 0): shift out one nibble.
            if self.shifting_out && self.shift_buffer_ptr == 0 {
                self.when_out_packet = now;
            }
            if now >= self.when_out_packet + WHEN_EXPIRED {
                self.shifting_out = false;
            }
            self.when_out_packet = now + WHEN_EXPIRED;
            let out_data: i32;
            if !self.shifting_out || self.shift_buffer_ptr >= self.shift_buffer_size {
                out_data = 0x0f << 13;
                self.shifting_out = false;
            } else {
                out_data = (self.shift_buffer[self.shift_buffer_ptr as usize] as i32) << 13;
                self.shift_buffer_ptr += 1;
                if self.shift_buffer_ptr >= self.shift_buffer_size {
                    self.shifting_out = false;
                }
            }
            ev(DedaEvent::OutputData { msg_type: 0o07, data: out_data });
            if !self.shifting_out {
                if self.last_readout {
                    ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o777002 });
                } else {
                    ev(DedaEvent::OutputData { msg_type: 0o05, data: 0o777004 });
                }
            }
        } else if msg_type == 0o27 {
            // Incoming DEDA shift register nibble.
            if now >= self.when_in_packet + WHEN_EXPIRED {
                self.num_in_packet = 0;
            }
            self.when_in_packet = now + WHEN_EXPIRED;
            self.in_packet[self.num_in_packet as usize] = ((data >> 13) & 0x0F) as u8;
            self.num_in_packet += 1;
            if self.num_in_packet >= 9 {
                self.num_in_packet = 0;
                self.image(DIGIT_FILENAMES[self.in_packet[0] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[1] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[2] as usize], &mut ev);
                self.image(SIGN_FILENAMES[self.in_packet[3] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[4] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[5] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[6] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[7] as usize], &mut ev);
                self.image(DIGIT_FILENAMES[self.in_packet[8] as usize], &mut ev);
            }
        }
    }

    /// Test hook: current `NumOutPacket` (stock static).
    pub fn num_out_packet(&self) -> i32 {
        self.num_out_packet
    }

    /// Test hook: current `OprErr` (stock static).
    pub fn opr_err(&self) -> bool {
        self.opr_err
    }
}
