//! End-to-end for issue #59: boot a ROM with `--launch-sim` on ephemeral
//! ports and drive the launch environment from the outside exactly like a
//! simulator/panel would — AGCNET-style NDJSON over TCP for enable/
//! attitude/state, HTTP POST for the panel buttons — then read back the
//! injected environment through `/launchsim/state` (the era/PIPA cells
//! are invisible to the DSKY bridge, so this endpoint is the injection
//! side's only external observability).
//!
//! Assertions are deliberately limited to what the engine demonstrably
//! does: protocol parsing, cell injection at the UltraCop 2 s cadence,
//! MET progression at the accelerated clock (RAGC_SIM_TIME_SCALE), and
//! the additive WS snapshot fields.  PROG transitions and P32/V82 orbit
//! displays are NOT asserted: the shipped ROMs' SERVICER/ISS machinery
//! needs platform-mode discretes ragc does not yet model (see the issue
//! report) — asserting them here would be theater.
//!
//! A second, plain instance (no `--launch-sim`) proves the zero-behavior-
//! change contract: no launch fields in any snapshot, 400 on the
//! launchsim routes.

use std::convert::TryInto;
use std::io::{BufRead, BufReader, Read, Write};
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

fn get(port: u16, path: &str) -> String {
    let mut last = None;
    for _ in 0..25 {
        match try_req(port, format!("GET {} HTTP/1.1\r\nHost: x\r\n\r\n", path)) {
            Ok(b) => return b,
            Err(e) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    panic!("GET {}: {}", path, last.unwrap());
}

fn post(port: u16, path: &str) -> String {
    try_req(
        port,
        format!("POST {} HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n", path),
    )
    .expect("post")
}

/// POST with a tiny JSON body (the panel's program switch).
fn post_body(port: u16, path: &str, body: &str) -> String {
    try_req(
        port,
        format!(
            "POST {} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            path,
            body.len(),
            body
        ),
    )
    .expect("post_body")
}

fn try_req(port: u16, req: String) -> std::io::Result<String> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    s.write_all(req.as_bytes())?;
    let mut body = String::new();
    s.read_to_string(&mut body)?;
    Ok(body)
}

/// Spawn ragc, wait for the two listener markers, return (child, web, sim).
fn spawn(args: &[&str], envs: &[(&str, &str)]) -> (Kill, u16, u16) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ragc"));
    cmd.args(args)
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24701")
        .env("RUST_LOG", "warn")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn ragc");
    let out = child.stdout.take().unwrap();
    let mut web = 0u16;
    let mut sim = 0u16;
    for line in BufReader::new(out).lines().take(10) {
        let line = line.unwrap();
        for pre in ["Web DSKY listening on http://127.0.0.1:", "Launch sim listening on tcp://127.0.0.1:"] {
            if let Some(p) = line.strip_prefix(pre) {
                let port: u16 = p.trim().parse().unwrap();
                if pre.contains("Web") {
                    web = port;
                } else {
                    sim = port;
                }
            }
        }
        if web != 0 && (sim != 0 || args.iter().all(|a| !a.starts_with("--launch-sim"))) {
            break;
        }
    }
    assert_ne!(web, 0, "no web listener marker");
    (Kill(child), web, sim)
}

/// Poll GET until `body` contains `needle`; return the matching body.
fn poll_get(port: u16, path: &str, needle: &str, secs: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        let body = get(port, path);
        if body.contains(needle) {
            return body;
        }
        assert!(Instant::now() < deadline, "no {:?} from {} within {}s; last: {}", needle, path, secs, body);
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Field of the /launchsim/state JSON as an integer (cells) — tolerant of
/// decimals for the clock fields, which we read separately.
fn field(body: &str, key: &str) -> String {
    let k = format!("\"{}\":", key);
    let i = body.find(&k).expect(key) + k.len();
    body[i..]
        .chars()
        .skip_while(|c| *c == '[')
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == ',')
        .collect()
}

