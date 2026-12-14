//! Port of `bcenet_framer.c/h` (stock layer 2): the GPC servicer state
//! machine — command-word split, per-word datagram transmit, receive FIFO
//! with clear-on-new-command, per-tick flush/drain, and the multi-framer
//! fan-out that lets several GPCs in one process share one bus socket.
//!
//! Stock quirks pinned here (see NOTES.md):
//! * `FRAMER_IS_SHUTTLE_BUS` is `false`: no IUA header on the wire, matching
//!   how nsts-sim-gpc's MEDS actually constructs its Buses (the old `true`
//!   shifted every real message by one word).
//! * `GPC_SVC_XMIT_WORD` sends each word as its OWN one-word datagram; the
//!   xmitBuf batch path (flush_bus) is dead code in stock — xmitCount is
//!   never written — so it is not reproduced.
//! * `XMIT_CMD` clears the receive queue: stale words from the previous
//!   transaction never lead the new one.
//! * The command's 24-bit word rides the wire left-justified across two
//!   halfwords: [(cmd>>8)&0xffff, (cmd&0xff)<<8].

use crate::transport::{monotonic_seconds, Wire};
use crate::BUSWORD_CMD_SYNC;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

const FRAMER_MAX_BUS_ID: i32 = 24;
const FRAMER_MAX_WORDS: usize = 1024;
const RECV_QUEUE_WORDS: usize = 16384;
/// stock FRAMER_IS_SHUTTLE_BUS — pinned false (the MEDS word-shift bug).
const FRAMER_IS_SHUTTLE_BUS: bool = false;
const PEER_HOLD_PARTIAL_SECONDS: f64 = 0.005;
const PEER_RESUME_GRACE_SECONDS: f64 = 0.050;
const PEER_HOLD_TICK: Duration = Duration::from_micros(50);

/// stock GpcServiceNumber
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ServiceNumber {
    XmitWord,
    XmitCmd,
    RecvWord,
    RecvPoll,
}

/// stock GpcServiceInput
#[derive(Clone, Copy, Debug)]
pub struct ServiceInput {
    pub bus_id: i32,
    pub address: i32,
    pub word: u32,
}

/// stock GpcServiceOutput (memset-zero default; fields flattened).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ServiceOutput {
    pub xmit_ok: bool,
    pub available: bool,
    pub word: u32,
}

fn peer_hold_seconds() -> f64 {
    static H: OnceLock<f64> = OnceLock::new();
    *H.get_or_init(|| {
        // stock: unset or empty string => 200 ms; atof then clamped at 0.
        std::env::var("YAGPC_PEER_HOLD_MS")
            .ok()
            .filter(|s| !s.is_empty())
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.200)
            .max(0.0)
    })
}

struct BusState {
    used: bool,
    last_iua: i32,
    have_last_iua: bool,
    recv_queue: VecDeque<u32>,
    last_peer_wall: f64,
    cmd_pending: bool,
    held_since_cmd: f64,
    resume_grace: bool,
}

impl BusState {
    fn new() -> Self {
        BusState {
            used: false,
            last_iua: 0,
            have_last_iua: false,
            recv_queue: VecDeque::new(),
            last_peer_wall: 0.0,
            cmd_pending: false,
            held_since_cmd: 0.0,
            resume_grace: false,
        }
    }
}

type InnerRef = Rc<RefCell<Inner>>;

/// stock link seam: the framer talks to its transport through the six
/// bcenet_transport_* entry points (see transport::Wire).
pub type WireRc = std::rc::Rc<std::cell::RefCell<dyn Wire>>;

struct Inner {
    transport: WireRc,
    gpc_id: i32,
    buses: Vec<BusState>,
}

/// stock g_framers[6] + g_nFramers: Weak so a dropped Framer de-registers
/// exactly like bcenet_framer_free(). Thread-local: stock's pthread fan
/// lock has no single-threaded meaning.
thread_local! {
    static FRAMERS: RefCell<Vec<Weak<RefCell<Inner>>>> =
        RefCell::new(vec![Weak::new(); 6]);
}

