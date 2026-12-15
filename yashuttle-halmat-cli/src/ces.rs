//! Port of main.c's unescape_c_string() — the --ff CLI backslash decode.

/// Stock unescape_c_string(): decode \n \t \r \f \v \\; any other
/// backslash sequence (incl. a trailing lone backslash) passes through
/// verbatim.
pub fn unescape_c_string(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let decoded = match b[i + 1] {
                b'n' => Some(b'\n'),
                b't' => Some(b'\t'),
                b'r' => Some(b'\r'),
                b'f' => Some(b'\x0c'),
                b'v' => Some(b'\x0b'),
                b'\\' => Some(b'\\'),
                _ => None,
            };
            if let Some(c) = decoded {
                out.push(c);
                i += 2;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}
