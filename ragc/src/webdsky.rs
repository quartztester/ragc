//! Web DSKY: serve the embedded single-file DSKY panel over HTTP and bridge
//! it to the emulator through the existing DSKY telemetry socket.
//!
//! Architecture: the web server is itself a *client* of the yaAGC-protocol
//! DSKY socket that `ragc_periph::dsky::DskyDisplay` listens on
//! (127.0.0.1:19697). Downlink 4-byte IO packets are fed into
//! `dsky_rs::display::Dsky` (the golden-tested display state machine) and
//! broadcast as JSON snapshots over WebSocket; browser keystrokes are mapped
//! with `dsky_rs::dsky2::key_by_name` and encoded with
//! `dsky_rs::keys::press_frames` / `pro_frames` and written to the socket.
//! No protocol codec is forked here: this module only carries bytes and
//! renders JSON. The DOWNRUPT telemetry socket (default 19637) is untouched
//! and keeps running alongside.
//!
//! HTTP/1.1 + RFC 6455 are hand-rolled (see NOTES.md "Why no dependencies"):
//! GET / (panel), GET /status (JSON counters + dump), GET /ws (upgrade),
//! GET /programs (built-in ROM list as JSON), GET /checklists.json (static
//! curated checklists embedded at build time, issue #58), POST /switch (hot
//! program switch, `{"program":"<name>"}`).
//!
//! Multi-client (issue #56): any number of browser panels may hold /ws
//! open at once; every snapshot is fanned out to all of them. Keystrokes
//! from ANY client are injected into the engine in arrival order — last
//! writer wins, there is no per-client arbitration (fine for a DSKY: two
//! humans arguing over one panel is a crew discipline problem, not a
//! protocol problem).

use crossbeam_channel::{unbounded, Sender};
use log::{info, warn};
use std::convert::TryInto;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::launchsim::{self, LaunchSimHandle};
use dsky_rs::display::Dsky;
use dsky_rs::dsky2::key_by_name;
use dsky_rs::keys::pro_frames;

const HTML: &str = include_str!("../../web-dsky/index.html");
/// Curated starter checklists (issue #58), served verbatim at
/// GET /checklists.json. Static route: one embedded file, no runtime IO.
const CHECKLISTS: &str = include_str!("../../web-dsky/checklists.json");
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
/// The DSKY socket `DskyDisplay` binds (port from RAGC_DSKY_PORT, default
/// 19697 — kept in lockstep with the periph side; issue #16 fallback).
pub fn dsky_sock_addr() -> String {
    format!(
        "127.0.0.1:{}",
        std::env::var("RAGC_DSKY_PORT").unwrap_or_else(|_| "19697".into())
    )
}

// ---------------------------------------------------------------- SHA-1 ---
// RFC 3174 reference implementation; only needed for the WS handshake.
fn sha1(msg: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let ml = (msg.len() as u64) * 8;
    let mut data = msg.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&ml.to_be_bytes());
    for block in data.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h = [
            h[0].wrapping_add(a),
            h[1].wrapping_add(b),
            h[2].wrapping_add(c),
            h[3].wrapping_add(d),
            h[4].wrapping_add(e),
        ];
    }
    let mut out = [0u8; 20];
    for (i, wv) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&wv.to_be_bytes());
    }
    out
}

// -------------------------------------------------------------- base64 ---
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64(data: &[u8]) -> String {
    let mut s = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        s.push(B64[(n >> 18 & 63) as usize] as char);
        s.push(B64[(n >> 12 & 63) as usize] as char);
        s.push(if chunk.len() > 1 { B64[(n >> 6 & 63) as usize] as char } else { '=' });
        s.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    s
}

// ------------------------------------------------------- WebSocket glue ---
/// Parse one client frame (always masked per RFC 6455). Returns
/// (opcode, payload). None on EOF/protocol error.
fn read_ws_frame(r: &mut impl Read) -> Option<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 2];
    r.read_exact(&mut hdr).ok()?;
    let opcode = hdr[0] & 0x0f;
    if hdr[0] & 0x70 != 0 {
        return None; // RSV bits must be 0
    }
    if hdr[1] & 0x80 == 0 {
        return None; // client frames must be masked
    }
    let mut len = (hdr[1] & 0x7f) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        r.read_exact(&mut b).ok()?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        r.read_exact(&mut b).ok()?;
        len = u64::from_be_bytes(b);
    }
    if len > 65536 {
        return None; // keystroke frames are tiny
    }
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask).ok()?;
    let mut payload = vec![0u8; len as usize];
    r.read_exact(&mut payload).ok()?;
    for (i, p) in payload.iter_mut().enumerate() {
        *p ^= mask[i % 4];
    }
    Some((opcode, payload))
}