fn with_framers<T>(f: impl FnOnce(&RefCell<Vec<Weak<RefCell<Inner>>>>) -> T) -> T {
    FRAMERS.with(|g| f(g))
}

fn fan_active(bus_id: i32) -> bool {
    let n = with_framers(|g| g.borrow().iter().filter(|w| w.strong_count() > 0).count());
    n > 1 && (1..=23).contains(&bus_id)
}

/// stock queue_push(). VecDeque never fragments, so stock's memmove
/// compaction is a semantic no-op and only the overflow arms matter:
/// a quiet (other computer's) queue is restarted, ours drops the words.
fn queue_push(inner: &InnerRef, bus_id: i32, words: &[u32], quiet: bool) {
    let mut b = inner.borrow_mut();
    let bs = &mut b.buses[bus_id as usize];
    if bs.recv_queue.len() + words.len() > RECV_QUEUE_WORDS {
        if quiet {
            bs.recv_queue.clear();
        } else {
            eprintln!("bcenet: bus {}: receive queue full, dropping {} words",
                      bus_id, words.len());
            return;
        }
    }
    bs.recv_queue.extend(words.iter().copied());
}

/// Append every datagram's words to EVERY registered framer on this wire
/// (stock g_framers fan-out). `source` is framer whose drain this is — its
/// copies are non-quiet; bus 24 and single-framer runs never fan.
fn fan_out(datagrams: &[Vec<u32>], bus_id: i32, source: &InnerRef) {
    if datagrams.is_empty() {
        return;
    }
    if fan_active(bus_id) {
        let snapshot: Vec<InnerRef> =
            with_framers(|g| g.borrow().iter().filter_map(|w| w.upgrade()).collect());
        for o in snapshot {
            let used = o.borrow().buses[bus_id as usize].used;
            if !used {
                continue;
            }
            let now = monotonic_seconds();
            for dg in datagrams {
                queue_push(&o, bus_id, dg, !Rc::ptr_eq(&o, source));
                if !dg.is_empty() {
                    o.borrow_mut().buses[bus_id as usize].last_peer_wall = now;
                }
            }
        }
    } else {
        for dg in datagrams {
            queue_push(source, bus_id, dg, false);
            if !dg.is_empty() {
                source.borrow_mut().buses[bus_id as usize].last_peer_wall =
                    monotonic_seconds();
            }
        }
    }
}

/// stock BceNetFramer, handed around as a cheap handle.
pub struct Framer {
    inner: InnerRef,
}

impl Framer {
    /// stock bcenet_framer_create(): registers in g_framers[gpcId] when the
    /// slot is free (registration happens for gpcId 1..=5 only).
    pub fn create(transport: WireRc, gpc_id: i32) -> Framer {
        let inner: InnerRef = Rc::new(RefCell::new(Inner {
            transport,
            gpc_id,
            buses: (0..=FRAMER_MAX_BUS_ID).map(|_| BusState::new()).collect(),
        }));
        if gpc_id >= 1 && gpc_id < 6
            && with_framers(|g| g.borrow()[gpc_id as usize].strong_count() == 0)
        {
            with_framers(|g| g.borrow_mut()[gpc_id as usize] = Rc::downgrade(&inner));
        }
        Framer { inner }
    }

    fn gpc(&self) -> i32 {
        self.inner.borrow().gpc_id
    }

    /// stock ensure_bus(): out-of-range bus => NULL (zeroed output); open
    /// failure is ignored and the bus is still marked used.
    fn ensure_bus(&self, bus_id: i32) -> bool {
        if bus_id < 0 || bus_id > FRAMER_MAX_BUS_ID {
            return false;
        }
        if !self.inner.borrow().buses[bus_id as usize].used {
            self.inner.borrow().transport.borrow_mut().open_bus(bus_id, self.gpc());
            self.inner.borrow_mut().buses[bus_id as usize].used = true;
        }
        true
    }

