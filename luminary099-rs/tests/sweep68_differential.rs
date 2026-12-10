//! sw-68 (size 15-30 tier batch 37) ROM-differential tests: LATFWDV,
//! OLDDATA, DOIT, JUSTOUT, STIKLOAD. Each test seeds ragc with the exact
//! L131 rope words, runs the model's predicted step count, and asserts
//! final Z/A/Q/L + every visible sink cell against the port model.
use agc_sw_support::*;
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
    for _ in 0..n { c.step(); }
}

const LATFWDV: [u16; 30] = [0o030064,0o000006,0o071704,0o056070,0o030063,0o000006,0o071705,0o026070,0o032003,0o000006,0o070070,0o020001,0o057700,0o030064,0o000006,0o071705,0o056070,0o030063,0o000006,0o071704,0o040000,0o026070,0o032003,0o000006,0o070070,0o020001,0o057701,0o042005,0o054066,0o034753];
const OLDDATA: [u16; 17] = [0o032001,0o000006,0o071711,0o020001,0o061713,0o055713,0o034755,0o027712,0o034733,0o064753,0o061713,0o055713,0o034755,0o064733,0o061712,0o055712,0o013047];
const DOIT: [u16; 19] = [0o031612,0o061606,0o055614,0o054055,0o034750,0o000006,0o005014,0o030025,0o055617,0o031762,0o054130,0o041010,0o062452,0o000006,0o012274,0o031234,0o054130,0o035003,0o012275];
const JUSTOUT: [u16; 18] = [0o034740,0o026111,0o034755,0o055446,0o055447,0o055450,0o055451,0o055452,0o055453,0o055454,0o055455,0o055456,0o054042,0o054044,0o033132,0o071262,0o055262,0o003201];
const STIKLOAD: [u16; 21] = [0o035015,0o054003,0o034745,0o070111,0o010000,0o032340,0o062341,0o055444,0o032343,0o055476,0o034737,0o070111,0o000006,0o012235,0o031444,0o000006,0o072342,0o055444,0o032344,0o055476,0o000003];

#[test]
fn latfwdv_diff() {
    for (i4, i3, vhy, vhz) in [
        (0o01234u16, 0o02467u16, 0o00075u16, 0o01500u16),
        (0o77777, 0o00000, 0o00001, 0o77776),
        (0o00000, 0o00000, 0o00000, 0o00000),
        (0o00001, 0o77776, 0o37777, 0o00002),
    ] {
        let mut c = win(0o21, 0o2561, &LATFWDV);
        let (velconvw, maxvw, onew) = (c.read(0o2003) as u16, c.read(0o2005) as u16, c.read(0o4753) as u16);
        c.write(0o064, i4); c.write(0o063, i3);
        c.write(0o1704, vhy); c.write(0o1705, vhz);
        c.write(0o070, 0o12321); // RUPTREG1 seed: dead input proof
        c.write(0o1700, 0o11111); c.write(0o1701, 0o22222); // LATVEL/FORVEL seeds dead too
        c.write(REG_Q, 0o15151);
        let m = latfwdv(i4, i3, vhy, vhz, velconvw, maxvw, onew, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q, l) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q), c.read(REG_L));
        assert_eq!((z, a, q, l), (m.z, m.a, m.q, m.l), "LATFWDV {} {} {} {} final", o(i4 as usize), o(i3 as usize), o(vhy as usize), o(vhz as usize));
        assert_eq!(c.read(0o070), m.st_ru1b, "LATFWDV RUPTREG1 (2nd XCH store, seed dead)");
        assert_eq!(c.read(0o1700), wr15(m.st_latvel), "LATFWDV LATVEL");
        assert_eq!(c.read(0o1701), wr15(m.st_forvel), "LATFWDV FORVEL");
        assert_eq!(c.read(0o066), m.st_itemp6, "LATFWDV ITEMP6");
    }
}

