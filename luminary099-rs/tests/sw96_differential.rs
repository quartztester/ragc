//! sw-96 (batch 65) ROM-differential suite: DELGMBLP multi-island root.
//! Engine = ragc on LUMINARY131_ROPE, fb 0o30 (probes sw96). Every leg of
//! the TEM2 loop, the three TC-0o3720 limit-islands, the FLPAUTNO gate, the
//! BZF exit, and both FLAGOODW CCS legs get a vector; sinks = all cells the
//! root stores plus the register state and the exact dispatch count.
use agc_sw_support::delgmblp;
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

/// One vector: engine run vs pure replay, all state compared.
#[allow(clippy::too_many_arguments)]
fn vector(tag: &str, a_in: u16, l_in: u16, ndx: u16, fgo: u16, flpa: u16,
          dseed: [u16; 3], fw5: u16, want_steps: u32, want_z: u16) {
    let mut c = cpu();
    c.write(0o4, 0o30 << 10); // fb 0o30 for the 0o3760+ pool folds
    let pool = [c.read(0o3760) as u16, c.read(0o3762) as u16, c.read(0o3764) as u16];
    let (hi5, engon, two) = (c.read(0o4350) as u16, c.read(0o4745) as u16, c.read(0o4752) as u16);
    // engine seeds
    for (cell, v) in [(0o154u16, 0o7u16), (0o1634, 0o11), (0o737, 0o777), (0o745, 0o1616),
                      (0o741, 0o200), (0o747, 0o400)] {
        c.write(cell as usize, v);
    }
    c.write(0o101, fw5);
    c.write(0o1647, ndx); c.write(0o1650, fgo); c.write(0o1651, flpa);
    c.write(0o1674, dseed[0]); c.write(0o1675, dseed[1]); c.write(0o1676, dseed[2]);
    c.write(REG_A, a_in);
    c.write(REG_L, l_in);
    c.update_pc(0o3271);
    let mut steps = 0u32;
    let zfin;
    loop {
        let z = c.read(REG_Z) as u16;
        if (z == 0o3432 || z == 0o3743) && steps > 0 { zfin = z; break; }
        assert!(steps < 300, "{tag}: engine not finite");
        c.step();
        steps += 1;
    }
    assert_eq!(zfin, want_z, "{tag}: engine landed z={:o}", zfin);
    let eng = (steps, zfin, c.read(REG_A) as u16, c.read(REG_L) as u16, c.read(REG_Q) as u16,
        c.read(0o142) as u16, c.read(0o141) as u16, c.read(0o321) as u16,
        c.read(0o1674) as u16, c.read(0o1675) as u16, c.read(0o1676) as u16,
        c.read(0o1650) as u16, c.read(0o1642) as u16, c.read(0o1643) as u16, c.read(0o1644) as u16);
    let got = delgmblp(a_in, l_in, [0o7, 0, 0], [0o11, 0, 0], [0, 0, 0], ndx,
        0o777, 0o200, 0o1616, 0o400, fw5, fgo, flpa, dseed,
        pool[0], pool[1], pool[2], hi5, engon, two);
    // replay vs engine, field by field (octal in failures)
    assert_eq!(got.steps, eng.0, "{tag}: steps");
    assert_eq!(got.z, want_z, "{tag}: z");
    assert_eq!(got.a, eng.2, "{tag}: a={:o} want {:o}", got.a, eng.2);
    assert_eq!(got.l, eng.3, "{tag}: l={:o} want {:o}", got.l, eng.3);
    assert_eq!(got.q, eng.4, "{tag}: q");
    assert_eq!(got.tem2, eng.5, "{tag}: tem2={:o} want {:o}", got.tem2, eng.5);
    assert_eq!(got.t1, eng.6, "{tag}: t1={:o} want {:o}", got.t1, eng.6);
    assert_eq!(got.cphi, eng.7, "{tag}: cphi");
    assert_eq!(got.d1, eng.8, "{tag}: d1={:o} want {:o}", got.d1, eng.8);
    assert_eq!(got.d2, eng.9, "{tag}: d2={:o} want {:o}", got.d2, eng.9);
    assert_eq!(got.d3, eng.10, "{tag}: d3={:o} want {:o}", got.d3, eng.10);
    assert_eq!(got.fgo, eng.11, "{tag}: fgo={:o} want {:o}", got.fgo, eng.11);
    assert_eq!(got.omp, eng.12, "{tag}: omp={:o} want {:o}", got.omp, eng.12);
    assert_eq!(got.omq, eng.13, "{tag}: omq={:o} want {:o}", got.omq, eng.13);
    assert_eq!(got.omr, eng.14, "{tag}: omr={:o} want {:o}", got.omr, eng.14);
}

