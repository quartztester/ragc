//! c055 key-drive probe (stall debug): run Comanche055 in-process against
//! the REAL ragc-periph DskyDisplay (its yaAGC-protocol TCP server), drive
//! the launch checklist keystrokes exactly as the web panel does (dsky-rs
//! press_frames/pro_frames), and watch the ch10/ch11 packet stream for
//! VERB/NOUN acceptance. Decides "KEYRUPT/display task dead in core+periph"
//! vs "webdsky/launchsim harness delta".
//! Run: cargo test --release -p ragc --test c055_key_drive -- --ignored --nocapture
use ragc_core::consts::cpu::REG_PC;
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

/// Scratch-file path in the host temp dir (portable; this is a diagnostic).
fn tpath(n: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(n)
}
use std::convert::TryInto;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

static W34: AtomicUsize = AtomicUsize::new(0);
static W35: AtomicUsize = AtomicUsize::new(0);

struct CountingPeriph;
impl AgcIoPeriph for CountingPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, c: usize, _v: u16) {
        match c & 0o377 {
            0o34 => W34.fetch_add(1, Ordering::Relaxed),
            0o35 => W35.fetch_add(1, Ordering::Relaxed),
            _ => 0,
        };
    }
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

/// Step the CPU until `n` instructions retire (PC change), draining and
/// forwarding the ch10/ch11 output digest like main.rs does, and landing
/// queued uplink ch32 words in the bus latch (main.rs's inject drain).
/// Census of interrupt-vector entries (take_rupt_request 0o4000+4*i),
/// exported in LAST_HOT.
static LAST_HOT: Mutex<[usize; 8]> = Mutex::new([0; 8]);
fn hot_vec(z: u16) -> Option<usize> {
    Some(match z {
        0o4000 => 0, // RESET
        0o4010 => 1, // T5
        0o4014 => 2, // T3
        0o4020 => 3, // T4
        0o4024 => 4, // KEY1
        0o4030 => 5, // KEY2
        0o4034 => 6, // UP
        0o4040 => 7, // DOWN
        _ => return None,
    })
}

fn hot_label(i: usize) -> &'static str {
    ["RST", "T5", "T3", "T4", "K1", "K2", "UP", "DN"][i]
}

fn dump_hot(tag: &str) {
    let h = LAST_HOT.lock().unwrap();
    let parts: Vec<String> = h
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}={}", hot_label(i), c))
        .collect();
    println!("KEYPROBE HOT {}: {}", tag, parts.join(" "));
}

/// Rolling (z, FB) ring so we can see WHICH bank each retire ran in:
/// the KEYRUPT vector entry alone doesn't prove KEYRUPT1 executed — FB
/// identifies the bank the vector's jump landed in.
static ZRING: Mutex<std::collections::VecDeque<(u16, u16)>> =
    Mutex::new(std::collections::VecDeque::new());
static KEYSTREAM: Mutex<String> = Mutex::new(String::new());
static PRO_SENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn zpush(z: u16, fb: u16) {
    let mut r = ZRING.lock().unwrap();
    if r.len() == 24 {
        r.pop_front();
    }
    r.push_back((z, fb));
}
fn zdump(tag: &str) {
    let r = ZRING.lock().unwrap();
    let s: Vec<String> = r.iter().map(|(z, f)| format!("{:o}:{:o}", z, f)).collect();
    println!("KEYPROBE ZRING after {}: {}", tag, s.join(" "));
}

/// Retire context captured at the first few entries into the RESET vector
/// (z==04000): shows WHO triggered the restart.
static RST_CTX: Mutex<Vec<Vec<(u16, u16)>>> = Mutex::new(Vec::new());
static RST_IR: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static CAPTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn rst_ctx(z: u16, cpu: &mut AgcCpu) {
    if z != 0o4000 || !CAPTURE.load(Ordering::Relaxed) {
        return;
    }
    let mut v = RST_CTX.lock().unwrap();
    if v.len() >= 4 {
        return;
    }
    v.push(ZRING.lock().unwrap().iter().cloned().collect());
    // E:016 = the AGC interrupt-cause register the RESTART handler reads.
    RST_IR.lock().unwrap().push(cpu.read(0o16));
}
fn rst_dump() {
    let irs = RST_IR.lock().unwrap();
    for (i, ctx) in RST_CTX.lock().unwrap().iter().enumerate() {
        let s: Vec<String> = ctx
            .iter()
            .map(|(z, f)| format!("{:o}:{:o}", z, f))
            .collect();
        println!("KEYPROBE RESTART#{} IR={:o} ctx: {}", i + 1, irs[i], s.join(" "));
    }
}

