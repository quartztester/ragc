//! yashuttle-decode — std-only Rust port of the yaGPC2 (yaShuttle) CPU
//! instruction decode table: the 135-opcode OPS patterns, the PackedBits
//! descriptor engine (`pb_make_desc`/`pb_get_field`, ported privately from
//! the sibling `util.c` — the minimal logic this tier calls), the generated
//! 65536-entry hw1 -> descriptor table (`DECODE_IX`), and `decode()`/
//! `decodef()` (`instr_decode`).
//!
//! Verified against the stock C oracle by full 65536-entry golden diffs
//! (see NOTES.md); `execInstr`/timing/`instr_to_str` are out of this tier.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/ops_table.rs"));

/// busword.h: sync type riding the top bit of a received bus word.
pub const YAGPC_BUSWORD_CMD_SYNC: u32 = 0x8000_0000;

/// Field-bag capacity (instr.h DINSTR_FIELD_TABLE_SIZE / util.h PB_FIELD_TABLE_SIZE).
pub const FIELD_TABLE_SIZE: usize = 128;

// PBDesc type enum, in stock order (util.h).
const PB_TYPE_NONE: i32 = 0;
const PB_TYPE_RR: i32 = 1;
const PB_TYPE_SRS: i32 = 2;
const PB_TYPE_RS: i32 = 3;
const PB_TYPE_SI: i32 = 4;
const PB_TYPE_RI: i32 = 5;

const OPTYPE_SHFT: i32 = 4;
const DECODE_NONE: u8 = 0xff;

#[derive(Clone, Copy, Default)]
struct PbField {
    present: bool,
    mask: u32,
    shift: i32,
    #[allow(dead_code)] // built verbatim; decode reads mask/shift only
    bitlen: i32,
}

#[derive(Clone)]
struct PbDesc {
    #[allow(dead_code)] // stock pb.bitLen unused by decodef
    bit_len: i32,
    len: i32,
    ptype: i32,
    mask: u32,
    masked_val: u32,
    field: [PbField; FIELD_TABLE_SIZE],
}

/// util.c `collapse_and_strip01` + `hasD` + slash-marker rules, verbatim.
fn pb_make_desc(s: &str) -> PbDesc {
    let b = s.as_bytes();
    let w1len = b.iter().position(|&c| c == b'/').unwrap_or(b.len()).min(63);
    let w1 = &b[..w1len];

    // mask/maskedVal over w1, JS parseInt(_,2) prefix semantics: stop at the
    // first non-binary result char (no stock pattern hits that; kept verbatim).
    let mut mask: u32 = 0;
    let mut masked_val: u32 = 0;
    for &c in w1 {
        let is_field = c.is_ascii_alphabetic() || c == b'_';
        let (mb, vb) = match c {
            b'0' | b'1' => (1u32, (c - b'0') as u32),
            _ if is_field => (0u32, 0u32),
            _ => break, // js_parse_binary_prefix truncates here
        };
        mask = mask << 1 | mb;
        masked_val = masked_val << 1 | vb;
    }

    // len/type from the collapsed+stripped FULL descriptor.
    let mut collapsed: Vec<u8> = Vec::with_capacity(b.len());
    let mut prev: Option<u8> = None;
    for &c in b {
        if prev == Some(c) {
            continue; // prev tracks the ORIGINAL previous char
        }
        prev = Some(c);
        if c != b'0' && c != b'1' {
            collapsed.push(c);
        }
    }
    let slash_ix = collapsed.iter().position(|&c| c == b'/');
    let has_d = collapsed.contains(&b'd');
    let (len, ptype) = match slash_ix {
        Some(i) => (
            2,
            match collapsed.get(i + 1) {
                Some(b'I') => {
                    if has_d {
                        PB_TYPE_SI
                    } else {
                        PB_TYPE_RI
                    }
                }
                Some(b'X') => PB_TYPE_RS,
                _ => PB_TYPE_NONE,
            },
        ),
        None => (1, if has_d { PB_TYPE_SRS } else { PB_TYPE_RR }),
    };

    let mut field = [PbField::default(); FIELD_TABLE_SIZE];
    let mut seen = [false; FIELD_TABLE_SIZE];
    for &c in w1 {
        if c == b'0' || c == b'1' || c as usize >= FIELD_TABLE_SIZE || seen[c as usize] {
            continue;
        }
        seen[c as usize] = true;
        let mut m: u32 = 0;
        let mut last_ix = -1i32;
        let mut bitlen = 0i32;
        for (i, &w) in w1.iter().enumerate() {
            m <<= 1;
            if w == c {
                m |= 1;
                last_ix = i as i32;
                bitlen += 1;
            }
        }
        field[c as usize] = PbField {
            present: true,
            mask: m,
            shift: if last_ix == -1 {
                w1len as i32
            } else {
                w1len as i32 - last_ix - 1
            },
            bitlen,
        };
    }

    PbDesc { bit_len: s.len() as i32, len, ptype, mask, masked_val, field }
}

