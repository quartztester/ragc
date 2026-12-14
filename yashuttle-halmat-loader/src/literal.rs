//! Stock literal.c: litfile records + CHARACTER text extraction from
//! COMMONx.out.bin.gz memory images (zlib seam → crate::zlib).

use crate::ebcdic::EBCDIC_TO_ASCII;
use crate::zlib;

const LIT_RECORD_BYTES: usize = 1560;
const LIT_PAGE_BYTES: usize = 520;
const LIT_CELL_BYTES: usize = 4;
const LIT_CELLS_PER_PAGE: usize = LIT_PAGE_BYTES / LIT_CELL_BYTES; // 130

/// Stock halmat_lit_type_t. Types >2 other than 5 (RLD/PASS2-only) are
/// not decoded, same as stock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LitType {
    Str,   // LIT_STRING = 0
    Fixed, // LIT_FIXED  = 1 (IBM hex-float; INTEGER/SCALAR alike)
    Bit,   // LIT_BIT    = 2
    Double, // LIT_DOUBLE = 5
    Other, // LIT_OTHER  = 255
}

#[derive(Clone, Debug)]
pub struct HalmatLiteral {
    pub kind: LitType,
    /// LIT_STRING: EBCDIC-decoded text. Stock keeps raw bytes past an
    /// embedded NUL but every consumer (container blob writer, dumps)
    /// uses strlen; we store up to the first NUL (quirks: equivalent).
    pub string: Vec<u8>,
    /// LIT_FIXED/LIT_DOUBLE: decoded IBM hex-float value
    pub numeric: f64,
    /// LIT_FIXED/LIT_DOUBLE: raw IBM hex-float words
    pub msw: u32,
    pub lsw: u32,
    /// LIT_BIT: raw value
    pub bits: u32,
    /// LIT_BIT: declared BIT(n) width from the page-3 cell; 0 if absent
    pub bit_width: i32,
}