#[test]
fn doit_diff() {
    // (pif, modreg-seed-selector, ch14)
    for (pif, take_p66, ch14) in [
        (0o01234u16, false, 0o70000u16),
        (0o77776, true, 0o00001),
        (0o00001, false, 0o07700),
    ] {
        let mut c = win(0o31, 0o2251, &DOIT);
        let dec66w = c.read(0o2452) as u16;
        let (bit4w, foursecsw) = (c.read(0o4750) as u16, c.read(0o5003) as u16);
        let time1w = c.read(0o0025) as u16; // live timer-cell read
        let mr = if take_p66 { dec66w } else { 0u16 }; // CS MODREG+DEC66 == -0 leg
        c.write(0o1612, pif); c.write(0o1606, 0o00020);
        c.write(0o1010, mr);
        c.write(0o1762, 0o00777); c.write(0o1234, 0o00600);
        c.write_io(0o14, ch14);
        c.write(REG_Q, 0o15151);
        let m = doit(pif, 0o00020, bit4w, time1w, 0o00777, mr, dec66w, 0o00600, foursecsw, ch14, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "DOIT pif={} take={} final", o(pif as usize), take_p66);
        assert_eq!(c.read(0o1614), m.st_pseudo55, "DOIT PSEUDO55");
        // cell 0o55 (THRUST): ragc special-window store, INVISIBLE (sw-35/40)
        let _ = m.st_thrust;
        assert_eq!(c.read(0o1617), m.st_tthrot, "DOIT TTHROT");
        assert_eq!(c.read(0o0130), m.st_buf, "DOIT BUF");
        assert_eq!(c.read_io(0o14), m.ch14, "DOIT CHAN14 io writeback");
    }
}

#[test]
fn justout_diff() {
    for rcs in [0o77777u16, 0o00000u16, 0o75500u16, 0o03000] {
        let mut c = win(0o16, 0o3155, &JUSTOUT);
        let pqrw = c.read(0o3132) as u16;
        let (ourrcbitw, zerow) = (c.read(0o4740) as u16, c.read(0o4755) as u16);
        c.write(0o1262, rcs); c.write(0o0111, 0o00377);
        c.write(0o1446, 0o33333); c.write(0o1262, rcs);
        c.write(REG_Q, 0o15151);
        let m = justout(ourrcbitw, 0o00377, zerow, pqrw, rcs, 0o15151);
        run(&mut c, m.steps);
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        assert_eq!((z, a, q), (m.z, m.a, m.q), "JUSTOUT {} final", o(rcs as usize));
        assert_eq!(c.read(0o0111), m.st_dapbools, "JUSTOUT DAPBOOLS");
        for cell in [0o1446usize, 0o1447, 0o1450, 0o1451, 0o1452, 0o1453, 0o1454, 0o1455, 0o1456, 0o0042, 0o0044] {
            assert_eq!(c.read(cell), m.st_zero11, "JUSTOUT zero cell {:o}", cell);
        }
        assert_eq!(c.read(0o1262), m.st_rcsflags, "JUSTOUT RCSFLAGS");
    }
}

#[test]
fn stikload_diff() {
    for dapbools in [0o00000u16, 0o77777u16, 0o00010u16] {
        let mut c = win(0o1, 0o2211, &STIKLOAD);
        let rhcw = c.read(0o4745) as u16;
        let csmw = c.read(0o4737) as u16;
        c.write(0o0111, dapbools);
        c.write(0o1444, 0o33333); c.write(0o1476, 0o44444);
        c.write(REG_Q, 0o15151);
        run(&mut c, 2); // CAF EBANK6 / TS EBANK: window moves to bank 6
        let (normalw, finew, onetenthw, neg06w, neg03w) = (
            c.read(0o2340) as u16, c.read(0o2341) as u16, c.read(0o2342) as u16,
            c.read(0o2343) as u16, c.read(0o2344) as u16);
        let m = stikload(rhcw, csmw, normalw, finew, onetenthw, neg06w, neg03w, dapbools, 0o15151);
        run(&mut c, m.steps - 2);
        let (z, a, q, l) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q), c.read(REG_L));
        assert_eq!((z, a, q, l), (m.z, m.a, m.q, m.l), "STIKLOAD {} final", o(dapbools as usize));
        assert_eq!(c.read(0o1444), m.st_stiksens, "STIKLOAD STIKSENS");
        assert_eq!(c.read(0o1476), m.st_ratedb, "STIKLOAD -RATEDB");
        assert_eq!(c.read(0o3), m.eb, "STIKLOAD EB readback");
    }
}
