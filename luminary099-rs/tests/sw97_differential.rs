//! sw-97 (batch 66): ROM-differential tests for the b16/b17 RCS autopilot
//! roots PAXIS, PJETSLEC/SELECTP, DAMPING/RHCACTIV, RATERROR/ZEROENBL.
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
fn sw97_paxis_four_arms() {
    // arms: pos -> TC 0o5624; zero -> CA win2000 / TC 2000; neg -> TC 2000;
    // -0 -> CDUSAVE island, TC 1STOTWOS raw-landing stop pin 0o2256.
    for dz in [0o5000u16, 0, 0o176000, 0o177777] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        c.write(0o1756, dz); // DAPZRUPT
        c.write(0o12, 0o4321); // QRUPT
        c.write(0o16, 0o777); // BANKRUPT
        c.write(REG_A, 0o12345);
        c.write(REG_L, 0o555);
        c.write(0o1634, 0o7777); // CDUXD era
        c.write(0o1637, 0o10000); // DELCDUX era
        c.update_pc(0o2213);
        let steps = run(&mut c, &[0o5624, 0o2000, 0o2256], 40);
        let p = sw::paxis97(
            c.read(0o7732) as u16, 0, 0o777, 0o4321, 0o555, 0, dz,
            c.read(0o2000) as u16, c.read(0o1634) as u16, 0o10000,
        );
        assert_eq!(p.steps, steps, "dz={dz:o}");
        assert_eq!(p.z, c.read(REG_Z) as u16, "dz={dz:o}");
        assert_eq!(p.q, c.read(REG_Q) as u16, "dz={dz:o}");
        assert_eq!(p.a, c.read(REG_A) as u16, "dz={dz:o}");
        assert_eq!(p.l, c.read(REG_L) as u16, "dz={dz:o}");
        assert_eq!(p.time5, c.read(0o30) as u16, "dz={dz:o} time5");
        assert_eq!(p.bankrupt, c.read(0o16) as u16, "dz={dz:o} bank");
        assert_eq!(p.qrupt, c.read(0o12) as u16, "dz={dz:o} qrupt");
        assert_eq!(p.r1747, c.read(0o1747) as u16, "dz={dz:o} r1747");
        assert_eq!(p.r1750, c.read(0o1750) as u16, "dz={dz:o} r1750");
        assert_eq!(p.r1751, c.read(0o1751) as u16, "dz={dz:o} r1751");
    }
}

#[test]
fn sw97_pjetslec_four_arms() {
    // pos/neg run SELECTP single pass (ch6 word mask=0) then TC WRITEP
    // (raw land 0o5744); zero/-0 stop-pin 0o3446 via TCF (Q untouched).
    for (tjp, rot) in [(0o3000u16, 0u16), (0, 0), (0o176000, 1), (0o177777, 0)] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        c.write(0o1524, tjp); // TJP
        c.write(0o1742, 4); // NUMBERT
        c.write(0o1743, rot); // ROTINDEX
        c.write(REG_L, 0o4444);
        let mut typep = [0u16; 8];
        let mut jetsall = [0u16; 8];
        for i in 0..8 {
            typep[i] = c.read(0o3567 + i as usize) as u16;
            jetsall[i] = c.read(0o3560 + i as usize) as u16;
        }
        c.update_pc(0o3362);
        let steps = run(&mut c, &[0o5744, 0o3446], 80);
        let p = sw::pjetslec97(
            c.read(0o4753) as u16, tjp, 0, rot, 4,
            c.read(0o1260) as u16, jetsall, typep,
            c.read(0o6245) as u16, c.read(0o4752) as u16,
            c.read(0o4751) as u16, c.read(0o6245) as u16,
        );
        assert_eq!(p.steps, steps, "tjp={tjp:o}");
        assert_eq!(p.z, c.read(REG_Z) as u16, "tjp={tjp:o}");
        assert_eq!(p.q, c.read(REG_Q) as u16, "tjp={tjp:o}");
        assert_eq!(p.a, c.read(REG_A) as u16, "tjp={tjp:o}");
        assert_eq!(p.l, c.read(REG_L) as u16, "tjp={tjp:o}");
        assert_eq!(p.abstj, c.read(0o1736) as u16, "tjp={tjp:o} abstj");
        assert_eq!(p.poly, c.read(0o1740) as u16, "tjp={tjp:o} poly");
        assert_eq!(p.numbert, c.read(0o1742) as u16, "tjp={tjp:o} numbert");
        assert_eq!(p.rotidx, c.read(0o1743) as u16, "tjp={tjp:o} rotidx");
        assert_eq!(p.tempnum, c.read(0o1741) as u16, "tjp={tjp:o} tempnum");
        assert_eq!(p.nopjets, c.read(0o1521) as u16, "tjp={tjp:o} nopjets");
    }
}