fn retire(cpu: &mut AgcCpu, n: usize, ch32_rx: &crossbeam_channel::Receiver<(u16, u16)>) {
    let mut prev = cpu.read(REG_PC);
    let mut got = 0;
    let mut steps = 0;
    while got < n {
        let z = cpu.read(REG_PC);
        cpu.step();
        steps += 1;
        assert!(steps < n * 64 + 10_000, "runaway at z={:o}", z);
        let nz = cpu.read(REG_PC);
        if nz != prev {
            got += 1;
            prev = nz;
            {
                // Capture 6000 retires from the first KEY1 vector entry for
                // diffing against the core-only stream (c055_vec_probe).
                let mut s = KEYSTREAM.lock().unwrap();
                if z == 0o4020 && PRO_SENT.load(Ordering::Relaxed) && !s.contains("###") {
                    s.push_str("### pro\n");
                }
                if s.contains("### pro") && !s.contains("### full") {
                    s.push_str(&format!(
                        "{:05o} {:06o} {:06o}\n",
                        z,
                        cpu.read(ragc_core::consts::cpu::REG_EB),
                        cpu.read(ragc_core::consts::cpu::REG_FB)
                    ));
                    if s.matches('\n').count() > 6008 {
                        s.push_str("### full\n");
                    }
                }
            }
            rst_ctx(z, cpu);
            zpush(z, cpu.read(ragc_core::consts::cpu::REG_FB));
            if let Some(i) = hot_vec(z) {
                LAST_HOT.lock().unwrap()[i] += 1;
            }
        }
        for _ev in cpu.take_output_events() {}
        while let Ok((ch, v)) = ch32_rx.try_recv() {
            cpu.inject_input_channel(ch as usize, v);
        }
    }
}

