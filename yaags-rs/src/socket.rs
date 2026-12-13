//! Rust port of stock `yaAGS/SocketAPI_AGS.c` (increment 3, co-sim tier)
//! plus the AGS IO packet codec from `yaAGC/agc_utilities.c`
//! (`FormIoPacketAGS`/`ParseIoPacketAGS`).
//!
//! Headless: client "sockets" are in-memory byte queues (`Client::rx`),
//! and `send` is a capture callback, so the whole peripheral feed is a
//! deterministic function of the scripted frame stream.  Differential
//! oracle: `oracle/socket_probe.c` links stock SocketAPI_AGS.c +
//! agc_utilities.c verbatim with `-Drecv/-Dsend/-Dclose` shims; script
//! `fixtures/sock/script.txt`, golden `tests/golden/socket_stock.txt`.
//!
//! Scope note: this is the entire AGS peripheral server data path
//! (all 16 opcode branches, DEDA key interception + shift-register
//! buffering, signature resync, hangup).  What is NOT in this tier is
//! documented in NOTES.md as the remaining co-sim gap: the TCP
//! listen/connect layer from `yaAGC/SocketAPI.c`
//! (`UpdateAeaPeripheralConnect`, `EstablishSocket`, client accept) is
//! transport only — no simulator state — and stays out of scope.

use crate::sign_extend_ags;
use crate::Aea;
use crate::IO_2001;
use crate::IO_2020;
use crate::IO_2040;
use crate::IO_6002;
use crate::IO_6020;
use crate::IO_6200;
use crate::IO_ODISCRETES;
use crate::NUM_IO;

/// `FormIoPacketAGS` from agc_utilities.c.
pub fn form_io_packet_ags(typ: i32, data: i32, packet: &mut [u8; 4]) -> i32 {
    if typ < 0 || typ > 0o77 {
        return 1;
    }
    let data = data & 0o777_777;
    packet[0] = typ as u8;
    packet[1] = 0xc0 | ((data >> 12) & 0o77) as u8;
    packet[2] = 0x80 | ((data >> 6) & 0o77) as u8;
    packet[3] = 0x40 | (data & 0o77) as u8;
    0
}

/// `ParseIoPacketAGS` from agc_utilities.c.  `Some((Type, Data))` on a
/// signature-matching packet (`Ok(0)` in C), `None` on failure (`1`).
pub fn parse_io_packet_ags(packet: &[u8; 4]) -> Option<(i32, i32)> {
    if 0xc0 != (0xc0 & packet[1]) {
        return None;
    }
    if 0x80 != (0xc0 & packet[2]) {
        return None;
    }
    if 0x40 != (0xc0 & packet[3]) {
        return None;
    }
    let typ = packet[0] as i32;
    let data =
        ((packet[1] as i32 & 0o77) << 12) | ((packet[2] as i32 & 0o77) << 6) | (packet[3] as i32 & 0o77);
    Some((typ, data))
}

/// One `Client_t`: socket handle, assembly buffer, in-memory rx wire.
#[derive(Default)]
pub struct Client {
    pub socket: i32,
    packet: [u8; 4],
    size: i32,
    /// bytes the peripheral has "sent" to yaAGS (probe_recv source)
    pub rx: std::collections::VecDeque<u8>,
}

pub struct Cosim {
    pub clients: Vec<Client>,
    pub max_clients: usize,
    /// static SocketInterlace inside ChannelInputAGS
    interlace: i32,
    pub socket_interlace_reload: i32,
    pub debug_deda: bool,
}

impl Cosim {
    pub fn new(max_clients: usize) -> Self {
        Cosim {
            clients: (0..max_clients)
                .map(|_| Client { socket: -1, ..Default::default() })
                .collect(),
            max_clients,
            interlace: 0,
            socket_interlace_reload: 0,
            debug_deda: false,
        }
    }

