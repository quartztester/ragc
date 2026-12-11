//! sw-82 batch-51 differential: SENDPULS, COARS+1 continuation, CORSCHK2
//! (IMU_MODE_SWITCHING_ROUTINES.agc b0o7, all three SHARED-VERBATIM in
//! Comanche055) + HUGEQUOT/HAVEQUOT quotient tails and ACDT+C12 ch12 write
//! (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o16/b0o21, all COMANCHE-ABSENT).
//! Pool hygiene culls: COARSERR/VARDELAY already PORTED (VARDELAY only used
//! as landing pin here); CHNL12 = `EQUALS ITEMP6`, NEG1/NEG3 pool data —
//! data labels, not code roots.

use agc_sw_support::{acdtpc12, coarsp1, corschk2, havequot, hugequot,
                     sendpuls};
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
    c.write(0o4, bank << 10);
    for (j, w) in words.iter().enumerate() {
        assert_eq!(c.read(entry as usize + j), *w,
            "SELFCHECK ROM cell 0o{:o}", entry as usize + j);
    }
    c.update_pc(entry);
    c
}
macro_rules! ck {
    ($tag:expr, $name:expr, eng $e:expr, port $p:expr) => {
        assert_eq!($e, $p, "{} {}: eng {:06o}/{:04X} port {:06o}/{:04X}",
            $tag, $name, $e, $e, $p, $p);
    };
}

// ---------------------------------------------------------------------------
// SENDPULS @b7:0o3124..0o3130 (5 words): CAF pool 0o7743 / EXTEND / WOR
// CHAN14 / CAF 0o3740 window live / TCF raw-lands 0o3030 (VARDELAY
// trampoline; the TCF field is asserted verbatim, no Q park).
// ---------------------------------------------------------------------------
const SENDPULS_W: [u16; 5] = [0o037743, 0o000006, 0o005014, 0o033740,
                              0o013030];

#[test]
fn sendpuls_diff() {
    for (tag, ch14_0) in [("s1", 0o00000u16), ("s2", 0o7711),
                          ("s3", 0o1234)] {
        let mut c = win(0o7, 0o3124, &SENDPULS_W);
        c.write_io(0o14, ch14_0);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (caf1315, caf600) = (c.read(0o7743), c.read(0o3740));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3124 || z > 0o3130 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = sendpuls(0o044444, 0o12345, 0o06666, caf1315, caf600,
                         ch14_0);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "ch14", eng c.read_io(0o14), port p.ch14);
        assert_eq!(z, 0o3030, "{tag}: TCF raw land");
    }
}

// ---------------------------------------------------------------------------
// COARS+1 continuation @b7:0o3002..0o3006: CAF BIT6 / EXT WOR CHAN12 /
// CAF TWO / TS CDUIND (EB-window era cell 0o1474, latch-0 visible);
// landing Z=0o3007 (COARS1 head, body culled).
// ---------------------------------------------------------------------------
const COARSP1_W: [u16; 5] = [0o034746, 0o000006, 0o005012, 0o034752,
                             0o055474];

#[test]
fn coarsp1_diff() {
    for (tag, ch12_0) in [("c1", 0o4321u16), ("c2", 0o00000),
                          ("c3", 0o77777)] {
        let mut c = win(0o7, 0o3002, &COARSP1_W);
        c.write_io(0o12, ch12_0);
        c.write(REG_A, 0o000000); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (caf6, caf2) = (c.read(0o4746), c.read(0o4752));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3002 || z > 0o3006 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway");
        }
        let p = coarsp1(0, 0o12345, 0o06666, caf6, caf2, ch12_0);
        let z = c.read(REG_Z);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "ch12", eng c.read_io(0o12), port p.ch12);
        ck!(tag, "cduind", eng c.read(0o1474), port p.cduind);
        assert_eq!(z, 0o3007, "{tag}: COARS1 head land");
        assert_eq!(c.read(0o1474), 2, "{tag}: CDUIND set");
    }
}

// ---------------------------------------------------------------------------
// CORSCHK2 @b7:0o3076..0o3104: CCS ITEMP1 arms; pos -> TCF CHKCORS 0o3064,
// zero -> TCF ENDIMU 0o3622, -0 -> skip3 to EXT/BZMF re-entry 0o3076,
// neg -> AD COARSTOL (window word 0o3107 = 0o77511 live) then BZMF
// re-entry or TC ALARM fall (Q parks 0o3105).
// ---------------------------------------------------------------------------
const CORSCHK2_W: [u16; 7] = [0o010061, 0o013064, 0o013622, 0o063107,
                              0o000006, 0o063076, 0o005567];

