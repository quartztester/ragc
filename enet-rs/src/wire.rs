//! Wire format: packet header, the 13 protocol commands, framing sizes and
//! the sender-side packet builder.
//!
//! Layout source: `include/enet/protocol.h` (packed structs, big-endian
//! fields) plus the framing/checksum logic of
//! `enet_protocol_send_outgoing_commands` (protocol.c 1525-1683) and
//! `enet_protocol_handle_incoming_commands` (protocol.c 940-1145).
//!
//! Stock quirk kept verbatim: `commandSizes[12] ==
//! sizeof(ENetProtocolSendFragment)`; this fork has no distinct
//! `ENetProtocolSendUnreliableFragment` struct at all.

/// ENET_PROTOCOL_MINIMUM_MTU
pub const MINIMUM_MTU: u32 = 576;
/// ENET_PROTOCOL_MAXIMUM_MTU
pub const MAXIMUM_MTU: u32 = 4096;
pub const MAXIMUM_PACKET_COMMANDS: usize = 32;
pub const MINIMUM_WINDOW_SIZE: u32 = 4096;
pub const MAXIMUM_WINDOW_SIZE: u32 = 32768;
pub const MINIMUM_CHANNEL_COUNT: usize = 1;
pub const MAXIMUM_CHANNEL_COUNT: usize = 255;
pub const MAXIMUM_PEER_ID: u16 = 0xFFF;

pub const COMMAND_FLAG_ACKNOWLEDGE: u8 = 1 << 7;
pub const COMMAND_FLAG_UNSEQUENCED: u8 = 1 << 6;
pub const COMMAND_MASK: u8 = 0x0F;

pub const HEADER_FLAG_COMPRESSED: u16 = 1 << 14;
pub const HEADER_FLAG_SENT_TIME: u16 = 1 << 15;
pub const HEADER_FLAG_MASK: u16 = HEADER_FLAG_COMPRESSED | HEADER_FLAG_SENT_TIME;
pub const HEADER_SESSION_MASK: u16 = 3 << 12;
pub const HEADER_SESSION_SHIFT: u32 = 12;

/// peer.c throttle/reliable-window constants exercised by the ported subset
pub const PEER_PACKET_THROTTLE_SCALE: u32 = 32;
pub const PEER_PACKET_THROTTLE_ACCELERATION: u32 = 2;
pub const PEER_PACKET_THROTTLE_DECELERATION: u32 = 2;
pub const PEER_PACKET_THROTTLE_INTERVAL: u32 = 5000;
pub const PEER_DEFAULT_ROUND_TRIP_TIME: u32 = 500;
pub const PEER_DEFAULT_PACKET_THROTTLE: u32 = 32;
pub const PEER_RELIABLE_WINDOWS: u16 = 16;
pub const PEER_RELIABLE_WINDOW_SIZE: u16 = 0x1000;
pub const PEER_FREE_RELIABLE_WINDOWS: u16 = 8;

/// commandSizes[] (protocol.c 12-26). Index = command & 0x0F.
pub const COMMAND_SIZES: [u16; 13] = [
    0,  8,  // acknowledge
    48, // connect
    44, // verify connect
    8,  // disconnect
    4,  // ping
    6,  // send reliable
    8,  // send unreliable
    24, // send fragment
    8,  // send unsequenced
    12, // bandwidth limit
    16, // throttle configure
    24, // send unreliable fragment (== SendFragment size, stock quirk)
];

/// enet_protocol_command_size(commandNumber)
pub fn command_size(command_number: u8) -> u16 {
    let n = (command_number & COMMAND_MASK) as usize;
    if n >= COMMAND_SIZES.len() {
        0
    } else {
        COMMAND_SIZES[n]
    }
}

/// Command header fields common to every command (wire bytes 0..4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandHeader {
    /// raw command byte incl. ACK/UNSEQUENCED flags
    pub command: u8,
    pub channel_id: u8,
    /// host-order; wire field is big-endian
    pub reliable_sequence_number: u16,
}

