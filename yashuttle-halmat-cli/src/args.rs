//! Port of main()'s argv parsing loop and the post-loop validation in
//! main.c — flag table, defaults, error strings, and their exact order.

use crate::ces::unescape_c_string;
use crate::color::debug_color_by_name;
use crate::companion::HALMAT_DEVICE_MAX;
use crate::start_time::parse_start_time;
use std::io::Write;

pub const MAX_UNITS: usize = 64; // main.c
pub const MAX_DEVICE_MAPS: usize = 16; // main.c

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PacingMode {
    Burst,
    Signal,
}

#[derive(Clone, Debug)]
pub struct DeviceMap {
    pub device: i32,
    pub path: String,
    pub is_output: bool,
}

#[derive(Clone, Debug)]
pub struct RafMap {
    pub channel: i32,
    pub record_size: i32,
    pub path: String,
    pub mode: u8,
}

#[derive(Clone, Debug)]
pub struct Colors {
    pub enabled: bool,
    pub prompt_code: i32,
    pub input_code: i32,
    pub stmt_code: i32,
    pub other_code: i32,
}

#[derive(Clone, Debug)]
pub struct Args {
    pub prog: String, // argv[0], as stock prints it in diagnostics
    pub disasm: bool,
    pub debug_mode: bool,
    pub path: String,
    pub litfile_opt: Option<String>,
    pub memory_opt: Option<String>,
    pub entry_opt: Option<String>,
    pub link_only_opt: Option<String>,
    pub use_opt: bool,
    pub use_py: bool,
    pub num_blanks: i32,
    pub line_length: i32,
    pub page_length: i32,
    pub ff_string: Vec<u8>,
    pub time_scale: f64,
    pub start_time_epoch: i64,
    pub has_start_time: bool,
    pub pacing_mode: PacingMode,
    pub maps: Vec<DeviceMap>,
    pub unpaged_devices: [bool; HALMAT_DEVICE_MAX],
    pub raf_maps: Vec<RafMap>,
    pub colors: Colors,
}

/// Stock main.c's usage() — verbatim text (oracle/extract_usage.py lifted
/// it byte-for-byte from main.c's fprintf format string), prog x4.
pub fn usage(prog: &str, err: &mut dyn Write) {
    let _ = write!(err, "{}", render_usage(prog));
}

/// The stock usage text with the four %s slots filled by `prog`.
pub fn render_usage(prog: &str) -> String {
    include_str!("usage.txt").replace("{p}", prog)
}

/// C atoi: leading ws, optional sign, digit run (stops at first non-
/// digit), 0 when no digits. Overflow is UB in C; saturates here.
pub fn c_atoi(s: &str) -> i32 {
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
    let mut v: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        v = v.saturating_mul(10).saturating_add((b[i] - b'0') as i64);
        i += 1;
    }
    if i == d0 {
        return 0;
    }
    let v = v.min(i32::MAX as i64);
    if neg {
        -(v as i32 as i64) as i32
    } else {
        v as i32
    }
}

