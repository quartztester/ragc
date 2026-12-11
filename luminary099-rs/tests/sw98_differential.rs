//! sw-98 (batch 67): ROM-differential tests for the >30-band pivot roots
//! ENDBALL (b26), ZEROING1 (b37 loop), QUADGUID (b31 linear 32-word chain),
//! BACKP (b16 linear 37-word DAP head).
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
fn sw98_endball_diff() {
    for seed in [0o1234u16, 0o76000, 0o77777] {
        let mut c = cpu();
        c.write(0o4, 0o26 << 10);
        c.write(0o1337, seed);
        c.write(REG_A, 0o1);
        c.update_pc(0o2352);
        // TC 0o004640 raw-lands its full 12-bit field: bank-3 code area.
        let steps = run(&mut c, &[0o4640], 4);
        let p = sw::endball98(c.read(0o1337) as u16);
        assert_eq!(p.a, c.read(REG_A) as u16, "seed={seed:o} a");
        assert_eq!(p.z, c.read(REG_Z) as u16, "seed={seed:o} z");
        assert_eq!(p.q, c.read(REG_Q) as u16, "seed={seed:o} q");
        assert_eq!(p.steps, steps, "seed={seed:o} steps");
    }
}

#[test]
fn sw98_zeroing1_diff() {
    // pos arm loops (countdown via head TS of the CCS-decremented A);
    // zero arm -> TC Q (Z=2, Q=0o2401); neg arm lands 0o2401; -0 lands
    // 0o2402, both not entered.
    for (a0, l0) in [(0o3u16, 0o100u16), (0, 0o100), (0o176000, 0o100),
                     (0o177777, 0o100), (0o5, 0o102)] {
        let mut c = cpu();
        c.write(0o4, 0o37 << 10);
        c.write(REG_A, a0);
        c.write(REG_L, l0);
        for i in 0..4u16 {
            c.write((0o100 + i) as usize, 0o7777); // non-zero store targets
        }
        c.update_pc(0o2371);
        let steps = run(&mut c, &[2, 0o2401, 0o2402], 80);
        let buf0 = [0o7777u16; 4]; // pre-run seed (engine overwrote cells)
        let p = sw::zeroing1_98(a0, l0, c.read(0o4755) as u16, buf0);
        assert_eq!(p.steps, steps, "a0={a0:o} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "a0={a0:o} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "a0={a0:o} l");
        assert_eq!(p.q, c.read(REG_Q) as u16, "a0={a0:o} q");
        assert_eq!(p.z, c.read(REG_Z) as u16, "a0={a0:o} z");
        assert_eq!(p.zerondx, c.read(0o1571) as u16, "a0={a0:o} zerondx");
        for i in 0..4 {
            assert_eq!(p.buf[i], c.read((l0 + i as u16) as usize) as u16,
                "a0={a0:o} buf{i}");
        }
    }
}

#[test]
fn sw98_quadguid_diff() {
    // (ttf8, leadtime, fixloc): both TS-L clamp legs (band 0x4000 arms on
    // the first two) plus the FIXLOC=0o40 visible-store fold leg.
    for (ttf8, lead, fixloc) in [
        (0o150000u16, 0o177000u16, 0u16),
        (0o150000, 0o177000, 0o40),
        (0u16, 0u16, 0o40),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o31 << 10);
        c.write(0o1642, ttf8);   // TTF/8
        c.write(0o1426, lead);   // LEADTIME
        c.write(0o120, fixloc);  // FIXLOC
        c.write(0o130, 0o77u16); // BUF
        c.write(0o131, 0o66u16); // BUF+1
        c.write(0o154, 0o55u16); // MPAC
        for k in [0o72usize, 0o74, 0o76] { c.write(k, 0o7777); }
        c.write(REG_A, 0o1);
        c.write(REG_L, 0o7654u16);
        c.update_pc(0o3066);
        let steps = run(&mut c, &[0o3636], 40);
        let p = sw::quadguid98(
            c.read(0o1642) as u16, c.read(0o1426) as u16,
            c.read(0o4733) as u16, fixloc,
            0o77, 0o66, 0o55, c.read(0o4755) as u16,
        );
        let tag = format!("ttf8={ttf8:o} fixloc={fixloc:o}");
        assert_eq!(p.steps, steps, "{tag} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{tag} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{tag} l");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{tag} z");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{tag} q");
        assert_eq!(p.buf, c.read(0o130) as u16, "{tag} buf");
        assert_eq!(p.buf1, c.read(0o131) as u16, "{tag} buf1");
        assert_eq!(p.mpac, c.read(0o154) as u16, "{tag} mpac");
        assert_eq!(p.mode, c.read(0o163) as u16, "{tag} mode");
        for (o, k) in [(p.c32, 0o72usize), (p.c34, 0o74), (p.c36, 0o76)] {
            if fixloc == 0 {
                assert_eq!(o, None, "{tag} store@{k:o} must be invisible");
                assert_eq!(c.read(k) as u16, 0o7777, "{tag} cell {k:o}");
            } else {
                assert_eq!(o, Some(c.read(k) as u16), "{tag} store@{k:o}");
            }
        }
    }
}

