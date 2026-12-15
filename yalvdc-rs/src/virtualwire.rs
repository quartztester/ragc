//! Rust port of stock `yaLVDC/virtualWire.c` (increment 5, co-sim tier).
//!
//! Headless: listener "sockets" are in-memory byte queues keyed by
//! handle, `send`/`accept` are scripted sinks, and `sleepMilliseconds`
//! is a MARKED no-op (wall-clock coupling carries no bytes — see
//! NOTES.md for the pacing/panel-pause drop rationale).  Differential
//! oracle: `oracle/socket_probe.c` links stock virtualWire.c verbatim
//! with `-Drecv/-Dsend/-Daccept` shims; script
//! `fixtures/sock/script.txt`, golden `tests/golden/sock/session_stock.txt`.
//!
//! Scope: everything in virtualWire.c EXCEPT the transport trio
//! `EstablishSocket` / `CallSocket` / `InitializeSocketSystem` /
//! `UnblockSocket` (pure OS socket setup, no simulator state — same
//! exclusion as the yaags-rs SocketAPI.c transport, NOTES increment 3).
//!
//! Faithful stock defects mirrored verbatim (each is a mutation target):
//! - parser applies CIO payloads with `state.pio[channel]` as the
//!   untouched-bit source (`state.cio[channel]` is never read);
//! - panel ch2 extracts DM with `& 1` though the HOP DM field is 3 bits:
//!   a pattern with bit 18/19 set yields DM 8..15 and the ch4 core write
//!   indexes `core[8..]` out of bounds in stock (UB);
//! - the parser rejects any continuation byte >= 0x80, so the encoder's
//!   own `channel >= 0200` / payload-bit-26 packets can never round-trip
//!   back through it (garbage path, golden-proved);
//! - the mask-packet emission in the output path is dead code (mask is
//!   the constant `0377777777` there) — mirrored, honestly unkillable.

use crate::{Lvdc, State, EMPTY};
use std::collections::{HashMap, VecDeque};
use std::io::Write;

pub const MAX_LISTENERS: usize = 10;
const MAX_INPACKET_SIZE: usize = 1800;
const PERIPHERAL_BUSY_CYCLES: i32 = 30;
const MEDIUM_BUSY_CYCLES: i32 = 20;
const CARRIAGE_RETURN_BUSY_CYCLES: i32 = 40;

/// `oddParity6`: parity of a 6-bit value as an interrupt-latch word.
pub fn odd_parity6(value: i32) -> i32 {
    let mut v = value;
    v ^= (v >> 1) ^ (v >> 2) ^ (v >> 3) ^ (v >> 4) ^ (v >> 5);
    v = 1 & !v;
    if v != 0 {
        0o0004000000 >> 1
    } else {
        0
    }
}

/// `formatPacket` state: the static outPacket[] + outPacketSize.
#[derive(Default)]
pub struct OutPacket {
    pub buf: Vec<u8>,
}

impl OutPacket {
    /// `formatPacket(ioType, channel, payload, isMask)` — one CHUNK_SIZE
    /// (6-byte) chunk appended; the buffer is pass-cleared by the caller.
    pub fn format_packet(&mut self, io_type: i32, channel: i32, payload: i32, is_mask: bool) {
        let id = 0i32; // "Unique Source ID": constant 0 in LVDC
        self.buf.push(((if is_mask { 0o300 } else { 0o200 } | ((io_type << 3) & 0o70) | (id & 0o7)) & 0o377) as u8);
        self.buf.push((channel & 0o177) as u8);
        self.buf.push((((channel & 0o600) >> 2) | ((payload >> 21) & 0o37)) as u8);
        self.buf.push(((payload >> 14) & 0o177) as u8);
        self.buf.push(((payload >> 7) & 0o177) as u8);
        self.buf.push((payload & 0o177) as u8);
    }
}

/// `pendingMask_t` per listener slot.
#[derive(Default, Clone, Copy)]
pub struct PendingMask {
    pub valid: i32,
    pub source: i32,
    pub io_type: i32,
    pub channel: i32,
    pub mask: i32,
}

