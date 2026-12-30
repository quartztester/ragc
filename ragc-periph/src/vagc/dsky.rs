use yaagc_protocol::agc::{generate_yaagc_packet, parse_yaagc_packet};
use crate::utils::{get_7seg, get_7seg_value};

use crossbeam_channel::{unbounded, Receiver, Sender};
use log::{debug, info, warn};

use std::format;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

pub struct DskyDisplay {
    digit: [u8; 15],
    noun: u16,
    verb: u16,
    prog: u16,
    proceed: u16,
    output_flags: u16,
    keypress: Receiver<u16>,
    /// Clone of the network thread's keypress sender. Keeping it lets keys be
    /// injected in-process (tests) without a TCP client on port 19697, which
    /// is the flakiness source pinned by issue #16.
    keypress_tx: Sender<u16>,
    keypress_val: u16,
    dsky_tx: Sender<[u8; 4]>,
    last_dsalmout: u16,
    last_dskyval: u16,
    /// Uplink `(channel, word)` pairs waiting for the engine loop to land
    /// them in the AGC's `InputChannel` latch (`inject_input_channel`).
    /// Stock SocketAPI routes EVERY uplink IO write through `WriteIO` and
    /// raises an interrupt request ONLY for ch015 (SocketAPI.c:242-245).
    /// ch32 (PRO): PROCEED reaches the CPU solely as the ch32 bit-14
    /// (020000) discrete that T4RUPT samples every 120 ms
    /// (T4RUPT_PROGRAM.agc:160) — the old proceed-tag turned PRO into a
    /// bogus KEYRUPT with a stale ch15 code and the latch was never
    /// written, so PROG start-on-PRO was dead. ch15: the WriteIO the
    /// keystroke performs also carries the RESTART-light hard line
    /// (agc_engine.c:588-592): an RSET (022) word clears the flip-flop
    /// without software, which is the ONLY thing that ever clears the
    /// panel RESTART lamp; keystrokes that skipped it left the lamp
    /// stuck lit through RSET.
    inject_rx: Option<Receiver<(u16, u16)>>,
}

/// Stock SocketAPI hands an uplink word straight to `WriteIO` (interrupt
/// only for ch015, SocketAPI.c:242-245, and that interrupt is already
/// modelled by the keypress queue); the mask-op packet (0o432) carries
/// the 0o400 op bit in its channel, so it never reaches this path,
/// exactly like stock's op-bit-indexed ChannelMasks table, which stays
/// inert.
fn queue_inject(inject_tx: &Sender<(u16, u16)>, channel: u16, value: u16) {
    let _ = inject_tx.send((channel, value & 0o77777));
}

fn handle_stream_input(
    stream: &mut TcpStream,
    keypress_tx: &Sender<u16>,
    inject_tx: &Sender<(u16, u16)>,
) {
    loop {
        let mut buf = [0; 4];
        match stream.read_exact(&mut buf) {
            Ok(_x) => match parse_yaagc_packet(buf) {
                Some(res) => match res.0 {
                    0o15 => {
                        debug!("Keypress: {:o}", res.1);
                        // Stock WriteIO latch first (RESTART-light hard
                        // line on RSET), then the RUPT_KEY1 the interrupt
                        // request raises.
                        queue_inject(inject_tx, 0o15, res.1);
                        let _res = keypress_tx.send(res.1);
                    }
                    0o32 => {
                        // PROCEED (and any other uplink ch32 write): stock
                        // WriteIO latch, no interrupt. See struct field doc.
                        debug!("Input channel 032 write: {:o}", res.1);
                        queue_inject(inject_tx, 0o32, res.1);
                    }
                    _ => {
                        warn!("Unimplemented keypress: {:?}", res);
                    }
                },
                _ => {}
            },
            _ => {
                break;
            }
        }
    }
    info!("Stream Input: Disconnecting from stream session");
}

fn handle_steam_output(stream: &mut TcpStream, dsky_rx: &Receiver<[u8; 4]>) {
    loop {
        let msg = match dsky_rx.recv() {
            Ok(x) => x,
            _ => {
                break;
            }
        };

        match stream.write_all(&msg) {
            Ok(_x) => {}
            _ => {
                break;
            }
        }
    }
    info!("Stream Output: Disconnecting from stream session");
}

