//! sw-74 batch-43 differential harness: RRAUTCHK / RRCDUCHK / RRGIMON /
//! MONREPOS (T4RUPT_PROGRAM.agc bank 0o6) engine-vs-port per-vector checks
//! (octal+hex printed).

use agc_sw_support::{monrepos, rrautchk, rrcduchk, rrgimon};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 { 0 }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 { 0 }
}
fn cpu() -> AgcCpu<'static> {
    let q: &'static mut heapless::spsc::Queue<u8, 8> =
        Box::leak(Box::new(heapless::spsc::Queue::new()));
    let (tx, _rx) = q.split();
    let mm = AgcMemoryMap::new(
        ragc_ropes::LUMINARY131_ROPE,
        Box::leak(Box::new(NoPeriph)),
        Box::leak(Box::new(NoPeriph)),
        tx,
    );
    let mut c = AgcCpu::new(mm);
    c.rupt = 0;
    c
}
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.write_io(0o7, 0o000100);
        c.write(0o4, (bank - 0o10) << 10);
    } else if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w,
            "SELFCHECK cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}

macro_rules! fin {
    ($c:expr, $tag:expr, $a:expr, $z:expr, $q:expr) => {{
        let a = $c.read(REG_A); let z = $c.read(REG_Z); let q = $c.read(REG_Q);
        println!("{}: A {:06o}/{:04X} Z {:06o}/{:04X} Q {:06o}/{:04X}",
            $tag, a, a, z, z, q, q);
        assert_eq!(a, $a, "{}: A", $tag);
        assert_eq!(z, $z, "{}: Z", $tag);
        assert_eq!(q, $q, "{}: Q", $tag);
    }};
}

// RRAUTCHK @0o3006 (21 words up to TCF NORRGMON; EBANK=/2CADR operands and
// the TCF tail are dead behind the TC WAITLIST/TCF legs).
const RRAUTCHK: [u16; 21] = [0o030110,0o000006,0o006033,0o074752,0o000006,
    0o013037,0o022110,0o000006,0o006001,0o073033,0o054110,0o074752,0o010000,
    0o013034,0o037666,0o026110,0o034753,0o005203,0o002073,0o052107,0o013126];
// RRCDUCHK @0o3037 (24 words up to TC ALARM; OCT data + TRKFLCDU dead).
const RRCDUCHK: [u16; 24] = [0o030110,0o000006,0o006030,0o074745,0o000006,
    0o013071,0o034752,0o070110,0o010000,0o013126,0o034745,0o022110,0o000006,
    0o006001,0o054110,0o030110,0o074615,0o010000,0o013070,0o040074,0o074745,
    0o010000,0o013070,0o005567];
// RRGIMON @0o3071 (17 words up to TC RRLIMCHK; ADRES/TCF tail dead).
const RRGIMON: [u16; 17] = [0o030101,0o074750,0o010000,0o013126,0o040103,
    0o074747,0o010000,0o013105,0o030102,0o074744,0o010000,0o013126,0o033135,
    0o070110,0o010000,0o013126,0o004523];
// MONREPOS @0o3115 (7 words up to TC WAITLIST).
const MONREPOS: [u16; 7] = [0o034741,0o026110,0o043136,0o000006,0o003012,
    0o034752,0o005203];

#[test]
fn rrautchk_diff() {
    let mut seed = win(0o6, 0o3006, &RRAUTCHK);
    let (k4752, k5776) = (seed.read(0o4752), seed.read(0o3033));
    println!("SELFCHECK rrautchk consts 4752 {:06o}/{:04X} 3033 {:06o} \
        ch33 {:06o}", k4752, k4752, k5776, seed.read_io(0o33));
    // (c110, l0): BZF taken iff bit 0o2 set (ch33 = all-ones RXOR).
    let vecs: [(u16, u16); 3] = [
        (0o2, 0),           // AUTO bit set: BZF RRCDUCHK taken
        (0o4, 0o7700),      // fall: TCF RRCDUCHK-3 (CCS always positive)
        (0o77775, 0o77773), // skew: MASK 0o5776 chain live bits
    ];
    let mut n = 0;
    for (c110, l0) in vecs {
        let mut c = win(0o6, 0o3006, &RRAUTCHK);
        c.write(0o110, c110); c.write(REG_L, l0);
        let out = rrautchk(c110, l0, k4752, k5776);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("RA c110 {:06o} n{}", c110, out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: L {:06o}/{:04X} c110 {:06o}", tag, c.read(REG_L),
            c.read(REG_L), c.read(0o110));
        assert_eq!(c.read(0o110), out.st110, "{}: C110", tag);
        assert_eq!(c.read(REG_L), out.l, "{}: L", tag);
        n += 1;
    }
    println!("SELFCHECK rrautchk_diff {} vectors ok", n);
}

