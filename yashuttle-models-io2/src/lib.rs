//! yashuttle-models-io2 — the REPORT tier of the yaGPC2 I/O models
//! (RAGC #48 row 13, batch sw-150 follow-up): the iccmodel stderr
//! instrumentation (lag histograms, first-full / head-age observation,
//! ICCCMD/ICCMSG/ICCSEQ/ICCORDER/ICCLAG/ICCEXPIRE previews, trace caps,
//! iccmodel_report) and the deumodel dump knobs (deumodel_report,
//! YAGPC_DEUDUMP / YAGPC_DEUIMAGE / YAGPC_TIMEFILL, the per-200-command
//! report, deu_render_word) — exactly the slice yashuttle-models-io
//! documents as deliberately unported.  Golden vs the stock C under
//! oracle/; see NOTES.md for the port map, the dedupe list and the
//! volatile-line mask.
#![forbid(unsafe_code)]

pub mod deu;
pub mod hostlog;
pub mod icc;

/// The bus-service numbers of yaGpcIntegration.h (GpcServiceNumber).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Svc {
    XmitCmd,
    XmitWord,
    RecvPoll,
    RecvWord,
}

/// The out-union of GpcServiceOutput, flattened.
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
/// read at most a bounded number of times per state lifetime, so
/// reading directly is identical.
pub fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Stock prints these previews with the HOST monotonic clock
/// (yagpc_monotonic_seconds); this crate has no host clock (no unsafe,
/// no wall-clock nondeterminism), and every line that carries it is
/// masked `t=<num>` -> `t=T` in both the committed goldens and the
/// co_run comparison.  0.0 prints like any other value.
pub fn monotonic_seconds() -> f64 {
    0.0
}

/// C `strtod`-prefix (the atof/expire knob): longest numeric prefix.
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

/// C `strtol(s, NULL, base)`-prefix, decimal or 0x/0-prefixed.
pub(crate) fn scan_i_long(s: &str) -> Option<(i64, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let neg = i < b.len() && (b[i] == b'-' || b[i] == b'+');
    if neg {
        i += 1;
    }
    let (radix, ds);
    if i + 1 < b.len() && b[i] == b'0' && (b[i + 1] | 0x20) == b'x' {
        radix = 16;
        ds = i + 2;
        i = ds;
        while i < b.len() && b[i].is_ascii_hexdigit() {
            i += 1;
        }
    } else {
        radix = 10;
        ds = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i == ds {
        return None;
    }
    i64::from_str_radix(&s[if neg { 0 } else { ds }..i], if neg && radix == 16 { 16 } else { radix })
        .ok()
        .map(|v| (v, i))
}

/// C `strtoul(s, &end, 16)`-prefix for the YAGPC_ICCMSG header list.
pub(crate) fn scan_u_hex16(s: &str) -> Option<(u32, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    let ds = i;
    while i < b.len() && b[i].is_ascii_hexdigit() {
        i += 1;
    }
    if i == ds {
        return None;
    }
    u32::from_str_radix(&s[ds..i], 16).ok().map(|v| (v, i))
}
