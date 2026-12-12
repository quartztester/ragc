//! sw-99 (batch 68): ROM-differential tests for the >30-band re-mine roots
//! R29DPAS2 (b32 linear MP/DAS chain), BOTHAXES (b20 CCS-arm + BZMF bound),
//! ACCTHERE (b20 INDEX-fold TS stores), REMODE (b25 MASK/CCS jump pair),
//! ZONE5 (b17 CCS cell arms), SGNTST1 (b40 superbank BZF gate).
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
fn sw99_r29dpas2_diff() {
    // (savcdut, savcdut1, vbuf, vbuf2, vbuf4, mode): probe vector first,
    // then a sign-flipped / non-zero-pair vector exercising the DXCH cell
    // stores and the DAS accumulation onto non-zero (TANG, MPAC) seeds.
    for (sc0, sc1, vb0, vb2, vb4, md, tg0, tg1, mp0, mp1) in [
        (0o12000u16, 0o34000, 0o04000, 0o06000, 0o07000, 0o1, 0, 0, 0, 0),
        (0o34000u16, 0o12000, 0o76000, 0o02000, 0o74000, 0o77777,
         0o11000, 0o22000, 0o33000, 0o44000),
        (0o00001u16, 0o77776, 0o00001, 0o00001, 0o00001, 0o1, 0, 0, 0, 0),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o32 << 10);
        c.write(0o1766, sc0); c.write(0o1767, sc1);
        c.write(0o122, vb0); c.write(0o123, 0o1);
        c.write(0o124, vb2); c.write(0o125, 0o2);
        c.write(0o126, vb4);
        c.write(0o163, md); c.write(0o166, 0o02000);
        c.write(0o1106, tg0); c.write(0o1107, tg1);
        c.write(0o154, mp0); c.write(0o155, mp1);
        c.write(REG_A, 0o1); c.write(REG_L, 0o5);
        c.update_pc(0o2703);
        let steps = run(&mut c, &[0o2743], 40);
        let p = sw::r29dpas2_99(c.read(0o1766) as u16, c.read(0o1767) as u16,
            c.read(0o122) as u16, c.read(0o124) as u16, c.read(0o126) as u16,
            c.read(0o163) as u16, c.read(0o166) as u16,
            c.read(0o2777) as u16, tg0, tg1, mp0, mp1, 0o1, 0o5);
        let t = format!("sc={sc0:o},{sc1:o} md={md:o}");
        assert_eq!(p.steps, steps, "{t} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{t} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{t} l");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{t} z");
        assert_eq!(p.tang, c.read(0o1106) as u16, "{t} tang");
        assert_eq!(p.tang1, c.read(0o1107) as u16, "{t} tang1");
        assert_eq!(p.mpac, c.read(0o154) as u16, "{t} mpac");
        assert_eq!(p.mpac1, c.read(0o155) as u16, "{t} mpac1");
        assert_eq!(p.trunncmd, c.read(0o1354) as u16, "{t} trunncmd");
        assert_eq!(p.shaftcmd, c.read(0o1355) as u16, "{t} shaftcmd");
    }
}

#[test]
fn sw99_bothaxes_diff() {
    // (uv, aos-cell-raw, a-seed): pos/zero/neg/-0 CCS legs on AOSU plus the
    // INDEX-folded AOSV leg whose BZMF FALLS (A stays in (0,0x8000)).
    for (uv, aos, aseed) in [
        (0u16, 0o100u16, 0o1u16), (0, 0, 0o1),
        (0, 0o77700, 0o1), (0, 0o77777, 0o1), (1, 0o4000, 0o1),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10);
        c.write(0o154, uv);
        c.write(0o1542, if uv == 0 { aos } else { 0o177777 });
        c.write(0o1543, if uv == 1 { aos } else { 0 });
        c.write(0o1343, 0o00500);
        c.write(REG_A, aseed);
        // Capture port args pre-run: the root's TS stores alias the
        // harness era-cell view (sw-96 write-alias rule).
        let aos_arg = c.read((0o1542 + uv) as usize) as u16;
        let one = c.read(0o4753) as u16;
        let dbv = c.read(0o1343) as u16;
        let cst = c.read(0o3770) as u16;
        c.update_pc(0o3324);
        let steps = run(&mut c, &[0o3436, 0o3345], 24);
        let p = sw::bothaxes99(aseed, uv, aos_arg, one, dbv, cst);
        let tag = format!("uv={uv} aos={aos:o}");
        assert_eq!(p.steps, steps, "{tag} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{tag} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{tag} z");
        assert_eq!(p.signaos, c.read(0o163) as u16, "{tag} signaos");
        assert_eq!(p.absaos, c.read(0o162) as u16, "{tag} absaos");
        assert_eq!(p.nsignaos, c.read(0o164) as u16, "{tag} nsignaos");
        assert_eq!(p.dbb1, c.read(0o143) as u16, "{tag} dbb1");
        assert_eq!(p.dbb2, c.read(0o144) as u16, "{tag} dbb2");
    }
}

