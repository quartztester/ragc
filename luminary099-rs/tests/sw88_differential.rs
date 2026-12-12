//! sw-88 batch-57 differential: GOCH56 (T6-RUPT_PROGRAMS.agc, COMANCHE
//! ABSENT) + PIPACHK/PIPJOBB/CHECKG (IMU_PERFORMANCE_TESTS_2.agc; CHECKG
//! SHARED VERBATIM, PIPACHK/PIPJOBB Comanche DIFFERS) + ALLOOP
//! (IMU_PERFORMANCE_TESTS_4.agc, Comanche DIFFERS head).
//! Pool hygiene: none of the five labels is a PORTED dict entry in
//! scripts/porting_ledger.py (DOIT from the same probe family WAS
//! already shipped in sweep68 — dropped from this batch after the
//! duplicate-definition compile error caught it).

use agc_sw_support::{alloop, checkg, goch56, pipachk, pipjobb};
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
// GOCH56 @b0o17:0o2115..0o2116 (T6-RUPT_PROGRAMS.agc, COMANCHE ABSENT):
// INDEX L / TCF WRITEP-1. Fold arms {0o5743 (CA NEXTP), 0o5744 (EXTEND,
// A untouched)}; the fixed WRITEP slab ends TC Q (park 0o5747, Z :=
// C(q-img)+1). WRITE CHAN6 bank-port writeback invisible (probe-proved).
// ---------------------------------------------------------------------------
const GOCH56_W: [u16; 2] = [0o050001, 0o015743];

#[test]
fn goch56_diff() {
    // (tag, L, A seed)
    for (tag, l0, a0) in [("g-L0", 0o000000u16, 0o044444u16),
                          ("g-L1", 0o000001u16, 0o044444u16)] {
        let mut c = win(0o17, 0o2115, &GOCH56_W);
        c.write(REG_L, l0);
        c.write(REG_Q, 0o000020); // parks (TC-Q), never dispatches
        c.write(0o1472, 0o000017); // NEXTP
        c.write(REG_A, a0);
        let q0 = c.read(REG_Q);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(matches!(z, 0o2115 | 0o2116 | 0o5743..=0o5746)) { break; }
            c.step(); steps += 1;
            assert!(steps < 10, "{tag}: runaway");
        }
        let p = goch56(a0, l0, q0, c.read(0o1472));
        ck!(tag, "land", eng s15f(0o015743, l0) & 0o7777, port p.land);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628);
        // the 0o20 seed survives.
        assert_eq!(p.q, 0o000020, "{tag}: TC Q inert");
    }
}

// s15_add fold (engine-verified helper semantics).
fn s15f(ir: u16, idx: u16) -> u16 {
    let mut r = ir as u32 + idx as u32;
    if r & 0o100000 != 0 { r += 1; }
    (r & 0o77777) as u16
}

// ---------------------------------------------------------------------------
// PIPACHK @b0o37:0o2126..0o2143 (IMU_PERFORMANCE_TESTS_2.agc, Comanche
// DIFFERS DEC17/DEC58): INDEX NDXCTR jump table ndx 0/1/2 → TC EARTHR pin
// / CA DEC17 full chunk / CA DEC58 skip-2 chunk; chunk ends TC CHECKG
// (raw land 0o2332, Q parks 0o2144). TS PIPAX special-window store
// invisible; DEC17 = pool 0o4361, DEC58 = window-ROM CA 0o2474.
// ---------------------------------------------------------------------------
const PIPACHK_W: [u16; 14] = [0o051414, 0o002130, 0o002447, 0o034361,
                              0o055476, 0o032474, 0o055412, 0o034753,
                              0o055537, 0o034755, 0o051415, 0o054037,
                              0o055472, 0o002332];