    /// `OneChannelOutputAGS` + `FormIoPacketAGS`: build the packet,
    /// "send" it through the sink when the client socket is open.
    fn one_channel_output<S: FrameSink>(
        &mut self,
        client: usize,
        typ: i32,
        data: i32,
        sink: &mut S,
    ) {
        let mut packet = [0u8; 4];
        if form_io_packet_ags(typ, data, &mut packet) != 0 {
            return;
        }
        let sock = self.clients[client].socket;
        if sock != -1 {
            sink.send_frame(sock, &packet);
        }
    }
}

/// `ChannelInputAGS`, verbatim structure including the case-005
/// fallthrough into case-004 and the signature-resync `j = -1` trick.
/// Where the tier emits: debug text lines and client->server frames.
pub trait FrameSink {
    fn text(&mut self, s: &str);
    fn send_frame(&mut self, sock: i32, packet: &[u8; 4]);
}

pub fn channel_input_ags<S: FrameSink>(
    state: &mut Aea,
    cosim: &mut Cosim,
    sink: &mut S,
) -> i32 {
    const SIGNATURES: [u8; 4] = [0x00, 0xc0, 0x80, 0x40];

    // SocketInterlace throttling.
    if cosim.interlace > 0 {
        cosim.interlace -= 1;
        return 0;
    }
    cosim.interlace = cosim.socket_interlace_reload;

    for ci in 0..cosim.max_clients {
        if cosim.clients[ci].socket == -1 {
            continue;
        }
        // Pull bytes: at most one packet per client per call.
        let mut j = cosim.clients[ci].size;
        loop {
            if j >= 4 {
                break;
            }
            let c = match cosim.clients[ci].rx.pop_front() {
                Some(c) => c,
                None => break, // recv == 0
            };
            // robustness filter
            if SIGNATURES[j as usize] != (c & 0xC0) {
                cosim.clients[ci].size = 0;
                if 0 != (c & 0xC0) {
                    j = 0; // stock: j = -1; continue; for-loop j++ -> 0
                    continue; // byte discarded
                }
                j = 0; // byte IS stored (stock falls through)
            }
            let sz = cosim.clients[ci].size as usize;
            cosim.clients[ci].packet[sz] = c;
            cosim.clients[ci].size += 1;
            j += 1;
        }
        // Process a received packet.
        if cosim.clients[ci].size >= 4 {
            let packet = cosim.clients[ci].packet;
            if let Some((typ, mut data)) = parse_io_packet_ags(&packet) {
                match typ {
                    0o00 | 0o01 | 0o02 => {
                        let j = IO_2001 + typ as usize;
                        if data == 0 {
                            state.input_ports[j] = 0;
                        } else {
                            let mut v = state.input_ports[j];
                            v = v.wrapping_add(sign_extend_ags(data).wrapping_mul(4));
                            v &= 0o377_774;
                            state.input_ports[j] = v;
                        }
                    }
                    0o05 => {
                        discrete2_debug_prints(cosim.debug_deda, ci, data, sink);
                        // ENTR?
                        if 0o4 == (data & 0o4004) {
                            state.deda_buffer_count = 0;
                            state.deda_buffer_wanted = 9;
                            data |= 0o4000; // reset the ENTR key
                            if cosim.debug_deda {
                                sink.text(&format!("Request DEDA #{} shift data\n", ci));
                            }
                            let d = state.output_ports[IO_ODISCRETES] & !0o10;
                            cosim.one_channel_output(ci, 0o40, d, sink);
                        } else if 0o2 == (data & 0o2002) {
                            // READ OUT?
                            state.deda_buffer_count = 0;
                            state.deda_buffer_wanted = 3;
                            data |= 0o2000; // reset the READ OUT key
                            if cosim.debug_deda {
                                sink.text(&format!("Request DEDA #{} shift data\n", ci));
                            }
                            let d = state.output_ports[IO_ODISCRETES] & !0o10;
                            cosim.one_channel_output(ci, 0o40, d, sink);
                        }
                        // fallthrough to case 004 (stock comment: "Yes,
                        // it is supposed to fall through here.")
                        discrete1(state, typ, data);
                    }
                    0o04 => {
                        discrete1(state, typ, data);
                    }
                    0o07 => {
                        // DEDA shift data, intercepted while buffering.
                        if state.deda_buffer_wanted != 0 {
                            if state.deda_buffer_count < state.deda_buffer_wanted {
                                state.deda_buffer[state.deda_buffer_count as usize] = data & 0o3600_00;
                                state.deda_buffer_count += 1;
                                if state.deda_buffer_count < state.deda_buffer_wanted {
                                    if cosim.debug_deda {
                                        sink.text(&format!("Request DEDA #{} shift data\n", ci));
                                    }
                                    let d = state.output_ports[IO_ODISCRETES] & !0o10;
                                    cosim.one_channel_output(ci, 0o40, d, sink);
                                } else {
                                    if cosim.debug_deda {
                                        let mut s = format!("DEDA #{} data", ci);
                                        for k in 0..state.deda_buffer_wanted as usize {
                                            s.push_str(&format!(" {:02o}", state.deda_buffer[k] >> 13));
                                        }
                                        s.push('\n');
                                        sink.text(&s);
                                    }
                                    state.deda_buffer_readout = -1;
                                    if state.deda_buffer_wanted == 3 {
                                        state.input_ports[IO_2040] &= !0o2000; // READ OUT
                                    } else {
                                        state.input_ports[IO_2040] &= !0o4000; // ENTR
                                    }
                                }
                            }
                        }
                    }
                    0o11 | 0o12 | 0o13 => {
                        let j = IO_6002 + (typ - 0o11) as usize;
                        let mut v = state.input_ports[j];
                        v = v.wrapping_add(sign_extend_ags(data).wrapping_mul(0o100));
                        v &= 0o377_700;
                        state.input_ports[j] = v;
                    }
                    0o14 | 0o15 | 0o16 => {
                        let j = IO_6020 + (typ - 0o14) as usize;
                        let mut v = state.input_ports[j];
                        v = v.wrapping_add(sign_extend_ags(data).wrapping_mul(0o100));
                        v &= 0o377_700;
                        state.input_ports[j] = v;
                    }
                    0o17 => {
                        state.input_ports[IO_6200] = data;
                        // Downlink Telemetry Stop bit active.
                        state.input_ports[IO_2020] &= !0o200_000;
                    }
                    _ => {}
                }
            }
            cosim.clients[ci].size = 0;
        }
    }
    0
}

