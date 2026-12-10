//! sw-66 ROM-differential tests, real-logic tier batch 35.
//! Each port runs the ragc engine through the SAME seeded state; the port's
//! pure model must reproduce Z/Q/A and every touched cell. Landing words
//! are pinned (raw 12-bit data fields), NEVER executed.
use agc_sw_support::{itseven, itswtlst, jamproc, jamterm, lunsfchk, oponly, norrgmon};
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

fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.write_io(0o7, 0o000100);
        c.write(0o4, (bank - 0o10) << 10);
    } else if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn eq(c: &mut AgcCpu<'static>, cell: usize, want: u16, tag: &str) {
    assert_eq!(
        o(c.read(cell) as usize),
        o(want as usize),
        "{tag} cell {} want {}",
        o(cell),
        o(want as usize)
    );
}

fn ioeq(c: &mut AgcCpu<'static>, ch: usize, want: u16, tag: &str) {
    assert_eq!(
        o(c.read_io(ch) as usize),
        o(want as usize),
        "{tag} io ch {:o} want {}",
        ch,
        o(want as usize)
    );
}

#[test]
fn itseven_diff() {
    // CA TEMPSWCH / TS GOLOC+2 / NDX TEMP2G / CA SIZETAB(fold) / AD x3 /
    // TS POINTER / TCF CONTBL2. 9 steps; clamp leg (band-10 raw A at the
    // POINTER TS) 8 steps, Z own+2.
    let words = [
        0o030157u16, 0o054707, 0o050155, 0o032002, 0o060154, 0o060154, 0o060154, 0o054156,
        0o013666,
    ];
    for (tag, idx, tphs, steps) in
        [("idx11", 0o011u16, 0o000100u16, 9u8), ("idx0", 0o000, 0o000100, 9), ("clamp", 0o011, 0o30000, 8)]
    {
        let mut c = win(0o1, 0o3753, &words);
        assert_eq!(c.read(0o3666), 0o000006, "ITSEVEN CONTBL2 landing pin");
        c.write(0o157, 0o12345);
        c.write(0o155, idx);
        c.write(0o154, tphs);
        c.write(0o156, 0o05252);
        c.write(REG_Q, 0o15151);
        let sizetabw = c.read(0o2002 + idx as usize) as u16;
        let m = itseven(0o12345, idx, tphs, sizetabw, 0o15151);
        assert_eq!(m.steps, steps, "ITSEVEN {tag} steps");
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, "ITSEVEN Z");
        eq(&mut c, REG_A, m.a, "ITSEVEN A");
        eq(&mut c, REG_L, 0, "ITSEVEN L untouched");
        eq(&mut c, REG_Q, m.q, "ITSEVEN Q");
        eq(&mut c, 0o707, m.st707, "ITSEVEN GOLOC+2");
        eq(&mut c, 0o156, m.st156, "ITSEVEN POINTER");
        eq(&mut c, m.cell, sizetabw, "ITSEVEN folded SIZETAB cell readback");
    }
}

#[test]
fn itswtlst_diff() {
    // CS GOLOC+1 / TS GOLOC+1 / NDX POINTER / CA PRDTTAB(fold) / TCF raw
    // 0o3575. 5 steps.
    let words = [0o040706u16, 0o054706, 0o050156, 0o032000, 0o013575];
    for (g, idx) in [(0o24671u16, 0o5u16), (0o00002u16, 0o2)] {
        let mut c = win(0o1, 0o3742, &words);
        assert_eq!(c.read(0o3575), 0o010000, "ITSWTLST TIMETEST landing pin");
        c.write(0o706, g);
        c.write(0o156, idx);
        c.write(REG_Q, 0o15151);
        let prdttabw = c.read(0o2000 + idx as usize) as u16;
        let m = itswtlst(g, idx, prdttabw, 0o15151);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, "ITSWTLST Z");
        eq(&mut c, REG_A, m.a, "ITSWTLST A");
        eq(&mut c, REG_Q, m.q, "ITSWTLST Q");
        eq(&mut c, 0o706, m.st706, "ITSWTLST GOLOC+1 store");
        eq(&mut c, m.cell, prdttabw, "ITSWTLST folded PRDTTAB cell readback");
    }
}

#[test]
fn oponly_diff() {
    // CAF BIT4 / EXT RAND ch0o12 / CCS A / TCF / CAF IMUSEBIT / MASK
    // FLAGWRD0 / CCS A / TCF / TC CAGESUB2. ext-RAND: no io writeback.
    let words = [
        0o034750u16, 0o000006, 0o002012, 0o010000, 0o012374, 0o034744, 0o070074, 0o010000,
        0o012374, 0o002746,
    ];
    for (f0, ch, steps) in
        [(0o00000u16, 0o00010u16, 5u8), (0o077777u16, 0o00040, 8), (0o00000u16, 0o00040, 8)]
    {
        let mut c = win(0o6, 0o2347, &words);
        assert_eq!(c.read(0o2374), 0o031300, "OPONLY C33TEST landing pin");
        assert_eq!(c.read(0o2746), 0o041277, "OPONLY CAGESUB2 landing pin");
        c.write(0o74, f0);
        c.write_io(0o12, ch);
        c.write(REG_Q, 0o15151);
        let bit4w = c.read(0o4750) as u16;
        let imusew = c.read(0o4744) as u16;
        let m = oponly(bit4w, imusew, f0, ch, 0o15151);
        assert_eq!(m.steps, steps, "OPONLY f0={f0:o} ch={ch:o} steps");
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, "OPONLY Z");
        eq(&mut c, REG_A, m.a, "OPONLY A");
        eq(&mut c, REG_Q, m.q, "OPONLY Q");
        ioeq(&mut c, 0o12, ch, "OPONLY ch0o12 untouched (ext-RAND no writeback)");
    }
}