/// The panel-scope globals stock keeps in yaLVDC.c plus the
/// processInterruptsAndIO.c typewriter scalars that this tier reads or
/// writes.  (Engine-side `panel_pause` on `Lvdc` is a parallel field;
/// the harness pokes both from the script, see socket_diff.rs.)
pub struct Panel {
    pub pattern_data_address: i32,
    pub pattern_dm: i32,
    pub pattern_ds: i32,
    pub pattern_dloc: i32,
    pub pattern_instruction_address: i32,
    pub pattern_data_value: i32,
    pub display_mode_plus: i32,
    pub display_select: i32,
    pub address_compare: i32,
    pub mode_control: i32,
    pub typewriter_margin: i32,
    pub typewriter_tab_stop: i32,
}

impl Default for Panel {
    // NOTES: bit-splits of DEFAULT_PANEL_SETTINGS 064 verbatim (yaLVDC.c:70-74);
    // eq_op fires only because the literal folds: (0o64 >> 4) == 3.
    #[allow(clippy::eq_op)]
    fn default() -> Self {
        // stock yaLVDC.c initializers + processInterruptsAndIO.c defaults
        Panel {
            pattern_data_address: -1,
            pattern_dm: 0,
            pattern_ds: 0,
            pattern_dloc: 0,
            pattern_instruction_address: -1,
            pattern_data_value: -1,
            display_mode_plus: 0o64,
            display_select: (0o64 >> 4) & 3,
            address_compare: (0o64 >> 3) & 1,
            mode_control: 0o64 & 7,
            typewriter_margin: 80,
            typewriter_tab_stop: 5,
        }
    }
}

/// virtualWire.c statics + the deterministic transport shims the probe
/// installs (`accept` -> scripted value, queues -> in-memory rx).
pub struct CoSim {
    pub listeners: [(i32, bool); MAX_LISTENERS], // (handle, disabled)
    pub num_listeners: usize,
    pub buffers: [Vec<u8>; MAX_LISTENERS], // inPackets[i] (len = inPacketSizes[i])
    pub queues: HashMap<i32, VecDeque<u8>>, // handle -> bytes "on the wire"
    pub fail_recv: HashMap<i32, bool>,
    pub fail_send: HashMap<i32, bool>,
    pub accept_value: i32, // N: -1 = EAGAIN (no accept), -2 = ECONNREFUSED
    pub pending_masks: [PendingMask; MAX_LISTENERS],
    pub panel_pause: i32,
    pub new_connect: bool,
    pub need_status: i32,
    pub server_base_socket: i32,
    pub accept_error_econn: bool, // out-param: the accept-error printf
}

impl Default for CoSim {
    fn default() -> Self {
        CoSim {
            listeners: [(-1, true); MAX_LISTENERS],
            num_listeners: 0,
            buffers: Default::default(),
            queues: HashMap::new(),
            fail_recv: HashMap::new(),
            fail_send: HashMap::new(),
            accept_value: -1,
            pending_masks: [PendingMask::default(); MAX_LISTENERS],
            panel_pause: 0,
            new_connect: false,
            need_status: 0,
            server_base_socket: -1,
            accept_error_econn: false,
        }
    }
}

/// errno strings the probes can surface (EAGAIN paths print nothing).
enum AcceptErr {
    Refused,
}

impl CoSim {
    /// `probe_accept`: scripted. >0 => handle; -2 => ECONNREFUSED; else EAGAIN.
    fn accept(&mut self) -> Result<i32, AcceptErr> {
        match self.accept_value {
            v if v > 0 => Ok(v),
            -2 => Err(AcceptErr::Refused),
            _ => Ok(-1), // EAGAIN: caller treats <=0 as no new client
        }
    }
}