#[test]
fn sw97_damping_five_arms() {
    // entry 0o2374 (both RHSHx zeroed by head) + RHCACTIV 0o2377 legs
    // (pos/zero/neg/-0 on RHSHQ & RHSHR), terminal TC ROT-TOUV raw land
    // 0o3200 with Q parked 0o2447.
    let cases = [
        (true, 0o7777u16, 0u16), (false, 0o5000, 0o5000),
        (false, 0, 0), (false, 0o177000, 0o177000),
        (false, 0o177777, 0o177777),
    ];
    for (entry, shq, shr) in cases {
        let mut c = cpu();
        c.write(0o4, 0o17 << 10);
        c.write(0o3, 1 << 8); // EB=1: the 0o14xx seeds (OMEGA@0o1422/23 =
                              // edit-plane cells 0o22/23 at EB=0) must land
                              // in plain Erasable[1] cells, as they do when
                              // DAP runs with the bank the executive pins.
        c.write(0o1462, shq); c.write(0o1463, shr);
        c.write(0o1444, 0o2000); // STIKSENS
        c.write(0o1422, 0o100); c.write(0o1423, 0o200); // OMEGAQ/R
        c.write(0o1455, 0o10); c.write(0o1456, 0o20); // QLAST/RLAST
        c.update_pc(if entry { 0o2374 } else { 0o2377 });
        let steps = run(&mut c, &[0o3200], 60);
        let p = sw::damping97(entry, c.read(0o4755) as u16, shq, shr,
            0o2000, 0o100, 0o200, 0o10, 0o20, c.read(0o2373) as u16);
        assert_eq!(p.steps, steps, "sh={shq:o}/{shr:o}");
        assert_eq!(p.z, c.read(REG_Z) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.q, c.read(REG_Q) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.a, c.read(REG_A) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.l, c.read(REG_L) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.t40, c.read(0o1740) as u16, "sh={shq:o}/{shr:o} t40");
        assert_eq!(p.t41, c.read(0o1741) as u16, "sh={shq:o}/{shr:o} t41");
        assert_eq!(p.qlast, c.read(0o1455) as u16, "sh={shq:o}/{shr:o} ql");
        assert_eq!(p.rlast, c.read(0o1456) as u16, "sh={shq:o}/{shr:o} rl");
        assert_eq!(p.qrd, c.read(0o1436) as u16, "sh={shq:o}/{shr:o} qrd");
        assert_eq!(p.rrd, c.read(0o1437) as u16, "sh={shq:o}/{shr:o} rrd");
    }
}

#[test]
fn sw97_raterror_islands() {
    // RATERROR zero-arm + ZEROENBL island, stop pin TC 0o6022 raw land.
    for (shq, shr, c1265) in [(0u16, 0u16, 0u16), (0o1234, 0o5670, 0o400)] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        c.write(0o1454, 0o1700); // PLAST
        c.write(0o1444, 0o2000); // STIKSENS
        c.write(0o1462, shq); c.write(0o1463, shr);
        c.write(0o1265, c1265);
        c.update_pc(0o3232);
        let steps = run(&mut c, &[0o6022], 50);
        let p = sw::raterror97(0o1700, shq, shr, c1265, 0o2000,
            c.read(0o3133) as u16);
        assert_eq!(p.steps, steps, "sh={shq:o}/{shr:o}");
        assert_eq!(p.z, c.read(REG_Z) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.q, c.read(REG_Q) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.a, c.read(REG_A) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.l, c.read(REG_L) as u16, "sh={shq:o}/{shr:o}");
        assert_eq!(p.t36, c.read(0o1736) as u16, "sh={shq:o}/{shr:o} t36");
        assert_eq!(p.plast, c.read(0o1454) as u16, "sh={shq:o}/{shr:o} plast");
        assert_eq!(p.cduxd, c.read(0o1634) as u16, "sh={shq:o}/{shr:o} cduxd");
        assert_eq!(p.shq, c.read(0o1462) as u16, "sh={shq:o}/{shr:o} shq");
        assert_eq!(p.shr, c.read(0o1463) as u16, "sh={shq:o}/{shr:o} shr");
        assert_eq!(p.c1265, c.read(0o1265) as u16, "sh={shq:o}/{shr:o} 1265");
    }
}
