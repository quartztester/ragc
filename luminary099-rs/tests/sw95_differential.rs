//! sw-95 batch-64 differential: SUPDACAL (bank2 fixed, probe-traced),
//! LAST, SETINFL, ZONE1.  All decodes come from the engine probe
//! (sw95_probe trace, ragc disasm table sw-92 authority), never PAL text.

use agc_sw_support::{last, setinfl, supdacal, zone1};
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
fn o(v: usize) -> String { format!("0o{:o}", v) }
fn win(fb: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, fb << 10);
    for (i, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + i), *w, "SELFCHECK 0o{:o}", entry as usize + i);
    }
    c
}
fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN 0o{:o}", cell);
}

#[test]
fn supdacal_diff() {
    // SUPDACAL @bank2:0o4651..0o4673 (probe word-dump, SELFCHECK below).
    const W: [u16; 19] = [0o54135, 0o56004, 0o000006, 0o004007, 0o56135, 0o75012,
                          0o56001, 0o000004, 0o000006, 0o001007, 0o50001, 0o32000,
                          0o56135, 0o000006, 0o001007, 0o000003, 0o54004, 0o30135,
                          0o000002];
    // (fcad, l_sup, oldfbank, sb0)
    for (tag, fcad, lsup, ofb, sb0) in [
        ("fb12/rel5",  0o12005u16, 0o000000u16, 0o00u16, 0o100u16),
        ("latch-on",   0o000077,   0o000100,    0o12,    0o000),
        ("full-adr",   0o171777,   0o000040,    0o05,    0o000),
        ("rel0",       0o000000,   0o000000,    0o15,    0o100),
    ] {
        let mut c = cpu();
        for (i, w) in W.iter().enumerate() {
            assert_eq!(c.read(0o4651 + i), *w, "SELFCHECK 0o{:o}", 0o4651 + i);
        }
        // sw-111: ch7 program/seed writes never reach the latch
        // (agc_engine.c:3482 mirror); superbank is strap-only
        // (agc_engine_init.c strap reset path).
        c.superbank_strap((sb0 & 0o100) != 0);
        c.write(REG_A, fcad);
        c.write(REG_L, lsup);
        c.write(0o4, ofb << 10);
        // Engine fetch pre-read: fbank = fcad bank bits, latch = l_sup bit 0o100.
        let fb = (fcad & 0o76000) >> 10;
        let rel = fcad & c.read(0o5012);
        let mut c2 = cpu();
        c2.superbank_strap((lsup & 0o100) != 0);
        c2.write(0o4, fb << 10);
        let data = c2.read(0o2000 + rel as usize);
        let m = supdacal(c.read(REG_A), c.read(REG_L), c.read(0o4),
                         c.read_io(0o7) & 0o160, c.read(0o5012), data);
        c.update_pc(0o4651);
        for _ in 0..m.steps {
            c.step();
        }
        println!("SUPDACAL {}: A'={} L'={} Z'={} Q'={} mp={} fb'={} io7'={}",
            tag, o(c.read(REG_A) as usize), o(c.read(REG_L) as usize),
            o(c.read(REG_Z) as usize), o(c.read(REG_Q) as usize),
            o(c.read(0o135) as usize), o(c.read(0o4) as usize), o(c.read_io(0o7) as usize));
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "{} Z", tag);
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "{} Q", tag);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "{} A data={:o}", tag, data);
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "{} L", tag);
        assert_eq!(o(c.read(0o135) as usize), o(m.mptemp as usize), "{} MPTEMP", tag);
        assert_eq!(o(c.read(0o4) as usize), o(m.fbank_st as usize), "{} FBANK", tag);
        // sw-111: ch7 read-back is the strap latch, invariant across
        // the routine (agc_engine.c:3482).
        assert_eq!(c.read_io(0o7), if (sb0 & 0o100) != 0 { 0o100 } else { 0 }, "{} io7", tag);
    }
}

#[test]
fn last_diff() {
    // LAST @fb16:0o3331..0o3336: CS PBIT / MASK RCSFLAGS / TS RCSFLAGS /
    // CS EDOTP / EXTEND / MP 1/ANETP; fall 0o3337 (DAS 0o20001, pin only).
    const W: [u16; 6] = [0o44742, 0o71262, 0o55262, 0o41427, 0o000006, 0o71550];
    for (rcs, edotp, anetp) in [
        (0o000000u16, 0o000000u16, 0o000000u16),
        (0o001234u16, 0o000001u16, 0o001616u16),
        (0o007777u16, 0o037777u16, 0o077777u16),
    ] {
        let mut c = win(0o16, 0o3331, &W);
        pin(&mut c, 0o3337, 0o20001);
        c.write(0o1262, rcs);
        c.write(0o1427, edotp);
        c.write(0o1550, anetp);
        let m = last(c.read(0o1262), c.read(0o1427),
                     c.read(0o1550) & 0x7FFF, c.read(0o4742));
        c.update_pc(0o3331);
        for _ in 0..m.steps {
            c.step();
        }
        let tag = o(rcs as usize);
        println!("LAST rcs={}: A'={} L'={} Z'={} rcs'={}", tag,
            o(c.read(REG_A) as usize), o(c.read(REG_L) as usize),
            o(c.read(REG_Z) as usize), o(c.read(0o1262) as usize));
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "{} Z", tag);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "{} A", tag);
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "{} L", tag);
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcsflags_st as usize), "{} RCSFLAGS", tag);
    }
}

