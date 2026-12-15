//! THE GROUND'S LAUNCH PROCESSING SYSTEM — port of lpsmodel.c.
//! The ground on the launch data bus (LB1/LB2, buses 12/13, IUA 17).
//! The GPC is the bus commander; one poll every 40 ms; the ground's
//! messages carry a functional destination + transaction id and a
//! 16-bit carry-less sumcheck.
//!
//! NOT PORTED: `lps_open`/`lps_poll`, the UDP countdown-command socket
//! (port base + 108).  This crate is deterministic std-only; the socket
//! is exactly what `lps_command_line` — stock's own test seam ("For the
//! tests: queue a command line as the socket would") — stands in for.
//! Every other entry point is ported.

use std::cell::RefCell;

const LDB_IUA: u32 = 17;
const LS_DEST: u32 = 6;
const MAXMSG: usize = 32;
const MAXQ: usize = 16;

const OP_STATUS_REQ: u32 = 0x2;
const OP_INTERROGATE: u32 = 0x3;
const OP_GO_AHEAD: u32 = 0x5;
const OP_TRANSMIT: u32 = 0x9;
const OP_STATUS: u32 = 0xA;
const OP_INT_DATA: u32 = 0xD;

fn cw_iua(c: u32) -> u32 {
    (c >> 19) & 0x1f
}
fn cw_code(c: u32) -> u32 {
    (c >> 15) & 0xf
}
fn cw_count(c: u32) -> u32 {
    c & 0xfff
}

#[derive(Clone)]
struct Msg {
    w: [u16; MAXMSG],
    n: usize,
}

struct LpsState {
    qhead: usize,
    q: [Option<Msg>; MAXQ], // ring of MAXQ, as stock
    txid: u32,
    auto_seq: bool,
    polls: u64,
    statuses: u64,
    bad_status: u64,
    delivered: u64,
    responses: u64,
    rejects: u64,
}

impl Default for Msg {
    fn default() -> Self {
        Msg { w: [0; MAXMSG], n: 0 }
    }
}

impl Default for LpsState {
    fn default() -> Self {
        LpsState {
            qhead: 0,
            q: Default::default(),
            txid: 0,
            auto_seq: false,
            polls: 0,
            statuses: 0,
            bad_status: 0,
            delivered: 0,
            responses: 0,
            rejects: 0,
        }
    }
}

thread_local! {
    static ST: RefCell<LpsState> = RefCell::new(LpsState::default());
    // lps_set_gmt_source: PASS GMT seconds now, or < 0 when unknown.
    static GMT: RefCell<Option<fn() -> f64>> = const { RefCell::new(None) };
}

/// Restore the fresh-process state (for tests).
pub fn reset() {
    ST.with(|s| *s.borrow_mut() = LpsState::default());
    GMT.with(|g| *g.borrow_mut() = None);
}

pub fn lps_set_gmt_source(now: fn() -> f64) {
    GMT.with(|g| *g.borrow_mut() = Some(now));
}

pub fn lps_owns(bus_id: i32, cmd: u32) -> bool {
    (bus_id == 12 || bus_id == 13) && cw_iua(cmd) == LDB_IUA
}

fn q_len(st: &LpsState) -> usize {
    st.q.iter().filter(|m| m.is_some()).count()
}

fn enqueue_ls(st: &mut LpsState, code: u32, data: &[u16]) {
    if q_len(st) >= MAXQ {
        // queue full -- message dropped (its stock note is stderr-only;
        // a drop does not consume a transaction id)
        return;
    }
    let idx = (st.qhead + q_len(st)) % MAXQ;
    st.txid = (st.txid % 0x7ff) + 1; // 1..2047, never 0
    let mut m = Msg::default();
    let mut n = 0;
    m.w[n] = ((LS_DEST << 11) | st.txid) as u16;
    n += 1;
    m.w[n] = code as u16;
    n += 1;
    for &d in data.iter().take(MAXMSG - 2) {
        if n >= MAXMSG - 1 {
            break;
        }
        m.w[n] = d;
        n += 1;
    }
    let mut sum: u32 = 0;
    for i in 0..n {
        sum += m.w[i] as u32;
    }
    m.w[n] = (sum & 0xffff) as u16;
    n += 1;
    m.n = n;
    st.q[idx] = Some(m);
}

