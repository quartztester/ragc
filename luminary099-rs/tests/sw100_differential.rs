//! sw-100 (batch 69): ROM-differential tests for the >30-band pool roots
//! IMUOP2 (b6 CCS-A MASK gate), CDUTRIGS (b23 CA/TS CDU staging),
//! CD*TR*GS (b23 QXCH/INDEX/DXCH chain), SKIPDB1 (b20 MP leg),
//! UPEND70 (b4 DCS/DXCH leg), RRZEROSB (b25 QXCH/WOR leg),
//! TSTLTS3 (b41 superbank WAND leg), RESTARTS (b1 clamp + CCS gate).
//! Engine = ground truth; ports in agc-sw-support must match cell-for-cell.
use agc_sw_support as sw;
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
fn run(c: &mut AgcCpu, stops: &[u16], max: u32) -> u32 {
    let mut steps = 0u32;
    loop {
        let z = c.read(REG_Z) as u16;
        if steps > 0 && stops.contains(&z) { break; }
        if steps >= max { panic!("engine MAX at z={z:o}"); }
        c.step();
        steps += 1;
    }
    steps
}

#[test]
fn sw100_imuop2_diff() {
    // imodes bit1 set -> MASK nonzero -> CCS pos arm (TCF1 0o2225);
    // imodes 0 -> CCS zero arm skips TCF1, TCF2 runs (land 0o2556).
    for imodes in [0o2000u16, 0, 0o0002, 0o77777] {
        let mut c = cpu();
        c.write(0o4, 0o6 << 10);
        c.write(0o1277, imodes);
        let pool = c.read(0o4752) as u16;
        let im = c.read(0o1277) as u16;
        c.update_pc(0o2643);
        let steps = run(&mut c, &[0o2225, 0o2556], 12);
        let p = sw::imuop2_100(pool, im);
        let t = format!("imodes={imodes:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
    }
}

#[test]
fn sw100_cdutrigs_diff() {
    // Special-window cells 0o32..34: port takes the live harness read view
    // (sw-98 rule); the three CDUSPOT era-alias stores are the sinks.
    for (x, y, z) in [
        (0o12345u16, 0o23456, 0o34567),
        (0o77777, 0o00001, 0o40000),
        (0, 0, 0),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o23 << 10);
        c.write(0o32, x); c.write(0o33, y); c.write(0o34, z);
        let cx = c.read(0o32) as u16;
        let cy = c.read(0o33) as u16;
        let cz = c.read(0o34) as u16;
        c.write(0o765, 0o1); c.write(0o767, 0o2); c.write(0o771, 0o3);
        c.update_pc(0o3551);
        let steps = run(&mut c, &[0o3557], 10);
        let p = sw::cdutrigs_100(cx, cy, cz);
        let t = format!("cduxyz={x:o},{y:o},{z:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.cduspot, c.read(0o765) as u16, "{t} cduspot");
        assert_eq!(p.cduspot2, c.read(0o767) as u16, "{t} cduspot2");
        assert_eq!(p.cduspot4, c.read(0o771) as u16, "{t} cduspot4");
    }
}

#[test]
fn sw100_cdtrgs_diff() {
    // QXCH TEM2 (cell 0o142) save, pool FOUR/SIX -> TEM3 = 4 (fixed),
    // INDEX-folded CA of C(0o771), DXCH MPAC + VBUF+4 staging,
    // TC USPRCADR raw land 0o4713, Q parks 0o3570.
    for (q0, tem2, slot, m0, m1, v6, v7) in [
        (0o12345u16, 0o23456u16, 0o00111u16, 0o30000u16, 0o40000u16, 0o50000u16, 0o60000u16),
        (0o77777, 0o77777, 0o00000, 0, 0, 0, 0),
        (0o00000, 0o00001, 0o00076, 0o77776, 0o77777, 0o00001, 0o76000),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o23 << 10);
        c.write(REG_Q, q0);
        c.write(0o142, tem2);
        c.write(0o771, slot);
        c.write(0o154, m0); c.write(0o155, m1);
        c.write(0o126, v6); c.write(0o127, v7);
        let four = c.read(0o4751) as u16;
        let six = c.read(0o6245) as u16;
        let slot_arg = c.read(0o771) as u16;
        c.update_pc(0o3557);
        let steps = run(&mut c, &[0o4713], 16);
        let p = sw::cdtrgs_100(q0, tem2, four, six, slot_arg, m0, m1, v6, v7);
        let t = format!("q={q0:o} slot={slot:o} m={m0:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{t} l");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{t} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.tem2, c.read(0o142) as u16, "{t} tem2");
        assert_eq!(p.tem3, c.read(0o143) as u16, "{t} tem3");
        assert_eq!(p.mpac, c.read(0o154) as u16, "{t} mpac");
        assert_eq!(p.mpac1, c.read(0o155) as u16, "{t} mpac1");
        assert_eq!(p.vbuf6, c.read(0o126) as u16, "{t} vbuf6");
        assert_eq!(p.vbuf7, c.read(0o127) as u16, "{t} vbuf7");
    }
}

