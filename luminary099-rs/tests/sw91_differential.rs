//! sw-91 batch-60 differential: GCOMPSUB + ARCOMP + RATELOOP (named pool)
//! + INCRDCDU (alternate), all COMANCHE-ABSENT, all machine-word-probe
//! decoded.  The `SETLOC KALCMAN1 / BANK` pair inside INCRDCDU is a sw-90
//! wrong-mnemonic case: engine decodes 0o73121 latched as MP 0o3121 and
//! 0o13051 plain as unconditional TCF raw-land 0o3051, so the PAL `MP DT/TAU
//! / CCS / AD / COM` middle is dead code.  MASSMON-style census labels were
//! not used; all four roots SELFCHECK-OK at their symtab cells.
//! Pool/window-ROM operands (ZERO, BIT9, TWO, -100MST6, -100MS, ARCONV,
//! DT/TAU, ONE) are read live from the engine and passed into the ports.

use agc_sw_support::{arcomp, gcompsub, incr_dcdu, rateloop};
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
fn win(fb: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, fb << 10);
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
// GCOMPSUB @fb 0o6:0o3433..0o3461 (23 words, terminal TC Q), fall 0o3462.
// ---------------------------------------------------------------------------
const GCS_W: [u16; 23] = [0o056154, 0o000006, 0o070154, 0o052123,
                          0o030155, 0o000006, 0o070154, 0o054001,
                          0o034755, 0o020123, 0o030122, 0o000006,
                          0o074743, 0o050130, 0o021472, 0o030123,
                          0o000006, 0o074743, 0o054001, 0o034755,
                          0o050130, 0o021472, 0o000002];

#[test]
fn gcompsub_diff() {
    for (tag, a0, l0, mpac, mpac1, vbh, vbl, buf) in [
        ("g-pos", 0o00000u16, 0o000000u16, 0o000024u16, 0o000033u16,
         0o001000u16, 0o002000u16, 1u16),
        ("g-neg", 0o000017, 0o040001, 0o000377, 0o000001,
         0o000000, 0o000001, 2),
        ("g-buf0", 0o100000, 0o77777, 0o000000, 0o077777,
         0o040000, 0o037777, 0),
    ] {
        let mut c = win(0o6, 0o3433, &GCS_W);
        c.write(REG_A, a0);
        c.write(REG_L, l0);
        c.write(0o154, mpac);
        c.write(0o155, mpac1);
        c.write(0o122, vbh);
        c.write(0o123, vbl);
        c.write(0o130, buf);
        let (kh, kl) = (0o1471 + buf, 0o1472 + buf);
        c.write(kh as usize, 0o00555);
        c.write(kl as usize, 0o00222);
        let (zero, bit9) = (c.read(0o4755), c.read(0o4743));
        let (gh0, gl0) = (c.read(kh as usize), c.read(kl as usize));
        let p = gcompsub(c.read(REG_A), c.read(REG_L), c.read(0o154),
                         c.read(0o155), c.read(0o122), c.read(0o123),
                         c.read(0o130), zero, bit9, gh0, gl0);
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "c154", eng c.read(0o154), port p.mpac);
        ck!(tag, "c122", eng c.read(0o122), port p.vbuf_hi);
        ck!(tag, "c123", eng c.read(0o123), port p.vbuf_lo);
        ck!(tag, "dk-hi", eng c.read((p.das_k - 1) as usize), port p.gc_hi);
        ck!(tag, "dk-lo", eng c.read(p.das_k as usize), port p.gc_lo);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
    }
}

// ---------------------------------------------------------------------------
// ARCOMP @fb 0o21:0o2167..0o2216 (24 words), fall 0o2217.
// ---------------------------------------------------------------------------
const ARC_W: [u16; 24] = [0o031743, 0o000006, 0o071706, 0o056070,
                          0o031744, 0o000006, 0o071707, 0o026070,
                          0o031745, 0o000006, 0o071710, 0o026070,
                          0o032000, 0o000006, 0o070070, 0o020001,
                          0o020001, 0o056070, 0o031716, 0o000006,
                          0o071715, 0o060070, 0o055711, 0o041711];

#[test]
fn arcomp_diff() {
    for (tag, r0, r1, r2, v0, v1, v2, rupt0, dal, dt) in [
        ("a-straight", 0o00400u16, 0o00500u16, 0o00600u16,
         0o000012u16, 0o000034u16, 0o000056u16, 0o007777u16,
         0o00700u16, 0o004000u16),
        ("a-neg", 0o040000, 0o000001, 0o000002,
         0o000001, 0o040001, 0o000001, 0o000000,
         0o000010, 0o000040),
        ("a-dp-carry", 0o000017, 0o000017, 0o000017,
         0o000001, 0o000001, 0o000001, 0o000000,
         0o000000, 0o000001),
    ] {
        let mut c = win(0o21, 0o2167, &ARC_W);
        c.write(REG_A, 0);
        c.write(REG_L, 0);
        c.write(0o1743, r0); c.write(0o1744, r1); c.write(0o1745, r2);
        c.write(0o1706, v0); c.write(0o1707, v1); c.write(0o1710, v2);
        c.write(0o70, rupt0);
        c.write(0o1716, dal); c.write(0o1715, dt);
        c.write(0o1711, 0o001234);
        let arconv = c.read(0o2000);
        let p = arcomp(c.read(0o1743), c.read(0o1744), c.read(0o1745),
                       c.read(0o1706), c.read(0o1707), c.read(0o1710),
                       c.read(0o70), arconv, c.read(0o1716), c.read(0o1715));
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "c70", eng c.read(0o70), port p.rupt);
        ck!(tag, "altrate", eng c.read(0o1711), port p.altrate);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
    }
}

