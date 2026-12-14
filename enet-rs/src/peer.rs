//! Port of the deterministic subset of `peer.c`: peer/channel state,
//! acknowledgement queue with reliable-window policy, RTT/throttle math,
//! sent-reliable-command bookkeeping, queue/reset paths used by the
//! protocol handlers.

use crate::wire::*;

#[derive(Debug, Clone)]
pub struct Channel {
    pub outgoing_reliable_sequence_number: u16,
    pub outgoing_unreliable_sequence_number: u16,
    pub used_reliable_windows: u16,
    pub reliable_windows: [u16; PEER_RELIABLE_WINDOWS as usize],
    pub incoming_reliable_sequence_number: u16,
    pub incoming_unreliable_sequence_number: u16,
}

impl Default for Channel {
    fn default() -> Self {
        Channel {
            outgoing_reliable_sequence_number: 0,
            outgoing_unreliable_sequence_number: 0,
            used_reliable_windows: 0,
            reliable_windows: [0; PEER_RELIABLE_WINDOWS as usize],
            incoming_reliable_sequence_number: 0,
            incoming_unreliable_sequence_number: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Acknowledgement {
    pub sent_time: u16,
    /// command as stored by the stock code: frame bytes with
    /// reliableSequenceNumber already in host order
    pub command_raw: u8,
    pub channel_id: u8,
    pub reliable_sequence_number: u16,
    pub frame: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct OutgoingCommand {
    pub command_raw: u8,
    pub channel_id: u8,
    pub reliable_sequence_number: u16,
    pub unreliable_sequence_number: u16,
    pub fragment_offset: u32,
    pub fragment_length: u16,
    pub send_attempts: u8,
    pub sent_time: u32,
    pub round_trip_timeout: u32,
    pub round_trip_timeout_limit: u32,
    /// framed bytes incl. host-order seq patch (see setup_outgoing_command)
    pub frame: Vec<u8>,
    /// reference count of the attached packet (None == C NULL)
    pub packet_refs: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Peer {
    pub state: crate::PeerState,
    pub address_host: u32,
    pub address_port: u16,
    /// native u32; stock stores/compares the connectID without byte
    /// swapping (wire bytes are taken as raw host-order)
    pub connect_id: u32,
    pub outgoing_peer_id: u16,
    pub incoming_peer_id: u16,
    pub incoming_session_id: u8,
    pub outgoing_session_id: u8,
    pub mtu: u32,
    pub window_size: u32,
    pub channel_count: u8,
    pub channels: Vec<Channel>,
    pub round_trip_time: u32,
    pub round_trip_time_variance: u32,
    pub last_round_trip_time: u32,
    pub last_round_trip_time_variance: u32,
    pub lowest_round_trip_time: u32,
    pub highest_round_trip_time_variance: u32,
    pub packet_throttle: u32,
    pub packet_throttle_limit: u32,
    pub packet_throttle_counter: u32,
    pub packet_throttle_epoch: u32,
    pub packet_throttle_interval: u32,
    pub packet_throttle_acceleration: u32,
    pub packet_throttle_deceleration: u32,
    pub last_receive_time: u32,
    pub last_send_time: u32,
    pub earliest_timeout: u32,
    pub next_timeout: u32,
    pub incoming_data_total: u32,
    pub outgoing_data_total: u32,
    pub reliable_data_in_transit: u32,
    pub event_data: u32,
    pub incoming_bandwidth: u32,
    pub outgoing_bandwidth: u32,
    pub outgoing_reliable_sequence_number: u16,
    pub outgoing_unreliable_sequence_number: u16,
    pub outgoing_unsequenced_group: u16,
    pub needs_dispatch: bool,
    pub acknowledgements: Vec<Acknowledgement>,
    pub sent_reliable_commands: Vec<OutgoingCommand>,
    pub sent_unreliable_commands: Vec<OutgoingCommand>,
    pub outgoing_reliable_commands: Vec<OutgoingCommand>,
    pub outgoing_unreliable_commands: Vec<OutgoingCommand>,
}

impl Peer {
    /// Field defaults as left by enet_peer_create/enet_peer_reset for the
    /// values the ported subset observes (peer.c 342-395).
    pub fn new(state: crate::PeerState) -> Peer {
        Peer {
            state,
            address_host: 0,
            address_port: 0,
            connect_id: 0,
            outgoing_peer_id: MAXIMUM_PEER_ID,
            incoming_peer_id: 0,
            incoming_session_id: 0,
            outgoing_session_id: 0,
            mtu: MAXIMUM_MTU,
            window_size: MAXIMUM_WINDOW_SIZE,
            channel_count: 0,
            channels: Vec::new(),
            round_trip_time: PEER_DEFAULT_ROUND_TRIP_TIME,
            round_trip_time_variance: 0,
            last_round_trip_time: PEER_DEFAULT_ROUND_TRIP_TIME,
            last_round_trip_time_variance: 0,
            lowest_round_trip_time: PEER_DEFAULT_ROUND_TRIP_TIME,
            highest_round_trip_time_variance: 0,
            packet_throttle: PEER_DEFAULT_PACKET_THROTTLE,
            packet_throttle_limit: PEER_PACKET_THROTTLE_SCALE,
            packet_throttle_counter: 0,
            packet_throttle_epoch: 0,
            packet_throttle_interval: PEER_PACKET_THROTTLE_INTERVAL,
            packet_throttle_acceleration: PEER_PACKET_THROTTLE_ACCELERATION,
            packet_throttle_deceleration: PEER_PACKET_THROTTLE_DECELERATION,
            last_receive_time: 0,
            last_send_time: 0,
            earliest_timeout: 0,
            next_timeout: 0,
            incoming_data_total: 0,
            outgoing_data_total: 0,
            reliable_data_in_transit: 0,
            event_data: 0,
            incoming_bandwidth: 0,
            outgoing_bandwidth: 0,
            outgoing_reliable_sequence_number: 0,
            outgoing_unreliable_sequence_number: 0,
            outgoing_unsequenced_group: 0,
            needs_dispatch: false,
            acknowledgements: Vec::new(),
            sent_reliable_commands: Vec::new(),
            sent_unreliable_commands: Vec::new(),
            outgoing_reliable_commands: Vec::new(),
            outgoing_unreliable_commands: Vec::new(),
        }
    }

    /// memset-0 fixture peer (oracle `fixture_reset`): every observable
    /// field zeroed, lists empty, state DISCONNECTED.
    pub fn blank() -> Peer {
        Peer {
            state: crate::PeerState::Disconnected,
            address_host: 0,
            address_port: 0,
            connect_id: 0,
            outgoing_peer_id: 0,
            incoming_peer_id: 0,
            incoming_session_id: 0,
            outgoing_session_id: 0,
            mtu: 0,
            window_size: 0,
            channel_count: 0,
            channels: Vec::new(),
            round_trip_time: 0,
            round_trip_time_variance: 0,
            last_round_trip_time: 0,
            last_round_trip_time_variance: 0,
            lowest_round_trip_time: 0,
            highest_round_trip_time_variance: 0,
            packet_throttle: 0,
            packet_throttle_limit: 0,
            packet_throttle_counter: 0,
            packet_throttle_epoch: 0,
            packet_throttle_interval: 0,
            packet_throttle_acceleration: 0,
            packet_throttle_deceleration: 0,
            last_receive_time: 0,
            last_send_time: 0,
            earliest_timeout: 0,
            next_timeout: 0,
            incoming_data_total: 0,
            outgoing_data_total: 0,
            reliable_data_in_transit: 0,
            event_data: 0,
            incoming_bandwidth: 0,
            outgoing_bandwidth: 0,
            outgoing_reliable_sequence_number: 0,
            outgoing_unreliable_sequence_number: 0,
            outgoing_unsequenced_group: 0,
            needs_dispatch: false,
            acknowledgements: Vec::new(),
            sent_reliable_commands: Vec::new(),
            sent_unreliable_commands: Vec::new(),
            outgoing_reliable_commands: Vec::new(),
            outgoing_unreliable_commands: Vec::new(),
        }
    }

    /// bytes the stock checksum path memcpys into the checksum slot
    pub fn connect_id_bytes(&self) -> [u8; 4] {
        self.connect_id.to_ne_bytes()
    }

    pub fn set_channels(&mut self, count: u8) {
        self.channel_count = count;
        self.channels = (0..count as usize).map(|_| Channel::default()).collect();
    }

    /// enet_peer_throttle (peer.c 61-90)
    pub fn throttle(&mut self, rtt: u32) -> i32 {
        if self.last_round_trip_time <= self.last_round_trip_time_variance {
            self.packet_throttle = self.packet_throttle_limit;
        } else if rtt < self.last_round_trip_time {
            self.packet_throttle += self.packet_throttle_acceleration;
            if self.packet_throttle > self.packet_throttle_limit {
                self.packet_throttle = self.packet_throttle_limit;
            }
            return 1;
        } else if rtt > self.last_round_trip_time + 2 * self.last_round_trip_time_variance {
            if self.packet_throttle > self.packet_throttle_deceleration {
                self.packet_throttle -= self.packet_throttle_deceleration;
            } else {
                self.packet_throttle = 0;
            }
            return -1;
        }
        0
    }

    /// enet_peer_queue_acknowledgement (peer.c 503-533).
    /// Returns false when the reliable-window policy drops the ack.
    pub fn queue_acknowledgement(
        &mut self,
        command_raw: u8,
        channel_id: u8,
        reliable_sequence_number: u16,
        frame: Vec<u8>,
        sent_time: u16,
    ) -> bool {
        if (channel_id as usize) < self.channel_count as usize {
            let channel = &self.channels[channel_id as usize];
            let mut reliable_window =
                reliable_sequence_number / PEER_RELIABLE_WINDOW_SIZE;
            let current_window = channel.incoming_reliable_sequence_number / PEER_RELIABLE_WINDOW_SIZE;
            if reliable_sequence_number < channel.incoming_reliable_sequence_number {
                reliable_window = reliable_window.wrapping_add(PEER_RELIABLE_WINDOWS);
            }
            if reliable_window >= current_window + PEER_FREE_RELIABLE_WINDOWS - 1
                && reliable_window <= current_window + PEER_FREE_RELIABLE_WINDOWS
            {
                return false;
            }
        }
        self.outgoing_data_total =
            self.outgoing_data_total.wrapping_add(8); // sizeof(ENetProtocolAcknowledge)
        self.acknowledgements.push(Acknowledgement {
            sent_time,
            command_raw,
            channel_id,
            reliable_sequence_number,
            frame,
        });
        true
    }

    /// enet_peer_setup_outgoing_command + enet_peer_queue_outgoing_command
    /// (peer.c 536-618) for the no-packet path used by protocol handlers.
    pub fn queue_outgoing_command(&mut self, frame: Vec<u8>, command_raw: u8, channel_id: u8) {
        let mut cmd = OutgoingCommand {
            command_raw,
            channel_id,
            reliable_sequence_number: 0,
            unreliable_sequence_number: 0,
            fragment_offset: 0,
            fragment_length: 0,
            send_attempts: 0,
            sent_time: 0,
            round_trip_timeout: 0,
            round_trip_timeout_limit: 0,
            frame,
            packet_refs: None,
        };
        self.outgoing_data_total = self.outgoing_data_total.wrapping_add(
            (command_size(command_raw) as u32).wrapping_add(cmd.fragment_length as u32),
        );
        if channel_id == 0xFF {
            self.outgoing_reliable_sequence_number =
                self.outgoing_reliable_sequence_number.wrapping_add(1);
            cmd.reliable_sequence_number = self.outgoing_reliable_sequence_number;
            cmd.unreliable_sequence_number = 0;
        } else if command_raw & COMMAND_FLAG_ACKNOWLEDGE != 0 {
            let ch = &mut self.channels[channel_id as usize];
            ch.outgoing_reliable_sequence_number =
                ch.outgoing_reliable_sequence_number.wrapping_add(1);
            ch.outgoing_unreliable_sequence_number = 0;
            cmd.reliable_sequence_number = ch.outgoing_reliable_sequence_number;
            cmd.unreliable_sequence_number = 0;
        } else if command_raw & COMMAND_FLAG_UNSEQUENCED != 0 {
            self.outgoing_unsequenced_group = self.outgoing_unsequenced_group.wrapping_add(1);
            cmd.reliable_sequence_number = 0;
            cmd.unreliable_sequence_number = 0;
        } else {
            let ch = &mut self.channels[channel_id as usize];
            if cmd.fragment_offset == 0 {
                ch.outgoing_unreliable_sequence_number =
                    ch.outgoing_unreliable_sequence_number.wrapping_add(1);
            }
            cmd.reliable_sequence_number = ch.outgoing_reliable_sequence_number;
            cmd.unreliable_sequence_number = ch.outgoing_unreliable_sequence_number;
        }
        // patch header.reliableSequenceNumber into the frame (stock writes
        // ENET_HOST_TO_NET_16 into the wire struct; we keep the frame with
        // host-order semantics in the struct, wire bytes rebuilt on send)
        let seq = cmd.reliable_sequence_number;
        cmd.frame[2..4].copy_from_slice(&seq.to_be_bytes());
        match command_raw & COMMAND_MASK {
            7 => {
                let u = cmd.unreliable_sequence_number.to_be_bytes();
                cmd.frame[4..6].copy_from_slice(&u);
            }
            9 => {
                let g = self.outgoing_unsequenced_group.to_be_bytes();
                cmd.frame[4..6].copy_from_slice(&g);
            }
            _ => {}
        }
        if command_raw & COMMAND_FLAG_ACKNOWLEDGE != 0 {
            self.outgoing_reliable_commands.push(cmd);
        } else {
            self.outgoing_unreliable_commands.push(cmd);
        }
    }

    /// enet_peer_reset_queues + enet_peer_reset field clearing (peer.c).
    pub fn reset(&mut self, host_mtu: u32) {
        self.outgoing_peer_id = MAXIMUM_PEER_ID;
        self.connect_id = 0;
        self.state = crate::PeerState::Disconnected;
        self.incoming_bandwidth = 0;
        self.outgoing_bandwidth = 0;
        self.incoming_data_total = 0;
        self.outgoing_data_total = 0;
        self.last_send_time = 0;
        self.last_receive_time = 0;
        self.next_timeout = 0;
        self.earliest_timeout = 0;
        self.packet_throttle = PEER_DEFAULT_PACKET_THROTTLE;
        self.packet_throttle_limit = PEER_PACKET_THROTTLE_SCALE;
        self.packet_throttle_counter = 0;
        self.packet_throttle_epoch = 0;
        self.packet_throttle_acceleration = PEER_PACKET_THROTTLE_ACCELERATION;
        self.packet_throttle_deceleration = PEER_PACKET_THROTTLE_DECELERATION;
        self.packet_throttle_interval = PEER_PACKET_THROTTLE_INTERVAL;
        self.last_round_trip_time = PEER_DEFAULT_ROUND_TRIP_TIME;
        self.lowest_round_trip_time = PEER_DEFAULT_ROUND_TRIP_TIME;
        self.last_round_trip_time_variance = 0;
        self.highest_round_trip_time_variance = 0;
        self.round_trip_time = PEER_DEFAULT_ROUND_TRIP_TIME;
        self.round_trip_time_variance = 0;
        self.mtu = host_mtu;
        self.reliable_data_in_transit = 0;
        self.outgoing_reliable_sequence_number = 0;
        self.window_size = MAXIMUM_WINDOW_SIZE;
        self.outgoing_unsequenced_group = 0;
        self.event_data = 0;
        self.needs_dispatch = false;
        self.acknowledgements.clear();
        self.sent_reliable_commands.clear();
        self.sent_unreliable_commands.clear();
        self.outgoing_reliable_commands.clear();
        self.outgoing_unreliable_commands.clear();
        self.channels.clear();
        self.channel_count = 0;
    }

    /// enet_peer_reset_queues only (keeps channels/fields, drops queued
    /// commands + acks) — used by handle_disconnect.
    pub fn reset_queues(&mut self) {
        self.needs_dispatch = false;
        self.acknowledgements.clear();
        self.sent_reliable_commands.clear();
        self.sent_unreliable_commands.clear();
        self.outgoing_reliable_commands.clear();
        self.outgoing_unreliable_commands.clear();
    }
}
