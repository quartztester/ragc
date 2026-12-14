//! yaTelemetry packet-emitter surface.
//!
//! Literal transcription of the deterministic socket logic of the pinned
//! stock `yaTelemetry/yaTelemetry.cpp`: the recv framing loop of
//! `TimerClass::Notify()` (stock lines ~535-572) and the yaAGC-signature
//! check / `ParseIoPacket` dispatch of `TimerClass::ActOnIncomingIO()`
//! (stock lines ~600-619), plus the screen `Print()` clipping geometry
//! (`MainFrameClass::Print`, stock lines ~317-349).
//!
//! Module boundary (deliberately NOT ported here, named evidence):
//! - `DecodeDigitalDownlink()` / `PrintDownlinkList()` / `Sbuffer`
//!   formatting live in the **yaAGC folder** (`yaAGC/DecodeDigitalDownlink.c`,
//!   1633 LoC + TSV downlist specs) — they belong to the yaAGC module row,
//!   not to this folder; dispatch is modelled as [`TelemetryEvent::Dispatch`].
//! - The folder's own MSK-screen callbacks are provably inert in stock:
//!   `ParseDownlinkList` has an empty body (stock lines 1314-1317) and the
//!   `PrintMsk683/966/1123/1137` loops have every body statement commented
//!   out (stock lines 1323-1385) — they cannot emit anything.
//! - Socket establishment, fonts, frames, hyperlink widgets: wx shell.
//!
//! Differential golden: `tests/golden/telemetry_basic.*` vs the oracle in
//! `oracle/telem_probe.c` (verbatim stock `ParseIoPacket`/`FormIoPacket`
//! from `yaAGC/agc_utilities.c` + the cited framing transcription).

/// Stock `TELEMETRY_COLUMNS` (`4 * DISPLAYED_FIELD_WIDTH + 1`,
/// `DISPLAYED_FIELD_WIDTH == 30` in agc_engine.h).
pub const TELEMETRY_COLUMNS: i32 = 121;
/// Stock `TELEMETRY_ROWS`.
pub const TELEMETRY_ROWS: i32 = 51;

/// Events of the emitter surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelemetryEvent {
    /// `ParseIoPacket` succeeded on a signature-valid 4-byte packet.
    Io { channel: i32, value: i32, u_bit: i32 },
    /// Stock `DecodeDigitalDownlink (Channel, Value, CmOrLm)` call site
    /// (the yaAGC-folder library boundary).
    Dispatch { channel: i32, value: i32 },
    /// `goto Error; IoErrorCount++;` — signature valid but parse failed.
    /// Carries the new count.  (A signature-rejected packet returns
    /// silently and does NOT count, exactly like stock.)
    IoError(i32),
}

/// Framing + signature state of `Notify()` + `ActOnIncomingIO()`.
#[derive(Default)]
pub struct Telemetry {
    packet: [u8; 4],
    packet_size: i32,
    io_error_count: i32,
}

impl Telemetry {
    pub fn new() -> Self {
        Telemetry::default()
    }

    /// Feed one received byte; replicates the stock loop verbatim:
    /// `if (0 == (0xc0 & c)) PacketSize = 0;` then
    /// `if (PacketSize != 0 || (0xc0 & c) == 0) { Packet[PacketSize++] = c;
    ///  if (PacketSize >= 4) { ActOnIncomingIO (Packet); PacketSize = 0; } }`
    /// Note the deliberate stock shapes: a non-header byte arriving with
    /// `PacketSize == 0` is dropped; a header byte mid-packet restarts the
    /// packet *and is kept*; the 4th byte's completion reset happens after
    /// `ActOnIncomingIO` regardless of which path it took.
    pub fn feed_byte<F: FnMut(TelemetryEvent)>(&mut self, c: u8, mut ev: F) {
        if 0 == (0xc0 & c) {
            self.packet_size = 0;
        }
        if self.packet_size != 0 || (0xc0 & c) == 0 {
            self.packet[self.packet_size as usize] = c;
            self.packet_size += 1;
            if self.packet_size >= 4 {
                self.packet_size = 0;
                self.act_on_incoming_io(&mut ev);
            }
        }
    }

    /// Stock `ActOnIncomingIO()` minus the wx shell: yaAGC signature
    /// `00 01 10 11` in the top bit-pairs, `ParseIoPacket`, dispatch.
    fn act_on_incoming_io<F: FnMut(TelemetryEvent)>(&mut self, mut ev: F) {
        let p = &self.packet;
        // Signature: byte0 guaranteed 00-prefixed by the framer; check 1..3.
        if 0x40 != (p[1] & 0xc0) || 0x80 != (p[2] & 0xc0) || 0xc0 != (p[3] & 0xc0) {
            return;
        }
        match parse_io_packet(p) {
            None => {
                self.io_error_count += 1;
                ev(TelemetryEvent::IoError(self.io_error_count));
            }
            Some((channel, value, u_bit)) => {
                ev(TelemetryEvent::Io {
                    channel,
                    value,
                    u_bit,
                });
                // Stock calls the decoder for EVERY channel (the
                // `Channel == 013 || 034 || 035` test is commented out).
                ev(TelemetryEvent::Dispatch { channel, value });
            }
        }
    }

    pub fn io_error_count(&self) -> i32 {
        self.io_error_count
    }

    /// Bytes currently buffered into a partial packet (`PacketSize`).
    pub fn pending(&self) -> i32 {
        self.packet_size
    }
}

/// Stock `ParseIoPacket` (yaAGC/agc_engine.c family, compiled verbatim in
/// the oracle): strict 00/01/10/11 signature on all four bytes, 8-bit
/// channel view (channel bit 8 aliases through the u-bit mask),
/// uBit = bit 0x20 of byte 0.
pub fn parse_io_packet(p: &[u8; 4]) -> Option<(i32, i32, i32)> {
    if p[0] as i32 & 0xc0 != 0x00
        || p[1] as i32 & 0xc0 != 0x40
        || p[2] as i32 & 0xc0 != 0x80
        || p[3] as i32 & 0xc0 != 0xc0
    {
        return None;
    }
    let channel = (((p[0] & 0x1f) as i32) << 3) | ((p[1] >> 3) & 7) as i32;
    let value = (((p[1] as i32) << 12) & 0x7000)
        | (((p[2] as i32) << 6) & 0x0fc0)
        | ((p[3] as i32) & 0x003f);
    Some((channel, value, (p[0] & 0x20) as i32))
}

/// Stock `MainFrameClass::Print()` clipping (no wrapping): returns the
/// on-screen `(x, length)` window for a string of `len` characters printed
/// at `(x, y)`, or `None` when completely off-screen.
pub fn clip_print(x: i32, y: i32, len: i32) -> Option<(i32, i32)> {
    if y < 0 || y >= TELEMETRY_ROWS {
        return None;
    }
    let mut length = len;
    let xend = x + length;
    let mut x = x;
    if x < 0 || xend > TELEMETRY_COLUMNS {
        if xend <= 0 || x >= TELEMETRY_COLUMNS {
            return None;
        }
        if xend > TELEMETRY_COLUMNS {
            length -= xend - TELEMETRY_COLUMNS;
        }
        if x < 0 {
            length += x;
            x = 0;
        }
    }
    Some((x, length))
}
