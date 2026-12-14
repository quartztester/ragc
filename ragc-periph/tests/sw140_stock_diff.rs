//! Batch sw-140 (tracker #48 row 1 'yaACA + yaACA2 + yaDEDA2 +
//! yaTelemetry + MessageBox + sterm'): 0-diff stream goldens of the ported
//! cores vs the stock-linked oracles in `ragc-periph/oracle/`.
//!
//!   yaACA      stock yaACA.c VERBATIM (fake allegro.h shim; probe scripts
//!              joy[].pos ticks + stages yaACA-0.cfg)          -> aca1_basic
//!   yaACA2     stock yaACA2.cpp VERBATIM (fake wx shim; OnInit +
//!              per-tick Notify via fake wxTimer::Fire)        -> aca2_basic
//!   yaTelemetry framing/signature transcription + VERBATIM stock
//!              ParseIoPacket/FormIoPacket                     -> telemetry_basic
//!
//! yaDEDA2 shares its entire protocol FSM with the sw-139 `deda` port
//! (token-level proof in NOTES-PERIPH.md) — covered by the existing
//! `deda_stock_stream_diff`, no new golden.  MessageBox and sterm are
//! document-skipped pure-GUI shells (evidence in NOTES-PERIPH.md).
//!
//! Golden contract columns identical to sw139 (`O <ch> <val>` octal
//! output-twin lines, verbatim stdout/label lines); goldens were generated
//! by oracle/build.sh runs (preamble stripped at the documented marker).

use ragc_periph::aca1::{Aca1, Aca1Event, DEFAULT_PORT};
use ragc_periph::aca2::{Aca2, Aca2Event, JoySpec};
use ragc_periph::telemetry::{clip_print, Telemetry, TelemetryEvent};
use std::fmt::Write as _;
use std::fs;

