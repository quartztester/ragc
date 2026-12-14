//! PackedBits descriptor builder — port of util.c pb_make_desc()/pb_get_field()/
//! pb_set_fld(), merged with iop_msc_instr.c's msc_parse_desc(). For every IOP
//! descriptor string the two algorithms compute identical mask/maskedVal/fields
//! (documented in each file's header), so one builder serves both tables.
//! shortcut: '_' wildcards are not recorded as fields (MSC omits them, BCE's
//! '_' field is never read) — replicate pb_make_desc fully only if a CPU-style
//! descriptor is ever ported.

#[derive(Clone, Copy, Default)]
pub struct PBField {
    pub present: bool,
    pub mask: u32,
    pub shift: u32,
    pub bitlen: u32,
}

#[derive(Clone)]
pub struct PBDesc {
    pub mask: u32,
    pub masked_val: u32,
    pub bit_len: usize,
    pub field: [PBField; 128],
}

pub fn make_desc(s: &str) -> PBDesc {
    let b = s.as_bytes();
    let len = b.len();
    let mut d = PBDesc { mask: 0, masked_val: 0, bit_len: len, field: [PBField::default(); 128] };
    for &ch in b {
        d.mask = d.mask.wrapping_mul(2) + if ch == b'0' || ch == b'1' { 1 } else { 0 };
        d.masked_val = d.masked_val.wrapping_mul(2) + if ch == b'1' { 1 } else { 0 };
    }
    for c in 0u8..128 {
        let c = c as char;
        if c == '0' || c == '1' || c == '_' || !s.contains(c) {
            continue;
        }
        let last = b.iter().rposition(|&x| x == c as u8).unwrap();
        let shift = (len - 1 - last) as u32;
        let mut mask = 0u32;
        let mut bits = 0u32;
        for (j, &x) in b.iter().enumerate() {
            if x == c as u8 {
                mask |= 1u32 << (len - 1 - j);
                bits += 1;
            }
        }
        d.field[c as usize] = PBField { present: true, mask, shift, bitlen: bits };
    }
    d
}

pub fn get_field(data: u32, f: &PBField) -> u32 {
    if !f.present {
        0
    } else {
        (data & f.mask) >> f.shift
    }
}

pub fn set_fld(t: u32, bit_len: u32, f: &PBField, v: u32) -> u32 {
    let full = if bit_len >= 32 { 0xFFFF_FFFF } else { (1u32 << bit_len) - 1 };
    (t & (full ^ f.mask)) | ((v << f.shift) & f.mask)
}
