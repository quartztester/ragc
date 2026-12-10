//! sw-67 (15-30 tier) ROM-differential tests: DRFDB, PACKOPTN, SPARCSIN,
//! NEEDLE11, SETCOARS. Each test seeds the ragc engine with the exact L131
//! rope words, runs the model's predicted step count, and asserts final
//! Z/A/Q/L + every visible sink cell against the port model.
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
fn run(c: &mut AgcCpu<'static>, n: u8) {
    for _ in 0..n {
        c.step();
    }
}

#[test]
fn drfdb_diff() {
    let words = [0o031343u16, 0o055600, 0o055601, 0o055620, 0o055621, 0o061554, 0o055602, 0o055603, 0o055622, 0o055623, 0o034755, 0o055604, 0o055605, 0o055624, 0o055625];
    for (dv, fl) in [
        (0o77777u16, 0o77776u16),
        (0o12345, 0o23456),
        (0o20000, 0o30000), // AD sum 0o50000 band 01 -> clamp +1
        (0o52525, 0o25252), // sum band 10 -> clamp -2
    ] {
        let mut c = win(0o20, 0o3656, &words);
        assert_eq!(c.read(0o3675), 0o000004, "DRFDB land pin");
        c.write(0o1343, dv);
        c.write(0o1554, fl);
        c.write(REG_Q, 0o15151);
        c.write(0o1603, 0o12321); // proves the clamp-skip leaves 0o1603 dead
        let m = drfdb(dv, fl, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "DRFDB {} {} final", o(dv as usize), o(fl as usize));
        for cell in [0o1600usize, 0o1601, 0o1620, 0o1621] {
            assert_eq!(c.read(cell), m.st_fire, "DRFDB {:o} fire", cell);
        }
        assert_eq!(c.read(0o1602), m.st_coast, "DRFDB coast");
        for cell in [0o1604usize, 0o1605, 0o1624, 0o1625] {
            assert_eq!(c.read(cell), m.st_dist, "DRFDB {:o} dist", cell);
        }
        if m.clamp {
            assert_eq!(c.read(0o1603), 0o12321, "DRFDB clamp skips 0o1603");
            for cell in [0o1622usize, 0o1623] {
                assert_eq!(c.read(cell), wr15(m.a_mid), "DRFDB {:o} clamped store", cell);
            }
        } else {
            for cell in [0o1603usize, 0o1622, 0o1623] {
                assert_eq!(c.read(cell), m.st_coast, "DRFDB {:o} coast2", cell);
            }
        }
    }
}

#[test]
fn packoptn_diff() {
    let words = [0o034755u16, 0o055144, 0o055145, 0o034737, 0o070077, 0o010000, 0o034745, 0o027145, 0o034753, 0o070102, 0o010000, 0o034750, 0o027145, 0o034750, 0o055143];
    for (f3, f6) in [
        (0o77777u16, 0o77777u16),
        (0o00000, 0o77777),
        (0o77777, 0o00000),
        (0o00000, 0o00000),
        (0o77400, 0o00377),
    ] {
        let mut c = win(0o15, 0o3374, &words);
        assert_eq!(c.read(0o3413), 0o033634, "PACKOPTN land pin");
        let (refsmw, bit7w, attflw, bit4w) = (c.read(0o4737), c.read(0o4745), c.read(0o4753), c.read(0o4750));
        c.write(0o77, f3);
        c.write(0o102, f6);
        c.write(0o1143, 0o11111);
        c.write(0o1144, 0o22222);
        c.write(0o1145, 0o33333); // seed DEAD under the early TS OPTION1+2
        c.write(REG_Q, 0o15151);
        let m = packoptn(f3, f6, refsmw, bit7w, attflw, bit4w, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "PACKOPTN f3={} f6={} final", o(f3 as usize), o(f6 as usize));
        assert_eq!(c.read(0o1143), m.st1143, "PACKOPTN st1143");
        assert_eq!(c.read(0o1144), m.st1144, "PACKOPTN st1144");
        assert_eq!(c.read(0o1145), m.st1145, "PACKOPTN st1145");
    }
}