    /// stock drain_bus + fan-out: take every datagram the socket holds,
    /// queue its words on every framer sharing this wire.
    fn drain(&self, bus_id: i32) {
        let (transport, iua) = {
            let b = self.inner.borrow();
            let bs = &b.buses[bus_id as usize];
            (b.transport.clone(), if bs.have_last_iua { bs.last_iua } else { 0 })
        };
        let mut datagrams: Vec<Vec<u32>> = Vec::new();
        loop {
            let got = transport
                .borrow_mut()
                .recv(bus_id, self.gpc(), iua, FRAMER_IS_SHUTTLE_BUS, FRAMER_MAX_WORDS);
            match got {
                Some(w) => datagrams.push(w.iter().map(|x| *x as u32).collect()),
                None => break,
            }
        }
        fan_out(&datagrams, bus_id, &self.inner);
    }

    /// stock bcenet_framer_service().
    pub fn service(&self, svc: ServiceNumber, input: &ServiceInput) -> ServiceOutput {
        let mut out = ServiceOutput::default();
        if !self.ensure_bus(input.bus_id) {
            return out; // out-of-range: all-false/zero, same as no servicer
        }
        match svc {
            ServiceNumber::XmitCmd => {
                {
                    let mut b = self.inner.borrow_mut();
                    let bs = &mut b.buses[input.bus_id as usize];
                    bs.last_iua = input.address;
                    bs.have_last_iua = true;
                    // A new transaction: anything still queued from the last
                    // one is stale and must not lead this one.
                    bs.recv_queue.clear();
                    bs.cmd_pending = true;
                    bs.held_since_cmd = 0.0;
                }
                // The 24-bit command, left-justified across two halfwords.
                let cmd24 = input.word & 0x00ff_ffff;
                let words = [((cmd24 >> 8) & 0xffff) as u16, ((cmd24 & 0xff) << 8) as u16];
                self.inner.borrow().transport.borrow_mut().send(
                    input.bus_id, self.gpc(), input.address,
                    FRAMER_IS_SHUTTLE_BUS, &words);
                if fan_active(input.bus_id) {
                    let marked = cmd24 | BUSWORD_CMD_SYNC;
                    let snapshot: Vec<InnerRef> = with_framers(|g| {
                        g.borrow()
                            .iter()
                            .filter_map(|w| w.upgrade())
                            .filter(|o| !Rc::ptr_eq(o, &self.inner))
                            .collect()
                    });
                    for o in snapshot {
                        if !o.borrow().buses[input.bus_id as usize].used {
                            continue;
                        }
                        {
                            let mut ob = o.borrow_mut();
                            let obs = &mut ob.buses[input.bus_id as usize];
                            obs.recv_queue.clear();
                        }
                        queue_push(&o, input.bus_id, &[marked], true);
                    }
                }
                out.xmit_ok = true;
            }
            ServiceNumber::XmitWord => {
                // Each data word goes out as its OWN one-word datagram —
                // batching produced one garbled word at the subsystem.
                let word = input.word as u16;
                let iua = {
                    let b = self.inner.borrow();
                    let bs = &b.buses[input.bus_id as usize];
                    if bs.have_last_iua { bs.last_iua } else { 0 }
                };
                self.inner.borrow().transport.borrow_mut().send(
                    input.bus_id, self.gpc(), iua, FRAMER_IS_SHUTTLE_BUS, &[word]);
                out.xmit_ok = true;
            }
            ServiceNumber::RecvPoll => {
                self.drain(input.bus_id);
                out.available = !self.inner.borrow().buses[input.bus_id as usize]
                    .recv_queue
                    .is_empty();
            }
            ServiceNumber::RecvWord => {
                self.drain(input.bus_id);
                if let Some(w) = self.inner.borrow_mut().buses[input.bus_id as usize]
                    .recv_queue
                    .pop_front()
                {
                    out.available = true;
                    out.word = w;
                }
            }
        }
        out
    }

