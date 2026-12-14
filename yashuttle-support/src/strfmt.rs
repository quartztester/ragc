//! String/number formatting helpers ported from com/util.coffee via stock
//! `yaGPC2/src/strfmt.c`. Only lpad/rpad/as_hex exist upstream (asBin/asOct
//! are unreachable from `gpc run` — see strfmt.h comment).
//!
//! Stock C writes into caller `(out, outSize)` char buffers; the Rust port
//! keeps the `out_size` parameter and the exact truncation arithmetic so
//! goldens match byte-for-byte; it returns the bytes written. Inputs are
//! treated as C strings: bytes up to a NUL.
//! shortcut: out_size must be >= 1 (stock's `outSize - 1` is size_t-wrap UB
//! at 0); upgrade only if a caller ever sizes buffers dynamically.

/// `String::lpad(padString, length)` — prepend whole `pad` copies until at
/// least `length` chars, built in a fixed 256-byte window like the stock.
pub fn str_lpad(out_size: usize, s: &[u8], pad: &[u8], length: i32) -> Vec<u8> {
    const BUF_CAP: usize = 256;
    let s = cstr(s);
    let pad = cstr(pad);
    let mut buf = vec![0u8; BUF_CAP];
    let mut slen = s.len();
    if slen > BUF_CAP {
        slen = BUF_CAP; // "not expected in practice" — stock clamp kept
    }
    let mut start = BUF_CAP as i32 - slen as i32;
    buf[start as usize..][..slen].copy_from_slice(&s[..slen]);

    let pad_len = pad.len() as i32;
    let mut cur_len = BUF_CAP as i32 - start;
    while cur_len < length && pad_len > 0 && start - pad_len >= 0 {
        start -= pad_len;
        buf[start as usize..][..pad.len()].copy_from_slice(pad);
        cur_len += pad_len;
    }

    let mut n = (BUF_CAP as i32 - start) as usize;
    if n >= out_size {
        n = out_size.wrapping_sub(1);
    }
    buf[start as usize..][..n].to_vec()
}

/// `String::rpad(padString, length)` — append `pad.repeat(length - len(s))`
/// verbatim (multi-char pads overshoot `length`, exactly like stock; every
/// in-tree caller uses a single-char pad).
pub fn str_rpad(out_size: usize, s: &[u8], pad: &[u8], length: i32) -> Vec<u8> {
    let s = cstr(s);
    let pad = cstr(pad);
    let slen = s.len();
    if (slen as i32) >= length {
        let n = if (slen as i64) < out_size as i64 - 1 { slen } else { out_size.wrapping_sub(1) };
        return s[..n].to_vec();
    }
    let mut written = if (slen as i64) < out_size as i64 - 1 { slen } else { out_size.wrapping_sub(1) };
    let repeat = length - slen as i32;
    let pad_len = pad.len();
    let mut out = vec![0u8; written];
    out[..written].copy_from_slice(&s[..written]);
    let mut i = 0;
    while i < repeat && written < out_size.wrapping_sub(1) {
        let mut n = pad_len;
        if written + n > out_size.wrapping_sub(1) {
            n = out_size.wrapping_sub(1) - written;
        }
        out.extend_from_slice(&pad[..n]);
        written += n;
        i += 1;
    }
    out
}

/// `Number::asHex(l)` — lowercase hex of `v` ('-' + abs for negatives,
/// wrapping negate at i64::MIN like C's `-v`), left-padded to >= 8 digits,
/// then JS `slice(-len)` semantics (negative start counts from the end,
/// clamped at 0 when `len` exceeds the padded length).
pub fn as_hex(out_size: usize, v: i64, len: i32) -> Vec<u8> {
    let hex_part: String = if v < 0 {
        format!("-{:x}", (v as u64).wrapping_neg())
    } else {
        format!("{:x}", v as u64)
    };
    let padded = format!("00000000{hex_part}");
    let plen = padded.len() as i32;
    let mut start = plen - len;
    if start < 0 {
        start = plen + start;
        if start < 0 {
            start = 0;
        }
    }
    let mut n = (plen - start) as usize;
    if n >= out_size {
        n = out_size.wrapping_sub(1);
    }
    padded.as_bytes()[start as usize..][..n].to_vec()
}

/// C-string view: bytes up to the first NUL (stock strlen semantics).
fn cstr(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(i) => &s[..i],
        None => s,
    }
}