#[test]
fn sparcsin_diff() {
    let words = [0o054021u16, 0o013671, 0o050000, 0o044734, 0o054021, 0o000006, 0o070000, 0o054141, 0o000006, 0o073717, 0o063716, 0o000006, 0o070141, 0o063715, 0o000006, 0o070141, 0o063714, 0o000006, 0o070141, 0o063713, 0o000006, 0o070021, 0o000002];
    for a in [0o12345u16, 0o17777, 0o00001, 0o20000] {
        let mut c = win(0o30, 0o3664, &words);
        let (d9, d7, d5, d3, d1) = (c.read(0o3717), c.read(0o3716), c.read(0o3715), c.read(0o3714), c.read(0o3713));
        c.write(REG_A, a);
        c.write(REG_Q, 0o15151);
        let m = sparcsin(a, d9, d7, d5, d3, d1, 0o15151);
        run(&mut c, m.steps);
        let (z, aa, q, l) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q), c.read(REG_L));
        assert_eq!((z, aa, q, l), (m.z, m.a, m.q, m.l), "SPARCSIN a={} final", o(a as usize));
        assert_eq!(c.read(0o141), wr15(m.st_tem1), "SPARCSIN tem1 (raw view check via wr15 idempotence)");
    }
}

#[test]
fn needle11_diff() {
    let words = [0o044755u16, 0o055760, 0o055761, 0o055762, 0o055763, 0o055764, 0o055765, 0o054050, 0o054051, 0o054052, 0o046245, 0o071262, 0o064752, 0o055262, 0o012456];
    for rc in [0o77777u16, 0o10404, 0o00000, 0o73567, 0o37771] {
        let mut c = win(0o20, 0o2350, &words);
        let (zeroword, sixw, bit2w) = (c.read(0o4755), c.read(0o6245), c.read(0o4752));
        c.write(0o1262, rc);
        c.write(REG_Q, 0o15151);
        let m = needle11(zeroword, sixw, rc, bit2w, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "NEEDLE11 rc={} final", o(rc as usize));
        for cell in [0o1760usize, 0o1761, 0o1762, 0o1763, 0o1764, 0o1765] {
            assert_eq!(c.read(cell), m.st1760, "NEEDLE11 {:o} ts walk", cell);
        }
        assert_eq!(c.read(0o1262), m.st_rcs, "NEEDLE11 rcs store");
    }
}

#[test]
fn setcoars_diff() {
    let words = [0o034750u16, 0o000006, 0o002012, 0o010000, 0o000002, 0o044746, 0o000006, 0o003012, 0o044742, 0o000006, 0o003014, 0o044755, 0o054047, 0o034750, 0o000006, 0o005012, 0o041035, 0o073200, 0o027035, 0o041300, 0o074746, 0o027300, 0o041277, 0o074750, 0o027277];
    for (ch12, ch14, d, i33, i30) in [
        (0o00012u16, 0o00033u16, 0o12345u16, 0o24671u16, 0o00001u16),
        (0o00000, 0o00033, 0o12345, 0o24671, 0o00001),
        (0o77777, 0o00033, 0o12345, 0o24671, 0o00001),
        (0o00000, 0o77400, 0o37400, 0o07777, 0o20000),
    ] {
        let mut c = win(0o7, 0o3135, &words);
        assert_eq!(c.read(0o3166), 0o044747, "SETCOARS land pin");
        let (bit4w, octwin, bit6w, bit10w) = (c.read(0o4750), c.read(0o3200), c.read(0o4746), c.read(0o4742));
        c.write_io(0o12, ch12);
        c.write_io(0o14, ch14);
        let (io12v, io14v) = (c.read_io(0o12), c.read_io(0o14));
        c.write(0o1035, d);
        c.write(0o1300, i33);
        c.write(0o1277, i30);
        c.write(0o47, 0o07777); // GYROCMD: invisible window, seed only
        c.write(REG_Q, 0o15151);
        let m = setcoars(bit4w, io12v, io14v, d, i33, i30, octwin, bit6w, bit10w, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "SETCOARS ch12={} final", o(ch12 as usize));
        assert_eq!(c.read_io(0o12), m.ch12, "SETCOARS ch12 wb");
        assert_eq!(c.read_io(0o14), m.ch14, "SETCOARS ch14 wb");
        assert_eq!(c.read(0o1035), m.st1035, "SETCOARS dsptab");
        assert_eq!(c.read(0o1300), m.st1300, "SETCOARS imodes33");
        assert_eq!(c.read(0o1277), m.st1277, "SETCOARS imodes30");
    }
}
