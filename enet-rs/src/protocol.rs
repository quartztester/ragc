//! Port of the deterministic receive path of `protocol.c`:
//! `enet_protocol_handle_incoming_commands` (header parse, peer addressing
//! validation, range-coder decompression, CRC-32 checksum check, command
//! framing) plus the handlers for acknowledge / connect / disconnect / ping
//! / bandwidth limit / throttle configure.
//!
//! Partial-port note: Send* commands (6,7,8,9,12) and VerifyConnect are
//! framed and validated exactly like stock (payload advance, size checks)
//! but their channel-queue side effects are not implemented; callers get
//! the decoded command with payload. No golden scenario asserts those
//! effects (see NOTES.md).

use crate::codec::RangeCoder;
use crate::crc;
use crate::peer::Peer;
use crate::wire::*;
use crate::{time_difference, time_less, PeerState};

pub const HOST_BROADCAST: u32 = 0xFFFF_FFFF;
/// sizeof(host->packetData[1]) for the decompression budget (enet.h:350)
pub const PACKET_DATA_SIZE: usize = MAXIMUM_MTU as usize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    None,
    Connect { peer: usize, data: u32 },
    Disconnect { peer: usize },
}

impl Event {
    pub fn kind(&self) -> u32 {
        match self {
            Event::None => 0,
            Event::Connect { .. } => 1,
            Event::Disconnect { .. } => 2,
        }
    }
}

/// Minimal stand-in for ENetHost covering every field the ported subset
/// reads or writes.
pub struct Host {
    pub service_time: u32,
    pub received_address_host: u32,
    pub received_address_port: u16,
    pub checksum: bool,
    pub compressor: bool,
    pub channel_limit: u8,
    pub incoming_bandwidth: u32,
    pub outgoing_bandwidth: u32,
    pub mtu: u32,
    pub recalculate_bandwidth_limits: bool,
    pub peers: Vec<Peer>,
}

impl Host {
    pub fn new(peer_count: usize) -> Host {
        Host {
            service_time: 0,
            received_address_host: 0,
            received_address_port: 0,
            checksum: false,
            compressor: false,
            channel_limit: 2,
            incoming_bandwidth: 0,
            outgoing_bandwidth: 0,
            mtu: MAXIMUM_MTU,
            recalculate_bandwidth_limits: false,
            peers: (0..peer_count)
                .map(|_| Peer::new(PeerState::Disconnected))
                .collect(),
        }
    }

    fn dispatch_state(&mut self, peer: usize, state: PeerState) {
        self.peers[peer].state = state;
        self.peers[peer].needs_dispatch = true;
    }