/// A countdown command line: hold, resume, recycle, go_auto, go_engine,
/// gmtlo +N, gmtlo =S, bypass_a, bypass_b, pogo, or
/// `code N [word ...]` (hex words).  Case-insensitive, as stock.
pub fn lps_command_line(line: &str) {
    // sscanf(line, "%31s", word): the whole non-space token, truncated at
    // 31 chars — "gmtlo=99999" is ONE token and therefore an unknown
    // command, exactly as in stock.
    let Some((word, tok_end)) = crate::scan_token(line, 31) else {
        return;
    };
    let w = word.as_str();
    for (name, code) in [
        ("hold", 2u32),
        ("resume", 4),
        ("recycle", 3),
        ("go_auto", 1),
        ("go_engine", 8),
        ("bypass_a", 12),
        ("bypass_b", 13),
        ("pogo", 14),
    ] {
        if crate::str_ieq(w, name) {
            ST.with(|s| enqueue_ls(&mut s.borrow_mut(), code, &[]));
            return;
        }
    }
    if crate::str_ieq(w, "gmtlo") {
        let mut a = &line[tok_end..];
        a = a.trim_start_matches([' ', '\t']);
        let g: Option<f64> = if let Some(rest) = a.strip_prefix('+') {
            match crate::scan_f64(rest) {
                Some((v, _)) => {
                    let now = GMT.with(|g| g.borrow().map(|f| f()));
                    match now {
                        Some(now) if now >= 0.0 => Some(now.floor() + v),
                        _ => {
                            // "the GPC's GMT is not known yet" (stock
                            // note); nothing enqueued
                            None
                        }
                    }
                }
                None => {
                    // "'gmtlo' wants +SECONDS or =SECONDS"
                    None
                }
            }
        } else if let Some(rest) = a.strip_prefix('=') {
            match crate::scan_f64(rest) {
                Some((v, _)) => Some(v),
                None => {
                    // "'gmtlo' wants +SECONDS or =SECONDS"
                    None
                }
            }
        } else {
            // "'gmtlo' wants +SECONDS or =SECONDS"
            None
        };
        let Some(g) = g else { return };
        // (uint32_t)g: C truncates toward zero; negative times are the
        // caller's problem in stock too.
        let s = g as u32;
        let d = [(s >> 16) as u16, s as u16];
        ST.with(|st| enqueue_ls(&mut st.borrow_mut(), 9, &d));
        return;
    }
    if crate::str_ieq(w, "code") {
        let mut a = &line[tok_end..];
        let Some((code, used)) = crate::scan_u32(a) else {
            return;
        };
        a = &a[used..];
        let mut d: Vec<u16> = Vec::new();
        while d.len() < MAXMSG - 3 {
            match crate::scan_u32_hex(a) {
                Some((x, used)) => {
                    d.push(x as u16);
                    a = &a[used..];
                }
                None => break,
            }
        }
        ST.with(|st| enqueue_ls(&mut st.borrow_mut(), code, &d));
        return;
    }
    // unknown command: stock says so on stderr; no state change.
}

/// Every command addressed to the ground, read or not, as it goes out.
/// The STATUS/WAVE-OFF meaning rides in the command word; its only
/// effect here is the report-only counters (see NOTES: unobservable).
pub fn lps_note_command(cmd: u32) {
    let op = cw_code(cmd);
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        st.polls += 1;
        if op == OP_STATUS {
            let mask = cw_count(cmd);
            st.statuses += 1;
            if mask & !0x080 != 0 {
                st.bad_status += 1;
            }
        }
    });
}

