//! EXPLORATORY (not a gate yet): drive the svtsim Saturn V launch
//! checklist (svtsim.com/moonjs/checklist.html) against the real
//! Luminary 131 ROM + the built-in sv5 launch environment, exactly as a
//! panel user would: Enable IMU -> gyrocompass -> V37E01E -> PROG 01 ->
//! PROG 02 -> Launch -> PROG 11 -> R1 velocity.
//!
//! This test exists to find out, with printed evidence, how far the ROM
//! path actually gets on this engine; assertions are added (or the gap
//! is filed) from the observed run. Time is RAGC_SIM_TIME_SCALE=10 so
//! the 90 s gyrocompass wait costs 9 s and 704 s powered flight ~70 s.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn(args: &[&str], envs: &[(&str, &str)]) -> (Kill, u16, u16) {
    let exe = env!("CARGO_BIN_EXE_ragc");
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24703")
        .env("RUST_LOG", "warn")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let mut out = String::new();
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut buf = [0u8; 512];
    let mut s = child.stdout.take().unwrap();
    let mut web = 0u16;
    let mut sim = 0u16;
    while web == 0 || (args.iter().any(|a| a.starts_with("--launch-sim")) && sim == 0) {
        assert!(Instant::now() < deadline, "no listeners in stdout: {}", out);
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(_) => {}
        }
        for line in out.lines() {
            let l = line.trim();
            if let Some(p) = l.strip_prefix("Web DSKY listening on http://127.0.0.1:") {
                web = p.trim().parse().unwrap_or(web);
            }
            if let Some(p) = l.strip_prefix("Launch sim listening on tcp://127.0.0.1:") {
                sim = p.trim().parse().unwrap_or(sim);
            }
        }
    }
    (Kill(child), web, sim)
}

fn try_req(port: u16, req: String) -> std::io::Result<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(req.as_bytes())?;
    let mut body = String::new();
    s.read_to_string(&mut body)?;
    Ok(body)
}