/// `connectCheck` (accept side only — the printf and slot bookkeeping).
pub fn connect_check<W: Write>(cs: &mut CoSim, st: &mut State, w: &mut W, out: &mut OutPacket) {
    cs.accept_error_econn = false;
    let mut j = 0usize;
    while j < cs.num_listeners {
        if cs.listeners[j].1 {
            break;
        }
        j += 1;
    }
    if j < MAX_LISTENERS {
        let i = match cs.accept() {
            Ok(v) => v,
            Err(AcceptErr::Refused) => {
                // "\nVirtual wire (accept) error: Connection refused\n"
                writeln!(w, "\nVirtual wire (accept) error: Connection refused").ok();
                cs.accept_error_econn = true;
                -1
            }
        };
        if i > 0 {
            // UnblockSocket(i): transport shim, no state.
            cs.listeners[j] = (i, false);
            cs.buffers[j].clear();
            let reassigned = if j < cs.num_listeners {
                " (reassigned)"
            } else {
                cs.num_listeners += 1; // stock: only the fresh-slot branch
                ""
            };
            writeln!(w, "\nConnected to peripheral #{j}{reassigned} on handle {i}.").ok();
            cs.new_connect = true;
            out.format_packet(0, 0o6, st.pio[0o6], false);
        }
    }
}

/// Stock bulk recv shim: min(avail, len) bytes, else EAGAIN-style None.
fn shim_recv(cs: &mut CoSim, handle: i32, len: usize) -> Option<Vec<u8>> {
    let q = cs.queues.get_mut(&handle)?;
    if q.is_empty() {
        return None; // -1/EAGAIN
    }
    let n = (q.len()).min(len);
    Some(q.drain(..n).collect())
}

