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

fn tcp_send(port: u16, msg: &str) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(format!("{}\n", msg).as_bytes()).unwrap();
    s.flush().unwrap();
}

#[test]
fn launch_sim_off_changes_nothing() {
    let (_k, web, _sim) = spawn(&["validation", "--dsky-web", "--dsky-web-port", "0"], &[]);
    let st = get(web, "/status");
    assert!(!st.contains("launch_sim"), "snapshot gained fields with sim off: {}", st);
    assert!(post(web, "/launchsim/enable-imu").starts_with("HTTP/1.1 400"));
    assert!(post(web, "/launchsim/launch").starts_with("HTTP/1.1 400"));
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

    // 1. Additive snapshot fields ride every WS frame while the sim is on.
    let mut ws = TcpStream::connect(("127.0.0.1", web)).unwrap();
    ws.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    ws.write_all(
        b"GET /ws HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
          Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    )
    .unwrap();
    let mut hs = String::new();
    let mut b = [0u8; 1];
    while !hs.ends_with("\r\n\r\n") {
        ws.read_exact(&mut b).unwrap();
        hs.push(b[0] as char);
        assert!(hs.len() < 4096);
    }
    assert!(hs.starts_with("HTTP/1.1 101"), "{}", hs);
    let ws_deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut h = [0u8; 2];
        ws.read_exact(&mut h).unwrap();
        let mut len = (h[1] & 0x7f) as usize;
        if len == 126 {
            let mut t = [0u8; 2];
            ws.read_exact(&mut t).unwrap();
            len = u16::from_be_bytes(t) as usize;
        }
        let mut p = vec![0u8; len];
        ws.read_exact(&mut p).unwrap();
        let f = String::from_utf8_lossy(&p).into_owned();
        if f.contains("\"launch_sim\":true") && f.contains("\"imu_on\":false") {
            break; // snapshot with launch fields observed
        }
        assert!(Instant::now() < ws_deadline, "no launch_sim in frames");
    }

    // 2. Enable IMU over the AGCNET-style TCP protocol, not HTTP.
    tcp_send(sim, "{\"msg\":\"enable-imu\"}");
    poll_get(web, "/launchsim/state", "\"imu_on\":true", 30);

    // 3. Attitude injection: CDU-X must land at pitch x 65536/360 counts
    //    after the next push (this is the exact agc_net.c era path).
    tcp_send(sim, "{\"msg\":\"attitude\",\"pitch\":30,\"roll\":0,\"yaw\":0}");
    let deadline = Instant::now() + Duration::from_secs(30);
    let target = (30.0f64 * 65536.0 / 360.0).round();
    loop {
        let b = get(web, "/launchsim/state");
        let era = nums(&b, "era_cdu");
        if (era[0] - target).abs() <= 2.0 {
            break;
        }
        assert!(Instant::now() < deadline, "CDU-X never tracked attitude; last {}", b);
        std::thread::sleep(Duration::from_millis(200));
    }

    // 4. Launch over the TCP protocol: ascent model + MET must start.
    //    The TCP message is the only trigger here (mutation-sensitive);
    //    the HTTP POST panel path is covered by its own test below.
    tcp_send(sim, "{\"msg\":\"launch\"}");
    poll_get(web, "/launchsim/state", "\"launched\":true", 30);
    // MET advances on the accelerated clock; PIPA-Z accumulates 1g pulses.
    let m1: f64;
    {
        let body = poll_get(web, "/launchsim/state", "\"met\":", 30);
        m1 = scalar(&body, "met");
        let pipa = nums(&body, "pipa");
        assert!(pipa.iter().any(|v| *v != 0.0), "PIPA cells silent: {}", body);
    }
    std::thread::sleep(Duration::from_millis(400));
    let m2 = scalar(&get(web, "/launchsim/state"), "met");
    assert!(m2 > m1, "MET not advancing: {} -> {}", m1, m2);

    // 5. The WS snapshot now carries the running MET for the panel clock.
    //    /status renders from the same last snapshot the WS frames carry;
    //    it refreshes on the sim's 1 Hz MET tick.
    let st = poll_get(web, "/status", "\"launched\":true", 30);
    assert!(st.contains("\"launch_sim\":true"), "{}", st);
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
