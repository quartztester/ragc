//! sw-62 ROM-differential tests, real-logic tier batch 31.
//! Each port runs the ragc engine through the SAME seeded state; the port's
//! pure model must reproduce Z/Q/A/L and every touched erasable cell.
//! Landing words are pinned (raw 12-bit data fields), NEVER executed.
use agc_sw_support::{
    delloop, endjask, isservon, nolite, r22lem3, r61test, restartq, trace1s,
};
use luminary099_rs::addr::{REG_A, REG_L, REG_Q, REG_Z};
use ragc_core::cpu::AgcCpu;
use ragc_core::mem::periph::AgcIoPeriph;
use ragc_core::mem::AgcMemoryMap;

struct NoPeriph;
impl AgcIoPeriph for NoPeriph {
    fn read(&self, _c: usize) -> u16 {
        0
    }
    fn write(&mut self, _c: usize, _v: u16) {}
    fn is_interrupt(&mut self) -> u16 {
        0
    }
}

fn o(v: usize) -> String {
    format!("0o{:06o}/0x{:04X}", v & 0o177777, (v & 0xFFFF) as u16)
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
    if bank >= 0o40 {
        c.write_io(0o7, 0o000100);
        c.write(0o4, (bank - 0o10) << 10);
    } else {
        c.write(0o4, bank << 10);
    }
    for (j, w) in words.iter().enumerate() {
        let cell = entry as usize + j;
        assert_eq!(c.read(cell), *w, "SELFCHECK {} want {}", o(cell), o(*w as usize));
    }
    c.update_pc(entry);
    c
}

fn eq(c: &mut AgcCpu<'static>, cell: usize, want: u16, tag: &str) {
    assert_eq!(
        o(c.read(cell) as usize),
        o(want as usize),
        "{tag} cell {} want {}",
        o(cell),
        o(want as usize)
    );
}

