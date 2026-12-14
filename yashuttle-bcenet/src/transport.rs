//! Port of `bcenet_transport.c/h` (stock layer 3): per-bus datagram FIFO +
//! wall-time token bucket, big-endian datagram codec, IUA filter, self-echo
//! filtering. The wire semantics (framing bytes, queueing, pump pacing,
//! echo drop, filters) are golden-validated against the verbatim stock C;
//! the `Socket` backend is a structural `std::net` port (no goldens —
//! enet-rs precedent for OS glue).
//!
//! Deviations from stock, all documented in NOTES.md:
//! * `Socket` backend cannot set SO_REUSEADDR / SO_RCVBUF (safe std exposes
//!   neither), so one socket bind per bus port per process; fabric has no
//!   such limit.
//! * `poll_ready` on the Socket backend is pessimistic (every open bus
//!   "ready"), mirroring stock's no-poll() fallback branch rather than its
//!   Linux poll() fast path; drain/recv behavior is unchanged.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::rc::Rc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::OnceLock;
use std::rc::Weak;
use std::time::Instant;

pub const MULTICAST_GROUP: &str = "239.255.1.1";
pub const MAX_BUS_ID: i32 = 24;
pub const IP_BUS: i32 = 24;
/// stock BCENET_SLOTS: buses 0..=24 plus one slot per GPC 0..=5 for bus 24.
/// (Stock was once MAX+6 = 30, one short: GPC 5's IP slot overran the array.)
pub const SLOTS: usize = MAX_BUS_ID as usize + 1 + 6;
const OUT_QUEUE: usize = 4096;
const SELF_ECHO_MAX: usize = 1024;

fn anchor() -> Instant {
    static A: OnceLock<Instant> = OnceLock::new();
    *A.get_or_init(Instant::now)
}

/// stock yagpc_monotonic_seconds()
pub fn monotonic_seconds() -> f64 {
    anchor().elapsed().as_secs_f64()
}

/// stock bus_word_seconds()/bus_burst_max()/bus_token_cap(): getenv once,
/// atof() semantics — unparsable or <= 0 keeps the compiled default.
fn env_cached(key: &str, default: f64) -> f64 {
    static WORD_US: OnceLock<f64> = OnceLock::new();
    static BURST: OnceLock<f64> = OnceLock::new();
    static CAP: OnceLock<f64> = OnceLock::new();
    let slot = match key {
        "YAGPC_BUS_WORD_US" => &WORD_US,
        "YAGPC_BUS_BURST" => &BURST,
        _ => &CAP,
    };
    *slot.get_or_init(|| {
        std::env::var(key)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| *v > 0.0)
            .unwrap_or(default)
    })
}

fn bus_word_seconds() -> f64 {
    env_cached("YAGPC_BUS_WORD_US", 20e-6)
}
fn bus_burst_max() -> f64 {
    env_cached("YAGPC_BUS_BURST", 64.0)
}
fn bus_token_cap() -> f64 {
    env_cached("YAGPC_BUS_TOKEN_CAP", bus_burst_max())
}

/// stock bcenet_slot(): bus 24 is per-GPC, held in slots above the bus numbers.
pub fn slot_of(bus_id: i32, gpc_id: i32) -> Option<usize> {
    if bus_id < 0 || bus_id > MAX_BUS_ID {
        return None;
    }
    Some(if bus_id == IP_BUS && gpc_id >= 0 && gpc_id <= 5 {
        MAX_BUS_ID as usize + 1 + gpc_id as usize
    } else {
        bus_id as usize
    })
}

/// stock bcenet_bus_port(). Quirk pinned: gpc outside 1..=5 CLAMPS to 1 for
/// the IP port lookup, while slot selection only special-cases gpc 0..=5 —
/// so gpc 0 opens GPC 1's wire (base+24) in a different slot, and gpc 6+
/// aliases GPC 1's wire in slot 24.
pub fn bus_port(port_base: i32, gpc_id: i32, bus_id: i32) -> i32 {
    const IP_PORT_BY_GPC: [i32; 6] = [0, 24, 25, 26, 27, 28];
    if bus_id == 24 {
        let gpc = if gpc_id < 1 || gpc_id > 5 { 1 } else { gpc_id };
        return port_base + IP_PORT_BY_GPC[gpc as usize];
    }
    // stock BCENET_BUS_PORT is the identity map 1..=23 (index 0 unset).
    let off = if bus_id >= 1 && bus_id <= MAX_BUS_ID { bus_id } else { 0 };
    if off != 0 {
        port_base + off
    } else {
        0
    }
}

/// stock OutDatagram: a command is 2 halfwords, data is 1.
#[derive(Clone, Copy)]
struct OutDatagram {
    words: [u16; 2],
    count: u8,
    iua: u8,
    shuttle: bool,
}

