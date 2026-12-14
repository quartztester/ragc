//! The nine env-driven timed diagnostic hooks of ap101.c, plus the two
//! cached IOP-pacing knobs. Every state machine mirrors its C twin loop
//! for loop, including the parse-abort quirks the goldens pin.

use std::fs::{self, OpenOptions};
use std::fmt::Write;
use std::io::BufWriter;
use std::io::Write as _; // file writers (BufWriter) in trace/trig hooks

use crate::cfmt;
use crate::cparse::{cint, dec, hex};
use crate::Machine;

pub const IOP_MAX_PASSES_PER_INSTR: u64 = 200_000; // 0.1 s of sim time backstop
const IOP_PASS_US_DEFAULT: f64 = 0.5;
const UNPROT_MAX: usize = 8;
const POISON_MAX_GROUPS: usize = 4;
const POISON_MAX_RANGES: usize = 64;
const PATCH_MAX_GROUPS: usize = 8;
const PATCH_MAX_WRITES: usize = 64;
const LOADBIN_MAX: usize = 8;
const PCCOUNT_MAX: usize = 32;
const PCCOUNT_BINS: usize = 32;

/// yagpc_getenv: cached-by-pointer getenv; every knob is read once anyway.
/// shortcut: invalid-UTF-8 env values read as unset (stock would parse
/// them); scenarios and real use are ASCII.
fn getenv(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// All YAGPC_* knobs this tier reads — the scenario harness removes every
/// one of them before each fixture (stock gets a fresh process instead).
pub const KNOBS: [&str; 14] = [
    "YAGPC_UNPROTECT",
    "YAGPC_UNPROTECT_AT",
    "YAGPC_IOP_PASS_US",
    "YAGPC_IOP_PER_INSTR",
    "YAGPC_POISON",
    "YAGPC_PATCH",
    "YAGPC_LOADBIN",
    "YAGPC_SNAPSHOT",
    "YAGPC_TRACEWIN",
    "YAGPC_TRACETRIG",
    "YAGPC_PCCOUNT",
    "YAGPC_PCCOUNT_BINS",
    "YAGPC_NIAPROBE",
    "YAGPC_SSLDUMP",
];

#[derive(Default)]
pub struct Diag {
    // knobs (C: function-static caches)
    pass_us: f64,
    pass_us_inited: bool,
    per_instr: bool,
    per_instr_inited: bool,

    // YAGPC_UNPROTECT / _AT
    unprot: Option<(bool, Vec<(i64, i64)>, f64)>, // (done, ranges, atUs)

    // YAGPC_SNAPSHOT
    snap: Option<Snap>,
    // YAGPC_TRACEWIN
    win: Option<Win>,
    // YAGPC_TRACETRIG
    trig: Option<Trig>,
    // YAGPC_PCCOUNT
    pcs: Option<Pc>,
    // YAGPC_NIAPROBE
    probe_addr: Option<Option<i64>>,

    // parsed-once groups, fired flags
    patch: Vec<PatchGroup>,
    patch_inited: bool,
    poison: Vec<PoisonGroup>,
    poison_inited: bool,
    loadbin: Vec<LoadBin>,
    loadbin_inited: bool,
}

struct Snap {
    times: Vec<f64>,
    prefix: String,
    next: usize,
}

struct Win {
    from: f64,
    to: f64,
    f: Option<BufWriter<std::fs::File>>,
}

struct Trig {
    addr: u32,
    want: u32,
    count: i64,
    armed: bool,
    f: Option<BufWriter<std::fs::File>>,
}

struct PcEntry {
    addr: u32,
    hits: i64,
    first: f64,
    last: f64,
    bin: Vec<i64>,
}

struct Pc {
    entries: Vec<PcEntry>,
    bin_lo: i64,
    bin_hi: i64,
}

struct PatchGroup {
    at_us: f64,
    done: bool,
    writes: Vec<(u32, u32)>,
}

struct PoisonGroup {
    at_us: f64,
    done: bool,
    ranges: Vec<(u32, u32, u32)>,
}

struct LoadBin {
    at_us: f64,
    base: u32,
    bytes: Vec<u8>,
    done: bool,
}

/// first ':' at/after i in b, as C strchr would find from a group start.
fn find_byte(s: &str, c: u8, from: usize) -> Option<usize> {
    s.as_bytes()[from..].iter().position(|&b| b == c).map(|p| p + from)
}

impl Diag {
    // ---- knobs -------------------------------------------------------

    pub fn iop_pass_us(&mut self) -> f64 {
        if !self.pass_us_inited {
            self.pass_us = IOP_PASS_US_DEFAULT;
            if let Some(e) = getenv("YAGPC_IOP_PASS_US") {
                let (v, _) = dec(&e);
                if v > 0.0 {
                    self.pass_us = v;
                }
            }
            self.pass_us_inited = true;
        }
        self.pass_us
    }

    pub fn iop_per_instruction(&mut self) -> bool {
        if !self.per_instr_inited {
            self.per_instr = getenv("YAGPC_IOP_PER_INSTR").is_some();
            self.per_instr_inited = true;
        }
        self.per_instr
    }

    // ---- YAGPC_UNPROTECT ---------------------------------------------

    pub fn unprotect<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        if self.unprot.is_none() {
            let w = getenv("YAGPC_UNPROTECT");
            let t = getenv("YAGPC_UNPROTECT_AT");
            let mut ranges: Vec<(i64, i64)> = Vec::new();
            let mut at_us = 0.0;
            if let (Some(w), Some(t)) = (w, t) {
                let mut p: &str = &w;
                while !p.is_empty() && ranges.len() < UNPROT_MAX {
                    let (a, mut end, _) = hex(p);
                    let mut b = a;
                    if p.as_bytes().get(end) == Some(&b'-') {
                        let (b2, e2, _) = hex(&p[end + 1..]);
                        b = b2;
                        end = end + 1 + e2;
                    }
                    ranges.push((a as i64, b as i64));
                    if p.as_bytes().get(end) != Some(&b',') {
                        break;
                    }
                    p = &p[end + 1..];
                }
                at_us = dec(&t).0;
            }
            self.unprot = Some((false, ranges, at_us));
        }
        let (done, ranges, at_us) = self.unprot.as_mut().unwrap();
        if *done || ranges.is_empty() || m.elapsed_us() < *at_us {
            return;
        }
        *done = true;
        for &(lo, hi) in ranges.iter() {
            if lo <= hi {
                for a in lo..=hi {
                    m.set_store_protect(a as u32, false);
                }
            }
            let _ = writeln!(
                err,
                "unprotect: {} halfword(s) {:05x}..{:05x} at t={:.1}",
                hi - lo + 1,
                lo as u64,
                hi as u64,
                m.elapsed_us()
            );
        }
    }

    // ---- YAGPC_POISON --------------------------------------------------

    pub fn poison<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        if !self.poison_inited {
            self.poison_inited = true;
            let mut es_opt: Option<String> = getenv("YAGPC_POISON");
            while let Some(es) = es_opt.take() {
                if es.is_empty() || self.poison.len() >= POISON_MAX_GROUPS {
                    break;
                }
                let (t, end) = dec(&es);
                if es.as_bytes().get(end) != Some(&b':') {
                    break; // C aborts before nGroups++
                }
                let mut p2 = &es[end + 1..];
                let mut ranges: Vec<(u32, u32, u32)> = Vec::new();
                loop {
                    if p2.is_empty()
                        || p2.as_bytes()[0] == b';'
                        || ranges.len() >= POISON_MAX_RANGES
                    {
                        break;
                    }
                    let (a, e1, ok1) = hex(p2);
                    if !ok1 || p2.as_bytes().get(e1) != Some(&b'-') {
                        break;
                    }
                    p2 = &p2[e1 + 1..];
                    let (b, e2, ok2) = hex(p2);
                    if !ok2 || p2.as_bytes().get(e2) != Some(&b'=') {
                        break;
                    }
                    p2 = &p2[e2 + 1..];
                    let (v, e3, ok3) = hex(p2);
                    if !ok3 {
                        break;
                    }
                    ranges.push((a as u32, b as u32, v as u32));
                    p2 = &p2[e3..];
                    if p2.as_bytes().first() == Some(&b',') {
                        p2 = &p2[1..];
                    }
                }
                self.poison.push(PoisonGroup { at_us: t * 1e6, done: false, ranges });
                // C jumps to the next ';' FROM THE GROUP START, wherever
                // the inner parser stopped.
                match find_byte(&es, b';', 0) {
                    Some(semi) => es_opt = Some(es[semi + 1..].to_string()),
                    None => break,
                }
            }
            if !self.poison.is_empty() {
                let _ = writeln!(err, "poison: {} group(s) armed", self.poison.len());
            }
        }
        for gi in 0..self.poison.len() {
            let g = &mut self.poison[gi];
            if g.done || m.elapsed_us() < g.at_us {
                continue;
            }
            g.done = true;
            let mut n: u64 = 0;
            for &(lo, hi, v) in g.ranges.iter() {
                if lo <= hi {
                    let mut a = lo;
                    loop {
                        m.set16_noprotect(a, v);
                        n += 1;
                        if a == hi {
                            break;
                        }
                        a += 1;
                    }
                }
            }
            let _ = writeln!(
                err,
                "poison: group {} wrote {} halfword(s) in {} range(s) at t={:.6} s",
                gi,
                n,
                g.ranges.len(),
                m.elapsed_us() / 1e6
            );
        }
    }

    // ---- YAGPC_PATCH ---------------------------------------------------

    pub fn patch<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        if !self.patch_inited {
            self.patch_inited = true;
            let mut e: Option<String> = getenv("YAGPC_PATCH");
            while let Some(es) = e {
                if es.is_empty() || self.patch.len() >= PATCH_MAX_GROUPS {
                    break;
                }
                let (t, end) = dec(&es);
                if es.as_bytes().get(end) != Some(&b':') {
                    break; // C aborts before counting this group
                }
                let mut p2 = &es[end + 1..];
                let mut writes: Vec<(u32, u32)> = Vec::new();
                loop {
                    if p2.is_empty()
                        || p2.as_bytes()[0] == b';'
                        || writes.len() >= PATCH_MAX_WRITES
                    {
                        break;
                    }
                    // NB: C does NOT check `end == p2` here — a junk token
                    // reads a=0 and only the missing '=' stops the loop.
                    let (a, e1, _) = hex(p2);
                    if p2.as_bytes().get(e1) != Some(&b'=') {
                        break;
                    }
                    let (v, e2r, _) = hex(&p2[e1 + 1..]);
                    let e2 = e1 + 1 + e2r;
                    writes.push((a as u32, v as u32));
                    if p2.as_bytes().get(e2) != Some(&b',') {
                        p2 = &p2[e2..];
                        break;
                    }
                    p2 = &p2[e2 + 1..];
                }
                self.patch.push(PatchGroup { at_us: t, done: false, writes });
                if p2.as_bytes().first() != Some(&b';') {
                    break;
                }
                e = Some(p2[1..].to_string());
            }
        }
        for g in self.patch.iter_mut() {
            if g.done || m.elapsed_us() < g.at_us {
                continue;
            }
            g.done = true;
            for &(a, v) in g.writes.iter() {
                m.set16_noprotect(a, v);
                let _ = writeln!(err, "patch: {:05x} <- {:04x} at t={:.1}", a, v, m.elapsed_us());
            }
        }
    }

    // ---- YAGPC_LOADBIN ---------------------------------------------------

    pub fn loadbin<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        if !self.loadbin_inited {
            self.loadbin_inited = true;
            let mut e: Option<String> = getenv("YAGPC_LOADBIN");
            while let Some(es) = e {
                if es.is_empty() || self.loadbin.len() >= LOADBIN_MAX {
                    break;
                }
                // sscanf "%lf:%x:%511[^;]"
                let (t, mut i) = dec(&es);
                if es.as_bytes().get(i) == Some(&b':') {
                    i += 1;
                    let (_, e1, ok1) = hex(&es[i..]);
                    if ok1 && es.as_bytes().get(i + e1) == Some(&b':') {
                        let base = hex(&es[i..]).0;
                        let ps = i + e1 + 1;
                        let pe = find_byte(&es, b';', ps).unwrap_or(es.len()).min(ps + 511);
                        if pe > ps {
                            let path = &es[ps..pe];
                            match fs::read(path) {
                                Ok(bytes) => {
                                    self.loadbin.push(LoadBin {
                                        at_us: t,
                                        base: base as u32,
                                        bytes,
                                        done: false,
                                    });
                                }
                                Err(_) => {
                                    let _ = writeln!(err, "loadbin: cannot open {}", path);
                                }
                            }
                        }
                    }
                }
                match find_byte(&es, b';', 0) {
                    Some(semi) => e = Some(es[semi + 1..].to_string()),
                    None => break,
                }
            }
        }
        for b in self.loadbin.iter_mut() {
            if b.done || b.bytes.is_empty() || m.elapsed_us() < b.at_us {
                continue;
            }
            b.done = true;
            let len = b.bytes.len();
            let mut k = 0;
            while k + 1 < len {
                let v = ((b.bytes[k] as u32) << 8) | b.bytes[k + 1] as u32;
                m.set16_noprotect(b.base + (k / 2) as u32, v);
                k += 2;
            }
            let _ = writeln!(
                err,
                "loadbin: {} halfwords at {:05x}, t={:.1}",
                len / 2,
                b.base,
                m.elapsed_us()
            );
        }
    }

    // ---- YAGPC_SNAPSHOT ---------------------------------------------------

    pub fn snapshot<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        if self.snap.is_none() {
            let mut s = Snap { times: Vec::new(), prefix: String::new(), next: 0 };
            if let Some(e) = getenv("YAGPC_SNAPSHOT") {
                if let Some(colon) = e.rfind(':') {
                    s.prefix = e[colon + 1..].to_string();
                    let mut p: &str = &e[..colon];
                    while !p.is_empty() && s.times.len() < 16 {
                        s.times.push(dec(p).0);
                        match find_byte(p, b',', 0) {
                            Some(comma) => p = &p[comma + 1..],
                            None => break,
                        }
                    }
                }
            }
            self.snap = Some(s);
        }
        let s = self.snap.as_mut().unwrap();
        if s.next >= s.times.len() || m.elapsed_us() < s.times[s.next] * 1e6 {
            return;
        }
        let t = s.times[s.next];
        let path = format!("{}-{}.bin", s.prefix, cfmt::g(t));
        let hw = m.halfword_count() as usize;
        let mut ok = true;
        if let Ok(f) = fs::File::create(&path) {
            let mut w = BufWriter::new(f);
            for a in 0..hw as u32 {
                let v = m.get16(a);
                let _ = std::io::Write::write_all(&mut w, &[(v >> 8) as u8, (v & 0xff) as u8]);
            }
            let _ = std::io::Write::flush(&mut w);
            let _ = writeln!(
                err,
                "snapshot: {} at t={:.3} s ({} halfwords)",
                path,
                m.elapsed_us() / 1e6,
                hw
            );
            m.dump_procs(err);
        } else {
            ok = false;
            let _ = writeln!(err, "snapshot: cannot write {}", path);
        }
        let _ = ok;
        s.next += 1; // C increments regardless of fopen success
    }

    // ---- YAGPC_TRACEWIN ---------------------------------------------------

    pub fn tracewin<M: Machine, W: Write>(&mut self, m: &mut M, _err: &mut W) {
        if self.win.is_none() {
            self.win = Some(match getenv("YAGPC_TRACEWIN") {
                Some(e) => match parse_windowspec(&e) {
                    Some((from, to, path)) => Win {
                        from,
                        to,
                        f: OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(true)
                            .open(&path)
                            .ok()
                            .map(BufWriter::new),
                    },
                    None => Win { from: -1.0, to: -1.0, f: None },
                },
                None => Win { from: -1.0, to: -1.0, f: None },
            });
        }
        let w = self.win.as_mut().unwrap();
        if w.f.is_none() {
            return;
        }
        let t = m.elapsed_us() / 1e6;
        if t < w.from {
            return;
        }
        if t > w.to {
            w.f = None; // fclose
            return;
        }
        if let Some(f) = w.f.as_mut() {
            let _ = writeln!(f, "{:.6} {:05x}", t, m.nia());
        }
    }

    // ---- YAGPC_TRACETRIG ---------------------------------------------------

    pub fn tracetriger<M: Machine, W: Write>(&mut self, m: &mut M, _err: &mut W) {
        if self.trig.is_none() {
            self.trig = Some(match getenv("YAGPC_TRACETRIG") {
                Some(e) => match parse_trigspec(&e) {
                    Some((a, v, n, path)) => Trig {
                        addr: a,
                        want: v,
                        count: n,
                        armed: false,
                        f: OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(true)
                            .open(&path)
                            .ok()
                            .map(BufWriter::new),
                    },
                    None => Trig { addr: 0, want: 0, count: 0, armed: false, f: None },
                },
                None => Trig { addr: 0, want: 0, count: 0, armed: false, f: None },
            });
        }
        let tg = self.trig.as_mut().unwrap();
        if tg.f.is_none() {
            return;
        }
        if !tg.armed {
            if m.get32(tg.addr) != tg.want {
                return;
            }
            tg.armed = true;
            if let Some(f) = tg.f.as_mut() {
                let _ = writeln!(
                    f,
                    "* trigger {:05x}={:08x} at t={:.6}",
                    tg.addr,
                    tg.want,
                    m.elapsed_us() / 1e6
                );
            }
        }
        // C: `if (count-- <= 0)` — compare first, decrement always.
        let c = tg.count;
        tg.count -= 1;
        if c <= 0 {
            tg.f = None; // fclose
            return;
        }
        if let Some(f) = tg.f.as_mut() {
            let _ = write!(
                f,
                "{:.6} {:05x} {:08x}",
                m.elapsed_us() / 1e6,
                m.nia(),
                m.get32(tg.addr)
            );
            for i in 0..8 {
                let _ = write!(f, " {:08x}", m.reg(i));
            }
            let _ = write!(f, "\n");
        }
    }

    // ---- YAGPC_PCCOUNT ---------------------------------------------------

    pub fn pc_count<M: Machine>(&mut self, m: &mut M) {
        if self.pcs.is_none() {
            let mut p = Pc { entries: Vec::new(), bin_lo: -1, bin_hi: -1 };
            if let Some(e) = getenv("YAGPC_PCCOUNT") {
                let mut s: &str = &e;
                while !s.is_empty() && p.entries.len() < PCCOUNT_MAX {
                    let (a, end, ok) = hex(s);
                    if !ok {
                        break;
                    }
                    p.entries.push(PcEntry {
                        addr: a as u32,
                        hits: 0,
                        first: 0.0,
                        last: 0.0,
                        bin: vec![0; PCCOUNT_BINS],
                    });
                    s = if s.as_bytes().get(end) == Some(&b',') { &s[end + 1..] } else { &s[end..] };
                }
                // insertion sort (C pins this order via binary search)
                for i in 1..p.entries.len() {
                    let mut j = i;
                    while j > 0 && p.entries[j - 1].addr > p.entries[j].addr {
                        p.entries.swap(j - 1, j);
                        j -= 1;
                    }
                }
            }
            if let Some(bw) = getenv("YAGPC_PCCOUNT_BINS") {
                // sscanf "%d-%d" == 2
                let (a, e1, ok1) = cint(&bw);
                if ok1 && bw.as_bytes().get(e1) == Some(&b'-') {
                    let (b, _, ok2) = cint(&bw[e1 + 1..]);
                    if ok2 && b >= a && b - a < PCCOUNT_BINS as i64 {
                        p.bin_lo = a;
                        p.bin_hi = b;
                    }
                }
            }
            self.pcs = Some(p);
        }
        let p = self.pcs.as_mut().unwrap();
        if p.entries.is_empty() {
            return;
        }
        let nia = m.nia();
        // C: lo=0, hi=n-1, while(lo<=hi), mid=(lo+hi)/2
        let mut hi_isize = p.entries.len() as i64 - 1;
        let mut lo_isize = 0i64;
        while lo_isize <= hi_isize {
            let mid = ((lo_isize + hi_isize) / 2) as usize;
            if p.entries[mid].addr == nia {
                let t = m.elapsed_us() / 1e6;
                if p.entries[mid].hits == 0 {
                    p.entries[mid].first = t;
                }
                p.entries[mid].last = t;
                p.entries[mid].hits += 1;
                if p.bin_lo >= 0 && t >= p.bin_lo as f64 && t <= p.bin_hi as f64 {
                    p.entries[mid].bin[(t as i64 - p.bin_lo) as usize] += 1;
                }
                return;
            }
            if p.entries[mid].addr < nia {
                lo_isize = mid as i64 + 1;
            } else {
                hi_isize = mid as i64 - 1;
            }
        }
    }

    pub fn pccount_report<W: Write>(&self, err: &mut W) {
        let p = match &self.pcs {
            Some(p) if !p.entries.is_empty() => p,
            _ => return,
        };
        let _ = writeln!(err, "PCCOUNT:");
        for e in p.entries.iter() {
            let _ = writeln!(
                err,
                "  {:05x}  hits={:<9} first={:<10.3} last={:.3}",
                e.addr, e.hits, e.first, e.last
            );
        }
        if p.bin_lo < 0 {
            return;
        }
        let _ = writeln!(err, "PCCOUNT per second, t={}..{}:", p.bin_lo, p.bin_hi);
        let _ = write!(err, "   addr ");
        for t in p.bin_lo..=p.bin_hi {
            let _ = write!(err, "{:>6}", t);
        }
        let _ = write!(err, "\n");
        for e in p.entries.iter() {
            let _ = write!(err, "  {:05x}", e.addr);
            let mut i = 0;
            for _t in p.bin_lo..=p.bin_hi {
                let _ = write!(err, "{:>6}", e.bin[i]);
                i += 1;
            }
            let _ = write!(err, "\n");
        }
    }

    // ---- YAGPC_NIAPROBE ---------------------------------------------------

    pub fn niaprobe<M: Machine, W: Write>(&mut self, m: &mut M, err: &mut W) {
        let probe_addr = *self.probe_addr.get_or_insert_with(|| {
            getenv("YAGPC_NIAPROBE").map(|p| hex(&p).0 as i64)
        });
        let probe_addr = match probe_addr {
            Some(a) if a >= 0 => a,
            _ => return,
        };
        let nia = m.nia();
        if nia as i64 != probe_addr {
            return;
        }
        let _ = write!(err, "NIAPROBE nia={:05x} bsr={:x} dsr={:x}", nia, m.bsr(), m.dsr());
        for i in 0..8 {
            let _ = write!(err, " R{}={:08x}", i, m.reg(i));
        }
        if getenv("YAGPC_SSLDUMP").is_some() {
            const B: [(&str, u32, u32); 5] = [
                ("FCMIBLK1", 0x72f2, 20),
                ("FCMIBLK2", 0x7306, 20),
                ("FCMINSST", 0x731a, 2),
                ("FCMRSADD", 0x7320, 6),
                ("FCMNEXTB", 0x7346, 3),
            ];
            for (name, a, len) in B.iter() {
                let _ = write!(err, "\n   {} @{:05x}:", name, a);
                for i in 0..*len {
                    let _ = write!(err, " {:04x}", m.get16(a + i));
                }
            }
            let _ = write!(err, "\n  ");
        }
        let _ = writeln!(
            err,
            " NEXTS={:04x} CURRS={:04x}",
            m.get16(0x7347),
            m.get16(0x7348)
        );
    }
}

