//! sw-77 batch-46 differential: STARTSB1.
//! Engine (ragc-core on LUMINARY131 rope, bank-pinned window) vs the
//! agc-sw-support port. Every vector asserts registers, step count and
//! touched cells. Stop rule: break before executing any word at
//! >= STARTSB2 (0o3157) -- covers the unconditional-TCF landings, the
//! INCR fall-through and the CCS skip-lands identically.

use agc_sw_support::startsb1;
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

const STARTSB1: [u16; 35] = [0o034733,0o054026,0o067751,0o054027,0o067752,
    0o054030,0o035015,0o054003,0o044737,0o071262,0o055262,0o034733,0o055466,
    0o000006,0o003013,0o034755,0o055465,0o055472,0o044751,0o070111,0o054111,
    0o000006,0o033360,0o053264,0o040107,0o074735,0o000006,0o013157,0o024006,
    0o011674,0o013154,0o025674,0o011675,0o013157,0o025675];

#[test]
fn startsb1_diff() {
    let mut s = win(0o5, 0o3114, &STARTSB1);
    // ROM pool constants the root reads live.
    assert_eq!(s.read(0o4733), 0o37777);   // PO SMAX
    assert_eq!(s.read(0o7751), 0o77775);   // MINUS2
    assert_eq!(s.read(0o7752), 0o77776);   // NEGONE
    assert_eq!(s.read(0o5015), 0o03000);   // EBANK6 (pre-shifted bank 6)
    assert_eq!(s.read(0o4737), 0o10000);   // BIT13
    assert_eq!(s.read(0o4755), 0o000000);  // ZERO
    assert_eq!(s.read(0o4751), 0o000004);  // ACCSOKAY
    assert_eq!(s.read(0o4735), 0o40000);   // LRBYBIT
    assert_eq!(s.read(0o3357), 0o02024);   // IDLEADR lo word (2CADR)
    for (tag, rcsw, dap, flg11, t5, stilh, stilv, io13) in [
        ("s1-taken",    0o77776u16, 0o77777u16, 0o40000u16, (0o23456u16, 0o34567u16), 0o00012u16, 0o00007u16, 0o41234u16),
        ("s2-ccs-zero", 0o77776u16, 0o77777u16, 0o000000u16, (0o23456, 0o34567), 0o000000, 0o000000, 0o41234),
        ("s3-pos-pos",  0o77776u16, 0o77777u16, 0o000000u16, (0o23456, 0o34567), 0o000005, 0o000003, 0o41234),
        ("s4-neg-zero", 0o000017u16, 0o000017u16, 0o000000u16, (0o23456, 0o34567), 0o40010, 0o000000, 0o000000),
        ("s5-neg-neg",  0o000017u16, 0o000017u16, 0o000000u16, (0o23456, 0o34567), 0o77770, 0o50000, 0o000001),
        ("s6-h-minus0", 0o000017u16, 0o000017u16, 0o000000u16, (0o23456, 0o34567), 0o77777, 0o000001, 0o000001),
        ("s7-v-minus0", 0o000017u16, 0o000017u16, 0o000000u16, (0o23456, 0o34567), 0o000001, 0o77777, 0o000001),
        ("s8-clear",    0o000000u16, 0o77777u16, 0o000007u16, (0o000000, 0o000000), 0o000001, 0o000001, 0o77777),
    ] {
        let mut c = win(0o5, 0o3114, &STARTSB1);
        let idle = (c.read(0o3357), c.read(0o3360));
        c.write(0o1262, rcsw); c.write(0o111, dap); c.write(0o107, flg11);
        c.write(0o1263, t5.0); c.write(0o1264, t5.1);
        // STILBADH/V live in the era EB window (ram[ebank][0x34/0x35]):
        // seed through ebank 7, then reset the reg so the engine's own
        // TS EBANK / INCR BBANK reproduce BB 0o12006 -> 0o12007.
        c.write(3, 0o3400);
        c.write(0o1674, stilh); c.write(0o1675, stilv);
        c.write(3, 0);
        c.write_io(0o13, io13);
        c.write(REG_A, 0o044444); c.write(REG_L, 0o055555);
        c.write(REG_Q, 0o06666);
        let mut steps = 0u32;
        loop {
            if c.read(REG_Z) >= 0o3157 { break; }
            c.step(); steps += 1;
            assert!(steps < 60, "{tag}: runaway");
        }
        let p = startsb1(rcsw, dap, flg11, t5, stilh, stilv, io13,
            0o055555, 0o06666, idle);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "rcs", eng c.read(0o1262), port p.rcs);
        ck!(tag, "dap", eng c.read(0o111), port p.dapbools);
        ck!(tag, "t5a", eng c.read(0o1263), port p.t5.0);
        ck!(tag, "t5b", eng c.read(0o1264), port p.t5.1);
        ck!(tag, "io13", eng c.read_io(0o13), port p.io13);
        ck!(tag, "bb", eng c.read(6), port p.bb);
        ck!(tag, "eb", eng c.read(3), port p.eb);
        // STILBADH/V seed-slot is ram[ebank=7] (engine's ebank at the
        // CCS arms; on the BZF-taken leg the engine left EB at 6, so
        // point EB at 7 explicitly to inspect the seeded slot).
        c.write(3, 0o3400);
        ck!(tag, "stilh", eng c.read(0o1674), port p.stilh);
        ck!(tag, "stilv", eng c.read(0o1675), port p.stilv);
        // T6NEXT/NXT6ADR/NEXTP stored while the engine's ebank was 6:
        // re-point EB (regs write only; nothing else runs) to assert.
        c.write(3, 0o3000);
        ck!(tag, "t6", eng c.read(0o1466), port p.t6next);
        ck!(tag, "nxt6", eng c.read(0o1465), port p.nxt6adr);
        ck!(tag, "nextp", eng c.read(0o1472), port p.nextp);
    }
}


