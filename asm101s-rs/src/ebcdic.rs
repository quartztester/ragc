//! Port of `ASM101S/asciiToEbcdic.py` (identical copy ships in XCOM-I/) —
//! the EBCDIC tables every object/listing record passes through, plus the
//! file converter `convert()` and its CLI (`src/bin/a2e.rs`).
//!
//! Stock quirks pinned here: `[` -> 0xAD, `]` -> 0xBD (mod of 2026-07-02,
//! departs from cp1140); `~` -> 0x5F "logical NOT" (not cp1140's 0xA1);
//! the `asciiToEbcdic` table has only **128** entries — indexing it with a
//! byte >= 128 raises IndexError in stock (mirrored as the CLI crash path).

/// `asciiToEbcdic[128]`, verbatim from the stock module.
pub const ASCII_TO_EBCDIC: [u8; 128] = [
    0x00, 0x01, 0x02, 0x03, 0x37, 0x2D, 0x2E, 0x2F, 0x16, 0x05, 0x25, 0x0B,
    0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x3C, 0x3D, 0x32, 0x26,
    0x18, 0x19, 0x3F, 0x27, 0x1C, 0x1D, 0x1E, 0x1F, 0x40, 0x5A, 0x7F, 0x7B,
    0x5B, 0x6C, 0x50, 0x7D, 0x4D, 0x5D, 0x5C, 0x4E, 0x6B, 0x60, 0x4B, 0x61,
    0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0x7A, 0x5E,
    0x4C, 0x7E, 0x6E, 0x6F, 0x7C, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7,
    0xC8, 0xC9, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xAD, 0xFE, 0xBD, 0x5F, 0x6D,
    0x4A, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x91, 0x92,
    0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6,
    0xA7, 0xA8, 0xA9, 0xC0, 0x4F, 0xD0, 0x5F, 0x07,
];

/// `ebcdicToAscii[256]` as bytes (stock table holds one-char strings;
/// `' '` entries -> 0x20, verbatim).
pub const EBCDIC_TO_ASCII: [u8; 256] = [
    0x00, 0x01, 0x02, 0x03, 0x20, 0x09, 0x20, 0x7F, 0x20, 0x20, 0x20, 0x0B,
    0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x20, 0x20, 0x08, 0x20,
    0x18, 0x19, 0x20, 0x20, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x0A, 0x17, 0x1B, 0x20, 0x20, 0x20, 0x20, 0x20, 0x05, 0x06, 0x07,
    0x20, 0x20, 0x16, 0x20, 0x20, 0x20, 0x20, 0x04, 0x20, 0x20, 0x20, 0x20,
    0x14, 0x15, 0x20, 0x1A, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x20, 0x60, 0x2E, 0x3C, 0x28, 0x2B, 0x7C, 0x26, 0x20, 0x20, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x21, 0x24, 0x2A, 0x29, 0x3B, 0x7E,
    0x2D, 0x2F, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x2C,
    0x25, 0x5F, 0x3E, 0x3F, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x20, 0x3A, 0x23, 0x40, 0x27, 0x3D, 0x22, 0x20, 0x61, 0x62, 0x63,
    0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x20, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78,
    0x79, 0x7A, 0x20, 0x20, 0x20, 0x5B, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x5D, 0x20, 0x20,
    0x7B, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x20, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x7D, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x53, 0x54,
    0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x20, 0x20,
    0x20, 0x20, 0x5C, 0x20,
];

pub fn ascii_to_ebcdic_byte(b: u8) -> Option<u8> {
    if (b as usize) < ASCII_TO_EBCDIC.len() {
        Some(ASCII_TO_EBCDIC[b as usize])
    } else {
        None // stock: IndexError (uncaught -> process dies)
    }
}

pub fn ascii_to_ebcdic(data: &[u8]) -> Option<Vec<u8>> {
    data.iter().map(|b| ascii_to_ebcdic_byte(*b)).collect()
}

pub fn ebcdic_to_ascii(data: &[u8]) -> Vec<u8> {
    data.iter().map(|b| EBCDIC_TO_ASCII[*b as usize]).collect()
}

/// The stock `convert()` pipeline (minus file I/O and prints).  Returns
/// (bytes, printed_lines, aborted).  `source`/`target` in {ASCII, UTF-8,
/// EBCDIC}.  Mirrors every message string, the NUL->space substitution,
/// the `errorCount > 1` abort (a *single* illegal byte does NOT abort —
/// stock bug preserved), header removal, and the columns insertion.
pub struct Opts {
    pub source: String,
    pub target: String,
    pub remove: bool,
    pub columns: Option<usize>,
}

pub struct Outcome {
    pub bytes: Vec<u8>,
    pub lines: Vec<String>,
    pub aborted: bool,
    /// stock crashes here (TypeError precedence bug / IndexError)
    pub crashed: bool,
}

