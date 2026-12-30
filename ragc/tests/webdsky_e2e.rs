//! End-to-end: boot the validation ROM with `--dsky-web` on an ephemeral
//! port, GET / for the embedded panel, do a raw RFC 6455 handshake, read
//! telemetry snapshots, uplink a VERB key and assert it reaches the
//! engine's DSKY keypress path (`Keypress: 21` on stderr — logged only
//! when a channel-0o15 packet lands on the DSKY socket, so it is a
//! causal proof of browser -> WS -> bridge -> engine), and that the
//! display state machine reacts to the telemetry stream (ch10 packets
//! applied, snapshot frames streaming). All headless: raw TCP only.
//!
//! NOTE: the validation ROM writes its DSKY display (NOUN 00 / OPCODE 77)
//! at startup and then only toggles lamps; it does not echo keystrokes to
//! the display, which is why the keystroke assertion targets the engine's
//! keypress interrupt rather than a display change.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn get(port: u16, path: &str) -> String {
    let mut last = None;
    for _ in 0..10 {
        match try_get(port, path) {
            Ok(b) => return b,
            Err(e) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    panic!("GET {}: {}", path, last.unwrap());
}

fn try_get(port: u16, path: &str) -> std::io::Result<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(format!("GET {} HTTP/1.1\r\nHost: x\r\n\r\n", path).as_bytes())?;
    let mut body = String::new();
    s.read_to_string(&mut body)?; // Connection: close ends it
    Ok(body)
}

fn try_post(port: u16, path: &str, body: &str) -> std::io::Result<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(
        format!(
            "POST {} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            path,
            body.len(),
            body
        )
        .as_bytes(),
    )?;
    let mut resp = String::new();
    s.read_to_string(&mut resp)?;
    Ok(resp)
}

/// Read one unmasked server text frame.
fn ws_read(s: &mut TcpStream) -> Vec<u8> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).unwrap();
    assert_eq!(h[0] & 0x0f, 0x1, "expected text frame");
    let mut len = (h[1] & 0x7f) as usize;
    if len == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b).unwrap();
        len = u16::from_be_bytes(b) as usize;
    }
    let mut p = vec![0u8; len];
    s.read_exact(&mut p).unwrap();
    p
}

/// Send one masked client text frame (RFC 6455 5.3).
fn ws_send(s: &mut TcpStream, text: &str) {
    let mask = [0x31, 0x22, 0x77, 0x44];
    let mut out = vec![0x81, 0x80 | text.len() as u8];
    out.extend_from_slice(&mask);
    out.extend(text.as_bytes().iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&out).unwrap();
}

/// Open a raw RFC 6455 client handshake on /ws, return the upgraded socket
/// plus the response headers (for accept-key assertions).
fn ws_client(port: u16, nonce: &str) -> (TcpStream, String) {
    let mut ws = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // Broadcast frames are edge-triggered (only on panel change), so the
    // first frame after the connect snapshot can wait on ROM boot. The
    // display-packet step below already allows 60 s for that; a loaded CI
    // runner once exceeded 30 s, so the socket must outlive that window.
    ws.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    ws.write_all(
        format!(
            "GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            nonce
        )
        .as_bytes(),
    )
    .unwrap();
    // Read headers one byte at a time so no frame bytes are swallowed.
    let mut hs = String::new();
    {
        let mut b = [0u8; 1];
        while !hs.ends_with("\r\n\r\n") {
            ws.read_exact(&mut b).unwrap();
            hs.push(b[0] as char);
            assert!(hs.len() < 4096, "handshake header overflow");
        }
    }
    assert!(hs.starts_with("HTTP/1.1 101"), "{}", hs);
    (ws, hs)
}

/// Read frames until one contains `needle` (or panic at deadline).
fn ws_read_until(ws: &mut TcpStream, needle: &str, what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(Instant::now() < deadline, "no frame containing {:?} on {} in 30s", needle, what);
        let f = String::from_utf8(ws_read(ws)).unwrap();
        if f.contains(needle) {
            return f;
        }
    }
}

