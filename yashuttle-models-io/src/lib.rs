//! yashuttle-models-io — the yaGPC2 I/O-model tier (RAGC #48 row 13,
//! batch sw-150): the SSME EIUs (`eiu`), the Master Events Controllers
//! (`mec`), the intercomputer-bus wire (`icc`), the ground Launch
//! Processing System (`lps`), the MEDS display units (`deu`) and the
//! propulsion valves / vent doors (`valve`).  Byte-golden vs the stock C
//! under oracle/; see NOTES.md for the port map and quirks.
#![forbid(unsafe_code)]

pub mod deu;
pub mod eiu;
pub mod icc;
pub mod lps;
pub mod mec;
pub mod valve;

/// The bus-service numbers of yaGpcIntegration.h (GpcServiceNumber).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Svc {
    XmitCmd,
    XmitWord,
    RecvPoll,
    RecvWord,
}

/// The out-union of GpcServiceOutput, flattened: `ok` is the xmit arm,
/// `available`/`word` the poll/recv arms.
#[derive(Default, Clone, Copy)]
pub struct SvcOut {
    pub ok: bool,
    pub available: bool,
    pub word: u32,
}

/// The sync type riding the top bit of a received word (busword.h).
pub const BUSWORD_CMD_SYNC: u32 = 0x8000_0000;

/// The model tier's one host seam: the yagpc_* environment knobs.
/// Stock memoizes by literal pointer (envcache.c); every knob here is
/// read at most once per state reset, so reading directly is identical.
pub fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// ASCII case-insensitive equality (compat.h's yagpc_strcasecmp == 0).
pub(crate) fn str_ieq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.to_ascii_lowercase() == y.to_ascii_lowercase())
}

/// C `sscanf %s`-style token: up to `cap` bytes of non-whitespace after
/// optional leading whitespace; returns the token and the offset just
/// past it (the `%n` value).  Returns None if no token (what sscanf
/// signals with a != 1 return, which the callers treat as "do nothing").
pub(crate) fn scan_token(line: &str, cap: usize) -> Option<(String, usize)> {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    while i < b.len() && !(b[i] as char).is_ascii_whitespace() && i - start < cap {
        i += 1;
    }
    if i == start {
        return None;
    }
    Some((line[start..i].to_string(), i))
}

/// C `strtod`-prefix: parse the longest strtod-shaped number prefix
/// (C's hex floats/inf/nan are not reproduced — shortcut: only decimal
/// literals appear in the knobs and fixtures; upgrade if a fixture ever
/// needs more).  Returns the value and the byte offset just past it.
pub(crate) fn scan_f64(s: &str) -> Option<(f64, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = false;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits = true;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if i < b.len() && (b[i] | 0x20) == b'e' {
        let save = i;
        i += 1;
        let mut j = i;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let mut exp_digits = false;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
            exp_digits = true;
        }
        if exp_digits {
            i = j;
        } else {
            i = save;
        }
    }
    s[start..i].parse::<f64>().ok().map(|v| (v, i))
}

/// C `sscanf %d`-prefix (signed decimal).
pub(crate) fn scan_i32(s: &str) -> Option<(i32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == ds {
        return None;
    }
    s[start..i].parse::<i32>().ok().map(|v| (v, i))
}

/// C `sscanf %u`-prefix (unsigned decimal).
pub(crate) fn scan_u32(s: &str) -> Option<(u32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == ds {
        return None;
    }
    s[ds..i].parse::<u32>().ok().map(|v| (v, i))
}

/// C `sscanf %x`-prefix (hex, optional 0x).
pub(crate) fn scan_u32_hex(s: &str) -> Option<(u32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let mut start = i;
    if i + 1 < b.len() && b[i] == b'0' && (b[i + 1] | 0x20) == b'x' {
        i += 2;
        start = i;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_hexdigit() {
        i += 1;
    }
    if i == ds {
        return None;
    }
    u32::from_str_radix(&s[start..i], 16).ok().map(|v| (v, i))
}