/// Write one unmasked server frame (FIN set).
fn write_ws_frame(w: &mut impl Write, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut hdr = vec![0x80 | opcode];
    match payload.len() {
        0..=125 => hdr.push(payload.len() as u8),
        126..=0xffff => {
            hdr.push(126);
            hdr.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        _ => {
            hdr.push(127);
            hdr.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
    }
    w.write_all(&hdr)?;
    w.write_all(payload)
}

const WS_ACCEPT_SAMPLE: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="; // RFC 6455 §1.3

fn ws_accept(key: &str) -> String {
    b64(&sha1(format!("{}{}", key.trim(), WS_GUID).as_bytes()))
}

// ---------------------------------------------------------- JSON state ---
fn glyph_row(d: &Dsky, row: usize) -> String {
    d.r[row]
        .iter()
        .map(|c| dsky_rs::display::glyph(*c).unwrap_or(' '))
        .collect()
}

fn vn(d: &Dsky, pair: &[u8; 2]) -> String {
    if d.vn_flash {
        "  ".to_string()
    } else {
        pair.iter().map(|c| dsky_rs::display::glyph(*c).unwrap_or(' ')).collect()
    }
}

/// Snapshot of the display state machine for the browser, as JSON. All
/// strings come from the fixed glyph/lamp tables (plain ASCII), no escaping
/// needed. `program` is the currently running ROM name (issue #56): the
/// panel shows it and tests key off it after a hot switch. `sim` (issue
/// #59) appends the additive launch-sim fields (`launch_sim`, `met`,
/// `launched`) when the launch environment is live; None (the default,
/// launch-sim off) leaves the snapshot byte-identical to pre-#59.
fn snapshot_json(d: &Dsky, program: &str, sim: Option<&LaunchSimHandle>) -> String {
    let lamps: Vec<&str> = d.lit_lamps();
    format!(
        "{{\"r\":[\"{}{}\",\"{}{}\",\"{}{}\"],\"verb\":\"{}\",\"noun\":\"{}\",\"opcode\":\"{}\",\"flash\":{},\"comp\":{},\"lamps\":[{}],\"program\":\"{}\"{}}}",
        d.sign_char(0), glyph_row(d, 0),
        d.sign_char(1), glyph_row(d, 1),
        d.sign_char(2), glyph_row(d, 2),
        vn(d, &d.vd), vn(d, &d.nd),
        d.md.iter().map(|c| dsky_rs::display::glyph(*c).unwrap_or(' ')).collect::<String>(),
        d.vn_flash,
        d.comp_acty,
        lamps.iter().map(|l| format!("\"{}\"", l)).collect::<Vec<_>>().join(","),
        program,
        sim.map(launchsim::snapshot_suffix).unwrap_or_default(),
    )
}

/// Map a browser key name to uplink protocol frames. Empty = unknown key.
fn uplink_frames(name: &str) -> Vec<u8> {
    match name.trim() {
        "pro" => pro_frames(false),
        "prorel" => pro_frames(true),
        name => match key_by_name(name) {
            Some(k) => dsky_rs::keys::press_frames(k, false),
            None => Vec::new(),
        },
    }
}

// ------------------------------------------------------------- server ---
pub struct WebDsky {
    pub addr: SocketAddr,
    pub downlink_packets: Arc<AtomicU64>,
    pub display_packets: Arc<AtomicU64>,
    pub uplink_frames: Arc<AtomicUsize>,
    clients: Arc<AtomicUsize>,
    dsky: Arc<Mutex<Dsky>>,
    /// Every live WS panel: (unique id, snapshot sink). Fan-out target.
    peers: Arc<Mutex<Vec<(u64, UnboundedSenderTask)>>>,
    /// Built-in programs offered by the switcher: (name, human label).
    /// File mode is deliberately NOT listed — the web UI exposes
    /// built-ins only; arbitrary ROM upload stays a CLI feature.
    programs: Vec<(String, String)>,
    /// Name of the ROM the engine is currently running.
    program: Arc<Mutex<String>>,
    /// Program-switch requests -> the engine (main) thread.
    switch_tx: Sender<String>,
    /// Direct access to the fan-out channel for forced broadcasts.
    bcast_tx: Sender<String>,
    /// Launch environment handle (issue #59). None when --launch-sim is
    /// off: snapshots stay byte-identical and the /launchsim routes 400.
    sim: Option<LaunchSimHandle>,
}

type UnboundedSenderTask = Sender<String>;

/// Start the web DSKY server bound to `host:port` (0 = ephemeral),
/// bridged to the engine's DSKY socket at `engine_addr`.
///
/// `programs` is the built-in switcher list; `initial_program` must be
/// the name of the ROM main is booting (may be outside the built-in set,
/// e.g. a file upload — it is shown but not switchable to). `switch_tx`
/// receives hot-switch requests for main's CPU loop to service.
pub fn serve(
    engine_addr: &str,
    port: u16,
    host: &str,
    programs: Vec<(String, String)>,
    initial_program: &str,
    switch_tx: Sender<String>,
    sim: Option<LaunchSimHandle>,
) -> std::io::Result<WebDsky> {
    let listener = TcpListener::bind((host, port))?;
    let addr = listener.local_addr()?;
    let (bcast_tx, bcast_rx) = unbounded::<String>();
    let w = WebDsky {
        addr,
        downlink_packets: Arc::new(AtomicU64::new(0)),
        display_packets: Arc::new(AtomicU64::new(0)),
        uplink_frames: Arc::new(AtomicUsize::new(0)),
        clients: Arc::new(AtomicUsize::new(0)),
        dsky: Arc::new(Mutex::new(Dsky::new())),
        peers: Arc::new(Mutex::new(Vec::new())),
        programs,
        program: Arc::new(Mutex::new(initial_program.to_string())),
        switch_tx,
        bcast_tx: bcast_tx.clone(),
        sim: sim.clone(),
    };

    let (up_tx, up_rx) = unbounded::<Vec<u8>>();

    let dsky = w.dsky.clone();
    let dl = w.downlink_packets.clone();
    let dp = w.display_packets.clone();
    let ul = w.uplink_frames.clone();
    let peers = w.peers.clone();
    let program = w.program.clone();
    let engine = engine_addr.to_string();
    std::thread::spawn(move || engine_thread(&engine, &dsky, &program, &dl, &dp, &ul, up_rx, bcast_tx, sim.as_ref()));
    std::thread::spawn(move || bcast_thread(bcast_rx, peers));
    let state = w.clone();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if let Ok(stream) = conn {
                let st = state.clone();
                let up = up_tx.clone();
                std::thread::spawn(move || handle_conn(stream, st, up));
            }
        }
    });
    Ok(w)
}

