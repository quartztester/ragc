//! Port of main.c's parse_start_time() (verbatim semantics): the sscanf
//! field grammar, the space-format-before-T-format quirk (a
//! "YYYY-MM-DDTHH:MM:SS" string matches the SPACE format with n=3, so its
//! time is dropped to 00:00:00 — the T format only runs when the space
//! format yields n<3), mktime normalization, and the strict strtoll
//! epoch-seconds fallback.
//!
//! mktime's local-timezone resolution is the integrator seam: this host
//! (and every fleet CI runner) runs TZ=UTC, and the goldens/probe corpora
//! are captured under TZ=UTC, so the port takes the UTC offset as a
//! parameter instead of calling the libc tz database.
//! shortcut: DST-observing zones need a caller-supplied offset+isdst
//! (mktime tm_isdst=-1 semantics); upgrade when a non-UTC fixture exists.

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Scan<'a> {
    /// C `%d`: skip whitespace, optional sign, >=1 digit; on no digit the
    /// conversion fails and the scan stops (cursor rewound to the field
    /// start, as an unsuccessful scanf conversion leaves it unread).
    /// shortcut: out-of-i32 digit runs saturate; glibc %d overflow is UB,
    /// the corpora stay in range.
    fn num(&mut self) -> Option<i32> {
        let start = self.i;
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
            self.i += 1;
        }
        let neg = if self.i < self.b.len() && (self.b[self.i] == b'+' || self.b[self.i] == b'-') {
            let n = self.b[self.i] == b'-';
            self.i += 1;
            n
        } else {
            false
        };
        let d0 = self.i;
        let mut v: i64 = 0;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            v = v.saturating_mul(10).saturating_add((self.b[self.i] - b'0') as i64);
            self.i += 1;
        }
        if self.i == d0 {
            self.i = start;
            return None;
        }
        let v = v.min(i32::MAX as i64);
        Some(if neg { -(v as i32 as i64) as i32 } else { v as i32 })
    }

    /// C whitespace directive: consumes zero or more whitespace.
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
            self.i += 1;
        }
    }

    /// C literal directive: exact match, no whitespace skipping.
    fn lit(&mut self, c: u8) -> bool {
        if self.i < self.b.len() && self.b[self.i] == c {
            self.i += 1;
            true
        } else {
            false
        }
    }
}

/// One stock format: "%d-%d-%d<sp>T%d:%d:%d" with mid = b' ' (whitespace
/// class) or b'T' (literal). Returns (n, y, mo, d, h, mi, se); fields an
/// early-stopped scan never filled read 0, exactly like stock's
/// zero-initialized h/mi/se (and y/mo/d, which main only uses at n>=3).
fn sscanf_datetime(s: &str, mid: u8) -> (usize, i32, i32, i32, i32, i32, i32) {
    let mut c = Scan { b: s.as_bytes(), i: 0 };
    let mut f = [0i32; 6];
    let mut n = 0usize;
    // (separator-before-field, Option=None means none) for fields 1..6
    let seps: [Option<u8>; 6] = [None, Some(b'-'), Some(b'-'), None, Some(b':'), Some(b':')];
    for k in 0..6 {
        if k == 3 {
            // the format's middle directive sits before field 4
            if mid == b' ' {
                c.skip_ws(); // cannot fail: matches zero chars too
            } else if !c.lit(b'T') {
                return (n, f[0], f[1], f[2], f[3], f[4], f[5]);
            }
        } else if let Some(ch) = seps[k] {
            if !c.lit(ch) {
                return (n, f[0], f[1], f[2], f[3], f[4], f[5]);
            }
        }
        match c.num() {
            Some(v) => {
                f[k] = v;
                n += 1;
            }
            None => return (n, f[0], f[1], f[2], f[3], f[4], f[5]),
        }
    }
    (n, f[0], f[1], f[2], f[3], f[4], f[5])
}

/// Howard Hinnant's days_from_civil — the arithmetic core of what
/// mktime() does after normalizing struct tm. m pre-normalized to
/// 1..=12; d folds in arithmetically, matching mktime's mday
/// normalization.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// mktime()-normalized civil datetime -> epoch secs. Hour/min/sec
/// overflow composes as plain second sums, matching mktime's behavior.
fn civil_epoch_secs(y: i32, mo: i32, d: i32, h: i32, mi: i32, se: i32) -> i64 {
    let y = y as i64 + (mo as i64 - 1).div_euclid(12);
    let m = (mo as i64 - 1).rem_euclid(12) + 1;
    days_from_civil(y, m, d as i64) * 86400 + (h as i64) * 3600 + (mi as i64) * 60 + se as i64
}

/// C strtoll(s, &endptr, 10) + the `endptr != s && *endptr == '\0'` gate.
/// Overflow saturates exactly like strtoll's ERANGE return (which still
/// consumes the digits, so stock ACCEPTS the saturated value).
fn strtoll_full(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let neg = if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        let n = b[i] == b'-';
        i += 1;
        n
    } else {
        false
    };
    let d0 = i;
    let mut v: u64 = 0;
    let mut sat = false;
    while i < b.len() && b[i].is_ascii_digit() {
        let dig = (b[i] - b'0') as u64;
        match v.checked_mul(10).and_then(|x| x.checked_add(dig)) {
            Some(nv) if nv <= i64::MAX as u64 + 1 => v = nv,
            _ => sat = true,
        }
        i += 1;
    }
    if i == d0 || i != b.len() {
        return None; // no digits, or trailing garbage: stock rejects
    }
    let cap = i64::MAX as u64 + neg as u64;
    if sat || v > cap {
        return Some(if neg { i64::MIN } else { i64::MAX });
    }
    // v == 2^63 with '-' is exactly i64::MIN: the as-cast already carries
    // the two's-complement bit pattern, wrapping_neg keeps it.
    Some(if neg { (v as i64).wrapping_neg() } else { v as i64 })
}

/// Stock parse_start_time(s, &out) for a fixed UTC offset in seconds
/// (TZ=UTC corpora: offset 0). None == stock's false (rejected).
/// mktime's failure return is (time_t)-1; the epoch == -1 collision
/// reproduces it bit-for-bit under any whole-second-offset timezone.
pub fn parse_start_time(s: &str, tz_offset_secs: i64) -> Option<i64> {
    let space = sscanf_datetime(s, b' ');
    let (n, y, mo, d, h, mi, se) = if space.0 < 3 {
        // stock zeroes h/mi/se, then re-scans with the T format (which
        // leaves them 0 unless its own scan reaches them)
        sscanf_datetime(s, b'T')
    } else {
        space
    };
    if n >= 3 {
        let secs = civil_epoch_secs(y, mo, d, h, mi, se) - tz_offset_secs;
        if secs == -1 {
            return None; // mktime returning (time_t)-1
        }
        return Some(secs);
    }
    strtoll_full(s)
}
