//! THROWAWAY stall hunt (#[ignore]): run comanche055 + launchsim directly
//! with RUST_LOG=info so the existing `MCT: N Z: aaaaa` heartbeat lines
//! (main.rs:429-436, every 4096 cycles) stream the PC to stderr. Drive the
//! checklist (rset, enable-imu, 8 s, V37E01E), sample /status +
//! /launchsim/state every second for 60 s, histogram the PC samples by 1K
//! ROM window, print STALLHUNT lines. Evidence only; no assertions.
//!
//! Run: cargo test --release -p ragc --test stall_hunt -- --ignored --nocapture
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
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
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut hs: Vec<u8> = Vec::new();
        let hdr_end = loop {
            let mut b = [0u8; 512];
            match sock.read(&mut b) {
                Ok(0) => panic!("ws handshake closed"),
                Ok(n) => hs.extend_from_slice(&b[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => panic!("ws handshake: {}", e),
            }
            if let Some(i) = hs.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            assert!(Instant::now() < deadline, "ws handshake timeout");
        };
        let mut buf = Vec::new();
        buf.extend_from_slice(&hs[hdr_end..]);
        Self { sock, buf }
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
        if let Ok(n) = self.sock.read(&mut b) {
            self.buf.extend_from_slice(&b[..n]);
        }
    }
}

/// Latest complete WS text frame payload in `buf` (server frames are
/// unmasked; payload len < 126 for snapshots).
fn last_ws_text(buf: &[u8]) -> String {
    let mut best = String::new();
    let mut i = 0usize;
    while i + 2 <= buf.len() {
        let op = buf[i] & 0x0f;
        let mut len = (buf[i + 1] & 0x7f) as usize;
        let mut hdr = 2usize;
        if len == 126 {
            if i + 4 > buf.len() {
                break;
            }
            len = ((buf[i + 2] as usize) << 8) | buf[i + 3] as usize;
            hdr = 4;
        } else if len == 127 {
            if i + 10 > buf.len() {
                break;
            }
            len = buf[i + 2..i + 10].iter().fold(0usize, |a, b| (a << 8) | *b as usize);
            hdr = 10;
        }
        if i + hdr + len > buf.len() {
            break;
        }
        if op == 0x1 {
            best = String::from_utf8_lossy(&buf[i + hdr..i + hdr + len]).to_string();
        }
        i += hdr + len;
    }
    best
}

fn jval(s: &str, key: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix(&format!("\"{}\":[\"", key)) {
        let mut out = String::new();
        let mut it = rest.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                out.push(it.next()?);
            } else if c == '"' {
                break;
            } else {
                out.push(c);
            }
        }
        return Some(out);
    }
    let k = format!("\"{}\":", key);
    let i = s.find(&k)? + k.len();
    let v = s[i..].split('&').next()?.split('"').next()?;
    Some(v.to_string())
}