fn golden(name: &str) -> String {
    let path = format!("{}/tests/golden/{}", env!("CARGO_MANIFEST_DIR"), name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing golden {}: {}", path, e))
}

/// Literal port of stock FormIoPacket (same replica as sw139 tests).
fn form_io_packet(channel: i32, value: i32) -> [u8; 4] {
    let ch = channel;
    let v = value;
    [
        (ch >> 3) as u8,
        (0x40 | ((ch << 3) & 0x38) | ((v >> 12) & 0x07)) as u8,
        (0x80 | ((v >> 6) & 0x3F)) as u8,
        (0xC0 | (v & 0x3F)) as u8,
    ]
}

/// Literal port of stock ParseIoPacket (0x1F channel aliasing; see sw139).
fn parse_io_packet(p: &[u8; 4]) -> Option<(i32, i32)> {
    let p = [p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32];
    if p[0] & 0xc0 != 0x00
        || p[1] & 0xc0 != 0x40
        || p[2] & 0xc0 != 0x80
        || p[3] & 0xc0 != 0xc0
    {
        return None;
    }
    let ch = ((p[0] & 0x1F) << 3) | ((p[1] >> 3) & 7);
    let val = ((p[1] << 12) & 0x7000) | ((p[2] << 6) & 0x0FC0) | (p[3] & 0x003F);
    Some((ch, val))
}

fn emit_io(out: &mut String, channel: u16, value: u16) {
    let pkt = form_io_packet(channel as i32, value as i32);
    match parse_io_packet(&pkt) {
        Some((ch, val)) => writeln!(out, "O {:04o} {:06o}", ch, val).unwrap(),
        None => write!(out, "O BAD {:02x}{:02x}{:02x}{:02x}\n", pkt[0], pkt[1], pkt[2], pkt[3]).unwrap(),
    }
}

/// Split a golden .in into (cfg-section lines without the `CFG ` prefix and
/// trailing `.`, remaining payload lines).
fn split_cfg(input: &str) -> (String, Vec<String>) {
    let mut cfg = String::new();
    let mut rest = Vec::new();
    let mut in_cfg = false;
    for line in input.lines() {
        if let Some(l) = line.strip_prefix("CFG ") {
            cfg.push_str(l);
            cfg.push('\n');
            in_cfg = true;
            continue;
        }
        if in_cfg && line == "." {
            in_cfg = false;
            continue;
        }
        rest.push(line.to_string());
    }
    (cfg, rest)
}

// ----------------------------------------------------------------- ACA1

#[test]
fn aca1_stock_stream_diff() {
    let input = golden("aca1_basic.in");
    let (cfg, rest) = split_cfg(&input);
    let ticks: Vec<[i32; 3]> = rest
        .iter()
        .filter_map(|l| {
            let f: Vec<i32> = l
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if f.len() == 3 {
                Some([f[0], f[1], f[2]])
            } else {
                None
            }
        })
        .collect();

    let mut m = Aca1::default();
    // Stock GetParameters(): the staged yaACA-0.cfg exists (probe CWD).
    m.load_cfg(cfg.as_bytes());

    let mut out = String::new();
    let mut joy = ragc_periph::aca1::JoyPos::default();
    let mut ev = |e: Aca1Event| match e {
        Aca1Event::Io { channel, value } => emit_io(&mut out, channel, value),
        Aca1Event::Display {
            s_roll,
            s_pitch,
            s_yaw,
            t_roll,
            t_pitch,
            t_yaw,
        } => write!(
            out,
            "\rRoll={:+04} ({:+03})   Pitch={:+04} ({:+03})   Yaw={:+04} ({:+03})",
            s_roll, t_roll, s_pitch, t_pitch, s_yaw, t_yaw
        )
        .unwrap(),
        Aca1Event::Connected(fd) => {
            // CONNECT line = probe CallSocket shim artifact.
            write!(out, "CONNECT {}\n", DEFAULT_PORT).unwrap();
            write!(out, "\nConnection to server established on socket {}\n", fd).unwrap();
        }
    };

    // Stock main(): PrintJoy() once pre-loop (raw all zero).
    m.print_joy(&joy, &mut ev);
    // Stock while(1): nanosleep(applies tick) -> poll -> PrintJoy -> PulseACA.
    for t in &ticks {
        joy.pos[0][0] = t[0];
        joy.pos[0][1] = t[1];
        joy.pos[1][0] = t[2];
        m.print_joy(&joy, &mut ev);
        m.pulse_aca(|| 42, &mut ev);
    }
    writeln!(out, "DONE ticks={}", ticks.len()).unwrap();

    assert_eq!(golden("aca1_basic.out"), out, "aca1 stock-stream diff");
}

// ----------------------------------------------------------------- ACA2

#[test]
fn aca2_stock_stream_diff() {
    let input = golden("aca2_basic.in");
    let (cfg, rest) = split_cfg(&input);
    let mut spec = JoySpec {
        ok: true,
        x_min: -1000,
        x_max: 1000,
        y_min: -1000,
        y_max: 1000,
        has_z: true,
        z_min: -1000,
        z_max: 1000,
        has_u: false,
        u_min: 0,
        u_max: 0,
        has_v: false,
        v_min: 0,
        v_max: 0,
        has_rudder: false,
        r_min: 0,
        r_max: 0,
        has_pov: false,
    };
    struct Tick {
        nojoy: bool,
        raw: [i32; 6],
    }
    let mut ticks: Vec<Tick> = Vec::new();
    for l in &rest {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(args) = l.strip_prefix("JOY ") {
            let f: Vec<i32> = args
                .split_whitespace()
                .map(|s| s.parse::<i32>().unwrap_or(0))
                .collect();
            if f.len() == 18 {
                spec = JoySpec {
                    ok: f[0] != 0,
                    x_min: f[1],
                    x_max: f[2],
                    y_min: f[3],
                    y_max: f[4],
                    has_z: f[5] != 0,
                    z_min: f[6],
                    z_max: f[7],
                    has_u: f[8] != 0,
                    u_min: f[9],
                    u_max: f[10],
                    has_v: f[11] != 0,
                    v_min: f[12],
                    v_max: f[13],
                    has_rudder: f[14] != 0,
                    r_min: f[15],
                    r_max: f[16],
                    has_pov: f[17] != 0,
                };
            }
            continue;
        }
        let nojoy = l.starts_with('N');
        let args = if nojoy { &l[1..] } else { l };
        let f: Vec<i32> = args
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if f.len() == 6 {
            ticks.push(Tick {
                nojoy,
                raw: [f[0], f[1], f[2], f[3], f[4], f[5]],
            });
        }
    }

    let mut m = Aca2::default();
    m.load_cfg(cfg.as_bytes());

    let mut out = String::new();
    for t in &ticks {
        let sp = if t.nojoy {
            JoySpec {
                ok: false,
                ..spec
            }
        } else {
            spec
        };
        m.notify(Some(sp), t.raw, || 42, |e| match e {
            Aca2Event::ModelLabel(s) => writeln!(out, "L {}", s).unwrap(),
            Aca2Event::RollLabel(v) => writeln!(out, "L {}", v).unwrap(),
            Aca2Event::PitchLabel(v) => writeln!(out, "L {}", v).unwrap(),
            Aca2Event::YawLabel(v) => writeln!(out, "L {}", v).unwrap(),
            Aca2Event::StatusConnected => writeln!(out, "L Connected to yaAGC").unwrap(),
            Aca2Event::StatusWaiting => {
                writeln!(out, "L Waiting for connection to yaAGC ...").unwrap()
            }
            Aca2Event::Connected(fd) => {
                write!(out, "CONNECT {}\n", DEFAULT_PORT).unwrap();
                writeln!(out, "yaACA2 is connected, socket={}.", fd).unwrap();
            }
            Aca2Event::Io { channel, value } => emit_io(&mut out, channel, value),
        });
    }
    writeln!(out, "DONE ticks={}", ticks.len()).unwrap();

    assert_eq!(golden("aca2_basic.out"), out, "aca2 stock-stream diff");
}

// ------------------------------------------------------------ TELEMETRY

#[test]
fn telemetry_stock_stream_diff() {
    let input = golden("telemetry_basic.in");
    let mut t = Telemetry::new();
    let mut out = String::new();
    for line in input.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut ev = |e: TelemetryEvent| match e {
            TelemetryEvent::Io {
                channel,
                value,
                u_bit,
            } => writeln!(out, "O {:04o} {:06o} u{}", channel, value, u_bit).unwrap(),
            TelemetryEvent::Dispatch { channel, value } => {
                writeln!(out, "D {:04o} {:06o}", channel, value).unwrap()
            }
            TelemetryEvent::IoError(n) => writeln!(out, "E {}", n).unwrap(),
        };
        if let Some(args) = l.strip_prefix('P') {
            let f: Vec<&str> = args.split_whitespace().collect();
            if f.len() == 2 {
                let ch = i32::from_str_radix(f[0], 8).unwrap();
                let val = i32::from_str_radix(f[1], 8).unwrap();
                for b in form_io_packet(ch, val).iter() {
                    t.feed_byte(*b, &mut ev);
                }
            }
        } else if let Some(args) = l.strip_prefix('X') {
            for s in args.split_whitespace() {
                t.feed_byte(s.parse::<u8>().unwrap(), &mut ev);
            }
        }
    }
    writeln!(
        out,
        "DONE errors={} pending={}",
        t.io_error_count(),
        t.pending()
    )
    .unwrap();

    assert_eq!(golden("telemetry_basic.out"), out, "telemetry stock-stream diff");
}

/// Stock `MainFrameClass::Print()` clipping: transcription unit checks
/// (pure geometry, oracle-free; each case from the stock branches).
#[test]
fn telemetry_print_clipping() {
    // Fully on-screen.
    assert_eq!(clip_print(10, 0, 5), Some((10, 5)));
    // Row off-screen.
    assert_eq!(clip_print(0, 51, 5), None);
    assert_eq!(clip_print(0, -1, 5), None);
    // Right edge clipped: x=118, len=10 -> 3 chars fit (COLS=121).
    assert_eq!(clip_print(118, 3, 10), Some((118, 3)));
    // Completely off-screen right.
    assert_eq!(clip_print(121, 3, 4), None);
    // Negative x: string starting at -3, len 7 -> right part 4 chars at 0.
    assert_eq!(clip_print(-3, 3, 7), Some((0, 4)));
    // Completely off-screen left (xend <= 0).
    assert_eq!(clip_print(-10, 3, 10), None);
    // Zero-length string exactly at COLS slips the `xend > COLS` guard:
    // stock quirk, it "prints" off-screen (stock X=COLS, Length=0).
    assert_eq!(clip_print(121, 0, 0), Some((121, 0)));
    assert_eq!(clip_print(120, 0, 0), Some((120, 0)));
}