fn dsky_network_thread(
    keypress_tx: Sender<u16>,
    dsky_rx: Receiver<[u8; 4]>,
    inject_tx: Sender<(u16, u16)>,
) {
    // accept connections and process them serially
    // If the port is unavailable (e.g. yaAGC is running on this host with its
    // own DSKY server), continue without the network DSKY instead of killing
    // the whole emulator through the send().unwrap() chain downstream.
    // RAGC_DSKY_PORT overrides 19697 (parallel instances & integration
    // tests; same env-var pattern as RAGC_DOWNRUPT_PORT).
    let addr = format!(
        "127.0.0.1:{}",
        std::env::var("RAGC_DSKY_PORT").unwrap_or_else(|_| "19697".into())
    );
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            log::warn!("DSKY: Unable to bind {} ({}). Running without network DSKY.", addr, e);
            // Keep this thread (and with it keypress_tx and dsky_rx) alive so
            // the send()/recv() paths downstream never observe a disconnected
            // channel and panic on unwrap. Draining dsky_rx means senders keep
            // succeeding while the emulator runs; the thread exits once the
            // last DskyDisplay (the only Sender owner) is dropped. (issue #16)
            while dsky_rx.recv().is_ok() {}
            return;
        }
    };
    for stream in listener.incoming() {
        info!("Connecting to new stream");
        match stream {
            Ok(mut xa) => {
                match xa.try_clone() {
                    Ok(mut x) => {
                        let keypresstx = keypress_tx.clone();
                        let injecttx = inject_tx.clone();
                        std::thread::spawn(move || {
                            handle_stream_input(&mut x, &keypresstx, &injecttx)
                        });
                    }
                    _ => {
                        continue;
                    }
                }
                handle_steam_output(&mut xa, &dsky_rx);
            }
            _ => {}
        };
        info!("Disconnecting");
    }
}

impl DskyDisplay {
    pub fn new() -> Self {
        let (keypress_tx, keypress_rx) = unbounded();
        let (dsky_tx, dsky_rx) = unbounded();
        let (inject_tx, inject_rx) = unbounded();

        let injected_keypress_tx = keypress_tx.clone();
        std::thread::spawn(move || dsky_network_thread(keypress_tx, dsky_rx, inject_tx));

        Self {
            digit: [0; 15],
            noun: 0,
            verb: 0,
            prog: 0,
            keypress: keypress_rx,
            keypress_tx: injected_keypress_tx,
            keypress_val: 0,
            proceed: 0o20000,
            dsky_tx,
            output_flags: 0x0,
            last_dsalmout: 0x0,
            last_dskyval: 0x0,
            inject_rx: Some(inject_rx),
        }
    }

    /// Take the uplink-latch receiver (engine loop hands each queued
    /// `(channel, word)` pair to `AgcCpu::inject_input_channel`, the stock
    /// external WriteIO latch). Engine threads call this once before
    /// wiring the CPU.
    pub fn take_inject_rx(&mut self) -> Option<Receiver<(u16, u16)>> {
        self.inject_rx.take()
    }

    ///
    /// # Description
    ///
    /// The function parses the CHANNEL_DSKY IO channel value into multiple parts
    /// that is used to capture the display nibbles and rows in which it is being
    /// displayed on.
    ///
    /// # Return Value
    ///
    /// - (u8 a, bool b, u8 c, u8 d)
    ///   - `a` - Represents the rown in which the decoding is being performed on
    ///   - `b` - Represents the boolean flag for some rows which determines the
    ///           positive or negative display flags for a given DSKY value
    ///   - `c` - Upper nibble of a given value on the DSKY
    ///   - `d` - Lower nibble of a given value on the DSKY
    ///
    fn parse_fields(&self, val: u16) -> (u8, bool, u8, u8) {
        let a: u8 = ((val >> 11) & 0xF) as u8;
        let c: u8 = ((val >> 5) & 0x1F) as u8;
        let d: u8 = (val & 0x1F) as u8;
        let b: bool = if val & (1 << 10) == (1 << 10) {
            true
        } else {
            false
        };
        (a, b, c, d)
    }