/// case-004 body (also the case-005 fallthrough target).
fn discrete1(state: &mut Aea, typ: i32, data: i32) {
    let j = IO_2020 + (typ - 4) as usize;
    let mask = (data & 0o777) << 9;
    state.input_ports[j] &= !mask;
    state.input_ports[j] |= data & mask;
}

/// The `--debug-deda` printf block of case 005.
fn discrete2_debug_prints(debug_deda: bool, ci: usize, data: i32, sink: &mut dyn FrameSink) {
    if debug_deda && (0 != (data & 0o36)) {
        if 0 != (data & 0o20) {
            if 0 == (data & 0o20000) {
                sink.text(&format!("DEDA #{} CLR pressed\n", ci));
            } else {
                sink.text(&format!("DEDA #{} CLR released\n", ci));
            }
        } else if 0 != (data & 0o10) {
            if 0 == (data & 0o10000) {
                sink.text(&format!("DEDA #{} HOLD pressed\n", ci));
            } else {
                sink.text(&format!("DEDA #{} HOLD released\n", ci));
            }
        } else if 0 != (data & 0o4) {
            if 0 == (data & 0o4000) {
                sink.text(&format!("DEDA #{} ENTR pressed\n", ci));
            } else {
                sink.text(&format!("DEDA #{} ENTR released\n", ci));
            }
        } else if 0 != (data & 0o2) {
            if 0 == (data & 0o2000) {
                sink.text(&format!("DEDA #{} READOUT pressed\n", ci));
            } else {
                sink.text(&format!("DEDA #{} READOUT released\n", ci));
            }
        }
    }
}

/// The 17 input ports in probe print order (sanity helper for tests).
pub fn ports_vec(state: &Aea) -> [i32; NUM_IO] {
    state.input_ports
}