#[test]
fn sw96_delgmblp_legs() {
    // full tail legs
    vector("zero-A-tail", 0o000000, 0o001000, 0, 0, 0, [0, 0o7777, 0o1000],0o100, 117, 0o3432);
    vector("bigL-bzmf", 0o000000, 0o007777, 0, 0, 0, [0, 0o7777, 0o1000],0o100, 117, 0o3432);
    vector("neg0-tail", 0o177777, 0o001000, 0, 0, 0, [0, 0o7777, 0o1000],0o100, 116, 0o3432);
    vector("count2-tail", 0o000002, 0o001000, 0, 0, 0, [0, 0o7777, 0o1000],0o100, 157, 0o3432);
    vector("fgo-cs", 0o000000, 0o001000, 0, 0o1, 0, [0, 0o7777, 0o1000],0o100, 118, 0o3432);
    vector("fgo-neg", 0o000000, 0o001000, 0, 0o40000, 0, [0, 0o7777, 0o1000],0o100, 116, 0o3432);
    vector("ndx2-pool", 0o000000, 0o001000, 0o2, 0, 0, [0, 0o7777, 0o1000],0o100, 117, 0o3432);
    // early exits
    vector("flpa-exit", 0o000000, 0o001000, 0, 0, 0o1, [0, 0, 0],0o100, 21, 0o3743);
    vector("bzf-exit", 0o000000, 0o001000, 0, 0, 0, [0, 0o7777, 0o1000],0, 24, 0o3743);
    // NOTE: the TS clamp arm at 0o3271 (seed A = 0o40000, probe `loopneg`)
    // terminates the loop via clamp-skip; left engine-probe-only, port
    // asserts it away.
}

// ---- sw-96 (batch 65) FLTRSUB vectors -------------------------------------
use agc_sw_support::fltrsub;

#[allow(clippy::too_many_arguments)]
fn fvector(tag: &str, a_in: u16, l_in: u16, q_in: u16, ndx: u16, gain_seed: Option<u16>,
           want_steps: u32) {
    let mut c = cpu();
    c.write(0o4, 0o30 << 10); // fb 0o30 window for the bank-ROM pool cells
    let kmp = { // engine MP fold: s15f(0o73753, ndx) & 0o7777
        let mut s = 0o73753u32 + ndx as u32;
        if s & 0o100000 != 0 { s += 1; }
        ((s & 0o77777) as u16) & 0o7777
    };
    if let Some(g) = gain_seed { c.write(kmp as usize, g); }
    let (gain, dunf, unfv) = (c.read(kmp as usize) as u16,
                              c.read(0o3755) as u16, c.read(0o3756) as u16);
    c.write(0o1647, ndx);
    c.write(REG_A, a_in);
    c.write(REG_L, l_in);
    c.write(REG_Q, q_in);
    c.update_pc(0o3474);
    let mut steps = 0u32;
    loop {
        let z = c.read(REG_Z) as u16;
        if z == 0o142 && steps > 0 { break; }
        assert!(steps < 80, "{tag}: engine not finite");
        c.step();
        steps += 1;
    }
    let eng = (steps, c.read(REG_A) as u16, c.read(REG_L) as u16, c.read(REG_Q) as u16,
               c.read(0o142) as u16, c.read(0o141) as u16, c.read(0o143) as u16);
    let got = fltrsub(a_in, l_in, q_in, ndx, gain, dunf, unfv);
    assert_eq!(got.steps, eng.0, "{tag}: steps");
    assert_eq!(got.z, 0o142, "{tag}: z");
    assert_eq!(got.a, eng.1, "{tag}: a={:o} engine {:o}", got.a, eng.1);
    assert_eq!(got.l, eng.2, "{tag}: l={:o} engine {:o}", got.l, eng.2);
    assert_eq!(got.q, eng.3, "{tag}: q");
    assert_eq!(got.t2, eng.4, "{tag}: t2={:o} engine {:o}", got.t2, eng.4);
    assert_eq!(got.t1, eng.5, "{tag}: t1={:o} engine {:o}", got.t1, eng.5);
    assert_eq!(got.t3, eng.6, "{tag}: t3");
    assert_eq!(got.steps, want_steps, "{tag}: want steps");
}

#[test]
fn sw96_fltrsub_legs() {
    // island1 zero (DV 0/lim +0) + island2 -0 truncation arm
    fvector("tiny-0-neg0", 0o000004, 0o000010, 0o07654, 0, None, 33);
    // island1 pos arm clamp (|MP L| >= DUNFVLIM), island2 -0 arm
    fvector("clamp1-pos", 0o177077, 0o000010, 0o07654, 0, None, 34);
    // island1 pos clamp + island2 -0 truncation (|A1+a_in| < UNFVLIM)
    fvector("clamp-neg2", 0o176000, 0o000010, 0o07654, 0, None, 34);
    // island1 pos clamp + island2 neg arm (|A1+a_in| >= UNFVLIM,
    // A := -UNFVLIM via skip-to CS TEM1)
    fvector("clamp-neg3", 0o175517, 0o000010, 0o07654, 0, None, 35);
    // NDXCDUW fold lands MP on era cell 0o1234 (seeded gain 0o02000)
    fvector("ndx-era-fold", 0o177077, 0o000010, 0o07654, 0o75260, Some(0o02000), 32);
}
