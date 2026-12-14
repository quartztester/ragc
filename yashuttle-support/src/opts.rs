//! CLI option parsing for `yaGPC2` (stock `yaGPC2/src/opts.c`), mirroring
//! `gpc run`'s commander.js option set. Stock `opts_parse` prints and
//! calls `exit()` on help/error (matching commander.js); the Rust port
//! cannot call `exit`, so it writes the SAME bytes to caller-supplied
//! writers and returns `OptsOutcome::Exit { code }`. `HELP_TEXT` is the
//! verbatim captured help text (see opts_help.rs).
//!
//! Deviation: `--tape-password-fd` stock-side calls
//! `volsource_password_fd(atoi(v))`; there is no such global here, so the
//! parsed value is recorded on `Options::tape_password_fd` for the CLI to
//! wire when volsource lands (out of this tier's scope).

use std::io::Write;

use crate::strnum::{atoi, strtol, strtod};

mod help {
    include!("opts_help.rs");
}
pub use help::HELP_TEXT;

pub const OPTS_NUM_CHANNELS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchSpec {
    pub addr: i64,
    pub count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub fcm_path: Option<String>,

    // AGEHarness options
    pub start: Option<String>,
    pub symbols: Option<String>,
    pub state: Option<String>,
    pub dump_state: Option<String>,
    pub snapshot_dir: Option<String>,
    pub resume_dir: Option<String>,
    pub ebcdic: bool,
    pub trap_svc_error: bool,
    pub halucp_svc: bool,
    pub halucp_format_num_blanks: String,
    pub line_width: String,
    pub line_width_set: bool,

    // IOHost options
    pub infile: Vec<Option<String>>,
    pub outfile: Vec<Option<String>>,

    // cmd_run options
    pub max_steps: String,
    pub break_addr: Option<String>,
    pub watch: Vec<WatchSpec>,
    pub output_path: Option<String>,
    pub dump_interval: String,
    pub trace: bool,
    pub verbose: bool,
    pub interactive: bool,
    pub watch_log: bool,

    // yaGPC2-specific
    pub debug: bool,
    pub source_map: Option<String>,
    pub fcos: bool,
    pub ipl: bool,
    pub power_on: bool,
    pub time_scale: String,
    pub pacing: String,
    pub date_time_epoch: Option<String>,
    pub bce_network: bool,
    pub deu_model: bool,
    pub discretes: bool,
    pub discrete_a: Option<String>,
    pub discrete_b: Option<String>,
    /// Stock forwards this to volsource_password_fd; recorded instead
    /// (see module note). Not part of the stock Options dump.
    pub tape_password_fd: Option<i32>,
    pub mmu_volume: [Option<String>; 2],
    pub mmu_model_unit: Option<String>,
    pub port_base: Option<String>,
    pub gpc_id: Option<String>,
    pub gpcs: Option<String>,
    pub mtu_model: bool,
    pub deu_bus: Option<String>,
    pub real_time: bool,
    pub rt_factor: String,
    pub rt_idle_timeout: String,
    pub rt_min_sleep_ms: String,
    pub rt_idle_poll_ms: String,
    pub barrier_us: Option<String>,
    pub barrier_spin_us: Option<String>,
    pub timing: String,
}

impl Default for Options {
    /// stock set_defaults()
    fn default() -> Self {
        Options {
            fcm_path: None,
            start: None,
            symbols: None,
            state: None,
            dump_state: None,
            snapshot_dir: None,
            resume_dir: None,
            ebcdic: false,
            trap_svc_error: true,
            halucp_svc: true,
            halucp_format_num_blanks: "5".into(),
            line_width: "132".into(),
            line_width_set: false,
            infile: (0..OPTS_NUM_CHANNELS).map(|_| None).collect(),
            outfile: (0..OPTS_NUM_CHANNELS).map(|_| None).collect(),
            max_steps: "100000".into(),
            break_addr: None,
            watch: Vec::new(),
            output_path: None,
            dump_interval: "100".into(),
            trace: false,
            verbose: false,
            interactive: false,
            watch_log: false,
            debug: false,
            source_map: None,
            fcos: false,
            ipl: false,
            power_on: false,
            time_scale: "1.0".into(),
            pacing: "burst".into(),
            date_time_epoch: None,
            bce_network: false,
            deu_model: false,
            discretes: false,
            discrete_a: None,
            discrete_b: None,
            tape_password_fd: None,
            mmu_volume: [None, None],
            mmu_model_unit: None,
            port_base: None,
            gpc_id: None,
            gpcs: None,
            mtu_model: false,
            deu_bus: None,
            real_time: false,
            rt_factor: "1".into(),
            rt_idle_timeout: "10000".into(),
            rt_min_sleep_ms: "2".into(),
            rt_idle_poll_ms: "1".into(),
            barrier_us: None,
            barrier_spin_us: None,
            timing: "poo".into(),
        }
    }
}

