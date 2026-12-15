//! Byte-identical golden comparisons of the Rust framer port against the
//! stock-C oracle (oracle/probe.c links the VERBATIM bcenet_framer.c against
//! a deterministic transport mock; this file mirrors that mock with `MockWire`
//! and replays the same scenarios). Every assert is a hard 0-diff requirement.
//!
//! The transport tier itself is evidence-skipped (sockets/threads/wall clock —
//! see NOTES.md); MockWire here is the same recorder/injector the C probe
//! links, so these goldens gate the FRAMER codec/state machine only.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use yashuttle_bcenet::framer::{ServiceInput, ServiceNumber};
use yashuttle_bcenet::transport::Wire;
use yashuttle_bcenet::Framer;

struct MockWire {
    inj: Vec<VecDeque<Vec<u16>>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl MockWire {
    fn new(log: Rc<RefCell<Vec<String>>>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(MockWire {
            inj: (0..25).map(|_| VecDeque::new()).collect(),
            log,
        }))
    }
    fn inject(&mut self, bus: i32, words: &[u16]) {
        self.inj[bus as usize].push_back(words.to_vec());
    }
}

impl Wire for MockWire {
    fn open_bus(&mut self, _bus_id: i32, _gpc_id: i32) -> bool {
        true
    }
    fn send(&mut self, bus_id: i32, gpc_id: i32, iua: i32, shuttle: bool, words: &[u16]) -> bool {
        let mut line = format!(
            "TX bus={} gpc={} iua={} shuttle={} w={}",
            bus_id,
            gpc_id,
            iua,
            if shuttle { 1 } else { 0 },
            words.len()
        );
        for w in words {
            line.push_str(&format!(" 0x{:04x}", w));
        }
        self.log.borrow_mut().push(line);
        true
    }
    fn pump(&mut self) {}
    fn poll_ready(&mut self) {}
    fn bus_ready(&self, bus_id: i32, _gpc_id: i32) -> bool {
        if bus_id < 0 || bus_id as usize >= self.inj.len() {
            return false;
        }
        !self.inj[bus_id as usize].is_empty()
    }
    fn recv(&mut self, bus_id: i32, _gpc_id: i32, _iua: i32, _shuttle: bool,
             max_words: usize) -> Option<Vec<u16>> {
        let d = self.inj.get_mut(bus_id as usize)?.pop_front()?;
        Some(d.into_iter().take(max_words).collect())
    }
}

struct H {
    log: Rc<RefCell<Vec<String>>>,
}

impl H {
    fn new() -> (H, Rc<RefCell<MockWire>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let wire = MockWire::new(log.clone());
        (H { log }, wire)
    }
    fn svc(&self, f: &Framer, n: ServiceNumber, bus: i32, addr: i32, word: u32) {
        let o = f.service(
            n,
            &ServiceInput {
                bus_id: bus,
                address: addr,
                word,
            },
        );
        let tag = match n {
            ServiceNumber::XmitWord | ServiceNumber::XmitCmd =>
                format!("XMIT bus={} ok={}", bus, o.xmit_ok as u8),
            ServiceNumber::RecvPoll => format!("POLL bus={} avail={}", bus, o.available as u8),
            ServiceNumber::RecvWord => {
                let mut l = format!("WORD bus={} avail={}", bus, o.available as u8);
                if o.available {
                    l.push_str(&format!(" word=0x{:08x}", o.word));
                }
                l
            }
        };
        self.log.borrow_mut().push(tag);
    }
    fn pw(&self, f: &Framer, bus: i32) {
        let (r, _) = f.peer_wait(bus, false);
        self.log.borrow_mut()
            .push(format!("PW bus={} ret={}", bus, r as u8));
    }
    fn inject(&self, wire: &Rc<RefCell<MockWire>>, bus: i32, words: &[u16]) {
        wire.borrow_mut().inject(bus, words);
    }
    fn take(&self) -> String {
        let mut s = self.log.borrow_mut().join("\n");
        s.push('\n');
        s
    }
}

fn golden(name: &str) -> String {
    let p = format!("{}/tests/golden/{}", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("missing golden {}", p))
}

#[test]
fn golden_cmd_codec() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.svc(&f, ServiceNumber::XmitCmd, 6, 3, 0x00123456);
    h.svc(&f, ServiceNumber::XmitCmd, 6, 3, 0xFFABCDEF);
    h.svc(&f, ServiceNumber::XmitCmd, 25, 3, 0x123456);
    h.svc(&f, ServiceNumber::RecvPoll, -1, 0, 0);
    assert_eq!(h.take(), golden("cmd_codec.txt"));
}

#[test]
fn golden_words() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.svc(&f, ServiceNumber::XmitWord, 6, 0, 0x00AA);
    h.svc(&f, ServiceNumber::XmitCmd, 6, 7, 0x00123456);
    h.svc(&f, ServiceNumber::XmitWord, 6, 0, 0x00BB);
    h.svc(&f, ServiceNumber::XmitWord, 6, 0, 0x0000);
    h.svc(&f, ServiceNumber::XmitWord, 6, 0, 0xFFFF);
    assert_eq!(h.take(), golden("words.txt"));
}

#[test]
fn golden_recv_queue() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.inject(&wire, 6, &[0xCAFE]);
    h.inject(&wire, 6, &[0xBABE, 0xF00D]);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    for _ in 0..4 {
        h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    }
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    assert_eq!(h.take(), golden("recv_queue.txt"));
}