#[test]
fn endjask_diff() {
    let words = [0o53753u16, 0o52011, 0o53755, 0o56017, 0o22002, 0o34735, 0o53757, 0o52016, 0o15272];
    // landing: TCF NOQRSM raw data (NOQRSM @b2 fixed 0o5272)
    const LAND: u16 = 0o5272; // 0x0AB2
    const NEGMAX: u16 = 0o40000; // 0x4000 pool @0o4735
    for (tag, a0, l0, q0, skewed) in [
        ("skew", 0o12345u16, 0o43210u16, 0o15151u16, true),
        ("raw16", 0o077777u16, 0o177777u16, 0o177777u16, false),
    ] {
        let mut c = win(0o17, 0o3273, &words);
        eq(&mut c, 0o4735, NEGMAX, &format!("ENDJASK {tag} pool"));
        c.write(REG_A, a0);
        c.write(REG_L, l0);
        c.write(REG_Q, q0);
        let (ar, lr, zr, bk, br, dap): (u16, u16, u16, u16, u16, [u16; 6]) = if skewed {
            (0o000001, 0o000002, 0o000034, 0o000035, 0o000036, [0o000040, 0o000041, 0o000042, 0o000043, 0o000044, 0o000045])
        } else {
            (0, 0, 0, 0, 0, [0; 6])
        };
        for (cell, v) in [(0o10, ar), (0o11, lr), (0o15, zr), (0o16, bk), (0o17, br)] {
            c.write(cell, v);
        }
        for (j, v) in dap.iter().enumerate() {
            c.write(0o1752 + j, *v);
        }
        let m = endjask(a0, l0, q0, ar, lr, zr, bk, br, dap, NEGMAX, LAND);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("ENDJASK {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("ENDJASK {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("ENDJASK {tag} Q"));
        eq(&mut c, REG_L, m.l, &format!("ENDJASK {tag} L"));
        eq(&mut c, 0o10, m.arupt, &format!("ENDJASK {tag} ARUPT"));
        eq(&mut c, 0o11, m.lrupt, &format!("ENDJASK {tag} LRUPT"));
        eq(&mut c, 0o15, m.zrupt, &format!("ENDJASK {tag} ZRUPT"));
        eq(&mut c, 0o16, m.bankrupt, &format!("ENDJASK {tag} BRUPT-cellpair"));
        eq(&mut c, 0o17, m.brupt, &format!("ENDJASK {tag} BRUPT"));
        for (j, v) in m.dap.iter().enumerate() {
            eq(&mut c, 0o1752 + j, *v, &format!("ENDJASK {tag} DAP[{j}]"));
        }
        assert_eq!(m.steps, 9, "ENDJASK {tag} steps");
        assert_eq!(o(m.z as usize), o(LAND as usize), "ENDJASK {tag} pin");
        println!("SELFCHECK-PORT ENDJASK {tag}: Z={} Q={} A={} L={} steps={}", o(m.z as usize), o(m.q as usize), o(m.a as usize), o(m.l as usize), m.steps);
    }
}

#[test]
fn r61test_diff() {
    let words = [0o31010u16, 0o6, 0o12201, 0o30100, 0o74740, 0o6, 0o16001, 0o6025];
    const POOL: u16 = 0o04000; // 0x0800 PDSPFBIT @0o4740
    const L_END: u16 = 0o2201; // 0x0481 ENDMANU1 pin (raw data)
    const L_POH: u16 = 0o6001; // 0x0C01 GOTOPOOH pin
    const L_V56: u16 = 0o6025; // 0x0C15 GOTOV56 pin
    const PARK: u16 = 0o2256; // 0x04AE TC own+1
    for (tag, mr, f4, want_z, want_steps) in [
        ("m0", 0o0000u16, 0o07777u16, L_END, 3u8),
        ("m1", 0o0001, 0o0000, L_POH, 7),
        ("full", 0o7654, 0o7777, L_V56, 8),
    ] {
        let mut c = win(0o26, 0o2246, &words);
        eq(&mut c, 0o4740, POOL, &format!("R61TEST {tag} pool"));
        c.write(0o1010, mr);
        c.write(0o100, f4);
        c.write(REG_Q, 0o5252);
        let m = r61test(mr, f4, POOL, 0o5252, L_END, L_POH, L_V56, PARK);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("R61TEST {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("R61TEST {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("R61TEST {tag} Q"));
        assert_eq!(m.steps, want_steps, "R61TEST {tag} steps");
        assert_eq!(o(m.z as usize), o(want_z as usize), "R61TEST {tag} pin");
        println!("SELFCHECK-PORT R61TEST {tag}: Z={} A={} Q={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), m.steps);
    }
}

#[test]
fn r22lem3_diff() {
    let words = [0o40075u16, 0o74746, 0o6, 0o12631, 0o30075, 0o74745, 0o6, 0o12631];
    const P46: u16 = 0o00040; // 0x0020 NOUPFBIT @0o4746
    const P45: u16 = 0o00100; // 0x0040 UPDATBIT @0o4745
    const L42: u16 = 0o2631; // 0x0599 R22LEM42 pin (raw data; symtab 0o2632 off-by-one word truth)
    for (tag, f1, want_steps) in [("zf1", 0o0000u16, 8u8), ("allf1", 0o77777, 4)] {
        let mut c = win(0o24, 0o2545, &words);
        eq(&mut c, 0o4746, P46, &format!("R22LEM3 {tag} p46"));
        eq(&mut c, 0o4745, P45, &format!("R22LEM3 {tag} p45"));
        c.write(0o75, f1);
        c.write(REG_Q, 0o3333);
        c.write(0o1055, 0o1234); // PHSPRDT2 dead seed (culled 3rd leg only stores)
        let m = r22lem3(f1, P46, P45, 0o3333, L42);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("R22LEM3 {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("R22LEM3 {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("R22LEM3 {tag} Q"));
        eq(&mut c, 0o1055, 0o1234, &format!("R22LEM3 {tag} PHSPRDT2 dead"));
        assert_eq!(m.steps, want_steps, "R22LEM3 {tag} steps");
        assert_eq!(o(m.z as usize), o(L42 as usize), "R22LEM3 {tag} pin");
        println!("SELFCHECK-PORT R22LEM3 {tag}: Z={} A={} Q={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), m.steps);
    }
}

#[test]
fn isservon_diff() {
    let words = [0o40103u16, 0o74746, 0o10000, 0o12132, 0o5516, 0o163, 0o15155];
    const POOL: u16 = 0o00040; // 0x0020 V37FLBIT @0o4746
    const L_CANV37: u16 = 0o2132; // 0x089A TCF raw data
    const L_DOWN: u16 = 0o5516; // 0x0AD6 DOWNFLAG pin
    const PARK: u16 = 0o2114; // 0x088C TC DOWNFLAG own+1
    for (tag, f7, want_z, want_q) in [
        ("zero", 0o0000u16, L_CANV37, 0o4444u16),
        ("all", 0o77777, L_DOWN, PARK),
    ] {
        let mut c = win(0o4, 0o2107, &words);
        eq(&mut c, 0o4746, POOL, &format!("ISSERVON {tag} pool"));
        c.write(0o103, f7);
        c.write(REG_Q, 0o4444);
        let m = isservon(f7, POOL, 0o4444, L_CANV37, L_DOWN, PARK);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("ISSERVON {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("ISSERVON {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("ISSERVON {tag} Q"));
        assert_eq!(m.steps, 4, "ISSERVON {tag} steps");
        assert_eq!(o(m.z as usize), o(want_z as usize), "ISSERVON {tag} pin");
        assert_eq!(o(m.q as usize), o(want_q as usize), "ISSERVON {tag} Q-pin");
        println!("SELFCHECK-PORT ISSERVON {tag}: Z={} A={} Q={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), m.steps);
    }
}

#[test]
fn nolite_diff() {
    let words = [0o31672u16, 0o55673, 0o11651, 0o13454, 0o5504, 0o250, 0o13454];
    const L_ENDVDAT: u16 = 0o3454; // 0x0D54 TCF raw data
    const L_UP: u16 = 0o5504; // 0x0AC4 UPFLAG pin
    const L_VXINH: u16 = 0o0250; // 0x00A8 ADRES-TC raw data (VXINH cell, word truth)
    const PARK_UP: u16 = 0o3554; // 0x0ED4 TC UPFLAG own+1
    const PARK_ADRES: u16 = 0o3555; // 0x0ED5 ADRES VXINH own+1
    for (tag, lrm, vs) in [
        ("vzero", 0o00321u16, 0o00000u16),
        ("vpos", 0o00321, 0o01234),
        ("vneg", 0o00321, 0o41234),
        ("vm0", 0o00321, 0o77777),
        ("lrm40", 0o40021, 0o01234),
    ] {
        let mut c = win(0o33, 0o3547, &words);
        c.write(0o1672, lrm);
        c.write(0o1651, vs);
        c.write(0o1673, 0o7654); // LRSCTR dead seed
        c.write(REG_Q, 0o2460);
        let m = nolite(lrm, vs, 0o2460, L_ENDVDAT, L_UP, L_VXINH, PARK_UP, PARK_ADRES);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("NOLITE {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("NOLITE {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("NOLITE {tag} Q"));
        eq(&mut c, 0o1673, m.lrsctr, &format!("NOLITE {tag} LRSCTR"));
        println!("SELFCHECK-PORT NOLITE {tag}: Z={} A={} Q={} LRSCTR={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), o(m.lrsctr as usize), m.steps);
    }
}

#[test]
fn restartq_diff() {
    let words = [0o30075u16, 0o74740, 0o6, 0o12457, 0o13721];
    const POOL: u16 = 0o04000; // 0x0800 RODFLBIT @0o4740 (same cell, name alias)
    const L_STRT: u16 = 0o2457; // 0x052F STRTP66A+1 pin (raw data, word truth)
    const L_TCF: u16 = 0o3721; // 0x0FA9 TCF raw data
    for (tag, f1, want_z, want_steps) in [
        ("zero", 0o0000u16, L_STRT, 4u8),
        ("bit6", 0o00100, L_STRT, 4),
        ("all", 0o77777, L_TCF, 5),
    ] {
        let mut c = win(0o31, 0o2522, &words);
        eq(&mut c, 0o4740, POOL, &format!("RESTART? {tag} pool"));
        c.write(0o75, f1);
        c.write(REG_Q, 0o6666);
        let m = restartq(f1, POOL, 0o6666, L_STRT, L_TCF);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("RESTART? {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("RESTART? {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("RESTART? {tag} Q"));
        assert_eq!(m.steps, want_steps, "RESTART? {tag} steps");
        assert_eq!(o(m.z as usize), o(want_z as usize), "RESTART? {tag} pin");
        println!("SELFCHECK-PORT RESTART? {tag}: Z={} A={} Q={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), m.steps);
    }
}

#[test]
fn trace1s_diff() {
    let words = [0o54143u16, 0o10000, 0o54776, 0o3356, 0o10137, 0o3267, 0o44360, 0o54776, 0o115];
    const VD1: u16 = 0o00023; // 0x0013 pool @0o4360
    const L_DSPIN: u16 = 0o3356; // 0x0DCE
    const L_DCWD1: u16 = 0o3267; // 0x0CB7
    const L_WDRET: u16 = 0o0115; // 0x004D
    const P_IN: u16 = 0o3307; // 0x0CC7 TC DSPIN own+1
    const P_DC: u16 = 0o3311; // 0x0CC9 TC DSPDCWD1 own+1
    const P_WR: u16 = 0o3314; // 0x0CCC TC WDRET own+1
    for (tag, a, wdcnt) in [
        ("zero", 0o000000u16, 0o01234u16),
        ("pos", 0o001234, 0o01234),
        ("neg-wpos", 0o160021, 0o01234),
        ("neg-wzero", 0o160021, 0o000000),
        ("neg-wneg", 0o160021, 0o020021),
        ("neg-wm0", 0o160021, 0o077777),
        ("am0", 0o177777, 0o01234),
        ("armed", 0o041234, 0o01234),
    ] {
        let mut c = win(0o40, 0o3303, &words);
        eq(&mut c, 0o4360, VD1, &format!("TRACE1S {tag} VD1"));
        c.write(REG_A, a);
        c.write(0o137, wdcnt);
        c.write(0o143, 0o7654); // COUNT dead seed
        c.write(0o776, 0o5670); // DSPCOUNT dead seed
        c.write(REG_Q, 0o4321);
        let m = trace1s(a, wdcnt, VD1, 0o4321, 0o5670, L_DSPIN, L_DCWD1, L_WDRET, P_IN, P_DC, P_WR);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("TRACE1S {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("TRACE1S {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("TRACE1S {tag} Q"));
        eq(&mut c, 0o143, m.count, &format!("TRACE1S {tag} COUNT"));
        eq(&mut c, 0o776, m.dspcount, &format!("TRACE1S {tag} DSPCOUNT"));
        println!("SELFCHECK-PORT TRACE1S {tag}: Z={} A={} Q={} COUNT={} DSPCOUNT={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), o(m.count as usize), o(m.dspcount as usize), m.steps);
    }
}

#[test]
fn delloop_diff() {
    let words = [0o54070u16, 0o50000, 0o31323, 0o6, 0o13753, 0o10070, 0o13741, 0o52134, 0o5706];
    const L_OK: u16 = 0o3753; // 0x0FEB OK2DELAY pin
    const L_LOOP: u16 = 0o3741; // 0x0FE1 own entry (TCF DELLOOP raw data)
    const L_BAIL: u16 = 0o5706; // 0x0BC6 BAILOUT1 pin
    const PARK: u16 = 0o3752; // 0x0FEA TC BAILOUT1 own+1
    // (tag, A, C(0o1323), C(0o1324), C(0o1325))
    for (tag, a, dl0, dl1, dl2) in [
        ("loop1", 0o0001u16, 0o07777u16, 0o06666u16, 0o05555u16),
        ("loop2", 0o0002, 0o07777, 0o06666, 0o05555),
        ("dxch", 0o0000, 0o07777, 0o06666, 0o05555),
        ("bzfz", 0o0000, 0o00000, 0o06666, 0o05555),
    ] {
        let mut c = win(0o0, 0o3741, &words);
        c.write(REG_A, a);
        c.write(REG_L, 0o4321);
        c.write(REG_Q, 0o5555);
        c.write(0o1323, dl0);
        c.write(0o1324, dl1);
        c.write(0o1325, dl2);
        c.write(0o133, 0o2467);
        c.write(0o134, 0o1356);
        c.write(0o70, 0o4444); // RUPTREG1 dead seed
        let dl_idx = match a {
            0 => dl0,
            1 => dl1,
            _ => dl2,
        };
        let m = delloop(a, 0o4321, 0o5555, dl_idx, 0o2467, 0o1356, L_OK, L_LOOP, L_BAIL, PARK);
        for _ in 0..m.steps {
            c.step();
        }
        eq(&mut c, REG_Z, m.z, &format!("DELLOOP {tag} Z"));
        eq(&mut c, REG_A, m.a, &format!("DELLOOP {tag} A"));
        eq(&mut c, REG_Q, m.q, &format!("DELLOOP {tag} Q"));
        eq(&mut c, REG_L, m.l, &format!("DELLOOP {tag} L"));
        eq(&mut c, 0o70, m.r70, &format!("DELLOOP {tag} RUPTREG1"));
        eq(&mut c, 0o133, m.buf2, &format!("DELLOOP {tag} BUF2"));
        eq(&mut c, 0o134, m.buf2_1, &format!("DELLOOP {tag} BUF2+1"));
        assert_eq!(m.steps, if tag == "loop1" || tag == "loop2" { 7 } else if tag == "dxch" { 8 } else { 5 }, "DELLOOP {tag} steps");
        let want_z = match tag {
            "loop1" | "loop2" => L_LOOP,
            "dxch" => L_BAIL,
            _ => L_OK,
        };
        assert_eq!(o(m.z as usize), o(want_z as usize), "DELLOOP {tag} pin");
        println!("SELFCHECK-PORT DELLOOP {tag}: Z={} A={} Q={} L={} BUF2={} steps={}", o(m.z as usize), o(m.a as usize), o(m.q as usize), o(m.l as usize), o(m.buf2 as usize), m.steps);
    }
}
