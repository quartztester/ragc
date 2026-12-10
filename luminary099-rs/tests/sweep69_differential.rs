//! sw-69 differential test: OLDDATA / FUNCT3 / DEBIT engine walks
//! (branch sw-69-logic38). Each vector runs the ragc engine over the pinned
//! ROM window and asserts the agc-sw-support port model reproduces every
//! engine-observable: A/L/Q/Z, step count, and every sink cell store.
use agc_sw_support::{debit, funct3, olddata};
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
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK cell 0o{:o} want 0o{:o} got 0o{:o}", cell, *w, c.read(cell));
    }
    c.update_pc(entry);
    c
}

const OLDDATA: [u16; 17] = [0o032001,0o000006,0o071711,0o020001,0o061713,0o055713,0o034755,0o027712,0o034733,0o064753,0o061713,0o055713,0o034755,0o064733,0o061712,0o055712,0o013047];
const FUNCT3: [u16; 26] = [0o031745,0o000006,0o073242,0o053746,0o030001,0o000006,0o073242,0o027746,0o054001,0o013264,0o027745,0o000006,0o031742,0o021746,0o031745,0o000006,0o071743,0o021737,0o031746,0o000006,0o071743,0o027737,0o054001,0o013302,0o027736,0o031741];
const DEBIT: [u16; 19] = [0o064753,0o000004,0o054063,0o034762,0o054061,0o050063,0o027777,0o054001,0o034755,0o000006,0o010061,0o052062,0o050061,0o030074,0o054001,0o050062,0o044735,0o000002,0o000004];