#[derive(Clone)]
struct Desc {
    nm: &'static str,
    pb: PbDesc,
    addr_width: i32,
    index_width: i32,
    op_type: i32,
    field_ix: Vec<u8>,
    is_lfxi: bool,
    is_ial: bool,
}

pub struct DInstr {
    pub nm: &'static str,
    pub field: [u32; FIELD_TABLE_SIZE],
    pub present: [bool; FIELD_TABLE_SIZE],
    pub extended: bool,
    pub has_ia: bool,
    pub ia: u32,
    pub has_ii: bool,
    pub ii: u32,
    pub nia_incr: i32,
    pub addr_width: i32,
    pub index_width: i32,
    pub op_type: i32,
    pub ptype: i32,
    pub hw1: u32,
    pub hw2: u32,
}

impl DInstr {
    pub fn df_has(&self, c: char) -> bool {
        self.present[c as usize]
    }
    pub fn df_get(&self, c: char) -> u32 {
        self.field[c as usize]
    }
    fn df_set(&mut self, c: char, v: u32) {
        self.field[c as usize] = v;
        self.present[c as usize] = true;
    }
}

struct Engine {
    sorted: Vec<Desc>,
    ix: Vec<u8>, // DECODE_IX: hw1 -> index into sorted, 0xff = none
}

fn build_engine() -> Engine {
    let mut descs: Vec<Desc> = OPS
        .iter()
        .map(|(nm, pattern, addr_width, op_type)| {
            let pb = pb_make_desc(pattern);
            let field_ix = (0..FIELD_TABLE_SIZE)
                .filter(|&c| pb.field[c].present)
                .map(|c| c as u8)
                .collect();
            // POO 14.1 "no automatic index alignment": LM/STM/LPS take the
            // index as a plain halfword count.  ISPB is the fourth exemption
            // but is halfword-addressed already, so it needs no entry — this
            // exact list, in this exact form, is a pinned stock quirk.
            let index_width = if matches!(*nm, "LM" | "STM" | "LPS") {
                1
            } else {
                *addr_width
            };
            Desc {
                nm,
                pb,
                addr_width: *addr_width,
                index_width,
                op_type: *op_type,
                field_ix,
                is_lfxi: *nm == "LFXI",
                is_ial: *nm == "IAL",
            }
        })
        .collect();
    // cmp_mask_desc: most fixed bits first, ties on mask value.  Ties are
    // always same-mask groups whose maskedVals differ, so no hw1 can match
    // two of them and the tie order cannot affect decode (stock qsort is
    // likewise arbitrary there) — the goldens therefore key on nm, not ix.
    descs.sort_by(|a, b| {
        b.pb.mask.count_ones()
            .cmp(&a.pb.mask.count_ones())
            .then(b.pb.mask.cmp(&a.pb.mask))
    });
    let mut ix = vec![DECODE_NONE; 65536];
    for hw in 0..65536u32 {
        if let Some(i) = descs.iter().position(|d| (hw & d.pb.mask) == d.pb.masked_val) {
            ix[hw as usize] = i as u8; // 135 opcodes: sentinel 0xff is safely out of range
        }
    }
    Engine { sorted: descs, ix }
}