fn status_u64(port: u16, field: &str) -> u64 {
    let body = get(port, "/status");
    let key = format!("\"{}\":", field);
    let i = body.find(&key).expect("status field") + key.len();
    body[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap()
}

/// Minimal strict JSON validator (no serde in this workspace, by design):
/// recursive-descent over the value grammar, RFC 8259 structure only.
/// Enough to prove /checklists.json parses; values are skipped, not kept.
fn json_valid(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    fn ws(b: &[u8], i: &mut usize) {
        while *i < b.len() && (b[*i] as char).is_ascii_whitespace() {
            *i += 1;
        }
    }
    fn string(b: &[u8], i: &mut usize) -> bool {
        if *i >= b.len() || b[*i] != b'"' {
            return false;
        }
        *i += 1;
        while *i < b.len() {
            match b[*i] {
                b'"' => {
                    *i += 1;
                    return true;
                }
                b'\\' => *i += 1,
                _ => {}
            }
            *i += 1;
        }
        false
    }
    fn value(b: &[u8], i: &mut usize) -> bool {
        ws(b, i);
        if *i >= b.len() {
            return false;
        }
        match b[*i] {
            b'{' => {
                *i += 1;
                ws(b, i);
                if b[*i] == b'}' {
                    *i += 1;
                    return true;
                }
                loop {
                    ws(b, i);
                    if !string(b, i) {
                        return false;
                    }
                    ws(b, i);
                    if *i >= b.len() || b[*i] != b':' {
                        return false;
                    }
                    *i += 1;
                    if !value(b, i) {
                        return false;
                    }
                    ws(b, i);
                    match b.get(*i) {
                        Some(b',') => *i += 1,
                        Some(b'}') => {
                            *i += 1;
                            return true;
                        }
                        _ => return false,
                    }
                }
            }
            b'[' => {
                *i += 1;
                ws(b, i);
                if b[*i] == b']' {
                    *i += 1;
                    return true;
                }
                loop {
                    if !value(b, i) {
                        return false;
                    }
                    ws(b, i);
                    match b.get(*i) {
                        Some(b',') => *i += 1,
                        Some(b']') => {
                            *i += 1;
                            return true;
                        }
                        _ => return false,
                    }
                }
            }
            b'"' => string(b, i),
            b't' | b'f' | b'n' => {
                let lit: &[u8] = match b[*i] {
                    b't' => b"true",
                    b'f' => b"false",
                    _ => b"null",
                };
                if b[*i..].starts_with(lit) {
                    *i += lit.len();
                    true
                } else {
                    false
                }
            }
            b'-' | b'0'..=b'9' => {
                if b[*i] == b'-' {
                    *i += 1;
                }
                let start = *i;
                while *i < b.len() && (b[*i] as char).is_ascii_digit() {
                    *i += 1;
                }
                if *i == start {
                    return false;
                }
                if *i < b.len() && (b[*i] == b'.' || b[*i] == b'e' || b[*i] == b'E') {
                    *i += 1;
                    if *i < b.len() && (b[*i] == b'+' || b[*i] == b'-') {
                        *i += 1;
                    }
                    let s2 = *i;
                    while *i < b.len() && (b[*i] as char).is_ascii_digit() {
                        *i += 1;
                    }
                    if *i == s2 {
                        return false;
                    }
                }
                true
            }
            _ => false,
        }
    }
    value(b, &mut i) && {
        ws(b, &mut i);
        i == b.len()
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "validation ROM hits a pre-existing debug-profile overflow in ragc-core arith.rs:614; run with --release"
)]
fn web_dsky_end_to_end() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ragc"))
        .args(["validation", "--dsky-web", "--dsky-web-port", "0"])
        .env("RAGC_TURBO", "1")
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24702")
        // Only the DSKY socket logger: `Keypress: 21` is emitted exactly
        // when a ch-0o15 packet lands on the engine socket. Full debug
        // would flood 100k+ lines/s and starve the HTTP threads.
        .env("RUST_LOG", "warn,ragc_periph::vagc::dsky=debug")
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut guard = Kill(child);
    let child = &mut guard.0;

    // Stream stderr: extract the ephemeral web port and watch (causally,
    // after the WS keystroke) for the engine-side keypress log.
    use std::sync::Arc;
    let port = Arc::new(AtomicU16::new(0));
    let keypress = Arc::new(AtomicBool::new(false));
    let keypress_count = Arc::new(AtomicU64::new(0));
    let panicked = Arc::new(AtomicBool::new(false));
    {
        // stdout: the println! listening line (port). stderr: engine logs.
        let out = child.stdout.take().unwrap();
        let p = port.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(out);
            let mut line = String::new();
            const MARK: &str = "Web DSKY listening on http://127.0.0.1:";
            while reader.read_line(&mut line).unwrap() > 0 {
                if let Some(i) = line.find(MARK) {
                    if let Ok(pp) = line[i + MARK.len()..].trim().parse::<u16>() {
                        p.store(pp, Ordering::SeqCst);
                    }
                }
                line.clear();
            }
        });
        let rd = child.stderr.take().unwrap();
        let (keypress, keypress_count, panicked) =
            (keypress.clone(), keypress_count.clone(), panicked.clone());
        std::thread::spawn(move || {
            let mut reader = BufReader::new(rd);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 {
                if line.contains("Keypress: 21") {
                    keypress.store(true, Ordering::SeqCst);
                    keypress_count.fetch_add(1, Ordering::SeqCst);
                }
                if line.contains("panicked") {
                    panicked.store(true, Ordering::SeqCst);
                }
                line.clear();
            }
        });
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    let port = loop {
        let p = port.load(Ordering::SeqCst);
        assert!(!panicked.load(Ordering::SeqCst), "ragc panicked on startup");
        if p != 0 {
            break p;
        }
        assert!(Instant::now() < deadline, "no 'Web DSKY listening' line in 60s");
        std::thread::sleep(Duration::from_millis(50));
    };

    // 1) HTTP GET / serves the embedded panel.
    let page = get(port, "/");
    assert!(page.starts_with("HTTP/1.1 200 OK"));
    assert!(page.contains("<!DOCTYPE html"));
    assert!(page.contains("APOLLO DSKY"));
    assert!(page.contains("/ws"), "panel must open the bridge");
    assert!(
        page.contains("siravan/moonjs"),
        "panel must carry the moonjs/yaDSKY attribution footer"
    );
    assert!(
        page.contains("/checklists.json"),
        "panel must wire the checklist tab"
    );

    // 1b) GET /checklists.json serves the embedded curated checklists
    //     (issue #58) and the body is valid JSON with cited steps.
    let ck = get(port, "/checklists.json");
    assert!(ck.starts_with("HTTP/1.1 200 OK"), "checklists route: {}", &ck[..40.min(ck.len())]);
    assert!(ck.contains("Content-Type: application/json"));
    let ck_body = ck.splitn(2, "\r\n\r\n").nth(1).expect("checklists body");
    assert!(json_valid(ck_body), "checklists.json must parse as JSON");
    assert!(ck_body.contains("V37E01"), "V37E01 prelaunch checklist missing");
    assert!(ck_body.contains("PTC-ADAPT"), "PTC-ADAPT self-test checklist missing");
    assert!(ck_body.contains("svtsim.com/moonjs/checklist.html"), "svtsim citation missing");
    assert!(
        ck_body.matches("\"text\":").count() == ck_body.matches("\"source\":").count(),
        "every checklist step must carry a source"
    );
    // Issue #63 follow-up B: every checklist entry names the program it
    // must run on. The Saturn V pad chain (V37E01E -> P01 -> P02 -> P11)
    // is the CMC's: Comanche055 takes the program select while Luminary
    // 131 stock-rejects it (no MM 01 in PREMM1 — dsky_keys_e2e); the
    // PTC-ADAPT ground procedure states null explicitly — no AGC program
    // applies to a yaLVDC test.
    assert_eq!(
        ck_body.matches("\"program\"").count(),
        ck_body.matches("\"title\"").count(),
        "every checklist entry must carry a program field"
    );
    assert!(
        ck_body.contains("\"program\": \"comanche055\""),
        "the launch checklist must require Comanche 055 (CM): {}",
        &ck_body[..ck_body.len().min(200)]
    );

    // 2) Raw RFC 6455 handshake on /ws (fixed key, §1.3 expected accept).
    let (mut ws, hs) = ws_client(port, "dGhlIHNhbXBsZSBub25jZQ==");
    assert!(
        hs.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "handshake accept mismatch: {}",
        hs
    );

    // 3) At least 3 telemetry snapshot frames stream down.
    for i in 0..3 {
        let f = ws_read(&mut ws);
        let t = String::from_utf8(f).unwrap();
        assert!(t.starts_with("{\"r\":["), "frame {}: {}", i, t);
    }

    // 4) The display state machine reacted to the telemetry stream: the
    //    validation ROM drives ch10 (NOUN 00 / OPCODE 77) at startup.
    let deadline = Instant::now() + Duration::from_secs(60);
    while status_u64(port, "display_packets") == 0 {
        assert!(Instant::now() < deadline, "no ch10 display packets seen");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(get(port, "/status").contains("OPCODE 77"), "display state machine missed ROM output");

    // 5) Uplink VERB + PRO over the WS: the bridge must forward them to the
    //    engine DSKY socket and the engine must take the keypress.
    ws_send(&mut ws, "verb");
    ws_send(&mut ws, "pro");
    ws_send(&mut ws, "prorel");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !keypress.load(Ordering::SeqCst) || status_u64(port, "uplink_frames") < 3 {
        assert!(Instant::now() < deadline, "VERB keystroke never reached the engine keypress path");
        std::thread::sleep(Duration::from_millis(100));
    }

    // 6) WS is still streaming post-keypress.
    let f = String::from_utf8(ws_read(&mut ws)).unwrap();
    assert!(f.contains("\"lamps\""));

    // 7) MULTI-CLIENT (issue #56): a second concurrent WS client gets
    //    snapshots too — both sockets must stream independent copies.
    let (mut ws2, hs2) = ws_client(port, "s3BsZSBub25jYWxkZSB0d28=");
    assert!(hs2.starts_with("HTTP/1.1 101"), "second handshake: {}", hs2);
    for _ in 0..3 {
        let t1 = String::from_utf8(ws_read(&mut ws)).unwrap();
        let t2 = String::from_utf8(ws_read(&mut ws2)).unwrap();
        assert!(t1.starts_with("{\"r\":["), "client1 frame: {}", t1);
        assert!(t2.starts_with("{\"r\":["), "client2 frame: {}", t2);
    }
    assert!(
        status_u64(port, "clients") >= 2,
        "server must report both WS clients"
    );

    // 8) GET /programs lists the built-in switcher set. File mode is
    //    built-in-only here: every entry carries "file_mode":false.
    let progs = get(port, "/programs");
    assert!(progs.starts_with("HTTP/1.1 200 OK"), "{}", &progs[..40.min(progs.len())]);
    for name in ["validation", "luminary131", "retread50"] {
        assert!(
            progs.contains(&format!("\"name\":\"{}\"", name)),
            "programs list missing {}: {}",
            name,
            progs
        );
    }
    assert!(progs.contains("\"label\":\""), "programs must carry human labels");
    assert!(progs.contains("\"file_mode\":false"));

    // 9) HOT SWITCH (issue #56): POST /switch to another built-in. All
    //    WS clients stay connected and see the new program in their
    //    snapshots (both sockets, no re-handshake).
    let resp = try_post(port, "/switch", "{\"program\":\"luminary131\"}").unwrap();
    assert!(resp.contains("200 OK"), "switch response: {}", resp);
    assert!(resp.contains("\"ok\":true"), "switch response: {}", resp);
    let f1 = ws_read_until(&mut ws, "\"program\":\"luminary131\"", "client 1");
    ws_read_until(&mut ws2, "\"program\":\"luminary131\"", "client 2");
    assert!(f1.starts_with("{\"r\":["), "post-switch frame: {}", f1);
    assert!(
        get(port, "/status").contains("\"program\":\"luminary131\""),
        "status must follow the switch"
    );

    // 10) Post-switch keypress still round-trips: send VERB/PRO from the
    //     SECOND client (multi-client uplink), and count a fresh engine-
    //     side keypress beyond the one from step 5.
    let kp_before = keypress_count.load(Ordering::SeqCst);
    let ul_before = status_u64(port, "uplink_frames");
    ws_send(&mut ws2, "verb");
    ws_send(&mut ws2, "pro");
    ws_send(&mut ws2, "prorel");
    let deadline = Instant::now() + Duration::from_secs(30);
    while keypress_count.load(Ordering::SeqCst) <= kp_before
        || status_u64(port, "uplink_frames") < ul_before + 3
    {
        assert!(!panicked.load(Ordering::SeqCst), "ragc panicked after switch");
        assert!(
            Instant::now() < deadline,
            "post-switch VERB keystroke never reached the engine keypress path"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Issue #63 follow-up A: with no subcommand ragc boots Luminary 131
/// (LM) — the program the panel's launch checklist requires. Explicit
/// subcommands are unchanged (`validation` etc. tested everywhere else).
#[test]
fn no_subcommand_defaults_to_luminary131() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ragc"))
        .args(["--dsky-web", "--dsky-web-port", "0"])
        .env("RAGC_TURBO", "1")
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24702")
        .env("RUST_LOG", "warn")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut guard = Kill(child);
    let child = &mut guard.0;
    let mut port = 0u16;
    for line in BufReader::new(child.stdout.take().unwrap()).lines().take(5) {
        if let Some(p) = line.unwrap().strip_prefix("Web DSKY listening on http://127.0.0.1:") {
            port = p.trim().parse().unwrap();
            break;
        }
    }
    assert_ne!(port, 0, "no web listener marker on bare-flag run");
    let st = get(port, "/status");
    assert!(
        st.contains("\"program\":\"luminary131\""),
        "bare ragc must default to Luminary 131: {}",
        &st[..st.len().min(200)]
    );
}