    /// enet_protocol_handle_incoming_commands. `wire` is the received
    /// datagram. Returns the stock return value (0/1) and any event.
    pub fn handle_incoming(&mut self, wire: &[u8]) -> (i32, Event) {
        let mut event = Event::None;
        // stock guard: receivedDataLength < offsetof(ENetProtocolHeader, sentTime) == 2
        if wire.len() < 2 {
            return (0, event);
        }
        let field = u16::from_be_bytes(wire[0..2].try_into().unwrap());
        let session_id = ((field & HEADER_SESSION_MASK) >> HEADER_SESSION_SHIFT) as u8;
        let flags = field & HEADER_FLAG_MASK;
        let peer_id = field & !(HEADER_FLAG_MASK | HEADER_SESSION_MASK);

        let mut header_size: usize =
            if flags & HEADER_FLAG_SENT_TIME != 0 { 4 } else { 2 };
        if self.checksum {
            header_size += 4;
        }

        let mut peer: Option<usize> = None;
        if peer_id == MAXIMUM_PEER_ID {
            peer = None;
        } else if (peer_id as usize) >= self.peers.len() {
            return (0, event);
        } else {
            let idx = peer_id as usize;
            let p = &self.peers[idx];
            if p.state == PeerState::Disconnected
                || p.state == PeerState::Zombie
                || ((self.received_address_host != p.address_host
                    || self.received_address_port != p.address_port)
                    && p.address_host != HOST_BROADCAST)
                || (p.outgoing_peer_id < MAXIMUM_PEER_ID
                    && session_id != p.incoming_session_id)
            {
                return (0, event);
            }
            peer = Some(idx);
        }

        // effective (possibly decompressed) packet buffer. Stock mutates
        // host->receivedData; we build the equivalent byte buffer instead.
        let mut buf: Vec<u8> = wire.to_vec();
        let mut total_len = wire.len();
        let mut rc = RangeCoder::new();
        if flags & HEADER_FLAG_COMPRESSED != 0 {
            if !self.compressor {
                return (0, event);
            }
            let budget = PACKET_DATA_SIZE - header_size;
            let original = match rc.decompress(&wire[header_size..], budget) {
                Some(v) => v,
                None => return (0, event),
            };
            if original.is_empty() {
                return (0, event);
            }
            let mut b = Vec::with_capacity(header_size + original.len());
            b.extend_from_slice(&wire[..header_size]);
            b.extend_from_slice(&original);
            total_len = b.len();
            buf = b;
        }

        if self.checksum {
            let slot = header_size - 4;
            if total_len < header_size {
                return (0, event);
            }
            let mut desired = [0u8; 4];
            desired.copy_from_slice(&buf[slot..slot + 4]);
            let seed: [u8; 4] = match peer {
                Some(i) => self.peers[i].connect_id_bytes(),
                None => [0; 4],
            };
            buf[slot..slot + 4].copy_from_slice(&seed);
            if crc::checksum(&[&buf[..total_len]]) != desired {
                return (0, event);
            }
        }

        if let Some(i) = peer {
            let (h, p) = (self.received_address_host, self.received_address_port);
            let pe = &mut self.peers[i];
            pe.address_host = h;
            pe.address_port = p;
            pe.incoming_data_total =
                pe.incoming_data_total.wrapping_add(total_len as u32);
        }

        let mut pos = header_size;
        while pos < total_len {
            if pos + 4 > total_len {
                break;
            }
            let command_raw = buf[pos];
            let channel_id = buf[pos + 1];
            let command_number = command_raw & COMMAND_MASK;
            if command_number >= COMMAND_SIZES.len() as u8 {
                break;
            }
            let command_size = COMMAND_SIZES[command_number as usize] as usize;
            if command_size == 0 || pos + command_size > total_len {
                break;
            }
            pos += command_size;
            if peer.is_none() && command_number != 2 {
                break;
            }
            let seq = u16::from_be_bytes(buf[pos - command_size + 2..pos - command_size + 4]
                .try_into()
                .unwrap());
            let frame: Vec<u8> = buf[pos - command_size..pos].to_vec();
            let header = CommandHeader { command: command_raw, channel_id, reliable_sequence_number: seq };
            let decoded = match Command::decode(command_raw, channel_id, seq, &frame[4..]) {
                Some(c) => c,
                None => break,
            };

            let r = self.handle_command(
                peer,
                &header,
                &decoded,
                &frame,
                &buf,
                &mut pos,
                total_len,
                &mut event,
            );
            if r != 0 {
                break;
            }

            if peer.is_some() && command_raw & COMMAND_FLAG_ACKNOWLEDGE != 0 {
                let sent_time = match flags & HEADER_FLAG_SENT_TIME {
                    0 => break,
                    _ => u16::from_be_bytes(buf[2..4].try_into().unwrap()),
                };
                let st = self.peers[peer.unwrap()].state;
                let queue = match st {
                    PeerState::Disconnecting | PeerState::AcknowledgingConnect => false,
                    PeerState::AcknowledgingDisconnect => command_number == 4,
                    _ => true,
                };
                if queue {
                    let i = peer.unwrap();
                    self.peers[i].queue_acknowledgement(
                        command_raw,
                        channel_id,
                        seq,
                        frame.clone(),
                        sent_time,
                    );
                }
            }
        }

        let ret = if event != Event::None { 1 } else { 0 };
        (ret, event)
    }

