//! sw-70 differential test: SNAPLOOP / R04Z / FAILOOP / ENGINOF3 engine walks
//! (branch sw-70-logic39). Each vector runs the ragc engine over the pinned
//! ROM window and asserts the agc-sw-support port reproduces every
//! engine-observable: A/L/Q/Z, step count, mid-chain A pins, and every sink.
use agc_sw_support::{enginof3, failoop, r04z, snaploop};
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
        c.superbank_strap(true);
        c.write(0o4, (bank - 0o10) << 10);
    } else if entry < 0o4000 {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w, "SELFCHECK cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}

const SNAPLOOP: [u16; 12] = [0o054003,0o074357,0o000006,0o050000,0o031402,0o050336,
    0o052341,0o024336,0o024336,0o024337,0o050337,0o000000];

#[test]
fn snaploop_diff() {
    // (a_seed, low8, tindex, dxch_fold_extra pair skew)
    for (a_seed, _low8, tindex) in [
        (0o000020u16, 0o000377u16, 0o000002u16),
        (0o000320, 0o000300, 0o000001),
        (0o040000, 0o000377, 0o000000), // TS clamp leg (band 01): MASK eaten, 8 steps
    ] {
        let mut c = win(0o5, 0o3634, &SNAPLOOP);
        c.write(REG_A, a_seed);
        c.write(0o336, tindex);
        c.write(REG_L, 0o055555);
        c.write(REG_Q, 0o066666);
        // cell 0o357 is banked-fixed ROM for bank 5 (content 0o377; engine
        // ignores harness writes and the harness readback is 0 — the 0o377
        // constant is probe70i-derived: mask(177776)=376, mask(404)=4).
        let low8 = 0o000377u16;
        let _ = _low8;
        let fold = agc_sw_support::mask15e(a_seed, low8);
        let eat = matches!(a_seed & 0xC000, 0x4000 | 0x8000);
        let fold_eff = if eat { if a_seed & 0x8000 != 0 { 0xFFFE } else { 0x0001 } } else { fold };
        let m = (0o31402u32 + fold_eff as u32) as u16 & 0o7777; // DCA operand cell
        c.write(m as usize - 1, 0o023000 + m);
        c.write(m as usize, 0o024000 + m);
        let dxk = (0o341 + tindex) & 0o1777;
        c.write(dxk as usize - 1, 0o033100);
        c.write(dxk as usize, 0o044200);
        // Fix5 alias: when the DCA pair straddles Erasable[0] plane cells
        // (m=0o1403 leg: low = Q image, high = the EBANK cell) the pair
        // seeds clobber Q and re-encode ebank. The engine's first
        // instruction (TS EBANK) clears ebank before the DCA reads, so
        // restore EB=0 and reseed Q after the aliased writes — matching
        // exactly the cell images the engine's DCA step will read.
        c.write(REG_Q, 0o066666);
        c.write(0o3, 0);
        let out = snaploop(a_seed, low8, c.read(0o336),
            c.read(m as usize), c.read(m as usize - 1),
            c.read(dxk as usize - 1), c.read(dxk as usize));
        for s in 0..out.steps {
            c.step();
            if s == 1 && out.steps == 9 {
                assert_eq!(out.a_fold, c.read(REG_A), "snap a_seed {:06o} A at MASK step got {:06o}", a_seed, c.read(REG_A));
            }
            if s == 4 {
                assert_eq!(out.a_mid, c.read(REG_A), "snap a_seed {:06o} A at DCA step", a_seed);
                assert_eq!(out.l_mid, c.read(REG_L), "snap a_seed {:06o} L at DCA step", a_seed);
            }
        }
        let (z, a, l, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_L), c.read(REG_Q));
        println!("SNAP a {:06o}/{:04X} l {:06o}/{:04X} z {:06o} fold {:06o}", a, a, l, l, z, out.a_fold);
        assert_eq!(out.a, a, "snap a_seed {:06o} A got {:06o}/{:04X} want {:06o}", a_seed, a, a, out.a);
        assert_eq!(out.l, l, "snap a_seed {:06o} L got {:06o}/{:04X} want {:06o}", a_seed, l, l, out.l);
        assert_eq!(0o066666, q, "snap Q untouched");
        assert_eq!(out.z, z, "snap a_seed {:06o} Z got {:06o} want {:06o}", a_seed, z, out.z);
        assert_eq!(out.st336, c.read(0o336), "snap TMINDEX store got {:06o}", c.read(0o336));
        assert_eq!(out.st3, a_seed & 0x7FFF, "snap EBANK store literal");
        assert_eq!(out.a_fold, fold_eff, "snap fold offset");
    }
}

