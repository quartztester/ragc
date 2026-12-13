//! .ini configuration parsing — literal port of `ParseCfg` + `xpm2jpg`
//! from stock `yaDSKY/src/callbacks.c` (lines 534-691 at pinned HEAD).
//! GTK widget/graphics effects are reduced to their observable state:
//! lamp table remaps, graphics filenames, CM/LM flag, and the
//! KeyRel/OprErr annunciator slot indices. Differential oracle:
//! `oracle/cfg_oracle.c` (same stock code compiled verbatim).

/// Stock `Ind_t` minus the GTK widget pointer.
#[derive(Clone, Debug)]
pub struct CfgInd {
    pub graphic_on: String,
    pub graphic_off: String,
    pub channel: i32,
    pub bitmask: i32,
    pub polarity: i32,
    pub state: i32,
    pub latched: bool,
    pub row_mask: i32,
    pub row: i32,
}

#[derive(Debug)]
pub struct Cfg {
    pub inds: Vec<CfgInd>,
    pub cm_or_lm: i32,
    pub keyrel_ind: Option<usize>,
    pub oprerr_ind: Option<usize>,
}

impl Default for Cfg {
    fn default() -> Self {
        Self::new()
    }
}

macro_rules! ci {
    ($on:expr, $off:expr, $ch:expr, $bm:expr, $lat:expr, $rm:expr, $row:expr) => {
        CfgInd {
            graphic_on: $on.to_string(),
            graphic_off: $off.to_string(),
            channel: $ch,
            bitmask: $bm,
            polarity: 0,
            state: 0,
            latched: $lat,
            row_mask: $rm,
            row: $row,
        }
    };
}

impl Cfg {
    /// Defaults from stock `Inds[14]` (callbacks.c:133), verbatim values.
    pub fn new() -> Cfg {
        Cfg {
            inds: vec![
                ci!("UplinkActyOn.jpg", "UplinkActyOff.jpg", 0o11, 0o4, false, 0, 0),
                ci!("NoAttOn.jpg", "NoAttOff.jpg", 0o10, 0o10, true, 0o74000, 0o60000),
                ci!("StbyOn.jpg", "StbyOff.jpg", 0o163, 0o400, false, 0, 0),
                ci!("KeyRelOn.jpg", "KeyRelOff.jpg", 0o163, 0o20, false, 0, 0),
                ci!("OprErrOn.jpg", "OprErrOff.jpg", 0o163, 0o100, false, 0, 0),
                ci!("PrioDispOn.jpg", "PrioDispOff.jpg", 0o10, 0o1, true, 0o74000, 0o60000),
                ci!("NoDapOn.jpg", "NoDapOff.jpg", 0o10, 0o2, true, 0o74000, 0o60000),
                ci!("TempOn.jpg", "TempOff.jpg", 0o11, 0o10, false, 0, 0),
                ci!("GimbalLockOn.jpg", "GimbalLockOff.jpg", 0o10, 0o40, true, 0o74000, 0o60000),
                ci!("ProgOn.jpg", "ProgOff.jpg", 0o10, 0o400, true, 0o74000, 0o60000),
                ci!("RestartOn.jpg", "RestartOff.jpg", 0o163, 0o200, false, 0, 0),
                ci!("TrackerOn.jpg", "TrackerOff.jpg", 0o10, 0o200, true, 0o74000, 0o60000),
                ci!("AltOn.jpg", "AltOff.jpg", 0o10, 0o20, true, 0o74000, 0o60000),
                ci!("VelOn.jpg", "VelOff.jpg", 0o10, 0o4, true, 0o74000, 0o60000),
            ],
            cm_or_lm: 0,
            keyrel_ind: None,
            oprerr_ind: None,
        }
    }