/// A decoded protocol command. Numeric fields are host order; encode/decode
/// handles the big-endian conversion. Send* commands carry their variable
/// payload separately ([`Framed::payload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Acknowledge { received_reliable_sequence_number: u16, received_sent_time: u16 },
    Connect(ConnectFields),
    VerifyConnect(VerifyConnectFields),
    Disconnect { data: u32 },
    Ping,
    SendReliable { data_length: u16 },
    SendUnreliable { unreliable_sequence_number: u16, data_length: u16 },
    SendFragment(SendFragmentFields),
    SendUnsequenced { unsequenced_group: u16, data_length: u16 },
    BandwidthLimit { incoming_bandwidth: u32, outgoing_bandwidth: u32 },
    ThrottleConfigure { interval: u32, acceleration: u32, deceleration: u32 },
    /// command number 12 — same layout as SendFragment in this fork
    SendUnreliableFragment(SendFragmentFields),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectFields {
    pub outgoing_peer_id: u16,
    pub incoming_session_id: u8,
    pub outgoing_session_id: u8,
    pub mtu: u32,
    pub window_size: u32,
    pub channel_count: u32,
    pub incoming_bandwidth: u32,
    pub outgoing_bandwidth: u32,
    pub packet_throttle_interval: u32,
    pub packet_throttle_acceleration: u32,
    pub packet_throttle_deceleration: u32,
    /// raw wire bytes (stock does NOT byte-swap connectID)
    pub connect_id_raw: [u8; 4],
    pub data: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyConnectFields {
    pub outgoing_peer_id: u16,
    pub incoming_session_id: u8,
    pub outgoing_session_id: u8,
    pub mtu: u32,
    pub window_size: u32,
    pub channel_count: u32,
    pub incoming_bandwidth: u32,
    pub outgoing_bandwidth: u32,
    pub packet_throttle_interval: u32,
    pub packet_throttle_acceleration: u32,
    pub packet_throttle_deceleration: u32,
    pub connect_id_raw: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendFragmentFields {
    pub start_sequence_number: u16,
    pub data_length: u16,
    pub fragment_count: u32,
    pub fragment_number: u32,
    pub total_length: u32,
    pub fragment_offset: u32,
}

impl Command {
    pub fn number(&self) -> u8 {
        match self {
            Command::Acknowledge { .. } => 1,
            Command::Connect(_) => 2,
            Command::VerifyConnect(_) => 3,
            Command::Disconnect { .. } => 4,
            Command::Ping => 5,
            Command::SendReliable { .. } => 6,
            Command::SendUnreliable { .. } => 7,
            Command::SendFragment(_) => 8,
            Command::SendUnsequenced { .. } => 9,
            Command::BandwidthLimit { .. } => 10,
            Command::ThrottleConfigure { .. } => 11,
            Command::SendUnreliableFragment(_) => 12,
        }
    }

    /// Fixed framed size on the wire (COMMAND_SIZES entry; SendReliable etc.
    /// add payload bytes after the frame).
    pub fn frame_size(&self) -> u16 {
        command_size(self.number())
    }

    /// Encode the fixed frame (header + fixed fields). Big-endian fields,
    /// exactly the stock packed struct layout.
    pub fn encode_frame(&self, header: &CommandHeader) -> Vec<u8> {
        let mut b: Vec<u8> = Vec::with_capacity(48);
        b.push(header.command);
        b.push(header.channel_id);
        b.extend_from_slice(&header.reliable_sequence_number.to_be_bytes());
        match self {
            Command::Acknowledge { received_reliable_sequence_number, received_sent_time } => {
                b.extend_from_slice(&received_reliable_sequence_number.to_be_bytes());
                b.extend_from_slice(&received_sent_time.to_be_bytes());
            }
            Command::Connect(c) => {
                b.extend_from_slice(&c.outgoing_peer_id.to_be_bytes());
                b.push(c.incoming_session_id);
                b.push(c.outgoing_session_id);
                be32(&mut b, c.mtu);
                be32(&mut b, c.window_size);
                be32(&mut b, c.channel_count);
                be32(&mut b, c.incoming_bandwidth);
                be32(&mut b, c.outgoing_bandwidth);
                be32(&mut b, c.packet_throttle_interval);
                be32(&mut b, c.packet_throttle_acceleration);
                be32(&mut b, c.packet_throttle_deceleration);
                b.extend_from_slice(&c.connect_id_raw);
                be32(&mut b, c.data);
            }
            Command::VerifyConnect(c) => {
                b.extend_from_slice(&c.outgoing_peer_id.to_be_bytes());
                b.push(c.incoming_session_id);
                b.push(c.outgoing_session_id);
                be32(&mut b, c.mtu);
                be32(&mut b, c.window_size);
                be32(&mut b, c.channel_count);
                be32(&mut b, c.incoming_bandwidth);
                be32(&mut b, c.outgoing_bandwidth);
                be32(&mut b, c.packet_throttle_interval);
                be32(&mut b, c.packet_throttle_acceleration);
                be32(&mut b, c.packet_throttle_deceleration);
                b.extend_from_slice(&c.connect_id_raw);
            }
            Command::Disconnect { data } => be32(&mut b, *data),
            Command::Ping => {}
            Command::SendReliable { data_length } => {
                b.extend_from_slice(&data_length.to_be_bytes());
            }
            Command::SendUnreliable { unreliable_sequence_number, data_length } => {
                b.extend_from_slice(&unreliable_sequence_number.to_be_bytes());
                b.extend_from_slice(&data_length.to_be_bytes());
            }
            Command::SendFragment(f) | Command::SendUnreliableFragment(f) => {
                b.extend_from_slice(&f.start_sequence_number.to_be_bytes());
                b.extend_from_slice(&f.data_length.to_be_bytes());
                be32(&mut b, f.fragment_count);
                be32(&mut b, f.fragment_number);
                be32(&mut b, f.total_length);
                be32(&mut b, f.fragment_offset);
            }
            Command::SendUnsequenced { unsequenced_group, data_length } => {
                b.extend_from_slice(&unsequenced_group.to_be_bytes());
                b.extend_from_slice(&data_length.to_be_bytes());
            }
            Command::BandwidthLimit { incoming_bandwidth, outgoing_bandwidth } => {
                be32(&mut b, *incoming_bandwidth);
                be32(&mut b, *outgoing_bandwidth);
            }
            Command::ThrottleConfigure { interval, acceleration, deceleration } => {
                be32(&mut b, *interval);
                be32(&mut b, *acceleration);
                be32(&mut b, *deceleration);
            }
        }
        b
    }

    /// Decode from a frame buffer that is at least frame_size bytes long.
    /// `header.command`'s flag bits are preserved. Returns None when the
    /// command number is unknown (>= 13) or the buffer is short.
    pub fn decode(header_byte: u8, channel_id: u8, seq: u16, f: &[u8]) -> Option<Command> {
        let n = header_byte & COMMAND_MASK;
        let need = command_size(n) as usize - 4;
        if n == 0 || n as usize >= COMMAND_SIZES.len() || f.len() < need {
            return None;
        }
        let g32 = |o: usize| u32::from_be_bytes(f[o..o + 4].try_into().unwrap());
        let g16 = |o: usize| u16::from_be_bytes(f[o..o + 2].try_into().unwrap());
        Some(match n {
            1 => Command::Acknowledge {
                received_reliable_sequence_number: g16(0),
                received_sent_time: g16(2),
            },
            2 => Command::Connect(ConnectFields {
                outgoing_peer_id: g16(0),
                incoming_session_id: f[2],
                outgoing_session_id: f[3],
                mtu: g32(4),
                window_size: g32(8),
                channel_count: g32(12),
                incoming_bandwidth: g32(16),
                outgoing_bandwidth: g32(20),
                packet_throttle_interval: g32(24),
                packet_throttle_acceleration: g32(28),
                packet_throttle_deceleration: g32(32),
                connect_id_raw: f[36..40].try_into().unwrap(),
                data: g32(40),
            }),
            3 => Command::VerifyConnect(VerifyConnectFields {
                outgoing_peer_id: g16(0),
                incoming_session_id: f[2],
                outgoing_session_id: f[3],
                mtu: g32(4),
                window_size: g32(8),
                channel_count: g32(12),
                incoming_bandwidth: g32(16),
                outgoing_bandwidth: g32(20),
                packet_throttle_interval: g32(24),
                packet_throttle_acceleration: g32(28),
                packet_throttle_deceleration: g32(32),
                connect_id_raw: f[36..40].try_into().unwrap(),
            }),
            4 => Command::Disconnect { data: g32(0) },
            5 => Command::Ping,
            6 => Command::SendReliable { data_length: g16(0) },
            7 => Command::SendUnreliable {
                unreliable_sequence_number: g16(0),
                data_length: g16(2),
            },
            8 => Command::SendFragment(SendFragmentFields {
                start_sequence_number: g16(0),
                data_length: g16(2),
                fragment_count: g32(4),
                fragment_number: g32(8),
                total_length: g32(12),
                fragment_offset: g32(16),
            }),
            9 => Command::SendUnsequenced {
                unsequenced_group: g16(0),
                data_length: g16(2),
            },
            10 => Command::BandwidthLimit {
                incoming_bandwidth: g32(0),
                outgoing_bandwidth: g32(4),
            },
            11 => Command::ThrottleConfigure {
                interval: g32(0),
                acceleration: g32(4),
                deceleration: g32(8),
            },
            12 => Command::SendUnreliableFragment(SendFragmentFields {
                start_sequence_number: g16(0),
                data_length: g16(2),
                fragment_count: g32(4),
                fragment_number: g32(8),
                total_length: g32(12),
                fragment_offset: g32(16),
            }),
            _ => return None,
        })
    }
}

fn be32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_be_bytes());
}