#[test]
fn olddata_diff() {
    for (altrate, altsv, altsv1) in [
        (0o000010u16, 0o012345u16, 0o000421u16),
        (0o000010, 0o77776, 0o77777),
        (0o77770, 0o00000, 0o00000),
        (0o000001, 0o40000, 0o77777),
    ] {
        let mut c = win(0o21, 0o2263, &OLDDATA);
        let (atoaw, posmaxw, onew, zerow, tcfw) =
            (c.read(0o2001), c.read(0o4733), c.read(0o4753), c.read(0o4755), c.read(0o2303));
        c.write(0o1711, altrate); c.write(0o1712, altsv); c.write(0o1713, altsv1);
        c.write(REG_L, 0o31313);
        c.write(REG_Q, 0o15151);
        let out = olddata(altrate, altsv, altsv1, atoaw, posmaxw, onew, zerow, tcfw, c.read(REG_L), c.read(REG_Q));
        for _ in 0..out.steps {
            c.step();
        }
        let (z, a, l, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        assert_eq!(out.a, a, "olddata {:06o}/{:06o}/{:06o} A got {:06o}/{:04X} want {:06o}/{:04X} (z {:06o})",
            altrate, altsv, altsv1, a, a, out.a, out.a, z);
        assert_eq!(out.l, l, "olddata L got {:06o}/{:04X} want {:06o}/{:04X}", l, l, out.l, out.l);
        assert_eq!(out.q, q, "olddata Q");
        assert_eq!(out.z, z, "olddata {:06o}/{:06o}/{:06o} Z got {:06o}/{:04X} want {:06o}", altrate, altsv, altsv1, z, z, out.z);
        assert_eq!(out.st_altsave1, c.read(0o1713), "olddata ALTSAVE+1 store");
        assert_eq!(out.st_altsave, c.read(0o1712), "olddata {:06o}/{:06o}/{:06o} ALTSAVE store got {:06o}", altrate, altsv, altsv1, c.read(0o1712));
        assert_eq!(0o1551 & 0o7777, c.read(0o2001) & 0o7777, "olddata ATOA seed stable");
    }
}

#[test]
fn funct3_diff() {
    for (a2h, a2l, k2h, k2l, acen, lseed) in [
        (0o010000u16, 0o000001u16, 0o000020u16, 0o000021u16, 0o000005u16, 0o012345u16),
        (0o40000, 0o40000, 0o000010, 0o000001, 0o77777, 0o40000),
        (0o00000, 0o00000, 0o00000, 0o00000, 0o00000, 0o00000),
    ] {
        let mut c = win(0o21, 0o3251, &FUNCT3);
        let (neg13w, tcfw) = (c.read(0o3242), c.read(0o3300));
        c.write(0o1745, a2h); c.write(0o1746, a2l);
        c.write(0o1741, k2h); c.write(0o1742, k2l);
        c.write(0o1743, acen);
        c.write(REG_L, lseed);
        c.write(REG_Q, 0o15151);
        let out = funct3(a2h, a2l, k2h, k2l, acen, c.read(0o1736), c.read(0o1737), neg13w, tcfw, c.read(REG_Q));
        for _ in 0..out.steps {
            c.step();
        }
        let (z, a, l) = (c.read(REG_Z), c.read(REG_A), c.read(REG_L));
        assert_eq!(out.a, a, "funct3 a2 {:06o},{:06o} A got {:06o}/{:04X} want {:06o}/{:04X} (z {:06o})",
            a2h, a2l, a, a, out.a, out.a, z);
        assert_eq!(out.l, l, "funct3 L got {:06o}/{:04X} want {:06o}/{:04X}", l, l, out.l, out.l);
        assert_eq!(out.z, z, "funct3 Z got {:06o} want {:06o}", z, out.z);
        assert_eq!(out.q, c.read(REG_Q), "funct3 Q");
        assert_eq!(out.st_a2c_h, c.read(0o1745), "funct3 A2CENTRAL hi store");
        assert_eq!(out.st_a2c_l, c.read(0o1746), "funct3 A2CENTRAL lo store");
        assert_eq!(out.st_k2t_h, c.read(0o1736), "funct3 K2THETA hi store");
        assert_eq!(out.st_k2t_l, c.read(0o1737), "funct3 K2THETA lo store");
        assert_eq!(k2h, c.read(0o1741), "funct3 K2CENTRAL hi untouched");
        assert_eq!(k2l, c.read(0o1742), "funct3 K2CENTRAL lo untouched");
        assert_eq!(acen, c.read(0o1743), "funct3 ACENTRAL untouched");
    }
}

#[test]
fn debit_diff() {
    for (qseed, alias1541) in [
        (0o05541u16, 0o01713u16),
        (0o05541, 0o77776),
    ] {
        let mut c = win(0o2, 0o5522, &DEBIT);
        c.write(REG_Q, qseed);
        c.write(REG_A, qseed); // caller: CA Q
        c.write(0o1541, alias1541);
        c.write(0o74, 0o42424); c.write(0o75, 0o42425); c.write(0o76, 0o42426);
        c.write(REG_L, 0o31313);
        let out = debit(qseed, c.read(0o4753), c.read(0o4762), c.read(0o4755),
            c.read(0o5541), c.read(0o62), c.read(0o415), c.read(0o4721));
        assert_eq!(0o05541, out.ca_cell, "debit folded CA cell");
        assert_eq!(0o00415, out.ads_cell, "debit folded ADS cell");
        assert_eq!(0o04721, out.cs_cell, "debit folded CS cell");
        for _ in 0..18 {
            c.step();
        }
        let (z, a, l, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        assert_eq!(out.a, a, "debit q {:06o} A got {:06o}/{:04X} want {:06o}/{:04X} (z {:06o})",
            qseed, a, a, out.a, out.a, z);
        assert_eq!(out.l, l, "debit L got {:06o}/{:04X} want {:06o}/{:04X}", l, l, out.l, out.l);
        assert_eq!(out.z, z, "debit Z got {:06o} want {:06o}", z, out.z);
        assert_eq!(out.q, q, "debit Q park got {:06o} want {:06o}", q, out.q);
        assert_eq!(out.st_itemp1, c.read(0o61), "debit ITEMP1 store");
        assert_eq!(out.st_itemp2, c.read(0o62), "debit ITEMP2 store");
        assert_eq!(out.st_itemp3, c.read(0o63), "debit ITEMP3 store");
    }
}

const TDISPSET: [u16; 21] = [0o031642,0o000006,0o074750,0o053476,0o035014,
    0o054003,0o031470,0o024006,0o024006,0o061642,0o000006,0o073711,0o063706,
    0o064735,0o054001,0o040001,0o060001,0o063710,0o064733,0o055666,0o041666];
#[test]
fn tdispset_diff() {
    let mut c = win(0o31, 0o3643, &TDISPSET);
    let out = agc_sw_support::tdispset(c.read(0o1642), c.read(0o4750),
        c.read(0o5014), c.read(0o1470), c.read(0o3476), c.read(0o3477),
        c.read(0o3711), c.read(0o3706), c.read(0o4735), c.read(0o3710),
        c.read(0o4733), c.read(6));
    for _ in 0..19 { c.step(); }
    assert_eq!(out.a13, c.read(REG_A), "tdispset A at word idx18 got {:06o}/{:04X} want {:06o}/{:04X}", c.read(REG_A), c.read(REG_A), out.a13, out.a13);
    for _ in 0..2 { c.step(); }
    let (z, a, l) = (c.read(REG_Z), c.read(REG_A), c.read(REG_L));
    println!("TDISPSET a {:06o}/{:04X} l {:06o}/{:04X} z {:06o}/{:04X}", a, a, l, l, z, z);
    assert_eq!(out.a, a, "tdispset A got {:06o}/{:04X} want {:06o}/{:04X} (z {:06o})", a, a, out.a, out.a, z);
    assert_eq!(out.l, l, "tdispset L got {:06o}/{:04X} want {:06o}/{:04X}", l, l, out.l, out.l);
    assert_eq!(out.z, z, "tdispset Z got {:06o} want {:06o}", z, out.z);
    assert_eq!(out.st4001, c.read(REG_L), "tdispset TS 4001 alias-L store");
}