    pub fn read_keypress(&self) -> u16 {
        debug!("DSKY: Reading keypress: {:?}", self.keypress_val);
        self.keypress_val & 0x1F
    }

    /// Clone of the packet sender toward connected DSKY clients. The CPU
    /// loop owns the `DskyDisplay` mutably, so hardware-composed output
    /// (the channel-163 lamp register drained from the core's
    /// ChannelOutput events) is pushed through this handle instead
    /// (issue #61: stock emits ch163 on every UpdateDSKY change).
    pub fn output_sender(&self) -> Sender<[u8; 4]> {
        self.dsky_tx.clone()
    }

    pub fn set_channel_value(&mut self, channel_idx: usize, value: u16) {
        match channel_idx {
            0o13 => {
                if value & 0o01000 != 0o00000 {
                    self.output_flags |= 0o00400;
                } else {
                    self.output_flags &= 0o77377;
                }
            }
            0o163 => {
                self.output_flags = value;
            }
            _ => {}
        }
    }

    pub fn get_channel_value(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            0o163 => self.output_flags & 0o1771,
            _ => 0o00000,
        }
    }

    pub fn read_proceed_flag(&self) -> u16 {
        self.proceed
    }

    ///
    /// # Description
    ///
    /// This function is to set additional flags that is being controlled via
    /// CHANNEL_DSALMOUT
    pub fn set_dsalmout_flags(&mut self, flags: u16) {
        // CH11 bit 10 (CAUTION RESET) resets the RESTART light flip-flop
        // on every write, independent of the packet-dedup below (yaAGC
        // CpuWriteIO, agc_engine.c:650-657).
        if flags & 0o001000 != 0 {
            self.output_flags &= !0o000200;
        }
        if self.last_dsalmout != flags {
            debug!("DSKY: Setting CHANNEL_DSALMOUT Flags: {:o}", flags);
            self.last_dsalmout = flags;
            let _ = self
                .dsky_tx
                .send(generate_yaagc_packet(0o11, flags));

            // Bits 3-6 mirror into ch163 (TEMP/KEY REL/V&N FLASH/OPER ERR).
            // Bit 7 of CH11 is SPARE and must NOT reach ch163 bit 0200:
            // there RESTART is driven only by the hardware RestartLight
            // flip-flop (yaAGC UpdateChannel163, agc_engine.c:1703-1705).
            // The socket packet for the recomposed lamp register comes from
            // the core's ChannelOutput events (update_dsky -> out_ev ->
            // CLI drain), matching stock: ch163 packets only on change.
            self.output_flags = (self.output_flags & 0o77607) | (flags & 0o00160);
        }
    }

    ///
    /// # Description
    ///
    /// This function is to handle row value 12 (decimal) for CHANNEL_DSKY which
    /// is different than all the other rows. This row handles specific light
    /// indicators within the DSKYr
    ///
    /// # Arguments
    ///
    /// - `flags` - Bitfield for row 12 which represents the specific indicators
    ///             for that row.
    ///
    pub fn set_adv_flags(&mut self, _flags: u16) {
        //println!("DSKY: Setting Adv Flags: {:x}", flags);
        //self.lamps = (self.lamps & 0xFF) | ((flags as u32) << 8);
    }

    ///
    /// # Description
    ///
    /// This function is to handle new CHANNEL_DSKY values being set by the AGC.
    /// The function will parse the value and handle the appropriate display to
    /// update.
    ///
    /// # Arguments
    ///
    /// - `val` - Value that was written via the CHANNEL_DSKY io port.
    ///
    pub fn set_channel_dsky_value(&mut self, val: u16) {
        if self.last_dskyval == val {
            return;
        }

        //println!("DSKY: Setting CHANNEL_DSKY Value: {:x}", val);
        self.last_dskyval = val;
        let _ = self.dsky_tx.send(generate_yaagc_packet(0o10, val));

        let (a, _b, c, d) = self.parse_fields(val);
        match a {
            1 => {
                self.digit[13] = get_7seg(c);
                self.digit[14] = get_7seg(d);
            }
            2 => {
                self.digit[11] = get_7seg(c);
                self.digit[12] = get_7seg(d);
            }
            3 => {
                self.digit[9] = get_7seg(c);
                self.digit[10] = get_7seg(d);
            }
            4 => {
                self.digit[7] = get_7seg(c);
                self.digit[8] = get_7seg(d);
            }
            5 => {
                self.digit[5] = get_7seg(c);
                self.digit[6] = get_7seg(d);
            }
            6 => {
                self.digit[3] = get_7seg(c);
                self.digit[4] = get_7seg(d);
            }
            7 => {
                self.digit[1] = get_7seg(c);
                self.digit[2] = get_7seg(d);
            }
            8 => {
                self.digit[0] = get_7seg(d);
            }
            11 => {
                self.prog = get_7seg_value(c, d);
            }
            10 => {
                self.verb = get_7seg_value(c, d);
            }
            9 => {
                self.noun = get_7seg_value(c, d);
            }
            12 => {
                self.set_adv_flags(val & 0x7FF);
            }
            _ => {}
        };
        debug!("DSKY: {:?}", self.digit);
    }
}

