//! PackedBits field descriptors — verbatim port of stock util.c/util.h.
//! Descriptor DSL: '0'/'1' literal bits, letters/'_' named fields,
//! '/'-separated second halfword with I (immediate) or X (extended).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PbField {
    pub present: bool,
    pub mask: u32,
    pub shift: i32,
    pub bitlen: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PbType {
    None,
    Rr,
    Srs,
    Rs,
    Si,
    Ri,
}

impl PbType {
    pub fn name(&self) -> &'static str {
        match self {
            PbType::Rr => "RR",
            PbType::Srs => "SRS",
            PbType::Rs => "RS",
            PbType::Si => "SI",
            PbType::Ri => "RI",
            PbType::None => "NONE",
        }
    }
}

pub const PB_FIELD_TABLE_SIZE: usize = 128;

#[derive(Clone)]
pub struct PbDesc {
    pub bit_len: i32,
    pub len: i32,
    pub orig_len: i32,
    pub ptype: PbType,
    pub mask: u32,
    pub masked_val: u32,
    pub field: [PbField; PB_FIELD_TABLE_SIZE],
}

/// JS `parseInt(str, 2)`: parses the leading run of '0'/'1' chars and
/// silently stops at the first non-binary char (util.c:42). The truncation
/// is observable for maskStr when a descriptor carries a char that is
/// neither binary nor a field placeholder (space etc.) — pinned by the
/// "01 10dd" edge fixture.
fn js_parse_binary_prefix(s: &[u8]) -> u32 {
    let mut v: u32 = 0;
    for &c in s {
        if c != b'0' && c != b'1' {
            break;
        }
        v = (v << 1) | (c - b'0') as u32;
    }
    v
}

/// Collapse consecutive duplicates (against the previous ORIGINAL char),
/// then drop '0'/'1' (util.c:11 collapse_and_strip01).
fn collapse_and_strip01(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev: Option<u8> = None;
    for &c in s {
        if prev == Some(c) {
            continue;
        }
        prev = Some(c);
        if c != b'0' && c != b'1' {
            out.push(c);
        }
    }
    out
}

/// Port of pb_make_desc() (stock util.c:71-140), quirks intact:
/// field masks/shifts measured over the first-halfword substring only;
/// len/type from the collapsed+stripped FULL descriptor; mask/maskedVal
/// truncated by the JS prefix parse; chars >= 128 skipped from the field
/// table. shortcut: stock's w1[64] clamp is replicated, but its
/// fieldsFull[128] stack buffer (overflow if the whole descriptor is
/// >= 128 chars — no such descriptor exists in stock) is a Vec here.
pub fn pb_make_desc(s: &str) -> PbDesc {
    let bytes = s.as_bytes();
    let mut desc = PbDesc {
        bit_len: bytes.len() as i32,
        len: 0,
        orig_len: 0,
        ptype: PbType::None,
        mask: 0,
        masked_val: 0,
        field: [PbField::default(); PB_FIELD_TABLE_SIZE],
    };

    // w1 = first-halfword substring: portion before '/', clamped to 63.
    let slash = bytes.iter().position(|&c| c == b'/').unwrap_or(bytes.len());
    let w1len = slash.min(63);
    let w1 = &bytes[..w1len];

    let mut mask_str = [0u8; 64];
    let mut masked_str = [0u8; 64];
    for (i, &c) in w1.iter().enumerate() {
        let is_field = c.is_ascii_alphabetic() || c == b'_';
        mask_str[i] = if c == b'0' || c == b'1' {
            b'1'
        } else if is_field {
            b'0'
        } else {
            c
        };
        masked_str[i] = if is_field { b'0' } else { c };
    }
    desc.mask = js_parse_binary_prefix(&mask_str[..w1len]);
    desc.masked_val = js_parse_binary_prefix(&masked_str[..w1len]);

    let fields_full = collapse_and_strip01(bytes);
    let f_slash = fields_full.iter().position(|&c| c == b'/');
    let has_d = fields_full.contains(&b'd');
    if let Some(sp) = f_slash {
        desc.len = 2;
        desc.ptype = match fields_full.get(sp + 1) {
            Some(b'I') => {
                if has_d {
                    PbType::Si
                } else {
                    PbType::Ri
                }
            }
            Some(b'X') => PbType::Rs,
            _ => PbType::None,
        };
    } else {
        desc.len = 1;
        desc.ptype = if has_d { PbType::Srs } else { PbType::Rr };
    }
    desc.orig_len = desc.len;

    let mut seen = [false; PB_FIELD_TABLE_SIZE];
    for &cb in w1 {
        let c = cb as usize;
        if cb == b'0' || cb == b'1' {
            continue;
        }
        if c >= PB_FIELD_TABLE_SIZE || seen[c] {
            continue;
        }
        seen[c] = true;
        // make_field_desc: every match contributes a mask bit; shift is
        // measured from the RIGHTMOST match.
        let mut mask: u32 = 0;
        let mut last_idx: i32 = -1;
        let mut bitlen: i32 = 0;
        for (i, &w) in w1.iter().enumerate() {
            mask <<= 1;
            if w == cb {
                mask |= 1;
                last_idx = i as i32;
                bitlen += 1;
            }
        }
        let shift = if last_idx == -1 {
            w1len as i32
        } else {
            w1len as i32 - last_idx - 1
        };
        desc.field[c] = PbField {
            present: true,
            mask,
            shift,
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

pub fn pb_fld(f: &PbField, v: u32) -> u32 {
    if !f.present {
        return 0;
    }
    (v << f.shift) & f.mask
}

pub fn pb_set_fld(t: u32, bit_len: i32, f: &PbField, v: u32) -> u32 {
    let full: u32 = if bit_len >= 32 {
        0xFFFF_FFFF
    } else {
        (1u32 << bit_len) - 1
    };
    let tv = t & (full ^ f.mask);
    tv | ((v << f.shift) & f.mask)
}