#[test]
fn sw98_backp_diff() {
    for v in 0..2u16 {
        let (d1, jacc, r4, oxp, jrq, aoq, jrr, aor, r5, oyp, m11, oml, omh) =
            if v == 0 {
                (0o12000u16, 0o20000u16, 0o12345, 0o5000, 0o222, 0o100,
                 0o333, 0o200, 0o54321, 0o6000, 0o177777, 0o1000, 0o2000)
            } else {
                (0o175000u16, 0o177776u16, 0o70000, 0o20000, 0o177600, 0o12345,
                 0o40000, 0o77777, 0o12345, 0o70000, 0o50000, 0o77776, 0o77777)
            };
        let mut c = cpu();
        c.write(0o4, 0o16 << 10);
        c.write(0o1736, d1);      // DAPTEMP1
        c.write(0o1530, jacc);    // 1JACC
        c.write(0o1747, r4);      // DAPTREG4
        c.write(0o1440, oxp);     // OLDXFORP
        c.write(0o1744, 0o300u16);// JETRATE
        c.write(0o1430, 0o1111u16);// TRAPEDP
        c.write(0o1745, jrq);     // JETRATEQ
        c.write(0o1544, aoq);     // AOSQTERM
        c.write(0o1431, 0o2222u16);// TRAPEDQ
        c.write(0o1746, jrr);     // JETRATER
        c.write(0o1545, aor);     // AOSRTERM
        c.write(0o1432, 0o3333u16);// TRAPEDR
        c.write(0o1750, r5);      // DAPTREG5
        c.write(0o1441, oyp);     // OLDYFORP
        c.write(0o1414, m11);     // M11
        c.write(0o1426, oml);     // OMEGAU (k-1)
        c.write(0o1427, omh);     // OMEGAU+1 (k)
        c.write(REG_A, 0o1);
        c.write(REG_L, 0o7u16);
        c.update_pc(0o2316);
        let steps = run(&mut c, &[0o2266], 45);
        let p = sw::backp98(
            d1, jacc, r4, oxp, 0o300, 0o1111, jrq, aoq, 0o2222, jrr, aor,
            0o3333, r5, oyp, m11, oml, omh,
            c.read(0o3624) as u16, c.read(0o4736) as u16, c.read(0o7741) as u16,
        );
        let tag = format!("v{v}");
        assert_eq!(p.steps, steps, "{tag} steps");
        assert_eq!(p.a, c.read(REG_A) as u16, "{tag} a");
        assert_eq!(p.l, c.read(REG_L) as u16, "{tag} l");
        assert_eq!(p.z, c.read(REG_Z) as u16, "{tag} z");
        assert_eq!(p.q, c.read(REG_Q) as u16, "{tag} q");
        assert_eq!(p.jetrate, c.read(0o1744) as u16, "{tag} jetrate");
        assert_eq!(p.daptemp1, c.read(0o1736) as u16, "{tag} daptemp1");
        assert_eq!(p.daptreg4, c.read(0o1747) as u16, "{tag} daptreg4");
        assert_eq!(p.oldxforp, c.read(0o1440) as u16, "{tag} oldxforp");
        assert_eq!(p.trapdp, c.read(0o1430) as u16, "{tag} trapdp");
        assert_eq!(p.trapdq, c.read(0o1431) as u16, "{tag} trapdq");
        assert_eq!(p.trapdr, c.read(0o1432) as u16, "{tag} trapdr");
        assert_eq!(p.daptemp2, c.read(0o1737) as u16, "{tag} daptemp2");
        assert_eq!(p.oldyforp, c.read(0o1441) as u16, "{tag} oldyforp");
        assert_eq!(p.omegau, c.read(0o1426) as u16, "{tag} omegau");
        assert_eq!(p.omegau1, c.read(0o1427) as u16, "{tag} omegau1");
    }
}