impl Default for HalmatLiteral {
    fn default() -> Self {
        Self {
            kind: LitType::Other,
            string: Vec::new(),
            numeric: 0.0,
            msw: 0,
            lsw: 0,
            bits: 0,
            bit_width: 0,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HalmatLiteralTable {
    pub entries: Vec<HalmatLiteral>,
}

/// IBM System/360-style long (64-bit) hex-float decode: 1 sign bit +
/// 7-bit excess-64 characteristic + 56-bit fraction across msw/lsw.
pub fn ibm_hex_float_to_double(msw: u32, lsw: u32) -> f64 {
    let sign = (msw >> 31) & 1;
    let characteristic = ((msw >> 24) & 0x7F) as i32;
    let fraction56 = ((msw as u64 & 0x00FF_FFFF) << 32) | lsw as u64;

    if fraction56 == 0 {
        return if sign == 1 { -0.0 } else { 0.0 };
    }

    let mut value = fraction56 as f64 / 2f64.powi(56);
    value *= 16f64.powi(characteristic - 64);
    if sign == 1 {
        -value
    } else {
        value
    }
}

fn read_be32(p: &[u8]) -> u32 {
    u32::from_be_bytes([p[0], p[1], p[2], p[3]])
}

/// How a LIT_STRING cell's text is obtained — the only difference
/// between the file-based and the container/blob-based path (stock
/// lit_string_source_t).
enum LitStringSource<'a> {
    /// File path: index [pointer, pointer+length) into the decompressed
    /// memory image, degrading to spaces if absent/out-of-bounds.
    Memory(Option<(&'a [u8], usize)>),
    /// Container path: sequential (u32 BE length; bytes) records;
    /// exhaustion is genuine corruption (fail loudly, no degrade).
    Blob(&'a [u8]),
}

struct LitStringCursor<'a> {
    src: LitStringSource<'a>,
    blob_pos: usize,
}

impl LitStringCursor<'_> {
    fn resolve(
        &mut self,
        length_minus_1: u8,
        pointer: u32,
    ) -> Result<Vec<u8>, String> {
        match &self.src {
            LitStringSource::Blob(blob) => {
                // one (u32 len; bytes) entry per LIT_STRING cell, always
                // consumed — including "both zero" placeholder cells
                if self.blob_pos + 4 > blob.len() {
                    return Err(
                        "corrupt linked-archive container: string blob exhausted while decoding a CHARACTER literal"
                            .to_string(),
                    );
                }
                let str_len = read_be32(&blob[self.blob_pos..self.blob_pos + 4]) as usize;
                self.blob_pos += 4;
                if self.blob_pos + str_len > blob.len() {
                    return Err(format!(
                        "corrupt linked-archive container: string blob truncated (need {str_len} more bytes \
                         for a CHARACTER literal, only {} remain)",
                        blob.len() - self.blob_pos
                    ));
                }
                let s = blob[self.blob_pos..self.blob_pos + str_len].to_vec();
                self.blob_pos += str_len;
                Ok(s)
            }
            LitStringSource::Memory(mem) => {
                if length_minus_1 == 0 && pointer == 0 {
                    return Ok(Vec::new());
                }
                let length = length_minus_1 as usize + 1;
                let mut s = vec![b' '; length];
                if let Some((memory, memory_size)) = mem {
                    let p = pointer as usize;
                    if p + length <= *memory_size {
                        for i in 0..length {
                            s[i] = EBCDIC_TO_ASCII[memory[p + i] as usize];
                        }
                    }
                }
                // no memory image / out of range: degrade gracefully to spaces
                Ok(s)
            }
        }
    }
}

/// Stock decode_literal_entries(): 1560-byte records = 3x520-byte pages
/// of 130 4-byte cells; page1 byte 3 is the type.
fn decode_literal_entries(
    litfile: &[u8],
    oom_label: &str,
    src: &mut LitStringCursor,
) -> Result<HalmatLiteralTable, String> {
    let num_records = litfile.len() / LIT_RECORD_BYTES;
    let total = num_records * LIT_CELLS_PER_PAGE;
    let mut entries = vec![HalmatLiteral::default(); total];

    let mut idx = 0usize;
    for rec in 0..num_records {
        let page1 = &litfile[rec * LIT_RECORD_BYTES..];
        for cell in 0..LIT_CELLS_PER_PAGE {
            let c1 = &page1[cell * LIT_CELL_BYTES..];
            let c2 = &page1[LIT_PAGE_BYTES + cell * LIT_CELL_BYTES..];
            let c3 = &page1[2 * LIT_PAGE_BYTES + cell * LIT_CELL_BYTES..];
            let type_byte = c1[3];
            let e = &mut entries[idx];

            match type_byte {
                0 => {
                    e.kind = LitType::Str;
                    let length_minus_1 = c2[0];
                    let pointer =
                        ((c2[1] as u32) << 16) | ((c2[2] as u32) << 8) | c2[3] as u32;
                    let s = src.resolve(length_minus_1, pointer)?;
                    // stock strlen() view: cut at first NUL
                    let cut = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                    e.string = s[..cut].to_vec();
                }
                1 | 5 => {
                    e.kind = if type_byte == 1 { LitType::Fixed } else { LitType::Double };
                    e.msw = read_be32(c2);
                    e.lsw = read_be32(c3);
                    e.numeric = ibm_hex_float_to_double(e.msw, e.lsw);
                }
                2 => {
                    e.kind = LitType::Bit;
                    e.bits = read_be32(c2);
                    e.bit_width = read_be32(c3) as i32;
                }
                _ => {
                    e.kind = LitType::Other;
                }
            }
            idx += 1;
        }
    }
    let _ = oom_label; // stock's OOM message path is unreachable under Vec
    Ok(HalmatLiteralTable { entries })
}

/// Stock halmat_literal_load(): litfile from disk, optional companion
/// memory image (".gz" suffix → gzip-decompress, else verbatim read).
pub fn halmat_literal_load(
    litfile_path: &str,
    memory_path: Option<&str>,
) -> Result<HalmatLiteralTable, String> {
    let litfile =
        std::fs::read(litfile_path).map_err(|_| format!("cannot read literal file '{litfile_path}'"))?;
    if litfile.len() % LIT_RECORD_BYTES != 0 {
        return Err(format!(
            "'{litfile_path}' is {} bytes, not a multiple of the {LIT_RECORD_BYTES}-byte literal record size",
            litfile.len()
        ));
    }

    let mut owned_memory: Option<Vec<u8>> = None;
    if let Some(mp) = memory_path {
        owned_memory = Some(read_memory_image(mp).ok_or_else(|| {
            format!("cannot read memory-image file '{mp}'")
        })?);
    }
    let mem = owned_memory.as_deref().map(|m| (m, m.len()));

    let mut src = LitStringCursor { src: LitStringSource::Memory(mem), blob_pos: 0 };
    decode_literal_entries(&litfile, litfile_path, &mut src)
}

/// Stock read_memory_image(): non-.gz verbatim; .gz via gzip (stock's
/// HAVE_ZLIB gzread path; the popen-gzip fallback is the same result).
fn read_memory_image(path: &str) -> Option<Vec<u8>> {
    let raw = std::fs::read(path).ok()?;
    if !path.ends_with(".gz") {
        return Some(raw);
    }
    zlib::gzip_decompress(&raw)
}

/// Stock halmat_literal_load_from_buffer(): container path — same
/// litfile decode, strings from the sequential blob, corruption fails
/// loudly.
pub fn halmat_literal_load_from_buffer(
    litfile_buf: &[u8],
    string_blob: &[u8],
) -> Result<HalmatLiteralTable, String> {
    // C only errors on a NULL pointer; the container path always passes a
    // (possibly zero-length) malloc'd buffer, so an empty slice decodes to
    // a zero-entry table rather than erroring.
    if litfile_buf.len() % LIT_RECORD_BYTES != 0 {
        return Err(format!(
            "linked-archive literal table is {} bytes, not a multiple of the {LIT_RECORD_BYTES}-byte literal record size",
            litfile_buf.len()
        ));
    }
    let mut src =
        LitStringCursor { src: LitStringSource::Blob(string_blob), blob_pos: 0 };
    decode_literal_entries(litfile_buf, "<container litfile>", &mut src)
}
