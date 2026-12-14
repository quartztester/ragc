//! Port of stock `strfmt.c` (JS String/Number helpers kept byte-exact).
//! Private copy of the same file `yashuttle-support` ports; both build
//! against identical stock sources (adoption unified in a later batch).
//! Byte semantics: C `strlen` counts bytes, so every char count below is
//! a byte count on `&[u8]`.

/// `String::lpad(padString, length)`, via stock's 256-byte window
/// (inputs longer than the window are truncated from the front, exactly
/// like stock). Returns the buffer contents WITHOUT the NUL, already
/// limited to `out_size` like `snprintf` would.
pub fn str_lpad(s: &[u8], pad: &[u8], length: i32, out_size: usize) -> Vec<u8> {
    const BUF_CAP: usize = 256;
    let slen = s.len().min(BUF_CAP);
    let s = &s[..slen]; // stock memcpy copies the FIRST 256 bytes (tail lost)
    let mut buf = vec![0u8; BUF_CAP];
    let start0 = BUF_CAP - slen;
    buf[start0..].copy_from_slice(s);

    let pad_len = pad.len() as i32;
    let mut start = start0 as i32;
    let mut cur_len = BUF_CAP as i32 - start;
    while cur_len < length && pad_len > 0 && start - pad_len >= 0 {
        start -= pad_len;
        buf[start as usize..start as usize + pad.len()].copy_from_slice(pad);
        cur_len += pad_len;
    }

    let mut n = (BUF_CAP as i32 - start) as usize;
    if out_size > 0 && n >= out_size {
        n = out_size - 1;
    }
    buf[start as usize..start as usize + n].to_vec()
}

/// `String::rpad(padString, length)` — multi-char pads overshoot
/// `length` (stock repeats `length - slen` times verbatim, JS semantics).
pub fn str_rpad(s: &[u8], pad: &[u8], length: i32, out_size: usize) -> Vec<u8> {
    let slen = s.len();
    if slen as i32 >= length {
        let n = if out_size > 0 && slen >= out_size { out_size - 1 } else { slen };
        return s[..n].to_vec();
    }
    let mut out = Vec::new();
    let mut written = if out_size > 0 && slen >= out_size { out_size - 1 } else { slen };
    out.extend_from_slice(&s[..written]);
    let repeat = length - slen as i32;
    let mut i = 0;
    while i < repeat && (out_size == 0 || written < out_size - 1) {
        let mut n = pad.len();
        if out_size > 0 && written + n > out_size - 1 {
            n = out_size - 1 - written;
        }
        out.extend_from_slice(&pad[..n]);
        written += n;
        i += 1;
    }
    out
}

/// `Number::asHex(l)`: zero-pad hex to >= 8 digits then JS
/// `String#slice(padStart)` with its negative-start wrap; negative
/// values render '-' + abs-hex. `out_size` truncation last (C buffer).
pub fn as_hex(v: i64, len: i32, out_size: usize) -> Vec<u8> {
    let hex_part: String = if v < 0 {
        format!("-{:x}", (v as u64).wrapping_neg())
    } else {
        format!("{v:x}")
    };
    // shortcut: stock snprintfs into 48 bytes; only reachable when
    // hex_part > 40 chars (~160-bit values), never from these callers.
    let padded = format!("00000000{hex_part}");
    let pb = padded.as_bytes();
    let plen = pb.len() as i32;
    let mut start = plen - len;
    if start < 0 {
        start = plen + start;
        if start < 0 {
            start = 0;
        }
    }
    let mut n = (plen - start) as usize;
    if out_size > 0 && n >= out_size {
        n = out_size - 1;
    }
    pb[start as usize..start as usize + n].to_vec()
}
