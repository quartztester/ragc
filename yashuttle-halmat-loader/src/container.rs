//! Stock container.c: self-contained "YHLA" linked-archive container —
//! 21-byte header + zlib-deflated payload (see container.h's layout
//! comment, reproduced on the reader).

use crate::literal::{HalmatLiteralTable, LitType};
use crate::zlib;

pub const HALMAT_CONTAINER_MAX_UNITS: usize = 64;
const HEADER_BYTES: usize = 21;
const VERSION: u8 = 1;
const MAGIC: &[u8; 4] = b"YHLA";

/// Writer-side unit (stock halmat_container_unit_t): raw bytes in, plus
/// the decoded literal table used only to build the string blob.
pub struct ContainerUnit<'a> {
    pub label: &'a str,
    pub halmat_bytes: &'a [u8],
    pub have_lit: bool,
    pub litfile_bytes: &'a [u8],
    pub literals: Option<&'a HalmatLiteralTable>,
    pub have_sym: bool,
    pub symtab_bytes: &'a [u8],
}

/// Reader-side unit view (stock halmat_container_unit_view_t; label is
/// capped at 127 bytes on read even if the file claims more).
#[derive(Clone, Debug)]
pub struct ContainerUnitView {
    pub label: String,
    pub halmat_bytes: Vec<u8>,
    pub have_lit: bool,
    pub litfile_bytes: Vec<u8>,
    pub string_blob: Vec<u8>,
    pub have_sym: bool,
    pub symtab_bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Container {
    pub units: Vec<ContainerUnitView>,
    pub primary_idx: u16,
}

/// Stock halmat_container_sniff(): first 4 bytes are "YHLA".
pub fn halmat_container_sniff(path: &str) -> bool {
    use std::io::Read;
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut magic = [0u8; 4];
    match f.read_exact(&mut magic) {
        Ok(()) => &magic == MAGIC,
        Err(_) => false,
    }
}

/// Stock payload serialization + compress + 21-byte header write.
/// Compression is stored-blocks zlib (see zlib.rs shortcut note).
pub fn halmat_container_write(
    path: &str,
    units: &[ContainerUnit],
    primary_idx: i32,
) -> Result<(), String> {
    if units.len() > HALMAT_CONTAINER_MAX_UNITS {
        return Err(format!(
            "cannot write container: {} units exceeds the {HALMAT_CONTAINER_MAX_UNITS}-unit cap",
            units.len()
        ));
    }
    if primary_idx < 0 || primary_idx as usize >= units.len() {
        return Err(format!(
            "cannot write container: primary_idx {primary_idx} out of range for {} units",
            units.len()
        ));
    }

    let mut p: Vec<u8> = Vec::new();
    p.extend_from_slice(&(units.len() as u16).to_be_bytes());
    p.extend_from_slice(&(primary_idx as u16).to_be_bytes());

    for u in units {
        let label = u.label.as_bytes();
        let label_len = label.len().min(0xFFFF); // diagnostics-only field; cap to fit u16
        p.extend_from_slice(&(label_len as u16).to_be_bytes());
        p.extend_from_slice(&label[..label_len]);

        p.extend_from_slice(&(u.halmat_bytes.len() as u32).to_be_bytes());
        p.extend_from_slice(u.halmat_bytes);

        p.push(u8::from(u.have_lit));
        if u.have_lit {
            p.extend_from_slice(&(u.litfile_bytes.len() as u32).to_be_bytes());
            p.extend_from_slice(u.litfile_bytes);

            // string blob: one (u32 len; bytes) per LIT_STRING entry,
            // entries[] order — including placeholder cells (their
            // decoded strings are "" but the entry is still emitted)
            let mut blob: Vec<u8> = Vec::new();
            if let Some(lits) = u.literals {
                for e in &lits.entries {
                    if e.kind != LitType::Str {
                        continue;
                    }
                    blob.extend_from_slice(&(e.string.len() as u32).to_be_bytes());
                    blob.extend_from_slice(&e.string);
                }
            }
            p.extend_from_slice(&(blob.len() as u32).to_be_bytes());
            p.extend_from_slice(&blob);
        }

        p.push(u8::from(u.have_sym));
        if u.have_sym {
            p.extend_from_slice(&(u.symtab_bytes.len() as u32).to_be_bytes());
            p.extend_from_slice(u.symtab_bytes);
        }
    }

    let compressed = zlib::zlib_compress_stored(&p);

    let mut header = [0u8; HEADER_BYTES];
    header[..4].copy_from_slice(MAGIC);
    header[4] = VERSION;
    header[5..13].copy_from_slice(&(p.len() as u64).to_be_bytes());
    header[13..21].copy_from_slice(&(compressed.len() as u64).to_be_bytes());

    let mut file = Vec::with_capacity(HEADER_BYTES + compressed.len());
    file.extend_from_slice(&header);
    file.extend_from_slice(&compressed);
    std::fs::write(path, file)
        .map_err(|e| format!("cannot create '{path}': {}", io_reason(&e)))
}

fn io_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "No such file or directory".to_string(),
        PermissionDenied => "Permission denied".to_string(),
        _ => e.to_string(),
    }
}