impl Clone for WebDsky {
    fn clone(&self) -> Self {
        Self {
            addr: self.addr,
            downlink_packets: self.downlink_packets.clone(),
            display_packets: self.display_packets.clone(),
            uplink_frames: self.uplink_frames.clone(),
            clients: self.clients.clone(),
            dsky: self.dsky.clone(),
            peers: self.peers.clone(),
            programs: self.programs.clone(),
            program: self.program.clone(),
            switch_tx: self.switch_tx.clone(),
            bcast_tx: self.bcast_tx.clone(),
            sim: self.sim.clone(),
        }
    }
}

impl WebDsky {
    fn broadcast_status_json(&self) -> String {
        let dump = self.dsky.lock().map(|d| dsky_rs::render::dump(&d)).unwrap_or_default();
        format!(
            "{{\"downlink_packets\":{},\"display_packets\":{},\"uplink_frames\":{},\"clients\":{},\"program\":\"{}\",\"dump\":\"{}\"{}}}",
            self.downlink_packets.load(Ordering::Relaxed),
            self.display_packets.load(Ordering::Relaxed),
            self.uplink_frames.load(Ordering::Relaxed),
            self.clients.load(Ordering::Relaxed),
            self.program.lock().unwrap().clone(),
            dump.replace('\n', "\\n"),
            // Additive while the launch sim is live (issue #59); absent
            // otherwise, so existing /status consumers are untouched.
            self.sim.as_ref().map(launchsim::snapshot_suffix).unwrap_or_default(),
        )
    }