#[test]
fn golden_cmd_clear() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.inject(&wire, 6, &[0x0007]);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    h.svc(&f, ServiceNumber::XmitCmd, 6, 4, 0x00ABCDEF);
    h.inject(&wire, 6, &[0x0009]);
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    assert_eq!(h.take(), golden("cmd_clear.txt"));
}

#[test]
fn golden_fanout() {
    let (h, wire) = H::new();
    let f1 = Framer::create(wire.clone(), 1);
    let f2 = Framer::create(wire.clone(), 2);
    h.svc(&f1, ServiceNumber::RecvPoll, 6, 0, 0);
    h.svc(&f2, ServiceNumber::RecvPoll, 6, 0, 0);
    h.inject(&wire, 6, &[0x1111, 0x2222]);
    for _ in 0..2 {
        h.svc(&f1, ServiceNumber::RecvWord, 6, 0, 0);
    }
    for _ in 0..2 {
        h.svc(&f2, ServiceNumber::RecvWord, 6, 0, 0);
    }
    h.inject(&wire, 6, &[0x3333]);
    h.svc(&f1, ServiceNumber::RecvWord, 6, 0, 0); // f1 drains 0x3333, fans to f2
    h.svc(&f1, ServiceNumber::XmitCmd, 6, 2, 0x00ABCDEF); // clears observer
    h.svc(&f2, ServiceNumber::RecvWord, 6, 0, 0);
    h.svc(&f2, ServiceNumber::RecvWord, 6, 0, 0);
    h.svc(&f1, ServiceNumber::XmitCmd, 6, 2, 0xFFABCDEF); // >24-bit cmd: mask pinned by mark
    h.svc(&f2, ServiceNumber::RecvWord, 6, 0, 0); // 0x80abcdef, not 0xffabcdef
    h.svc(&f1, ServiceNumber::RecvWord, 6, 0, 0);
    assert_eq!(h.take(), golden("fanout.txt"));
}

#[test]
fn golden_clear_input() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.inject(&wire, 6, &[0x0001]);
    h.inject(&wire, 6, &[0x0002]);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    let n = f.clear_input();
    h.log.borrow_mut().push(format!("CLEAR n={}", n));
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    assert_eq!(h.take(), golden("clear_input.txt"));
}

#[test]
fn golden_peer_wait() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    h.pw(&f, 6);
    h.inject(&wire, 6, &[0x0005]);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    h.svc(&f, ServiceNumber::XmitCmd, 6, 5, 0x00001234);
    h.inject(&wire, 6, &[0x0009]);
    h.pw(&f, 6);
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    h.pw(&f, 6); // full-budget timeout (default 200 ms)
    f.trust_peers_once();
    h.pw(&f, 6);
    assert_eq!(h.take(), golden("peer_wait.txt"));
}

// Queue-full fan semantics, from stock scenario `queue_full` (probe.c):
// the 17th 1024-word datagram over RECV_QUEUE_WORDS restarts the quiet
// (observer) queue but drops (with stderr) on our own.
#[test]
fn golden_queue_full() {
    let (h, wire) = H::new();
    let f1 = Framer::create(wire.clone(), 1);
    let f2 = Framer::create(wire.clone(), 2);
    h.svc(&f1, ServiceNumber::RecvPoll, 6, 0, 0);
    h.svc(&f2, ServiceNumber::RecvPoll, 6, 0, 0);
    let big: Vec<u16> = (0..1024u16).collect();
    for _ in 0..17 {
        h.inject(&wire, 6, &big);
    }
    h.svc(&f1, ServiceNumber::RecvPoll, 6, 0, 0); // drains 17 datagrams, fans
    let count = |f: &Framer| {
        let mut n = 0;
        loop {
            let o = f.service(
                ServiceNumber::RecvWord,
                &ServiceInput { bus_id: 6, address: 0, word: 0 },
            );
            if !o.available {
                break;
            }
            n += 1;
        }
        n
    };
    let n1 = count(&f1);
    let n2 = count(&f2);
    h.log.borrow_mut().push(format!("F1 n={}\nF2 n={}", n1, n2));
    assert_eq!(h.take(), golden("queue_full.txt"));
}

// peer_wait holds only when a reply is owed (stock scenario `pw_owes`):
// a live peer's unsolicited word is NOT waited for or consumed without
// an outstanding command.
#[test]
fn golden_pw_owes() {
    let (h, wire) = H::new();
    let f = Framer::create(wire.clone(), 1);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0);
    h.inject(&wire, 6, &[0x0005]);
    h.svc(&f, ServiceNumber::RecvPoll, 6, 0, 0); // peer live
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0);
    h.inject(&wire, 6, &[0x0003]); // no cmd owed
    h.pw(&f, 6);
    h.svc(&f, ServiceNumber::RecvWord, 6, 0, 0); // word still queued
    assert_eq!(h.take(), golden("pw_owes.txt"));
}

#[test]
fn golden_codec_build_datagram() {
    // Wire bytes are not observable through the framer-only goldens; pin the
    // datagram codec (stock transport_send_now layout) directly.
    use yashuttle_bcenet::transport::build_datagram;
    assert_eq!(build_datagram(0, false, &[0x1234, 0x5600]), vec![0x12, 0x34, 0x56, 0x00]);
    assert_eq!(build_datagram(7, true, &[0xCAFE]), vec![0x07, 0x00, 0xCA, 0xFE]);
    assert_eq!(build_datagram(0, false, &[]), Vec::<u8>::new());
}
