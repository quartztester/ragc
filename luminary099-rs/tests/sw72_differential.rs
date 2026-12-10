//! sw-72 batch-41 differential harness: RENDVOO / DAPDAT2 / ALTDSPLY /
//! DETENTCK / SENSEGET engine-vs-port per-vector checks (octal+hex printed).
use agc_sw_support::{altdsply, dapdat2, detentck, rd15, rendvoo, senseget};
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

/// ones-complement add with end-around (test-side seed math).
fn eadd(a: u16, b: u16) -> u16 {
    let mut r = a as u32 + b as u32;
    if r & 0xFFFF_0000 != 0 { r += 1; }
    (r & 0xFFFF) as u16
}
/// raw cell seed whose `rd15` view equals `v` (v must be se-representable).
fn seed_for(v: u16) -> u16 {
    assert!(v < 0x4000 || v >= 0xC000, "seed_for: {v:04X} not se-form");
    v & 0o77777
}

const RENDVOO: [u16; 18] = [0o041010,0o062332,0o000006,0o012254,0o040774,
    0o062332,0o000006,0o012254,0o067751,0o000006,0o012266,0o064756,
    0o000006,0o012266,0o032330,0o070074,0o010000,0o012263];
const DAPDAT2: [u16; 17] = [0o040106,0o074737,0o010000,0o032000,0o062001,
    0o061326,0o000006,0o062236,0o030111,0o074737,0o000006,0o012274,
    0o044741,0o061327,0o000006,0o062236,0o031327];
const ALTDSPLY: [u16; 24] = [0o031262,0o054001,0o034750,0o000006,0o006001,
    0o055262,0o074750,0o010000,0o012336,0o040074,0o074735,0o000006,
    0o012257,0o030074,0o074750,0o010000,0o012266,0o041450,0o055761,
    0o041452,0o055762,0o041464,0o057760,0o012456];
const DETENTCK: [u16; 23] = [0o000006,0o000031,0o055443,0o074735,0o000006,
    0o013223,0o034740,0o070111,0o000006,0o013467,0o034743,0o071262,
    0o000006,0o013120,0o034737,0o000006,0o002031,0o000006,0o013220,
    0o045014,0o071262,0o055262,0o013220];