    /// Dispatch to the ported handlers; returns the handler result
    /// (nonzero aborts the command loop like `goto commandError`).
    fn handle_command(
        &mut self,
        peer: Option<usize>,
        header: &CommandHeader,
        cmd: &Command,
        frame: &[u8],
        buf: &[u8],
        pos: &mut usize,
        total_len: usize,
        event: &mut Event,
    ) -> i32 {
        match cmd {
            Command::Ping => 0,
            Command::BandwidthLimit { incoming_bandwidth, outgoing_bandwidth } => {
                let i = peer.unwrap();
                self.peers[i].incoming_bandwidth = *incoming_bandwidth;
                self.peers[i].outgoing_bandwidth = *outgoing_bandwidth;
                let p = &mut self.peers[i];
                if p.incoming_bandwidth == 0 && self.outgoing_bandwidth == 0 {
                    p.window_size = MAXIMUM_WINDOW_SIZE;
                } else {
                    let m = p.incoming_bandwidth.min(self.outgoing_bandwidth);
                    p.window_size = (m / (64 * 1024)) * MINIMUM_WINDOW_SIZE;
                }
                let p = &mut self.peers[i];
                if p.window_size < MINIMUM_WINDOW_SIZE {
                    p.window_size = MINIMUM_WINDOW_SIZE;
                } else if p.window_size > MAXIMUM_WINDOW_SIZE {
                    p.window_size = MAXIMUM_WINDOW_SIZE;
                }
                0
            }
            Command::ThrottleConfigure { interval, acceleration, deceleration } => {
                let i = peer.unwrap();
                self.peers[i].packet_throttle_interval = *interval;
                self.peers[i].packet_throttle_acceleration = *acceleration;
                self.peers[i].packet_throttle_deceleration = *deceleration;
                0
            }
            Command::Disconnect { data } => {
                self.handle_disconnect(peer.unwrap(), header.command, *data)
            }
            Command::Acknowledge { received_reliable_sequence_number, received_sent_time } => {
                self.handle_acknowledge(
                    peer.unwrap(),
                    header.channel_id,
                    *received_reliable_sequence_number,
                    *received_sent_time,
                    event,
                )
            }
            Command::Connect(fields) => {
                if self.handle_connect(header, fields, event).is_err() {
                    return -1;
                }
                0
            }
            // Framing-validated, effects not ported: advance past payload
            // exactly like stock (`*currentData += dataLength`), fail on
            // overflow.
            Command::SendReliable { data_length }
            | Command::SendUnreliable { data_length, .. }
            | Command::SendUnsequenced { data_length, .. } => {
                *pos += *data_length as usize;
                if *pos > total_len {
                    return -1;
                }
                let _ = (frame, buf);
                0
            }
            Command::SendFragment(f) | Command::SendUnreliableFragment(f) => {
                *pos += f.data_length as usize;
                if *pos > total_len {
                    return -1;
                }
                0
            }
            Command::VerifyConnect(_) => {
                // handler not ported; frame accepted (no scenario asserts
                // effects)
                0
            }
        }
    }

    fn handle_disconnect(&mut self, i: usize, command_raw: u8, data: u32) -> i32 {
        let st = self.peers[i].state;
        if st == PeerState::Zombie || st == PeerState::AcknowledgingDisconnect {
            return 0;
        }
        self.peers[i].reset_queues();
        let host_mtu = self.mtu;
        match st {
            PeerState::ConnectionSucceeded | PeerState::Disconnecting => {
                self.dispatch_state(i, PeerState::Zombie);
            }
            PeerState::Connected | PeerState::DisconnectLater => {
                if command_raw & COMMAND_FLAG_ACKNOWLEDGE != 0 {
                    self.peers[i].state = PeerState::AcknowledgingDisconnect;
                } else {
                    self.dispatch_state(i, PeerState::Zombie);
                }
            }
            _ => {
                if st == PeerState::ConnectionPending {
                    self.recalculate_bandwidth_limits = true;
                }
                self.peers[i].reset(host_mtu);
            }
        }
        if self.peers[i].state != PeerState::Disconnected {
            self.peers[i].event_data = data;
        }
        0
    }