#[test]
fn setinfl_diff() {
    // SETINFL @fb5:0o2727..0o2731: CS INTFLBIT / MASK FLGWRD10 / TS FLGWRD10;
    // fall 0o2732 (CA 0o33375, pin only).
    const W: [u16; 3] = [0o44736, 0o70106, 0o54106];
    for flg in [0o000000u16, 0o0015777, 0o0000777] {
        let mut c = win(0o5, 0o2727, &W);
        pin(&mut c, 0o2732, 0o33375);
        c.write(0o106, flg);
        let m = setinfl(c.read(0o106), c.read(0o4736));
        c.update_pc(0o2727);
        for _ in 0..m.steps {
            c.step();
        }
        let tag = o(flg as usize);
        println!("SETINFL flg={}: A'={} Z'={} flg'={}", tag,
            o(c.read(REG_A) as usize), o(c.read(REG_Z) as usize), o(c.read(0o106) as usize));
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "{} Z", tag);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "{} A", tag);
        assert_eq!(o(c.read(0o106) as usize), o(m.flgwr10_st as usize), "{} FLGWRD10", tag);
    }
}

#[test]
fn zone1_diff() {
    // ZONE1 @fb17:0o3615..0o3625: EXT / INDEX ADRSDIF1(1745) / SU AXISDIST /
    // EXT / INDEX ADRSDIF2(1743) / MP ACCFCTZ1(1574) / DDOUBL / DDOUBL /
    // DXCH HH(1746/1747); fall 0o3626 (CA 0o31741, pin only).
    const W: [u16; 9] = [0o000006, 0o51745, 0o61604, 0o000006, 0o51743, 0o71574,
                         0o20001, 0o20001, 0o53747];
    // (a_in, dif1, dif2, axdist@folded, accfctz@folded, hh1, hh2)
    for (tag, ain, dif1, dif2, axv, cfv, hh1, hh2) in [
        ("zero",    0o000000u16, 0o000000u16, 0o000000u16, 0o000001u16, 0o000001u16, 0o000000u16, 0o000000u16),
        ("mix",     0o012345,    0o000001,    0o000002,    0o000777,    0o001616,    0o010000,    0o000002),
        ("neg-a",   0o177777,    0o000000,    0o000000,    0o000002,    0o000002,    0o000001,    0o000001),
        ("fold-ew", 0o000010,    0o077776,    0o077775,    0o000004,    0o000010,    0o077777,    0o007777),
    ] {
        let mut c = win(0o17, 0o3615, &W);
        pin(&mut c, 0o3626, 0o31741);
        c.write(REG_A, ain);
        c.write(0o1745, dif1);
        c.write(0o1743, dif2);
        // independently derived folds (end-around 15-bit, per sw-84)
        let mut r1 = 0o61604u32 + dif1 as u32;
        if r1 & 0o100000 != 0 { r1 += 1; }
        let su_k = (r1 & 0o77777) as u16 & 0o1777;
        let mut r2 = 0o71574u32 + dif2 as u32;
        if r2 & 0o100000 != 0 { r2 += 1; }
        let mp_k = (r2 & 0o77777) as u16 & 0o7777;
        c.write(su_k as usize, axv);
        c.write(mp_k as usize, cfv);
        c.write(0o1746, hh1);
        c.write(0o1747, hh2);
        let m = zone1(c.read(REG_A), c.read(0o1745), c.read(0o1743),
                      c.read(su_k as usize), c.read(mp_k as usize) & 0x7FFF,
                      c.read(0o1746), c.read(0o1747));
        assert_eq!(o(m.su_k as usize), o(su_k as usize), "{} su_k fold", tag);
        assert_eq!(o(m.mp_k as usize), o(mp_k as usize), "{} mp_k fold", tag);
        c.update_pc(0o3615);
        for _ in 0..m.steps {
            c.step();
        }
        println!("ZONE1 {}: A'={} L'={} Z'={} hh1'={} hh2'={}", tag,
            o(c.read(REG_A) as usize), o(c.read(REG_L) as usize),
            o(c.read(REG_Z) as usize), o(c.read(0o1746) as usize), o(c.read(0o1747) as usize));
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "{} Z", tag);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "{} A", tag);
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "{} L", tag);
        assert_eq!(o(c.read(0o1746) as usize), o(m.hh1_st as usize), "{} HH1", tag);
        assert_eq!(o(c.read(0o1747) as usize), o(m.hh2_st as usize), "{} HH2", tag);
    }
}
