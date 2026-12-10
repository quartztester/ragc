//! sw-73 batch-42 differential harness: WHERETO / NEGLMLV / SURFAGAN /
//! GOMANUR / WDAGAIN engine-vs-port per-vector checks (octal+hex printed).
use agc_sw_support::{gomanur, neglmlv, surfagan, wdagain, whereto};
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

const WHERETO: [u16; 19] = [0o035014,0o054003,0o000006,0o031507,0o052131,
    0o035016,0o054003,0o044755,0o055606,0o040131,0o061620,0o000006,0o062231,
    0o040130,0o061465,0o000006,0o062226,0o031467,0o012236];
const NEGLMLV: [u16; 19] = [0o050065,0o031700,0o000006,0o063017,0o032005,
    0o050065,0o061676,0o040000,0o050065,0o061700,0o000006,0o063017,0o000006,
    0o050065,0o061700,0o050065,0o061676,0o040000,0o013023];
const SURFAGAN: [u16; 17] = [0o031235,0o051552,0o054001,0o031237,0o051552,
    0o054003,0o041307,0o074736,0o000006,0o012216,0o031550,0o064753,0o040000,
    0o064756,0o000006,0o062453,0o025550];
const GOMANUR: [u16; 16] = [0o031304,0o000006,0o013745,0o003732,0o000006,
    0o030134,0o053305,0o030006,0o074757,0o027305,0o030167,0o077730,0o055306,
    0o033762,0o054003,0o004635];
const WDAGAIN: [u16; 15] = [0o054137,0o040022,0o040022,0o040022,0o040000,
    0o074757,0o050000,0o034066,0o074346,0o054124,0o056776,0o054143,0o010000,
    0o054776,0o004635];

#[test]
fn gomanur_diff() {
    let mut seed = win(0o7, 0o3741, &GOMANUR);
    let (k4757, k7730, k3762) =
        (seed.read(0o4757), seed.read(0o7730), seed.read(0o3762));
    println!("SELFCHECK gomanur consts 4757 {:06o}/{:04X} 7730 {:06o} \
        3762 {:06o}", k4757, k4757, k7730, k3762);
    // (c1304, c1305, c133, c134, c167, q0)
    let vecs: [(u16, u16, u16, u16, u16, u16); 3] = [
        (0o100, 0o200, 0o300, 0o400, 0o17, 0o7777), // BZF fall: TC MODABORT
        (0, 0o200, 0o300, 0o400, 0o17, 0o7777),     // BZF taken zero
        (0o77777, 0, 0, 0, 0, 0),                   // BZF taken -0
    ];
    let mut n = 0;
    for (c1304, c1305, c133, c134, c167, q0) in vecs {
        let mut c = win(0o7, 0o3741, &GOMANUR);
        let c6 = c.read(0o6);
        c.write(0o1304, c1304); c.write(0o1305, c1305);
        c.write(0o133, c133); c.write(0o134, c134);
        c.write(0o167, c167); c.write(REG_Q, q0); c.write(0o1306, 0);
        let out = gomanur(c1304, c133, c134, c1305, c6, c167,
            k4757, k7730, k3762, q0);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("GM {:06o}|{:06o},{:06o} n{}", c1304, c133, c134,
            out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: L {:06o} c1304 {:06o}/{:04X} c1305 {:06o} c306 {:06o} \
            c3 {:06o}", tag, c.read(REG_L), c.read(0o1304), c.read(0o1304),
            c.read(0o1305), c.read(0o306), c.read(0o3));
        assert_eq!(c.read(0o1304), out.st1304, "{}: C1304", tag);
        assert_eq!(c.read(0o1305), out.st1305, "{}: C1305", tag);
        assert_eq!(c.read(0o306), out.st306, "{}: C306", tag);
        assert_eq!(c.read(0o3), out.st3, "{}: C3", tag);
        n += 1;
    }
    println!("SELFCHECK gomanur_diff {} vectors ok", n);
}