pub fn convert(filename: &str, raw: &[u8], o: &Opts) -> Outcome {
    let mut lines = vec![format!("Converting {}", filename)];
    let mut ba: Vec<u8> = Vec::with_capacity(raw.len());
    for &b in raw {
        if b != b'\r' {
            ba.push(b);
        }
    }
    let mut error_count = 0u32;
    let mut adjustment = 0i64; // stock: += 1 per UTF-8 byte deleted
    let mut crashed = false;
    match o.source.as_str() {
        "ASCII" => {
            for i in 0..ba.len() {
                let b = ba[i];
                if b == 0 {
                    lines.push(format!("NUL byte at 0x{:X} replaced by a space", i as i64 + adjustment));
                    ba[i] = 0x20;
                } else if b == b'^' {
                    ba[i] = b'~';
                } else if b > 127 {
                    lines.push(format!("Byte {:02X} found at offset 0x{:X} is not legal ASCII", b, i as i64 + adjustment));
                    error_count += 1;
                }
            }
        }
        "UTF-8" => {
            let mut i = 0usize;
            while i < ba.len() {
                let b = ba[i];
                let ip1 = i + 1;
                if b == 0 {
                    lines.push(format!("NUL byte at 0x{:X} replaced by a space", i as i64 + adjustment));
                    ba[i] = 0x20;
                } else if b == b'^' {
                    ba[i] = b'~';
                }
                if b > 127 {
                    if b != 0xC2 || ip1 >= ba.len() || (ba[ip1] != 0xAC && ba[ip1] != 0xA2) {
                        // stock: print("...offset 0x%s" % i + adjustment) ->
                        // str + int TypeError BEFORE print flushes -> the
                        // message never reaches stdout; traceback -> rc=1.
                        crashed = true;
                        return Outcome { bytes: ba, lines, aborted: true, crashed };
                    }
                    if ba[ip1] == 0xAC {
                        ba[i] = b'~';
                    } else {
                        ba[i] = b'`';
                    }
                    ba.remove(ip1);
                    adjustment += 1;
                }
                i += 1;
            }
        }
        "EBCDIC" => {
            ba = ebcdic_to_ascii(&ba);
        }
        _ => unreachable!(),
    }
    if error_count > 1 {
        lines.push(format!("{} error(s) were encountered.  Aborting {}.", error_count, filename));
        return Outcome { bytes: ba, lines, aborted: true, crashed: false };
    }
    if o.remove {
        let mut was_header = false;
        if ba.len() >= 6 && ba[0] == b' ' && ba[1] == b'/' && ba[2] == b'*' && ba[3] == b'@' {
            was_header = true;
            let mut found = false;
            let mut i: usize = 5;
            let mut cut = 0usize;
            let mut done = false;
            while i < ba.len() {
                if found {
                    if ba[i] == b' ' || ba[i] == b'\r' {
                        i += 1;
                        continue;
                    } else if ba[i] == b'\n' {
                        i += 1;
                        cut = i;
                        done = true;
                        break;
                    }
                    cut = i;
                    done = true;
                    break;
                } else if i >= 1 && ba[i] == b'/' && ba[i - 1] == b'*' {
                    found = true;
                }
                i += 1;
            }
            if !done {
                // python's `for` leaves i at the range end: ba = ba[len-1:]
                cut = ba.len() - 1;
            }
            ba = ba[cut..].to_vec();
        } else if ba.len() >= 2 && ba[0] == b'*' && ba[1] == b'/' {
            was_header = true;
            while ba.len() >= 2 && ba[0] == b'*' && ba[1] == b'/' {
                if ba.len() < 4 {
                    // stock NameError: `for i in range(3, len)` never binds i
                    return Outcome { bytes: ba, lines, aborted: true, crashed: true };
                }
                let mut cut = ba.len() - 1;
                for i in 3..ba.len() {
                    if ba[i] == b'\n' {
                        cut = i + 1;
                        break;
                    }
                }
                ba = ba[cut..].to_vec();
            }
        }
        if was_header {
            for i in 0..ba.len() {
                if ba[i] == b' ' || ba[i] == b'\r' {
                    continue;
                }
                if ba[i] == b'\n' {
                    ba = ba[i + 1..].to_vec();
                    break;
                }
                break;
            }
        }
    }
    match o.target.as_str() {
        "ASCII" => {}
        "UTF-8" => {
            let mut i = 0usize;
            while i < ba.len() {
                let ip1 = i + 1;
                if ba[i] == b'~' || ba[i] == b'`' {
                    let second = if ba[i] == b'~' { 0xAC } else { 0xA2 };
                    ba[i] = 0xC2;
                    ba.insert(ip1, second);
                }
                i += 1;
            }
        }
        "EBCDIC" => {
            let mut out = Vec::with_capacity(ba.len());
            for &b in &ba {
                match ascii_to_ebcdic_byte(b) {
                    Some(v) => out.push(v),
                    None => {
                        crashed = true;
                        return Outcome { bytes: ba, lines, aborted: true, crashed };
                    }
                }
            }
            ba = out;
        }
        _ => unreachable!(),
    }
    if let Some(cols) = o.columns {
        if o.target == "ASCII" && cols > 0 {
            let mut i = cols;
            while i < ba.len() {
                ba.insert(i, 0x0A);
                i += cols + 1;
            }
        }
    }
    Outcome { bytes: ba, lines, aborted: false, crashed }
}
