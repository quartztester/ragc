//! PackedBits — bit-field descriptor DSL, ported from gpc/util.coffee via
//! stock `yaGPC2/src/util.c`. **Canonical fleet owner of pb**: sibling
//! yashuttle crates (yashuttle-cpuea, yashuttle-iop) hold private copies
//! that may later adopt this one; see NOTES.md.
//!
//! A descriptor like `"00000xxx11100yyy"` is a 16-bit word: '0'/'1' are
//! literal bits, letters/'_' are named fields; two-halfword forms carry
//! `"/I"` (immediate) or `"/X"` (extended) — types PB_TYPE_SI/RI/RS.

pub const PB_FIELD_TABLE_SIZE: usize = 128;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PbType {
    None = 0,
    RR = 1,
    SRS = 2,
    RS = 3,
    SI = 4,
    RI = 5,
}

#[derive(Copy, Clone, Debug)]
pub struct PbField {
    pub present: bool,
    pub mask: u32,
    pub shift: i32,
    pub bitlen: i32,
}

const ABSENT: PbField = PbField { present: false, mask: 0, shift: 0, bitlen: 0 };

#[derive(Clone, Debug)]
pub struct PbDesc {
    pub bit_len: i32,
    pub len: i32,
    /// == len as built; cpu_instr.c resets desc.len from this per decode.
    pub orig_len: i32,
    pub ptype: PbType,
    pub mask: u32,
    pub masked_val: u32,
    pub field: [PbField; PB_FIELD_TABLE_SIZE],
}

impl Default for PbDesc {
    fn default() -> Self {
        PbDesc {
            bit_len: 0, len: 0, orig_len: 0, ptype: PbType::None,
            mask: 0, masked_val: 0, field: [ABSENT; PB_FIELD_TABLE_SIZE],
        }
    }
}

impl PbDesc {
    /// Field by name character ('a'..'z', 'A'..'Z', '_'); absent when the
    /// char is not a descriptor field (matches stock `&d.field[c]` with
    /// `present == false`).
    pub fn field(&self, c: u8) -> PbField {
        if (c as usize) < PB_FIELD_TABLE_SIZE {
            self.field[c as usize]
        } else {
            ABSENT
        }
    }
}

/// JS `parseInt(str, 2)`: consume the leading '0'/'1' run, silently ignore
/// the rest (maskStr/maskedStr keep non-binary chars verbatim when they are
/// neither literals nor field letters — the prefix tolerance is load-
/// bearing, see the util.c comment about uppercase field letters).
fn js_parse_binary_prefix(s: &[u8]) -> u32 {
    let mut v: u32 = 0;
    for &c in s {
        if c == b'0' || c == b'1' {
            v = (v << 1) | (c - b'0') as u32;
        } else {
            break;
        }
    }
    v
}

/// collapse consecutive duplicates (against the previous *original* char,
/// JS `(.)\1+` semantics), then drop every '0'/'1' (chained `.replace`).
fn collapse_and_strip01(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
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

fn make_field_desc(w1: &[u8], fld: u8) -> PbField {
    let w1len = w1.len() as i32;
    let mut mask: u32 = 0;
    let mut last_idx = -1i32;
    let mut bitlen = 0i32;
    for (i, &c) in w1.iter().enumerate() {
        mask <<= 1;
        if c == fld {
            mask |= 1;
            last_idx = i as i32;
            bitlen += 1;
        }
    }
    PbField {
        present: true,
        mask,
        shift: if last_idx == -1 { w1len } else { w1len - last_idx - 1 },
        bitlen,
    }
}

/// Parse a descriptor string (PackedBits#makeDesc). Input is a C string:
/// bytes up to a NUL; '/'-split, 63-byte first-halfword clamp kept.
pub fn pb_make_desc(s: &[u8]) -> PbDesc {
    let s = cstr(s);
    let mut desc = PbDesc::default();
    desc.bit_len = s.len() as i32;

    // w1 = first-halfword substring (before '/', or all of s), stock clamp.
    let w1len_full = match s.iter().position(|&b| b == b'/') {
        Some(p) => p,
        None => s.len(),
    };
    let w1len = if w1len_full >= 64 { 63 } else { w1len_full };
    let w1 = &s[..w1len];

    // mask / maskedVal over w1 only (PackedBits#getMask/getMaskedDescVal).
    let mut mask_str = Vec::with_capacity(w1len);
    let mut masked_str = Vec::with_capacity(w1len);
    for &c in w1 {
        let is_field = c.is_ascii_alphabetic() || c == b'_';
        mask_str.push(if c == b'0' || c == b'1' { b'1' } else if is_field { b'0' } else { c });
        masked_str.push(if is_field { b'0' } else { c });
    }
    desc.mask = js_parse_binary_prefix(&mask_str);
    desc.masked_val = js_parse_binary_prefix(&masked_str);

    // len/type from the collapsed+stripped FULL descriptor.
    let fields_full = collapse_and_strip01(s);
    let slash = fields_full.iter().position(|&b| b == b'/');
    let has_d = fields_full.contains(&b'd');
    if let Some(p) = slash {
        desc.len = 2;
        let after = fields_full.get(p + 1).copied();
        desc.ptype = match after {
            Some(b'I') => if has_d { PbType::SI } else { PbType::RI },
            Some(b'X') => PbType::RS,
            _ => PbType::None,
        };
    } else {
        desc.len = 1;
        desc.ptype = if has_d { PbType::SRS } else { PbType::RR };
    }
    desc.orig_len = desc.len;

    // One PBField per distinct non-0/1 char present in w1.
    let mut seen = [false; PB_FIELD_TABLE_SIZE];
    for &cu in w1 {
        if cu == b'0' || cu == b'1' {
            continue;
        }
        if (cu as usize) >= PB_FIELD_TABLE_SIZE || seen[cu as usize] {
            continue;
        }
        seen[cu as usize] = true;
        desc.field[cu as usize] = make_field_desc(w1, cu);
    }
    desc
}

/// `(data & field.mask) >>> field.shift`
pub fn pb_get_field(data: u32, f: &PbField) -> u32 {
    if !f.present {
        return 0;
    }
    (data & f.mask) >> f.shift
}

/// `(v << f.shift) & f.mask`
pub fn pb_fld(f: &PbField, v: u32) -> u32 {
    if !f.present {
        return 0;
    }
    (v << f.shift) & f.mask
}

/// Clear field f's bits in `t` within a `bit_len`-wide value, then OR in
/// `v` shifted/masked into place.
pub fn pb_set_fld(t: u32, bit_len: i32, f: &PbField, v: u32) -> u32 {
    let full: u32 = if bit_len >= 32 { 0xFFFF_FFFF } else { (1u32 << bit_len) - 1 };
    let tv = t & (full ^ f.mask);
    tv | ((v << f.shift) & f.mask)
}

fn cstr(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(i) => &s[..i],
        None => s,
    }
}