// ---------------------------------------------------------------------------
// DGCHECK (P20-P25.agc b0o25 @0o3425)
// ---------------------------------------------------------------------------
const DGCHECK: [u16; 15] = [
    0o054061, 0o000006, 0o002033, 0o054001, 0o040061, 0o071112, 0o060001,
    0o057112, 0o070061, 0o060001, 0o010000, 0o003264, 0o052064, 0o021101,
    0o000002,
];

#[test]
fn dgcheck_diff() {
    for (a0, oa) in [
        (0o000000u16, 0o000000u16),                          // CCS zero arm
        (0o177777u16, 0o77777u16),                           // -0 arm
        (0o12345u16, 0o12345u16),                            // pos -> RESAMPLE
        (0o177776u16, 0o40000u16),                           // neg -> DXCH/DAS
    ] {
        let mut c = win(0o25, 0o3425, &DGCHECK);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o3777);
        c.write(0o0061, 0o12345);                            // ITEMP1 dies
        c.write(0o0063, 0o000001);
        c.write(0o0064, 0o000002);
        c.write(0o1112, oa);                                 // OLDATAGD
        c.write(0o1100, 0o000010);
        c.write(0o1101, 0o110000);
        assert_eq!(c.read(0o1112), oa);                      // fixed-range seed
        assert_eq!(c.read_io(0o033), 0o77777);               // boot hardwire
        // RAM cells carry the engine's 15-bit store mask; hand the
        // post-mask values to the port.
        let i3s = (c.read(0o0063), c.read(0o0064));
        let sss = (c.read(0o1100), c.read(0o1101));
        let mut steps = 0u32;
        let mut z;
        let a;
        loop {
            z = c.read(REG_Z);
            if z == 0o3264 || z == 0o0002 { break; }
            c.step();
            steps += 1;
            assert!(steps <= 16);
        }
        a = c.read(REG_A);
        let q = c.read(REG_Q);
        let l = c.read(REG_L);
        let p = agc_sw_support::dgcheck(a0, oa, i3s, sss, 0o3777);
        ck!(oa, "steps", eng steps, port p.steps);
        ck!(oa, "a", eng a, port p.a);
        ck!(oa, "l", eng l, port p.l);
        ck!(oa, "q", eng q, port p.q);
        ck!(oa, "z", eng z, port p.z);
        ck!(oa, "itemp1", eng c.read(0o0061), port p.itemp1);
        ck!(oa, "oa", eng c.read(0o1112), port p.oldatagd);
        ck!(oa, "i3", eng (c.read(0o0063), c.read(0o0064)).0, port p.i3.0);
        ck!(oa, "i3+1", eng (c.read(0o0063), c.read(0o0064)).1, port p.i3.1);
        ck!(oa, "ss", eng (c.read(0o1100), c.read(0o1101)).0, port p.ss.0);
        ck!(oa, "ss+1", eng (c.read(0o1100), c.read(0o1101)).1, port p.ss.1);
        assert_eq!(c.read_io(0o033), 0o77777);               // no RAND w-back
    }
}