    /// Oracle-compatible state dump: `KeyRel=`/`OprErr=` use the
    /// harness's pointer-to-index projection (-1 when unset).
    pub fn dump_table(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("CmOrLm={}\n", self.cm_or_lm));
        s.push_str(&format!(
            "KeyRel={}\n",
            self.keyrel_ind.map_or(-1, |i| i as i32)
        ));
        s.push_str(&format!(
            "OprErr={}\n",
            self.oprerr_ind.map_or(-1, |i| i as i32)
        ));
        for (i, ind) in self.inds.iter().enumerate() {
            s.push_str(&format!(
                "IND{} {:o} {:o} {:o} {} {:o} {:o} {} {}\n",
                i,
                ind.channel,
                ind.bitmask,
                ind.polarity,
                ind.latched as i32,
                ind.row_mask,
                ind.row,
                ind.graphic_on,
                ind.graphic_off
            ));
        }
        s
    }
}

/// Stock `xpm2jpg` (callbacks.c:534): every ".xpm" substring -> ".jpg".
pub fn xpm2jpg(s: &str) -> String {
    s.replace(".xpm", ".jpg")
}

/// sscanf-style field scanner over the remainder of a line.
/// Emulates the `%o`/`%d`/`%s` conversion sequence of the stock
/// `sscanf` formats, stopping at the first failed conversion.
/// (`%o` accepts an optional sign like strtoul; conversions run
/// left-to-right exactly as C's would.)
struct Scan<'a> {
    rest: &'a str,
}

