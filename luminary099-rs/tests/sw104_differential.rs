//! sw-104 (batch 73): ROM-differential tests for the STARTDAP and ABRTJASK
//! roots (both COMANCHE-ABSENT, L131-only) — each engine-probed first this
//! batch.  STARTDAP: 40-step deterministic IBNKCALL/ZATTEROR glue + 69-word
//! single-leg body, closes on `TCF RESUME` (Z = 0o5270, landing not entered).
//! ABRTJASK: head CCS-Q dispatch over four raw-16 Q legs (pos / band-01 /
//! -0), the engine TS/DXCH op semantics (TS-L slot-1 alias, `oc`-corrected
//! stores, octal-consecutive DXCH pairs), the ABTKLEAN KILLGROUPS zeroing
//! and the P-RATE-style `TC 2` BOUNCE RETURN (cell-2 dispatch re-decodes the
//! outer parked Q word 0o3466 → Z = 0o3466, Q = 3).
//! Engine = ground truth.

use agc_sw_support::{abrtjask_104, startdap_104};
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

/// Engine INDEX-Q decode of the `CA 0o3476` word: stock INDEX fetch fold
/// `inst = OverflowCorrected(AddSP16(SignExtend(idx), SignExtend(word)))`
/// masked 0o77777 (agc_engine.c SignExtend :1000-1004, AddSP16 :1142-1152
/// end-around on bit-16 overflow only, OverflowCorrected :1043-1047 folds
/// bit15 into bit14 dropping bit14, fetch :2472-2475).  Register-sourced
/// INDEX (k < 0o20, here Q) charges IndexValue through OverflowCorrected
/// (:2851-2862).  sw-114: the old plain s15_add end-around was a ragc-only
/// quirk — band37 (Q = 0o37777) now folds 033476 + 037777 ->
/// OC(073475) = 033475 = CA 03475, and mzero (Q = -0 -> OC = 040000)
/// folds to 073476 = MASK 03476; the op field still re-decodes per band.
fn fold_res(word: u32, q0: u16) -> u32 {
    let oc = |v: u32| (v & 0o37777) | ((v >> 1) & 0o40000);
    let se = |v: u32| (v & 0o77777) | ((v << 1) & 0o100000);
    let idx = oc(q0 as u32); // Q is a register cell (< 0o20)
    let mut sum = se(idx) + se(word);
    if sum & 0o200000 != 0 {
        sum = (sum + 1) & 0o177777;
    }
    (oc(sum)) & 0o77777
}

// ------------------------------- STARTDAP ---------------------------------

/// The 49 zero-stores (glue ZATTEROR blocks + the two body zero blocks).
const SD_ZERO_CELLS: [usize; 49] = [
    // ZATTEROR (glue)
    0o1634, 0o1635, 0o1636, 0o1637, 0o1640, 0o1641, 0o1642, 0o1643, 0o1644,
    0o1274, 0o1275, 0o1276,
    // body 31-word block
    0o1524, 0o1525, 0o1526, 0o1421, 0o1422, 0o1423, 0o1430, 0o1431, 0o1432,
    0o1536, 0o1537, 0o1540, 0o1541, 0o1424, 0o1425, 0o1501, 0o1503, 0o1544,
    0o1545, 0o1510, 0o1512, 0o1502, 0o1630, 0o1632, 0o1631, 0o1633, 0o1460,
    0o1461, 0o1766, 0o1767, 0o1770,
    // body 6-word TIME block
    0o1467, 0o1471, 0o1465, 0o1472, 0o1473, 0o1474,
];