/// C strtod for the --time-scale grammar: ws, sign, then decimal or
/// hex float or inf/nan. Decimals/nan/inf delegate to std's
/// correctly-rounded parser (same bits as glibc strtod); hex floats get
/// a minimal 0xHH.HHpE scan.
/// shortcut: hex-float p-exponent covers fixtures; full C99 hex syntax
/// oddities (missing digits around '.') rejected like glibc requires.
pub fn c_strtod(s: &str) -> Option<f64> {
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
    let rest = &s[i..];
    let sign = if neg { -1.0 } else { 1.0 };
    let low = rest.to_ascii_lowercase();
    if low.starts_with("0x") {
        // 0x HEXDIGITS[.HEXDIGITS] [pP[+-]DIGITS], both digit runs required
        let body = &low[2..];
        let dot = body.find('.');
        let (int_part, frac_and_exp) = match dot {
            Some(k) => (&body[..k], &body[k + 1..]),
            None => (body, ""),
        };
        let (frac_part, exp_part) = match frac_and_exp.find(['p', 'P']) {
            Some(k) => (&frac_and_exp[..k], &frac_and_exp[k + 1..]),
            None => (frac_and_exp, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return None;
        }
        if !int_part
            .bytes()
            .chain(frac_part.bytes())
            .all(|c| c.is_ascii_hexdigit())
        {
            // p must terminate hex digits; anything else is garbage
            return None;
        }
        if dot.is_some() && frac_part.is_empty() {
            return None; // glibc requires a hex digit after '.'
        }
        let mut v = 0.0f64;
        for c in int_part.bytes() {
            v = v * 16.0 + (c.is_ascii_digit() as u8 * (c - b'0')
                + (!c.is_ascii_digit() as u8) * (c - b'a' + 10)) as f64;
        }
        let mut scale = 1.0 / 16.0;
        for c in frac_part.bytes() {
            v += (c.is_ascii_digit() as u8 * (c - b'0')
                + (!c.is_ascii_digit() as u8) * (c - b'a' + 10)) as f64
                * scale;
            scale /= 16.0;
        }
        if !exp_part.is_empty() {
            let e = c_atoi(exp_part);
            // c_atoi stops at garbage; strtod requires full consumption
            let eb = exp_part.as_bytes();
            let mut j = 0;
            if j < eb.len() && (eb[j] == b'+' || eb[j] == b'-') {
                j += 1;
            }
            let d0 = j;
            while j < eb.len() && eb[j].is_ascii_digit() {
                j += 1;
            }
            if j != eb.len() || j == d0 {
                return None;
            }
            v *= (e as f64).powi(0) * 2f64.powi(e);
        }
        return Some(sign * v);
    }
    if !rest.bytes().all(|c| {
        c.is_ascii_alphanumeric() || c == b'.' || c == b'+' || c == b'-' || c == b'_'
    }) {
        return None;
    }
    // std parses digits[.digits][eE±digits], inf, infinity, nan (case-
    // insensitive); Rust wants an explicit sign for "nan"/"inf" strings
    // to keep the sign folded in below.
    match rest.parse::<f64>() {
        Ok(v) => {
            // reject std-only spellings glibc's strtod would stop early on
            if v.is_nan() && !low.starts_with("nan") {
                return None;
            }
            if !v.is_nan() {
                Some(sign * v)
            } else {
                Some(v)
            }
        }
        Err(_) => None,
    }
}

/// Stock sscanf("--raf=%c,%d,%d,%1023[^\n\r]") gate; returns the fields.
fn parse_raf_spec(arg: &str) -> Option<(u8, i32, i32, String)> {
    let b = arg.as_bytes();
    if b.len() < "--raf=".len() {
        return None;
    }
    let mut i = "--raf=".len();
    // %c: exactly one character, no skipping
    if i >= b.len() {
        return None;
    }
    let mode = b[i];
    i += 1;
    if i >= b.len() || b[i] != b',' {
        return None;
    }
    i += 1;
    let (record_size, ni) = scanf_int(&b[i..])?;
    i += ni;
    if i >= b.len() || b[i] != b',' {
        return None;
    }
    i += 1;
    let (channel, ni) = scanf_int(&b[i..])?;
    i += ni;
    if i >= b.len() || b[i] != b',' {
        return None;
    }
    i += 1;
    // %[^CR/LF]: one or more chars up to end / newline (glibc fails the
    // conversion when the set matches zero characters)
    let mut name = Vec::new();
    while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
        name.push(b[i]);
        i += 1;
    }
    if name.is_empty() {
        return None;
    }
    Some((mode, record_size, channel, String::from_utf8_lossy(&name).into_owned()))
}

/// C %d with its leading-whitespace skip; returns (value, bytes consumed).
fn scanf_int(b: &[u8]) -> Option<(i32, usize)> {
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
    let mut v: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        v = v.saturating_mul(10).saturating_add((b[i] - b'0') as i64);
        i += 1;
    }
    if i == d0 {
        return None;
    }
    let v = v.min(i32::MAX as i64);
    Some((if neg { -(v as i32 as i64) as i32 } else { v as i32 }, i))
}