    fn handle_acknowledge(
        &mut self,
        i: usize,
        channel_id: u8,
        received_reliable_sequence_number: u16,
        received_sent_time: u16,
        event: &mut Event,
    ) -> i32 {
        let st = self.service_time;
        let mut received_sent =
            (received_sent_time as u32) | (st & 0xFFFF_0000);
        if (received_sent & 0x8000) > (st & 0x8000) {
            received_sent = received_sent.wrapping_sub(0x1_0000);
        }
        if time_less(st, received_sent) {
            return 0;
        }
        {
            let p = &mut self.peers[i];
            p.last_receive_time = st;
            p.earliest_timeout = 0;
        }
        let rtt = time_difference(st, received_sent);
        self.peers[i].throttle(rtt);
        {
            let p = &mut self.peers[i];
            p.round_trip_time_variance -= p.round_trip_time_variance / 4;
            if rtt >= p.round_trip_time {
                // stock computes variance with the ALREADY-updated rtt
                p.round_trip_time += (rtt - p.round_trip_time) / 8;
                p.round_trip_time_variance += (rtt - p.round_trip_time) / 4;
            } else {
                p.round_trip_time -= (p.round_trip_time - rtt) / 8;
                p.round_trip_time_variance += (p.round_trip_time - rtt) / 4;
            }
            if p.round_trip_time < p.lowest_round_trip_time {
                p.lowest_round_trip_time = p.round_trip_time;
            }
            if p.round_trip_time_variance > p.highest_round_trip_time_variance {
                p.highest_round_trip_time_variance = p.round_trip_time_variance;
            }
            if p.packet_throttle_epoch == 0
                || time_difference(st, p.packet_throttle_epoch) >= p.packet_throttle_interval
            {
                p.last_round_trip_time = p.lowest_round_trip_time;
                p.last_round_trip_time_variance = p.highest_round_trip_time_variance;
                p.lowest_round_trip_time = p.round_trip_time;
                p.highest_round_trip_time_variance = p.round_trip_time_variance;
                p.packet_throttle_epoch = st;
            }
        }
        let command_number =
            self.remove_sent_reliable_command(i, received_reliable_sequence_number, channel_id);
        let st2 = self.peers[i].state;
        match st2 {
            PeerState::AcknowledgingConnect => {
                if command_number != 3 {
                    return -1;
                }
                self.recalculate_bandwidth_limits = true;
                self.peers[i].state = PeerState::Connected;
                *event = Event::Connect { peer: i, data: self.peers[i].event_data };
            }
            PeerState::Disconnecting => {
                if command_number != 4 {
                    return -1;
                }
                self.notify_disconnect(i, event);
            }
            PeerState::DisconnectLater => {
                let p = &self.peers[i];
                if p.outgoing_reliable_commands.is_empty()
                    && p.outgoing_unreliable_commands.is_empty()
                    && p.sent_reliable_commands.is_empty()
                {
                    let data = self.peers[i].event_data;
                    self.peer_disconnect(i, data);
                }
            }
            _ => {}
        }
        0
    }

    /// enet_protocol_notify_disconnect (event path)
    fn notify_disconnect(&mut self, i: usize, event: &mut Event) {
        let st = self.peers[i].state;
        if st as u32 >= PeerState::ConnectionPending as u32 {
            self.recalculate_bandwidth_limits = true;
        }
        let host_mtu = self.mtu;
        if st != PeerState::Connecting && (st as u32) < PeerState::ConnectionSucceeded as u32 {
            self.peers[i].reset(host_mtu);
        } else {
            *event = Event::Disconnect { peer: i };
            self.peers[i].reset(host_mtu);
        }
    }

    /// enet_peer_disconnect (peer.c)
    fn peer_disconnect(&mut self, i: usize, data: u32) {
        let st = self.peers[i].state;
        if st == PeerState::Disconnecting
            || st == PeerState::Disconnected
            || st == PeerState::AcknowledgingDisconnect
            || st == PeerState::Zombie
        {
            return;
        }
        self.peers[i].reset_queues();
        let mut command_raw: u8 = 4;
        if st == PeerState::Connected || st == PeerState::DisconnectLater {
            command_raw |= COMMAND_FLAG_ACKNOWLEDGE;
        } else {
            command_raw |= COMMAND_FLAG_UNSEQUENCED;
        }
        let mut frame = vec![command_raw, 0xFF, 0, 0];
        frame.extend_from_slice(&data.to_be_bytes());
        self.peers[i].queue_outgoing_command(frame, command_raw, 0xFF);
        if st == PeerState::Connected || st == PeerState::DisconnectLater {
            self.peers[i].state = PeerState::Disconnecting;
        } else {
            let host_mtu = self.mtu;
            self.peers[i].reset(host_mtu);
        }
    }