fn engine() -> &'static Engine {
    use std::sync::OnceLock;
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(build_engine)
}

/// Number of opcodes in the table.
pub fn opcode_count() -> usize {
    OPS.len()
}

/// cpu_instr.c `instr_decode()`: descriptor match on hw1 only (hw2 is
/// field extraction, never selection), then `decodef()` field extraction.
pub fn instr_decode(hw1: u32, hw2: u32) -> Option<DInstr> {
    let e = engine();
    let sel = e.ix[(hw1 & 0xffff) as usize];
    if sel == DECODE_NONE {
        return None;
    }
    let desc = &e.sorted[sel as usize];
    let mut v = DInstr {
        nm: desc.nm,
        field: [0; FIELD_TABLE_SIZE],
        present: [false; FIELD_TABLE_SIZE],
        extended: false,
        has_ia: false,
        ia: 0,
        has_ii: false,
        ii: 0,
        nia_incr: 0,
        addr_width: 0,
        index_width: 0,
        op_type: 0,
        ptype: desc.pb.ptype,
        hw1,
        hw2,
    };
    for &c in &desc.field_ix {
        let f = desc.pb.field[c as usize];
        v.df_set(c as char, (hw1 & f.mask) >> f.shift); // pb_get_field
    }
    v.nia_incr = desc.pb.len;
    v.addr_width = desc.addr_width;
    v.index_width = desc.index_width;
    v.op_type = desc.op_type;

    if desc.pb.ptype == PB_TYPE_RI || desc.pb.ptype == PB_TYPE_SI {
        v.df_set('I', hw2);
    }
    if desc.is_lfxi {
        v.df_set('y', v.df_get('y').wrapping_sub(2));
    }
    if desc.pb.ptype == PB_TYPE_RS {
        if v.df_has('d') {
            v.df_set('d', (((hw1 >> 2) & 0x3f).wrapping_sub(2)) as u32);
        } else {
            v.nia_incr = 2;
            v.extended = true;
            if v.df_get('a') == 0 {
                v.df_set('d', hw2);
            } else {
                v.df_set('i', hw2 >> 13);
                v.has_ia = true;
                v.ia = (hw2 >> 12) & 1;
                v.has_ii = true;
                v.ii = (hw2 >> 11) & 1;
                v.df_set('d', hw2 & 0x7ff);
            }
        }
    }
    if desc.pb.ptype == PB_TYPE_SRS && desc.op_type != OPTYPE_SHFT {
        let dval = v.df_get('d');
        if dval == 0x3c || (desc.is_ial && dval == 0x3e) {
            v.extended = true;
            v.df_set('d', hw2);
            v.nia_incr = 2;
        } else if dval == 0x3d || (desc.is_ial && dval == 0x3f) {
            v.extended = true;
            v.df_set('i', hw2 >> 13);
            v.has_ia = true;
            v.ia = (hw2 >> 12) & 1;
            v.has_ii = true;
            v.ii = (hw2 >> 11) & 1;
            v.df_set('d', hw2 & 0x7ff);
            v.nia_incr = 2;
        }
    }
    v.addr_width = desc.addr_width;
    v.index_width = desc.index_width;
    v.op_type = desc.op_type;
    Some(v)
}

/// strfmt.c `as_hex(out, _, v, 4)`: zero-padded lowercase hex, JS
/// slice(-4) semantics — always the LAST 4 chars of "00000000"+hex, so a
/// negative value prints inside the pad (e.g. `-3` -> `00-3`) and long
/// values lose their leading digits, exactly as stock.  (i64 negation:
/// the C `-v` happens in `long long`, no i32::MIN overflow.)
fn as_hex4(v: i32) -> String {
    let n = v as i64;
    let hex = if n < 0 { format!("-{:x}", -n) } else { format!("{n:x}") };
    let padded = format!("00000000{hex}");
    padded[padded.len() - 4..].to_string()
}