#[test]
fn whereto_diff() {
    let mut seed = win(0o31, 0o2203, &WHERETO);
    let (k5014, k5016, k4755) =
        (seed.read(0o5014), seed.read(0o5016), seed.read(0o4755));
    println!("SELFCHECK whereto consts 5014 {:06o}/{:04X} 5016 {:06o} \
        4755 {:06o}", k5014, k5014, k5016, k4755);
    // (c1506, c1507, c1130, c1131, c131) — windowed cells seed pre-latch.
    let vecs: [(u16, u16, u16, u16, u16); 3] = [
        (0o1000, 0o2000, 0o111, 0o222, 0o100),
        (0, 0, 0, 0, 0o70000),  // L raw-load exercises the DXCH raw path
        (0, 0, 0, 0, 0),
    ];
    let mut n = 0;
    for (v1506, v1507, v1130, v1131, v131) in vecs {
        let mut c = win(0o31, 0o2203, &WHERETO);
        c.write(0o1506, v1506); c.write(0o1507, v1507);
        c.write(0o1130, v1130); c.write(0o1131, v1131);
        c.write(0o131, v131); c.write(0o1620, 0o100); c.write(0o1465, 0o100);
        c.write(0o1606, 0); c.write(0o1467, 0o333);
        let out = whereto(k5014, k5016, k4755, v131);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("WH v131 {:06o} n{}", v131, out.steps);
        fin!(c, tag, out.a, out.z, 0);
        println!("{}: L {:06o}/{:04X} c130 {:06o} c131 {:06o} c1606 {:06o} \
            c3 {:06o}", tag, c.read(REG_L), c.read(REG_L), c.read(0o130),
            c.read(0o131), c.read(0o1606), c.read(0o3));
        assert_eq!(c.read(REG_L), out.l, "{}: L", tag);
        assert_eq!(c.read(0o130), out.st130, "{}: C130", tag);
        assert_eq!(c.read(0o131), out.st131, "{}: C131", tag);
        assert_eq!(c.read(0o1606), out.st1606, "{}: C1606", tag);
        assert_eq!(c.read(0o3), out.st3, "{}: C3", tag);
        n += 1;
    }
    println!("SELFCHECK whereto_diff {} vectors ok", n);
}

#[test]
fn surfagan_diff() {
    let mut seed = win(0o7, 0o2644, &SURFAGAN);
    let (k4736, k_one, k_five) =
        (seed.read(0o4736), seed.read(0o4753), seed.read(0o4756));
    println!("SELFCHECK surfagan consts 4736 {:06o}/{:04X} 4753 {:06o} \
        4756 {:06o}", k4736, k4736, k_one, k_five);
    // (c1235, c1237, c1307, c1550)
    let vecs: [(u16, u16, u16, u16); 4] = [
        (0o1234, 0o5670, 0, 0o2),      // gate fall -> INCR -> GETMKS+3
        (0, 0, 0o20000, 0),            // MARKSTAT bit14 set -> BZF take 2216
        (0, 0, 0, 0o4),                // gate fall, windowed counter
        (0o77777, 0o77777, 0, 0),      // -0 pair: latch/TS edges
    ];
    let mut n = 0;
    for (v1235, v1237, v1307, v1550) in vecs {
        let mut c = win(0o7, 0o2644, &SURFAGAN);
        c.write(0o1235, v1235); c.write(0o1237, v1237);
        c.write(0o1552, 0); c.write(0o1307, v1307);
        c.write(0o1550, v1550);
        let out = surfagan(v1235, v1237, v1307, v1550, k4736, k_one,
            k_five, 0);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("SF m{:06o} cn{:06o} n{}", v1307, v1550,
            out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: L {:06o} c1 {:06o} c3 {:06o}/{:04X} c1550 {:06o}",
            tag, c.read(REG_L), c.read(0o1), c.read(0o3), c.read(0o3),
            c.read(0o1550));
        assert_eq!(c.read(REG_L), out.l, "{}: L", tag);
        assert_eq!(c.read(0o3), out.st3, "{}: C3", tag);
        assert_eq!(c.read(0o1550), out.st1550, "{}: C1550", tag);
        n += 1;
    }
    println!("SELFCHECK surfagan_diff {} vectors ok", n);
}