impl ConnectFields {
    pub fn encode_frame(&self, h: &CommandHeader) -> Vec<u8> {
        Command::Connect(*self).encode_frame(h)
    }
}

impl VerifyConnectFields {
    pub fn encode_frame(&self, h: &CommandHeader) -> Vec<u8> {
        Command::VerifyConnect(*self).encode_frame(h)
    }
}

impl SendFragmentFields {
    pub fn encode_frame(&self, h: &CommandHeader) -> Vec<u8> {
        Command::SendFragment(*self).encode_frame(h)
    }
}

/// A command frame plus its variable-length payload (Send* commands).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Framed {
    pub header: CommandHeader,
    pub command: Command,
    pub payload: Vec<u8>,
}

/// Sender-side framing per `enet_protocol_send_outgoing_commands`:
///
/// wire = [u16 peerID|session|flags] (+ u16 sentTime BE if SENT_TIME)
///        (+ u4 checksum) + command frames or compressed payload.
///
/// The checksum seed (peer connectID) is stored in the slot as RAW
/// HOST-ORDER bytes while the CRC runs, then the CRC replaces it. The CRC
/// always covers the UNCOMPRESSED command frames (checksum precedes
/// compression in the stock send path).
#[derive(Debug, Clone)]
pub struct PacketBuilder {
    /// full 16-bit header word incl. session/flag bits (as on the wire)
    pub peer_field: u16,
    pub sent_time: Option<u16>,
    /// Some(seed) enables the 4-byte checksum slot
    pub checksum_seed: Option<u32>,
}

