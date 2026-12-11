//! sw-102 (batch 71): ROM-differential tests for the STORV root
//! (b0o20:0o3616, AOSTASK_AND_AOSJOB.agc, COMANCHE-ABSENT) — the
//! GENTRAN INDEX-Q block-transfer chain plus the bank-3 `INDEX Q / TC 2`
//! return trampoline (TCF 0o6744 = "TCF Q+2": Q folded into the literal
//! TC), probed engine-first this batch.  Engine = ground truth.

use agc_sw_support::{storv_102, Storv102Out};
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

// Tail DXCH pair order (cells): UDB1, FIREDB, UDB4, COASTDB, UAXDIST,
// AXISDIST, DBB1, FIREDB+16D, DBB4, COASTDB+16D, AXDSTEM, AXISDIST+16D.
const TAIL_CELLS: [(u16, u16); 12] = [
    (0o135, 0o136), (0o1600, 0o1601), (0o137, 0o140), (0o1602, 0o1603),
    (0o141, 0o142), (0o1604, 0o1605), (0o143, 0o144), (0o1620, 0o1621),
    (0o145, 0o146), (0o1622, 0o1623), (0o147, 0o150), (0o1624, 0o1625),
];

#[test]
fn sw102_storv_diff() {
    for (tag, femp0) in [
        ("pos", 0o00101u16), ("zero", 0o00000u16),
        ("neg", 0o70000u16), ("mz", 0o77777u16), ("pos2", 0o03777u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o20 << 10);
        c.write(0o122, 0o00311); // ACCSW
        for i in 0..10 { c.write(0o123 + i, 0o4001 + i as u16); } // 1/ATEM1
        for i in 0..10 { c.write(0o1606 + i, 0o5001 + i as u16); } // 1/ANET1+16D
        c.write(0o61, 0o77777); // ITEMP1 (dead seed)
        c.write(0o151, femp0); c.write(0o152, 0o00102); // FLATEMP pair
        c.write(0o1554, 0o00777); c.write(0o1555, 0o03555); // FLAT pair
        c.write(0o1343, 0o01234); // DBVAL1
        for (j, (lo, hi)) in TAIL_CELLS.iter().enumerate() {
            c.write(*lo as usize, 0o2001 + j as u16);
            c.write(*hi as usize, 0o3001 + j as u16);
        }
        c.write(REG_A, 0o07777);
        c.write(REG_L, 0o05555);
        c.write(REG_Q, 0o01234); // dead: TC GENTRAN+1 parks 0o3622
        // capture operands BEFORE update_pc (sw-99 store-alias rule)
        let accsw = c.read(0o122) as u16;
        let nine = c.read(0o4320) as u16;
        let zero_cell = c.read(0o4755) as u16;
        let dbval1 = c.read(0o1343) as u16;
        let src: [u16; 10] = core::array::from_fn(|i| c.read(0o123 + i) as u16);
        let dst: [u16; 10] = core::array::from_fn(|i| c.read(0o1606 + i) as u16);
        let adres_l = c.read(0o3622) as u16; // ROM ADRES L word 0o123
        let adres_m = c.read(0o3623) as u16; // ROM ADRES M word 0o1606
        let femp = (c.read(0o151) as u16, c.read(0o152) as u16);
        let flt = (c.read(0o1554) as u16, c.read(0o1555) as u16);
        let pairs: [(u16, u16); 12] =
            core::array::from_fn(|i| (c.read(TAIL_CELLS[i].0 as usize) as u16,
                                      c.read(TAIL_CELLS[i].1 as usize) as u16));
        assert_eq!((adres_l, adres_m, nine), (0o123, 0o1606, 9),
            "{tag}: ADRES/NINE ROM consts");
        c.update_pc(0o3616);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            let run = (0o3616..=0o3621).contains(&z)
                || (0o3624..=0o3655).contains(&z)
                || (0o5544..=0o5562).contains(&z)
                || z == 0o6744 || z == 0o6745;
            if !run { break; }
            c.step();
            steps += 1;
            assert!(steps < 200, "{tag}: runaway");
        }
        let p = storv_102(accsw, nine, src, dst, adres_l, adres_m, femp, flt,
                          dbval1, zero_cell, pairs);
        let z = c.read(REG_Z) as u16;
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "accswv", eng c.read(0o1547) as u16, port p.accswv);
        for i in 0..10 {
            ck!(tag, "dst", eng c.read(0o1606 + i) as u16, port p.dst[i]);
            ck!(tag, "src", eng c.read(0o123 + i) as u16, port src[i]);
        }
        ck!(tag, "femp0", eng c.read(0o151) as u16, port p.flatemp_pair.0);
        ck!(tag, "femp1", eng c.read(0o152) as u16, port p.flatemp_pair.1);
        ck!(tag, "flat0", eng c.read(0o1554) as u16, port p.flat_pair.0);
        ck!(tag, "flat1", eng c.read(0o1555) as u16, port p.flat_pair.1);
        for k in 0..4 {
            let cell = [0o1560u16, 0o1561, 0o1563, 0o1562][k];
            ck!(tag, "pdb", eng c.read(cell as usize) as u16, port p.pdb[k]);
        }
        for k in 0..2 {
            ck!(tag, "paxd", eng c.read(0o1564 + k) as u16, port p.paxdist[k]);
        }
        for i in 0..12 {
            ck!(tag, "tail-lo", eng c.read(TAIL_CELLS[i].0 as usize) as u16,
                port p.tail[i].0);
            ck!(tag, "tail-hi", eng c.read(TAIL_CELLS[i].1 as usize) as u16,
                port p.tail[i].1);
        }
        // leg-boundary pins (engine-truth sanity; sw94-11 bubble included)
        let (ez, es): (u16, u32) = match (femp0, p.z) {
            _ if p.z == 0o3656 => (0o3656, 150),
            _ => (0o3676, 162 - match femp0 { 0 => 0, 0o70000 => 1, _ => 2 }),
        };
        ck!(tag, "pin-z", eng ez, port p.z);
        ck!(tag, "pin-steps", eng es, port p.steps);
        let _ = Storv102Out { ..p };
    }
}