fn get(port: u16, path: &str) -> String {
    try_req(port, format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")).unwrap()
}
fn post(port: u16, path: &str) -> String {
    try_req(port, format!("POST {path} HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")).unwrap()
}

fn body_of(s: &str) -> String {
    s.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default()
}

/// Parse `"dump":"VERB 37  NOUN 06  OPCODE 01\nR1 +12345\n..."` fields.
fn dump_field(status_body: &str, key: &str) -> String {
    let i = match status_body.find("\"dump\":\"") {
        Some(i) => i + 8,
        None => return String::new(),
    };
    let rest = &status_body[i..];
    let end = rest.find('"').unwrap_or(rest.len());
    let dump = rest[..end].replace("\\n", "\n");
    for line in dump.lines() {
        if line.starts_with("R") || line.starts_with("LAMPS") {
            continue;
        }
        if let Some(pos) = line.find(&format!("{key} ")) {
            return line[pos + key.len() + 1..pos + key.len() + 3].to_string();
        }
    }
    String::new()
}

/// Lit lamps from the dump's LAMPS line (empty when nothing is lit).
/// Stock names include multi-word lamps ("OPER ERR", "KEY REL", "PROG").
fn lamps(status_body: &str) -> String {
    let i = match status_body.find("\"dump\":\"") {
        Some(i) => i + 8,
        None => return String::new(),
    };
    let rest = &status_body[i..];
    let end = rest.find('"').unwrap_or(rest.len());
    let dump = rest[..end].replace("\\n", "\n");
    for line in dump.lines() {
        if line.starts_with("LAMPS") {
            return line["LAMPS".len()..].trim().to_string();
        }
    }
    String::new()
}

fn reg(status_body: &str, n: usize) -> String {
    let i = match status_body.find("\"dump\":\"") {
        Some(i) => i + 8,
        None => return String::new(),
    };
    let rest = &status_body[i..];
    let end = rest.find('"').unwrap_or(rest.len());
    let dump = rest[..end].replace("\\n", "\n");
    for line in dump.lines() {
        if line.starts_with(&format!("R{n} ")) {
            return line[3..].to_string();
        }
    }
    String::new()
}

fn scalar(body: &str, key: &str) -> f64 {
    let k = format!("\"{key}\":");
    let i = match body.find(&k) {
        Some(i) => i + k.len(),
        None => return f64::NAN,
    };
    body[i..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect::<String>().parse().unwrap_or(f64::NAN)
}

/// First number inside `"key":[n,...` (used for `att`).
fn vec0(body: &str, key: &str) -> f64 {
    let k = format!("\"{key}\":[");
    let i = match body.find(&k) {
        Some(i) => i + k.len(),
        None => return f64::NAN,
    };
    body[i..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect::<String>().parse().unwrap_or(f64::NAN)
}

struct Ws {
    sock: TcpStream,
    buf: Vec<u8>,
}
impl Ws {
    fn open(web: u16) -> Self {
        let mut sock = TcpStream::connect(("127.0.0.1", web)).unwrap();
        sock.write_all(
            b"GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
              Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        )
        .unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(250))).unwrap();
        let mut w = Self { sock, buf: Vec::new() };
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut hs: Vec<u8> = Vec::new();
        let hdr_end = loop {
            let mut b = [0u8; 512];
            match w.sock.read(&mut b) {
                Ok(0) => panic!("ws handshake closed"),
                Ok(n) => hs.extend_from_slice(&b[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => panic!("ws handshake: {}", e),
            }
            if let Some(i) = find_crlf2(&hs) {
                break i + 4;
            }
            assert!(Instant::now() < deadline, "ws handshake timeout");
        };
        w.buf.extend_from_slice(&hs[hdr_end..]);
        w
    }
    fn send_key(&mut self, k: &str) {
        let mask = [0x31, 0x22, 0x77, 0x44];
        let mut out = vec![0x81, 0x80 | k.len() as u8];
        out.extend_from_slice(&mask);
        out.extend(k.as_bytes().iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.sock.write_all(&out).unwrap();
    }
    fn drain(&mut self) {
        let mut b = [0u8; 8192];
        match self.sock.read(&mut b) {
            Ok(n) => self.buf.extend_from_slice(&b[..n]),
            _ => {}
        }
    }
}

fn find_crlf2(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n")
}

// Exploratory tracker for the AGC-side checklist gap (PROG 01 select ->
// OPER ERR/PROG/RESTART from SERVICER; see issue filed with this commit).
// `#[ignore]`d: currently ~5 min wall time and asserts nothing yet — run
// deliberately with `cargo test --test sv5_checklist_drive -- --ignored
// --nocapture` for the PROBE transcript.
#[ignore = "exploratory: tracks Luminary PROG-select OPER ERR under launch-sim; run with --ignored --nocapture"]
// Exploratory checklist drive (svtsim Saturn V pad sequence). Kept out
// of the default gate: it is a ~5 min evidence run, invoke with
//   cargo test --release -p ragc --test sv5_checklist_drive -- --ignored --nocapture
#[ignore = "exploratory svtsim checklist drive (~5 min evidence run)"]
#[test]
fn sv5_checklist_drive() {
    // The Saturn V pad checklist (P01 -> P02 gyrocompass -> P11) is the
    // CMC workflow: COMANCHE055 (Colossus 2A), NOT Luminary 131. L131's
    // PREMM1 keyboard table (ragc-ropes/testdata/lm131r1/
    // FRESH_START_AND_RESTART.agc:1120-1145) has no MM 01/02 entry, so
    // V37E01E OPER ERRs there by design. Colossus source is not in-repo
    // (only the binary ragc-ropes/res/COMANCHE055.ROM), so whether its
    // PREMM table offers MM 01/02/11 is decided empirically here.
    let (_k, web, sim) = spawn(
        &["comanche055", "--dsky-web", "--dsky-web-port", "0",
          "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    eprintln!("PROBE web={web} sim={sim}");
    let mut ws = Ws::open(web);

    // Baseline display (SERVICER idle).
    std::thread::sleep(Duration::from_secs(3));
    let b = body_of(&get(web, "/status"));
    eprintln!("PROBE baseline: OPCODE={} VERB={} NOUN={} display_packets={} uplink_frames={} lamps=[{}]",
        dump_field(&b, "OPCODE"), dump_field(&b, "VERB"), dump_field(&b, "NOUN"),
        scalar(&b, "display_packets"), scalar(&b, "uplink_frames"), lamps(&b));

    // Boot-residual RESTART/KEY REL lamps: press RSET (bridge key name
    // "rset", dsky-rs/src/dsky2.rs:298 Key::Reset) and log what remains.
    ws.send_key("rset");
    std::thread::sleep(Duration::from_millis(500));
    let b = body_of(&get(web, "/status"));
    eprintln!("PROBE after-rset: OPCODE={} VERB={} NOUN={} uplink_frames={} lamps=[{}]",
        dump_field(&b, "OPCODE"), dump_field(&b, "VERB"), dump_field(&b, "NOUN"),
        scalar(&b, "uplink_frames"), lamps(&b));

    // Step 1: Enable IMU, then follow the moonjs checklist order with
    // lamp gates: NO ATT must go out (platform erected/aligned) BEFORE
    // the V37E01E PROG-select keys are pressed. Cap 120 s; non-fatal.
    let b = body_of(&get(web, "/status"));
    eprintln!("PROBE pre-imu lamps=[{}]", lamps(&b));
    post(web, "/launchsim/enable-imu");
    let mut no_att_seen = lamps(&b).contains("NO ATT");
    let mut no_att_off = !no_att_seen;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut last_lamps = String::new();
    while Instant::now() < deadline && !no_att_off {
        let b = body_of(&get(web, "/status"));
        let l = lamps(&b);
        if l != last_lamps {
            eprintln!("PROBE imu lamps=[{}]", l);
            last_lamps = l.clone();
        }
        no_att_seen |= l.contains("NO ATT");
        if no_att_seen && !l.contains("NO ATT") {
            no_att_off = true;
            eprintln!("PROBE NO ATT extinguished after Enable IMU");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("PROBE gate A: no_att_seen={no_att_seen} no_att_off={no_att_off}");

    // Step 2: V37E01E (key PROG 01). Gyrocompassing on the real AGC (and
    // in moonjs) is ROM-driven: PROG 01 hands over to PROG 02, which
    // slews the platform to pitch ~90 through the CDU command cells the
    // sim consumes in pump() — so the keys must come BEFORE any attitude
    // is expected.
    // The WS bridge resolves key NAMES via dsky_rs::dsky2::key_by_name:
    // digits are WORDS ("three", not "3"); unknown names are dropped.
    // Note: blank VERB/NOUN while the ch163 flash bit is set is the stock
    // VN-flash behavior, not a dead keyroll.
    for k in ["verb", "three", "seven", "entr", "zero", "one", "entr"] {
        ws.send_key(k);
        std::thread::sleep(Duration::from_millis(150));
    }
    // Settled stock flow (c055_pro_start.rs): V37E01E selects (no OPER
    // ERR: MM 01 is in c055's PREMM1 table), and PROG 01 starts on the
    // ch32 PRO discrete — press PRO (key "pro") after a short settle.
    std::thread::sleep(Duration::from_millis(1500));
    ws.send_key("pro");
    std::thread::sleep(Duration::from_millis(2000));
    ws.send_key("prorel");
    // Diagnostic A: did the keystrokes reach the AGC? uplink_frames is
    // the bridge's forwarded-frame counter; VERB/NOUN flash is the DSKY
    // side of the same event.
    let b = body_of(&get(web, "/status"));
    eprintln!("PROBE after-keys: uplink_frames={} display_packets={} VERB={} NOUN={} OPCODE={} lamps=[{}]",
        scalar(&b, "uplink_frames"), scalar(&b, "display_packets"),
        dump_field(&b, "VERB"), dump_field(&b, "NOUN"), dump_field(&b, "OPCODE"), lamps(&b));

    // First number inside `"key":[n,...` (used for `att`).
    let json_arr = |body: &str, key: &str| -> String {
        let k = format!("\"{key}\":[");
        match body.find(&k) {
            Some(i) => {
                let r = &body[i + k.len()..];
                r[..r.find(']').unwrap_or_default()].to_string()
            }
            None => String::new(),
        }
    };

    // Steps 3+4: log every VERB/NOUN/OPCODE change (PROG 01 -> 02) and
    // watch att[0] climb toward 90, up to 180 s. Non-fatal: a stall is
    // reported, never a panic — the point is how far the ROM path gets.
    let mut seen = std::collections::BTreeSet::new();
    let mut last_vno = String::new();
    let mut op01 = false;
    let mut op02 = false;
    let mut gyro = false;
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline && !gyro {
        ws.drain();
        let sb = body_of(&get(web, "/launchsim/state"));
        let pitch = vec0(&sb, "att");
        if pitch > 88.0 {
            gyro = true;
            break;
        }
        let b = body_of(&get(web, "/status"));
        let op = dump_field(&b, "OPCODE");
        let vno = format!("{} {} {}", dump_field(&b, "VERB"), dump_field(&b, "NOUN"), op);
        if vno != last_vno {
            last_vno = vno.clone();
            seen.insert(op.clone());
            eprintln!("PROBE change: OPCODE={op} VERB={} NOUN={} R1={} uplink_frames={} lamps=[{}] att0={pitch}",
                dump_field(&b, "VERB"), dump_field(&b, "NOUN"), reg(&b, 1),
                scalar(&b, "uplink_frames"), lamps(&b));
        }
        op01 |= op == "01";
        op02 |= op == "02";
        std::thread::sleep(Duration::from_millis(250));
    }
    // Diagnostic A/B/C: NO ATT gate, PROG 01 -> 02 advance, pitch->90.
    eprintln!("PROBE gate A: no_att_off={no_att_off}");
    eprintln!("PROBE gate B: op01={op01} op02={op02} seen={seen:?}");
    let sb = body_of(&get(web, "/launchsim/state"));
    if gyro {
        eprintln!("PROBE gyrocompassed: att0={}", vec0(&sb, "att"));
    } else {
        let b = body_of(&get(web, "/status"));
        eprintln!("PROBE no-gyrocompass: att=[{}] opcode={} launched={}",
            json_arr(&sb, "att"), dump_field(&b, "OPCODE"),
            sb.contains("\"launched\":true"));
    }

    // Step 5: Launch; log OPCODE 11 sightings and R1/R2/R3 changes for
    // 120 s (704 s powered flight at scale 10 ~ 70 s).
    post(web, "/launchsim/launch");
    let mut op11 = false;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut last_r = String::new();
    while Instant::now() < deadline {
        ws.drain();
        let b = body_of(&get(web, "/status"));
        let op = dump_field(&b, "OPCODE");
        if op == "11" && !op11 {
            op11 = true;
            eprintln!("PROBE OPCODE=11 sighted: R1={} VERB={} NOUN={}",
                reg(&b, 1), dump_field(&b, "VERB"), dump_field(&b, "NOUN"));
        }
        let r = format!("{}|{}|{}", reg(&b, 1), reg(&b, 2), reg(&b, 3));
        if !last_r.is_empty() && r != last_r {
            eprintln!("PROBE R1 moving: {last_r} -> {r} (op={op})");
        }
        if r != "||" {
            last_r = r;
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    // Extra check: 60 s of pure display-activity watch (any opcode) —
    // does the DSKY update at all once the environment is flying?
    let mut act_last = String::new();
    let mut act = false;
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        ws.drain();
        let b = body_of(&get(web, "/status"));
        let r1 = reg(&b, 1);
        if !act_last.is_empty() && r1 != act_last {
            act = true;
            eprintln!("PROBE display activity: R1 {act_last} -> {r1} (op={} lamps=[{}])",
                dump_field(&b, "OPCODE"), lamps(&b));
        }
        if !r1.is_empty() {
            act_last = r1;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    eprintln!("PROBE display activity after launch: {act}");

    // Step 6: final evidence for every diagnostic question.
    let b = body_of(&get(web, "/status"));
    let stb = body_of(&get(web, "/launchsim/state"));
    let stage = stb
        .split_once("\"stage\":\"")
        .map(|x| x.1.chars().take(5).collect::<String>())
        .unwrap_or_default();
    eprintln!("PROBE final: op11={op11} launched={} OPCODE={} VERB={} NOUN={} met={} stage={} R1={} R2={} R3={} att=[{}] flight=[{}]",
        stb.contains("\"launched\":true"), dump_field(&b, "OPCODE"),
        dump_field(&b, "VERB"), dump_field(&b, "NOUN"),
        scalar(&b, "met"), stage,
        reg(&b, 1), reg(&b, 2), reg(&b, 3),
        json_arr(&stb, "att"), json_arr(&stb, "flight"));
}