#[test]
fn sw104_startdap_diff() {
    for (tag, q0, rcs0) in [
        ("a", 0o1234u16, 0o177777u16),
        ("b", 0o7777u16, 0o00000u16),
        ("c", 0o0000u16, 0o40000u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 0o16 << 10); // fbank window 16 (row 0o14)
        c.write(REG_A, 0o44444);
        c.write(REG_L, 0o05670);
        c.write(REG_Q, q0);
        c.write(0o1262, rcs0);
        c.write(0o1263, 0o12345);
        c.write(0o1264, 0o54321);
        c.write(0o1440, 0o11);
        c.write(0o1441, 0o22);
        // operands BEFORE update_pc (sw-99)
        let cdux = c.read(0o32) as u16;
        let cduy = c.read(0o33) as u16;
        let cduz = c.read(0o34) as u16;
        let rcsgts0 = c.read(0o1262) as u16;
        let manflag = c.read(0o2202) as u16;
        let bit12 = c.read(0o4740) as u16;
        let four = c.read(0o4751) as u16;
        let posmax = c.read(0o4733) as u16;
        let dapz = c.read(0o4363) as u16;
        let two = c.read(0o4752) as u16;
        let pax_win = (c.read(0o2204) as u16, c.read(0o2205) as u16);
        let pair1263 = (c.read(0o1263) as u16, c.read(0o1264) as u16);
        let pair1440 = (c.read(0o1440) as u16, c.read(0o1441) as u16);
        let ms100 = c.read(0o7732) as u16;
        c.update_pc(0o2046);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            let run = (0o2046..=0o2205).contains(&z)
                || (0o4674..=0o4713).contains(&z)
                || z == 0o0002
                || z == 0o0072;
            if !run {
                break;
            }
            let prev1430 = c.read(0o1430) as u16;
            c.step();
            steps += 1;
            if tag == "a" && (c.read(0o1430) as u16) != prev1430 {
                eprintln!("T{steps:03} exec={z:06o} word={:06o} 1430: {:06o} -> {:06o}",
                    c.read(z as usize), prev1430, c.read(0o1430));
            }
            assert!(steps < 300, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = startdap_104(
            cdux, cduy, cduz, rcsgts0, manflag, bit12, four, posmax, dapz,
            two, pax_win, pair1263, pair1440, ms100,
        );
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "1262", eng c.read(0o1262) as u16, port p.rcsgts);
        ck!(tag, "1263", eng c.read(0o1263) as u16, port p.pax_pair.0);
        ck!(tag, "1264", eng c.read(0o1264) as u16, port p.pax_pair.1);
        ck!(tag, "1440", eng c.read(0o1440) as u16, port p.gmb_pair.0);
        ck!(tag, "1441", eng c.read(0o1441) as u16, port p.gmb_pair.1);
        ck!(tag, "1442", eng c.read(0o1442) as u16, port p.oldzforq);
        ck!(tag, "1534", eng c.read(0o1534) as u16, port p.skipuv);
        ck!(tag, "1535", eng c.read(0o1535) as u16, port p.skipuv);
        ck!(tag, "1466", eng c.read(0o1466) as u16, port p.t6);
        ck!(tag, "1470", eng c.read(0o1470) as u16, port p.t6);
        ck!(tag, "1756", eng c.read(0o1756) as u16, port p.dapz);
        ck!(tag, "1433", eng c.read(0o1433) as u16, port p.ntraps);
        ck!(tag, "1434", eng c.read(0o1434) as u16, port p.ntraps);
        ck!(tag, "1435", eng c.read(0o1435) as u16, port p.ntraps);
        ck!(tag, "72", eng c.read(0o72) as u16, port p.pair72.0);
        ck!(tag, "73", eng c.read(0o73) as u16, port p.pair72.1);
        for cell in SD_ZERO_CELLS {
            // 0o1430/0o1431 = TIME5/TIME6 hardware registers: the body's
            // `CA MS100 / TS TIME5` and `CA POSMAX / TS TIME6` land
            // non-zero values in the timers, visible through the
            // Erasable[0] plane alias at EB=0 (fix5). Every other listed
            // cell really is zeroed.
            let want = match cell {
                0o1430 => p.a,
                0o1431 => p.t6,
                _ => 0,
            };
            ck!(tag, &format!("zero {cell:o}"), eng c.read(cell) as u16, port want);
        }
        ck!(tag, "zerocount", eng SD_ZERO_CELLS.len() as u32, port p.zero_stores);
    }
}

// ------------------------------- ABRTJASK ---------------------------------