/// sscanf "%lf-%lf:%399s"
fn parse_windowspec(e: &str) -> Option<(f64, f64, String)> {
    let (from, mut i) = dec(e);
    if e.as_bytes().get(i) != Some(&b'-') {
        return None;
    }
    let (to, e2) = dec(&e[i + 1..]);
    i = i + 1 + e2;
    if e.as_bytes().get(i) != Some(&b':') {
        return None;
    }
    let tok: String = e[i + 1..].chars().take_while(|c| !c.is_whitespace()).take(399).collect();
    if tok.is_empty() {
        return None;
    }
    Some((from, to, tok))
}

/// sscanf "%x:%x:%ld:%399s"
fn parse_trigspec(e: &str) -> Option<(u32, u32, i64, String)> {
    let (a, mut i, ok) = hex(e);
    if !ok || e.as_bytes().get(i) != Some(&b':') {
        return None;
    }
    let (v, e2, ok) = hex(&e[i + 1..]);
    if !ok || e.as_bytes().get(i + 1 + e2) != Some(&b':') {
        return None;
    }
    i = i + 1 + e2 + 1;
    let (n, e3, ok) = cint(&e[i..]);
    if !ok || e.as_bytes().get(i + e3) != Some(&b':') {
        return None;
    }
    let tok: String = e[i + e3 + 1..].chars().take_while(|c| !c.is_whitespace()).take(399).collect();
    if tok.is_empty() {
        return None;
    }
    Some((a as u32, v as u32, n, tok))
}