#[test]
fn sw100_skipdb1_diff() {
    // (9/8)ABSAOS leg ending in TC INVERT: sign flips across the MP feed
    // and the end-around AD are the class-stable differentiators.
    for absaos in [0o10000u16, 0o70000, 0o37777, 0] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10);
        c.write(0o162, absaos);
        let ab = c.read(0o162) as u16;
        let bit12 = c.read(0o4740) as u16;
        c.update_pc(0o3376);
        let steps = run(&mut c, &[0o3704], 10);
        let p = sw::skipdb1_100(ab, bit12);
        let t = format!("absaos={absaos:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{t} l");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{t} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
    }
}

#[test]
fn sw100_upend70_diff() {
    // DCS (0o1173,0o1174) complement-load, DXCH (0o1203,0o1204) staging,
    // TC TIMEDIDL raw land 0o3545, Q parks 0o3704.
    for (p3, p4, p8, p81) in [
        (0o11000u16, 0o22000u16, 0o33000u16, 0o44000u16),
        (0o77777, 0o77776, 0, 0o76000),
        (0, 0o00001, 0o77777, 0o40000),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o4 << 10);
        c.write(0o1173, p3); c.write(0o1174, p4);
        c.write(0o1203, p8); c.write(0o1204, p81);
        let (a3, a4, a8, a81) = (c.read(0o1173) as u16, c.read(0o1174) as u16,
            c.read(0o1203) as u16, c.read(0o1204) as u16);
        c.update_pc(0o3701);
        let steps = run(&mut c, &[0o3545], 10);
        let p = sw::upend70_100(a3, a4, a8, a81);
        let t = format!("pair={p3:o},{p4:o} dx={p8:o},{p81:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{t} l");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{t} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.upb3, c.read(0o1173) as u16, "{t} upb3");
        assert_eq!(p.upb4, c.read(0o1174) as u16, "{t} upb4");
        assert_eq!(p.upb8, c.read(0o1203) as u16, "{t} upb8");
        assert_eq!(p.upb81, c.read(0o1204) as u16, "{t} upb81");
    }
}

#[test]
fn sw100_rizerosb_diff() {
    // QXCH RRRET (0o1312) save, CAF ONE, WOR CHAN12 writeback,
    // TC FIXDELAY raw land 0o5221, Q re-parked 0o2107.
    for (q0, rrret, ch12) in [
        (0o12345u16, 0o23456u16, 0o00000u16),
        (0o77777, 0o00001, 0o14000),
        (0, 0o77777, 0o77777),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o25 << 10);
        c.write(REG_Q, q0);
        c.write(0o1312, rrret);
        c.write_io(0o12, ch12);
        let rr = c.read(0o1312) as u16;
        let one = c.read(0o4753) as u16;
        let ch = c.read_io(0o12) as u16;
        c.update_pc(0o2102);
        let steps = run(&mut c, &[0o5221], 12);
        let p = sw::rizerosb_100(q0, rr, one, ch);
        let t = format!("q={q0:o} rrret={rrret:o} ch={ch12:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{t} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.rrret, c.read(0o1312) as u16, "{t} rrret");
        assert_eq!(p.ch12, c.read_io(0o12) as u16, "{t} ch12");
    }
}

#[test]
fn sw100_tstlts3_diff() {
    // Superbank b41 window. CS TSTCON3 -> oc -> WAND DSALMOUT (ch 0o11),
    // TC C13STALL raw land 0o6022, Q parks 0o3711.
    for dsalm in [0o00777u16, 0o77777, 0o00000, 0o77000] {
        let mut c = cpu();
        c.write_io(0o7, 0o000100);
        c.write(0o4, 0o31 << 10);
        c.write_io(0o11, dsalm);
        let tstcon3 = c.read(0o3676) as u16;
        let ds = c.read_io(0o11) as u16;
        c.update_pc(0o3705);
        let steps = run(&mut c, &[0o6022], 10);
        let p = sw::tstlts3_100(tstcon3, ds);
        let t = format!("dsalm={dsalm:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{t} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.ch11, c.read_io(0o11) as u16, "{t} ch11");
    }
}

#[test]
fn sw100_restarts_diff() {
    // mpac5 seeds: plain double, positive-overflow clamp (0o37777 ->
    // 0o77776 01 band), negative-overflow clamp, zero. tempphs seeds drive
    // the CCS pos (TCF ITSAVAR) vs zero (skip onto CCS TEMPSWCH cell) arms.
    for (mpac5, tempphs) in [
        (0o10000u16, 0o00400u16),
        (0o37777, 0o01400),
        (0o70000, 0),
        (0, 0o00001),
        (0o15000, 0o77777),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o1 << 10);
        c.write(0o161, mpac5);
        c.write(0o154, tempphs);
        let m5 = c.read(0o161) as u16;
        let tp = c.read(0o154) as u16;
        let phs2 = c.read(0o3771) as u16;
        let rtrn = c.read(0o3566) as u16;
        let oct1400 = c.read(0o5007) as u16;
        c.update_pc(0o3527);
        let steps = run(&mut c, &[0o3552, 0o3542], 16);
        let p = sw::restarts_100(m5, tp, phs2, rtrn, oct1400);
        let t = format!("mpac5={mpac5:o} tempphs={tempphs:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.temp2g, c.read(0o155) as u16, "{t} temp2g");
        assert_eq!(p.tempswch, c.read(0o157) as u16, "{t} tempswch");
        assert_eq!(p.goloc2, c.read(0o707) as u16, "{t} goloc2");
    }
}