#[test]
fn pipachk_diff() {
    for (tag, ndx) in [("p-i0", 0o000000u16), ("p-i1", 0o000001u16),
                       ("p-i0b", 0o000000u16)] {
        let mut c = win(0o37, 0o2126, &PIPACHK_W);
        c.write(0o1414, ndx);            // NDXCTR
        c.write(0o1415, 0o000000);       // PIPINDEX
        c.write(0o1476, 0o000077);       // DATAPL+4 skew (dead seed)
        c.write(0o1412, 0o000077);       // LENGTHOT skew
        c.write(0o1537, 0o000077);       // RESULTCT skew
        c.write(0o1472, 0o000077);       // DATAPL skew
        let a0 = c.read(REG_A);
        let dec17 = c.read(0o4361);
        let dec58 = c.read(0o2474);
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o2126..=0o2143).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 20, "{tag}: runaway");
        }
        let p = pipachk(a0, ndx, dec17, dec58);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        if let Some(v) = p.dp4 {
            ck!(tag, "dp4", eng c.read(0o1476), port v);
            ck!(tag, "len", eng c.read(0o1412), port p.len.unwrap());
            ck!(tag, "rct", eng c.read(0o1537), port p.rct.unwrap());
            ck!(tag, "dp", eng c.read(0o1472), port p.dp.unwrap());
        } else {
            assert_eq!(c.read(0o1476), 0o000077, "{tag}: leg A stores");
        }
    }
}

// ---------------------------------------------------------------------------
// PIPJOBB @b0o37:0o2166..0o2207 (Comanche DIFFERS tail): INDEX NDXCTR
// jump table; ndx 1 = CA LENGTHOT + EXT BZMF (taken → CA FIVE/TS
// RESULTCT/TC CHECKG; fall → TC ENDOFJOB raw pin 0o5155); ndx 5 = CA
// FIVE exit; ndx 0o10 = CCS DATAPL+1 arm table (pos → TC+4/EXTEND/DCS/
// DAS fall 0o2210; zero&neg → TC CCSHOLE pin 0o5675; -0 → TS DATAPL+4
// dead-seed store then same tail, Q stays prologue-parked 0o2170).
// ---------------------------------------------------------------------------
const PIPJOBB_W: [u16; 18] = [0o051414, 0o002170, 0o002447, 0o031412,
                              0o000006, 0o062175, 0o005155, 0o034756,
                              0o055537, 0o002332, 0o011473, 0o002205,
                              0o005675, 0o041476, 0o055476, 0o000006,
                              0o041473, 0o021477];

#[test]
fn pipjobb_diff() {
    // (tag, ndx, LENGTHOT raw, DATAPL+1 raw)
    for (tag, ndx, len, dp1) in [
        ("j-fall", 0o000001u16, 0o000010u16, 0o000005u16),
        ("j-taken", 0o000001u16, 0o040010u16, 0o000005u16),
        ("j-exit", 0o000005u16, 0o000010u16, 0o000005u16),
        ("j-pos", 0o000010u16, 0o000010u16, 0o000001u16),
        ("j-zero", 0o000010u16, 0o000010u16, 0o000000u16),
        ("j-m0", 0o000010u16, 0o000010u16, 0o077777u16),
        ("j-pos76", 0o000010u16, 0o000010u16, 0o000076u16),
    ] {
        let mut c = win(0o37, 0o2166, &PIPJOBB_W);
        c.write(0o1414, ndx);
        c.write(0o1412, len);
        c.write(0o1472, 0o040002); // DATAPL   (CCS pair low)
        c.write(0o1473, dp1);      // DATAPL+1 (CCS tested / DCS pair hi)
        c.write(0o1476, 0o030006); // DATAPL+4 (DAS pair low)
        c.write(0o1477, 0o030007); // DATAPL+5 (DAS pair hi)
        c.write(0o1537, 0o000077); // RESULTCT skew
        let (dp0, dp4, dp5) = (c.read(0o1472), c.read(0o1476),
                               c.read(0o1477));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o2166..=0o2207).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 15, "{tag}: runaway");
        }
        let p = pipjobb(ndx, c.read(0o1412), dp0, c.read(0o1473),
                        dp4, dp5);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "l", eng c.read(REG_L), port p.l);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "steps", eng steps, port p.steps);
        if let Some(v) = p.rct {
            ck!(tag, "rct", eng c.read(0o1537), port v);
        }
        if let Some(v) = p.dp4 {
            ck!(tag, "dp4", eng c.read(0o1476), port v);
            ck!(tag, "dp5", eng c.read(0o1477), port p.dp5.unwrap());
            ck!(tag, "dp0", eng c.read(0o1472), port p.dp.unwrap());
            ck!(tag, "dp1", eng c.read(0o1473), port p.dp1.unwrap());
        }
    }
}