impl<'a> Scan<'a> {
    fn new(rest: &'a str) -> Scan<'a> {
        Scan { rest }
    }
    fn skip_ws(&mut self) {
        self.rest = self.rest.trim_start_matches(
            |c: char| c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == 0x0b as char || c == 0x0c as char,
        );
    }
    /// `%s`: whitespace-delimited token.
    fn token(&mut self) -> Option<String> {
        self.skip_ws();
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.find(char::is_whitespace).unwrap_or(self.rest.len());
        let t = self.rest[..end].to_string();
        self.rest = &self.rest[end..];
        Some(t)
    }
    /// `%o` / `%d`: optional sign + digit run in the given base.
    fn number(&mut self, radix: u32) -> Option<i32> {
        self.skip_ws();
        let bytes = self.rest.as_bytes();
        let mut i = 0;
        let neg = match bytes.first() {
            Some(b'-') => {
                i = 1;
                true
            }
            Some(b'+') => {
                i = 1;
                false
            }
            _ => false,
        };
        let digits_start = i;
        while i < bytes.len() && (bytes[i] as char).is_digit(radix) {
            i += 1;
        }
        if i == digits_start {
            return None;
        }
        let digits = &self.rest[digits_start..i];
        // C strtoul wraps; emulate with i64 math then i32 wrap.
        let v = i64::from_str_radix(digits, radix).unwrap_or(i64::MAX);
        self.rest = &self.rest[i..];
        Some((if neg { -v } else { v }) as i32)
    }
}

fn indnum_remap(n: i32) -> Option<usize> {
    if (0o11..=0o17).contains(&n) {
        Some((n - 0o11) as usize)
    } else if (0o21..=0o27).contains(&n) {
        Some((n + 7 - 0o21) as usize)
    } else {
        None
    }
}

/// Parse a stock yaDSKY .ini file. Err carries the exact printf text
/// stock writes to stdout before `goto Error` (RetVal=1).
pub fn parse_cfg(text: &str) -> Result<Cfg, (String, Cfg)> {
    let mut cfg = Cfg::new();
    for raw in text.split_inclusive('\n') {
        // Stock trims at the first \n or \r (in-place NUL).
        let mut s: &str = raw.strip_suffix('\n').unwrap_or(raw);
        if let Some(p) = s.find('\r') {
            s = &s[..p];
        }
        if s.starts_with("DEBUG ") {
            continue;
        }
        if s == "LMSIM" {
            cfg.cm_or_lm = 0;
            continue;
        }
        if s == "CMSIM" {
            cfg.cm_or_lm = 1;
            continue;
        }
        if let Some(rem) = s.strip_prefix("PROKEY") {
            // "PROKEY %s": format space matches zero-or-more.
            if let Some(tok) = Scan::new(rem).token() {
                let _ = xpm2jpg(&tok); // stock swaps the PRO-key graphic
                continue;
            }
        }
        if let Some(rem) = s.strip_prefix("IND") {
            let mut sc = Scan::new(rem);
            let n = sc.number(8);
            let a = sc.token();
            let b = sc.token();
            // "3 == sscanf(...)" gate: all three conversions needed.
            if let (Some(ind), Some(on), Some(off)) = (n, a, b) {
                let idx = match indnum_remap(ind) {
                    Some(i) => i,
                    None => {
                        return Err((
                            format!("Indicator must be 11-17 or 21-27 in \"{}\".\n", s),
                            cfg,
                        ))
                    }
                };
                let on = xpm2jpg(&on);
                let off = xpm2jpg(&off);
                // Stock sprintf's into s1 with an empty prefix, then
                // stores; sprintf(s2,"OprErr...") substring tests use
                // the ORIGINAL s2/s3 buffers (already xpm2jpg'd in place).
                cfg.inds[idx].graphic_on = on.clone();
                cfg.inds[idx].graphic_off = off.clone();
                if on.contains("KeyRel") || off.contains("KeyRel") {
                    cfg.keyrel_ind = Some(idx);
                }
                if on.contains("OprErr") || off.contains("OprErr") {
                    cfg.oprerr_ind = Some(idx);
                }
                continue;
            }
        }
        if let Some(rem) = s.strip_prefix("CHAN") {
            let mut sc = Scan::new(rem);
            // "CHAN %o %o %d %d %o %o": count conversions.
            let mut fields: Vec<i32> = Vec::new();
            for radix in [8u32, 8, 10, 10, 8, 8] {
                match sc.number(radix) {
                    Some(v) => fields.push(v),
                    None => break,
                }
            }
            let count = fields.len();
            if count == 4 || count == 6 {
                let (latched, row_mask, row) = if count == 4 {
                    (false, 0, 0)
                } else {
                    (true, fields[4], fields[5])
                };
                let (ind, channel, bitnum, polarity) =
                    (fields[0], fields[1], fields[2], fields[3]);
                let idx = match indnum_remap(ind) {
                    Some(i) => i,
                    None => {
                        return Err((
                            format!("Indicator must be 11-17 or 21-27 in \"{}\".\n", s),
                            cfg,
                        ))
                    }
                };
                if channel < 0 || channel > 255 {
                    return Err((
                        format!(
                            "The channel-number must be in the range 0-255 in \"{}\".\n",
                            s
                        ),
                        cfg,
                    ));
                }
                if bitnum < 1 || bitnum > 15 {
                    return Err((
                        format!("The bit-number must be in the range 1-15 in \"{}\".\n", s),
                        cfg,
                    ));
                }
                if polarity != 0 && polarity != 1 {
                    return Err((
                        format!("Polarity must be 0 or 1 in \"{}\".\n", s),
                        cfg,
                    ));
                }
                let bitnum = bitnum - 1;
                cfg.inds[idx].channel = channel;
                cfg.inds[idx].bitmask = 1 << bitnum;
                cfg.inds[idx].polarity = polarity << bitnum;
                cfg.inds[idx].latched = latched;
                cfg.inds[idx].row_mask = row_mask;
                cfg.inds[idx].row = row;
                continue;
            }
        }
        // Unrecognized-line gate: skip leading whitespace; allow
        // empty lines and '#' comments.
        let t = s.trim_start_matches(char::is_whitespace);
        if !t.is_empty() && !t.starts_with('#') {
            return Err((format!("Input line not recognized: \"{}\".\n", s), cfg));
        }
    }
    Ok(cfg)
}
