//! sw-34 real-logic tier batch 5: eight self-contained LUMINARY131 roots
//! stepped step-by-step against the ragc engine, differential vs the
//! `agc-sw-support` ports. Landing words pinned (NEVER executed). Every
//! literal prints hex next to octal.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn o(v: usize) -> String {
    format!("0o{:06o}/0x{:04X}", v & 0o177777, (v & 0xFFFF) as u16)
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

/// Fresh CPU, BBANK/FBANK parked on `bank`, words SELFCHECK-pinned at
/// `entry`, PC at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

#[test]
fn plus_az_diff() {
    // +AZ @b11:0o2364 — CA AZEACH / ADS AZINCR1 / CA L / MASK BIT1 / CCS A
    let words = [0o32402u16, 0o27445, 0o30001, 0o74753, 0o10000];
    let mut chk = win(0o11, 0o2364, &words);
    println!("+AZ SELFCHECK-OK words={} pool0o4753={} land0o2371={} land0o2372={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4753) as usize), o(chk.read(0o2371) as usize), o(chk.read(0o2372) as usize));
    for (l, azer1) in [(0o40001u16, 0u16), (0o40000, 0), (0, 0o12345), (0o40000, 0o177777), (0o40007, 0o1)] {
        let mut c = win(0o11, 0o2364, &words);
        c.write(REG_L, l);
        c.write(0o1445, azer1);
        let az = c.read(0o2402);
        let bit1 = c.read(0o4753);
        for _ in 0..5 {
            c.step();
        }
        let m = plus_az(az, azer1, l, bit1);
        println!("+AZ l={} azer1={} -> A={} incr={} Z={} skip={}", o(l as usize), o(azer1 as usize), o(m.a as usize), o(m.incr as usize), o(m.z as usize), m.skip);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "+AZ A l={l}");
        assert_eq!(o(c.read(0o1445) as usize), o(m.incr as usize), "+AZ 1445 l={l}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "+AZ Z l={l}");
        pin(&mut c, 0o2371, 0o42403);
        pin(&mut c, 0o2372, 0o27446);
    }
}

#[test]
fn minus_az_diff() {
    // -AZ @b11:0o2357 — CS AZEACH / ADS AZINCR1 / CA L / MASK BIT5 / CCS A
    let words = [0o42402u16, 0o27445, 0o30001, 0o74747, 0o10000];
    let mut chk = win(0o11, 0o2357, &words);
    println!("-AZ SELFCHECK-OK words={} pool0o4747={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4747) as usize));
    for (l, azer1) in [(0o40020u16, 0o12345u16), (0u16, 0o12345), (0o40000, 0), (0o40000, 0o177777), (0o77777, 0o40020)] {
        let mut c = win(0o11, 0o2357, &words);
        c.write(REG_L, l);
        c.write(0o1445, azer1);
        let az = c.read(0o2402);
        let bit5 = c.read(0o4747);
        for _ in 0..5 {
            c.step();
        }
        let m = minus_az(az, azer1, l, bit5);
        println!("-AZ l={} azer1={} -> A={} incr={} Z={} skip={}", o(l as usize), o(azer1 as usize), o(m.a as usize), o(m.incr as usize), o(m.z as usize), m.skip);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "-AZ A l={l}");
        assert_eq!(o(c.read(0o1445) as usize), o(m.incr as usize), "-AZ 1445 l={l}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "-AZ Z l={l}");
        pin(&mut c, 0o2364, 0o32402);
        pin(&mut c, 0o2365, 0o27445);
    }
}

#[test]
fn minus_el_diff() {
    // -EL @b11:0o2371 — CS ELEACH / ADS ELINCR1 / CA L / MASK BIT2 / CCS A
    let words = [0o42403u16, 0o27446, 0o30001, 0o74752, 0o10000];
    let mut chk = win(0o11, 0o2371, &words);
    println!("-EL SELFCHECK-OK words={} ELEACH={} pool0o4752={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o2403) as usize), o(chk.read(0o4752) as usize));
    for (l, elr1) in [(0o40004u16, 0o3321u16), (0o40000, 0o3321), (0, 0), (0, 0o44444), (0o37777, 0o1)] {
        let mut c = win(0o11, 0o2371, &words);
        c.write(REG_L, l);
        c.write(0o1446, elr1);
        let el = c.read(0o2403);
        let bit2 = c.read(0o4752);
        for _ in 0..5 {
            c.step();
        }
        let m = minus_el(el, elr1, l, bit2);
        println!("-EL l={} elr1={} -> A={} incr={} Z={} skip={}", o(l as usize), o(elr1 as usize), o(m.a as usize), o(m.incr as usize), o(m.z as usize), m.skip);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "-EL A l={l}");
        assert_eq!(o(c.read(0o1446) as usize), o(m.incr as usize), "-EL 1446 l={l}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "-EL Z l={l}");
        pin(&mut c, 0o2376, 0o32403); // +EL entry (sw-30), NEVER executed
    }
}

#[test]
fn setmaxdb_diff() {
    // SETMAXDB @b20:0o2130 — CAF WIDEDB / TS DB / EXTEND / QXCH RUPTREG1
    let words = [0o32152u16, 0o55343, 0o6, 0o22070];
    let mut chk = win(0o20, 0o2130, &words);
    println!("SETMAXDB SELFCHECK-OK words={} WIDEDB={} land0o2134={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o2152) as usize), o(chk.read(0o2134) as usize));
    for (qs, r1) in [(0o12321u16, 0o4077u16), (0, 0), (0o77777, 0o77777), (0o40000, 0o75000)] {
        let mut c = win(0o20, 0o2130, &words);
        c.write(REG_Q, qs);
        c.write(0o70, r1);
        let wide = c.read(0o2152);
        for _ in 0..4 {
            c.step();
        }
        let m = setmaxdb(wide, r1, qs);
        println!("SETMAXDB Q={} R1={} -> DB={} R1'={} Q'={} Z={}", o(qs as usize), o(r1 as usize), o(m.db as usize), o(m.ruptreg1 as usize), o(m.q as usize), o(c.read(REG_Z) as usize));
        assert_eq!(o(c.read(0o1343) as usize), o(m.db as usize), "SETMAXDB DB q={qs}");
        assert_eq!(o(c.read(0o70) as usize), o(m.ruptreg1 as usize), "SETMAXDB R1 q={qs}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "SETMAXDB Q q={qs}");
        assert_eq!(c.read(REG_Z), 0o2134, "SETMAXDB Z q={qs}");
        pin(&mut c, 0o2134, 0o37720); // CALLACCS CAF PRIO27, NEVER fetched
    }
}

#[test]
fn tsnexts_diff() {
    // TSNEXTS @b17:0o2226 — TS NEXTU / CS 00314OCT(0o5764 fixed) / MASK
    // POLYTEMP / TS NEXTV
    let words = [0o55473u16, 0o45764, 0o71740, 0o55474];
    let mut chk = win(0o17, 0o2226, &words);
    println!("TSNEXTS SELFCHECK-OK words={} OCT314(0o5764)={} land0o2232={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5764) as usize), o(chk.read(0o2232) as usize));
    for (a, pt) in [
        (0o12345u16, 0o7777u16),
        (0o40000, 0o7777),
        (0, 0),
        (0o100000, 0o40000),
        (0o177777, 0o77777),
        (0o177776, 0o77777),
    ] {
        let mut c = win(0o17, 0o2226, &words);
        c.write(REG_A, a);
        c.write(0o1740, pt);
        let oct314 = c.read(0o5764);
        let m = tsnexts(a, oct314, pt);
        for _ in 0..m.steps {
            c.step();
        }
        println!("TSNEXTS A={} PT={} -> NEXTU={} NEXTV={} A'={} steps={} Z={}", o(a as usize), o(pt as usize), o(m.nextu as usize), o(m.nextv as usize), o(m.a as usize), m.steps, o(c.read(REG_Z) as usize));
        assert_eq!(o(c.read(0o1473) as usize), o(m.nextu as usize), "TSNEXTS NEXTU a={a}");
        assert_eq!(o(c.read(0o1474) as usize), o(m.nextv as usize), "TSNEXTS NEXTV a={a}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TSNEXTS A a={a}");
        assert_eq!(c.read(REG_Z), 0o2232, "TSNEXTS Z a={a}");
        pin(&mut c, 0o2232, 0o34737); // CAF BIT10, NEVER executed
    }
}

#[test]
fn skippaxs_diff() {
    // SKIPPAXS @b16:0o2734 — CS RCSFLAGS / MASK BIT12 / ADS RCSFLAGS / TCF QRAXIS
    let words = [0o41262u16, 0o74740, 0o27262, 0o13630];
    let mut chk = win(0o16, 0o2734, &words);
    println!("SKIPPAXS SELFCHECK-OK words={} pool0o4740={} land0o3630={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4740) as usize), o(chk.read(0o3630) as usize));
    for rs in [0u16, 0o77777, 0o12345, 0o40000, 0o7400, 0o77777 ^ 0o4000] {
        let mut c = win(0o16, 0o2734, &words);
        c.write(0o1262, rs);
        let bit12 = c.read(0o4740);
        for _ in 0..4 {
            c.step();
        }
        let (a, stored, z) = skippaxs(rs, bit12);
        println!("SKIPPAXS RCS={} -> A={} RCS'={} Z={}", o(rs as usize), o(a as usize), o(stored as usize), o(z as usize));
        assert_eq!(o(c.read(REG_A) as usize), o(a as usize), "SKIPPAXS A r={rs}");
        assert_eq!(o(c.read(0o1262) as usize), o(stored as usize), "SKIPPAXS RCS r={rs}");
        assert_eq!(o(c.read(REG_Z) as usize), o(z as usize), "SKIPPAXS Z r={rs}");
        pin(&mut c, 0o3630, 0o41644); // QRAXIS CS PERROR, NEVER executed
    }
}

#[test]
fn dataout_diff() {
    // DATAOUT @b21:0o2224 — TS ALTM(special cell, invisible) / CAF BIT3 /
    // EXTEND / WOR CH14 / TCF TASKOVER
    let words = [0o54060u16, 0o34751, 0o6, 0o5014, 0o15261];
    let mut chk = win(0o21, 0o2224, &words);
    println!("DATAOUT SELFCHECK-OK words={} pool0o4751={} land0o5261={} ALTMcell0o60={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4751) as usize), o(chk.read(0o5261) as usize), o(chk.read(0o60) as usize));
    for a in [0o567u16, 0o40000, 0, 0o100000, 0o177777, 0o177776] {
        let mut c = win(0o21, 0o2224, &words);
        c.write(REG_A, a);
        let bit3 = c.read(0o4751);
        let m = dataout(a, bit3, 0); // NoPeriph: io ch 0o14 reads 0
        for _ in 0..m.steps {
            c.step();
        }
        println!("DATAOUT A={} -> A'={} steps={} clamped={} Z={} ALTM0o60={}", o(a as usize), o(m.a as usize), m.steps, m.clamped, o(c.read(REG_Z) as usize), o(c.read(0o60) as usize));
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DATAOUT A a={a}");
        assert_eq!(c.read(REG_Z), 0o5261, "DATAOUT Z a={a}");
        // sw-114: cell 0o60 (ALTM) is a plain Erasable cell in stock
        // (agc_engine.c FindMemoryWord :2444-2447, Assign :879-883): the
        // TS ALTM store is VISIBLE, holding OverflowCorrected(pre-arm A)
        // through the 15-bit word port — exactly the wr15 image the port
        // computes internally.
        assert_eq!(o(c.read(0o60) as usize), o(wr15(a) as usize), "DATAOUT ALTM 0o60 store a={a}");
        pin(&mut c, 0o5261, 0o10332); // TASKOVER CCS, NEVER executed
    }
}

#[test]
fn xmkrupt_diff() {
    // XMKRUPT @b7:0o2415 — CAF ZERO / TS RUPTREG1 / CAF BIT10 / TCF +4
    let words = [0o34755u16, 0o54070, 0o34742, 0o12424];
    let mut chk = win(0o7, 0o2415, &words);
    println!("XMKRUPT SELFCHECK-OK words={} pool0o4755={} pool0o4742={} land0o2424={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4755) as usize), o(chk.read(0o4742) as usize), o(chk.read(0o2424) as usize));
    for r1 in [0o7777u16, 0, 0o77777] {
        let mut c = win(0o7, 0o2415, &words);
        c.write(0o70, r1);
        let zero = c.read(0o4755);
        let bit10 = c.read(0o4742);
        for _ in 0..4 {
            c.step();
        }
        let m = xmkrupt(zero, bit10);
        println!("XMKRUPT R1={} -> R1'={} A={} Z={}", o(r1 as usize), o(m.ruptreg1 as usize), o(m.a as usize), o(c.read(REG_Z) as usize));
        assert_eq!(o(c.read(0o70) as usize), o(m.ruptreg1 as usize), "XMKRUPT R1 r={r1}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "XMKRUPT A r={r1}");
        assert_eq!(c.read(REG_Z), 0o2424, "XMKRUPT Z r={r1}");
        pin(&mut c, 0o2424, 0o55551); // TS TARG1, NEVER executed
    }
}