/// stock transport_send_now()/transport_send_batch() byte layout, shared by
/// both backends: optional [iua, 0] shuttle header, then words big-endian.
/// Stock caps one datagram at 2+2*2 bytes (a 2-word command); that limit is
/// enforced in send()/pump() as in stock, not here.
pub fn build_datagram(iua: u8, shuttle: bool, words: &[u16]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(2 + words.len() * 2);
    if shuttle {
        buf.push(iua);
        buf.push(0); // reserved; the real Bus class leaves it uninitialised.
    }
    for w in words {
        buf.push((w >> 8) as u8);
        buf.push((w & 0xff) as u8);
    }
    buf
}

/// In-process stand-in for multicast-loopback delivery: a datagram sent to
/// the group:port lands on EVERY slot bound to that port, including the
/// sender's own copy tagged with the sender's ephemeral source port —
/// exactly what stock sees on 127.0.0.1 with IP_MULTICAST_LOOP on.
type FabricQ = Rc<RefCell<VecDeque<(u16, Vec<u8>)>>>;

thread_local! {
    static FABRIC: RefCell<Vec<(u16, Weak<RefCell<VecDeque<(u16, Vec<u8>)>>>)>> =
        const { RefCell::new(Vec::new()) };
}

fn fabric_deliver(dest_port: u16, src_tx_port: u16, bytes: &[u8]) {
    FABRIC.with(|reg| {
        reg.borrow_mut().retain(|(port, wq)| {
            if let Some(q) = wq.upgrade() {
                if *port == dest_port {
                    q.borrow_mut().push_back((src_tx_port, bytes.to_vec()));
                }
                true
            } else {
                false
            }
        });
    });
}

pub enum Backend {
    /// Structural std::net port of stock's POSIX socket layer (OS glue,
    /// no goldens). See module-level deviations.
    Socket,
    /// Deterministic in-process byte-buffer loopback with identical wire
    /// semantics; kept best-effort (see NOTES.md evidence-skip).
    Fabric,
}

/// The six `bcenet_transport_*` entry points the framer links against —
/// stock's link-time seam, kept as a trait so the golden tests can drive
/// the framer with the same deterministic recorder/injector mock the C
/// oracle (oracle/probe.c) links against.
pub trait Wire {
    fn open_bus(&mut self, bus_id: i32, gpc_id: i32) -> bool;
    fn send(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
             words: &[u16]) -> bool;
    fn pump(&mut self);
    fn poll_ready(&mut self);
    fn bus_ready(&self, bus_id: i32, gpc_id: i32) -> bool;
    fn recv(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
             max_words: usize) -> Option<Vec<u16>>;
}

struct BusSocket {
    open: bool,
    port: i32,
    tx_port: u16,
    rx: Option<UdpSocket>,
    tx: Option<UdpSocket>,
    self_echo: VecDeque<Vec<u8>>,
    rx_ready: bool,
    out_q: VecDeque<OutDatagram>,
    tokens: f64,
    last_pump: f64,
    pump_started: bool,
    fabric_q: Option<FabricQ>,
}

impl BusSocket {
    fn new() -> Self {
        BusSocket {
            open: false,
            port: 0,
            tx_port: 0,
            rx: None,
            tx: None,
            self_echo: VecDeque::new(),
            rx_ready: false,
            out_q: VecDeque::new(),
            tokens: 0.0,
            last_pump: 0.0,
            pump_started: false,
            fabric_q: None,
        }
    }
}

/// stock BceNetTransport. Single-threaded call pattern (one emulation
/// thread), hence Rc/RefCell rather than locks — stock's pthread tx thread
/// is not ported (see NOTES).
pub struct Transport {
    pub gpc_id: i32,
    pub port_base: i32,
    socket_backend: bool,
    buses: Vec<BusSocket>,
}

fn next_fabric_tx_port() -> u16 {
    static P: AtomicU16 = AtomicU16::new(40001);
    P.fetch_add(1, Ordering::Relaxed)
}

impl Transport {
    pub fn new(gpc_id: i32, port_base: i32, backend: Backend) -> Transport {
        Transport {
            // stock create(): clamps to 1 only outside 0..=5 — gpc 0 survives.
            gpc_id: if (0..=5).contains(&gpc_id) { gpc_id } else { 1 },
            port_base,
            socket_backend: matches!(backend, Backend::Socket),
            buses: (0..SLOTS).map(|_| BusSocket::new()).collect(),
        }
    }

    fn find_bus(&mut self, bus_id: i32, gpc_id: i32) -> Option<&mut BusSocket> {
        slot_of(bus_id, gpc_id).and_then(|s| self.buses.get_mut(s))
    }

