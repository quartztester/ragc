//! EVIDENCE (kept `#[ignore]`d): moonjs checklist flow on the LIVE
//! product stack -- `ragc comanche055 --dsky-web --launch-sim=sv5` with
//! the real environment feeds (ch30 pad words, CDU-FIFO gyro pulses,
//! LAT/AZ preload, sv5 ascent model), exactly the manual panel workflow
//! at svtsim.com/moonjs/checklist.html.
//!
//! Difference from sv5_checklist_drive.rs: the c055 retire stream is now
//! byte-identical to stock yaAGC THROUGH THE STARTUP-STORM ESCAPE
//! (commit caa07f7), so PROG 01 may actually run on the panel here. This
//! test records what it does: per-5 s PROBEFLOW rows (lamps, VERB/NOUN/
//! OPCODE, ch10 display-packet count, sim att[]) plus a PC-window
//! histogram (bucket Z>>9) and CH14/FB transitions from the engine's
//! stderr MCT/CMDBG stream (RUST_LOG=info + RAGC_CMDBG).
//!
//! Run: cargo test --release -p ragc --test moonjs_flow_evidence --
//!        --ignored --nocapture
use std::collections::{BTreeMap, BTreeSet};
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

/// Engine stderr consumer: parses `MCT: n Z: ppppp` + `CMDBG ... CH14 v`
/// lines into a PC histogram (bucket Z>>9) and a CH14 (FB) transition
/// list. Raw lines are dropped -- only the digest is kept.
struct MctTap {
    lines: std::sync::Arc<std::sync::Mutex<String>>,
    _reader: std::thread::JoinHandle<()>,
    hist: BTreeMap<u16, u64>,
    ch14_last: u16,
    ch14_changes: Vec<(u64, u16)>, // (mct_total, ch14)
    mct_last: u64,
    /// (MCT/1M bucket, source PC) -> restart-lead-in re-entries.
    z0_hist: BTreeMap<(u64, String), u64>,
}
impl MctTap {
    fn new(mut err: std::process::ChildStderr) -> MctTap {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let shared = lines.clone();
        let reader = std::thread::spawn(move || {
            let mut b = [0u8; 65536];
            loop {
                match err.read(&mut b) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut s = shared.lock().unwrap();
                        s.push_str(&String::from_utf8_lossy(&b[..n]));
                        if s.len() > 16 << 20 {
                            let cut = s.rfind('\n').unwrap_or(s.len());
                            s.drain(..cut);
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        MctTap {
            lines,
            _reader: reader,
            hist: BTreeMap::new(),
            ch14_last: u16::MAX,
            ch14_changes: Vec::new(),
            mct_last: 0,
            z0_hist: BTreeMap::new(),
        }
    }
    fn drain(&mut self) {
        let new = {
            let mut s = self.lines.lock().unwrap();
            let cut = s.rfind('\n').unwrap_or(0);
            s.drain(..cut).collect::<String>()
        };
        for l in new.lines() {
            // info!() prefixes every line ("[..] INFO  ragc] MCT: .."),
            // so locate the marker rather than stripping from the front.
            if let Some(pos) = l.find("MCT: ") {
                // "MCT: 4096 Z: 02051" -> whitespace-split tokens after
                // the marker are ["4096", "Z:", "02051"].
                let z = &l[pos + 5..];
                let mut it = z.split_whitespace();
                if let (Some(m), Some("Z:"), Some(octo)) =
                    (it.next(), it.next(), it.next())
                {
                    if let Ok(pc) = u16::from_str_radix(octo, 8) {
                        *self.hist.entry(pc >> 9).or_default() += 1;
                        self.mct_last = m.parse().unwrap_or(self.mct_last);
                    }
                }
            } else if let Some(pos) = l.find("entered Z0 from ") {
                // Restart-lead-in re-entries, bucketed by ~12 s of engine
                // MCT (1M cycles) for an early-vs-late churn comparison.
                let src = &l[pos + 16..pos + 21];
                *self.z0_hist.entry((self.mct_last / 1_000_000, src.to_string()))
                    .or_default() += 1;
            } else if let Some(i) = l.find(" CH14 ") {
                let v = &l[i + 6..i + 11];
                if let Ok(ch14) = u16::from_str_radix(v, 8) {
                    if ch14 != self.ch14_last {
                        self.ch14_changes.push((self.mct_last, ch14));
                        self.ch14_last = ch14;
                    }
                }
            }
        }
    }
    fn report(&mut self, tag: &str) {
        self.drain();
        let h: Vec<String> = self
            .hist
            .iter()
            .filter(|(_, c)| **c > 0)
            .map(|(b, c)| format!("{:02o}:{c}", b))
            .collect();
        eprintln!("PROBEFLOW {tag} hist(Z>>9) {h:?}");
        let ch: Vec<String> = self
            .ch14_changes
            .iter()
            .map(|(m, v)| format!("@{m} {:05o}", v))
            .collect();
        eprintln!("PROBEFLOW {tag} CH14 changes {ch:?}");
        // Z0 re-entry churn: totals by source, plus first vs last 1M-MCT
        // bucket (early- vs late-run comparison, task step 5).
        let mut tot: BTreeMap<&str, u64> = BTreeMap::new();
        for ((_, src), c) in &self.z0_hist {
            *tot.entry(src.as_str()).or_default() += c;
        }
        let t: Vec<String> = tot.iter().map(|(s, c)| format!("{s}:{c}")).collect();
        let first = self.z0_hist.iter().next().map(|((b, _), _)| *b);
        let last = self.z0_hist.iter().next_back().map(|((b, _), _)| *b);
        let bucket = |b: u64| -> String {
            self.z0_hist
                .iter()
                .filter(|((mb, _), _)| *mb == b)
                .map(|((_, s), c)| format!("{s}:{c}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (fb, lb) = (first.map(bucket).unwrap_or_default(), last.map(bucket).unwrap_or_default());
        eprintln!(
            "PROBEFLOW {tag} Z0 total {t:?} firstbucket {fb:?} lastbucket {lb:?} (buckets 1M MCT: {first:?}..{last:?})"
        );
    }
}

fn spawn(args: &[&str], envs: &[(&str, &str)]) -> (Kill, u16, MctTap) {
    let exe = env!("CARGO_BIN_EXE_ragc");
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24706")
        .env("RUST_LOG", "info")
        .env("RAGC_CMDBG", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let err = child.stderr.take().unwrap();
    let mut tap = MctTap::new(err);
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
            if let Some(p) = line.trim().strip_prefix("Web DSKY listening on http://127.0.0.1:") {
                web = p.trim().parse().unwrap_or(web);
            }
        }
    }
    (Kill(child), web, tap)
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
fn dump_of(status_body: &str) -> String {
    let i = match status_body.find("\"dump\":\"") {
        Some(i) => i + 8,
        None => return String::new(),
    };
    let rest = &status_body[i..];
    let end = rest.find('"').unwrap_or(rest.len());
    rest[..end].replace("\\n", "\n")
}
fn dump_field(status_body: &str, key: &str) -> String {
    for line in dump_of(status_body).lines() {
        if line.starts_with("R") || line.starts_with("LAMPS") {
            continue;
        }
        if let Some(pos) = line.find(&format!("{key} ")) {
            return line[pos + key.len() + 1..pos + key.len() + 3].to_string();
        }
    }
    String::new()
}
fn lamps(status_body: &str) -> String {
    for line in dump_of(status_body).lines() {
        if line.starts_with("LAMPS") {
            return line["LAMPS".len()..].trim().to_string();
        }
    }
    String::new()
}
fn reg(status_body: &str, n: usize) -> String {
    for line in dump_of(status_body).lines() {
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
    body[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == 'e' || *c == 'E')
        .collect::<String>()
        .parse()
        .unwrap_or(f64::NAN)
}
fn json_arr(body: &str, key: &str) -> String {
    let k = format!("\"{key}\":[");
    match body.find(&k) {
        Some(i) => {
            let r = &body[i + k.len()..];
            r[..r.find(']').unwrap_or_default()].to_string()
        }
        None => String::new(),
    }
}
fn json_str(body: &str, key: &str) -> String {
    let k = format!("\"{key}\":\"");
    match body.find(&k) {
        Some(i) => {
            let r = &body[i + k.len()..];
            r[..r.find('"').unwrap_or_default()].to_string()
        }
        None => String::new(),
    }
}
/// nth number of a JSON number array (att axis).
fn vecn(body: &str, key: &str, n: usize) -> f64 {
    json_arr(body, key)
        .split(',')
        .nth(n)
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(f64::NAN)
}

struct Ws {
    sock: TcpStream,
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
        let mut hs: Vec<u8> = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let mut b = [0u8; 512];
            match sock.read(&mut b) {
                Ok(0) => panic!("ws handshake closed"),
                Ok(n) => hs.extend_from_slice(&b[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => panic!("ws handshake: {}", e),
            }
            if hs.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
            assert!(Instant::now() < deadline, "ws handshake timeout");
        }
        Self { sock }
    }
    fn send_key(&mut self, k: &str) {
        let mask = [0x31, 0x22, 0x77, 0x44];
        let mut out = vec![0x81, 0x80 | k.len() as u8];
        out.extend_from_slice(&mask);
        out.extend(k.as_bytes().iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.sock.write_all(&out).unwrap();
        // Drain a bounded burst of downlink frames so the socket buffer does
        // not fill. Bounded (not read-until-timeout) on purpose: a healthy
        // engine (SDU downlink live + PROG servicing) broadcasts a snapshot
        // continuously, so an unbounded "read until 250 ms quiet" drain
        // would never terminate. The panel's own writer thread runs off
        // unbounded channels, so the engine never blocks on us skipping.
        let mut b = [0u8; 8192];
        for _ in 0..64 {
            match self.sock.read(&mut b) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => break, // 250 ms timeout: quiet enough for now
            }
        }
    }
}

#[ignore = "evidence: live-stack moonjs checklist flow (~8 min, env feeds live)"]
#[test]
fn moonjs_flow_evidence() {
    let (_k, web, mut tap) = spawn(
        &["comanche055", "--dsky-web", "--dsky-web-port", "0",
          "--launch-sim=sv5", "--launch-sim-port", "0"],
        &[("RAGC_TURBO", "1"), ("RAGC_SIM_TIME_SCALE", "10")],
    );
    eprintln!("PROBEFLOW web={web}");
    std::thread::sleep(Duration::from_secs(3));
    let b = body_of(&get(web, "/status"));
    eprintln!(
        "PROBEFLOW baseline lamps=[{}] OP={} V={} N={} dpk={} uf={}",
        lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"),
        dump_field(&b, "NOUN"), scalar(&b, "display_packets"), scalar(&b, "uplink_frames")
    );

    // (2) Enable IMU -> NO ATT must extinguish (poll /status LAMPS, cap 120 s).
    post(web, "/launchsim/enable-imu");
    let mut no_att_seen = lamps(&b).contains("NO ATT");
    let mut no_att_off = !no_att_seen;
    let t0 = Instant::now();
    let mut last_lamps = String::new();
    while t0.elapsed() < Duration::from_secs(120) && !no_att_off {
        tap.drain();
        let b = body_of(&get(web, "/status"));
        let l = lamps(&b);
        if l != last_lamps {
            eprintln!("PROBEFLOW imu lamps=[{}]", l);
            last_lamps = l.clone();
        }
        no_att_seen |= l.contains("NO ATT");
        no_att_off = no_att_seen && !l.contains("NO ATT");
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!(
        "PROBEFLOW gate2 no_att_seen={no_att_seen} no_att_off={no_att_off} t={:?}",
        t0.elapsed()
    );
    tap.report("t-imu");

    // (3) V37E01E + PRO -> PROG 01. Verbatim stock-harness key campaign
    // (c055_key_harness.c / keys_stock.txt KEY markers: 021 003 007 034
    // 020 001 034; keycodes VERB=17 ENTR=28 digit0=16, dsky-rs
    // lib.rs:74-89). The post-ENTR TC-0/TC-1602 MODECADR churn is stock
    // Comanche055 behavior on the erasable's empty MODECADR cell
    // (c055_oracle_dump.rs:151-157 + mirror TWIN arm), not a ragc
    // divergence. PRO is momentary: "pro"/"prorel" drive the ch32 bit-14
    // discrete (webdsky.rs:232).
    let mut ws = Ws::open(web);
    for k in ["verb", "three", "seven", "entr", "zero", "one", "entr"] {
        ws.send_key(k);
        std::thread::sleep(Duration::from_millis(150));
    }
    std::thread::sleep(Duration::from_millis(1500));
    ws.send_key("pro");
    std::thread::sleep(Duration::from_millis(400));
    ws.send_key("prorel");
    std::thread::sleep(Duration::from_millis(2000));
    let b = body_of(&get(web, "/status"));
    eprintln!(
        "PROBEFLOW postkeys lamps=[{}] OP={} V={} N={} dpk={} uf={}",
        lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"),
        dump_field(&b, "NOUN"), scalar(&b, "display_packets"), scalar(&b, "uplink_frames")
    );

    // (3..5) Observe 240 s: 5 s PROBEFLOW cadence + PC histogram phases.
    let o0 = Instant::now();
    let mut seen_ops: BTreeSet<String> = BTreeSet::new();
    let mut op01 = false;
    let mut last_row = String::new();
    while o0.elapsed() < Duration::from_secs(240) {
        std::thread::sleep(Duration::from_secs(5));
        tap.drain();
        let b = body_of(&get(web, "/status"));
        let sb = body_of(&get(web, "/launchsim/state"));
        let op = dump_field(&b, "OPCODE");
        if !op.is_empty() && op != "  " {
            if seen_ops.insert(op.clone()) {
                eprintln!("PROBEFLOW opcode {op} first sighted t={}s", o0.elapsed().as_secs());
            }
        }
        op01 |= op == "01";
        let row = format!(
            "lamps=[{}] OP={op} V={} N={} dpk={} met={} att=[{}] stage={}",
            lamps(&b), dump_field(&b, "VERB"), dump_field(&b, "NOUN"),
            scalar(&b, "display_packets"), scalar(&sb, "met"),
            json_arr(&sb, "att"), json_str(&sb, "stage")
        );
        if row != last_row {
            eprintln!("PROBEFLOW t={}s {row}", o0.elapsed().as_secs());
            last_row = row;
        }
        if o0.elapsed().as_secs() % 60 < 6 {
            tap.report(&format!("t={}", o0.elapsed().as_secs()));
        }
    }
    tap.report("t240");
    let sb = body_of(&get(web, "/launchsim/state"));
    eprintln!(
        "PROBEFLOW observe-end op01={op01} seen={seen_ops:?} att=[{}] pitch={:.2} yaw={:.2}",
        json_arr(&sb, "att"), vecn(&sb, "att", 0), vecn(&sb, "att", 2)
    );

    // (6..) If the display moved (any non-blank opcode seen), continue:
    // LAUNCH and watch 180 s for OPCODE 11 + R1 velocity ticks.
    let launched = sb.contains("\"launched\":true");
    if !seen_ops.is_empty() && !launched {
        post(web, "/launchsim/launch");
        eprintln!("PROBEFLOW launch posted t={}s", o0.elapsed().as_secs());
        let l0 = Instant::now();
        let mut op11 = false;
        let mut last_r = String::new();
        while l0.elapsed() < Duration::from_secs(180) {
            std::thread::sleep(Duration::from_secs(2));
            tap.drain();
            let b = body_of(&get(web, "/status"));
            let op = dump_field(&b, "OPCODE");
            if op == "11" && !op11 {
                op11 = true;
                eprintln!("PROBEFLOW OPCODE=11 t={}s R1={} V={} N={}",
                    o0.elapsed().as_secs(), reg(&b, 1),
                    dump_field(&b, "VERB"), dump_field(&b, "NOUN"));
            }
            let r = format!("{}|{}|{}", reg(&b, 1), reg(&b, 2), reg(&b, 3));
            if !last_r.is_empty() && r != last_r && r != "||" {
                eprintln!("PROBEFLOW R-tick {last_r} -> {r} (op={op}) t={}s",
                    o0.elapsed().as_secs());
            }
            if r != "||" {
                last_r = r;
            }
        }
        tap.report("t-launch+180");

        // (11) V82 spot check: R1/R2 apogee/perigee.
        for k in ["verb", "eight", "two", "entr"] {
            ws.send_key(k);
            std::thread::sleep(Duration::from_millis(150));
        }
        std::thread::sleep(Duration::from_millis(4000));
        let b = body_of(&get(web, "/status"));
        eprintln!("PROBEFLOW V82 lamps=[{}] OP={} V={} N={} R1={} R2={}",
            lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"),
            dump_field(&b, "NOUN"), reg(&b, 1), reg(&b, 2));
    }

    // Final evidence row.
    let b = body_of(&get(web, "/status"));
    let sb = body_of(&get(web, "/launchsim/state"));
    eprintln!(
        "PROBEFLOW final lamps=[{}] OP={} V={} N={} met={} launched={} stage={} att=[{}] flight=[{}] R1={} R2={} R3={}",
        lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"),
        dump_field(&b, "NOUN"), scalar(&sb, "met"), sb.contains("\"launched\":true"),
        json_str(&sb, "stage"), json_arr(&sb, "att"), json_arr(&sb, "flight"),
        reg(&b, 1), reg(&b, 2), reg(&b, 3)
    );
}