impl ragc_core::mem::periph::AgcIoPeriph for DskyDisplay {
    fn read(&self, channel_idx: usize) -> u16 {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_MNKEYIN => {
                self.read_keypress()
            }
            ragc_core::consts::io::CHANNEL_CHAN30 => 0o77777,
            ragc_core::consts::io::CHANNEL_CHAN31 => 0o77777,
            ragc_core::consts::io::CHANNEL_CHAN32 => {
                self.read_proceed_flag()
            }
            ragc_core::consts::io::CHANNEL_CHAN33 => 0o77777,
            0o163 => self.get_channel_value(channel_idx),
            _ => { 0o00000 }
        }
    }

    fn write(&mut self, channel_idx: usize, value: u16) {
        match channel_idx {
            ragc_core::consts::io::CHANNEL_DSKY => {
                self.set_channel_dsky_value(value);
            },
            ragc_core::consts::io::CHANNEL_DSALMOUT => {
                self.set_dsalmout_flags(value);
            }
            ragc_core::consts::io::CHANNEL_CHAN13 => {
                self.set_channel_value(channel_idx, value);
            }
            0o163 => {
                self.set_channel_value(channel_idx, value);
            }
            _ => { }
        }

    }

    fn is_interrupt(&mut self) -> u16 {
        if self.keypress.len() > 0 {
            let val = self.keypress.recv().unwrap();
            match val & 0o40000 {
                0o40000 => {
                    self.proceed = val & 0o37777;
                }
                _ => {
                    self.keypress_val = val;
                    if self.keypress_val == 0o22 {
                        let io_val = self.get_channel_value(0o163);
                        self.set_channel_value(0o163, io_val & !0o00200);
                    }
                }
            }
            (1 << ragc_core::consts::cpu::RUPT_KEY1) as u16
        } else {
            0
        }
    }
}

#[cfg(test)]
mod dsky_unittests {
    use super::DskyDisplay;
    use ragc_core::mem::periph::AgcIoPeriph;

    const AGC_SEG_TABLE: [u8; 11] = [
        // 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, Blank
        21, 3, 25, 27, 15, 30, 28, 19, 29, 31, 0,
    ];

    ///
    /// # Description
    ///
    /// # Arguments
    ///
    ///  -  `row_idx` - `u16` - Row within the CHANNEL_OUT0 encoding to update
    ///     a given digit nibble
    ///  - `digit_idx` - `usize` - Index into the `DskyState.digits` array in
    ///    which to compare the values
    ///
    fn dsky_display_digit_index(
        dsky: &mut DskyDisplay,
        row_idx: u16,
        lower_digit_seg: &u8,
        upper_digit_seg: &u8,
    ) {
        let value: u16 =
            (row_idx << 11) | *lower_digit_seg as u16 | ((*upper_digit_seg as u16) << 5);
        dsky.set_channel_dsky_value(value);
    }