#[test]
fn neglmlv_diff() {
    let mut seed = win(0o21, 0o2774, &NEGLMLV);
    let (k2005, k2006) = (seed.read(0o2005), seed.read(0o2006));
    println!("SELFCHECK neglmlv consts 2005 {:06o}/{:04X} 2006 {:06o}",
        k2005, k2005, k2006);
    // (idx, c1700, c1676): folded operands C(1700+idx), C(1676+idx).
    let vecs: [(u16, u16, u16); 4] = [
        (0, 0o1000, 0o100),        // full 19-step body
        (0, 0o70000, 0),           // BZMF1 take (negative)
        (0, 0, 0),                 // BZMF1 take (zero)
        (0, 0o1040, 0o271),        // BZMF2 take (-0 at the second gate)
    ];
    let mut n = 0;
    for (idx, v1700, v1676) in vecs {
        let mut c = win(0o21, 0o2774, &NEGLMLV);
        c.write(0o65, idx);
        c.write(0o1700 + idx as usize, v1700);
        c.write(0o1676 + idx as usize, v1676);
        let (l1700, l1676) = (c.read(0o1700 + idx as usize),
            c.read(0o1676 + idx as usize));
        let mk = if idx == 0 { k2005 } else { k2006 };
        let out = neglmlv(l1700, l1676, mk);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("NL i{:o} v{:06o},{:06o} n{}", idx, v1700, v1676,
            out.steps);
        fin!(c, tag, out.a, out.z, 0);
        n += 1;
    }
    println!("SELFCHECK neglmlv_diff {} vectors ok", n);
}

#[test]
fn wdagain_diff() {
    let mut seed = win(0o41, 0o3416, &WDAGAIN);
    let (k4757, k4066, k4346) =
        (seed.read(0o4757), seed.read(0o4066), seed.read(0o4346));
    println!("SELFCHECK wdagain consts 4066 {:06o}/{:04X} 4346 {:06o} \
        4757 {:06o}", k4066, k4066, k4346, k4757);
    // a0 head-register seeds: plain, -0 (clamp arm), zero, 0o40000 (clamp).
    let vecs: [(u16, u16); 4] = [(0o5, 0), (0o77777, 0), (0, 0),
        (0o40000, 0)];
    let mut n = 0;
    for (a0, v22) in vecs {
        let mut c = win(0o41, 0o3416, &WDAGAIN);
        c.write(REG_A, a0); c.write(0o22, v22);
        c.write(0o137, 0); c.write(0o124, 0); c.write(0o143, 0);
        let out = wdagain(a0, v22, c.read(0o776), k4757, k4066, k4346);
        for _ in 0..out.steps { c.step(); }
        let tag = format!("WD a{:06o} n{}", a0, out.steps);
        fin!(c, tag, out.a, out.z, out.q);
        println!("{}: c137 {:06o}/{:04X} c124 {:06o} c143 {:06o} \
            c776 {:06o}", tag, c.read(0o137), c.read(0o137), c.read(0o124),
            c.read(0o143), c.read(0o776));
        assert_eq!(c.read(0o137), out.st137, "{}: C137", tag);
        assert_eq!(c.read(0o124), out.st124, "{}: C124", tag);
        assert_eq!(c.read(0o143), out.st143, "{}: C143", tag);
        assert_eq!(c.read(0o776), out.st776, "{}: C776", tag);
        n += 1;
    }
    println!("SELFCHECK wdagain_diff {} vectors ok", n);
}
