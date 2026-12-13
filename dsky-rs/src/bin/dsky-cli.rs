//! dsky-cli — terminal DSKY: connects to a yaAGC socket, renders the face
//! as ASCII, sends keystroke protocol frames on keypress. Std-only.
//!
//! Keys: 0-9 digits, v=VERB n=NOUN e/Enter=ENTR p=PRO k=KEY REL c=CLR/COMP
//!       r=RESET +=PLUS -=MINUS q=quit
//! --dump-stdin reads 4-byte packets from stdin, prints one face dump per
//! packet (headless mode, no socket, for scripted checks).

use dsky_rs::{display::Dsky, keys::*, render};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

fn key_for(b: u8) -> Option<Key> {
    Some(match b {
        b'0'..=b'9' => Key::Digit(b - b'0'),
        b'v' | b'V' => Key::Verb,
        b'n' | b'N' => Key::Noun,
        b'e' | b'E' | b'\r' | b'\n' => Key::Entr,
        b'p' | b'P' => Key::Pro,
        b'k' | b'K' => Key::KeyRel,
        b'c' | b'C' => Key::Comp,
        b'r' | b'R' => Key::Reset,
        b'+' => Key::Plus,
        b'-' => Key::Minus,
        _ => return None,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let opt = |f: &str, d: &str| -> String {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_else(|| d.into())
    };

    let mut dsky = Dsky::new();
    let uplink = has("--test-uplink");

    if has("--dump-stdin") {
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 4];
        let mut stdin = std::io::stdin().lock();
        while let Ok(1) = stdin.read(&mut tmp[0..1]) {
            buf.push(tmp[0]);
            if buf.len() == 4 {
                let arr: [u8; 4] = buf[..].try_into().unwrap();
                dsky.feed(&arr);
                print!("{}", render::dump(&dsky));
                std::io::stdout().flush().unwrap();
                buf.clear();
            }
        }
        return;
    }

    let host = opt("--host", "127.0.0.1");
    let port = opt("--port", "19697");
    let addr = format!("{host}:{port}");
    eprintln!("dsky-rs: connecting to {addr}");
    let mut sock = loop {
        match TcpStream::connect(&addr) {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    sock.set_read_timeout(Some(Duration::from_millis(50))).ok();
    // Raw stdin, like stock yaDSKY's on-screen keys.
    std::process::Command::new("stty")
        .arg("raw")
        .arg("-echo")
        .spawn()
        .ok();
    let mut stdin_buf = [0u8; 1];
    let mut rx: Vec<u8> = Vec::new();
    let mut dirty = true;
    let res = loop {
        // drain AGC -> DSKY stream
        let mut chunk = [0u8; 256];
        match sock.read(&mut chunk) {
            Ok(0) => break Err("server closed"),
            Ok(n) => {
                rx.extend_from_slice(&chunk[..n]);
                let used = (rx.len() / 4) * 4;
                if used > 0 {
                    dsky.feed(&rx[..used]);
                    rx.drain(..used);
                    dirty = true;
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => break Err(Box::leak(e.to_string().into_boxed_str()) as &'static str),
        }
        // keys
        if std::io::stdin().read(&mut stdin_buf).unwrap_or(0) == 1 {
            let b = stdin_buf[0];
            if b == b'q' {
                break Ok(());
            }
            if let Some(k) = key_for(b) {
                let frames: Vec<u8> = if k == Key::Pro {
                    let mut f = pro_frames(false);
                    f.extend(pro_frames(true));
                    f
                } else {
                    press_frames(k, uplink)
                };
                if sock.write_all(&frames).is_err() {
                    break Err("send failed");
                }
            }
        }
        if dirty {
            print!("\x1b[2J\x1b[H{}", render::dump(&dsky));
            print!("connected {addr} (q quits)\n");
            std::io::stdout().flush().unwrap();
            dirty = false;
        }
    };
    std::process::Command::new("stty")
        .arg("sane")
        .spawn()
        .ok();
    if let Err(e) = res {
        eprintln!("dsky-cli: {e}");
        std::process::exit(1);
    }
}