// ---------------------------------------------------------------------------
// CHECKG @b0o37:0o2332..0o2356 (COMANCHE SHARED VERBATIM): prologue EXT/
// QXCH QPLACE/TC (Q parks 0o2335), pulse scan on the FOLDED pool word
// 0o4037+PIPINDEX (CS/TS ZERONDX, CA/AD, EXT BZF loopback → always -0 so
// only the CA NEWJOB re-test escapes): NEWJOB raw-negative → BZMF taken,
// 17 steps, Z raw land 0o2346; else fall on TCF CHANG1: 18th step lands
// fixed 0o5122 with Q parked 0o2342 (CHANG1 body not entered).
// ---------------------------------------------------------------------------
const CHECKG_W: [u16; 21] = [0o000006, 0o023417, 0o002342, 0o000003,
                             0o030067, 0o000006, 0o062346, 0o005122,
                             0o000004, 0o051415, 0o040037, 0o055571,
                             0o000004, 0o051415, 0o030037, 0o061571,
                             0o000006, 0o012335, 0o051415, 0o030037,
                             0o051537];

#[test]
fn checkg_diff() {
    // (tag, NEWJOB seed, pool image) — the scan only loops back while the
    // CS/CA pair round-trips to ±0 through the ZERONDX store (ones
    // complement X + ~X): images 0 and 0o77777 both loop; any other image
    // exits the scan past the modeled window (rule 5b excluded).
    for (tag, nj, pcell) in [
        ("c-chg0", 0o000010u16, 0o000000u16),
        ("c-chg7", 0o000010u16, 0o77777u16),
        ("c-zero", 0o000000u16, 0o000000u16),
        ("c-loop", 0o177776u16, 0o000000u16),
        ("c-loop7", 0o177776u16, 0o77777u16),
    ] {
        let mut c = win(0o37, 0o2332, &CHECKG_W);
        c.write(0o0067, nj);            // NEWJOB
        c.write(REG_Q, 0o07777);
        c.write(0o1417, 0o05555);       // QPLACE skew
        c.write(0o1415, 0o000000);      // PIPINDEX (fold 0)
        let q0 = c.read(REG_Q);
        let qp0 = c.read(0o1417);
        // WORD TRUTH: the scan INDEX folds the CS/CA words onto the pool
        // cell 0o4037 + PIPINDEX.  The pool cell is RAM-backed through
        // the data port (harness fetch-read sees the ROM word; the
        // engine reads the RAM store) — seed explicitly, feed the seed.
        c.write(0o4037, pcell);
        let mut steps = 0u32;
        let mut back = false;
        loop {
            let z = c.read(REG_Z);
            if z == 0o2335 { back = true; }
            if back && matches!(z, 0o2341 | 0o2346) { break; }
            if !(0o2332..=0o2356).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 25, "{tag}: runaway");
        }
        let chg = nj > 0 && nj < 0o40000; // BZMF falls only on positive A
        if chg {
            assert_eq!(steps, 17, "{tag}: boundary before TCF CHANG1");
            c.step(); // dispatch TCF CHANG1
            ck!(tag, "z5122", eng c.read(REG_Z), port 0o5122u16);
            ck!(tag, "q2342", eng c.read(REG_Q), port 0o2342u16);
        } else {
            ck!(tag, "steps", eng steps, port 17u32);
        }
        let p = checkg(q0, qp0, nj, pcell);
        if chg {
            ck!(tag, "steps", eng steps + 1, port p.steps);
        } else {
            ck!(tag, "steps", eng steps, port p.steps);
        }
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        ck!(tag, "qp", eng c.read(0o1417), port p.qp);
        ck!(tag, "zp", eng c.read(0o1571), port p.zp);
    }
}

