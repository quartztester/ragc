//! PackedBits field descriptors — private in-crate port of the subset of
//! stock util.c this tier needs (PSW field masks). The sibling decode tier
//! owns the instruction-pattern half of util.c; nothing here exposes it.

#[derive(Clone, Copy)]
pub struct PbField {
    pub present: bool,
    pub mask: u32,
    pub shift: u32,
    #[allow(dead_code)]
    pub bitlen: i32,
}

impl Default for PbField {
    fn default() -> Self {
        PbField { present: false, mask: 0, shift: 0, bitlen: 0 }
    }
}

#[derive(Clone)]
pub struct PbDesc {
    pub field: [PbField; 128],
}

/// Port of pb_make_desc()'s per-field half (stock util.c:50-137): for every
/// character in the first-halfword substring except '0'/'1', mask accumulates
/// one bit per position (MSB first), shift is measured from the rightmost
/// match (w1len - lastIdx - 1).
pub fn pb_make_desc(s: &str) -> PbDesc {
    let w1: Vec<u8> = s.bytes().take_while(|&c| c != b'/').collect();
    let mut desc = PbDesc { field: [PbField::default(); 128] };
    for &ci in &w1 {
        let c = ci as usize;
        if c == b'0' as usize || c == b'1' as usize || desc.field[c].present {
            continue;
        }
        let mut mask: u32 = 0;
        let mut last_idx = -1i32;
        let mut bitlen = 0i32;
        for (i, &w) in w1.iter().enumerate() {
            mask <<= 1;
            if w == ci {
                mask |= 1;
                last_idx = i as i32;
                bitlen += 1;
            }
        }
        let shift = if last_idx == -1 { w1.len() as i32 } else { w1.len() as i32 - last_idx - 1 };
        desc.field[c] = PbField {
            present: true,
            mask,
            shift: shift as u32,
            bitlen,
        };
    }
    desc
}

pub fn pb_get_field(data: u32, f: &PbField) -> u32 {
    if !f.present {
        return 0;
    }
    (data & f.mask) >> f.shift
}

pub fn pb_set_fld(t: u32, bit_len: u32, f: &PbField, v: u32) -> u32 {
    let full = if bit_len >= 32 { 0xFFFF_FFFFu32 } else { (1u32 << bit_len) - 1 };
    let tv = t & (full ^ f.mask);
    tv | ((v << f.shift) & f.mask)
}