    #[test]
    fn test_dsky_display_flags_yaagc() {
        let mut dsky = super::DskyDisplay::new();

        let mut value: u16 = (10 << 11) | 0o3 | 0o3;
        dsky.set_channel_dsky_value(value);
        value = (9 << 11) | 0o3 | 0o3;
        dsky.set_channel_dsky_value(value);

        for i in 0..8 {
            dsky.set_dsalmout_flags(1 << i);
            std::thread::sleep(std::time::Duration::new(5, 0));
            dsky.set_dsalmout_flags(0o0);
            std::thread::sleep(std::time::Duration::new(5, 0));
        }
    }

    #[test]
    fn test_dsky_display_flashing_yaagc() {
        let mut dsky = super::DskyDisplay::new();
        dsky_display_digit_index(
            &mut dsky,
            10,
            AGC_SEG_TABLE.get(7).unwrap(),
            AGC_SEG_TABLE.get(7).unwrap(),
        );
        dsky_display_digit_index(
            &mut dsky,
            9,
            AGC_SEG_TABLE.get(7).unwrap(),
            AGC_SEG_TABLE.get(7).unwrap(),
        );
        let mut val = 0o00000;
        // Bounded loop: the previous `loop {}` ran forever and hung every
        // full-suite run (issue #16). A few flash cycles exercise the same
        // send path (dsky_tx -> network thread) without blocking CI.
        for _ in 0..3 {
            val ^= 0o01771;
            dsky.dsky_tx
                .send(super::generate_yaagc_packet(0o0163, val))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    #[test]
    fn test_dsky_display_yaagc() {
        let mut dsky = super::DskyDisplay::new();

        for upper_digit_seg in AGC_SEG_TABLE.iter() {
            for lower_digit_seg in AGC_SEG_TABLE.iter() {
                let value: u16 =
                    (11 << 11) | *lower_digit_seg as u16 | ((*upper_digit_seg as u16) << 5);
                dsky.set_channel_dsky_value(value);

                let value: u16 =
                    (10 << 11) | *lower_digit_seg as u16 | ((*upper_digit_seg as u16) << 5);
                dsky.set_channel_dsky_value(value);

                let value: u16 =
                    (9 << 11) | *lower_digit_seg as u16 | ((*upper_digit_seg as u16) << 5);
                dsky.set_channel_dsky_value(value);

                dsky_display_digit_index(&mut dsky, 8, upper_digit_seg, &0);
                dsky_display_digit_index(&mut dsky, 7, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 6, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 5, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 4, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 3, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 2, lower_digit_seg, upper_digit_seg);
                dsky_display_digit_index(&mut dsky, 1, lower_digit_seg, upper_digit_seg);

                let dur = std::time::Duration::new(0, 100000000);
                std::thread::sleep(dur);
            }
        }
    }

    /// In-process DSKY keypress mock: inject key words exactly as
    /// `handle_stream_input` produces them from yaAGC 0o15 (key) and
    /// 0o32 (proceed) packets, then assert the interrupt line the CPU
    /// samples via `IoMemory::check_interrupt` (which ORs periph
    /// `is_interrupt()` into the downrupt word). No TCP client, no fixed
    /// port 19697 — deterministic, unlike the network tests (issue #16).
    #[test]
    fn test_dsky_keypress_mock_downrupt() {
        let mut dsky = super::DskyDisplay::new();
        assert_eq!(dsky.is_interrupt(), 0);

        // Key word like the one forwarded for a 0o15 keypress packet.
        dsky.keypress_tx.send(0o00011).unwrap();
        assert_eq!(dsky.is_interrupt(), 1 << ragc_core::consts::cpu::RUPT_KEY1);
        assert_eq!(dsky.read_keypress(), 0o11);
        // The pending key is consumed: the interrupt must not re-fire.
        assert_eq!(dsky.is_interrupt(), 0);

        // Proceed keys (0o32 path) carry the 0o40000 tag and update the
        // proceed flag instead of the key register.
        dsky.keypress_tx.send(0o40004).unwrap();
        assert_eq!(dsky.is_interrupt(), 1 << ragc_core::consts::cpu::RUPT_KEY1);
        assert_eq!(dsky.read_proceed_flag(), 0o00004);
    }
}
