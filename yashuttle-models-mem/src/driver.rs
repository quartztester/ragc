//! Rust twin of oracle/probe.c — the golden transcript driver.
//! Same line grammar, same stdout formats, same REPORT semantics:
//! model stderr lines accumulate (stock fprintf(stderr,...)) and REPORT
//! flushes them, dropping lines that belong to delegated device models.

use crate::mmu::MmuModel;
use crate::mtu::MtuModel;

pub fn run(model: &str, wsdir: &str) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let lock = stdin.lock();
    let stdout = std::io::stdout();
    let mut out = std::io::stdout().lock();
    run_io(model, wsdir, lock, &mut out)
}

/// The driver proper: transcript in, transcript out — no std handles.
pub fn run_io<R: std::io::BufRead, W: std::io::Write>(
    model: &str,
    wsdir: &str,
    mut input: R,
    w: &mut W,
) -> std::io::Result<()> {
    let is_mmu = model == "mmu";
    use std::io::BufRead;
    let mut buf = String::new();
    input.read_to_string(&mut buf)?;
    let lines: Vec<String> = buf.lines().map(|s| s.to_string()).collect();
    let mut mm: Option<Box<MmuModel>> = None;
    let mut mt: Option<Box<MtuModel>> = None;
    let mut pending: Vec<String> = Vec::new();
    // per-stream doubles the C probe keeps (MTU)
    let mut clk_v: f64 = 0.0;
    let mut off_v: f64 = 0.0;
    let mut epoch_v: f64 = 0.0;
    let (mut have_clk, mut have_off, mut have_epoch) = (false, false, false);
    let mut out = String::new();
    for line in lines {
        let toks: Vec<&str> = line.split_whitespace().take(6).collect();
        let arg = |i: usize| -> String { toks.get(i).map(|s| s.to_string()).unwrap_or_default() };
        if toks.is_empty() || toks[0].starts_with('#') {
            continue;
        }
        let op = toks[0];
        let (a, b, c, d, e) = (arg(1), arg(2), arg(3), arg(4), arg(5));
        match op {
            "ENV" => {
                if b == "-" {
                    std::env::remove_var(&a);
                } else {
                    std::env::set_var(&a, &b);
                }
            }
            "ECHO" => out.push_str(&format!("ECHO {}\n", a)),
            "FILE" => {
                // hex payload = rest of the line after the name (no 511 cap)
                let mut rest = line.trim_start();
                rest = &rest[rest.find(char::is_whitespace).unwrap()..];
                let rest = rest.trim_start();
                let (name, hex) = match rest.find(char::is_whitespace) {
                    Some(i) => (&rest[..i], rest[i..].trim_start()),
                    None => (rest, ""),
                };
                let path = format!("{}/{}", wsdir, name);
                let bytes: Vec<u8> = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0))
                    .collect();
                let n = if std::fs::write(&path, &bytes).is_ok() {
                    bytes.len() as i32
                } else {
                    -1
                };
                out.push_str(&format!("FILE {} {}\n", name, n));
            }
            "REPORT" => {
                if is_mmu {
                    if let Some(m) = mm.as_ref() {
                        pending.extend(m.report_lines());
                    }
                } else if let Some(m) = mt.as_mut() {
                    pending.extend(m.report_lines());
                }
                out.push_str("REPORT-BEGIN\n");
                for l in pending.drain(..) {
                    // stock stderr is line-oriented: a stored line may
                    // still carry its newline; emit exactly one per line.
                    let l = l.strip_suffix('\n').unwrap_or(&l).to_string();
                    if is_filter_prefix(&l) {
                        continue;
                    }
                    out.push_str(&l);
                    out.push('\n');
                }
                out.push_str("REPORT-END\n");
            }
            "CLEAR" => {
                let g = atoi(&a);
                let n = match (&mut mm, &mut mt, is_mmu) {
                    (Some(m), _, true) => m.clear_input(g),
                    (_, Some(m), false) => m.clear_input(g),
                    _ => 0,
                };
                out.push_str(&format!("CLEAR {}\n", n));
            }
            _ if is_mmu && op == "OPEN" => {
                let vol = if !a.is_empty() && !b.is_empty() && b != "-" {
                    Some(format!("{}/{}", wsdir, b))
                } else {
                    None
                };
                match MmuModel::create(atoi(&a), vol.as_deref()) {
                    Ok(m) => mm = Some(m),
                    Err(msg) => pending.push(msg),
                }
                out.push_str(&format!("OPEN {}\n", if mm.is_some() { "OK" } else { "NULL" }));
            }
            _ if is_mmu && op == "CLK" => {
                if let Some(m) = mm.as_mut() {
                    m.set_clock(if a == "0" { None } else { Some(unbits(&a)) });
                }
            }
            _ if is_mmu && op == "BUS" => {
                if let Some(m) = mm.as_mut() {
                    out.push_str(&format!("BUS {}\n", m.bus()));
                }
            }
            _ if is_mmu && op == "XFER" => {
                if let Some(m) = mm.as_mut() {
                    out.push_str(&format!("XFER {}\n", m.in_transfer() as i32));
                }
            }
            _ if is_mmu && op == "CMD" => {
                if let Some(m) = mm.as_mut() {
                    let o = m.service_as(
                        atoi(&a),
                        if d == "-" { -1.0 } else { unbits(&d) },
                        crate::mmu::XMIT_CMD,
                        atoi(&b),
                        u32_hex(&c),
                    );
                    out.push_str(&format!("CMD {}\n", o.xmit_ok as i32));
                }
            }
            _ if is_mmu && op == "WORD" => {
                if let Some(m) = mm.as_mut() {
                    let o = m.service_as(
                        atoi(&a),
                        if d == "-" { -1.0 } else { unbits(&d) },
                        crate::mmu::XMIT_WORD,
                        atoi(&b),
                        u32_hex(&c),
                    );
                    out.push_str(&format!("WRD {}\n", o.xmit_ok as i32));
                }
            }
            _ if is_mmu && op == "POLL" => {
                if let Some(m) = mm.as_mut() {
                    let o = m.service_as(
                        atoi(&a),
                        if c == "-" { -1.0 } else { unbits(&c) },
                        crate::mmu::RECV_POLL,
                        atoi(&b),
                        0,
                    );
                    out.push_str(&format!("POLL {}\n", o.poll_available as i32));
                }
            }
            _ if is_mmu && op == "RECV" => {
                if let Some(m) = mm.as_mut() {
                    let o = m.service_as(
                        atoi(&a),
                        if c == "-" { -1.0 } else { unbits(&c) },
                        crate::mmu::RECV_WORD,
                        atoi(&b),
                        0,
                    );
                    out.push_str(&format!(
                        "RECV {} {:08x}\n",
                        o.recv_available as i32, o.recv_word
                    ));
                }
            }
            _ if is_mmu && op == "DRAIN" => {
                // DRAIN <gpc> <sharedBits|-> <bus>: RECV until quiet
                let mut n = 0i32;
                let mut syncs = 0i32;
                while let Some(m) = mm.as_mut() {
                    let o = m.service_as(
                        atoi(&a),
                        if b == "-" { -1.0 } else { unbits(&b) },
                        crate::mmu::RECV_WORD,
                        atoi(&c),
                        0,
                    );
                    if !o.recv_available {
                        break;
                    }
                    if n >= 40000 {
                        out.push_str("DRAIN-CAP\n");
                        break;
                    }
                    if o.recv_word & 0x8000_0000 != 0 {
                        syncs += 1;
                    }
                    out.push_str(&format!("W {:08x}\n", o.recv_word));
                    n += 1;
                }
                out.push_str(&format!("DRAIN n={} syncs={}\n", n, syncs));
            }
            _ if is_mmu && op == "DUMP" => {
                if let Some(m) = mm.as_mut() {
                    out.push_str(&format!("DUMP {}\n", m.dump(wsdir, unbits(&a)) as i32));
                }
            }
            _ if is_mmu && op == "LOAD" => {
                if let Some(m) = mm.as_mut() {
                    out.push_str(&format!("LOAD {}\n", m.load(wsdir, unbits(&a)) as i32));
                }
            }
            _ if is_mmu && op == "CAT" => {
                let path = format!("{}/{}", wsdir, a);
                match std::fs::read(&path) {
                    Ok(data) => {
                        out.push_str(&format!("CAT {} 1\n", a));
                        for (i, ch) in data.iter().enumerate() {
                            out.push_str(&format!("{:02x}", ch));
                            if (i + 1) % 32 == 0 {
                                out.push('\n');
                            }
                        }
                        if !data.is_empty() && data.len() % 32 != 0 {
                            out.push('\n');
                        }
                        out.push_str(&format!("CAT-LEN {}\n", data.len()));
                    }
                    Err(_) => out.push_str(&format!("CAT {} 0\n", a)),
                }
            }
            _ if !is_mmu && op == "CREATE" => {
                mt = Some(MtuModel::create());
                out.push_str("CREATE OK\n");
            }
            _ if !is_mmu && (op == "CLK" || op == "OFF" || op == "EPOCH") => {
                match op {
                    "CLK" => {
                        clk_v = unbits(&a);
                        have_clk = true;
                    }
                    "OFF" => {
                        off_v = unbits(&a);
                        have_off = true;
                    }
                    _ => {
                        epoch_v = unbits(&a);
                        have_epoch = true;
                    }
                }
                if let Some(m) = mt.as_mut() {
                    m.set_clock(if have_clk { Some(clk_v) } else { None });
                    m.set_clock_offset(if have_off { Some(off_v) } else { None });
                    m.set_epoch(if have_epoch { Some(epoch_v) } else { None });
                }
            }
            _ if !is_mmu && op == "SHARED" => {
                if let Some(m) = mt.as_mut() {
                    m.set_shared_us(unbits(&a)); // SHARED 0 means unset
                }
            }
            _ if !is_mmu && op == "ARM" => {
                if let Some(m) = mt.as_mut() {
                    m.set_armed_words(atoi(&a));
                }
            }
            _ if !is_mmu && op == "CMD" => {
                if let Some(m) = mt.as_mut() {
                    let o = m.service_as(atoi(&a), crate::mtu::XMIT_CMD, atoi(&b), u32_hex(&c));
                    out.push_str(&format!("CMD {}\n", o.xmit_ok as i32));
                }
            }
            _ if !is_mmu && op == "WORD" => {
                if let Some(m) = mt.as_mut() {
                    let o = m.service_as(atoi(&a), crate::mtu::XMIT_WORD, atoi(&b), u32_hex(&c));
                    out.push_str(&format!("WRD {}\n", o.xmit_ok as i32));
                }
            }
            _ if !is_mmu && op == "POLL" => {
                if let Some(m) = mt.as_mut() {
                    let o = m.service_as(atoi(&a), crate::mtu::RECV_POLL, atoi(&b), 0);
                    out.push_str(&format!("POLL {}\n", o.poll_available as i32));
                }
            }
            _ if !is_mmu && op == "RECV" => {
                if let Some(m) = mt.as_mut() {
                    let o = m.service_as(atoi(&a), crate::mtu::RECV_WORD, atoi(&b), 0);
                    out.push_str(&format!("RECV {} {:08x}\n", o.recv_available as i32, o.recv_word));
                }
            }
            _ if !is_mmu && op == "DRAIN" => {
                // DRAIN <gpc> <bus>: poll/recv pairs until quiet
                let mut n = 0i32;
                let mut syncs = 0i32;
                let mut first = 0xffff_ffffu32;
                loop {
                    let p = match mt.as_mut() {
                        Some(m) => m.service_as(atoi(&a), crate::mtu::RECV_POLL, atoi(&b), 0),
                        None => break,
                    };
                    if !p.poll_available {
                        break;
                    }
                    let o = match mt.as_mut() {
                        Some(m) => m.service_as(atoi(&a), crate::mtu::RECV_WORD, atoi(&b), 0),
                        None => break,
                    };
                    if !o.recv_available {
                        break;
                    }
                    if n >= 40000 {
                        out.push_str("DRAIN-CAP\n");
                        break;
                    }
                    if o.recv_word & 0x8000_0000 != 0 {
                        syncs += 1;
                    } else if first == 0xffff_ffff {
                        first = o.recv_word;
                    }
                    out.push_str(&format!("W {:08x}\n", o.recv_word));
                    n += 1;
                }
                out.push_str(&format!("DRAIN n={} syncs={} first={:08x}\n", n, syncs, first));
            }
            _ if !is_mmu && op == "ARMNOTE" => {
                if let Some(m) = mt.as_mut() {
                    m.note_arm(atoi(&a), atoi(&b), atoi(&c) != 0, unbits(&d));
                }
                out.push_str("ARMNOTE ok\n");
            }
            _ if !is_mmu && op == "MASK" => {
                if let Some(m) = mt.as_mut() {
                    out.push_str(&format!("MASK {:08x}\n", m.bus_mask()));
                }
            }
            _ if !is_mmu && op == "OWN" => {
                out.push_str(&format!("OWN {}\n", MtuModel::owns_bus(atoi(&a)) as i32));
            }
            _ if !is_mmu && op == "LOCKED" => {
                if let Some(m) = mt.as_mut() {
                    out.push_str(&format!("LOCKED {}\n", m.locked_mode() as i32));
                }
            }
            _ if !is_mmu && op == "NOW" => {
                if let Some(m) = mt.as_mut() {
                    printbits(&mut out, "NOW", m.unix_now());
                }
            }
            _ if !is_mmu && op == "NOWAT" => {
                if let Some(m) = mt.as_mut() {
                    printbits(&mut out, "NOWAT", m.unix_at(unbits(&a)));
                }
            }
            _ if !is_mmu && op == "SVCL" => {
                if let Some(m) = mt.as_mut() {
                    let o = m.service_locked(
                        atoi(&a),
                        unbits(&d),
                        atoi(&e),
                        crate::mtu::XMIT_CMD,
                        atoi(&b),
                        u32_hex(&c),
                    );
                    out.push_str(&format!("SVCL {}\n", o.xmit_ok as i32));
                }
            }
            _ if !is_mmu && op == "DUMP" => {
                if let Some(m) = mt.as_mut() {
                    let path = format!("{}/mtu.json", wsdir);
                    out.push_str(&format!("DUMP {}\n", m.dump(&path) as i32));
                }
            }
            _ if !is_mmu && op == "LOAD" => {
                if let Some(m) = mt.as_mut() {
                    let path = format!("{}/mtu.json", wsdir);
                    out.push_str(&format!("LOAD {}\n", m.load(&path) as i32));
                }
            }
            _ => out.push_str(&format!("OPS {}\n", op)), // unknown op is a fixture bug, loud
        }
        // Stock stderr is one stream: drain the live model's lines in
        // order after every command so REPORT sees them chronologically.
        if let Some(m) = mm.as_mut() {
            pending.append(&mut m.stderr_lines);
        }
        if let Some(m) = mt.as_mut() {
            pending.append(&mut m.stderr_lines);
        }
    }
    w.write_all(out.as_bytes())?;
    Ok(())
}

