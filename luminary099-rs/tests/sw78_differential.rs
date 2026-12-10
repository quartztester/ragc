//! sw-78 batch-47 differential: GETROOT, GMERGE, AX*SR*T, UPRPT1,
//! DUMMYJOB, 8192AUG. Engine (ragc-core on the LUMINARY131 rope,
//! bank-pinned FBANK window) vs the agc-sw-support ports. Every vector
//! asserts registers, step counts and touched cells. Break predicate: Z
//! outside the root's own word window (external TC/TCF/CCS-skip landings
//! and next-section heads all stop BEFORE executing the landing word).

use agc_sw_support::{aug8192, axsrst, dummyjob, gmerge, getroot, uprpt1};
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
// GETROOT (TRIM_GIMBAL_CONTROL_SYSTEM.agc b0o21 @0o3302, 16 words)
// ---------------------------------------------------------------------------
const GETROOT: [u16; 16] = [
    0o031741, 0o000006, 0o071740, 0o053751, 0o031742, 0o000006, 0o071740,
    0o027751, 0o054001, 0o013315, 0o027750, 0o011744, 0o013523, 0o013565,
    0o013322, 0o013565,
];

#[test]
fn getroot_diff() {
    // era cells live in the EB window at ebank 0 (root never moves EB).
    for (tag, k2c, k2c1, kc, del, fn0_0, fn1_0, l0) in [
        // pos leg: DEL > 0 -> TCF RSTOFGTS, no TS clamp (small product).
        ("g1-pos",       0o00001u16, 0o00000u16, 0o00001u16, 0o00005u16, 0o00002u16, 0o00003u16, 0o00000u16),
        // neg leg: DEL < 0 -> CCS skips 2 -> TCF NEGATE.
        ("g2-neg",       0o00001, 0o00001, 0o00002, 0o77777, 0o00000, 0o00000, 0o00000),
        // zero leg: skips the RSTOFGTS TCF -> NEGUSUM.
        ("g3-zero",      0o00002, 0o00000, 0o00001, 0o00000, 0o00000, 0o00000, 0o00000),
        // -0 leg: CCS skips 3 -> the tail NEGUSUM TCF.
        ("g4-minus0",    0o00001, 0o00000, 0o00001, 0o77776, 0o00000, 0o00000, 0o00000),
        // big-mag leg: negative KCENTRAL x negative K2CNTRAL pair, FUNCTION
        // seeds skewed; drives ADS outputs and the L cell store.
        ("g5-big",       0o12345, 0o75525, 0o77770, 0o00010, 0o60000, 0o17452, 0o037777),
        // TS-clamp-armed leg: fn1m = L seed such that ADS leaves A in the
        // 0x4000 band -> ADS FUNCTION restored (steps stay 12).
        ("g6-clamp",     0o00001, 0o00000, 0o00004, 0o00001, 0o00000, 0o00000, 0o00000),
    ] {
        let mut c = win(0o21, 0o3302, &GETROOT);
        c.write(0o1740, kc); c.write(0o1741, k2c); c.write(0o1742, k2c1);
        c.write(0o1744, del); c.write(0o1750, fn0_0); c.write(0o1751, fn1_0);
        c.write(REG_A, 0o044444); c.write(REG_L, l0); c.write(REG_Q, 0o06666);
        let (kc, k2c, k2c1) = (c.read(0o1740), c.read(0o1741), c.read(0o1742));
        let (del, fn0_0, fn1_0) = (c.read(0o1744), c.read(0o1750), c.read(0o1751));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3302 || z >= 0o3322 { break; }
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway");
        }
        let p = getroot(0o044444, l0, 0o06666, k2c, k2c1, kc, del, fn0_0, fn1_0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "fn0", eng c.read(0o1750), port p.fn0);
        ck!(tag, "fn1", eng c.read(0o1751), port p.fn1);
        ck!(tag, "del", eng c.read(0o1744), port del);
    }
}

// ---------------------------------------------------------------------------
// GMERGE (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3471, 16 words)
// ---------------------------------------------------------------------------
const GMERGE: [u16; 16] = [
    0o000006, 0o074744, 0o054062, 0o030070, 0o000006, 0o074743, 0o054070,
    0o030001, 0o000006, 0o074736, 0o026062, 0o000006, 0o030071, 0o067752,
    0o010000, 0o013534,
];

