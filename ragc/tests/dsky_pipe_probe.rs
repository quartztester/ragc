//! dsky socket pipe probe (stall debug): spawn ragc comanche055 headless
//! (no web bridge, no launchsim), act as the single yaAGC-protocol client on
//! the DSKY socket, and count ch10 display packets per second for ~20 s.
//! Separates "core stops emitting" from "webdsky bridge stalls".
//! Run: cargo test --release -p ragc --test dsky_pipe_probe -- --ignored --nocapture
use std::convert::TryInto;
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

#[test]
#[ignore = "live dsky-socket packet-rate probe (~30 s)"]
fn dsky_pipe_packet_rate() {
    let exe = env!("CARGO_BIN_EXE_ragc");
    let mut child = Command::new(exe)
        .args(["comanche055"])
        .env("RAGC_DOWNRUPT_PORT", "0")
        .env("RAGC_DSKY_PORT", "24705")
        .env("RAGC_TURBO", "1")
        .env("RUST_LOG", "warn")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _k = Kill(child);
    // wait for the DSKY server to come up
    let mut sock = loop {
        match TcpStream::connect("127.0.0.1:24705") {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    sock.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    let t0 = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut ch10 = 0usize;
    let mut pkts = 0usize;
    let mut last_report = 0usize;
    let mut last_ch10 = 0usize;
    let mut ch_hist = std::collections::BTreeMap::<u8, usize>::new();
    while t0.elapsed() < Duration::from_secs(20) {
        match sock.read(&mut chunk) {
            Ok(0) => {
                println!("EOF from server at {:.1}s pkts={}", t0.elapsed().as_secs_f64(), pkts);
                break;
            }
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                let used = buf.len() - buf.len() % 4;
                for i in (0..used).step_by(4) {
                    let p: [u8; 4] = buf[i..i + 4].try_into().unwrap();
                    // yaAGC IO packet: byte0 = channel<<2 | ...; use dsky_rs parser
                    if let Some((ch, _v, _u)) = dsky_rs::wire::parse_io_packet(p) {
                        pkts += 1;
                        *ch_hist.entry(ch as u8).or_insert(0) += 1;
                        if ch == 0o10 {
                            ch10 += 1;
                        }
                    }
                }
                buf.drain(..used);
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                let secs = t0.elapsed().as_secs_f64() as usize;
                if secs > last_report {
                    println!(
                        "t={:02}s pkts={} ch10={} (ch10 delta {})",
                        secs, pkts, ch10, ch10 - last_ch10
                    );
                    last_report = secs;
                    last_ch10 = ch10;
                }
            }
            Err(e) => {
                println!("read error at {:.1}s: {}", t0.elapsed().as_secs_f64(), e);
                break;
            }
        }
    }
    let mut hist: Vec<(&u8, &usize)> = ch_hist.iter().collect();
    hist.sort_by_key(|kv| std::cmp::Reverse(*kv.1));
    println!("FINAL pkts={} ch10={} hist(top10)={}", pkts, ch10,
        hist.iter().take(10).map(|(c, u)| format!("ch{:o}:{}", c, u)).collect::<Vec<_>>().join(" "));
    // Liveness = total IO packets flowing. ch10 alone is NOT a liveness
    // signal: DskyDisplay dedups identical display words (stock behavior),
    // and an idle SERVICER display rarely changes, so a low ch10 count is
    // legitimate.
    assert!(pkts > 100, "dsky socket pipe died: only {} packets in 20 s", pkts);
}