#[test]
fn sw104_abrtjask_diff() {
    for (tag, q0) in [
        ("pos", 0o2001u16),
        ("b2000", 0o2000u16),
        ("band37", 0o37777u16),
        ("mzero", 0o100000u16),
        ("zero", 0o00000u16),
    ] {
        let mut c = cpu();
        c.write(0o4, 5 << 10); // fbank window 5
        c.write(0o3, 1 << 8); // EB=1 (see above).
        c.write(REG_A, 0o44444);
        c.write(REG_L, 0o05670);
        c.write(REG_Q, q0);
        c.write(0o757, 0o17);
        c.write(0o760, 0o11111);
        c.write(0o106, 0o31);
        c.write(0o111, 0o077777); // bit14 clear: MASK result stays band 00
        c.write(0o101, 0o55);
        c.write(0o74, 0o66);
        c.write(0o107, 0o177);
        c.write(0o1343, 0o1343);
        c.write(0o1341, 0o1341);
        c.write(0o1342, 0o1342);
        c.write(0o1251, 0o151);
        c.write(0o1252, 0o152);
        c.write_io(0o11, 0o07777);
        // operands BEFORE update_pc (sw-99)
        let l0 = c.read(REG_L) as u16;
        let w3477 = c.read(0o3477) as u16;
        let fres = fold_res(0o33476, q0);
        let fold_mask = (fres >> 12) & 7 == 7;
        let foldv = c.read((fres & 0o7777) as usize) as u16;
        let c757_0 = c.read(0o757) as u16;
        let c760_0 = c.read(0o760) as u16;
        let c106_0 = c.read(0o106) as u16;
        let c111_0 = c.read(0o111) as u16;
        let c101_0 = c.read(0o101) as u16;
        let c74_0 = c.read(0o74) as u16;
        let dapbits = c.read(0o3501) as u16;
        let onedegdb = c.read(0o3502) as u16;
        let bit10000 = c.read(0o4737) as u16;
        let bit100 = c.read(0o4745) as u16;
        let prio30 = c.read(0o4355) as u16;
        let seven_c = c.read(0o4735) as u16;
        let two_c = c.read(0o4752) as u16;
        let t24 = c.read(0o24) as u16;
        let t25 = c.read(0o25) as u16;
        let sv_a = c.read(0o3474) as u16;
        let sv_b = c.read(0o3475) as u16;
        let kg_seed = [
            c.read(0o755) as u16, c.read(0o756) as u16, c.read(0o751) as u16,
            c.read(0o752) as u16, c.read(0o763) as u16, c.read(0o764) as u16,
        ];
        let c1341_0 = c.read(0o1341) as u16;
        let c1342_0 = c.read(0o1342) as u16;
        let c1251_0 = c.read(0o1251) as u16;
        let c1252_0 = c.read(0o1252) as u16;
        let c1343_0 = c.read(0o1343) as u16;
        let c107_0 = c.read(0o107) as u16;
        let hi77777 = c.read(0o4754) as u16;
        let io11_0 = c.read_io(0o11);
        c.update_pc(0o3417);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z) as u16;
            let run = (0o3417..=0o3465).contains(&z)
                || (0o2653..=0o2664).contains(&z)
                || z == 0o0002;
            if !run {
                break;
            }
            c.step();
            steps += 1;
            assert!(steps < 200, "{tag}: runaway z={:06o}", c.read(REG_Z));
        }
        let p = abrtjask_104(
            q0, l0, w3477, foldv, fold_mask, c757_0, c760_0, c106_0, c111_0, c101_0,
            c74_0, dapbits, onedegdb, bit10000, bit100, prio30, seven_c,
            two_c, t24, t25, sv_a, sv_b, c1341_0, c1342_0, c1251_0, c1252_0,
            c1343_0, c107_0, kg_seed, hi77777, io11_0,
        );
        ck!(tag, "a", eng c.read(REG_A) as u16, port p.a);
        ck!(tag, "l", eng c.read(REG_L) as u16, port p.l);
        ck!(tag, "q", eng c.read(REG_Q) as u16, port p.q);
        ck!(tag, "z", eng c.read(REG_Z) as u16, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "1010", eng c.read(0o1010) as u16, port p.modreg);
        ck!(tag, "1162", eng c.read(0o1162) as u16, port p.dispdex);
        ck!(tag, "106", eng c.read(0o106) as u16, port p.flg10);
        ck!(tag, "111", eng c.read(0o111) as u16, port p.dapbools);
        ck!(tag, "1343", eng c.read(0o1343) as u16, port p.db);
        ck!(tag, "101", eng c.read(0o101) as u16, port p.flg5);
        ck!(tag, "107", eng c.read(0o107) as u16, port p.lrby);
        ck!(tag, "74", eng c.read(0o74) as u16, port p.flg0);
        ck!(tag, "1341", eng c.read(0o1341) as u16, port p.te.0);
        ck!(tag, "1342", eng c.read(0o1342) as u16, port p.te.1);
        ck!(tag, "1251", eng c.read(0o1251) as u16, port p.avg.0);
        ck!(tag, "1252", eng c.read(0o1252) as u16, port p.avg.1);
        for (i, cell) in [0o755, 0o756, 0o751, 0o752, 0o763, 0o764].iter().enumerate() {
            ck!(tag, "kg", eng c.read(*cell) as u16, port p.kg[i]);
        }
        ck!(tag, "757", eng c.read(0o757) as u16, port p.w757);
        ck!(tag, "760", eng c.read(0o760) as u16, port p.w760);
        ck!(tag, "io11", eng c.read_io(0o11), port p.io11);
    }
}
