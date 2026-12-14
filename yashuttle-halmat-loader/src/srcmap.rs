//! Stock srcmap.c: parse of HALSFC's pass1.rpt fixed-column
//! "STMT ... SOURCE ... REVISION" report, incl. SRN-layout auto-detect.

pub struct SrcmapLine {
    /// parsed from the line's own STMT field
    pub stmt: i64,
    /// the ENTIRE raw report line, verbatim (only the line terminator
    /// and a trailing \r stripped)
    pub text: Vec<u8>,
}

pub struct Srcmap {
    pub lines: Vec<SrcmapLine>,
}

const SRCMAP_STMT_FIELD_WIDTH: usize = 4;
const SRCMAP_TEXT_WIDTH: usize = 101;
const SRCMAP_COL1_INDEX: usize = 5;
const SRCMAP_BAR1_INDEX: usize = 6;
const SRCMAP_TEXT_START: usize = 7;
const SRCMAP_BAR2_INDEX: usize = SRCMAP_TEXT_START + SRCMAP_TEXT_WIDTH;
const SRCMAP_MIN_LEN: usize = SRCMAP_BAR2_INDEX + 1;
const SRCMAP_SRN_PREFIX_WIDTH: usize = 7;

/// Stock parse_stmt_field: 4-char field of digits+blanks, at least one
/// digit; parsed decimal.
fn parse_stmt_field(line: &[u8], prefix: usize) -> Option<i64> {
    let field = &line[prefix..prefix + SRCMAP_STMT_FIELD_WIDTH];
    let mut has_digit = false;
    for &c in field {
        if c.is_ascii_digit() {
            has_digit = true;
            continue;
        }
        if c == b' ' {
            continue;
        }
        return None;
    }
    if !has_digit {
        return None;
    }
    let s = std::str::from_utf8(field).ok()?.trim();
    s.parse::<i64>().ok()
}

/// Stock scan_lines(): append every report data line for a given prefix
/// offset. A non-matching prefix simply yields no lines (caller's
/// auto-detect signal).
fn scan_lines(
    buf: &[u8],
    prefix: usize,
    out: &mut Vec<SrcmapLine>,
) {
    let min_len = prefix + SRCMAP_MIN_LEN;
    let bar1 = prefix + SRCMAP_BAR1_INDEX;
    let bar2 = prefix + SRCMAP_BAR2_INDEX;

    let mut line_start = 0usize;
    while line_start < buf.len() {
        let nl = buf[line_start..].iter().position(|&b| b == b'\n');
        let line_len = match nl {
            Some(n) => n,
            None => buf.len() - line_start,
        };
        let mut trimmed_len = line_len;
        if trimmed_len > 0 && buf[line_start + trimmed_len - 1] == b'\r' {
            trimmed_len -= 1;
        }

        if trimmed_len >= min_len
            && buf[line_start + bar1] == b'|'
            && buf[line_start + bar2] == b'|'
        {
            if let Some(stmt) = parse_stmt_field(&buf[line_start..line_start + trimmed_len], prefix) {
                // the ENTIRE raw report line, verbatim
                out.push(SrcmapLine {
                    stmt,
                    text: buf[line_start..line_start + trimmed_len].to_vec(),
                });
            }
        }

        match nl {
            Some(n) => line_start += n + 1,
            None => break,
        }
    }
}

/// Stock halmat_srcmap_load(): auto-detect plain vs SRN layout (try
/// prefix 0, fall back to +7 only if that yields zero lines).
pub fn halmat_srcmap_load(path: &str) -> Result<Srcmap, String> {
    let buf = std::fs::read(path)
        .map_err(|_| format!("cannot read PASS1 report '{path}'"))?;
    let mut lines = Vec::new();
    scan_lines(&buf, 0, &mut lines);
    if lines.is_empty() {
        scan_lines(&buf, SRCMAP_SRN_PREFIX_WIDTH, &mut lines);
    }
    Ok(Srcmap { lines })
}

impl Srcmap {
    /// Stock halmat_srcmap_find(): first line of `stmt`'s run + how many
    /// consecutive lines (continuation cards) belong to it.
    pub fn find(&self, stmt: i64) -> Option<(&[SrcmapLine], usize)> {
        for (i, l) in self.lines.iter().enumerate() {
            if l.stmt != stmt {
                continue;
            }
            let mut n = 1;
            while i + n < self.lines.len() && self.lines[i + n].stmt == stmt {
                n += 1;
            }
            return Some((&self.lines[i..i + n], n));
        }
        None
    }
}

const _: () = assert!(SRCMAP_COL1_INDEX + 1 == SRCMAP_BAR1_INDEX);