/// Scalar numeric field (no trailing-comma bleed like `field`).
fn scalar(body: &str, key: &str) -> f64 {
    let k = format!("\"{}\":", key);
    let i = body.find(&k).expect(key) + k.len();
    body[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect::<String>()
        .parse()
        .expect("scalar field")
}

fn nums(body: &str, key: &str) -> Vec<f64> {
    field(body, key)
        .split(',')
        .map(|s| s.parse().expect("number"))
        .collect()
}

/// Quoted string field of a JSON body (`"stage":"S-IC"` -> `S-IC`).
fn qfield(body: &str, key: &str) -> String {
    let k = format!("\"{}\":\"", key);
    let i = body.find(&k).expect(key) + k.len();
    body[i..][..body[i..].find('"').expect("quote")].to_string()
}

fn tcp_send(port: u16, msg: &str) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(format!("{}\n", msg).as_bytes()).unwrap();
    s.flush().unwrap();
}

/// Index of the first CRLFCRLF in a byte buffer.
fn find_crlf2(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n")
}

/// Buffered WS frame reader for the panel connection. Frames are parsed
/// from a persistent byte buffer with a short socket read timeout, so a
/// load-starved bridge that pauses mid-stream can never wedge the reader
/// (`read_exact` + read_timeout panics on WouldBlock). Predicate waits
/// poll until their own generous deadline instead.
struct WsFeed {
    sock: TcpStream,
    buf: Vec<u8>,
}