// ---------------------------------------------------------------------------
// CHKLASTY (LANDING_ANALOG_DISPLAYS.agc b0o21 @0o2642)
// ---------------------------------------------------------------------------
const CHKLASTY: [u16; 15] = [
    0o050065, 0o011676, 0o012650, 0o012661, 0o012655, 0o012661, 0o050065,
    0o031700, 0o000006, 0o062700, 0o012661, 0o050065, 0o041700, 0o000006,
    0o062715,
];

#[test]
fn chklasty_diff() {
    for (armval, idx5, lv) in [
        (0o000001u16, 0o000000u16, [0o077777u16, 0, 0, 0]),  // pos BZMF taken
        (0o000001u16, 0o000001u16, [0, 0o12345, 0, 0]),      // pos fold TCF
        (0o000000u16, 0o000000u16, [0u16; 4]),               // zero -> LASTOK
        (0o077777u16, 0o000000u16, [0u16; 4]),               // -0 -> LASTOK
        (0o070001u16, 0o000000u16, [0o077776u16, 0, 0, 0]),  // neg CS fall
        (0o070001u16, 0o000000u16, [0o000000u16, 0, 0, 0]),  // neg CS taken
    ] {
        let mut c = win(0o21, 0o2642, &CHKLASTY);
        c.write(REG_A, 0o000000);
        c.write(REG_Q, 0o3777);
        c.write(0o0065, idx5);                                // ITEMP5
        // w0 INDEX ITEMP5 arms the operand latch: the engine CCS tests
        // the FOLDED cell C(1676 + idx5), EB window at ebank 0.
        let cc = (0o1676 + idx5) as usize;
        c.write(cc, armval);
        assert_eq!(c.read(cc), armval);
        for j in 0..4usize {
            let cell = (0o1700 + j as u16) as usize;
            c.write(cell, lv[j]);                            // EB window fold
            assert_eq!(c.read(cell), lv[j]);
        }
        let mut steps = 0u32;
        let mut z;
        let a;
        loop {
            z = c.read(REG_Z);
            if z >= 0o2661 { break; }
            c.step();
            steps += 1;
            assert!(steps <= 10);
        }
        a = c.read(REG_A);
        let q = c.read(REG_Q);
        let p = agc_sw_support::chklasty(0o3777, idx5, armval, lv);
        ck!(armval, "steps", eng steps, port p.steps);
        ck!(armval, "a", eng a, port p.a);
        ck!(armval, "q", eng q, port p.q);
        ck!(armval, "z", eng z, port p.z);
    }
}

// ---------------------------------------------------------------------------
// GLOCKCHK (T4RUPT_PROGRAM.agc b0o6 @0o2441)
// ---------------------------------------------------------------------------
const GLOCKCHK: [u16; 14] = [
    0o062512, 0o000006, 0o062464, 0o062513, 0o000006, 0o062462, 0o034750,
    0o000006, 0o002012, 0o010000, 0o012462, 0o004674, 0o017135, 0o036245,
];

#[test]
fn glockchk_diff() {
    for (a0, c12) in [
        (0o000000u16, 0o000000u16),                          // band 1
        (0o15000u16, 0o000000u16),                           // band 2
        (0o17343u16, 0o000000u16),                           // RAND 0: TC 4674
        (0o17343u16, 0o000010u16),                           // RAND 10: TCF leg
    ] {
        let mut c = win(0o06, 0o2441, &GLOCKCHK);
        c.write(REG_A, a0);
        c.write(REG_Q, 0o3777);
        c.write_io(0o012, c12);
        assert_eq!(c.read_io(0o012), c12);
        let (m70, m15) = (c.read(0o2512), c.read(0o2513));
        let mut steps = 0u32;
        let mut z;
        let a;
        loop {
            z = c.read(REG_Z);
            if z >= 0o2457 { break; }
            c.step();
            steps += 1;
            assert!(steps <= 14);
        }
        a = c.read(REG_A);
        let q = c.read(REG_Q);
        let p = agc_sw_support::glockchk(a0, 0o3777, m70, m15, c12);
        ck!(a0, "steps", eng steps, port p.steps);
        ck!(a0, "a", eng a, port p.a);
        ck!(a0, "q", eng q, port p.q);
        ck!(a0, "z", eng z, port p.z);
    }
}