/// `pendingVirtualWireActivity`.  Returns () and writes every observable
/// line (accept/connect, send captures, sleep marker, parser printfs,
/// status printfs) to `w`, exactly like stock + the oracle shims.
impl Lvdc {
    pub fn pending_virtual_wire_activity<W: Write>(
        &mut self,
        cs: &mut CoSim,
        pn: &mut Panel,
        w: &mut W,
        op: &mut OutPacket,
    ) {
        let ptc = self.ptc;

        'retry_status: loop {
            // stock resets received/ioType/mask/outPacketSize at the very
            // top of retryStatus — i.e., on *every* retry iteration, not
            // per call.  Probe-level 'A' output persists only until the
            // next pendingVirtualWireActivity() entry.
            let mut received = 0usize;
            let mut io_type = -1i32;
            let mut channel = 0i32;
            let mut payload = 0i32;
            let mut mask: i32 = 0o377777777;
            op.buf.clear();

            // --- PTC auto-status block ------------------------------------
            if ptc
                && (cs.need_status != 0
                    || cs.new_connect
                    || cs.panel_pause == 2
                    || cs.panel_pause == 4)
            {
                let mut instruction: u16 = 0;
                let mut data = -1i32;
                let mut hop_ok = false;
                let mut hopd = -1i32;
                let mut data_readback = -1i32;
                let mut datapat = -1i32;
                let mut inspat = -1i32;
                let mut display_mode_payload = -1i32;
                let mut prog_reg_a = -1i32;
                let mut prog_reg_b = -1i32;
                let mut hs = crate::Hop { im: 0, is: 0, s: 0, loc: 0, dm: 0, ds: 0, dupin: 0, dupdn: 0 };
                let mut hop = -1i32;
                if cs.need_status != 3 && cs.need_status != 4 && cs.need_status != 5 {
                    hop = self.st.hop;
                }
                if hop != -1 {
                    if let Ok(h) = crate::parse_hop(hop, true) {
                        hs = h;
                        // stock arg order into fetchInstruction(module,
                        // sector, syllable, loc) is (hs.im, hs.dm, hs.s,
                        // hs.loc) — sector slot fed hs.dm, verbatim.
                        if let Ok(ins) =
                            self.fetch_instruction(w, hs.im, hs.dm, hs.s, hs.loc)
                        {
                            instruction = ins;
                            hop_ok = true;
                        }
                    }
                }
                if hop_ok {
                    let opcode = (instruction & 0x0F) as i32;
                    let a9 = ((instruction >> 4) & 1) as i32;
                    let a81 = ((instruction >> 5) & 0xFF) as i32;
                    hopd = (self.st.hop & 0o377760000) | instruction as i32;
                    // Stock tests `(ptc && (op==01||op==05))` inside an
                    // already-`if (ptc)` block: the ptc && is redundant.
                    if opcode == 0o1
                        || opcode == 0o5
                        || opcode == 0o4
                        || opcode == 0o10
                        || opcode == 0o12
                        || opcode == 0o14
                        || opcode == 0o16
                    {
                        // operators whose operands are not variables
                    } else if cs.need_status != 2 {
                        match self.fetch_data(w, hs.dm as u8, a9 as u8, hs.ds, hs.loc as u8) {
                            Ok(d) => data = d as i32,
                            Err(_) => data = 0,
                        }
                    }
                }
                if cs.need_status == 3 {
                    datapat = pn.pattern_data_address;
                }
                if cs.need_status == 4 {
                    inspat = pn.pattern_instruction_address;
                }
                if cs.need_status == 2 || cs.new_connect || cs.need_status == 5 {
                    if cs.need_status == 2 || cs.new_connect {
                        inspat = pn.pattern_instruction_address;
                        datapat = pn.pattern_data_address;
                        display_mode_payload = pn.display_mode_plus;
                        prog_reg_a = self.st.cio[0o214];
                        prog_reg_b = self.st.cio[0o220];
                    }
                    if pn.pattern_data_address != -1 {
                        // fetchData(panelPatternDM, 0, panelPatternDS, panelPatternDLOC)
                        // — DM values 8..15 (stock `& 1` DM extract, 3-bit
                        // field) index op of bounds; stock is UB there,
                        // the session script keeps DM in 0..7, so saturate
                        // (see NOTES; never observable in the golden).
                        let dm = pn.pattern_dm.min(7) as usize;
                        let ds = pn.pattern_ds as usize;
                        let loc = pn.pattern_dloc as usize;
                        let v = self.st.core[dm][ds][2][loc];
                        data_readback = if v == EMPTY { 0 } else { v };
                    }
                }
                op.format_packet(
                    5,
                    if cs.panel_pause == 0 || cs.panel_pause == 4 { 0o1 } else { 0o0 },
                    0,
                    false,
                );
                if hop != -1 {
                    op.format_packet(5, 0o3, self.st.hop, false);
                }
                if hopd != -1 {
                    op.format_packet(5, 0o2, hopd, false);
                }
                if data != -1 {
                    op.format_packet(5, 0o4, data, false);
                }
                if display_mode_payload != -1 {
                    op.format_packet(5, 0o5, display_mode_payload, false);
                }
                op.format_packet(5, 0o600, self.st.acc as i32, false);
                if prog_reg_a != -1 {
                    op.format_packet(5, 0o604, prog_reg_a, false);
                }
                if prog_reg_b != -1 {
                    op.format_packet(5, 0o605, prog_reg_b, false);
                }
                if inspat != -1 {
                    op.format_packet(5, 0o603, inspat, false);
                }
                if datapat != -1 {
                    op.format_packet(5, 0o602, datapat, false);
                }
                if data_readback != -1 {
                    op.format_packet(5, 0o601, data_readback, false);
                }
            }
            cs.need_status = 0;
            cs.new_connect = false;

            // --- change-triggered output packets ---------------------------
            if self.st.pio_change != -1 {
                io_type = 0;
                channel = self.st.pio_change_full;
                payload = self.st.pio[self.st.pio_change as usize & 0o777];
                if channel == 0o574 {
                    // DCS data-status words fill the least-significant bits.
                    payload |= 0o7777;
                }
                self.st.pio_change = -1;
            } else if self.st.cio_change != -1 {
                io_type = 1;
                channel = self.st.cio_change;
                payload = self.st.cio[channel as usize & 0o777];
                self.st.cio_change = -1;
                if channel == 0o144 || channel == 0o150 {
                    self.st.bb_plotter = 2;
                    self.st.busy_count_plotter = PERIPHERAL_BUSY_CYCLES;
                } else if channel == 0o160 {
                    self.st.bb_printer = 1;
                    self.st.busy_count_printer = PERIPHERAL_BUSY_CYCLES;
                    self.st.cio[0o154] = (payload & 0o374000000)
                        | (0o0002100000 >> 1)
                        | odd_parity6((payload >> 20) & 0o77);
                    self.st.last_was_printer = 1;
                } else if channel == 0o164 {
                    self.printer_octal_mode = 1;
                    self.st.cio264_buffer = 0;
                    self.st.cio[0o264] = 0;
                    self.st.last_was_printer = 1;
                } else if channel == 0o170 {
                    self.printer_octal_mode = 0;
                    self.st.cio264_buffer = 0;
                    self.st.cio[0o264] = 0;
                    self.st.last_was_printer = 1;
                } else if channel == 0o120
                    || channel == 0o124
                    || channel == 0o130
                    || channel == 0o134
                {
                    self.st.bb_typewriter = 4;
                    self.st.last_was_printer = 0;
                    if self.typewriter_chars_in_line >= pn.typewriter_margin {
                        // dPrintoutsTypewriter("VW HIT MARGIN or RETURN") is a
                        // header no-op in the stock build (no DebugPrintouts).
                        self.st.busy_count_typewriter = CARRIAGE_RETURN_BUSY_CYCLES;
                        self.typewriter_chars_in_line = 0;
                    } else {
                        self.st.busy_count_typewriter = PERIPHERAL_BUSY_CYCLES;
                    }
                }
            } else if self.st.prs_change != -1 {
                io_type = 2;
                channel = self.st.prs_change;
                payload = self.st.prs[channel as usize & 0o777];
                self.st.prs_change = -1;
                self.st.bb_printer = 1;
                self.st.prs_parity_delay_count = 0;
                self.st.cio[0o154] = 0;
                const OCTAL_PATN: [i32; 8] = [
                    0o120300000 >> 1,
                    0o130300000 >> 1,
                    0o120300000 >> 1,
                    0o130300000 >> 1,
                    0o160300000 >> 1,
                    0o170300000 >> 1,
                    0o160300000 >> 1,
                    0o170300000 >> 1,
                ];
                if channel == 0o774 {
                    // group mark
                    self.st.busy_count_printer = MEDIUM_BUSY_CYCLES;
                    self.st.cio[0o154] |= 0o0000700000 >> 1;
                    self.st.prs_delayed_parity[1] = odd_parity6(0);
                    self.st.prs_delayed_parity[2] = odd_parity6(0);
                    self.st.prs_delayed_parity[3] = odd_parity6(0);
                } else if self.printer_octal_mode != 0 {
                    self.st.busy_count_printer = PERIPHERAL_BUSY_CYCLES;
                    let mut i = 0;
                    while i <= 24 {
                        let octal = ((payload << i) & 0o340000000) >> 23;
                        self.st.cio[0o154] |= OCTAL_PATN[octal as usize & 7];
                        if i == 3 {
                            self.st.prs_delayed_parity[1] = odd_parity6(octal);
                        } else if i == 18 {
                            if self.st.inhibit250 != 0 {
                                self.st.prs_delayed_parity[2] = odd_parity6(octal);
                            } else {
                                // stock ad-hoc L34P9 workaround
                                self.st.prs_delayed_parity[2] = odd_parity6(0);
                            }
                        } else if i == 24 {
                            if self.st.inhibit250 != 0 {
                                self.st.prs_delayed_parity[3] = odd_parity6(octal);
                            } else {
                                self.st.prs_delayed_parity[3] = odd_parity6(0);
                            }
                        }
                        i += 3;
                    }
                } else {
                    // BCD mode
                    self.st.busy_count_printer = PERIPHERAL_BUSY_CYCLES;
                    let mut i = 0;
                    while i <= 18 {
                        let ba8421 = (payload << i) & (0o770000000 >> 1);
                        self.st.cio[0o154] |= ba8421;
                        self.st.cio[0o154] |= 0o0000300000 >> 1;
                        if i == 6 {
                            self.st.prs_delayed_parity[1] = odd_parity6(ba8421 >> 20);
                        } else if i == 18 {
                            self.st.prs_delayed_parity[2] = odd_parity6(ba8421 >> 20);
                            self.st.prs_delayed_parity[3] = odd_parity6(ba8421 >> 20);
                        }
                        i += 6;
                    }
                }
            }
            if io_type >= 0 {
                // stock: mask is the constant all-ones here, so the mask
                // packet branch below is DEAD CODE (mirrored honestly).
                if (mask & 0o377777777) != 0o377777777 {
                    op.format_packet(io_type, channel, mask, true);
                }
                op.format_packet(io_type, channel, payload, false);
            }

            // --- network: accept, receive, send ----------------------------
            connect_check(cs, &mut self.st, w, op);

            for i in 0..cs.num_listeners {
                if cs.listeners[i].1 {
                    continue;
                }
                let handle = cs.listeners[i].0;
                let len = MAX_INPACKET_SIZE - cs.buffers[i].len();
                if cs.fail_recv.get(&handle).copied().unwrap_or(false) {
                    cs.fail_recv.insert(handle, false);
                    // strerror(ENOTCONN) on Linux/glibc — the probe prints it verbatim.
                    writeln!(
                        w,
                        "Peripheral handle #{i} error message (by recv: Transport endpoint is not connected)."
                    )
                    .ok();
                    writeln!(w, "Disconnected socket #{i}, handle {handle}.").ok();
                    cs.listeners[i].1 = true;
                    continue;
                }
                match shim_recv(cs, handle, len) {
                    None => {} // -1/EAGAIN
                    Some(bytes) => {
                        if !bytes.is_empty() {
                            received += bytes.len();
                            cs.buffers[i].extend_from_slice(&bytes);
                        }
                    }
                }
            }

            for i in 0..cs.num_listeners {
                if cs.listeners[i].1 {
                    continue;
                }
                let handle = cs.listeners[i].0;
                if cs.fail_send.get(&handle).copied().unwrap_or(false) {
                    cs.fail_send.insert(handle, false);
                    writeln!(w, "Peripheral handle #{i} error message (by send: Broken pipe).").ok();
                    writeln!(w, "Disconnected socket #{i}, handle {handle}.").ok();
                    cs.listeners[i].1 = true;
                    continue;
                }
                let mut line = format!("SEND {handle} {}", op.buf.len());
                for b in &op.buf {
                    line.push_str(&format!(" {b:02x}"));
                }
                writeln!(w, "{line}").ok();
            }

            // The 5 ms UI grace sleep: no bytes ride it; MARKED no-op.
            if ptc && !op.buf.is_empty() {
                writeln!(w, "SLEEP 5").ok();
            }

            // --- parse received data ---------------------------------------
            if received != 0 {
                for i in 0..cs.num_listeners {
                    if cs.listeners[i].1 {
                        continue;
                    }
                    let mut size = cs.buffers[i].len();
                    let mut offset_into_buffer = 0usize;
                    let mut offset = 0usize;
                    let mut p_io_type = 0i32;
                    let mut p_source = 0i32;
                    let mut p_is_mask = false;
                    let mut p_channel = 0i32;
                    let mut p_value = 0i32;
                    'retry: loop {
                        let mut offset_into_packet = 0usize;
                        while offset < size {
                            let current_byte = cs.buffers[i][offset];
                            let first_byte = current_byte & 0x80 != 0;
                            if !first_byte && offset_into_packet == 0 {
                                writeln!(w, "Corrupt input packet.").ok();
                                offset += 1;
                                offset_into_buffer = offset;
                                continue 'retry;
                            } else if first_byte && offset_into_packet != 0 {
                                writeln!(w, "Corrupt input packet.").ok();
                                offset_into_buffer = offset;
                                continue 'retry;
                            }
                            match offset_into_packet {
                                0 => {
                                    offset_into_packet = 1;
                                    p_is_mask = current_byte & 0x40 != 0;
                                    p_io_type = ((current_byte >> 3) & 0x07) as i32;
                                    p_source = (current_byte & 0x07) as i32;
                                }
                                1 => {
                                    offset_into_packet = 2;
                                    p_channel = (current_byte & 0x7F) as i32;
                                }
                                2 => {
                                    offset_into_packet = 3;
                                    p_channel |= ((current_byte as i32) << 2) & 0x180;
                                    p_value = ((current_byte & 0x1F) as i32) << 21;
                                }
                                3 => {
                                    offset_into_packet = 4;
                                    p_value |= (current_byte as i32) << 14;
                                }
                                4 => {
                                    offset_into_packet = 5;
                                    p_value |= (current_byte as i32) << 7;
                                }
                                5 => {
                                    offset_into_packet = 0;
                                    p_value |= current_byte as i32;
                                    offset_into_buffer = offset + 1;
                                    apply_parsed_packet(
                                        cs, pn, self, i, p_io_type, p_source, p_is_mask,
                                        p_channel, p_value, w,
                                    );
                                }
                                _ => {}
                            }
                            offset += 1;
                        }
                        break 'retry;
                    }
                    if offset_into_buffer > 0 {
                        cs.buffers[i].drain(..offset_into_buffer);
                    }
                }
            }