#[test]
fn rrcduchk_diff() {
    let mut seed = win(0o6, 0o3037, &RRCDUCHK);
    let (k4752, k4745, k4615) =
        (seed.read(0o4752), seed.read(0o4745), seed.read(0o4615));
    let ch30 = seed.read_io(0o30);
    println!("SELFCHECK rrcduchk consts 4745 {:06o} 4615 {:06o}/{:04X} \
        ch30 {:06o}/{:04X}", k4745, k4615, k4615, ch30, ch30);
    // (c110, l0): taken iff bit 0o100 CLEAR in the ch30-flipped view.
    let vecs: [(u16, u16); 3] = [
        (0o100, 0),           // RCDUF bit same as ch30 -> BZF RRGIMON
        (0o2, 0),             // fall + AUTO set -> TCF NORRGMON
        (0o20, 0o5000),       // deep leg: TS + MASK 13,7,2 -> TCF TRKFLCDU
    ];
    let mut n = 0;
    for (c110, l0) in vecs {
        let mut c = win(0o6, 0o3037, &RRCDUCHK);
        c.write(0o110, c110); c.write(REG_L, l0);
        let out = rrcduchk(c110, l0, k4752, k4745, k4615, ch30);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("RD c110 {:06o} n{}", c110, out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: L {:06o}/{:04X} c110 {:06o}", tag, c.read(REG_L),
            c.read(REG_L), c.read(0o110));
        assert_eq!(c.read(0o110), out.st110, "{}: C110", tag);
        assert_eq!(c.read(REG_L), out.l, "{}: L", tag);
        n += 1;
    }
    println!("SELFCHECK rrcduchk_diff {} vectors ok", n);
}

#[test]
fn rrgimon_diff() {
    let mut seed = win(0o6, 0o3071, &RRGIMON);
    let (kn, ka, km, k32002) = (seed.read(0o4750), seed.read(0o4747),
        seed.read(0o4744), seed.read(0o3135));
    println!("SELFCHECK rrgimon consts 4750 {:06o} 4747 {:06o} 4744 {:06o} \
        3135 {:06o}", kn, ka, km, k32002);
    // (f101, f102, f103, c110): one vector per gate + the all-clear pin.
    // Gate 2 is CS-fed: it fires iff the AVEGFBIT bit is CLEAR.
    let vecs: [(u16, u16, u16, u16); 5] = [
        (0o10, 0, 0, 0),          // gate1: TCF NORRGMON 4 steps
        (0, 0, 0, 0),             // gate2 (bit clear): TCF +5 7 steps
        (0, 0o200, 0o77777, 0),   // gate3: TCF NORRGMON 10 steps
        (0, 0, 0o20, 0o12),       // gate4 (RADMODES bit 0o2): 13 steps
        (0, 0, 0o20, 0o4),        // all clear: TC RRLIMCHK pin 13 steps
    ];
    let mut n = 0;
    for (f101, f102, f103, c110) in vecs {
        let mut c = win(0o6, 0o3071, &RRGIMON);
        c.write(0o101, f101); c.write(0o102, f102); c.write(0o103, f103);
        c.write(0o110, c110);
        let out = rrgimon(f101, f102, f103, c110, kn, ka, km, k32002);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("RG {:06o}|{:06o}|{:06o}|{:06o} n{}", f101, f102,
            f103, c110, out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        n += 1;
    }
    println!("SELFCHECK rrgimon_diff {} vectors ok", n);
}

#[test]
fn monrepos_diff() {
    let mut seed = win(0o6, 0o3115, &MONREPOS);
    let (k4741, k20002, k4752) =
        (seed.read(0o4741), seed.read(0o3136), seed.read(0o4752));
    println!("SELFCHECK monrepos consts 4741 {:06o} 3136 {:06o} 4752 {:06o}",
        k4741, k20002, k4752);
    // (c110, ch12)
    let vecs: [(u16, u16); 2] = [
        (0o600, 0o77777),   // skew bits 12-14 exercise the AND's 0x7FFF mask
        (0o10001, 0o20002), // carry-free ADS + partial WAND pass
    ];
    let mut n = 0;
    for (c110, ch12) in vecs {
        let mut c = win(0o6, 0o3115, &MONREPOS);
        c.write(0o110, c110); c.write_io(0o12, ch12);
        let out = monrepos(c110, ch12, k4741, k20002, k4752);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("MR c110 {:06o} ch12 {:06o}", c110, ch12);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: c110 {:06o}/{:04X} ch12 {:06o}", tag, c.read(0o110),
            c.read(0o110), c.read_io(0o12));
        assert_eq!(c.read(0o110), out.st110, "{}: C110", tag);
        assert_eq!(c.read_io(0o12), out.ch12, "{}: CH12", tag);
        n += 1;
    }
    println!("SELFCHECK monrepos_diff {} vectors ok", n);
}