    /// Set the current program name after a hot switch (main calls this
    /// once the engine thread has reloaded the ROM).
    pub fn set_program(&self, name: &str) {
        *self.program.lock().unwrap() = name.to_string();
    }

    /// Reset the display state machine (fresh power-on look, no stale
    /// lamps from the previous ROM) and force a snapshot broadcast so
    /// every connected panel learns about the switch immediately, even
    /// if the new ROM's first display write is slow.
    pub fn restart_display(&self) {
        let json = {
            *self.dsky.lock().unwrap() = Dsky::new();
            snapshot_json(
                &self.dsky.lock().unwrap(),
                &self.program.lock().unwrap().clone(),
                self.sim.as_ref(),
            )
        };
        let _ = self.bcast_tx.send(json);
    }

    /// JSON body for GET /programs. Names/labels are our own table
    /// (plain identifiers), no escaping needed. `"file_mode":false` is
    /// per-entry to document that file upload is not exposed here.
    fn programs_json(&self) -> String {
        let items: Vec<String> = self
            .programs
            .iter()
            .map(|(n, l)| format!("{{\"name\":\"{}\",\"label\":\"{}\",\"file_mode\":false}}", n, l))
            .collect();
        format!("[{}]", items.join(","))
    }

    /// True if `name` is one of the built-in switchable programs.
    fn is_builtin(&self, name: &str) -> bool {
        self.programs.iter().any(|(n, _)| n == name)
    }
}

