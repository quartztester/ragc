//! Differential: Rust `socket::channel_input_ags` vs the stock-linking
//! oracle `oracle/socket_probe.c` (SocketAPI_AGS.c + agc_utilities.c
//! verbatim, recv/send/close shimmed to in-memory queues).
//! Same script (`fixtures/sock/script.txt`) -> byte-identical stream.

use yaags_rs::socket::{channel_input_ags, form_io_packet_ags, Cosim, FrameSink};
use yaags_rs::Aea;
use yaags_rs::NUM_IO;

fn run_script(script: &str) -> String {
    let mut state = Aea::new();
    for p in state.output_ports.iter_mut() {
        *p = 0o777_777;
    }
    let mut cosim = Cosim::new(2);
    cosim.clients[0].socket = 0;
    cosim.clients[1].socket = 1;
    cosim.debug_deda = true;
    cosim.socket_interlace_reload = 0;

    let mut out = String::new();
    let mut pass = 0;
    for line in script.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        match it.next().unwrap() {
            "P" => {
                let c: usize = it.next().unwrap().parse().unwrap();
                let t = parse_octal(it.next().unwrap());
                let d = parse_octal(it.next().unwrap());
                let mut pkt = [0u8; 4];
                if form_io_packet_ags(t, d, &mut pkt) != 0 {
                    out.push_str(&format!("FORMFAIL {:o} {:o}\n", t, d));
                    continue;
                }
                cosim.clients[c].rx.extend(pkt);
            }
            "J" => {
                let c: usize = it.next().unwrap().parse().unwrap();
                let b = u8::from_str_radix(it.next().unwrap(), 16).unwrap();
                cosim.clients[c].rx.push_back(b);
            }
            "G" => {
                let c: usize = it.next().unwrap().parse().unwrap();
                cosim.clients[c].socket = -1;
                out.push_str(&format!("HANGUP {}\n", c));
            }
            "R" => {
                let mut s = StringSink(String::new());
                channel_input_ags(&mut state, &mut cosim, &mut s);
                out.push_str(&s.0);
                out.push_str(&format!("PASS {}:", pass));
                pass += 1;
                for (j, v) in state.input_ports.iter().enumerate() {
                    if j % 6 == 0 {
                        out.push_str("\n ");
                    }
                    out.push_str(&format!(" {:06o}", v));
                }
                out.push('\n');
                out.push_str(&format!(
                    "DBUF n={} w={} ro={}: {}\n",
                    state.deda_buffer_count,
                    state.deda_buffer_wanted,
                    state.deda_buffer_readout,
                    (0..9)
                        .map(|k| format!("{:06o}", state.deda_buffer[k]))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
            _ => {}
        }
    }
    out.push_str(&format!("DONE passes={}\n", pass));
    out
}

struct StringSink(String);
impl FrameSink for StringSink {
    fn text(&mut self, t: &str) {
        self.0.push_str(t);
    }
    fn send_frame(&mut self, sock: i32, pkt: &[u8; 4]) {
        self.0.push_str(&format!(
            "SEND sock{}: {:02x} {:02x} {:02x} {:02x}\n",
            sock, pkt[0], pkt[1], pkt[2], pkt[3]
        ));
    }
}

fn parse_octal(s: &str) -> i32 {
    let neg = s.starts_with('-');
    let v = u32::from_str_radix(s.trim_start_matches('-'), 8).unwrap();
    let v = v as i32;
    if neg {
        -v
    } else {
        v
    }
}

#[test]
fn socket_cosim_session_0_diff_vs_stock() {
    let script = include_str!("../fixtures/sock/script.txt");
    let got = run_script(script);
    let want = include_str!("golden/socket_stock.txt");
    if got != want {
        let g: Vec<&str> = got.lines().collect();
        let w: Vec<&str> = want.lines().collect();
        for i in 0..g.len().max(w.len()) {
            let a = g.get(i).copied().unwrap_or("<eof>");
            let b = w.get(i).copied().unwrap_or("<eof>");
            if a != b {
                panic!("first diff at line {}:\n rust: {a:?}\nstock: {b:?}", i + 1);
            }
        }
        panic!("length mismatch");
    }
    assert_eq!(NUM_IO, 17);
}
