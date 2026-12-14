//! Minimal zlib/gzip codec, std-only: the container payload is a zlib
//! stream (container.c's compress2/uncompress under HAVE_ZLIB) and the
//! COMMONx.out.bin.gz memory images are gzip streams (literal.c's
//! read_memory_image gzread path).
//!
//! Writer is STORED-blocks-only (valid zlib, no real compression): the
//! container format never requires byte-identical compression, goldens
//! pin decoded contents. shortcut: stored only; add a real deflate
//! encoder only if container payload size ever matters.

/// 16MB HALMAT_MEM_IMAGE_MAX cap (literal.c) — gzip output beyond it is
/// truncated away, exactly like stock gzread()'s fixed-buffer read.
pub const MEM_IMAGE_MAX: usize = 0x100_0000;

pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
    13, 13,
];

/// Canonical-Huffman decoder (counts per code length, symbols in
/// canonical (length, symbol) order — the zlib construct_huffman shape).
struct HuffTable<'a> {
    counts: [u16; 16],
    symbols: &'a [u16],
}

impl<'a> HuffTable<'a> {
    fn decode(&self, br: &mut ByteBits) -> Option<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=15usize {
            code |= br.bit()? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return self.symbols.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

struct ByteBits<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u32,
}

impl<'a> ByteBits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit_buf: 0, bit_cnt: 0 }
    }
    fn byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
    /// LSB-first (deflate bit order); first read bit is bit 0 of `n`.
    fn bits(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.bit()? << i;
        }
        Some(v)
    }
    fn bit(&mut self) -> Option<u32> {
        if self.bit_cnt == 0 {
            self.bit_buf = self.byte()? as u32;
            self.bit_cnt = 8;
        }
        let b = self.bit_buf & 1;
        self.bit_buf >>= 1;
        self.bit_cnt -= 1;
        Some(b)
    }
    fn align_byte(&mut self) {
        self.bit_cnt = 0;
    }
}

/// Canonical code symbol order: ascending (length, symbol).
fn canonical_symbols(lengths: &[u8]) -> Vec<u16> {
    let mut v: Vec<(u8, u16)> = lengths
        .iter()
        .enumerate()
        .filter(|(_, l)| **l > 0)
        .map(|(i, &l)| (l, i as u16))
        .collect();
    v.sort_unstable();
    v.into_iter().map(|(_, s)| s).collect()
}

fn counts_of(lengths: &[u8]) -> [u16; 16] {
    let mut c = [0u16; 16];
    for &l in lengths {
        if l > 0 {
            c[l as usize] += 1;
        }
    }
    c
}