#[test]
#[ignore = "throwaway stall hunt: comanche055+launchsim PC histogram while PROG 01 parks"]
fn stall_hunt() {
    let exe = env!("CARGO_BIN_EXE_ragc");
    let mut child = Command::new(exe)
        .args([
            "comanche055",
            "--dsky-web",
            "--dsky-web-port",
            "0",
            "--launch-sim=sv5",
            "--launch-sim-port",
            "0",
        ])
        .env("RAGC_TURBO", "1")
        .env("RAGC_SIM_TIME_SCALE", "20")
        .env("RAGC_DSKY_PORT", "24705")
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_CMDBG", "1")
        .env("RUST_LOG", "info")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // stdout: listener lines. stderr: MCT heartbeat lines -> shared PC log.
    let mut out = String::new();
    let mut web = 0u16;
    let mut sim = 0u16;
    let mut so = child.stdout.take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut buf = [0u8; 512];
    while web == 0 || sim == 0 {
        assert!(Instant::now() < deadline, "no listeners in stdout: {}", out);
        match so.read(&mut buf) {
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

    // stderr reader thread: keep last-5 lines + full Z stream.
    let se = child.stderr.take().unwrap();
    let _k = Kill(child);
    let log: Arc<Mutex<(Vec<String>, Vec<String>, Vec<String>)>> =
        Arc::new(Mutex::new((Vec::new(), Vec::new(), Vec::new())));
    {
        let log = log.clone();
        std::thread::spawn(move || {
            let rd = BufReader::new(se);
            for line in rd.lines().flatten() {
                let mut g = log.lock().unwrap();
                if let Some(i) = line.find("Z: ") {
                    let z = line[i + 3..].chars().take(5).collect::<String>();
                    if z.chars().all(|c| c.is_ascii_digit()) {
                        g.1.push(z);
                    }
                }
                if line.contains("CMDBG") {
                    g.2.push(line.clone());
                }
                g.0.push(line);
                if g.0.len() > 5 {
                    g.0.remove(0);
                }
            }
        });
    }

    let mut ws = Ws::open(web);
    std::thread::sleep(Duration::from_secs(3));
    ws.send_key("rset");
    std::thread::sleep(Duration::from_millis(500));
    let b = body_of(&get(web, "/status"));
    eprintln!("STALLHUNT pre-imu lamps=[{}] op={} v={} n={}", lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"), dump_field(&b, "NOUN"));
    post(web, "/launchsim/enable-imu");
    std::thread::sleep(Duration::from_secs(8));
    for k in ["verb", "three", "seven", "entr", "zero", "one", "entr"] {
        ws.send_key(k);
        std::thread::sleep(Duration::from_millis(150));
    }
    ws.send_key("pro");
    std::thread::sleep(Duration::from_millis(500));
    let b = body_of(&get(web, "/status"));
    eprintln!("STALLHUNT after-keys lamps=[{}] op={} v={} n={} uplink={}", lamps(&b), dump_field(&b, "OPCODE"), dump_field(&b, "VERB"), dump_field(&b, "NOUN"), scalar(&b, "uplink_frames"));
    std::fs::write(r"C:\Users\erikc\AppData\Local\Temp\opencode\status_raw.txt", &b).unwrap();

    let att0 = vec0(&body_of(&get(web, "/launchsim/state")), "att");
    let mut last_hist_len = 0usize;
    let mut last_disp = -1.0f64;
    let mut last_snap = String::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut sec = 0usize;
    while Instant::now() < deadline {
        ws.drain();
        std::thread::sleep(Duration::from_secs(1));
        sec += 1;
        let b = body_of(&get(web, "/status"));
        let st = body_of(&get(web, "/launchsim/state"));
        ws.drain(); // latest panel snapshot: r/verb/noun/opcode from DSKY SM
        let snap = last_ws_text(&mut ws.buf);
        let jf = |k: &str| -> String {
            jval(&snap, k).unwrap_or_else(|| "--".into())
        };
        let jrn = |i: usize| -> String {
            let rest = match snap.strip_prefix("\"r\":[\"") {
                Some(r) => r,
                None => return "--".into(),
            };
            let quoted: Vec<&str> = rest.split("\",\"").collect();
            quoted
                .get(i)
                .map(|s| s.trim_end_matches(|c| c == '"' || c == ']'))
                .unwrap_or("--")
                .to_string()
            .replace('}', "")
        };
        let g = log.lock().unwrap();
        let newz: Vec<String> = g.1[last_hist_len..].to_vec();
        let hot = top_window(&newz);
        last_hist_len = g.1.len();
        let zlast = g.1.last().cloned().unwrap_or_default();
        drop(g);
        let disp = scalar(&b, "display_packets");
        if disp != last_disp {
            last_disp = disp;
            eprintln!("STALLHUNT s{} DISPLAY-PACKETS {}", sec, disp);
        }
        if snap != last_snap {
            last_snap = snap.clone();
            eprintln!("STALLHUNT s{} SNAP v={} n={} op={} r=[{}|{}|{}] flash={}", sec, jf("verb"), jf("noun"), jf("opcode"), jrn(0), jrn(1), jrn(2), jval(&snap, "flash").unwrap_or_default());
        }
        eprintln!(
            "STALLHUNT s{} lamps=[{}] op={} v={} n={} disp={} V={} N={} OP={} r=[{}|{}|{}] att0={:.3} z={} newsamples={} hot={}",
            sec,
            lamps(&b),
            dump_field(&b, "OPCODE"),
            dump_field(&b, "VERB"),
            dump_field(&b, "NOUN"),
            scalar(&b, "display_packets"),
            jf("verb"),
            jf("noun"),
            jf("opcode"),
            jrn(0),
            jrn(1),
            jrn(2),
            vec0(&st, "att"),
            zlast,
            newz.len(),
            hot
        );
    }
    let att1 = vec0(&body_of(&get(web, "/launchsim/state")), "att");
    let bend = body_of(&get(web, "/status"));
    std::fs::write(r"C:\Users\erikc\AppData\Local\Temp\opencode\status_raw_end.txt", &bend).unwrap();

    // Final histogram over the whole Z stream.
    let g = log.lock().unwrap();
    std::fs::write(
        r"C:\Users\erikc\AppData\Local\Temp\opencode\stall_zstream.txt",
        g.1.join("\n"),
    )
    .unwrap();
    std::fs::write(
        r"C:\Users\erikc\AppData\Local\Temp\opencode\cmdbg.txt",
        g.2.join("\n"),
    )
    .unwrap();
    let mut hist: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for z in &g.1 {
        *hist.entry(z[..3].to_string()).or_default() += 1;
    }
    let mut hv: Vec<_> = hist.into_iter().collect();
    hv.sort_by_key(|e| std::cmp::Reverse(e.1));
    eprintln!("STALLHUNT att moved: {:.3} -> {:.3}", att0, att1);
    eprintln!("STALLHUNT histogram top 15 (window=Z>>9, 1K words):");
    for (w, n) in hv.iter().take(15) {
        eprintln!("  {}xxxx(o) count {} (window 0o{}000)", w, n, w);
    }
    let mut raw: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for z in &g.1 {
        *raw.entry(z.as_str()).or_default() += 1;
    }
    let mut rv: Vec<_> = raw.into_iter().collect();
    rv.sort_by_key(|e| std::cmp::Reverse(e.1));
    eprintln!("STALLHUNT hot raw Z top 15:");
    for (z, n) in rv.iter().take(15) {
        eprintln!("  Z {} count {}", z, n);
    }
    eprintln!("STALLHUNT last 5 stderr lines:");
    for l in g.0.iter() {
        eprintln!("  {}", l);
    }
}

fn top_window(zs: &[String]) -> String {
    let mut h: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for z in zs {
        *h.entry(z[..3].to_string()).or_default() += 1;
    }
    let mut v: Vec<_> = h.into_iter().collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    v.into_iter().take(3).map(|(w, n)| format!("0o{}000x{}", w, n)).collect::<Vec<_>>().join(",")
}

/// Decode the hot PC ranges out of the ROM: fixed-bank windows
/// 0o2000-0o3777 = bank (Z>>10) at off (Z&0o777); variable windows
/// 0o4000-0o17777 = physical bank (Z>>10)-4. Both rope mappings agree for
/// banks >= 4 (BANK_IDX_REF is identity there).
#[test]
#[ignore = "throwaway: disassemble the stall-hunt hot windows"]
fn decode_hot_windows() {
    let rope = ragc_ropes::COMANCHE055_ROPE;
    let w = |b: usize, o: usize| -> u16 {
        const REF: [usize; 36] = [2, 3, 0, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35];
        (u16::from_be(rope[REF[b]][o]) >> 1) & 0x7fff
    };
    let map = |z: usize| -> (usize, usize) {
        if (0o2000..0o4000).contains(&z) {
            (3, z - 0o2000)
        } else {
            (z >> 10, z & 0o1777)
        }
    };
    // Fingerprint check: GOJAM must live at physical 0o4000 and read
    // `RELINT EXTEND ...`.
    println!("GOJAM words @4000: {:06o} {:06o} {:06o} {:06o}", w(2, 0), w(2, 1), w(2, 2), w(2, 3));
    for (lo, hi) in [(0o5320usize, 0o5360usize), (0o1600, 0o1610), (0o170, 0o200)] {
        println!("== window {:05o}-{:05o} ==", lo, hi);
        for z in lo..hi {
            let (rb, off) = map(z);
            let x = w(rb, off);
            let di = ragc_core::disasm::disasm(0, x);
            let mm = di.as_ref().map(|i| format!("{:?}", i.mnem)).unwrap_or_else(|_| "ERR".into());
            // For TC/TCF show the target operand too.
            let dat = di.map(|i| i.get_data_bits()).unwrap_or(0);
            println!("  Z {:05o} (rom b{} off {:04o}) word {:06o} {} {:05o}", z, rb, off, x, mm, dat);
        }
    }
    // Also: hot loop tail — follow TCF 0o12405 chain: dump rom b2 off
    // 0x400-0x440 and whatever it jumps to.
    for z in 0o5200..0o5220usize {
        let (rb, off) = map(z);
        let x = w(rb, off);
        let di = ragc_core::disasm::disasm(0, x);
        let mm = di.as_ref().map(|i| format!("{:?}", i.mnem)).unwrap_or_else(|_| "ERR".into());
        let dat = di.map(|i| i.get_data_bits()).unwrap_or(0);
        println!("  Z {:05o} (rom b{} off {:04o}) word {:06o} {} {:05o}", z, rb, off, x, mm, dat);
    }
    let _ = |z: usize| map(z);
    let _ = map(0o3300);
}

/// Transition analysis on the captured Z stream: which loop calls which.
#[test]
#[ignore = "throwaway: analyze captured stall_zstream.txt"]
fn zstream_transitions() {
    let Ok(txt) = std::fs::read_to_string(r"C:\Users\erikc\AppData\Local\Temp\opencode\stall_zstream.txt") else {
        println!("no zstream file yet (run stall_hunt first)");
        return;
    };
    let zs: Vec<u32> = txt.lines().filter_map(|l| u32::from_str_radix(l.trim(), 8).ok()).collect();
    let grp = |z: u32| -> &'static str {
        let z = z as usize;
        if z == 0 {
            "Z0"
        } else if (0o4000..0o4100).contains(&z) {
            "GOJ:40xx"
        } else if (0o2000..0o2100).contains(&z) {
            "L:20xx"
        } else if (0o3100..0o3140).contains(&z) {
            "M:31xx"
        } else if (0o3300..0o3360).contains(&z) {
            "B:33xx"
        } else if (0o3420..0o3460).contains(&z) {
            "N:34xx"
        } else if (0o5600..0o5630).contains(&z) {
            "D:56xx"
        } else {
            "other"
        }
    };
    let mut tr: std::collections::BTreeMap<(String, String), usize> = std::collections::BTreeMap::new();
    for p in zs.windows(2) {
        let (a, b) = (grp(p[0]), grp(p[1]));
        if a != b {
            *tr.entry((a.to_string(), b.to_string())).or_default() += 1;
        }
    }
    let mut v: Vec<_> = tr.into_iter().collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    println!("top group transitions ({} samples):", zs.len());
    for ((a, b), n) in v.iter().take(20) {
        println!("  {} -> {} : {}", a, b, n);
    }
    // Exact predecessor raw PCs of entries into Z==0 (runs of 0 collapse).
    let mut pred: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    for i in 1..zs.len() {
        if zs[i] == 0 && zs[i - 1] != 0 {
            *pred.entry(zs[i - 1]).or_default() += 1;
        }
    }
    let mut pv: Vec<_> = pred.into_iter().collect();
    pv.sort_by_key(|e| std::cmp::Reverse(e.1));
    println!("predecessor PCs before Z0 runs:");
    for (z, n) in pv.iter().take(15) {
        println!("  {:05o} : {}", z, n);
    }
    // Duty cycle per group.
    let mut cnt: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for z in &zs {
        *cnt.entry(grp(*z)).or_default() += 1;
    }
    for (g, n) in cnt {
        println!("  duty {}: {:.1}%", g, 100.0 * n as f64 / zs.len() as f64);
    }
}