    /// enet_protocol_remove_sent_reliable_command (protocol.c).
    /// Returns the removed command number (0 == COMMAND_NONE).
    fn remove_sent_reliable_command(&mut self, i: usize, seq: u16, channel_id: u8) -> u8 {
        let p = &mut self.peers[i];
        let mut idx = p
            .sent_reliable_commands
            .iter()
            .position(|o| o.reliable_sequence_number == seq && o.channel_id == channel_id);
        let mut was_sent = true;
        if idx.is_none() {
            for j in 0..p.outgoing_reliable_commands.len() {
                // stock: return NONE on the first entry never sent yet
                if p.outgoing_reliable_commands[j].send_attempts < 1 {
                    return 0;
                }
                let o = &p.outgoing_reliable_commands[j];
                if o.reliable_sequence_number == seq && o.channel_id == channel_id {
                    idx = Some(j);
                    break;
                }
            }
            if idx.is_none() {
                return 0;
            }
            was_sent = false;
        }
        let from_sent = was_sent;
        let idx = idx.unwrap();
        let cmd = if from_sent {
            p.sent_reliable_commands.remove(idx)
        } else {
            p.outgoing_reliable_commands.remove(idx)
        };
        if (channel_id as usize) < p.channel_count as usize {
            let w = (seq / PEER_RELIABLE_WINDOW_SIZE) as usize;
            let ch = &mut p.channels[channel_id as usize];
            if ch.reliable_windows[w] > 0 {
                ch.reliable_windows[w] -= 1;
                if ch.reliable_windows[w] == 0 {
                    ch.used_reliable_windows &= !(1u16 << w);
                }
            }
        }
        let command_number = cmd.command_raw & COMMAND_MASK;
        if cmd.packet_refs.is_some() && was_sent {
            p.reliable_data_in_transit =
                p.reliable_data_in_transit.wrapping_sub(cmd.fragment_length as u32);
        }
        // packet referenceCount-- (and destroy at 0) not observable here
        if p.sent_reliable_commands.is_empty() {
            return command_number;
        }
        let front = &p.sent_reliable_commands[0];
        p.next_timeout = front.sent_time.wrapping_add(front.round_trip_timeout);
        command_number
    }