            if cs.need_status != 0 {
                continue 'retry_status;
            }
            break 'retry_status;
        }
    }
}


/// The case-5 packet application (masks, PIO/CIO writes, panel commands).
fn apply_parsed_packet<W: Write>(
    cs: &mut CoSim,
    pn: &mut Panel,
    lv: &mut Lvdc,
    i: usize,
    io_type: i32,
    source: i32,
    is_mask: bool,
    channel: i32,
    value: i32,
    w: &mut W,
) {
    if is_mask {
        cs.pending_masks[i] = PendingMask {
            valid: 1,
            source,
            io_type,
            channel,
            mask: value,
        };
        return;
    }
    let mut mask: i32 = 0o377777777;
    if cs.pending_masks[i].valid != 0 {
        let pm = cs.pending_masks[i];
        if pm.source != source {
            writeln!(w, "Input mask does not match source.").ok();
        } else if pm.io_type != io_type {
            writeln!(w, "Input mask does not match i/o type.").ok();
        } else if pm.channel != channel {
            writeln!(w, "Input mask does not match channel.").ok();
        } else {
            mask = pm.mask;
        }
        cs.pending_masks[i].valid = 0;
    }
    let st = &mut lv.st;
    match io_type {
        0 => {
            // channel is built from wire bytes: 7 bits from b1 + 2 from b2,
            // so 0..0777 by construction, same as C's dead range check.
            let ch = (channel & 0o777) as usize;
            let old_value = st.pio[ch];
            let new_value = (old_value & !mask) | (value & mask);
            st.pio[ch] = new_value;
            writeln!(
                w,
                "PIO-{ch:03o} changed from {old_value:09o} to {:09o} (value {value:09o}, mask {mask:09o}).",
                st.pio[ch] as u32,
            )
            .ok();
            if ch == 0o43 {
                let channel2 = 0o57usize;
                let mask2 = 0o000000010i32;
                let old_value = st.pio[channel2];
                st.pio[channel2] = (old_value & !mask2) | (new_value & mask2);
                writeln!(
                    w,
                    "PIO-{channel2:03o} changed from {old_value:09o} to {:09o} (bit {mask2:09o}).",
                    st.pio[channel2] as u32,
                )
                .ok();
                let channel2 = 0o137usize;
                let mask2 = 0o10000000i32;
                let old_value = st.pio[channel2];
                st.pio[channel2] = (old_value & !mask2) | mask2;
                writeln!(
                    w,
                    "PIO-{channel2:03o} changed from {old_value:09o} to {:09o} (bit {mask2:09o}).",
                    st.pio[channel2] as u32,
                )
                .ok();
            }
        }
        1 => {
            let ch = (channel & 0o777) as usize;
            writeln!(
                w,
                "CIO-{ch:03o} changed from {:09o} to {value:09o} with mask {mask:09o}.",
                st.cio[ch] as u32,
            )
            .ok();
            // stock quirk: source of unmasked bits is state.pio[ch]
            st.cio[ch] = (st.pio[ch] & !mask) | (value & mask);
        }
        2 => {
            writeln!(
                w,
                "PRS data received from peripheral, which is not allowed."
            )
            .ok();
        }
        3 => {
            writeln!(
                w,
                "INT data received from peripheral, which is not yet implemented."
            )
            .ok();
        }
        4 => {
            let st = &mut lv.st;
            if channel == 0 {
                writeln!(w, "PTC panel commands halt.").ok();
                cs.panel_pause = 2;
            } else if channel == 1 {
                writeln!(w, "PTC panel commands resumption.").ok();
                cs.panel_pause = 4;
            } else if channel == 2 {
                let residual;
                let opcode;
                pn.pattern_dm = (value >> 17) & 1; // 3-bit HOP DM field, 1-bit extract (stock defect)
                pn.pattern_ds = (value >> 20) & 0o17;
                residual = (value >> 4) & 1;
                pn.pattern_dloc = (value >> 5) & 0o377;
                opcode = value & 0o17;
                writeln!(
                    w,
                    "PTC panel new DATA ADDRESS {:o}-{:02o}, OPCODE={:02o}, OPERAND={:03o}.",
                    pn.pattern_dm,
                    pn.pattern_ds,
                    opcode,
                    (residual << 8) | pn.pattern_dloc,
                )
                .ok();
                pn.pattern_data_address = value;
                if residual != 0 {
                    if lv.ptc {
                        pn.pattern_dm = 0;
                    }
                    pn.pattern_ds = 0o17;
                }
                cs.need_status = 3;
            } else if channel == 3 {
                writeln!(
                    w,
                    "PTC panel new INSTRUCTION ADDRESS {:o}-{:02o}-{:o}-{:03o}.",
                    (value >> 25) & 1,
                    (value >> 2) & 0o17,
                    (value >> 6) & 1,
                    (value >> 7) & 0o377,
                )
                .ok();
                pn.pattern_instruction_address = value;
                cs.need_status = 4;
            } else if channel == 4 {
                writeln!(w, "PTC new DATA {value:09o}.").ok();
                pn.pattern_data_value = value;
                let dm = pn.pattern_dm.min(7) as usize;
                let ds = pn.pattern_ds as usize;
                let loc = pn.pattern_dloc as usize;
                st.core[dm][ds][2][loc] = value;
                st.core[dm][ds][0][loc] = -1;
                st.core[dm][ds][1][loc] = -1;
                cs.need_status = 5;
            } else if channel == 5 {
                pn.display_mode_plus = value;
                pn.mode_control = value & 7;
                pn.address_compare = (value >> 3) & 1;
                pn.display_select = (value >> 4) & 3;
                if pn.mode_control >= 3 {
                    cs.panel_pause = 0;
                }
            } else if channel == 0o603 {
                writeln!(w, "PTC panel requesting single step.").ok();
                cs.panel_pause = 1;
            } else if channel == 0o604 {
                writeln!(w, "PTC panel requesting reset.").ok();
                st.hop = 0;
                cs.panel_pause = 0;
            } else if channel == 0o605 {
                writeln!(w, "PTC panel requesting status.").ok();
                cs.need_status = 1;
            } else if channel == 0o606 {
                writeln!(w, "PTC typewriter carriage width {value}.").ok();
                pn.typewriter_margin = value;
            } else if channel == 0o607 {
                writeln!(w, "PTC typewriter tab width {value}.").ok();
                pn.typewriter_tab_stop = value;
            } else {
                writeln!(w, "Command {channel:03o}/{value:09o} received from PTC panel").ok();
            }
        }
        5 => {
            writeln!(
                w,
                "Illegal status info received ... should be output only."
            )
            .ok();
        }
        _ => {
            writeln!(w, "Unrecognized input i/o type.").ok();
        }
    }
}
