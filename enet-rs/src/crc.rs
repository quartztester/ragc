//! Port of `enet_crc32` (stock packet.c 93-155).
//!
//! The stock table build (reflect → MSB-first poly 0x04c11db7 → reflect)
//! produces the standard CRC-32 table; the update loop is the usual
//! LSB-first form. The returned value is `ENET_HOST_TO_NET_32(!crc)`, i.e.
//! the four wire bytes are `(!crc).to_be_bytes()`.

fn reflect(val: u32, bits: u32) -> u32 {
    let mut result = 0u32;
    let mut val = val;
    for bit in 0..bits {
        if val & 1 != 0 {
            result |= 1 << (bits - 1 - bit);
        }
        val >>= 1;
    }
    result
}

fn build_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for byte in 0..256u32 {
        let mut crc = reflect(byte, 8) << 24;
        for _ in 0..8 {
            if crc & 0x8000_0000 != 0 {
                crc = (crc << 1) ^ 0x04c1_1db7;
            } else {
                crc <<= 1;
            }
        }
        table[byte as usize] = reflect(crc, 32);
    }
    table
}

fn table() -> &'static [u32; 256] {
    use std::sync::OnceLock;
    static T: OnceLock<[u32; 256]> = OnceLock::new();
    T.get_or_init(build_table)
}

/// enet_crc32 over one or more buffers, returning the wire-order 4 bytes.
pub fn checksum(buffers: &[&[u8]]) -> [u8; 4] {
    let t = table();
    let mut crc: u32 = 0xFFFF_FFFF;
    for buf in buffers {
        for &b in buf.iter() {
            crc = (crc >> 8) ^ t[((crc & 0xFF) as u8 ^ b) as usize];
        }
    }
    (!crc).to_be_bytes()
}