#[test]
fn gmerge_diff() {
    let mut chk = win(0o7, 0o3471, &GMERGE);
    // ROM/pool constants the root reads live.
    assert_eq!(chk.read(0o4744), 0o000200);     // BIT8
    assert_eq!(chk.read(0o4743), 0o000400);     // BIT9
    assert_eq!(chk.read(0o4736), 0o020000);     // BIT14
    assert_eq!(chk.read(0o7752), 0o77776);      // MINUS1
    assert_eq!(chk.read(0o3534), 0o050061);     // LONGGYRO head (INDEX)
    for (tag, a0, ru1, ru2, itemp2_0) in [
        // pos CCS arm: big positive RUPTREG1 -> AD result plus -> TCF.
        ("m1-pos",   0o000017u16, 0o000123u16, 0o000077u16, 0o000777u16),
        // negative A0: MP8 negative high (TS ITEMP2 clamp unarmed by
        // construction: se-image band 0xC000).
        ("m2-neg-a", 0o77770, 0o001000, 0o000001, 0o000000),
        // zero RUPTREG1: MP9/MP14 legs collapse -> CCS zero/-0 territory.
        ("m3-ruzero", 0o000005, 0o000000, 0o000000, 0o000000),
        // -0 A, AD lands -0 after MINUS1 add.
        ("m4-minus0", 0o77777, 0o000001, 0o000010, 0o000001),
        // skew all seeds: L-entry is dead but assert it survives anyway.
        ("m5-skew",  0o055555, 0o033333, 0o044444, 0o077777),
        // -0 CCS arm: mp9 upper = mag>>6 = 1 -> DCA A=1, AD MINUS1 -> 0xFFFF.
        ("m6-minus0ad", 0o000001, 0o000100, 0o000010, 0o000000),
    ] {
        let mut c = win(0o7, 0o3471, &GMERGE);
        c.write(0o0062, itemp2_0); c.write(0o0070, ru1); c.write(0o0071, ru2);
        c.write(REG_A, a0); c.write(REG_L, 0o012345); c.write(REG_Q, 0o023456);
        let (itemp2_0, ru1, ru2) =
            (c.read(0o0062), c.read(0o0070), c.read(0o0071));
        let bit8 = c.read(0o4744); let bit9 = c.read(0o4743);
        let bit14 = c.read(0o4736); let minus1 = c.read(0o7752);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3471 || z >= 0o3511 { break; }
            c.step(); steps += 1;
            assert!(steps < 40, "{tag}: runaway");
        }
        let p = gmerge(a0, 0o012345, 0o023456, ru1, ru2, itemp2_0,
            bit8, bit9, bit14, minus1);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "it2", eng c.read(0o0062), port p.itemp2);
        ck!(tag, "ru1", eng c.read(0o0070), port p.ruptreg1);
        ck!(tag, "ru2", eng c.read(0o0071), port p.ruptreg2);
    }
}

// ---------------------------------------------------------------------------
// AX*SR*T (POWERED_FLIGHT_SUBROUTINES.agc b0o23 @0o3677, head 3 words)
// ---------------------------------------------------------------------------
const AXSRST: [u16; 3] = [0o054142, 0o000006, 0o022145];

#[test]
fn axsrst_diff() {
    for (tag, a0, l0, q0, r0) in [
        // plain QXCH leg (no clamp).
        ("x1-qxch",  0o012345u16, 0o034567u16, 0o051234u16, 0o066666u16),
        // TS clamp positive band: EXTEND eaten -> plain LXCH, L swapped.
        ("x2-poscl", 0o040001, 0o034567, 0o051234, 0o066666),
        // TS clamp negative band: same LXCH shape, A clamped -2.
        ("x3-negcl", 0o060000, 0o077777, 0o000001, 0o000002),
        // seeds with skew bits above the cell masks.
        ("x4-skew",  0o010000, 0o077776, 0o000017, 0o000010),
    ] {
        let mut c = win(0o23, 0o3677, &AXSRST);
        c.write(0o0142, 0o000000); c.write(0o0145, r0);
        c.write(REG_A, a0); c.write(REG_L, l0); c.write(REG_Q, q0);
        let r0 = c.read(0o0145);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3677 || z >= 0o3702 { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = axsrst(a0, l0, q0, r0);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "dex", eng c.read(0o0142), port p.dexdex);
        ck!(tag, "rts", eng c.read(0o0145), port p.rtnsaver);
    }
}

// ---------------------------------------------------------------------------
// UPRPT1 (KEYRUPT,_UPRUPT.agc b0o4 @0o3310, live prefix 9 words)
// ---------------------------------------------------------------------------
const UPRPT1: [u16; 9] = [
    0o034346, 0o070073, 0o056073, 0o000006, 0o074742, 0o054332, 0o074346,
    0o063353, 0o003350,
];