const R04Z: [u16; 20] = [0o034741,0o054003,0o032676,0o055777,0o034755,0o055776,0o055575,
    0o000004,0o042677,0o070110,0o054110,0o032677,0o000006,0o002033,0o026110,0o000003,
    0o040077,0o074743,0o010000,0o012633];

#[test]
fn r04z_diff() {
    for f3 in [0o000000u16, 0o000100, 0o177777] {
        let mut c = win(0o43, 0o2461, &R04Z);
        c.write(0o77, f3);
        c.write(0o2676, 0o000065);
        c.write(0o2677, 0o000444);
        c.write(0o110, 0o000011);
        let out = r04z(c.read(0o4741), c.read(0o2676), c.read(0o2677),
            c.read(0o4755), c.read(0o110), c.read(0o77), c.read(0o4743),
            c.read_io(0o33));
        for s in 0..out.steps {
            c.step();
            if s == 9 {
                assert_eq!(out.a_mask, c.read(REG_A), "r04z f3 {:06o} A mid-chain (post-MASK) got {:06o} want {:06o}",
                    f3, c.read(REG_A), out.a_mask);
            }
            if s == 14 {
                assert_eq!(out.st110, c.read(REG_A), "r04z f3 {:06o} A at ADS got {:06o} want {:06o}",
                    f3, c.read(REG_A), out.st110);
            }
        }
        let (z, a) = (c.read(REG_Z), c.read(REG_A));
        println!("R04Z f3 {:06o} a {:06o}/{:04X} z {:06o} steps {}", f3, a, a, z, out.steps);
        assert_eq!(out.a, a, "r04z f3 {:06o} A got {:06o}/{:04X} want {:06o}", f3, a, a, out.a);
        assert_eq!(out.z, z, "r04z f3 {:06o} Z got {:06o} want {:06o}", f3, z, out.z);
        assert_eq!(out.st1777, c.read(0o1777), "r04z RSAMPDT store");
        assert_eq!(out.st1776, c.read(0o1776), "r04z RTSTLOC store");
        assert_eq!(out.st1775, c.read(0o1775), "r04z RFAILCNT store");
        assert_eq!(out.st110, c.read(0o110), "r04z RADMODES store got {:06o} want {:06o}", c.read(0o110), out.st110);
    }
}

const FAILOOP: [u16; 15] = [0o055742,0o051743,0o033257,0o051742,0o073263,0o055740,
    0o071257,0o000006,0o013235,0o011742,0o013237,0o051505,0o055525,0o005567,0o002004];