const SENSEGET: [u16; 24] = [0o034745,0o000006,0o002031,0o000006,0o012200,
    0o034744,0o000006,0o002031,0o000006,0o012201,0o034746,0o070111,
    0o010000,0o012200,0o055473,0o055474,0o040111,0o074744,0o000006,
    0o012176,0o030106,0o074737,0o010000,0o034752];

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
fn rendvoo_diff() {
    let mut seed = win(0o4, 0o2232, &RENDVOO);
    let (k2332, k7751, k2330, k4756) = (
        rd15(seed.read(0o2332)), rd15(seed.read(0o7751)),
        rd15(seed.read(0o2330)), rd15(seed.read(0o4756)));
    println!("SELFCHECK rendvoo consts 2332 {:06o}/{:04X} 7751 {:06o} \
        2330 {:06o} 4756 {:06o}", k2332, k2332, k7751, k2330, k4756);
    // gate3: a2 = ^k7751 => x = eadd(^k7751, ^k2332); gate4: a2 = eadd(^k4756, ^k7751)
    let x3 = eadd(!k7751, !k2332);
    let a2g4 = eadd(!k4756, !k7751);
    let x4 = eadd(a2g4, !k2332);
    let vecs: [(u16, u16, u16); 6] = [
        (seed_for(k2332), 0, 0),                      // gate1 -0 (4)
        (0, seed_for(k2332), 0),                      // gate2 -0 (8)
        (0, seed_for(!x3), 0),                        // gate3 -0 (11)
        (0, seed_for(!x4), 0),                        // gate4 -0 (14)
        (0, 0, 0),                                    // CCS zero (17)
        (0, 0, 0o77777),                              // CCS pos TCF (18)
    ];
    let mut n = 0;
    for (c1010, c774, c74) in vecs {
        let mut c = win(0o4, 0o2232, &RENDVOO);
        c.write(0o1010, c1010); c.write(0o774, c774); c.write(0o74, c74);
        let out = rendvoo(c1010, c774, c74, k2332, k7751, k2330, k4756);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("RV k{:06o} m{:06o} f{:06o} n{}",
            c1010, c774, c74, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        n += 1;
    }
    println!("SELFCHECK rendvoo_diff {} vectors ok", n);
}

#[test]
fn dapdat2_diff() {
    let mut seed = win(0o1, 0o2253, &DAPDAT2);
    let (k4737, k2000, k2001, k4741) = (
        seed.read(0o4737), rd15(seed.read(0o2000)),
        rd15(seed.read(0o2001)), rd15(seed.read(0o4741)));
    println!("SELFCHECK dapdat2 consts 4737 {:06o} 2000 {:06o}/{:04X} \
        2001 {:06o} 4741 {:06o}", k4737, k2000, k2000, k2001, k4741);
    // seeds so the AD chains land in chosen bands (base values printed above)
    let base = eadd(k2000, k2001); // AD(2000)+AD(2001) sum, positive arm
    let _ = base; // vector seeds below chosen by direct band arithmetic
    // (c106, c111, c1326, c1327)
    let vecs: [(u16, u16, u16, u16); 6] = [
        (k4737 & 0o77777, 0, 0, 0),                   // zero CCS + BZMF1 take 7
        (0, 0o77777, 0o500, 0o2001),                 // full path 17
        (0, 0, 0o500, 0),                             // BZF take 12
        (0, 0o77777, 0o500, 0),                       // BZMF2 take 16
        (k4737 & 0o77777, 0o77777, 0o500, 0),         // zero-arm BZMF2 take 15
        (0, 0, 0o1000, 0),                            // BZMF1 take 8
    ];
    let mut n = 0;
    for (c106, c111, c1326, c1327) in vecs {
        let mut c = win(0o1, 0o2253, &DAPDAT2);
        c.write(0o106, c106); c.write(0o111, c111);
        c.write(0o1326, c1326); c.write(0o1327, c1327);
        let out = dapdat2(c106, c111, c1326, c1327,
            k4737, k2000, k2001, k4741);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("DD f{:06o} d{:06o} m{:06o} c{:06o} n{}",
            c106, c111, c1326, c1327, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        n += 1;
    }
    println!("SELFCHECK dapdat2_diff {} vectors ok", n);
}

#[test]
fn altdsply_diff() {
    let mut seed = win(0o20, 0o2227, &ALTDSPLY);
    let (k4750, k4735) = (seed.read(0o4750), seed.read(0o4735));
    let bit = k4750 & 0o77777; // DSPLYALT pool bit
    println!("SELFCHECK altdsply consts 4750 {:06o}/{:04X} 4735 {:06o}",
        bit, bit, k4735);
    // (c1262, c74) — c1262 bit drives RXOR vs its own L snapshot;
    // c74 drives the BIT15/BITpool tail gates.
    let vecs: [(u16, u16); 5] = [
        (0, 0),             // CCS pos TCF 0o2336 (9)
        (bit, 0o77777),     // BZF DISPRATE taken (13)
        (bit, bit),         // CCS2 pos TCF 0o2266 (17)
        (bit, 0),           // full path (22)
        (bit | 0o20, 0),    // CCS zero, different L snapshot (13->same leg? no: a2 bit clear too, BZF on c74=0 fall? c74=0: a5 = mask15e(0xFFFF, k4735) nonzero -> full path)
    ];
    let mut n = 0;
    for (c1262, c74) in vecs {
        let mut c = win(0o20, 0o2227, &ALTDSPLY);
        c.write(0o1262, c1262); c.write(0o74, c74);
        c.write(0o1450, 0); c.write(0o1452, 1); c.write(0o1464, 2);
        c.write(0o1760, 3); c.write(0o1761, 4); c.write(0o1762, 5);
        let out = altdsply(c1262, c74, 0, 1, 2, 3, 4, 5, k4750, k4735);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("AD k{:06o} f{:06o} n{}", c1262, c74, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        assert_eq!(c.read(REG_L), out.st_l, "{}: L", tag);
        for (cell, want) in [(0o1262usize, out.st1262), (0o1761, out.st761),
            (0o1762, out.st762), (0o1760, out.st760)] {
            assert_eq!(c.read(cell), want & 0o77777, "{}: cell 0o{:o}",
                tag, cell);
        }
        n += 1;
    }
    println!("SELFCHECK altdsply_diff {} vectors ok", n);
}

#[test]
fn detentck_diff() {
    let mut seed = win(0o16, 0o3071, &DETENTCK);
    let (k4735, k4740, k4743, k4737, k5014) = (seed.read(0o4735),
        seed.read(0o4740), seed.read(0o4743), seed.read(0o4737),
        seed.read(0o5014));
    let a_init = seed.read(REG_A); // engine entry-A (unused, printed)
    println!("SELFCHECK detentck consts 4735 {:06o} 4740 {:06o} 4743 {:06o} \
        4737 {:06o} 5014 {:06o}/{:04X} Ainit {:06o}/{:04X}", k4735, k4740,
        k4743, k4737, k5014, k5014, a_init, a_init);
    // (c111 DAPBOOLS, c1262 RCSFLAGS)
    let vecs: [(u16, u16); 4] = [
        (0o77777, 0o77777),   // all gates fall (23)
        (0, 0),               // PURGENCY gate (10)
        (0o77777, 0),         // RUTH gate (14)
        (k4740 & 0o77777, k4743 & 0o77777), // single-bit gates
    ];
    let mut n = 0;
    for (c111, c1262) in vecs {
        let mut c = win(0o16, 0o3071, &DETENTCK);
        c.write(0o111, c111); c.write(0o1262, c1262);
        let out = detentck(c111, c1262, k4735, k4740, k4743, k4737, k5014);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("DT d{:06o} r{:06o} n{}",
            c111, c1262, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        for (cell, want) in [(0o1443usize, out.st443), (0o1262, out.st1262)] {
            assert_eq!(c.read(cell), want & 0o77777, "{}: cell 0o{:o}",
                tag, cell);
        }
        n += 1;
    }
    println!("SELFCHECK detentck_diff {} vectors ok", n);
}

#[test]
fn senseget_diff() {
    let mut seed = win(0o17, 0o2146, &SENSEGET);
    let (k4745, k4744, k4746, k4737, k4752) = (seed.read(0o4745),
        seed.read(0o4744), seed.read(0o4746), seed.read(0o4737),
        seed.read(0o4752));
    println!("SELFCHECK senseget consts 4745 {:06o} 4744 {:06o} 4746 {:06o} \
        4737 {:06o} 4752 {:06o}", k4745, k4744, k4746, k4737, k4752);
    // (c111 DAPBOOLS, c106 FLGWRD10, c1473 seed, c1474 seed)
    let vecs: [(u16, u16, u16, u16); 4] = [
        (0o77777, 0, 1, 2),                       // CCS pos TCF (14)
        (0, 0, 1, 2),                             // zero, tail skip CAF (22)
        (0, k4737 & 0o77777, 1, 2),               // zero, tail CAF runs (23)
        (k4744 & 0o77777, 0, 1, 2),               // BZF TSENSE leg (19)
    ];
    let mut n = 0;
    for (c111, c106, c473, c474) in vecs {
        let mut c = win(0o17, 0o2146, &SENSEGET);
        c.write(0o111, c111); c.write(0o106, c106);
        c.write(0o1473, c473); c.write(0o1474, c474);
        let out = senseget(c111, c106, k4745, k4744, k4746, k4737, k4752,
            c473, c474);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("SG d{:06o} f{:06o} n{}", c111, c106, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        for (cell, want) in [(0o1473usize, out.st473), (0o1474, out.st474)] {
            assert_eq!(c.read(cell), want & 0o77777, "{}: cell 0o{:o}",
                tag, cell);
        }
        n += 1;
    }
    println!("SELFCHECK senseget_diff {} vectors ok", n);
}