    /// enet_protocol_handle_connect (protocol.c 253-400). Err == stock NULL.
    fn handle_connect(
        &mut self,
        header: &CommandHeader,
        fields: &ConnectFields,
        _event: &mut Event,
    ) -> Result<usize, ()> {
        let _ = header;
        let mut channel_count = fields.channel_count;
        if channel_count < MINIMUM_CHANNEL_COUNT as u32 || channel_count > MAXIMUM_CHANNEL_COUNT as u32 {
            return Err(());
        }
        let incoming = (self.received_address_host, self.received_address_port);
        for p in self.peers.iter() {
            if p.state != PeerState::Disconnected
                && p.address_host == incoming.0
                && p.address_port == incoming.1
                && p.connect_id.to_ne_bytes() == fields.connect_id_raw
            {
                return Err(());
            }
        }
        let slot = self
            .peers
            .iter()
            .position(|p| p.state == PeerState::Disconnected)
            .ok_or(())?;
        if channel_count > self.channel_limit as u32 {
            channel_count = self.channel_limit as u32;
        }
        {
            let p = &mut self.peers[slot];
            p.set_channels(channel_count as u8);
            p.state = PeerState::AcknowledgingConnect;
            p.connect_id = u32::from_ne_bytes(fields.connect_id_raw);
            p.address_host = incoming.0;
            p.address_port = incoming.1;
            p.outgoing_peer_id = fields.outgoing_peer_id;
            p.incoming_bandwidth = fields.incoming_bandwidth;
            p.outgoing_bandwidth = fields.outgoing_bandwidth;
            p.packet_throttle_interval = fields.packet_throttle_interval;
            p.packet_throttle_acceleration = fields.packet_throttle_acceleration;
            p.packet_throttle_deceleration = fields.packet_throttle_deceleration;
            p.event_data = fields.data;

            let mut incoming_session =
                if fields.incoming_session_id == 0xFF { p.outgoing_session_id } else { fields.incoming_session_id };
            incoming_session = (incoming_session + 1) & 3;
            if incoming_session == p.outgoing_session_id {
                incoming_session = (incoming_session + 1) & 3;
            }
            p.outgoing_session_id = incoming_session;

            let mut outgoing_session =
                if fields.outgoing_session_id == 0xFF { p.incoming_session_id } else { fields.outgoing_session_id };
            outgoing_session = (outgoing_session + 1) & 3;
            if outgoing_session == p.incoming_session_id {
                outgoing_session = (outgoing_session + 1) & 3;
            }
            p.incoming_session_id = outgoing_session;
        }
        let p = &mut self.peers[slot];
        let mut mtu = fields.mtu;
        if mtu < MINIMUM_MTU {
            mtu = MINIMUM_MTU;
        } else if mtu > MAXIMUM_MTU {
            mtu = MAXIMUM_MTU;
        }
        p.mtu = mtu;
        if self.outgoing_bandwidth == 0 && p.incoming_bandwidth == 0 {
            p.window_size = MAXIMUM_WINDOW_SIZE;
        } else if self.outgoing_bandwidth == 0 || p.incoming_bandwidth == 0 {
            p.window_size = (self.outgoing_bandwidth.max(p.incoming_bandwidth) / (64 * 1024))
                * MINIMUM_WINDOW_SIZE;
        } else {
            p.window_size = (self.outgoing_bandwidth.min(p.incoming_bandwidth) / (64 * 1024))
                * MINIMUM_WINDOW_SIZE;
        }
        if p.window_size < MINIMUM_WINDOW_SIZE {
            p.window_size = MINIMUM_WINDOW_SIZE;
        } else if p.window_size > MAXIMUM_WINDOW_SIZE {
            p.window_size = MAXIMUM_WINDOW_SIZE;
        }
        let mut window_size = if self.incoming_bandwidth == 0 {
            MAXIMUM_WINDOW_SIZE
        } else {
            (self.incoming_bandwidth / (64 * 1024)) * MINIMUM_WINDOW_SIZE
        };
        if window_size > fields.window_size {
            window_size = fields.window_size;
        }
        if window_size < MINIMUM_WINDOW_SIZE {
            window_size = MINIMUM_WINDOW_SIZE;
        } else if window_size > MAXIMUM_WINDOW_SIZE {
            window_size = MAXIMUM_WINDOW_SIZE;
        }

        // verifyConnect frame. Stock assigns mtu with ENET_HOST_TO_NET_16
        // into a u32 field (low 16 bits byte-swapped, upper zero); replicate.
        let verify = VerifyConnectFields {
            outgoing_peer_id: p.incoming_peer_id,
            incoming_session_id: p.outgoing_session_id,
            outgoing_session_id: p.incoming_session_id,
            mtu: (p.mtu & 0xFFFF) << 16,
            window_size,
            channel_count,
            incoming_bandwidth: self.incoming_bandwidth,
            outgoing_bandwidth: self.outgoing_bandwidth,
            packet_throttle_interval: p.packet_throttle_interval,
            packet_throttle_acceleration: p.packet_throttle_acceleration,
            packet_throttle_deceleration: p.packet_throttle_deceleration,
            connect_id_raw: p.connect_id.to_ne_bytes(),
        };
        let hdr = CommandHeader {
            command: 3 | COMMAND_FLAG_ACKNOWLEDGE,
            channel_id: 0xFF,
            reliable_sequence_number: 0,
        };
        let frame = verify.encode_frame(&hdr);
        let raw = hdr.command;
        let p = &mut self.peers[slot];
        p.queue_outgoing_command(frame, raw, 0xFF);
        Ok(slot)
    }
}