#[test]
fn failoop_diff() {
    // (a_seed, ch5, axisctr): zero arm, -0 arm, BZF-taken leg, positive-arm
    // countdown exit. CCS negative arm is UNREACHABLE (cw15 TS store masks
    // bit15, so no raw-negative cell can exist here).
    for (a_seed, ch5, axisctr) in [
        (0o000000u16, 0o007777u16, 0o000001u16), // zero arm
        (0o177777u16, 0o007777, 0o000000),       // -0 arm (cell stores 077777)
        (0o000000, 0o000000, 0o000000),          // BZF-taken leg
        (0o000002, 0o007777, 0o000001),          // positive arm: countdown exit
    ] {
        let mut c = win(0o17, 0o3237, &FAILOOP);
        c.write(REG_A, a_seed);
        c.write(0o1505, axisctr);
        c.write(0o1257, ch5);
        // INDEX NUMBERT folds C(NUMBERT) post-TS; ragc -0 (077777) folds as 0.
        // TYPEPOLY cells (0o3263+) are bank-17 ROM constants: read-only live.
        let st_seed = a_seed & 0x7FFF;
        let fold2 = if st_seed == 0x7FFF { 0 } else { st_seed & 0o7777 };
        let tp_cell = (0o3263 + fold2) & 0o7777;
        c.write(0o1743, 0o000000);
        c.write(0o1525, 0o060001); // skewed pre-states to catch phantom stores
        c.write(0o1526, 0o060002);
        let out = failoop(a_seed, c.read(0o1257), c.read(tp_cell as usize),
            c.read(0o3263), c.read(0o3257), c.read(0o1505));
        for s in 0..out.steps {
            c.step();
            if s == 4 {
                assert_eq!(out.st_poly1, c.read(REG_A), "fail a {:06o} A at TS POLYTEMP", a_seed);
            }
            if s == 8 {
                assert_eq!(out.a_gate, c.read(REG_A), "fail a {:06o} A at BZF gate", a_seed);
            }
        }
        let (z, a, q) = (c.read(REG_Z), c.read(REG_A), c.read(REG_Q));
        println!("FAIL a {:06o} -> a {:06o} z {:06o} q {:06o} steps {}", a_seed, a, z, q, out.steps);
        assert_eq!(out.z, z, "fail a {:06o} Z got {:06o} want {:06o}", a_seed, z, out.z);
        assert_eq!(out.a, a, "fail a {:06o} A got {:06o} want {:06o}", a_seed, a, out.a);
        assert_eq!(out.q, q, "fail a {:06o} Q got {:06o} want {:06o}", a_seed, q, out.q);
        assert_eq!(out.st_poly, c.read(0o1740), "fail POLYTEMP store");
        assert_eq!(out.st_num, c.read(0o1742), "fail NUMBERT store");
        if out.tju_cell != 0 {
            assert_eq!(out.st_tju, c.read(out.tju_cell as usize), "fail TJU store cell 0o{:o} got {:06o}", out.tju_cell, c.read(out.tju_cell as usize));
        }
        assert_eq!(0o060001, c.read(0o1525), "fail TJU base phantom store");
    }
}

const ENGOF3: [u16; 15] = [0o044745,0o070101,0o054101,0o044355,0o000006,0o002011,
    0o064736,0o000006,0o001011,0o040111,0o074736,0o026111,0o044737,0o054055,0o034750];

#[test]
fn enginof3_diff() {
    for (f5, db, io) in [
        (0o000011u16, 0o000022u16, 0o000077u16),
        (0o000000u16, 0o000000u16, 0o000000u16),
        (0o000011, 0o000000, 0o177777),
        (0o000011, 0o000000, 0o040000),
        (0o177777, 0o177777, 0o037777),
    ] {
        let mut c = win(0o36, 0o3570, &ENGOF3);
        c.write_io(0o11, io);
        c.write(0o101, f5);
        c.write(0o111, db);
        c.write(0o55, 0o055555);
        let out = enginof3(c.read(0o101), c.read(0o111), c.read_io(0o11),
            c.read(0o4745), c.read(0o4355), c.read(0o4736), c.read(0o4737),
            c.read(0o4750));
        for s in 0..out.steps {
            c.step();
            if s == 5 {
                assert_eq!(out.a_rnd, c.read(REG_A), "eng3 io {:06o} A after RAND got {:06o} want {:06o}",
                    io, c.read(REG_A), out.a_rnd);
            }
            if s == 6 {
                assert_eq!(out.a_wr, c.read(REG_A), "eng3 io {:06o} A after AD got {:06o} want {:06o}",
                    io, c.read(REG_A), out.a_wr);
            }
        }
        let (z, a) = (c.read(REG_Z), c.read(REG_A));
        println!("ENG3 io {:06o} a {:06o}/{:04X} z {:06o} io11 {:06o}", io, a, a, z, c.read_io(0o11));
        assert_eq!(out.a, a, "eng3 io {:06o} A got {:06o}/{:04X} want {:06o}", io, a, a, out.a);
        assert_eq!(out.z, z, "eng3 Z");
        assert_eq!(out.st101, c.read(0o101), "eng3 FLAGWRD5 store got {:06o} want {:06o}", c.read(0o101), out.st101);
        assert_eq!(out.st111, c.read(0o111), "eng3 DAPBOOLS store got {:06o} want {:06o}", c.read(0o111), out.st111);
        assert_eq!(out.io11_wb, c.read_io(0o11), "eng3 DSALMOUT writeback got {:06o} want {:06o}", c.read_io(0o11), out.io11_wb);
    }
}