#[test]
fn sw99_accthere_diff() {
    for sgn in [0u16, 1] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10);
        c.write(0o164, sgn); c.write(0o160, 0o12345);
        c.write(0o162, 0o00200); c.write(0o1533, 0o00030);
        c.write(0o134, 0o7000); c.write(0o135, 0o7001);
        c.write(0o126, 0o7002); c.write(0o127, 0o7003);
        c.write(REG_A, 0o06000);
        c.update_pc(0o3467);
        let steps = run(&mut c, &[0o3477], 12);
        let p = sw::accthere99(0o06000, sgn, c.read(0o160) as u16,
            c.read(0o162) as u16, c.read(0o1533) as u16, c.read(0o4743) as u16,
            0o7000, 0o7001, 0o7002, 0o7003);
        assert_eq!(p.steps, steps, "sgn={sgn} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "sgn={sgn} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "sgn={sgn} z");
        assert_eq!(p.z5tem, c.read(0o134) as u16, "sgn={sgn} z5tem");
        assert_eq!(p.z5tem1, c.read(0o135) as u16, "sgn={sgn} z5tem1");
        assert_eq!(p.atem2, c.read(0o126) as u16, "sgn={sgn} atem2");
        assert_eq!(p.atem21, c.read(0o127) as u16, "sgn={sgn} atem21");
    }
}

#[test]
fn sw99_remode_diff() {
    // zero arm (RADMODES&ANTENBIT=0), positive arm (bit11 set); the
    // ANTENBIT=0o4000 const makes neg/-0 structurally unreachable.
    for rm in [0o000001u16, 0o76000] {
        let mut c = cpu();
        c.write(0o4, 0o25 << 10);
        c.write(0o110, rm);
        c.update_pc(0o2202);
        let steps = run(&mut c, &[0o2252, 0o2255], 8);
        let p = sw::remode99(c.read(0o110) as u16, c.read(0o4740) as u16,
            c.read(0o4735) as u16, c.read(0o7743) as u16);
        assert_eq!(p.steps, steps, "rm={rm:o} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "rm={rm:o} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "rm={rm:o} z");
        assert_eq!(p.q, c.read(REG_Q) as u16, "rm={rm:o} q");
    }
}

#[test]
fn sw99_zone5_diff() {
    // CCS ROTSENSE four arms: pos (TCF raw land 0o3467), zero (TC 0o5675
    // dispatched, Q parked), neg (raw land own+3 0o3465), -0 (own+4 0o3466).
    for rs in [0o00010u16, 0, 0o76000, 0o77777] {
        let mut c = cpu();
        c.write(0o4, 0o17 << 10);
        c.write(0o1737, rs);
        c.write(REG_A, 0o00400);
        c.update_pc(0o3461);
        let steps = run(&mut c, &[0o3467, 0o5675, 0o3465, 0o3466], 6);
        let p = sw::zone5_99(0o00400, c.read(0o1737) as u16);
        assert_eq!(p.steps, steps, "rs={rs:o} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "rs={rs:o} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "rs={rs:o} l");
        assert_eq!(p.z, c.read(REG_Z) as u16, "rs={rs:o} z");
        assert_eq!(p.q, c.read(REG_Q) as u16, "rs={rs:o} q");
    }
}

#[test]
fn sw99_sgntst1_diff() {
    // BZF taken (A raw 0) raw-lands 0o2466; fall legs dispatch TC 2
    // (Z=2, Q=0o2466).
    for (a, dc) in [(0u16, 0u16), (0o5, 0o77777), (0o100, 0o100)] {
        let mut c = cpu();
        c.superbank_strap(true); // superbank: fb0o30 latch -> row 0o40
        c.write(0o4, 0o30 << 10);
        c.write(0o776, dc);
        c.write(REG_A, a);
        c.update_pc(0o2462);
        let steps = run(&mut c, &[0o2466, 2], 7);
        let p = sw::sgntst1_99(a, c.read(0o776) as u16);
        assert_eq!(p.steps, steps, "a={a:o} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "a={a:o} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "a={a:o} z");
        // sw-111 re-pin: `TC Q` target == RegQ parks nothing
        // (agc_engine.c:2628); the unseeded Q stays 0 on every leg.
        assert_eq!(c.read(REG_Q) as u16, 0, "a={a:o} q inert");
    }
}
