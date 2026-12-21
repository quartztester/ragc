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
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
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
    ws.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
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
        let (keypress, panicked) = (keypress.clone(), panicked.clone());
        std::thread::spawn(move || {
            let mut reader = BufReader::new(rd);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 {
                if line.contains("Keypress: 21") {
                    keypress.store(true, Ordering::SeqCst);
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

    // 2) Raw RFC 6455 handshake on /ws (fixed key, §1.3 expected accept).
    let mut ws = TcpStream::connect(("127.0.0.1", port)).unwrap();
    ws.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    ws.write_all(
        b"GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
          Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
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
    //    snapshots too — both sockets must stream independent copies, and
    //    the server must count both.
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
}