#[test]
fn norrgmon_diff() {
    // CA RADMODES / MASK AUTOMBIT / CCS A / NOOP(TCF own+1) / EXT WOR ch0o12
    // / TCF ENDRRMON. Zero arm skips the NOOP: 6 steps vs 7.
    let words = [0o030110u16, 0o074752, 0o010000, 0o013132, 0o000006, 0o005012, 0o013140];
    for (rm, ch, steps) in
        [(0o00002u16, 0o00040u16, 7u8), (0o00000u16, 0o00040, 6), (0o00002u16, 0o00000, 7)]
    {
        let mut c = win(0o6, 0o3126, &words);
        assert_eq!(c.read(0o3140), 0o030034, "NORRGMON ENDRRMON landing pin");
        c.write(0o110, rm);
        c.write_io(0o12, ch);
        c.write(REG_Q, 0o15151);
        let autom = c.read(0o4752) as u16;
        let m = norrgmon(rm, autom, ch, 0o15151);
        assert_eq!(m.steps, steps, "NORRGMON rm={rm:o} ch={ch:o} steps");
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, "NORRGMON Z");
        eq(&mut c, REG_A, m.a, "NORRGMON A");
        eq(&mut c, REG_Q, m.q, "NORRGMON Q");
        ioeq(&mut c, 0o12, m.ch12, "NORRGMON ch0o12 WOR writeback");
    }
}

#[test]
fn lunsfchk_diff() {
    // CS FLAGWRD8 / MASK SURFFBIT / CCS A / INCR Q / TC Q (park 0o2675,
    // raw land Z=2). Positive 5 steps, zero skips INCR: 4.
    let words = [0o040104u16, 0o074744, 0o010000, 0o024002, 0o000002];
    for (w8, steps) in [(0o00000u16, 5u8), (0o077777u16, 4)] {
        let mut c = win(0o24, 0o2670, &words);
        c.write(0o104, w8);
        c.write(REG_Q, 0o12345);
        let surff = c.read(0o4744) as u16;
        let m = lunsfchk(w8, surff, 0o12345);
        assert_eq!(m.steps, steps, "LUNSFCHK w8={w8:o} steps");
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, "LUNSFCHK Z raw land");
        eq(&mut c, REG_A, m.a, "LUNSFCHK A");
        eq(&mut c, REG_Q, m.q, "LUNSFCHK Q park");
    }
}

#[test]
fn jamproc_diff() {
    // CAF PINSUPBT / EXT WRITE SUPERBNK / CAF 33DEC / TS REQRET(k 0o1012) /
    // CS VD1(pool 0o4360) / TS DSPCOUNT / TC POSTJUMP parks 0o4253.
    let words = [
        0o034201u16, 0o000006, 0o001007, 0o034254, 0o055012, 0o044360, 0o054776, 0o004635,
    ];
    let mut c = win(0o2, 0o4243, &words);
    assert_eq!(c.read(0o4635), 0o056002, "JAMPROC POSTJUMP landing pin");
    c.write(0o1012, 0o12321);
    c.write(0o776, 0o23232);
    c.write(REG_Q, 0o15151);
    let pins = c.read(0o4201) as u16;
    let dec33 = c.read(0o4254) as u16;
    let vd1 = c.read(0o4360) as u16;
    let m = jamproc(pins, dec33, vd1, 0o15151);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "JAMPROC Z");
    eq(&mut c, REG_A, m.a, "JAMPROC A");
    eq(&mut c, REG_Q, m.q, "JAMPROC Q park");
    eq(&mut c, 0o1012, m.st1012, "JAMPROC REQRET");
    eq(&mut c, 0o776, m.st776, "JAMPROC DSPCOUNT");
}

#[test]
fn jamterm_diff() {
    // Same body with CAF 34DEC (pool 0o4242), TC own 0o4240 parks 0o4241.
    let words = [
        0o034201u16, 0o000006, 0o001007, 0o034242, 0o055012, 0o044360, 0o054776, 0o004635,
    ];
    let mut c = win(0o2, 0o4231, &words);
    assert_eq!(c.read(0o4635), 0o056002, "JAMTERM POSTJUMP landing pin");
    c.write(0o1012, 0o12321);
    c.write(0o776, 0o23232);
    c.write(REG_Q, 0o15151);
    let pins = c.read(0o4201) as u16;
    let dec34 = c.read(0o4242) as u16;
    let vd1 = c.read(0o4360) as u16;
    let m = jamterm(pins, dec34, vd1, 0o15151);
    for _ in 0..m.steps {
        c.step();
    }
    eq(&mut c, REG_Z, m.z, "JAMTERM Z");
    eq(&mut c, REG_A, m.a, "JAMTERM A");
    eq(&mut c, REG_Q, m.q, "JAMTERM Q park");
    eq(&mut c, 0o1012, m.st1012, "JAMTERM REQRET");
    eq(&mut c, 0o776, m.st776, "JAMTERM DSPCOUNT");
}