pub fn lps_read_words(cmd: u32, armed: i32) -> i32 {
    let op = cw_code(cmd);
    // stock calls lps_poll() here (the countdown socket); not ported.
    match op {
        OP_INTERROGATE | OP_INT_DATA | OP_STATUS_REQ => 1,
        OP_GO_AHEAD => ST.with(|cell| {
            let st = cell.borrow();
            let n = st
                .q
                .get(st.qhead % MAXQ)
                .and_then(|m| m.as_ref())
                .map(|m| m.n)
                .unwrap_or(0);
            let n = if q_len(&st) > 0 { n } else { 0 };
            if armed > 0 && armed as usize != n {
                // "GO-AHEAD armed for %d, message has %d" (stock note)
            }
            if armed > 0 {
                armed
            } else {
                n as i32
            }
        }),
        _ => 0,
    }
}

pub fn lps_reply(cmd: u32, n: usize, out: &mut [u16]) -> bool {
    let op = cw_code(cmd);
    for o in out.iter_mut().take(n) {
        *o = 0;
    }
    match op {
        OP_INTERROGATE => ST.with(|cell| {
            let st = &mut *cell.borrow_mut();
            let head = st.q.get(st.qhead % MAXQ).and_then(|m| m.as_ref());
            out[0] = if let Some(m) = head {
                (0x6000u32 | ((m.n - 1) as u32)) as u16
            } else {
                0x3000
            };
            true
        }),
        OP_INT_DATA => {
            out[0] = 0xB000;
            true
        }
        OP_STATUS_REQ => {
            out[0] = 0;
            true
        }
        OP_GO_AHEAD => ST.with(|cell| {
            let st = &mut *cell.borrow_mut();
            // NOTES: lpsmodel.c:274 `if (qLen <= 0) return true;` verbatim (int in C).
            #[allow(clippy::absurd_extreme_comparisons)]
            if q_len(st) <= 0 {
                return true;
            }
            let idx = st.qhead % MAXQ;
            if let Some(m) = st.q[idx].clone() {
                for i in 0..n.min(m.n) {
                    out[i] = m.w[i];
                }
                if m.n >= 2 && m.w[1] == 1 {
                    st.auto_seq = true;
                }
                st.q[idx] = None;
                st.qhead = (st.qhead + 1) % MAXQ;
                st.delivered += 1;
            }
            true
        }),
        _ => false,
    }
}

pub fn lps_is_transmit(cmd: u32) -> bool {
    cw_code(cmd) == OP_TRANSMIT
}

pub fn lps_transmit_words(cmd: u32) -> i32 {
    cw_count(cmd) as i32 + 1
}

/// A TRANSMISSION ENABLE's words.  Its only state is the report-only
/// counters (the accept/reject verdict is a stock stderr note), so this
/// exists to keep the entry point's shape; see NOTES.
pub fn lps_write(_cmd: u32, w: &[u16], n: usize) {
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        st.responses += 1;
        let mut sum: u32 = 0;
        if n >= 1 {
            for i in 0..n - 1 {
                sum += w[i] as u32;
            }
        }
        let _sum_ok = n >= 2 && (sum as u16) == w[n - 1];
        if n >= 5 && (((w[0] >> 11) & 0x1f) as u32) == LS_DEST && w[4] != 0 {
            st.rejects += 1;
        }
    });
}

pub fn lps_auto_sequence_given() -> bool {
    ST.with(|s| s.borrow().auto_seq)
}

/// What the ground has said so far: the flag and the last transaction id.
pub fn lps_save(b: &mut [f64], max: usize) -> usize {
    if max < 2 {
        return 0;
    }
    ST.with(|cell| {
        let st = cell.borrow();
        b[0] = if st.auto_seq { 1.0 } else { 0.0 };
        b[1] = st.txid as f64;
    });
    2
}

pub fn lps_load(b: &[f64], n: usize) {
    ST.with(|cell| {
        let st = &mut *cell.borrow_mut();
        if n >= 1 {
            st.auto_seq = b[0] != 0.0;
        }
        if n >= 2 {
            st.txid = b[1] as u32;
        }
    });
}