    /// stock bcenet_framer_flush_tick(): pump the wire, poll once, then
    /// drain every used and ready bus. (flush_bus is dead in stock.)
    pub fn flush_tick(&self) {
        self.inner.borrow().transport.borrow_mut().pump();
        self.inner.borrow().transport.borrow_mut().poll_ready();
        for i in 0..=FRAMER_MAX_BUS_ID {
            let (used, ready) = {
                let b = self.inner.borrow();
                let tr = b.transport.borrow();
                (b.buses[i as usize].used, tr.bus_ready(i as i32, b.gpc_id))
            };
            if !used || !ready {
                continue;
            }
            self.drain(i);
        }
    }

    /// stock bcenet_framer_peer_wait(); heldMs returned, not printed
    /// anywhere in the goldens (wall-clock quantity).
    pub fn peer_wait(&self, bus_id: i32, got_any: bool) -> (bool, f64) {
        if bus_id < 0 || bus_id > FRAMER_MAX_BUS_ID || !self.inner.borrow().buses[bus_id as usize].used {
            return (false, 0.0);
        }
        let already = !self.inner.borrow().buses[bus_id as usize].recv_queue.is_empty();
        if already {
            return (true, 0.0);
        }
        let hold = peer_hold_seconds();
        let (cmd_pending, live, resume_grace) = {
            let b = self.inner.borrow();
            let bs = &b.buses[bus_id as usize];
            (bs.cmd_pending, bs.last_peer_wall > 0.0, bs.resume_grace)
        };
        if hold <= 0.0 || !cmd_pending {
            return (false, 0.0);
        }
        if !live && !resume_grace {
            return (false, 0.0);
        }
        let mut hold = hold;
        if !live && hold > PEER_RESUME_GRACE_SECONDS {
            hold = PEER_RESUME_GRACE_SECONDS;
        }
        let budget_full = if got_any { PEER_HOLD_PARTIAL_SECONDS } else { hold };
        let budget = budget_full - self.inner.borrow().buses[bus_id as usize].held_since_cmd;
        if budget <= 0.0 {
            self.inner.borrow_mut().buses[bus_id as usize].cmd_pending = false;
            return (false, 0.0);
        }
        let t0 = monotonic_seconds();
        let mut got;
        let mut t;
        loop {
            self.inner.borrow().transport.borrow_mut().pump();
            self.drain(bus_id);
            t = monotonic_seconds();
            got = !self.inner.borrow().buses[bus_id as usize].recv_queue.is_empty();
            if got || t - t0 >= budget {
                break;
            }
            thread::sleep(PEER_HOLD_TICK);
        }
        {
            let mut b = self.inner.borrow_mut();
            let bs = &mut b.buses[bus_id as usize];
            bs.held_since_cmd += t - t0;
            bs.resume_grace = false;
            if !got && bs.held_since_cmd >= budget_full {
                bs.cmd_pending = false;
                if !got_any {
                    bs.last_peer_wall = 0.0; // whole budget, no reply: peer gone
                }
            }
        }
        (got, (t - t0) * 1000.0)
    }

    /// stock bcenet_framer_trust_peers_once().
    pub fn trust_peers_once(&self) {
        for bs in self.inner.borrow_mut().buses.iter_mut() {
            bs.resume_grace = true;
        }
    }

    /// stock bcenet_framer_clear_input(): everything held for every computer
    /// to read, discarded; returns how many words went.
    pub fn clear_input(&self) -> usize {
        let mut n = 0;
        for bs in self.inner.borrow_mut().buses.iter_mut() {
            if bs.used {
                n += bs.recv_queue.len();
                bs.recv_queue.clear();
            }
        }
        n
    }
}