/// Stock main()'s argument loop + the exact post-loop order
/// (path check, color validation, opt/py exclusivity). Err(rc) means
/// stock main() returned rc (all diagnostics already written to `err`).
/// `is_stdout_tty` feeds --color=auto (stock isatty(1)).
pub fn parse(argv: &[String], is_stdout_tty: bool, err: &mut dyn Write) -> Result<Args, i32> {
    let prog = argv.first().cloned().unwrap_or_default();
    fn fail(prog: &str, msg: String, err: &mut dyn Write) -> i32 {
        let _ = writeln!(err, "{prog}: {msg}");
        1
    }

    let mut a = Args {
        prog,
        disasm: false,
        debug_mode: false,
        path: String::new(),
        litfile_opt: None,
        memory_opt: None,
        entry_opt: None,
        link_only_opt: None,
        use_opt: false,
        use_py: false,
        num_blanks: 5,
        line_length: -1,
        page_length: 66,
        ff_string: b"\x0c".to_vec(),
        time_scale: 1.0,
        start_time_epoch: 0,
        has_start_time: false,
        pacing_mode: PacingMode::Burst,
        maps: Vec::new(),
        unpaged_devices: [false; HALMAT_DEVICE_MAX],
        raf_maps: Vec::new(),
        colors: Colors {
            enabled: false,
            prompt_code: 0,
            input_code: 0,
            stmt_code: 0,
            other_code: 0,
        },
    };
    let mut path_set = false;
    let (mut color_when, mut color_prompt_name, mut color_input_name) =
        ("auto".to_string(), "red".to_string(), "brown".to_string());
    let (mut color_stmt_name, mut color_default_name) =
        ("green".to_string(), "black".to_string());

    let mut i = 1;
    while i < argv.len() {
        let arg = argv[i].as_str();
        let next = |i: usize| argv.get(i + 1).cloned();
        // Each `flag && i+1<argc` arm falls through to the '-' catch-all
        // when its value is missing — stock's "unrecognized option" quirk.
        if arg == "--disasm" {
            a.disasm = true;
        } else if arg == "--debug" {
            a.debug_mode = true;
        } else if arg == "--litfile" && next(i).is_some() {
            a.litfile_opt = next(i);
            i += 1;
        } else if arg == "--memory" && next(i).is_some() {
            a.memory_opt = next(i);
            i += 1;
        } else if arg == "--num-blanks" && next(i).is_some() {
            a.num_blanks = c_atoi(&next(i).unwrap());
            i += 1;
        } else if arg == "--line-length" && next(i).is_some() {
            a.line_length = c_atoi(&next(i).unwrap());
            i += 1;
        } else if arg == "--page-length" && next(i).is_some() {
            a.page_length = c_atoi(&next(i).unwrap());
            i += 1;
        } else if arg == "--ff" && next(i).is_some() {
            a.ff_string = unescape_c_string(&next(i).unwrap());
            i += 1;
        } else if arg == "--time-scale" && next(i).is_some() {
            let v = next(i).unwrap();
            match c_strtod(&v) {
                // stock: endptr==arg || *endptr!=0 || !(v>0.0) all reject
                // (NaN fails the > test, partial parses fail the gate)
                Some(ts) if ts > 0.0 => {
                    a.time_scale = ts;
                    i += 1;
                }
                _ => return Err(fail(&a.prog, "--time-scale expects a positive number".into(), err)),
            }
        } else if arg == "--start-time" && next(i).is_some() {
            let v = next(i).unwrap();
            match parse_start_time(&v, 0) {
                Some(e) => {
                    a.start_time_epoch = e;
                    a.has_start_time = true;
                    i += 1;
                }
                None => {
                    return Err(fail(
                        &a.prog,
                        "--start-time expects YYYY-MM-DD[ HH:MM:SS] (local) or epoch seconds"
                            .into(),
                        err,
                    ))
                }
            }
        } else if let Some(val) = arg.strip_prefix("--pacing=") {
            if val == "burst" {
                a.pacing_mode = PacingMode::Burst;
            } else if val == "signal" {
                a.pacing_mode = PacingMode::Signal;
            } else {
                return Err(fail(&a.prog, "--pacing expects burst or signal".into(), err));
            }
        } else if arg == "--opt" {
            a.use_opt = true;
        } else if arg == "--py" {
            a.use_py = true;
        } else if arg == "--entry" && next(i).is_some() {
            a.entry_opt = next(i);
            i += 1;
        } else if arg == "--link-only" && next(i).is_some() {
            a.link_only_opt = next(i);
            i += 1;
        } else if (arg == "--ddi" || arg == "--ddo") && next(i).is_some() {
            let is_output = arg == "--ddo";
            let v = next(i).unwrap();
            let colon = match v.find(':') {
                Some(k) => k,
                None => {
                    return Err(fail(
                        &a.prog,
                        format!("{} expects N:PATH (e.g. 7:input.txt)", if is_output { "--ddo" } else { "--ddi" }),
                        err,
                    ))
                }
            };
            if a.maps.len() >= MAX_DEVICE_MAPS {
                return Err(fail(
                    &a.prog,
                    format!("too many --ddi/--ddo mappings (max {MAX_DEVICE_MAPS})"),
                    err,
                ));
            }
            a.maps.push(DeviceMap {
                device: c_atoi(&v),
                path: v[colon + 1..].to_string(),
                is_output,
            });
            i += 1;
        } else if arg == "--unpaged" && next(i).is_some() {
            let device = c_atoi(&next(i).unwrap());
            if device < 0 || device >= HALMAT_DEVICE_MAX as i32 {
                return Err(fail(
                    &a.prog,
                    format!(
                        "--unpaged device number {device} out of range (0-{})",
                        HALMAT_DEVICE_MAX - 1
                    ),
                    err,
                ));
            }
            a.unpaged_devices[device as usize] = true;
            i += 1;
        } else if arg.starts_with("--raf=") {
            if a.raf_maps.len() >= MAX_DEVICE_MAPS {
                return Err(fail(&a.prog, format!("too many --raf mappings (max {MAX_DEVICE_MAPS})"), err));
            }
            match parse_raf_spec(arg) {
                Some((mode, record_size, channel, path)) => {
                    a.raf_maps.push(RafMap { channel, record_size, path, mode });
                }
                None => {
                    return Err(fail(
                        &a.prog,
                        "--raf expects I,R,N,F (e.g. --raf=B,1024,1,data.bin)".into(),
                        err,
                    ))
                }
            }
        } else if let Some(v) = arg.strip_prefix("--color=") {
            color_when = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--color-prompt=") {
            color_prompt_name = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--color-input=") {
            color_input_name = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--color-stmt=") {
            color_stmt_name = v.to_string();
        } else if let Some(v) = arg.strip_prefix("--color-default=") {
            color_default_name = v.to_string();
        } else if arg == "--help" {
            usage(&a.prog, err);
            return Err(0);
        } else if arg.starts_with('-') {
            let _ = writeln!(err, "{}: unrecognized option '{arg}'", a.prog);
            usage(&a.prog, err);
            return Err(1);
        } else if !path_set {
            a.path = arg.to_string();
            path_set = true;
        } else {
            return Err(fail(
                &a.prog,
                "only one HALMAT_FILE or @list argument is supported".into(),
                err,
            ));
        }
        i += 1;
    }

    if !path_set {
        usage(&a.prog, err);
        return Err(1);
    }

    // stock interp_set_wallclock_override(...) has no observable effect
    // before the executor lands; the anchor rides in Args for H3.
    if color_when == "always" {
        a.colors.enabled = true;
    } else if color_when == "never" {
        a.colors.enabled = false;
    } else if color_when == "auto" {
        a.colors.enabled = is_stdout_tty;
    } else {
        return Err(fail(&a.prog, "--color expects auto, always, or never".into(), err));
    }
    let (prompt_code, input_code, stmt_code, other_code) = match (
        debug_color_by_name(&color_prompt_name),
        debug_color_by_name(&color_input_name),
        debug_color_by_name(&color_stmt_name),
        debug_color_by_name(&color_default_name),
    ) {
        (Some(p), Some(in_c), Some(s), Some(o)) => (p, in_c, s, o),
        _ => {
            return Err(fail(
                &a.prog,
                "--color-* names must be one of black/red/green/yellow/blue/magenta/cyan/white/brown"
                    .into(),
                err,
            ))
        }
    };
    a.colors.prompt_code = prompt_code;
    a.colors.input_code = input_code;
    a.colors.stmt_code = stmt_code;
    a.colors.other_code = other_code;

    if a.use_opt && a.use_py {
        return Err(fail(&a.prog, "--opt and --py are mutually exclusive".into(), err));
    }
    Ok(a)
}
