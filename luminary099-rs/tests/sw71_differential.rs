//! sw-71 batch-40 differential harness: CHEKSTIK / FIREQR / ENDTNON /
//! RENDNOO / V37 engine-vs-port per-vector checks (octal+hex printed).
use agc_sw_support::{chekstik, endtnon, fireqr, rendnoo, v37};
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z};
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

const CHEKSTIK: [u16; 15] = [0o055632,0o044753,0o055630,0o034735,0o071443,0o000006,0o012377,0o034740,0o070111,0o000006,0o012710,0o044743,0o071262,0o055262,0o012374];
const FIREQR: [u16; 17] = [0o031736,0o074753,0o000006,0o012304,0o031736,0o074752,0o000006,0o012310,0o031736,0o074747,0o000006,0o012314,0o031736,0o074746,0o000006,0o012316,0o013112];
const ENDTNON: [u16; 15] = [0o044752,0o071277,0o057277,0o074752,0o000006,0o012306,0o034736,0o071277,0o000006,0o012264,0o040074,0o074744,0o010000,0o015261,0o004635];
const RENDNOO: [u16; 18] = [0o041010,0o066007,0o000006,0o012260,0o064756,0o000006,0o012260,0o032330,0o070074,0o060774,0o040000,0o062333,0o000006,0o012310,0o062331,0o000006,0o012310,0o012260];
const V37: [u16; 21] = [0o054774,0o034355,0o054366,0o031277,0o074746,0o010000,0o012065,0o040774,0o062403,0o000006,0o012376,0o064753,0o000006,0o012375,0o030774,0o000006,0o012107,0o040076,0o074753,0o010000,0o012072];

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