// ---------------------------------------------------------------------------
// ALLOOP @b0o37:0o2536.. (Comanche DIFFERS head): CA OVFLOWCK / EXT BZF
// gate → TC TASKOVER pin (4 steps) or CCS ALTIM rewrite; AD GEOCOMPS -0 →
// CA 1SECXT + TC TWIDDLE (14); fall CA LENGTHOT / EXT BZMF 0o2562:
// not-taken → CA 1SECXT + TC TWIDDLE (17); taken → XCH PIPAX/TS DELVX/
// CA ZERO/XCH PIPAY/TS DELVY chain (20, ends before CA 0o4736 EDIT word).
// ---------------------------------------------------------------------------
const ALLOOP_W: [u16; 25] = [0o031576, 0o000006, 0o012542, 0o005261,
                             0o011530, 0o030000, 0o055531, 0o040000,
                             0o055530, 0o044753, 0o061562, 0o000006,
                             0o012556, 0o031412, 0o000006, 0o062562,
                             0o031572, 0o005173, 0o002536, 0o034755,
                             0o056037, 0o054324, 0o034755, 0o056040,
                             0o054326];

#[test]
fn alloop_diff() {
    // (tag, OVFLOWCK, GEOCOMPS, LENGTHOT raw)
    for (tag, ov, geo, len) in [
        ("a-task", 0o000001u16, 0o000000u16, 0o000010u16),
        ("a-twid", 0o000000u16, 0o000000u16, 0o000010u16),
        ("a-bzft", 0o000000u16, 0o000001u16, 0o000010u16),
        ("a-pipc", 0o177777u16, 0o004753u16, 0o040010u16),
    ] {
        let mut c = win(0o37, 0o2536, &ALLOOP_W);
        c.write(0o1576, ov);   // OVFLOWCK
        c.write(0o1530, 0o000010); // ALTIM
        c.write(0o1562, geo);  // GEOCOMPS
        c.write(0o1412, len);  // LENGTHOT
        c.write(0o1572, 0o000007); // 1SECXT
        c.write(0o0324, 0o000077); // DELVX skew
        c.write(0o0326, 0o000077); // DELVY skew
        c.write(REG_Q, 0o07777);
        let q0 = c.read(REG_Q);
        let (ovr, altr, geor, lenr, sxt) = (c.read(0o1576),
            c.read(0o1530), c.read(0o1562), c.read(0o1412),
            c.read(0o1572));
        let (pax, pay) = (c.read(0o0037), c.read(0o0040));
        let mut steps = 0u32;
        loop {
            let z = c.read(REG_Z);
            if !(0o2536..=0o2566).contains(&z) { break; }
            c.step(); steps += 1;
            assert!(steps < 30, "{tag}: runaway");
        }
        let p = alloop(0, q0, ovr, altr, geor, lenr, sxt, pax, pay);
        ck!(tag, "steps", eng steps, port p.steps);
        ck!(tag, "a", eng c.read(REG_A), port p.a);
        ck!(tag, "q", eng c.read(REG_Q), port p.q);
        ck!(tag, "z", eng c.read(REG_Z), port p.z);
        if let Some(v) = p.alt {
            ck!(tag, "alt", eng c.read(0o1530), port v);
            ck!(tag, "alts", eng c.read(0o1531), port p.alts.unwrap());
            ck!(tag, "dvx", eng c.read(0o0324),
                port p.dvx.unwrap_or(c.read(0o0324)));
            ck!(tag, "dvy", eng c.read(0o0326),
                port p.dvy.unwrap_or(c.read(0o0326)));
        } else {
            assert_eq!(c.read(0o1530), altr, "{tag}: taskover alt");
            assert_eq!(c.read(0o0324), 0o000077, "{tag}: taskover dvx");
        }
        let _ = (REG_L, s15f(0, 0));
    }
}