pub enum OptsOutcome {
    Ok(Options),
    /// stock printed to out/err and called exit(code).
    Exit { code: i32 },
}

/// JS parseInt(s,16) after stripping a leading "0x"/"0X": strtol semantics
/// (leading run of hex digits, saturating, 0 on garbage).
/// Stock `parse_hex_opt` (exposed for CLI reuse and tests).
pub fn parse_hex_opt(s: &str) -> i64 {
    let b = s.as_bytes();
    let s = if b.len() >= 2 && b[0] == b'0' && (b[1] == b'x' || b[1] == b'X') {
        &s[2..]
    } else {
        s
    };
    strtol(s.as_bytes(), 16)
}

/// stock tok_is: exact name or "name=" prefix.
fn tok_is(tok: &str, name: &str) -> Option<usize> {
    if tok.starts_with(name) {
        let rest = &tok[name.len()..];
        if rest.is_empty() || rest.starts_with('=') {
            return Some(name.len());
        }
    }
    None
}

struct Ctx<'a, O: Write, E: Write> {
    argv: &'a [String],
    out: &'a mut O,
    err: &'a mut E,
}

/// value for "--opt value" (consumes next argv) or "--opt=value"
/// (embedded); None = stock missing_value() exit(1).
fn take_value<O: Write, E: Write>(c: &mut Ctx<O, E>, i: &mut usize, tok: &str, name_len: usize) -> Option<String> {
    if tok.as_bytes().get(name_len) == Some(&b'=') { // stock reads the NUL harmlessly
        return Some(tok[name_len + 1..].to_string());
    }
    if *i + 1 >= c.argv.len() {
        let _ = writeln!(c.err, "error: option '{tok}' argument missing");
        return None;
    }
    *i += 1;
    Some(c.argv[*i].clone())
}

/// stock add_watch: spec truncated to 255 bytes, addr[:count].
fn add_watch(o: &mut Options, spec: &str) {
    let buf: Vec<u8> = spec.as_bytes().iter().copied().take(255).collect();
    let (addr_s, count) = match buf.iter().position(|&b| b == b':') {
        Some(p) => (&buf[..p], strtol(&buf[p + 1..], 10)),
        None => (&buf[..], 1),
    };
    o.watch.push(WatchSpec { addr: parse_hex_opt(std::str::from_utf8(addr_s).unwrap_or("")), count });
}