#[test]
fn corschk2_diff() {
    for (tag, it0) in [("x1-pos", 0o00005u16), ("x2-zero", 0o00000),
                       ("x3-neg-bzmf", 0o77770), ("x4-neg-alarm", 0o40011),
                       ("x5-m0", 0o77777)] {
        let mut c = win(0o7, 0o3076, &CORSCHK2_W);
        c.write(0o61, it0);
        assert_eq!(c.read(0o61), it0, "{tag}: era seed visible");
        c.write(REG_A, 0o012345); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let coarstol = c.read(0o3107);
        let mut steps = 0u32;
        let mut z;
        loop {
            z = c.read(REG_Z);
            if z == 0o3076 && steps > 0 { break; }
            if z < 0o3076 || z > 0o3104 { break; }
            c.step(); steps += 1;
            assert!(steps < 12, "{tag}: runaway at Z=0o{:o}", z);
        }
        let p = corschk2(0o012345, 0o12345, 0o06666, it0, coarstol);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "it1", eng c.read(0o61), port it0);
    }
}

// ---------------------------------------------------------------------------
// TRIM_GIMBAL quotient tails @b0o21: HUGEQUOT 0o3177..0o3232 (CA POSMAX /
// TS L / DXCH A2CNTRAL) falling into HAVEQUOT 0o3202: the WCENTRAL/BIT9 MP
// rescale, K2CNTRAL/FUNCTION pair walks, BZMF +4 leg merge at DAS FUNCTION
// and the CCS FUNCTION arm table ending TS DEL. All legs land Z=0o3233.
// ---------------------------------------------------------------------------
const QUOT_W: [u16; 28] = [
    0o034733, 0o054001, 0o053746, 0o031742, 0o000006, 0o074743, 0o053742,
    0o000006, // 3177-3206
    0o031742, 0o053751, 0o031743, 0o000006, 0o063217, 0o000006, 0o031746,
    0o013221, // 3207-3216
    0o000006, 0o041746, 0o021751, 0o011750, 0o013227, 0o013226, 0o013231,
    0o011751, // 3217-3226
    0o034753, 0o013232, 0o044753, 0o055744, // 3227-3232
];
const HAVEQ_W: [u16; 25] = [
    0o031742, 0o000006, 0o074743, 0o053742, 0o000006, 0o031742, 0o053751,
    0o031743, // 3202-3210
    0o000006, 0o063217, 0o000006, 0o031746, 0o013221, 0o000006, 0o041746,
    0o021751, // 3211-3221
    0o011750, 0o013227, 0o013226, 0o013231, 0o011751, 0o034753, 0o013232,
    0o044753, 0o055744, // 3222-3232
];