fn is_filter_prefix(s: &str) -> bool {
    ["valve:", "eiu:", "mec:", "lps:", "mdmdev:", "startrk:", "kuradar:", "vehdyn:"]
        .iter()
        .any(|p| s.starts_with(p))
}

fn unbits(s: &str) -> f64 {
    // C strtoull(s, NULL, 16): hex prefix, garbage -> 0.
    let t = s.trim_start();
    let t = t.strip_prefix("0x").or(t.strip_prefix("0X")).unwrap_or(t);
    let mut acc: u64 = 0;
    for ch in t.bytes() {
        let v = (ch as char).to_digit(16);
        match v {
            Some(v) => acc = acc.wrapping_mul(16).wrapping_add(v as u64),
            None => break,
        }
    }
    f64::from_bits(acc)
}

fn printbits(out: &mut String, tag: &str, v: f64) {
    out.push_str(&format!("{} {:016x}\n", tag, v.to_bits()));
}

fn u32_hex(s: &str) -> u32 {
    // C strtoul(s, NULL, 16): plain hex word, garbage -> 0, wraps at 32 bits
    let t = s.trim_start();
    let t = t.strip_prefix("0x").or(t.strip_prefix("0X")).unwrap_or(t);
    let mut acc: u32 = 0;
    for ch in t.bytes() {
        match (ch as char).to_digit(16) {
            Some(v) => acc = acc.wrapping_mul(16).wrapping_add(v),
            None => break,
        }
    }
    acc
}

/// C atoi: leading whitespace, optional sign, digits, stop.
pub(crate) fn atoi(s: &str) -> i32 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut end = 0usize;
    if !b.is_empty() && (b[0] == b'+' || b[0] == b'-') {
        end = 1;
    }
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    t[..end].parse::<i32>().unwrap_or(0)
}