#[test]
#[ignore = "in-process c055 + real DSKY TCP key drive (launch checklist keystrokes)"]
fn c055_key_drive() {
    std::env::set_var("RAGC_DSKY_PORT", "24711");
    let mut dsky = ragc_periph::vagc::dsky::DskyDisplay::new();
    let ch32_rx = dsky.take_inject_rx().expect("inject_rx");
    let mut downrupt = CountingPeriph;
    let mut q: heapless::spsc::Queue<u8, 8> = heapless::spsc::Queue::new();
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(ragc_ropes::COMANCHE055_ROPE, &mut downrupt, &mut dsky, tx);
    let mut cpu = AgcCpu::new(mm);
    cpu.reset();
    // No power-on DOWNRUPT arm (stock oracle = plain agc_engine_init).
    // ch7 superbank latch stays OFF (NullAPI tier), matching main.rs and
    // the stock NullAPI co-runs behind the golden corpus.

    // Warm up: ~2.7 s AGC (200k retires), like the byte-exact golden window.
    retire(&mut cpu, 200_000, &ch32_rx);
    dump_hot("warmup");

    // Connect the yaAGC client exactly like webdsky's engine_thread.
    let mut sock = loop {
        match TcpStream::connect("127.0.0.1:24711") {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    sock.set_read_timeout(Some(std::time::Duration::from_millis(10))).unwrap();
    let mut buf: Vec<u8> = Vec::new();
    let mut tally = std::collections::BTreeMap::<u8, usize>::new();
    let mut rows: std::collections::BTreeMap<u8, u16> = std::collections::BTreeMap::new();
    let mut pump = |sock: &mut TcpStream,
                    buf: &mut Vec<u8>,
                    tally: &mut std::collections::BTreeMap<u8, usize>,
                    rows: &mut std::collections::BTreeMap<u8, u16>,
                    jrn: &mut Vec<u16>| {
        let mut chunk = [0u8; 1024];
        loop {
            match sock.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    let used = buf.len() - buf.len() % 4;
                    for i in (0..used).step_by(4) {
                        let p: [u8; 4] = buf[i..i + 4].try_into().unwrap();
                        if let Some((ch, v, _u)) = dsky_rs::wire::parse_io_packet(p) {
                            *tally.entry(ch as u8).or_insert(0) += 1;
                            if ch == 0o10 {
                                let row = (v >> 11) & 0o17;
                                rows.insert(row as u8, v);
                                jrn.push(v);
                            }
                        }
                    }
                    buf.drain(..used);
                }
                Err(_) => break,
            }
        }
    };
    pump(&mut sock, &mut buf, &mut tally, &mut rows, &mut Vec::new());
    println!("KEYPROBE warmup tally: {:?}", tally);
    // Raw ch10 journal: every write, in order, tagged with the key that
    // preceded it. Row = v>>12 per DSKY spec (bits 15-12).
    let mut jrn: Vec<(String, Vec<u16>)> = Vec::new();
    // Erasable interrupt-vector table (E:010..017): a 0 vector = GOJAM->RESTART.
    let vtab = |tag: &str, cpu: &mut AgcCpu| {
        let s: Vec<String> = (0o10..=0o17)
            .map(|a| format!("{:o}", cpu.read(a as usize)))
            .collect();
        println!("KEYPROBE VTAB {}: {}", tag, s.join(" "));
        println!("KEYPROBE RUPTC {}: {:?}", tag, cpu.rupt_counters());
        println!("KEYPROBE ALMC {}: [rl, nr, tc, notc, nw, sby] -> {:?}", tag, &cpu.alarm_counters()[..6]);
    };
    vtab("pre-keys", &mut cpu);

    // CM pad discretes with IMU OPERATE present (launchsim enable-imu state).
    cpu.inject_input_channel(0o30, 0o17377);
    println!("KEYPROBE ch30 = IMU_ON injected");
    CAPTURE.store(true, Ordering::Relaxed);

    // Checklist keys: V37E01E + PRO: VERB 3 7 ENTR 0 1 ENTR PRO.
    // Frames byte-identical to the web panel (dsky-rs press_frames).
    let seq: [(&str, dsky_rs::keys::Key); 8] = [
        ("VERB", dsky_rs::keys::Key::Verb),
        ("3", dsky_rs::keys::Key::Digit(3)),
        ("7", dsky_rs::keys::Key::Digit(7)),
        ("ENTR", dsky_rs::keys::Key::Entr),
        ("0", dsky_rs::keys::Key::Digit(0)),
        ("1", dsky_rs::keys::Key::Digit(1)),
        ("ENTR", dsky_rs::keys::Key::Entr),
        ("PRO", dsky_rs::keys::Key::Pro),
    ];
    let mut after: Vec<(String, std::collections::BTreeMap<u8, usize>)> = Vec::new();
    for (name, k) in seq.iter() {
        let frames = dsky_rs::keys::press_frames(*k, false);
        sock.write_all(&frames).unwrap();
        sock.flush().unwrap();
        if *k == dsky_rs::keys::Key::Pro {
            PRO_SENT.store(true, Ordering::Relaxed);
        }
        println!("KEYPROBE sent {} ({} bytes)", name, frames.len());
        retire(&mut cpu, 30_000, &ch32_rx);
        if *k == dsky_rs::keys::Key::Pro {
            // Panel releases PRO (webdsky "prorel"); stock ch32 discrete is
            // level: pressed = bit 14 low, released = high.
            sock.write_all(&dsky_rs::keys::pro_frames(true)).unwrap();
            sock.flush().unwrap();
            println!("KEYPROBE sent PROREL");
        }
        let mut cur = Vec::new();
        pump(&mut sock, &mut buf, &mut tally, &mut rows, &mut cur);
        jrn.push((name.to_string(), cur));
        dump_hot(name);
        zdump(name);
        vtab(name, &mut cpu);
        {
            let seg = |s: u8| -> u8 {
                match s {
                    21 => 0, 3 => 1, 25 => 2, 27 => 3, 15 => 4,
                    30 => 5, 28 => 6, 19 => 7, 29 => 8, 31 => 9,
                    _ => 10,
                }
            };
            let dec = |row: u8| -> String {
                rows.get(&row)
                    .map(|v| {
                        let c = ((v >> 5) & 0o37) as u8;
                        let d = (v & 0o37) as u8;
                        let hi = seg(c);
                        let lo = seg(d);
                        let cd = if hi < 10 { (b'0' + hi) as char } else { ' ' };
                        let ld = if lo < 10 { (b'0' + lo) as char } else { ' ' };
                        format!("{}{}", cd, ld)
                    })
                    .unwrap_or_else(|| "--".into())
            };
            println!(
                "KEYPROBE after {}: V={} N={} OP={} ch10={} ch11={} ch32lat={:06o}",
                name,
                dec(10),
                dec(9),
                dec(11),
                tally.get(&8).copied().unwrap_or(0),
                tally.get(&9).copied().unwrap_or(0),
                cpu.read_io(0o32)
            );
        }
        after.push((name.to_string(), tally.clone()));
    }
    println!("KEYPROBE ch32 latch after keys = {:06o}", cpu.read_io(0o32));
    std::fs::write(
        tpath("periph_stream.txt"),
        KEYSTREAM.lock().unwrap().clone(),
    )
    .unwrap();
    rst_dump();
    // Let PROG 01 gyrocompass run (~90 s AGC = ~30M retires), reporting the
    // verb (row 10) / noun (row 9) / opcode (row 11) rows as we go.
    for i in 0..30 {
        retire(&mut cpu, 1_000_000, &ch32_rx);
        pump(&mut sock, &mut buf, &mut tally, &mut rows, &mut Vec::new());
        // 5-bit AGC digit code -> decimal digit; table copied from
        // ragc-periph utils::get_7seg (module is private).
        let seg = |s: u8| -> u8 {
            match s {
                21 => 0, 3 => 1, 25 => 2, 27 => 3, 15 => 4,
                30 => 5, 28 => 6, 19 => 7, 29 => 8, 31 => 9,
                _ => 10,
            }
        };
        // Row values encode two 5-bit digit codes (upper nibble c, lower d).
        let dec = |row: u8| -> String {
            rows.get(&row)
                .map(|v| {
                    let c = ((v >> 5) & 0o37) as u8;
                    let d = (v & 0o37) as u8;
                    let hi = seg(c);
                    let lo = seg(d);
                    let cd = if hi < 10 { (b'0' + hi) as char } else { ' ' };
                    let ld = if lo < 10 { (b'0' + lo) as char } else { ' ' };
                    format!("{}{}", cd, ld)
                })
                .unwrap_or_else(|| "--".into())
        };
        println!(
            "KEYPROBE t+{}s AGC: VERB={} NOUN={} OP={} ch10={} ch11={}",
            i + 1,
            dec(10),
            dec(9),
            dec(11),
            tally.get(&8).copied().unwrap_or(0),
            tally.get(&9).copied().unwrap_or(0)
        );
    }

    println!("KEYPROBE final tally: {:?}", tally);
    for (k, vs) in jrn.iter() {
        let s: Vec<String> = vs.iter().map(|v| format!("{:06o}", v)).collect();
        println!("KEYPROBE jrn after {:>4}: {}", k, s.join(" "));
    }
    println!("KEYPROBE last ch10 value per row (row -> val):");
    for (r, v) in rows.iter() {
        println!("  row {:>2} -> {:06o}", r, v);
    }
    for (n, t) in after.iter() {
        println!("  after {:>4}: ch10={} ch11={} ch163={}", n,
            t.get(&0o10).copied().unwrap_or(0),
            t.get(&0o11).copied().unwrap_or(0),
            t.get(&0o163u8).copied().unwrap_or(0));
    }
}