    /// stock bcenet_transport_open_bus().
    pub fn open_bus(&mut self, bus_id: i32, gpc_id: i32) -> bool {
        let slot = match slot_of(bus_id, gpc_id) {
            Some(s) => s,
            None => {
                eprintln!("bcenet: bus {} out of range (1-{})", bus_id, MAX_BUS_ID);
                return false;
            }
        };
        if self.buses[slot].open {
            return true;
        }
        let port = bus_port(self.port_base, gpc_id, bus_id);
        if port == 0 {
            eprintln!("bcenet: bus {} has no known port mapping (see BCENET_BUS_PORT)", bus_id);
            return false;
        }
        let b = &mut self.buses[slot];
        b.port = port;
        if self.socket_backend {
            let group: Ipv4Addr = MULTICAST_GROUP.parse().unwrap();
            let rx = match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port as u16)) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("bcenet: bus {}: bind(port {}) failed: {}", bus_id, port, e);
                    return false;
                }
            };
            // shortcut: no SO_REUSEADDR/SO_RCVBUF (safe std cannot); one
            // socket per bus port per process. Upgrade: socket2 if real
            // multi-process interop is ever needed from Rust.
            let _ = rx.join_multicast_v4(&group, &Ipv4Addr::LOCALHOST);
            let _ = rx.set_multicast_loop_v4(true);
            let _ = rx.set_multicast_ttl_v4(128);
            let _ = rx.set_nonblocking(true);
            let tx = match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)) {
                Ok(s) => {
                    let _ = s.set_multicast_loop_v4(true);
                    let _ = s.set_multicast_ttl_v4(128);
                    Some(s)
                }
                Err(_) => None,
            };
            b.tx_port = tx.as_ref().and_then(|t| t.local_addr().ok())
                .map(|a| a.port()).unwrap_or(0);
            if b.tx_port == 0 {
                b.tx = None;
                eprintln!("bcenet: bus {}: no separate transmit socket; \
                           falling back to byte-exact self-echo filtering", bus_id);
            } else {
                b.tx = tx;
            }
            b.rx = Some(rx);
        } else {
            let q: FabricQ = Rc::new(RefCell::new(VecDeque::new()));
            FABRIC.with(|reg| reg.borrow_mut().push((port as u16, Rc::downgrade(&q))));
            b.fabric_q = Some(q);
            b.tx_port = next_fabric_tx_port();
        }
        b.open = true;
        true
    }

    /// stock bcenet_transport_send(): QUEUES one datagram; pump() wires it.
    pub fn send(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
                 words: &[u16]) -> bool {
        let slot = match slot_of(bus_id, gpc_id) {
            Some(s) if s < SLOTS && self.buses[s].open => s,
            _ => return false,
        };
        let count = words.len();
        if count == 0 {
            return true;
        }
        if count > 2 {
            // stock: callers may only offer 1-word data or a 2-word command.
            eprintln!("bcenet: bus {}: {}-word datagram offered, expected 1 or 2",
                      bus_id, count);
            return false;
        }
        let b = &mut self.buses[slot];
        if b.out_q.len() >= OUT_QUEUE {
            eprintln!("bcenet: bus {}: outbound queue full, dropping a datagram", bus_id);
            return false;
        }
        let mut w = [0u16; 2];
        w[0] = words[0];
        if count > 1 {
            w[1] = words[1];
        }
        b.out_q.push_back(OutDatagram {
            words: w,
            count: count as u8,
            iua: iua as u8,
            shuttle: is_shuttle_bus,
        });
        true
    }

    /// stock pump_once()/bcenet_transport_pump(): token bucket in wall time,
    /// release up to bus_burst_max() datagrams per pass.
    pub fn pump(&mut self) {
        let now = monotonic_seconds();
        for i in 0..SLOTS {
            let b = &mut self.buses[i];
            if !b.open {
                continue;
            }
            if !b.pump_started {
                b.pump_started = true;
                b.last_pump = now;
                b.tokens = bus_burst_max(); // an idle bus starts ready
            }
            let elapsed = now - b.last_pump;
            if elapsed > 0.0 {
                b.tokens += elapsed / bus_word_seconds();
                if b.tokens > bus_token_cap() {
                    b.tokens = bus_token_cap();
                }
            }
            b.last_pump = now;
            let burst = bus_burst_max() as usize;
            let mut batch: Vec<OutDatagram> = Vec::new();
            while let Some(d) = b.out_q.front() {
                if b.tokens < 1.0 || batch.len() >= burst {
                    break;
                }
                let d = *d;
                b.out_q.pop_front();
                b.tokens -= d.count as f64;
                batch.push(d);
            }
            for d in batch {
                let words = &d.words[..d.count as usize];
                let bytes = build_datagram(d.iua, d.shuttle, words);
                let len_cap = 2 + 2 * 2; // stock: "exceeds the frame" guard
                if bytes.len() > len_cap {
                    eprintln!("bcenet: bus {}: {}-byte datagram exceeds the frame",
                              i, bytes.len());
                    continue;
                }
                if b.fabric_q.is_some() {
                    fabric_deliver(b.port as u16, b.tx_port, &bytes);
                } else if let Some(tx) = &b.tx {
                    let dest = SocketAddrV4::new(
                        MULTICAST_GROUP.parse().unwrap(), b.port as u16);
                    let _ = tx.send_to(&bytes, dest);
                } else if let Some(rx) = &b.rx {
                    // stock fallback: record for the byte-exact self-echo
                    // filter, then send on the receive socket.
                    if b.self_echo.len() == SELF_ECHO_MAX {
                        b.self_echo.pop_front();
                    }
                    b.self_echo.push_back(bytes.clone());
                    let dest = SocketAddrV4::new(
                        MULTICAST_GROUP.parse().unwrap(), b.port as u16);
                    let _ = rx.send_to(&bytes, dest);
                }
            }
        }
    }

    /// stock bcenet_transport_poll_ready(); see module deviations for the
    /// pessimistic Socket answer.
    pub fn poll_ready(&mut self) {
        for b in self.buses.iter_mut() {
            b.rx_ready = if !b.open {
                false
            } else if let Some(q) = &b.fabric_q {
                !q.borrow().is_empty()
            } else {
                true
            };
        }
    }

    pub fn bus_ready(&self, bus_id: i32, gpc_id: i32) -> bool {
        slot_of(bus_id, gpc_id)
            .and_then(|s| self.buses.get(s))
            .map(|b| b.rx_ready)
            .unwrap_or(false)
    }

    /// stock bcenet_transport_recv(): one non-blocking datagram, self-echo
    /// dropped by source port (or byte-exact fallback), IUA-filtered when
    /// shuttle, words byte-swapped back to host order.
    pub fn recv(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
                 max_words: usize) -> Option<Vec<u16>> {
        let slot = slot_of(bus_id, gpc_id)?;
        let b = self.buses.get_mut(slot)?;
        if !b.open {
            return None;
        }
        let (bytes, mine): (Vec<u8>, bool) = if let Some(q) = b.fabric_q.clone() {
            let mut q = q.borrow_mut();
            let (src, bytes) = q.pop_front()?;
            (bytes, src == b.tx_port)
        } else {
            let rx = b.rx.as_ref()?;
            let mut buf = vec![0u8; 2 + 1024 * 2];
            match rx.recv_from(&mut buf) {
                Ok((n, from)) => {
                    buf.truncate(n);
                    let mine = b.tx.is_some() && from.port() == b.tx_port;
                    (buf, mine)
                }
                Err(_) => return None,
            }
        };
        let mut mine = mine;
        if !mine && b.tx.is_none() && b.rx.is_some() {
            // stock byte-exact fallback: consumes the match.
            if let Some(pos) = b.self_echo.iter().position(|e| *e == bytes) {
                b.self_echo.remove(pos);
                mine = true;
            }
        }
        if mine {
            return None;
        }
        let header_len = if is_shuttle_bus { 2 } else { 0 };
        if bytes.len() < header_len {
            return None;
        }
        if is_shuttle_bus && bytes[0] != iua as u8 {
            return None; // filter DROPS the datagram (never queued) — pinned
        }
        let data = &bytes[header_len..];
        let mut word_count = data.len() / 2;
        if word_count > max_words {
            eprintln!("bcenet: bus {}: received {} words, only room for {} -- truncated",
                      bus_id, word_count, max_words);
            word_count = max_words;
        }
        let words = data[..word_count * 2]
            .chunks(2)
            .map(|p| ((p[0] as u16) << 8) | p[1] as u16)
            .collect();
        Some(words)
    }
}

impl Wire for Transport {
    fn open_bus(&mut self, bus_id: i32, gpc_id: i32) -> bool {
        Transport::open_bus(self, bus_id, gpc_id)
    }
    fn send(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
             words: &[u16]) -> bool {
        Transport::send(self, bus_id, gpc_id, iua, is_shuttle_bus, words)
    }
    fn pump(&mut self) {
        Transport::pump(self)
    }
    fn poll_ready(&mut self) {
        Transport::poll_ready(self)
    }
    fn bus_ready(&self, bus_id: i32, gpc_id: i32) -> bool {
        Transport::bus_ready(self, bus_id, gpc_id)
    }
    fn recv(&mut self, bus_id: i32, gpc_id: i32, iua: i32, is_shuttle_bus: bool,
             max_words: usize) -> Option<Vec<u16>> {
        Transport::recv(self, bus_id, gpc_id, iua, is_shuttle_bus, max_words)
    }
}
