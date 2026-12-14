//! enet-rs: port of the enet networking library bundled with VirtualAGC
//! (libenet 1.3.3 fork, `agc-tools-virtualagc/enet`).
//!
//! Stock-C-file → Rust-module mapping lives in `NOTES.md`. Summary:
//!
//! * `packet.c`  → [`crc`] (enet_crc32) and [`packet`] (ENetPacket)
//! * `compress.c` → [`codec`] (adaptive order-2 PPM range coder)
//! * `protocol.h` + framing/checksum in `protocol.c` → [`wire`]
//! * `peer.c` (state, ack queue, RTT/throttle, sent-command bookkeeping) → [`peer`]
//! * `protocol.c` handle_incoming_commands subset + connect addressing table
//!   → [`protocol`]
//! * `unix.c` socket glue → [`transport`] (structural std::net port, no goldens)
//! * `callbacks.c`, `list.c` → std equivalents (documented, no goldens)
//! * `host.c` host lifecycle + `win32.c` → out of scope / document-skip

pub mod codec;
pub mod crc;
pub mod packet;
pub mod peer;
pub mod protocol;
pub mod transport;
pub mod wire;

/// Fork-specific peer states (this fork's enum ordering differs from
/// upstream libenet 1.3.x: DISCONNECTED = 0 here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PeerState {
    Disconnected = 0,
    Connecting = 1,
    AcknowledgingConnect = 2,
    ConnectionPending = 3,
    ConnectionSucceeded = 4,
    Connected = 5,
    DisconnectLater = 6,
    Disconnecting = 7,
    AcknowledgingDisconnect = 8,
    Zombie = 9,
}

impl PeerState {
    pub fn from_u32(v: u32) -> PeerState {
        match v {
            1 => PeerState::Connecting,
            2 => PeerState::AcknowledgingConnect,
            3 => PeerState::ConnectionPending,
            4 => PeerState::ConnectionSucceeded,
            5 => PeerState::Connected,
            6 => PeerState::DisconnectLater,
            7 => PeerState::Disconnecting,
            8 => PeerState::AcknowledgingDisconnect,
            9 => PeerState::Zombie,
            _ => PeerState::Disconnected,
        }
    }
}

/// ENET_TIME_* macros: wraparound-safe comparisons with 86400000 overflow
/// horizon (include/enet/time.h).
pub const TIME_OVERFLOW: u32 = 86_400_000;

pub fn time_less(a: u32, b: u32) -> bool {
    a.wrapping_sub(b) >= TIME_OVERFLOW
}

pub fn time_difference(a: u32, b: u32) -> u32 {
    if a.wrapping_sub(b) >= TIME_OVERFLOW {
        b.wrapping_sub(a)
    } else {
        a.wrapping_sub(b)
    }
}
