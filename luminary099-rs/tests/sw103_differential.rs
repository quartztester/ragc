//! sw-103 (batch 72): ROM-differential tests for the RCSMON, JACCUV and
//! P-RATE roots (all COMANCHE-ABSENT, L131-only) — each probed engine-first
//! this batch: RCSMON's TS-clamp bit-walk loop + windowed tab CS legs,
//! JACCUV's CCS MPAC four-arm dispatch, P-RATE's working OVERSUB `TC 2`
//! return (IR latched from cell 2 = Q before Q parks, unlike DSPLYTOT's
//! OVERSUB2, sw-102).  Engine = ground truth.

use agc_sw_support::{jacuv_103, prate_103, rcsmon_103};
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
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o} port {:06o}", $tag, $name, $e, $p);
    };
}

// ------------------------------- RCSMON -----------------------------------

#[test]
fn sw103_rcsmon_diff() {
    for (tag, pv) in [
        ("bzf", 0o00000u16), ("pvff", 0o77777u16), ("pv1", 0o00001u16),
        ("pv10", 0o00010u16), ("pv241", 0o00241u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 6 << 10); // fbank window 6
        c.write(0o3, 1 << 8); // EB=1: keep window seeds off the Erasable[0]
                              // register/timer/edit planes (fix5 stock
                              // aliasing at EB=0), as the executive pins it.
        c.write(0o1273, pv); // PVALVEST
        c.write(0o1257, 0o77777); // CH5MASK
        c.write(0o1260, 0o77777); // CH6MASK
        c.write(REG_A, 0o44444);
        c.write(REG_L, 0o00000);
        c.write(REG_Q, 0o1234);
        // operands BEFORE update_pc (sw-99)
        let zero = c.read(0o4755) as u16;
        let low8 = c.read(0o4357) as u16;
        let bit7 = c.read(0o4745) as u16;
        let ch32 = c.read_io(0o32); // engine view: hardwired 0o57777 in ragc
        let ladder: [u16; 9] = core::array::from_fn(|i| c.read(0o4743 + i) as u16);
        let tab5: [u16; 9] = core::array::from_fn(|i| c.read(0o3250 + i) as u16);
        let tab6: [u16; 9] = core::array::from_fn(|i| c.read(0o3260 + i) as u16);
        let ch5 = c.read(0o1257) as u16;
        let ch6 = c.read(0o1260) as u16;
        let pvv = c.read(0o1273) as u16;
        // stock ReadIO returns the raw latch, no mask (agc_engine.c:557-565);
        // ragc reset latch for ch32 is all-ones.
        assert_eq!(ch32, 0o77777, "{tag}: CH32 raw latch view");
        assert_eq!((bit7, zero), (0o100, 0), "{tag}: pool consts");
        c.update_pc(0o3164);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o3164..=0o3243).contains(&z) { break; }
            c.step();
            steps += 1;
            assert!(steps < 300, "{tag}: runaway");
        }
        let p = rcsmon_103(zero, low8, ch32, pvv, ch5, ch6, ladder, tab5, tab6, bit7);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "pv", eng c.read(0o1273) as u16, port p.pv_final);
        ck!(tag, "ch5", eng c.read(0o1257) as u16, port p.ch5_final);
        ck!(tag, "ch6", eng c.read(0o1260) as u16, port p.ch6_final);
    }
}

// ------------------------------- JACCUV -----------------------------------