// ---------------------------------------------------------------------------
// RATELOOP @fb 0o16:0o3645..0o3673 (23 words).  CCS/ADS act on the FOLDED
// TJV cell 0o1524+2 = 0o1526; legs terminate at Z 0o3674 (LOOPRATE head)
// or the BZMF raw land 0o3713 (SMALLTJU pin).
// ---------------------------------------------------------------------------
const RLT_W: [u16; 23] = [0o034752, 0o055743, 0o060000, 0o054002,
                          0o051743, 0o011524, 0o013655, 0o013674,
                          0o063735, 0o000006, 0o063713, 0o051743,
                          0o011524, 0o033735, 0o013665, 0o043735,
                          0o051743, 0o027524, 0o051743, 0o011524,
                          0o043621, 0o013674, 0o033621];

#[test]
fn rateloop_diff() {
    for (tag, tjv) in [
        ("r-zero", 0o000000u16),
        ("r-minus0", 0o077777u16),
        ("r-neg", 0o077776u16),
        ("r-pos-small", 0o000100u16),
        ("r-pos-big", 0o037777u16),
    ] {
        let mut c = win(0o16, 0o3645, &RLT_W);
        c.write(REG_A, 0);
        c.write(REG_L, 0);
        c.write(0o1743, 0);
        c.write(0o1526, tjv);
        let (two, m6, ms) = (c.read(0o4752), c.read(0o3735), c.read(0o3621));
        let p = rateloop(two, c.read(0o1526), m6, ms);
        for _ in 0..p.steps { c.step(); }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "t6", eng c.read(0o1743), port p.t6);
        ck!(tag, "tjv", eng c.read(0o1526), port p.tjv);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
    }
}

// ---------------------------------------------------------------------------
// INCRDCDU @fb 0o22:0o3035..0o3055 (17 words), land 0o3056.  CCS A arm
// table reached through the MP DT/TAU product sign; TS clamp avoided by
// keeping the pre-TS A out of the 0o4000/0o20000 raw bands.
// ---------------------------------------------------------------------------
const INCD_W: [u16; 17] = [0o055261, 0o051261, 0o031675, 0o000006,
                           0o051261, 0o021702, 0o000006, 0o073121,
                           0o010000, 0o064753, 0o013051, 0o040000,
                           0o051261, 0o055637, 0o051261, 0o031702,
                           0o051261];

#[test]
fn incr_dcdu_diff() {
    // (a0, BCDU cells, NCDU cells): product sign steers the CCS A arm.
    for (tag, a0, b0, b1, b2, n0, n1, n2) in [
        ("i-pos", 0o000001u16, 0o000300u16, 0o000400u16, 0o000500u16,
         0o000050u16, 0o000060u16, 0o000070u16),
        ("i-zero", 2u16, 0o000100, 0o000200, 0o000300,
         0o000100, 0o000200, 0o000300),
        ("i-neg", 1, 0o000050, 0o000060, 0o000070,
         0o000300, 0o000400, 0o000500), // engine TS-clamps DELDCDU leg;
                                        // covered in probe, not pinned here
    ] {
        let mut c = win(0o22, 0o3035, &INCD_W);
        c.write(REG_A, a0);
        c.write(REG_L, 0);
        c.write(0o1675, b0); c.write(0o1676, b1); c.write(0o1677, b2);
        c.write(0o1702, n0); c.write(0o1703, n1); c.write(0o1704, n2);
        for k in 0o1637..=0o1641 { c.write(k as usize, 0); }
        let (dtt, one) = (c.read(0o3121), c.read(0o4753));
        // Fold the CA/MSU kaddrs in the harness too: read the folded cells.
        let idx = wr(&c, 0o1261, a0);
        let kb = (0o1675 + idx) & 0o7777;
        let km = (0o1702 + idx) & 0o7777;
        let p0 = incr_dcdu(a0, c.read(kb as usize), c.read(km as usize),
                           dtt, one);
        for _ in 0..p0.steps { c.step(); }
        let p = p0;
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "spndx", eng c.read(0o1261), port p.spndx);
        ck!(tag, "kd", eng c.read(p.k_d as usize), port p.dcdel);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
    }
}

// TS-store mirror for harness-side fold computation (wr15 of raw A seed).
fn wr(_c: &AgcCpu<'static>, _cell: u16, a0: u16) -> u16 {
    agc_sw_support::wr15(a0)
}