/// cpu_instr.c `ext_addr_prefix()`: mode marker before an extended-form
/// displacement.  Reads ia/ii directly (0 when absent), verbatim.
fn ext_addr_prefix(v: &DInstr) -> &'static str {
    if !v.has_ia {
        return "";
    }
    let i = v.df_get('i');
    if i == 0 && v.ia == 0 {
        return if v.ii == 1 { "*-" } else { "*+" };
    }
    if v.ia == 1 {
        return if v.ii == 1 && i != 0 { "@@" } else { "@" };
    }
    ""
}

/// cpu_instr.c `ext_addr_suffix()`: write-back marker (step 6 / step 8).
fn ext_addr_suffix(v: &DInstr) -> &'static str {
    if !v.has_ia || v.ii != 1 {
        return "";
    }
    let i = v.df_get('i');
    if (i == 0 && v.ia == 1) || (i != 0 && v.ia == 0) {
        return "+";
    }
    ""
}

/// cpu_instr.c `instr_to_str()` — the toStr() disassembly grammar
/// (gpc/cpu_instr.coffee Instruction#toStr): mnemonic r-padded to 5,
/// fields read back as SIGNED int32, hex fields via as_hex(_, 4).
/// Byte-identical to stock stdout for the same (hw1, hw2); see
/// oracle/probe.c mode `tostr-pairs` for the live stock oracle.
pub fn to_str(hw1: u16, hw2: u16) -> String {
    let (hw1, hw2) = (hw1 as u32, hw2 as u32);
    let Some(v) = instr_decode(hw1, hw2) else {
        return "UNDEFINED".to_string();
    };
    let sv = |c: char| v.df_get(c) as i32;
    let mut s = format!("{:<5}", v.nm); // str_rpad(nm, " ", 5)
    if v.df_has('x') {
        s.push_str(&format!("{},", sv('x')));
    }
    if v.df_has('y') {
        s.push_str(&format!("{}", sv('y')));
        if v.df_has('I') {
            s.push(',');
        }
    }
    if v.df_has('I') && v.ptype == PB_TYPE_RI {
        s.push_str(&format!("X'{}'", as_hex4(sv('I'))));
    }
    if v.df_has('d') {
        s.push_str(&format!("{}X'{}'", ext_addr_prefix(&v), as_hex4(sv('d'))));
    }
    if v.df_has('b') {
        // Stock quirk: index and base joined with a comma only when BOTH
        // are shown, and an extended form with base 3 shows NEITHER
        // (else the omitted base left a dangling "(7,").
        let bval = sv('b');
        let mut parts = String::new();
        if v.df_has('i') && v.df_get('i') != 0 {
            parts.push_str(&format!("{}", sv('i')));
        }
        if !(v.extended && bval == 3) {
            if !parts.is_empty() {
                parts.push(',');
            }
            parts.push_str(&format!("{bval}"));
        }
        if !parts.is_empty() {
            s.push_str(&format!("({parts})"));
        }
    }
    if v.df_has('d') {
        s.push_str(ext_addr_suffix(&v));
    }
    if v.df_has('I') && v.ptype == PB_TYPE_SI {
        s.push_str(&format!(",X'{}'", as_hex4(sv('I'))));
    }
    s
}

/// Canonical decode line, byte-identical to `oracle/probe.c` output.
pub fn decode_line(hw1: u32, hw2: u32) -> String {
    match instr_decode(hw1, hw2) {
        None => format!("{hw1:04x} {hw2:04x} UNDEFINED"),
        Some(v) => {
            let mut s = format!(
                "{hw1:04x} {hw2:04x} {} len={} ext={} ia={} ii={} addr={} idx={} op={} type={}",
                v.nm,
                v.nia_incr,
                v.extended as i32,
                if v.has_ia { v.ia as i32 } else { -1 },
                if v.has_ii { v.ii as i32 } else { -1 },
                v.addr_width,
                v.index_width,
                v.op_type,
                v.ptype
            );
            for c in 0..FIELD_TABLE_SIZE {
                if v.present[c] {
                    s.push_str(&format!(" {}={}", c as u8 as char, v.field[c]));
                }
            }
            s
        }
    }
}