impl PacketBuilder {
    pub fn new(peer_field: u16) -> Self {
        PacketBuilder { peer_field, sent_time: None, checksum_seed: None }
    }

    /// Build the wire packet. `frames` = concatenated plaintext command
    /// frames; `compressed_payload` = Some(bytes) to carry compressed data
    /// instead of `frames` on the wire (checksum still covers `frames`).
    pub fn build(&self, frames: &[u8], compressed_payload: Option<&[u8]>) -> Vec<u8> {
        let mut hd: Vec<u8> = Vec::with_capacity(8);
        hd.extend_from_slice(&self.peer_field.to_be_bytes());
        let mut with_csum = false;
        if self.peer_field & HEADER_FLAG_SENT_TIME != 0 {
            hd.extend_from_slice(&self.sent_time.unwrap_or(0).to_be_bytes());
        }
        if let Some(seed) = self.checksum_seed {
            with_csum = true;
            let slot = hd.len();
            // raw host-order seed while the CRC runs (stock memcpy semantics)
            hd.extend_from_slice(&seed.to_ne_bytes());
            let crc = crate::crc::checksum(&[&hd, frames]);
            hd[slot..slot + 4].copy_from_slice(&crc);
        }
        let mut out = hd;
        match compressed_payload {
            Some(p) => out.extend_from_slice(p),
            None => out.extend_from_slice(frames),
        }
        let _ = with_csum;
        out
    }
}

/// Parse the packet header. Returns (peer_id_field, header_size without
/// checksum). Follows handle_incoming_commands: SENT_TIME decides whether
/// the sentTime u16 is present.
pub fn parse_header(packet: &[u8], with_checksum: bool) -> Option<(u16, usize)> {
    if packet.len() < 2 {
        return None;
    }
    let field = u16::from_be_bytes(packet[0..2].try_into().unwrap());
    let mut header_size = if field & HEADER_FLAG_SENT_TIME != 0 { 4 } else { 2 };
    if packet.len() < header_size {
        return None;
    }
    if with_checksum {
        header_size += 4;
        if packet.len() < header_size {
            return None;
        }
    }
    Some((field, header_size))
}