type QuotSeed = (&'static str, u16, u16, u16, u16, u16, u16);

fn quot_seeds() -> [QuotSeed; 5] {
    // (tag, ACENTRAL seed, c1741, c1745, c1746, c1750, c1751)
    [
        ("q1-fall", 0o00010, 0o00001, 0o00003, 0o00007, 0o00000, 0o00000),
        ("q2-branch0", 0o00000, 0o00001, 0o00003, 0o00007, 0o00000, 0o00000),
        ("q3-brneg", 0o77770, 0o00040, 0o00012, 0o00000, 0o00100, 0o00005),
        ("q4-brposbig", 0o40000, 0o00040, 0o00012, 0o00000, 0o37000, 0o00000),
        ("q5-brm0", 0o77777, 0o00040, 0o00012, 0o00000, 0o77776, 0o77777),
    ]
}

#[test]
fn havequot_diff() {
    for (tag, ac, c1741, c1745, c1746, c1750, c1751) in quot_seeds() {
        let mut c = win(0o21, 0o3202, &HAVEQ_W);
        c.write(0o1741, c1741); c.write(0o1742, 0o00200);
        c.write(0o1743, ac); c.write(0o1745, c1745);
        c.write(0o1746, c1746); c.write(0o1750, c1750);
        c.write(0o1751, c1751); c.write(0o1744, 0o00000);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (bit9, bit1) = (c.read(0o4743), c.read(0o4753));
        let mut steps = 0u32;
        let mut z;
        loop {
            z = c.read(REG_Z);
            if z < 0o3202 || z > 0o3232 { break; }
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway at Z=0o{:o}", z);
        }
        let p = havequot(0o044444, 0o12345, 0o06666, c.read(0o1742), bit9,
                         ac, c1741, 0o00200, c1745, c1746, c1750, c1751,
                         bit1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        for k in 0..6 {
            let cell = [0o1741, 0o1742, 0o1745, 0o1746, 0o1750, 0o1751][k];
            ck!(tag, "cell", eng c.read(cell), port p.cells[k]);
        }
        ck!(tag, "del", eng c.read(0o1744), port p.del);
        assert_eq!(z, 0o3233, "{tag}: TS DEL landing");
    }
}

#[test]
fn hugequot_diff() {
    for (tag, ac, c1741, c1745, c1746, c1750, c1751) in quot_seeds() {
        let mut c = win(0o21, 0o3177, &QUOT_W);
        c.write(0o1741, c1741); c.write(0o1742, 0o00200);
        c.write(0o1743, ac); c.write(0o1745, c1745);
        c.write(0o1746, c1746); c.write(0o1750, c1750);
        c.write(0o1751, c1751); c.write(0o1744, 0o00000);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (posmax, bit9, bit1) =
            (c.read(0o4733), c.read(0o4743), c.read(0o4753));
        let mut steps = 0u32;
        let mut z;
        loop {
            z = c.read(REG_Z);
            if z < 0o3177 || z > 0o3232 { break; }
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway at Z=0o{:o}", z);
        }
        let p = hugequot(0o044444, 0o12345, 0o06666, posmax, bit9, ac,
                         c1741, 0o00200, c1745, c1746, c1750, c1751, bit1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "del", eng c.read(0o1744), port p.del);
        assert_eq!(z, 0o3233, "{tag}: TS DEL landing");
    }
}

// ---------------------------------------------------------------------------
// ACDT+C12 @b0o16:0o3742..0o3775 (26 words, terminates TC Q): dual EXT MP
// QACCDOT/RACCDOT stores, CCS NEGUQ/NEGUR arm tables feeding TS/ADS CHNL12,
// BGIM/RAND/AD/WORD ch12 sequence, CS CALLGMBL / MASK RCSFLAGS / TS
// RCSFLAGS, TC Q return (Q parks 0o3776). TS clamp on the MASK image lands
// Z=0o3776 skipping the return.
// ---------------------------------------------------------------------------
const ACDT_W: [u16; 28] = [
    0o041501, 0o000006, 0o071507, 0o023510, 0o041503, 0o000006, // 3742-3747
    0o071511, 0o023512, 0o011501, 0o034742, 0o013756, 0o034743, // 3750-3755
    0o054066, 0o011503, 0o034740, 0o013763, 0o034741, 0o026066, // 3756-3763
    0o043741, 0o000006, 0o002012, 0o060066, 0o000006, 0o001012, // 3764-3771
    0o044747, 0o071262, 0o055262, 0o000002, // 3772-3775
];

#[test]
fn acdtpc12_diff() {
    // (tag, neguq, negur, rcsflags_0, ch12_0)
    for (tag, nq, nr, rcs0, ch12_0) in [
        ("a1-pp", 0o00001u16, 0o00001u16, 0o00077u16, 0o7700u16),
        ("a2-zz", 0o00000, 0o00000, 0o00077, 0o7700),
        ("a3-nn", 0o77770, 0o77770, 0o00077, 0o0007),
        ("a4-m0", 0o77777, 0o77777, 0o00077, 0o7700),
        ("a5-pz", 0o00001, 0o00000, 0o00077, 0o7700),
        ("a6-clamp", 0o00001, 0o00001, 0o77777, 0o7777),
    ] {
        let mut c = win(0o16, 0o3742, &ACDT_W);
        c.write(0o1501, nq); c.write(0o1507, 0o00005);
        c.write(0o1503, nr); c.write(0o1511, 0o00040);
        c.write(0o1510, 0o00100); c.write(0o1512, 0o00200);
        c.write(0o066, 0o00000); c.write(0o1262, rcs0);
        c.write_io(0o12, ch12_0);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o12345);
        c.write(REG_Q, 0o06666);
        let (bgim, callg) = (c.read(0o3741), c.read(0o4747));
        let (b10, b9p, b12, b11p) =
            (c.read(0o4742), c.read(0o4743), c.read(0o4740),
             c.read(0o4741));
        let mut steps = 0u32;
        let mut z;
        loop {
            z = c.read(REG_Z);
            if z < 0o3742 || z > 0o3775 { break; }
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway at Z=0o{:o}", z);
        }
        let p = acdtpc12(0o044444, 0o12345, 0o06666, nq, 0o00005, nr,
                         0o00040, 0o00100, 0o00200, 0, bgim, callg, rcs0,
                         b10, b9p, b12, b11p, ch12_0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng z, port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "ch12", eng c.read_io(0o12), port p.ch12);
        ck!(tag, "chnl12", eng c.read(0o66), port p.chnl12);
        ck!(tag, "rcs", eng c.read(0o1262), port p.rcsflags);
        ck!(tag, "qa", eng c.read(0o1510), port p.qaccdot);
        ck!(tag, "ra", eng c.read(0o1512), port p.raccdot);
    }
}
