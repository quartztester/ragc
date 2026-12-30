//! Gate test for the keystroke -> SERVICER display path: raw RFC 6455 WS
//! keystrokes (word key names, as web-dsky/index.html sends them) must
//! drive Luminary 131 SERVICER into its documented response to a program
//! select that the ROM's V37 PREMM1 table cannot satisfy.
//!
//! Stock behavior being pinned: V37E01E (key PROG 01) OPER ERRs on
//! Luminary 131 because PREMM1 lists no major mode 01/02 entry —
//! ragc-ropes/testdata/lm131r1/FRESH_START_AND_RESTART.agc:1120-1145 is
//! the keyboard-selectable table; the observed lamps are
//! `OPER ERR PROG RESTART`. The svtsim Saturn V pad checklist belongs to
//! the CMC (Comanche), not this ROM, so the OPER ERR is the CORRECT
//! answer here and is asserted, not worked around (see
//! sv5_checklist_drive.rs for the checklist-side explorer).
//!
//! Helpers are copied verbatim from sv5_checklist_drive.rs (minus the
//! launch-sim pieces) so both files parse the same /status dump.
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

fn spawn(args: &[&str], envs: &[(&str, &str)]) -> (Kill, u16) {
    let exe = env!("CARGO_BIN_EXE_ragc");
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24704")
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
    while web == 0 {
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
        }
    }
    (Kill(child), web)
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

fn scalar(body: &str, key: &str) -> f64 {
    let k = format!("\"{key}\":");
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

#[test]
fn servicer_answers_v37e01e_with_oper_err() {
    let (_k, web) = spawn(
        &["luminary131", "--dsky-web", "--dsky-web-port", "0"],
        &[("RAGC_TURBO", "1")],
    );
    let mut ws = Ws::open(web);

    // 1. ROM alive: ch10 display packets reach the bridge.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        ws.drain();
        let b = body_of(&get(web, "/status"));
        if scalar(&b, "display_packets") > 0.0 {
            break;
        }
        assert!(Instant::now() < deadline, "no ch10 display packets in 10s");
        std::thread::sleep(Duration::from_millis(100));
    }

    // 2. RSET clears the boot-residual RESTART lamp: the keystroke word
    //    0o22 on ch15 carries the hardware hard line (agc_engine.c:587-591,
    //    reached by the uplink WriteIO of SocketAPI.c:242) that clears the
    //    RestartLight flip-flop; the core-level clear is pinned by
    //    ragc-periph/tests/rset_hardline_probe.rs, and the stock SocketAPI
    //    ch7 latch (SocketAPI.c:114-118, enabled at the boot sites) keeps
    //    SERVICER alive so nothing re-lights it.
    ws.send_key("rset");
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut pre = String::new();
    loop {
        ws.drain();
        pre = lamps(&body_of(&get(web, "/status")));
        if !pre.contains("RESTART") {
            break;
        }
        assert!(Instant::now() < deadline, "RESTART lamp still lit 30s after RSET: {}", pre);
        std::thread::sleep(Duration::from_millis(100));
    }

    // 3. V37E01E over the live WS path. Digit keys are WORDS: the bridge
    //    resolves names via dsky_rs::dsky2::key_by_name; "3"/"7" are
    //    silently dropped unknown names.
    let pre_display = pre.clone();
    for k in ["verb", "three", "seven", "entr", "zero", "one", "entr"] {
        ws.send_key(k);
        std::thread::sleep(Duration::from_millis(150));
    }

    // 4a. SERVICER's stock answer to a PREMM1-less program select
    //     (FRESH_START_AND_RESTART.agc:1120-1145 has no MM 01/02):
    //     OPER ERR lit within 10 s.
    //
    //     RELAXED (measured): the PROG + RESTART lamps of the restart
    //     option flash are NOT asserted. Observed: at +10 s the stable
    //     lamp set is `[OPER ERR]` alone ("now=[OPER ERR] opcode=
    //     verb= noun="), while sv5_checklist_drive.rs caught
    //     `lamps=[OPER ERR PROG RESTART]` on a 250 ms sample right after
    //     the keys. Under RAGC_TURBO the RESTART option display lasts
    //     tens of ms of real time: a flaky transient, not a steady
    //     state. OPER ERR is the durable, honest signature of V37NONO.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut now = String::new();
    let mut changed = false;
    loop {
        ws.drain();
        let b = body_of(&get(web, "/status"));
        now = lamps(&b);
        changed |= now != pre_display
            || dump_field(&b, "OPCODE") != "  "
            || dump_field(&b, "VERB") != "  ";
        if now.contains("OPER ERR") && changed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "V37E01E never lit OPER ERR within 10s; pre=[{}] now=[{}] opcode={} verb={} noun={}",
            pre_display, now, dump_field(&b, "OPCODE"), dump_field(&b, "VERB"), dump_field(&b, "NOUN")
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // 4b. The display reacted to the keystrokes: the lamp set at the
    //     breaking snapshot differs from the post-RSET baseline (fresh
    //     restart lamps, so OPER ERR itself is the transition).
    assert!(now.contains("OPER ERR"), "OPER ERR lamp off at break: {}", now);
    assert!(scalar(&body_of(&get(web, "/status")), "uplink_frames") >= 7.0,
        "bridge must have forwarded all 7 checklist keystrokes");
}