#[test]
fn uprpt1_diff() {
    let mut chk = win(0o4, 0o3310, &UPRPT1);
    assert_eq!(chk.read(0o4346), 0o000037);     // LOW5 pool const
    assert_eq!(chk.read(0o4742), 0o001000);     // BIT10
    assert_eq!(chk.read(0o3353), 0o077740);     // HI10 ROM const in-window
    assert_eq!(chk.read(0o3350), 0o060073);     // UPTEST head (AD KEYTEMP1)
    for (tag, a0, q0, kt1) in [
        // mid word: low5=0o12, mid5 nonzero, high5 nonzero.
        ("u1-mid",   0o044444u16, 0o03333u16, 0o023456u16),
        // all three 5-bit fields equal -> redundancy pass shape.
        ("u1-trip",  0o000000, 0o000000, 0o063636),
        // negative seed cell: MASK leaves A negative -> MP negative upper.
        ("u2-neg",   0o000001, 0o012345, 0o77777),
        // low nibble zero everywhere.
        ("u3-zero",  0o000000, 0o000000, 0o000000),
    ] {
        let mut c = win(0o4, 0o3310, &UPRPT1);
        c.write(0o0073, kt1); c.write(0o0332, 0o000011);
        c.write(REG_A, a0); c.write(REG_L, 0o055555); c.write(REG_Q, q0);
        let kt1 = c.read(0o0073);
        let low5 = c.read(0o4346); let bit10 = c.read(0o4742);
        let hi10 = c.read(0o3353);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3310 || z >= 0o3321 { break; }
            c.step(); steps += 1;
            assert!(steps < 30, "{tag}: runaway");
        }
        let p = uprpt1(a0, q0, low5, kt1, bit10, hi10);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "k1", eng c.read(0o0073), port p.keytemp1);
        ck!(tag, "k2", eng c.read(0o0332), port p.keytemp2);
    }
}

// ---------------------------------------------------------------------------
// DUMMYJOB (EXECUTIVE.agc b0o1 @0o3207, 6 live words)
// ---------------------------------------------------------------------------
const DUMMYJOB: [u16; 6] = [0o044755, 0o054067, 0o000003, 0o044752, 0o000006, 0o003011];

#[test]
fn dummyjob_diff() {
    let mut chk = win(0o1, 0o3207, &DUMMYJOB);
    assert_eq!(chk.read(0o4755), 0o000000);     // ZERO
    assert_eq!(chk.read(0o4752), 0o000002);     // TWO
    for (tag, io11, l0) in [
        ("d1-all1",  0o077777u16, 0o012345u16),
        ("d2-zero",  0o000000, 0o000000),
        // skew bits above 0o7777 (io_mem masks at 0x7FFF).
        ("d3-skew",  0o140000, 0o077776),
    ] {
        let mut c = win(0o1, 0o3207, &DUMMYJOB);
        c.write_io(0o11, io11);
        c.write(REG_A, 0o044444); c.write(REG_L, l0); c.write(REG_Q, 0o022222);
        assert!(!c.gint);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3207 || z >= 0o3215 { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let zero_cell = c.read(0o4755); let two_cell = c.read(0o4752);
        let p = dummyjob(0o044444, l0, 0o022222, zero_cell, two_cell, io11);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "nj", eng c.read(0o0067), port p.newjob);
        ck!(tag, "io11", eng c.read_io(0o11), port p.io11);
        assert_eq!(c.gint, p.gint, "{tag}: gint");
    }
}

// ---------------------------------------------------------------------------
// 8192AUG (IMU_MODE_SWITCHING_ROUTINES.agc b0o7 @0o3550, 1-word trampoline)
// ---------------------------------------------------------------------------
#[test]
fn aug8192_diff() {
    for (a0, q0) in [(0o012345u16, 0o07777u16), (0o000000, 0o000001)] {
        let mut c = win(0o7, 0o3550, &[0o003632]);
        assert_eq!(c.read(0o3632), 0o034746);   // CAGETEST head (CAF BIT6)
        c.write(REG_A, a0); c.write(REG_L, 0o055555); c.write(REG_Q, q0);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if z < 0o3550 || z >= 0o3551 { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "aug runaway");
        }
        let (a, l, q, z, st) = aug8192(a0, 0o055555, q0);
        ck!("aug", "a", eng c.read(REG_A), port a);
        ck!("aug", "l", eng c.read(REG_L), port l);
        ck!("aug", "q", eng c.read(REG_Q), port q);
        ck!("aug", "z", eng c.read(REG_Z), port z);
        ck!("aug", "steps", eng steps, port st);
    }
}