#[test]
fn sw103_jacuv_diff() {
    for (tag, mpac) in [
        ("pos", 0o00005u16), ("zero", 0o00000u16),
        ("neg", 0o40010u16), ("mz", 0o77777u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10);
        c.write(0o3, 1 << 8); // EB=1 (see prate test): TIME-window seeds must
                              // land in plain cells, not the timer plane.
        c.write(0o1626, 0o01234); // COEFFQ
        c.write(0o1627, 0o02345); // COEFFR
        c.write(0o1531, 0o00345); // 1JACCQ
        c.write(0o1532, 0o00456); // 1JACCR
        c.write(0o1533, 0o07654); // 1JACCU (seed dead: self-read AD)
        c.write(0o154, mpac); // MPAC
        c.write(0o155, 0o07001); // MPAC+1
        c.write(0o1502, 0o07777); // ALLOWGTS
        c.write(REG_A, 0o55555);
        c.write(REG_L, 0o06666);
        c.write(REG_Q, 0o1234);
        let coeffq = c.read(0o1626) as u16;
        let coeffr = c.read(0o1627) as u16;
        let jaccq = c.read(0o1531) as u16;
        let jaccr = c.read(0o1532) as u16;
        let bit14 = c.read(0o4736) as u16;
        let two = c.read(0o4752) as u16;
        let one = c.read(0o4753) as u16;
        let zero = c.read(0o4755) as u16;
        let mpacv = c.read(0o154) as u16;
        c.update_pc(0o2647);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            if !(0o2647..=0o2672).contains(&z) { break; }
            c.step();
            steps += 1;
            assert!(steps < 100, "{tag}: runaway");
        }
        let p = jacuv_103(coeffq, coeffr, jaccq, jaccr, bit14, two, one, zero, mpacv);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "jaccu", eng c.read(0o1533) as u16, port p.jaccu);
        let allow = match p.allowgts { Some(v) => v, None => 0o07777 };
        ck!(tag, "allowgts", eng c.read(0o1502) as u16, port allow);
        let m = match p.mpac_f { Some(v) => v, None => mpacv };
        ck!(tag, "mpac", eng c.read(0o154) as u16, port m);
        let m1 = match p.mpac1_f { Some(v) => v, None => 0o07001 };
        ck!(tag, "mpac1", eng c.read(0o155) as u16, port m1);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port 0o1234); // untouched
    }
}

// ------------------------------- P-RATE -----------------------------------

#[test]
fn sw103_prate_diff() {
    for (tag, trapq, daptreg6) in [
        ("pos", 0o00045u16, 0o77771u16), ("zero", 0o00000u16, 0o77771u16),
        ("neg", 0o40010u16, 0o77771u16), ("mz", 0o77777u16, 0o77771u16),
        ("bzmf", 0o00045u16, 0o40000u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        c.write(0o3, 1 << 8); // EB=1 (see prate test).
        c.write(0o1744, 0o00123); // JETRATE
        c.write(0o1421, 0o00777); // OMEGAP
        c.write(0o1431, trapq); // TRAPEDQ
        c.write(0o1751, daptreg6); // DAPTREG6
        c.write(0o1434, 0o00200); // NQTRAPS
        c.write(0o1747, 0o00010); // DAPTREG4
        c.write(0o1750, 0o00600); // DAPTREG5
        c.write(0o1736, 0o77777); // DAPTEMP1
        c.write(0o1536, 0o00300); // AOSQ
        c.write(0o1422, 0o00000); // OMEGAQ
        c.write(REG_L, 0o00000);
        c.write(REG_Q, 0o5555); // dead: OVERSUB parks 3
        let jetrate = c.read(0o1744) as u16;
        let omegap0 = c.read(0o1421) as u16;
        let trapqv = c.read(0o1431) as u16;
        let daptreg6v = c.read(0o1751) as u16;
        let nqtraps0 = c.read(0o1434) as u16;
        let daptreg4 = c.read(0o1747) as u16;
        let daptreg5 = c.read(0o1750) as u16;
        let daptemp1_0 = c.read(0o1736) as u16;
        let aosq0 = c.read(0o1536) as u16;
        let omegaq0 = c.read(0o1422) as u16;
        let zero = c.read(0o4755) as u16;
        let five = c.read(0o4756) as u16;
        assert_eq!(five, 5, "{tag}: FIVE pool const");
        let l_in = c.read(REG_L) as u16;
        c.update_pc(0o2510);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            // Z parks at literal 0o0002 for one dispatch (IR latched from
            // cell 2 = the return in Q) but the engine keeps running there.
            let run = (0o2510..=0o2543).contains(&z)
                || (0o2310..=0o2311).contains(&z)
                || z == 0o0002;
            if !run { break; }
            c.step();
            steps += 1;
            assert!(steps < 200, "{tag}: runaway");
        }
        let p = prate_103(jetrate, omegap0, trapqv, daptreg6v, nqtraps0,
                          daptreg4, daptreg5, daptemp1_0, aosq0, omegaq0,
                          zero, five, l_in);
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "omegap", eng c.read(0o1421) as u16, port p.omegap);
        ck!(tag, "omegaq", eng c.read(0o1422) as u16, port p.omegaq);
        ck!(tag, "nq", eng c.read(0o1434) as u16, port p.nqtraps);
        ck!(tag, "dtemp", eng c.read(0o1736) as u16, port p.daptemp1);
        ck!(tag, "aosq", eng c.read(0o1536) as u16, port p.aosq);
    }
}