/// Inflate without the wrapper/framing; output hard-capped at `cap`.
/// Reaching the cap stops decoding without error (gzread semantics).
fn inflate_raw(data: &[u8], cap: usize, out: &mut Vec<u8>) -> Result<(), InflateError> {
        let mut br = ByteBits::new(data);
    'blocks: loop {
        let final_block = br.bit().ok_or(InflateError::Eof)? == 1;
        let btype = br.bits(2).ok_or(InflateError::Eof)?;
        match btype {
            0 => {
                br.align_byte();
                let lo = br.byte().ok_or(InflateError::Eof)? as u16;
                let hi = br.byte().ok_or(InflateError::Eof)? as u16;
                let len = (lo | (hi << 8)) as usize;
                let nlo = br.byte().ok_or(InflateError::Eof)? as u16;
                let nhi = br.byte().ok_or(InflateError::Eof)? as u16;
                let nlen = nlo | (nhi << 8);
                // zlib inflate validates stored-block LEN/NLEN complement ("invalid
                // stored block lengths"); do the same so corrupt streams error.
                if len as u16 ^ 0xFFFF != nlen {
                    return Err(InflateError::Format);
                }
                for _ in 0..len {
                    let b = br.byte().ok_or(InflateError::Eof)?;
                    if out.len() >= cap {
                        break 'blocks;
                    }
                    out.push(b);
                }
            }
            1 | 2 => {
                let fixed_lit_syms: Vec<u16>;
                let fixed_lit_counts: [u16; 16];
                let fixed_dist_syms: Vec<u16>;
                let fixed_dist_counts: [u16; 16];
                let (lc, lsyms, dc, dsyms);
                if btype == 1 {
                    // fixed tables, RFC 1951 3.2.6
                    fixed_lit_counts = {
                        let mut c = [0u16; 16];
                        c[7] = 24; // 256..=279
                        c[8] = 152; // 0..=143 + 280..=287
                        c[9] = 112; // 144..=255
                        c
                    };
                    fixed_lit_syms =
                        (256..280).chain(0..144).chain(280..288).chain(144..256).collect();
                    fixed_dist_counts = {
                        let mut c = [0u16; 16];
                        c[5] = 30;
                        c
                    };
                    fixed_dist_syms = (0..30).collect();
                    lc = &fixed_lit_counts;
                    lsyms = &fixed_lit_syms;
                    dc = &fixed_dist_counts;
                    dsyms = &fixed_dist_syms;
                } else {
                    let hlit = br.bits(5).ok_or(InflateError::Eof)? as usize + 257;
                    let hdist = br.bits(5).ok_or(InflateError::Eof)? as usize + 1;
                    let hclen = br.bits(4).ok_or(InflateError::Eof)? as usize + 4;
                    // zlib tolerates hdist up to 32 (unused padding symbols 30/31)
                    if hdist > 32 || hlit > 288 {
                        return Err(InflateError::Format);
                    }
                    const CLCLO: [usize; 19] = [
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let mut cl_lengths = [0u8; 19];
                    for &c in CLCLO.iter().take(hclen) {
                        cl_lengths[c] = br.bits(3).ok_or(InflateError::Eof)? as u8;
                    }
                    let cl_syms = canonical_lengths_order(&cl_lengths);
                    let cl_counts = counts_of(&cl_lengths);
                    let cl_table = HuffTable { counts: cl_counts, symbols: &cl_syms };
                    let total = hlit + hdist;
                    let mut lengths = vec![0u8; total];
                    let mut i = 0usize;
                    while i < total {
                        let sym = cl_table.decode(&mut br).ok_or(InflateError::Format)?;
                        match sym {
                            0..=15 => {
                                lengths[i] = sym as u8;
                                i += 1;
                            }
                            16 => {
                                if i == 0 {
                                    return Err(InflateError::Format);
                                }
                                let rep = 3 + br.bits(2).ok_or(InflateError::Eof)? as usize;
                                let v = lengths[i - 1];
                                for _ in 0..rep {
                                    if i >= total {
                                        return Err(InflateError::Format);
                                    }
                                    lengths[i] = v;
                                    i += 1;
                                }
                            }
                            17 => {
                                let rep = 3 + br.bits(3).ok_or(InflateError::Eof)? as usize;
                                for _ in 0..rep {
                                    if i >= total {
                                        return Err(InflateError::Format);
                                    }
                                    i += 1;
                                }
                            }
                            18 => {
                                let rep = 11 + br.bits(7).ok_or(InflateError::Eof)? as usize;
                                for _ in 0..rep {
                                    if i >= total {
                                        return Err(InflateError::Format);
                                    }
                                    i += 1;
                                }
                            }
                            _ => return Err(InflateError::Format),
                        }
                    }
                    let l_syms = canonical_symbols(&lengths[..hlit]);
                    let l_counts = counts_of(&lengths[..hlit]);
                    let d_syms = canonical_symbols(&lengths[hlit..]);
                    let d_counts = counts_of(&lengths[hlit..]);
                    // borrow dance: stash in locals that outlive the block
                    // via box — simplest is a scope struct; use static-ish
                    // copies below instead.
                    let lit_tab = HuffTable { counts: l_counts, symbols: &l_syms };
                    let dist_tab = HuffTable { counts: d_counts, symbols: &d_syms };
                    let (lt, dt) = (&lit_tab, &dist_tab);
                    if !decode_block(&mut br, lt, dt, cap, out)? || final_block {
                        break 'blocks;
                    }
                    continue 'blocks;
                }
                let lit_tab = HuffTable { counts: *lc, symbols: lsyms };
                let dist_tab = HuffTable { counts: *dc, symbols: dsyms };
                if !decode_block(&mut br, &lit_tab, &dist_tab, cap, out)? {
                    break 'blocks;
                }
            }
            _ => return Err(InflateError::Format),
        }
        if final_block {
            break;
        }
    }
    Ok(())
}

fn canonical_lengths_order(cl_lengths: &[u8; 19]) -> Vec<u16> {
    // canonical order = ascending (length, symbol-index); the array is
    // indexed BY symbol value already (cl_lengths[sym] was filled in
    // CLCLO transmission order), so the key is the enumerate index.
    let mut v: Vec<(u8, u16)> = cl_lengths
        .iter()
        .enumerate()
        .filter(|(_, &l)| l > 0)
        .map(|(i, &l)| (l, i as u16))
        .collect();
    v.sort_unstable();
    v.into_iter().map(|(_, s)| s).collect()
}