/// Parses argv exactly as stock `opts_parse` (argv[0] = program name; a
/// leading literal "run" token is skipped). Help/errors print the stock
/// text into `out`/`err`; Ok carries the filled Options.
pub fn opts_parse<O: Write, E: Write>(argv: &[String], out: &mut O, err: &mut E) -> OptsOutcome {
    let mut o = Options::default();
    let mut c = Ctx { argv, out, err };
    let mut start = 1usize;
    if start < argv.len() && argv[start] == "run" {
        start += 1;
    }
    let mut positional: [Option<String>; 2] = [None, None];
    let mut positional_count = 0usize;

    let mut i = start;
    while i < argv.len() {
        let tok = argv[i].clone();
        // each `take_value ... else return Exit(1)` mirrors missing_value
        macro_rules! tv {
            ($n:expr) => {
                match take_value(&mut c, &mut i, &tok, $n) {
                    Some(v) => v,
                    None => return OptsOutcome::Exit { code: 1 },
                }
            };
        }
        macro_rules! fail1 {
            () => {{
                return OptsOutcome::Exit { code: 1 };
            }};
        }
        if tok == "-h" || tok == "--help" {
            let _ = write!(c.out, "{HELP_TEXT}");
            return OptsOutcome::Exit { code: 0 };
        } else if let Some(n) = tok_is(&tok, "--start") {
            o.start = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--symbols") {
            o.symbols = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--dump-state") {
            o.dump_state = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--snapshot") {
            o.snapshot_dir = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--resume") {
            o.resume_dir = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--state") {
            o.state = Some(tv!(n));
        } else if tok_is(&tok, "--ebcdic").is_some() {
            o.ebcdic = true;
        } else if tok_is(&tok, "--trap-svc-error").is_some() {
            o.trap_svc_error = true;
        } else if tok_is(&tok, "--no-trap-svc-error").is_some() {
            o.trap_svc_error = false;
        } else if tok_is(&tok, "--no-halucp-svc").is_some() {
            o.halucp_svc = false;
        } else if let Some(n) = tok_is(&tok, "--halucp-format-num-blanks") {
            o.halucp_format_num_blanks = tv!(n);
        } else if let Some(n) = tok_is(&tok, "--line-width") {
            o.line_width = tv!(n);
            o.line_width_set = true;
        } else if let Some(n) = tok_is(&tok, "--max-steps") {
            o.max_steps = tv!(n);
        } else if let Some(n) = tok_is(&tok, "--break") {
            o.break_addr = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--watch") {
            let v = tv!(n);
            add_watch(&mut o, &v);
        } else if let Some(n) = tok_is(&tok, "--output") {
            o.output_path = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--dump-interval") {
            o.dump_interval = tv!(n);
        } else if tok_is(&tok, "--trace").is_some() {
            o.trace = true;
        } else if tok_is(&tok, "--no-trace").is_some() {
            o.trace = false;
        } else if tok_is(&tok, "--verbose").is_some() {
            o.verbose = true;
        } else if tok_is(&tok, "--no-verbose").is_some() {
            o.verbose = false;
        } else if tok_is(&tok, "--fcos").is_some() {
            o.fcos = true;
        } else if tok_is(&tok, "--no-fcos").is_some() {
            o.fcos = false;
        } else if let Some(n) = tok_is(&tok, "--discrete-a") {
            o.discrete_a = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--discrete-b") {
            o.discrete_b = Some(tv!(n));
        } else if tok_is(&tok, "--ipl").is_some() {
            o.ipl = true;
        } else if tok_is(&tok, "--no-ipl").is_some() {
            o.ipl = false;
        } else if tok_is(&tok, "--power-on").is_some() {
            o.power_on = true;
        } else if tok_is(&tok, "--no-power-on").is_some() {
            o.power_on = false;
        } else if tok_is(&tok, "--interactive").is_some() {
            o.interactive = true;
        } else if tok_is(&tok, "--watch-log").is_some() {
            o.watch_log = true;
        } else if tok_is(&tok, "--debug").is_some() {
            o.debug = true;
        } else if tok_is(&tok, "--no-debug").is_some() {
            o.debug = false;
        } else if let Some(n) = tok_is(&tok, "--source-map") {
            o.source_map = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--time-scale") {
            o.time_scale = tv!(n);
        } else if let Some(n) = tok_is(&tok, "--pacing") {
            o.pacing = tv!(n);
        } else if tok_is(&tok, "--real-time").is_some() {
            o.real_time = true;
        } else if let Some(n) = tok_is(&tok, "--rt-factor") {
            o.rt_factor = tv!(n);
            if strtod(o.rt_factor.as_bytes()) <= 0.0 {
                let _ = writeln!(c.err, "error: --rt-factor must be > 0 (got '{}')", o.rt_factor);
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--rt-idle-timeout") {
            o.rt_idle_timeout = tv!(n);
        } else if let Some(n) = tok_is(&tok, "--rt-min-sleep-ms") {
            o.rt_min_sleep_ms = tv!(n);
            if strtod(o.rt_min_sleep_ms.as_bytes()) < 0.0 {
                let _ = writeln!(c.err, "error: --rt-min-sleep-ms must be >= 0 (got '{}')", o.rt_min_sleep_ms);
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--rt-idle-poll-ms") {
            o.rt_idle_poll_ms = tv!(n);
            if strtod(o.rt_idle_poll_ms.as_bytes()) < 0.0 {
                let _ = writeln!(c.err, "error: --rt-idle-poll-ms must be >= 0 (got '{}')", o.rt_idle_poll_ms);
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--barrier-us") {
            o.barrier_us = Some(tv!(n));
            if strtod(o.barrier_us.as_deref().unwrap_or("").as_bytes()) < 0.0 {
                let _ = writeln!(c.err, "error: --barrier-us must be >= 0 (got '{}')", o.barrier_us.as_deref().unwrap_or_default());
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--barrier-spin-us") {
            o.barrier_spin_us = Some(tv!(n));
            if strtod(o.barrier_spin_us.as_deref().unwrap_or("").as_bytes()) < 0.0 {
                let _ = writeln!(c.err, "error: --barrier-spin-us must be >= 0 (got '{}')", o.barrier_spin_us.as_deref().unwrap_or_default());
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--timing") {
            o.timing = tv!(n);
            if o.timing != "poo" && o.timing != "pass2" {
                let _ = writeln!(c.err, "error: --timing must be \"poo\" or \"pass2\"");
                fail1!();
            }
        } else if let Some(n) = tok_is(&tok, "--date-time-epoch") {
            o.date_time_epoch = Some(tv!(n));
        } else if tok_is(&tok, "--bce-network").is_some() {
            o.bce_network = true;
        } else if tok_is(&tok, "--deu-model").is_some() {
            o.deu_model = true;
        } else if tok_is(&tok, "--discretes").is_some() {
            o.discretes = true;
        } else if let Some(n) = tok_is(&tok, "--tape-password-fd") {
            let v = tv!(n);
            o.tape_password_fd = Some(atoi(v.as_bytes()));
        } else if let Some(n) = tok_is(&tok, "--mmu-model") {
            // [unit:]volume; bare volume -> MM1 unless --mmu-unit says
            // otherwise; overflow of two volumes -> unit 2.
            let mut v = tv!(n);
            let vb = v.clone();
            let mut unit = 0i32;
            let b = vb.as_bytes();
            if !b.is_empty() && (b[0] == b'1' || b[0] == b'2') && b.len() > 1 && b[1] == b':' {
                unit = (b[0] - b'0') as i32;
                v = v[2..].to_string();
            } else if let Some(u) = &o.mmu_model_unit {
                unit = strtol(u.as_bytes(), 10) as i32;
            }
            if !(1..=2).contains(&unit) {
                unit = if o.mmu_volume[0].is_some() { 2 } else { 1 };
            }
            o.mmu_volume[(unit - 1) as usize] = Some(v);
        } else if let Some(n) = tok_is(&tok, "--mmu-unit") {
            o.mmu_model_unit = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--deu-bus") {
            o.deu_bus = Some(tv!(n));
        } else if tok_is(&tok, "--mtu-model").is_some() {
            o.mtu_model = true;
        } else if let Some(n) = tok_is(&tok, "--port-base") {
            o.port_base = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--gpcs") {
            o.gpcs = Some(tv!(n));
        } else if let Some(n) = tok_is(&tok, "--gpc-id") {
            o.gpc_id = Some(tv!(n));
        } else {
            let mut matched = false;
            for ch in 0..OPTS_NUM_CHANNELS {
                if let Some(n) = tok_is(&tok, &format!("--infile{ch}")) {
                    o.infile[ch] = Some(tv!(n));
                    matched = true;
                    break;
                }
                if let Some(n) = tok_is(&tok, &format!("--outfile{ch}")) {
                    o.outfile[ch] = Some(tv!(n));
                    matched = true;
                    break;
                }
            }
            if matched {
                i += 1;
                continue;
            }
            let tb = tok.as_bytes();
            if tb.first() == Some(&b'-') && tb.len() > 1 {
                let _ = writeln!(c.err, "error: unknown option '{tok}'");
                fail1!();
            }
            if positional_count < 2 {
                positional[positional_count] = Some(tok.clone());
            }
            positional_count += 1;
        }
        i += 1;
    }

    if positional_count == 0 {
        if o.bce_network && !o.real_time {
            let _ = write!(c.err,
                "warning: --bce-network without --real-time: the wire is paced against the wall clock but the GPC times out in simulated time, so a peripheral's reply arrives after the receive that asked for it has already expired.  A display unit will IPL forever and never show a menu.  Add --real-time.\n");
        }
        if o.resume_dir.is_none() {
            if o.mmu_volume[0].is_none() && o.mmu_volume[1].is_none() && !o.bce_network {
                let _ = write!(c.err,
                    "error: no 'fcm-file', so the bootstrap must come from a mass memory -- give --mmu-model VOLUME.mmv, or --bce-network to read a real one\n");
                return OptsOutcome::Exit { code: 1 };
            }
            if !o.discretes {
                let _ = write!(c.err,
                    "error: no 'fcm-file', so the run is driven from the crew panel -- give --discretes and press IPL, then STBY\n");
                return OptsOutcome::Exit { code: 1 };
            }
        }
        o.fcm_path = None;
        return OptsOutcome::Ok(o);
    }
    if positional_count > 1 {
        let _ = writeln!(c.err,
            "error: too many arguments for 'run'. Expected 1 argument but got {positional_count}.");
        return OptsOutcome::Exit { code: 1 };
    }
    o.fcm_path = positional[0].clone();
    OptsOutcome::Ok(o)
}