#[test]
fn chekstik_diff() {
    // (a_seed, ch31, dap, rcs)
    let vecs: [(u16, u16, u16, u16); 6] = [
        (0o000001, 0o000000, 0o000000, 0o000000),
        (0o000001, 0o000001, 0o000000, 0o005252),
        (0o000001, 0o000001, 0o004000, 0o000000),
        (0o000001, 0o40000, 0o000000, 0o000000),
        (0o000001, 0o40000, 0o004000, 0o007777),
        (0o177776, 0o000000, 0o000000, 0o000000),
    ];
    let mut n = 0;
    for (a, ch31, dap, rcs) in vecs {
        let mut c = win(0o17, 0o2354, &CHEKSTIK);
        c.write(REG_A, a);
        c.write(0o1443, ch31); c.write(0o111, dap); c.write(0o1262, rcs);
        let out = chekstik(a, ch31, dap, rcs);
        for s in 0..out.steps {
            c.step();
            if s == 4 {
                assert_eq!(c.read(REG_A), out.a_gate1, "gate1 s4");
            }
            if s == 8 && out.steps >= 11 {
                assert_eq!(c.read(REG_A), out.a_gate2, "gate2 s8");
            }
        }
        let tag = format!("CKT a{:06o} c{:06o} d{:06o} r{:06o} n{}",
            a, ch31, dap, rcs, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        for (cell, want) in [(0o1632usize, out.st1632), (0o1630, out.st1630),
            (0o1262, out.st1262)] {
            assert_eq!(c.read(cell), want & 0o77777, "{}: cell 0o{:o}",
                tag, cell);
        }
        n += 1;
    }
    println!("SELFCHECK chekstik_diff {} vectors ok", n);
}

#[test]
fn fireqr_diff() {
    let vecs: [(u16, u16); 6] = [
        (0o000001, 0o000000), (0o000000, 0o000001), (0o000000, 0o000003),
        (0o000000, 0o000023), (0o000000, 0o000063), (0o000000, 0o040001),
    ];
    let mut n = 0;
    for (q, f) in vecs {
        let mut c = win(0o17, 0o2257, &FIREQR);
        c.write(REG_Q, q);
        c.write(0o1736, f);
        let out = fireqr(q, f);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("FQR q{:06o} f{:06o} n{}", q, f, out.steps);
        fin!(c, tag, out.a, out.z, q);
        assert_eq!(c.read(0o1736), f, "{}: FLAG cell intact", tag);
        n += 1;
    }
    println!("SELFCHECK fireqr_diff {} vectors ok", n);
}

#[test]
fn endtnon_diff() {
    let vecs: [(u16, u16); 5] = [
        (0o000024, 0o000077), (0o020002, 0o000200), (0o020002, 0o000000),
        (0o020002, 0o000201), (0o000002, 0o000000),
    ];
    let mut n = 0;
    for (im30, f74) in vecs {
        let mut c = win(0o6, 0o2266, &ENDTNON);
        c.write(0o1277, im30); c.write(0o74, f74);
        let out = endtnon(im30, f74);
        for s in 0..out.steps {
            c.step();
            if s == 3 {
                assert_eq!(c.read(REG_A), out.a_gate, "gate s3");
            }
        }
        let tag = format!("ETN i{:06o} f{:06o} n{}", im30, f74, out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        assert_eq!(c.read(0o1277), out.st1277 & 0o77777, "{}: 1277", tag);
        n += 1;
    }
    println!("SELFCHECK endtnon_diff {} vectors ok", n);
}

#[test]
fn rendnoo_diff() {
    // Code-region consts are bank-4 ROM; pre-read on a bank-4 pinned CPU.
    let mut seed = win(0o4, 0o2266, &RENDNOO);
    let (k6007, k2330, k2331, k2333) = (
        seed.read(0o6007), seed.read(0o2330),
        seed.read(0o2331), seed.read(0o2333));
    let k4756 = seed.read(0o4756);
    println!("SELFCHECK rendnoo consts 6007 {:06o}/{:04X} 4756 {:06o} \
        2330 {:06o} 2331 {:06o} 2333 {:06o}",
        k6007, k6007, k4756, k2330, k2331, k2333);
    // (c1010, c74, c774) — 0o1010 is the real CS operand cell.
    let vecs: [(u16, u16, u16); 7] = [
        (0o000000, 0o000000, 0o000000),
        (0o000000, 0o000001, 0o000001),
        (0o000000, 0o000000, 0o000004),
        (0o000024, 0o000000, 0o000000), // a1 = -0 => 4 steps
        (0o000031, 0o000000, 0o000000), // a2 = -0 => 7 steps
        (0o000000, 0o000000, 0o000124), // a7 = -0 => 14 steps
        (0o000000, 0o000400, 0o000031), // a8 = -0 => 17 steps
    ];
    let mut n = 0;
    for (c1010, c74, c774) in vecs {
        let mut c = win(0o4, 0o2266, &RENDNOO);
        c.write(0o1010, c1010); c.write(0o74, c74); c.write(0o774, c774);
        let out = rendnoo(c1010, c74, c774,
            agc_sw_support::rd15(k6007), agc_sw_support::rd15(k4756),
            agc_sw_support::rd15(k2330), agc_sw_support::rd15(k2333),
            agc_sw_support::rd15(k2331));
        for _ in 0..out.steps { c.step(); }
        let tag = format!("RNO k{:06o} s{:06o} f{:06o} n{}",
            c1010, c74, c774, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        n += 1;
    }
    println!("SELFCHECK rendnoo_diff {} vectors ok", n);
}

#[test]
fn v37_diff() {
    let vecs: [(u16, u16, u16); 7] = [
        (0o000000, 0o000000, 0o000000), // BZF +2107 (16)
        (0o000000, 0o000040, 0o000000), // CCS nonzero: TCF 2065 (7)
        (0o000106, 0o000000, 0o000000), // AD -> -0: BZF +2376 (10)
        (0o000107, 0o000000, 0o000000), // +1 -> -0: BZF +2375 (13)
        (0o000001, 0o000000, 0o000000), // tail CCS 1 => TCF 2072 (20)
        (0o000001, 0o000000, 0o000001), // tail CCS 0 => skip (19)
        (0o177776, 0o000000, 0o000000), // band-11 seed edge (20)
    ];
    let mut n = 0;
    for (a, c1277, c76) in vecs {
        let mut c = win(0o4, 0o2040, &V37);
        c.write(REG_A, a); c.write(0o1277, c1277); c.write(0o76, c76);
        let out = v37(a, c1277, c76);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("V37 a{:06o} i{:06o} f{:06o} n{}",
            a, c1277, c76, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        assert_eq!(c.read(0o774), out.st774 & 0o77777, "{}: 774", tag);
        // TS quirk: stores to 0o366; 0o1366 keeps its seed (0 here).
        assert_eq!(c.read(0o366), 0o30000, "{}: 366", tag);
        assert_eq!(c.read(0o1366), 0, "{}: 1366 untouched", tag);
        n += 1;
    }
    println!("SELFCHECK v37_diff {} vectors ok", n);
}