/// Stock halmat_container_read(): header validation, decompress to the
/// exact claimed length, then bounds-checked payload parse.
pub fn halmat_container_read(path: &str) -> Result<Container, String> {
    let filebuf = std::fs::read(path)
        .map_err(|_| format!("cannot open '{path}': No such file or directory"))?;
    if filebuf.len() < HEADER_BYTES {
        return Err(format!("'{path}' is too small to be a linked-archive container"));
    }
    if &filebuf[..4] != MAGIC {
        return Err(format!("'{path}' is not a linked-archive container (bad magic)"));
    }
    let version = filebuf[4];
    if version != VERSION {
        return Err(format!(
            "'{path}' is a linked-archive container with unrecognized format version {version} (expected {VERSION})"
        ));
    }
    let uncompressed_len = u64::from_be_bytes(filebuf[5..13].try_into().unwrap());
    let compressed_len = u64::from_be_bytes(filebuf[13..21].try_into().unwrap());

    if (filebuf.len() as u64 - HEADER_BYTES as u64) != compressed_len {
        return Err(format!(
            "'{path}' is corrupt: header claims {compressed_len} bytes of compressed payload but the file has {}",
            filebuf.len() as u64 - HEADER_BYTES as u64
        ));
    }

    let payload = zlib::zlib_decompress_exact(&filebuf[HEADER_BYTES..], uncompressed_len)
        .map_err(|(code, got)| {
            format!(
                "zlib decompression failed or size mismatch (code {code}, got {got} bytes, expected {uncompressed_len})"
            )
        })?;

    let mut c = Container { units: Vec::new(), primary_idx: 0 };
    let mut pos = 0usize;
    macro_rules! need {
        ($n:expr) => {
            if pos + ($n as usize) > payload.len() {
                return Err(format!("'{path}' is corrupt: payload truncated while parsing"));
            }
        };
    }
    let be16 = |p: &[u8]| u16::from_be_bytes([p[0], p[1]]);
    let be32 = |p: &[u8]| u32::from_be_bytes([p[0], p[1], p[2], p[3]]);

    need!(4);
    let num_units = be16(&payload[pos..]);
    pos += 2;
    let primary_idx = be16(&payload[pos..]);
    pos += 2;

    if num_units as usize > HALMAT_CONTAINER_MAX_UNITS {
        return Err(format!(
            "'{path}' is corrupt: {num_units} units exceeds the {HALMAT_CONTAINER_MAX_UNITS}-unit cap"
        ));
    }
    if primary_idx >= num_units {
        return Err(format!(
            "'{path}' is corrupt: primary_idx {primary_idx} out of range for {num_units} units"
        ));
    }
    c.primary_idx = primary_idx;

    for _ in 0..num_units {
        let mut u = ContainerUnitView {
            label: String::new(),
            halmat_bytes: Vec::new(),
            have_lit: false,
            litfile_bytes: Vec::new(),
            string_blob: Vec::new(),
            have_sym: false,
            symtab_bytes: Vec::new(),
        };

        need!(2);
        let label_len = be16(&payload[pos..]) as usize;
        pos += 2;
        need!(label_len);
        // label capped at 127 bytes on the view (stock label[128])
        let copy_len = label_len.min(128 - 1);
        u.label = String::from_utf8_lossy(&payload[pos..pos + copy_len]).into_owned();
        pos += label_len;

        need!(4);
        let halmat_len = be32(&payload[pos..]) as usize;
        pos += 4;
        need!(halmat_len);
        u.halmat_bytes = payload[pos..pos + halmat_len].to_vec();
        pos += halmat_len;

        need!(1);
        u.have_lit = payload[pos] != 0;
        pos += 1;
        if u.have_lit {
            need!(4);
            let litfile_len = be32(&payload[pos..]) as usize;
            pos += 4;
            need!(litfile_len);
            u.litfile_bytes = payload[pos..pos + litfile_len].to_vec();
            pos += litfile_len;

            need!(4);
            let blob_len = be32(&payload[pos..]) as usize;
            pos += 4;
            need!(blob_len);
            u.string_blob = payload[pos..pos + blob_len].to_vec();
            pos += blob_len;
        }

        need!(1);
        u.have_sym = payload[pos] != 0;
        pos += 1;
        if u.have_sym {
            need!(4);
            let symtab_len = be32(&payload[pos..]) as usize;
            pos += 4;
            need!(symtab_len);
            u.symtab_bytes = payload[pos..pos + symtab_len].to_vec();
            pos += symtab_len;
        }

        c.units.push(u);
    }
    Ok(c)
}