impl WsFeed {
    fn open(web: u16) -> Self {
        let mut sock = TcpStream::connect(("127.0.0.1", web)).unwrap();
        sock.write_all(
            b"GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
              Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        )
        .unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(250))).unwrap();
        let mut feed = Self { sock, buf: Vec::new() };
        // Read the 101 handshake into RAW bytes (a frame may ride in the
        // same read: a UTF-8 lossy round-trip would corrupt frame header
        // bytes like 0x81 into U+FFFD). Terminate on the header wall's
        // position, never on "buffer ends with CRLFCRLF".
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut hs: Vec<u8> = Vec::new();
        let hdr_end = loop {
            let mut b = [0u8; 512];
            match feed.sock.read(&mut b) {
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
        let head = String::from_utf8_lossy(&hs[..hdr_end.min(hs.len())]).into_owned();
        assert!(head.starts_with("HTTP/1.1 101"), "{}", head);
        // Anything past the header wall is already frame bytes.
        feed.buf.extend_from_slice(&hs[hdr_end..]);
        feed
    }

    /// One complete text frame, if one is buffered.
    fn take_frame(&mut self) -> Option<String> {
        if self.buf.len() < 2 {
            return None;
        }
        let masked = self.buf[1] & 0x80 != 0; // server frames are not masked
        let mut len = (self.buf[1] & 0x7f) as usize;
        let mut hdr = 2usize;
        if len == 126 {
            if self.buf.len() < 4 {
                return None;
            }
            len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
            hdr = 4;
        } else if len == 127 {
            if self.buf.len() < 10 {
                return None;
            }
            len = u64::from_be_bytes(self.buf[2..10].try_into().unwrap()) as usize;
            hdr = 10;
        }
        assert!(
            !masked && hdr + len <= 65536 + 10,
            "unexpected frame header: buf[0..16]={:02x?} buflen={} buf={:?}",
            &self.buf[..self.buf.len().min(16)],
            self.buf.len(),
            String::from_utf8_lossy(&self.buf[..self.buf.len().min(80)])
        );
        if self.buf.len() < hdr + len {
            return None;
        }
        let f = String::from_utf8_lossy(&self.buf[hdr..hdr + len]).into_owned();
        self.buf.drain(..hdr + len);
        Some(f)
    }

    /// Drain frames until one satisfies `pred`; return it. Starvation
    /// costs latency, never correctness: cargo runs this binary's tests
    /// in parallel, and every RAGC_TURBO instance is a CPU hog, so on a
    /// 2-vCPU CI runner the sim pump can starve for minutes (CI run
    /// 52619282743: the flying-frame wait lost to the 60 s cap while
    /// met/still advanced — those are wall-clock, pump-driven telemetry
    /// is not). 180 s bounds even total starvation.
    fn wait_for<F: Fn(&str) -> bool>(&mut self, pred: F, what: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            while let Some(f) = self.take_frame() {
                if pred(&f) {
                    return f;
                }
            }
            assert!(Instant::now() < deadline, "no {} in WS frames within 180s", what);
            let mut b = [0u8; 8192];
            match self.sock.read(&mut b) {
                Ok(0) => panic!("ws closed"),
                Ok(n) => self.buf.extend_from_slice(&b[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => panic!("ws read: {}", e),
            }
        }
    }
}

#[test]
fn launch_sim_off_changes_nothing() {
    let (_k, web, _sim) = spawn(&["validation", "--dsky-web", "--dsky-web-port", "0"], &[]);
    let st = get(web, "/status");
    assert!(!st.contains("launch_sim"), "snapshot gained fields with sim off: {}", st);
    // issue #62: none of the new telemetry keys leak into an off snapshot.
    for k in ["\"st\"", "\"oga\"", "\"iga\"", "\"mga\"", "\"pitch\"", "\"roll\"",
              "\"yaw\"", "\"stage\"", "\"shut_down\""] {
        assert!(!st.contains(k), "off snapshot leaked {}: {}", k, st);
    }
    assert!(post(web, "/launchsim/enable-imu").starts_with("HTTP/1.1 400"));
    assert!(post(web, "/launchsim/launch").starts_with("HTTP/1.1 400"));
    assert!(post(web, "/launchsim/shutdown").starts_with("HTTP/1.1 400"));
    assert!(post(web, "/launchsim/restart").starts_with("HTTP/1.1 400"));
    assert!(get(web, "/launchsim/state").starts_with("HTTP/1.1 400"));
}

#[test]
fn launch_sim_end_to_end() {
    // sim clock: 10x on top of turbo MCT so pushes/MET land in seconds.
    let (_k, web, sim) = spawn(
        &["luminary131", "--dsky-web", "--dsky-web-port", "0", "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    assert_ne!(sim, 0, "no launch-sim listener marker");

    // 1. Additive snapshot fields ride every WS frame while the sim is on
    //    (issue #62 fields included from the first frame: stage OFF, not
    //    shut down, telemetry zeros present and numeric).
    let mut ws = WsFeed::open(web);
    let f0 = ws.wait_for(
        |f| f.contains("\"launch_sim\":true,\"met\":0.0,\"launched\":false,\"imu_on\":false"),
        "initial launch-sim frame",
    );
    for k in ["\"st\":", "\"oga\":", "\"iga\":", "\"mga\":", "\"pitch\":", "\"roll\":",
              "\"yaw\":", "\"stage\":\"OFF\"", "\"shut_down\":false",
              "\"vx\":0.0", "\"vy\":0.0", "\"vz\":0.0",
              "\"alt_rate\":0.0", "\"alt_ft\":0", "\"downrange_ft\":0"] {
        assert!(f0.contains(k), "first frame missing {}: {}", k, f0);
    }

    // 2. Enable IMU over the AGCNET-style TCP protocol, not HTTP.
    tcp_send(sim, "{\"msg\":\"enable-imu\"}");
    poll_get(web, "/launchsim/state", "\"imu_on\":true", 30);

    // 3. Attitude injection: CDU-X must land at pitch x 32768/360 counts
    //    (half-revolution full-scale LSB, COARSTOL-proven; see launchsim
    //    module docs) after the next push (this is the exact agc_net.c era path).
    tcp_send(sim, "{\"msg\":\"attitude\",\"pitch\":30,\"roll\":0,\"yaw\":0}");
    let deadline = Instant::now() + Duration::from_secs(30);
    let target = (30.0f64 * 32768.0 / 360.0).round();
    loop {
        let b = get(web, "/launchsim/state");
        let era = nums(&b, "era_cdu");
        if (era[0] - target).abs() <= 2.0 {
            break;
        }
        assert!(Instant::now() < deadline, "CDU-X never tracked attitude; last {}", b);
        std::thread::sleep(Duration::from_millis(200));
    }
    // 3b. Issue #62 (part 1 of 2, on /launchsim/state because the WS
    //     stream only rebroadcasts on display/MET change and nothing is
    //     ticking yet): the pushed 30 deg pitch sits on CDU-X = MGA.
    poll_get(web, "/launchsim/state", "\"att\":[30.00,", 30);

    // 4. Launch over the TCP protocol: ascent model + MET must start.
    //    The TCP message is the only trigger here (mutation-sensitive);
    //    the HTTP POST panel path is covered by its own test below.
    tcp_send(sim, "{\"msg\":\"launch\"}");
    poll_get(web, "/launchsim/state", "\"launched\":true", 30);
    // MET advances on the accelerated clock. The pad is quiescent (no
    // PIPA pulses before liftoff); thrust pulses appear only after the
    // launch event and the first 2 s ascent push.
    let m1: f64;
    {
        let body = poll_get(web, "/launchsim/state", "\"met\":", 30);
        m1 = scalar(&body, "met");
    }
    {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let body = get(web, "/launchsim/state");
            let pipa = nums(&body, "pipa");
            if pipa.iter().any(|v| *v != 0.0) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "PIPA cells silent after launch: {}",
                body
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    std::thread::sleep(Duration::from_millis(400));
    let m2 = scalar(&get(web, "/launchsim/state"), "met");
    assert!(m2 > m1, "MET not advancing: {} -> {}", m1, m2);

    // 5. The WS snapshot now carries the running MET for the panel clock.
    //    /status renders from the same last snapshot the WS frames carry;
    //    it refreshes on the sim's 1 Hz MET tick.
    let st = poll_get(web, "/status", "\"launched\":true", 30);
    assert!(st.contains("\"launch_sim\":true"), "{}", st);
    // 5b. Issue #62 (part 2 of 2, now on live WS frames: with MET ticking
    //     the bridge rebroadcasts). Values are numerically plausible and
    //     real: CDU-X = MGA still carries the pushed 30 deg pitch (the
    //     platform state survives launch), the vehicle now points along
    //     the flight path so yaw is the LC-39 launch azimuth and pitch is
    //     the descending pitch program, stage is a flying stage, ST and
    //     MET advance, nothing was shut down.
    // ST counts continuously from sim arm (#63), so the old fixed
    // floors raced the new fast start: the first flying frame can be
    // emitted while MET is still 0.0x and ST has not crossed 2 s yet.
    // Both are monotonic wall clocks now — wait for the thresholds
    // instead of assuming the (cycle-speed) sim had already crossed
    // them.
    let f = ws.wait_for(
        |f| f.contains("\"launched\":true") && f.contains("\"stage\":\"S")
            && scalar(f, "st") >= 2.0
            && scalar(f, "met") > 0.0,
        "launched frame: flying stage, ST >= 2s, MET > 0",
    );
    // Exact stage equality, not an "S-" prefix: a mangled stage name must
    // fail here even if the flight races S-IC -> S-II under turbo+scale.
    assert!(
        ["S-IC", "S-II", "S-IVB"].contains(&qfield(&f, "stage").as_str()),
        "unknown flying stage: {}",
        f
    );
    assert!((scalar(&f, "mga") - 30.0).abs() < 0.6, "MGA must keep pushed CDU-X: {}", f);
    assert_eq!(scalar(&f, "oga"), 0.0, "only CDU-X was pushed: {}", f);
    assert_eq!(scalar(&f, "roll"), 0.0, "{}", f);
    assert!((scalar(&f, "yaw") - 74.05).abs() < 0.01, "launch azimuth: {}", f);
    let pitch = scalar(&f, "pitch");
    assert!(pitch > 0.0 && pitch <= 89.6, "pitch program out of range: {}", f);
    assert!(scalar(&f, "st") >= 2.0, "ST must count since sim start: {}", f);
    assert!(scalar(&f, "met") > 0.0, "MET must run after launch: {}", f);
    assert!(f.contains("\"shut_down\":false"), "{}", f);
    // 6. Instrument-dashboard flight telemetry (moonjs parity): the live
    //    velocity vector, altitude rate, altitude and downrange must
    //    appear on the WS frames and grow as the ascent model flies.
    // Floors are deliberately low (100 ft/s, exactly one early-flight
    // second): pad hold publishes exactly 0.0, so any nonzero live value
    // already proves the model drives the dashboard; on a loaded CI
    // runner the pump can starve, and high floors only lengthen the
    // starvation window without testing more.
    let fw = ws.wait_for(
        |f| f.contains("\"launched\":true")
            && scalar(f, "vx") > 100.0
            && scalar(f, "alt_ft") > 0.0,
        "flying frame with live velocity + altitude",
    );
    let vx = scalar(&fw, "vx");
    let vz = scalar(&fw, "vz");
    let ar = scalar(&fw, "alt_rate");
    assert!((ar - vz).abs() < 0.2, "alt rate must track vz: {} vs {}", ar, fw);
    let dr = scalar(&fw, "downrange_ft");
    assert!(vz > 0.0 && dr > 0.0, "ascent moving up/downrange: {}", fw);
    let v2 = (vx * vx + vz * vz).sqrt();
    assert!(v2 > 100.0 && v2 < 30_000.0, "implausible flight speed: {}", fw);
    // The same numbers on the read-only state endpoint, in order
    // [vx, vy, vz, alt_rate, alt_ft, downrange_ft]. The WS frame and the
    // GET sample different instants of a flight moving hundreds of ft/s
    // per wall-second under turbo+scale, so agree to within 50 %.
    let sb = get(web, "/launchsim/state");
    let fl = nums(&sb, "flight");
    assert_eq!(fl.len(), 6, "flight vector: {}", sb);
    assert!(fl[0] > 100.0 && fl[0] < 3.0 * vx.max(1.0) + 100.0,
        "state-endpoint vx disagrees with WS frame: {} vs {}", sb, fw);
    assert!(fl[4] > 0.0 && fl[4] >= scalar(&fw, "alt_ft"),
        "altitude must be live and non-decreasing between samples: {} vs {}", sb, fw);
}

/// Issue #62 panel controls: /launchsim/shutdown freezes the sim clock
/// (observable via `shut_down` in the snapshot + MET stops advancing),
/// and /launchsim/restart resets the server-side sim (MET back to 0,
/// stage OFF, IMU off) without restarting the AGC engine/ROM.
#[test]
fn launch_sim_shutdown_and_restart() {
    let (_k, web, _sim) = spawn(
        &["luminary131", "--dsky-web", "--dsky-web-port", "0", "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    post(web, "/launchsim/enable-imu");
    post(web, "/launchsim/launch");
    let body = poll_get(web, "/launchsim/state", "\"launched\":true", 30);
    assert!(scalar(&body, "met") > 0.0, "MET should be running before shutdown: {}", body);

    // Shut down: flag visible in the snapshot and the clock freezes.
    let resp = post(web, "/launchsim/shutdown");
    assert!(resp.contains("\"ok\":true"), "{}", &resp[..resp.len().min(80)]);
    let st = poll_get(web, "/status", "\"shut_down\":true", 30);
    assert!(st.contains("\"launched\":true"), "shutdown must not rewind state: {}", st);
    let m1 = scalar(&get(web, "/launchsim/state"), "met");
    std::thread::sleep(Duration::from_millis(600));
    let m2 = scalar(&get(web, "/launchsim/state"), "met");
    assert_eq!(m1, m2, "MET must be frozen after shutdown: {} vs {}", m1, m2);

    // Restart: server-side sim reset. MET/ST back to 0, stage OFF, IMU
    // and launch flags cleared (web engine itself keeps running).
    let resp = post(web, "/launchsim/restart");
    assert!(resp.contains("\"ok\":true"), "{}", &resp[..resp.len().min(80)]);
    let st = poll_get(web, "/status", "\"stage\":\"OFF\"", 30);
    assert!(st.contains("\"met\":0.0"), "MET not reset: {}", st);
    assert!(st.contains("\"shut_down\":false"), "shut flag not cleared: {}", st);
    let body = get(web, "/launchsim/state");
    assert!(body.contains("\"imu_on\":false"), "IMU flag not reset: {}", body);
    assert_eq!(scalar(&body, "met"), 0.0, "{}", body);
    // And the fresh sim runs again: re-enable IMU, clock starts moving.
    post(web, "/launchsim/enable-imu");
    poll_get(web, "/launchsim/state", "\"imu_on\":true", 30);
    poll_get(web, "/status", "\"imu_on\":true", 30);
}

/// The panel's route: HTTP POST buttons are the only trigger here, so a
/// regression in the POST handlers (not the TCP parser) fails this test.
#[test]
fn launch_sim_http_panel_paths() {
    let (_k, web, _sim) = spawn(
        &["luminary131", "--dsky-web", "--dsky-web-port", "0", "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    let resp = post(web, "/launchsim/enable-imu");
    assert!(resp.contains("\"ok\":true"), "{}", &resp[..resp.len().min(80)]);
    poll_get(web, "/launchsim/state", "\"imu_on\":true", 30);
    let resp = post(web, "/launchsim/launch");
    assert!(resp.contains("\"ok\":true"), "{}", &resp[..resp.len().min(80)]);
    poll_get(web, "/launchsim/state", "\"launched\":true", 30);
    // MET running shows up on /status for the panel clock.
    poll_get(web, "/status", "\"launched\":true", 30);
}

/// Issue #63: ST is wall-clock. Under `RAGC_TURBO` the engine burns
/// machine cycles ~100x faster than real time, so a cycle-derived sim
/// clock would blow the wall-clock bound here instantly. ST must also
/// run with `imu_on=false` (counts from sim arm, moonjs-style); MET
/// still waits for the launch event.
#[test]
fn st_advances_on_wall_clock_without_imu() {
    let (_k, web, _sim) = spawn(
        &["validation", "--dsky-web", "--dsky-web-port", "0", "--launch-sim", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "1")],
    );
    let b0 = get(web, "/launchsim/state");
    assert!(b0.contains("\"imu_on\":false"), "IMU must stay off here: {}", b0);
    let t0 = Instant::now();
    let s0 = scalar(&b0, "sim_t");
    std::thread::sleep(Duration::from_secs(4));
    let b1 = get(web, "/launchsim/state");
    let wall = t0.elapsed().as_secs_f64();
    let d = scalar(&b1, "sim_t") - s0;
    // 5 % of the interval, plus slack for the two HTTP round-trips that
    // bracket the measurement.
    let tol = 0.05 * wall + 0.1;
    assert!(
        (d - wall).abs() <= tol,
        "ST must track wall clock at scale 1: sim advanced {:.2}s in {:.2}s wall",
        d,
        wall
    );
    assert!(b1.contains("\"imu_on\":false"), "{}", b1);
    assert_eq!(scalar(&b1, "met"), 0.0, "MET stays 0 until launch: {}", b1);
}

/// Issue #63: a hot program switch (POST /switch) resets the launch
/// environment alongside the ROM reload — MET back to 0, stage OFF,
/// IMU and launch flags cleared — through the existing sim reset
/// command path.
#[test]
fn program_switch_resets_launch_sim() {
    let (_k, web, _sim) = spawn(
        &["luminary131", "--dsky-web", "--dsky-web-port", "0", "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    post(web, "/launchsim/enable-imu");
    post(web, "/launchsim/launch");
    poll_get(web, "/launchsim/state", "\"launched\":true", 30);
    // Must be visibly FLYING first: stage non-OFF and MET running, so a
    // later "OFF/0.0" can only come from the reset, not from a sim that
    // never started.
    let flying = poll_get(web, "/launchsim/state", "\"stage\":\"S-", 30);
    assert!(scalar(&flying, "met") > 0.0, "MET should be running before switch: {}", flying);

    let resp = post_body(web, "/switch", "{\"program\":\"luminary131\"}");
    assert!(resp.contains("\"ok\":true"), "{}", &resp[..resp.len().min(80)]);
    let st = poll_get(web, "/status", "\"stage\":\"OFF\"", 30);
    assert!(st.contains("\"met\":0.0"), "MET not reset: {}", st);
    let body = get(web, "/launchsim/state");
    assert!(body.contains("\"imu_on\":false"), "IMU flag not reset: {}", body);
    assert!(body.contains("\"launched\":false"), "launch flag not reset: {}", body);
}