/// Decodes one compressed block's symbols; returns false if the cap was
/// hit mid-block (stop everything), true on a clean end-of-block symbol.
fn decode_block(
    br: &mut ByteBits,
    lit: &HuffTable,
    dist: &HuffTable,
    cap: usize,
    out: &mut Vec<u8>,
) -> Result<bool, InflateErr2> {
    loop {
        let sym = lit.decode(br).ok_or(IE_FMT)?;
        if sym < 256 {
            if out.len() >= cap {
                return Ok(false);
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(true);
        } else {
            let idx = (sym - 257) as usize;
            if idx >= 29 {
                return Err(IE_FMT);
            }
            let extra = br.bits(LEN_EXTRA[idx] as u32).ok_or(IE_EOF)? as usize;
            let len = LEN_BASE[idx] as usize + extra;
            let dsym = dist.decode(br).ok_or(IE_FMT)? as usize;
            if dsym >= 30 {
                return Err(IE_FMT);
            }
            let dextra = br.bits(DIST_EXTRA[dsym] as u32).ok_or(IE_EOF)? as usize;
            let d = DIST_BASE[dsym] as usize + dextra;
            if d > out.len() {
                return Err(IE_FMT);
            }
            let start = out.len() - d;
            for j in 0..len {
                if out.len() >= cap {
                    return Ok(false);
                }
                let b = out[start + j];
                out.push(b);
            }
        }
    }
}

// tiny error plumbing shared by decode_block (declared at module level
// because it appears in two fn signatures here)
#[derive(Debug, PartialEq)]
pub enum InflateError {
    /// stream needs more input than present (zlib Z_BUF_ERROR, -5)
    Eof,
    /// malformed stream (zlib Z_DATA_ERROR, -3)
    Format,
}
type InflateErr2 = InflateError;
const IE_EOF: InflateError = InflateError::Eof;
const IE_FMT: InflateError = InflateError::Format;

/// Decompress a zlib stream (container.c container_decompress's
/// uncompress(): rc must be Z_OK *and* the length must match exactly).
/// `Err((zlib_code, got_len))` maps 1:1 onto stock's message.
pub fn zlib_decompress_exact(
    src: &[u8],
    expected_len: u64,
) -> Result<Vec<u8>, (i32, usize)> {
    let expected_len = expected_len as usize; // stock casts to size_t, same wraparound
    let mut out = Vec::new();
    if src.len() < 6 || src[0] & 0x0F != 8 || (((src[0] as u16) << 8 | src[1] as u16) % 31) != 0 {
        return Err((-3, 0));
    }
    match inflate_raw(&src[2..], expected_len, &mut out) {
        Ok(()) => {
            let adler = u32::from_be_bytes([
                src[src.len() - 4],
                src[src.len() - 3],
                src[src.len() - 2],
                src[src.len() - 1],
            ]);
            if adler != adler32(&out) || out.len() != expected_len {
                Err((0, out.len()))
            } else {
                Ok(out)
            }
        }
        Err(InflateError::Eof) => Err((-5, out.len())),
        Err(InflateError::Format) => Err((-3, out.len())),
    }
}

/// Decompress a gzip stream (literal.c read_memory_image's gzopen path;
/// trailing CRC/ISIZE unchecked, output capped like stock's fixed buffer).
pub fn gzip_decompress(src: &[u8]) -> Option<Vec<u8>> {
    if src.len() < 10 || src[0] != 0x1f || src[1] != 0x8b || src[2] != 8 {
        return None;
    }
    let flg = src[3];
    let mut pos = 10usize;
    if flg & 0x04 != 0 {
        let xlen = (*src.get(pos)? as usize) | ((*src.get(pos + 1)? as usize) << 8);
        pos += 2 + xlen;
    }
    for bit in [0x08, 0x10] {
        if flg & bit != 0 {
            while pos < src.len() && src[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
    }
    if flg & 0x02 != 0 {
        pos += 2;
    }
    let mut out = Vec::new();
    inflate_raw(&src[pos..], MEM_IMAGE_MAX, &mut out).ok()?;
    Some(out)
}

/// Compress into a valid zlib stream using stored blocks only.
pub fn zlib_compress_stored(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len() + 64);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut pos = 0usize;
    loop {
        let n = (src.len() - pos).min(65535);
        let is_final = pos + n == src.len();
        out.push(u8::from(is_final));
        out.extend_from_slice(&(n as u16).to_le_bytes());
        out.extend_from_slice(&(!(n as u16)).to_le_bytes());
        out.extend_from_slice(&src[pos..pos + n]);
        pos += n;
        if is_final {
            break;
        }
    }
    out.extend_from_slice(&adler32(src).to_be_bytes());
    out
}