/// Owns the TCP connection to the engine's DSKY socket: feeds the display
/// machine and broadcasts snapshots; drains the uplink queue to the engine.
fn engine_thread(
    engine_addr: &str,
    dsky: &Mutex<Dsky>,
    program: &Mutex<String>,
    dl: &AtomicU64,
    dp: &AtomicU64,
    ul: &AtomicUsize,
    up_rx: crossbeam_channel::Receiver<Vec<u8>>,
    bcast: Sender<String>,
    sim: Option<&LaunchSimHandle>,
) {
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut last_json = String::new();
    let mut last_met_ms: Option<u64> = None;
    loop {
        let mut sock = match TcpStream::connect(engine_addr) {
            Ok(s) => s,
            Err(_) => {
                // Engine DSKY socket not up yet (or died): retry.
                std::thread::sleep(std::time::Duration::from_millis(200));
                continue;
            }
        };
        let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(100)));
        info!("Web DSKY: bridged to engine DSKY socket {}", engine_addr);
        loop {
            // Uplink first (keystrokes feel instant, no read dependency).
            while let Ok(bytes) = up_rx.try_recv() {
                if sock.write_all(&bytes).is_err() {
                    break;
                }
                ul.fetch_add(1, Ordering::Relaxed);
            }
            let mut chunk = [0u8; 1024];
            match sock.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    // Consume whole 4-byte packets; keep any remainder.
                    let used = buf.len() - buf.len() % 4;
                    let mut changed = false;
                    if used > 0 {
                        {
                            let mut d = dsky.lock().unwrap();
                            for i in (0..used).step_by(4) {
                                if let Some((ch, val, _u)) =
                                    dsky_rs::wire::parse_io_packet(buf[i..i + 4].try_into().unwrap())
                                {
                                    if ch == 0o10 {
                                        dp.fetch_add(1, Ordering::Relaxed);
                                    }
                                    d.act_on_io(ch, val);
                                    dl.fetch_add(1, Ordering::Relaxed);
                                    changed = true;
                                }
                            }
                        }
                        buf.drain(..used);
                    }
                    // Launch-sim MET ticks on their own cadence (issue
                    // #59): advance the panel at ~1 Hz even when the ROM
                    // is not pushing display packets.
                    if let Some(h) = sim {
                        let met = h.met_ms.load(Ordering::Relaxed);
                        if last_met_ms.map_or(true, |m| met / 1000 != m / 1000) {
                            last_met_ms = Some(met);
                            changed = true;
                        }
                    }
                    if changed {
                        let json = snapshot_json(
                            &dsky.lock().unwrap(),
                            &program.lock().unwrap().clone(),
                            sim,
                        );
                        if json != last_json {
                            last_json = json.clone();
                            let _ = bcast.send(json);
                        }
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => {
                    // Idle poll: MET advance check (see above). map_or(true)
                    // arms the baseline here too: on a quiet ROM (no
                    // display packets while the CPU is starved) the Ok
                    // branch may never run, and a None baseline would
                    // suppress every panel frame forever.
                    if let Some(h) = sim {
                        let met = h.met_ms.load(Ordering::Relaxed);
                        if last_met_ms.map_or(true, |m| met / 1000 != m / 1000) {
                            last_met_ms = Some(met);
                            let json = snapshot_json(
                                &dsky.lock().unwrap(),
                                &program.lock().unwrap().clone(),
                                sim,
                            );
                            if json != last_json {
                                last_json = json.clone();
                                let _ = bcast.send(json);
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }
}

/// Fan snapshots out to all connected WS panels. Peers whose receiver is
/// gone (panel disconnected and unregistered, or socket died) are dropped
/// from the registry; their writer thread exits when `rx` disconnects.
fn bcast_thread(
    rx: crossbeam_channel::Receiver<String>,
    peers: Arc<Mutex<Vec<(u64, Sender<String>)>>>,
) {
    while let Ok(json) = rx.recv() {
        let mut guard = peers.lock().unwrap();
        guard.retain(|(_, tx)| tx.send(json.clone()).is_ok());
    }
}

fn read_http_request(
    stream: &mut TcpStream,
) -> Option<(String, String, std::collections::HashMap<String, String>)> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if buf.len() > 8192 {
            return None;
        }
        match stream.read(&mut byte) {
            Ok(1) => buf.push(byte[0]),
            _ => return None,
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.lines();
    let request_line = lines.next()?;
    let mut rl = request_line.split_whitespace();
    let method = rl.next()?.to_string();
    let path = rl.next()?.to_string();
    let mut headers = std::collections::HashMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Some((method, path, headers))
}

/// Read a `Content-Length`-delimited request body (POST /switch).
fn read_body(stream: &mut TcpStream, headers: &std::collections::HashMap<String, String>) -> String {
    let n: usize = headers
        .get("content-length")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
        .min(4096); // switch bodies are tiny; cap like the header wall
    let mut body = vec![0u8; n];
    if stream.read_exact(&mut body).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&body).into_owned()
}

/// Pull the value of a flat `"key":"value"` JSON field (our switch body
/// is one tiny flat object; no JSON dependency for one field). Tolerates
/// whitespace between `"key"`, `:` and `"value"`.
fn json_string_field(body: &str, key: &str) -> Option<String> {
    let i = body.find(&format!("\"{}\"", key))? + key.len() + 2;
    let rest = body[i..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

fn http_response(stream: &mut TcpStream, ctype: &str, body: &str) {
    http_response_code(stream, "200 OK", ctype, body)
}

fn http_response_code(stream: &mut TcpStream, code: &str, ctype: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        code,
        ctype,
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_conn(mut stream: TcpStream, st: WebDsky, up_tx: Sender<Vec<u8>>) {
    let _ = stream.set_nodelay(true);
    let (method, path, headers) = match read_http_request(&mut stream) {
        Some(x) => x,
        None => return,
    };
    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            http_response(&mut stream, "text/html; charset=utf-8", HTML)
        }
        ("GET", "/status") => http_response(
            &mut stream,
            "application/json",
            &st.broadcast_status_json(),
        ),
        ("GET", "/programs") => {
            http_response(&mut stream, "application/json", &st.programs_json())
        }
        ("GET", "/checklists.json") => {
            http_response(&mut stream, "application/json", CHECKLISTS)
        }
        ("POST", "/switch") => {
            let body = read_body(&mut stream, &headers);
            match json_string_field(&body, "program") {
                Some(name) if st.is_builtin(&name) => {
                    info!("Web DSKY: program switch requested -> {}", name);
                    // The engine (main) loop reloads the ROM; panels stay
                    // connected and learn via the snapshot `program` field.
                    let ok = st.switch_tx.send(name.clone()).is_ok();
                    if ok {
                        http_response(
                            &mut stream,
                            "application/json",
                            &format!("{{\"ok\":true,\"program\":\"{}\"}}", name),
                        )
                    } else {
                        http_response_code(
                            &mut stream,
                            "500 Internal Server Error",
                            "application/json",
                            "{\"ok\":false,\"error\":\"engine loop gone\"}",
                        )
                    }
                }
                Some(name) => http_response_code(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &format!("{{\"ok\":false,\"error\":\"unknown program {}\"}}", name),
                ),
                None => http_response_code(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    "{\"ok\":false,\"error\":\"missing program field\"}",
                ),
            }
        }
        // Read-only view of what the launch environment has injected
        // (issue #59): era/PIPA cells are invisible to the DSKY bridge,
        // so this is the outside-world observability for the injection
        // path (and the e2e test's assertion surface).
        ("GET", "/launchsim/state") => match &st.sim {
            Some(h) => {
                let cells = h.cells.lock().unwrap().clone();
                let att = h.att.lock().unwrap().clone();
                let fl = h.flight.lock().unwrap().clone();
                http_response(
                    &mut stream,
                    "application/json",
                    &format!(
                        "{{\"imu_on\":{},\"launched\":{},\"shut_down\":{},\"stage\":\"{}\",\"met\":{:.3},\"sim_t\":{:.3},\"att\":[{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}],\"flight\":[{:.1},{:.1},{:.1},{:.1},{:.0},{:.0}],\"era_cdu\":[{},{},{}],\"pipa\":[{},{},{}]}}",
                        h.imu_on.load(Ordering::Relaxed),
                        h.launched.load(Ordering::Relaxed),
                        h.shut_down.load(Ordering::Relaxed),
                        launchsim::STAGE_NAMES[h.stage.load(Ordering::Relaxed).min(3) as usize],
                        h.met_ms.load(Ordering::Relaxed) as f64 / 1000.0,
                        h.sim_t_ms.load(Ordering::Relaxed) as f64 / 1000.0,
                        att[0], att[1], att[2], att[3], att[4], att[5],
                        fl[0], fl[1], fl[2], fl[3], fl[4], fl[5],
                        cells[0], cells[1], cells[2],
                        cells[3], cells[4], cells[5],
                    ),
                )
            }
            None => http_response_code(
                &mut stream,
                "400 Bad Request",
                "application/json",
                "{\"error\":\"launch-sim not enabled\"}",
            ),
        },
        // Launch-sim commands (issue #59, extended by #62): same plumbing
        // as /switch — the request becomes a channel message the engine
        // loop applies on the CPU. 400 unless --launch-sim is live.
        ("POST", "/launchsim/enable-imu")
        | ("POST", "/launchsim/launch")
        | ("POST", "/launchsim/shutdown")
        | ("POST", "/launchsim/restart") => {
            let cmd = if path.ends_with("/shutdown") {
                launchsim::SimMsg::Shutdown
            } else if path.ends_with("/restart") {
                launchsim::SimMsg::Restart
            } else if path.ends_with("/launch") {
                launchsim::SimMsg::Launch
            } else {
                launchsim::SimMsg::EnableImu
            };
            match &st.sim {
                Some(h) if h.cmd_tx.send(cmd.clone()).is_ok() => {
                    info!("Web DSKY: launch-sim command {}", path);
                    http_response(
                        &mut stream,
                        "application/json",
                        &format!("{{\"ok\":true,\"cmd\":\"{}\"}}", path),
                    )
                }
                Some(_) => http_response_code(
                    &mut stream,
                    "500 Internal Server Error",
                    "application/json",
                    "{\"ok\":false,\"error\":\"engine loop gone\"}",
                ),
                None => http_response_code(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    "{\"ok\":false,\"error\":\"launch-sim not enabled\"}",
                ),
            }
        }
        (_, "/ws") => {
            let key = match headers.get("sec-websocket-key") {
                Some(k) => k.clone(),
                None => return,
            };
            let accept = ws_accept(&key);
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                accept
            );
            if stream.write_all(resp.as_bytes()).is_err() {
                return;
            }
            let id = st.clients.fetch_add(1, Ordering::Relaxed) as u64 + 1;
            // Per-connection writer: registry channel -> socket.
            let (tx, rx) = unbounded::<String>();
            st.peers.lock().unwrap().push((id, tx));
            let mut writer = stream.try_clone().expect("clone socket");
            let snapshot = snapshot_json(
                &st.dsky.lock().unwrap(),
                &st.program.lock().unwrap().clone(),
                st.sim.as_ref(),
            );
            let _ = write_ws_frame(&mut stream, 0x1, snapshot.as_bytes());
            std::thread::spawn(move || {
                while let Ok(json) = rx.recv() {
                    if write_ws_frame(&mut writer, 0x1, json.as_bytes()).is_err() {
                        break;
                    }
                }
            });
            // Reader: keystroke frames -> engine uplink. Keystrokes from
            // any client are injected in arrival order (last-writer-wins;
            // see module docs).
            loop {
                match read_ws_frame(&mut stream) {
                    Some((0x8, _)) | None => break, // close or EOF
                    Some((0x9, payload)) => {
                        // Respond to ping with pong (RFC 6455 §5.5.3).
                        let _ = write_ws_frame(&mut stream, 0xa, &payload);
                    }
                    Some((0x1, payload)) => {
                        let name = String::from_utf8_lossy(&payload).into_owned();
                        let frames = uplink_frames(&name);
                        if frames.is_empty() {
                            warn!("Web DSKY: unknown key {:?}", name);
                        } else if up_tx.send(frames).is_err() {
                            break;
                        }
                    }
                    Some(_) => {}
                }
            }
            // Unregister first: dropping the last sender disconnects rx,
            // which ends this connection's writer thread above.
            st.peers.lock().unwrap().retain(|(pid, _)| *pid != id);
            st.clients.fetch_sub(1, Ordering::Relaxed);
        }
        _ => http_response(&mut stream, "text/plain", "not found"),
    }
}

// ------------------------------------------------------------- tests ---
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_vectors() {
        assert_eq!(
            b64(&sha1(b"abc")),
            "qZk+NkcGgWq6PiVxeFDCbJzQ2J0=" // RFC 3174 test 1
        );
        assert_eq!(
            hex(&sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
        assert_eq!(
            hex(&sha1(b"The quick brown fox jumps over the lazy dog")),
            "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12"
        );
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foob"), "Zm9vYg==");
        assert_eq!(b64(b"fooba"), "Zm9vYmE=");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn ws_accept_rfc6455_sample() {
        assert_eq!(ws_accept("dGhlIHNhbXBsZSBub25jZQ=="), WS_ACCEPT_SAMPLE);
    }

    #[test]
    fn ws_frame_roundtrip_masks_and_lengths() {
        // Client-style masked frame, short + 126-extended length.
        let payload = b"verb";
        let mut wire = vec![0x81, 0x80 | payload.len() as u8, 1, 2, 3, 4];
        wire.extend(payload.iter().enumerate().map(|(i, b)| b ^ [1, 2, 3, 4][i % 4]));
        let (op, got) = read_ws_frame(&mut wire.as_slice()).unwrap();
        assert_eq!(op, 0x1);
        assert_eq!(got, payload);

        let big = vec![b'x'; 300];
        let mut wire = vec![0x81, 0x80 | 126, 0x01, 0x2c, 9, 9, 9, 9];
        wire.extend(big.iter().map(|b| b ^ [9, 9, 9, 9][0 % 4]));
        let (_, got) = read_ws_frame(&mut wire.as_slice()).unwrap();
        assert_eq!(got, big);

        // Unmasked client frame must be rejected (RFC 6455 5.1).
        let mut bad = vec![0x81, payload.len() as u8];
        bad.extend(payload);
        assert!(read_ws_frame(&mut bad.as_slice()).is_none());

        // Server write framing: 125/126/127 boundaries.
        for len in [0usize, 1, 125, 126, 300, 70000] {
            let mut out = Vec::new();
            write_ws_frame(&mut out, 0x1, &vec![b'a'; len]).unwrap();
            let expected_hdr = if len < 126 { 2 } else if len < 65536 { 4 } else { 10 };
            assert_eq!(out[0], 0x81);
            assert_eq!(out.len(), expected_hdr + len);
            assert_eq!(&out[out.len() - len..], vec![b'a'; len].as_slice());
        }
    }

    #[test]
    fn key_mapping_produces_protocol_frames() {
        use dsky_rs::keys::Key;
        // verb -> 0o15 keycode 17 packet (4 bytes), pro -> mask+data (8 bytes).
        assert_eq!(uplink_frames("verb"), dsky_rs::keys::press_frames(Key::Verb, false));
        assert_eq!(uplink_frames("three"), dsky_rs::keys::press_frames(Key::Digit(3), false));
        assert_eq!(uplink_frames("pro"), pro_frames(false));
        assert_eq!(uplink_frames("prorel"), pro_frames(true));
        assert!(uplink_frames("bogus").is_empty());
        // Frames decode back to the right io packets via the wire codec.
        let f = uplink_frames("verb");
        assert_eq!(dsky_rs::wire::parse_io_packet(f.try_into().unwrap()), Some((0o15, 17, 0)));
    }

    #[test]
    fn snapshot_json_shape() {
        let mut d = Dsky::new();
        d.feed(&dsky_rs::wire::form_io_packet(0o10, 0o54000 | (21 << 5) | 21).unwrap()); // MD '00'
        d.feed(&dsky_rs::wire::form_io_packet(0o10, 0o50000 | (3 << 5) | 3).unwrap()); // VD '11'
        let j = snapshot_json(&d, "validation", None);
        assert!(j.starts_with("{\"r\":["));
        assert!(j.contains("\"opcode\":\"00\""), "{}", j);
        assert!(j.contains("\"verb\":\"11\""), "{}", j);
        assert!(j.contains("\"comp\":false"));
        assert!(j.contains("\"flash\":false"));
        assert!(j.contains("\"program\":\"validation\""), "snapshot must name the ROM: {}", j);
        assert!(
            !j.contains("launch_sim"),
            "launch-sim fields must be absent when the sim is off: {}",
            j
        );
        d.feed(&dsky_rs::wire::form_io_packet(0o163, 0o40).unwrap()); // VN flash
        let j = snapshot_json(&d, "validation", None);
        assert!(j.contains("\"flash\":true"), "{}", j);
        assert!(j.contains("\"verb\":\"  \""), "flash must blank V/N: {}", j);
        assert!(j.contains("\"lamps\":[]"));
    }

    #[test]
    fn snapshot_json_launch_sim_suffix_is_additive() {
        // issue #59: with the sim live the frame gains exactly the
        // launch_sim/met/launched fields; everything before is unchanged.
        use crate::launchsim;
        let d = Dsky::new();
        let base = snapshot_json(&d, "comanche055", None);
        let (sim, h) = launchsim::make_handle();
        drop(sim); // engine side gone; handle still reads its atomics
        let j = snapshot_json(&d, "comanche055", Some(&h));
        assert!(j.starts_with(base.trim_end_matches('}')), "{} must extend {}", j, base);
        assert!(j.contains("\"launch_sim\":true"), "{}", j);
        assert!(j.contains("\"met\":0.0"), "{}", j);
        assert!(j.contains("\"launched\":false"), "{}", j);
        assert!(j.contains("\"imu_on\":false"), "{}", j);
        // issue #62: panel telemetry fields ride the same additive suffix.
        for k in ["\"st\":", "\"oga\":", "\"iga\":", "\"mga\":", "\"pitch\":",
                  "\"roll\":", "\"yaw\":", "\"stage\":\"OFF\"", "\"shut_down\":false"] {
            assert!(j.contains(k), "suffix missing {}: {}", k, j);
        }
        *h.att.lock().unwrap() = [1.5, -2.25, 74.05, 10.0, 20.0, 30.0];
        h.stage.store(1, std::sync::atomic::Ordering::Relaxed);
        let j = snapshot_json(&d, "comanche055", Some(&h));
        assert!(j.contains("\"mga\":30.00"), "{}", j);
        assert!(j.contains("\"pitch\":1.50"), "{}", j);
        assert!(j.contains("\"stage\":\"S-IC\""), "{}", j);
        h.met_ms.store(64_000, Ordering::Relaxed);
        let j = snapshot_json(&d, "comanche055", Some(&h));
        assert!(j.contains("\"met\":64.0"), "MET must track the model: {}", j);
    }

    #[test]
    fn json_string_field_switch_body() {
        assert_eq!(
            json_string_field("{\"program\":\"luminary131\"}", "program").as_deref(),
            Some("luminary131")
        );
        // Spaces around punctuation (hand-typed POST bodies) still parse.
        assert_eq!(
            json_string_field("{ \"program\" : \"retread50\" }", "program").as_deref(),
            Some("retread50")
        );
        assert_eq!(json_string_field("{}", "program"), None);
    }
}
