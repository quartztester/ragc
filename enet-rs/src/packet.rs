//! Port of `packet.c` ENetPacket management (create/resize/destroy).
//!
//! Stock uses refcounting + NO_ALLOCATE aliasing; here ownership is the
//! `Vec<u8>` itself. `reference_count` is retained because the protocol
//! layer bookkeeping (`reliableDataInTransit` release in
//! `enet_protocol_remove_sent_reliable_command`) observes it.

pub const PACKET_FLAG_RELIABLE: u32 = 1 << 0;
pub const PACKET_FLAG_UNRELIABLE_FRAGMENT: u32 = 1 << 1;
pub const PACKET_FLAG_SENT: u32 = 1 << 3;

#[derive(Debug, Clone)]
pub struct Packet {
    pub data: Vec<u8>,
    pub flags: u32,
    pub reference_count: u32,
}

impl Packet {
    /// enet_packet_create (always copies; NO_ALLOCATE has no Rust analog)
    pub fn create(data: &[u8], flags: u32) -> Packet {
        Packet { data: data.to_vec(), flags, reference_count: 0 }
    }

    /// enet_packet_resize: shrink or grow-copy
    pub fn resize(&mut self, data_length: usize) {
        if data_length <= self.data.len() {
            self.data.truncate(data_length);
        } else {
            self.data.resize(data_length, 0);
        }
    }
}
