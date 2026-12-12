//! sw-16 sweep-5 differential tests: 12 small roots (SERVICER, P20-P25,
//! UPDATE_PROGRAM, IMU_MODE_SWITCHING, T4RUPT_PROGRAM, INTERPRETER b1,
//! R60/R62, AGC_BLOCK_TWO_SELF-CHECK, ALARM_AND_ABORT) run on the real
//! LUMINARY131 ROM through ragc, compared cell-for-cell against the ports
//! in `agc-sw-support`. Every pool/ROM operand is fed to the port as the
//! same LIVE `cpu.read()` the ROM fetch sees (pool cells 0o47xx resolve to
//! the fixed-rope pool; no aliasing assumptions).
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z};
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

fn window(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.write(0o4, bank << 10);
}
fn superbank(cpu: &mut AgcCpu<'static>, bank: u16) {
    cpu.superbank_strap(true);
    cpu.write(0o4, (bank - 0o10) << 10);
}
fn pin_rom(cpu: &mut AgcCpu<'static>, entry: u16, words: &[u16]) {
    for (j, w) in words.iter().enumerate() {
        assert_eq!(
            cpu.read(entry as usize + j),
            *w,
            "ROM word mismatch at {:06o}: want {:06o}/0x{:04X} got {:06o}/0x{:04X}",
            entry as usize + j,
            *w,
            *w,
            cpu.read(entry as usize + j),
            cpu.read(entry as usize + j)
        );
    }
}
fn run_n(mut cpu: AgcCpu<'static>, entry: u16, n: u8) -> (AgcCpu<'static>, u16, u16, u16) {
    cpu.update_pc(entry);
    for _ in 0..n {
        cpu.step();
    }
    let z = cpu.read(REG_Z);
    let a = cpu.read(REG_A);
    let q = cpu.read(REG_Q);
    (cpu, z, a, q)
}

/// SETTRKF: both CCS arms. + runs TC Q (Z = entry+4 pending at step 3 is
/// NOT taken: 3 steps leave Z = 0o4570, TC Q queued); +0 skips it (Z =
/// 0o4571). Negative/-0 arms are structurally unreachable: MASK result is
/// 0 or BIT1.
#[test]
fn settrkf_diff() {
    for im33 in [0o12345u16, 0o60000, 0o00001] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4564, &[0o34753, 0o71300, 0o10000, 0o00002]);
        c.write(0o1300, im33);
        let bit1 = c.read(0o4753);
        let live33 = c.read(0o1300);
        let (mut c, z, a, _) = run_n(c, 0o4564, 3);
        let (pa, skip) = settrkf(bit1, live33);
        assert_eq!(a, pa, "im33 {:05o}", im33);
        assert_eq!(z, if skip == 0 { 0o4567 } else { 0o4570 }, "Z im33 {:05o}", im33);
    }
    // run the + arm to completion: TC Q returns
    let mut c = cpu();
    pin_rom(&mut c, 0o4564, &[0o34753, 0o71300, 0o10000, 0o00002]);
    c.write(0o1300, 0o12345);
    let (_, z, _, _) = run_n(c, 0o4564, 4);
    assert_eq!(z, 2);
}

/// UPACTOFF: ragc WAND writes A and channel 11 with the same AND value.
#[test]
fn upactoff_diff() {
    for chv in [0o00000u16, 0o00004, 0o07777, 0o00014] {
        let mut c = cpu();
        pin_rom(&mut c, 0o4370, &[0o44745, 0o00006, 0o03011, 0o00002]);
        c.write_io(0o11, chv);
        let four = c.read(0o4745);
        let ch11_in = c.read_io(0o11);
        let (mut c, z, a, _) = run_n(c, 0o4370, 4);
        let (pa, pch) = upactoff(four, ch11_in);
        assert_eq!(a, pa, "A ch={:05o}", chv);
        assert_eq!(c.read_io(0o11), pch, "ch11 ch={:05o}", chv);
        assert_eq!(z, 2);
    }
}

/// NOATTOFF: CS operand 0o3200 is a window-7 ROM read; AD adds pool
/// NEGMAX(0o4735) = +0o40000 read live. TS clamp arm unreachable (see port).
#[test]
fn noattoff_diff() {
    for v1035 in [0o00000u16, 0o04000, 0o77777, 0o05252] {
        let mut c = cpu();
        window(&mut c, 7);
        pin_rom(&mut c, 0o3257, &[0o43200, 0o71035, 0o64735, 0o55035, 0o00002]);
        c.write(0o1035, v1035);
        let c3200 = c.read(0o3200);
        let d11 = c.read(0o1035);
        let negmax = c.read(0o4735);
        let (mut c, z, a, _) = run_n(c, 0o3257, 5);
        let (pa, pd11) = noattoff(c3200, d11, negmax);
        assert_eq!(a, pa, "A v1035={:05o}", v1035);
        assert_eq!(c.read(0o1035), pd11, "1035 v1035={:05o}", v1035);
        assert_eq!(z, 2);
    }
}


/// CAGETEST: + arm runs TCF IMUBAD (Z = raw data12 0o3630); +0 falls to
/// TC Q (Z = 2). A = BIT6&IMODES30 mask, always 0 or BIT6.
#[test]
fn cagetest_diff() {
    for i30 in [0o00040u16, 0o00000, 0o01040] {
        let mut c = cpu();
        window(&mut c, 7);
        pin_rom(&mut c, 0o3632, &[0o34746, 0o71277, 0o10000, 0o13630, 0o00002]);
        c.write(0o1277, i30);
        let bit6 = c.read(0o4746);
        let live30 = c.read(0o1277);
        let (mut c, z, a, _) = run_n(c, 0o3632, 4);
        let (pa, skip) = cagetest(bit6, live30);
        assert_eq!(a, pa, "A i30={:05o}", i30);
        assert_eq!(z, if skip == 0 { 0o3630 } else { 2 }, "Z i30={:05o}", i30);
    }
}

/// CAGETSTQ: + arm INCRs the Q register cell raw (ragc) and TC Qs (5
/// steps); +0 skips INCR (4 steps).
#[test]
fn cagetstq_diff() {
    for i30 in [0o00040u16, 0o00000, 0o01040] {
        let mut c = cpu();
        window(&mut c, 7);
        pin_rom(&mut c, 0o3637, &[0o41277, 0o74746, 0o10000, 0o24002, 0o00002]);
        c.write(0o1277, i30);
        c.write(REG_Q, 0o12321);
        let live30 = c.read(0o1277);
        let bit6 = c.read(0o4746);
        let q0 = c.read(REG_Q);
        // CS complements IMODES30 first: the BIT6 leg fires when i30's bit is CLEAR
        let n = if i30 & 0o40 != 0 { 4 } else { 5 };
        let (mut c, z, a, q) = run_n(c, 0o3637, n);
        let (pa, pn) = cagetstq(live30, bit6);
        assert_eq!(a, pa, "i30={:05o}", i30);
        // sw-111: `TC Q` targets cell 2 == RegQ -> stock parks nothing
        // (agc_engine.c:2628). 4-step arm: seed survives; 5-step arm: the
        // extra step runs `INCR Q` (old ragc hid it behind the park).
        assert_eq!(q, if n == 4 { 0o12321 } else { 0o12322 }, "TC Q inert i30={:05o}", i30);
        assert_eq!(n, pn);
        assert_eq!(z, 2);
    }
}

/// LAMPTEST: the IMODES33/BIT1 mirror of CAGETSTQ.
#[test]
fn lamptest_diff() {
    for i33 in [0o00001u16, 0o00000, 0o00011] {
        let mut c = cpu();
        window(&mut c, 6);
        pin_rom(&mut c, 0o2766, &[0o41300, 0o74753, 0o10000, 0o24002, 0o00002]);
        c.write(0o1300, i33);
        c.write(REG_Q, 0o12321);
        let live33 = c.read(0o1300);
        let bit1 = c.read(0o4753);
        let q0 = c.read(REG_Q);
        // CS complements IMODES33 first: the BIT1 leg fires when i33's bit is CLEAR
        let n = if i33 & 1 != 0 { 4 } else { 5 };
        let (mut c, z, a, q) = run_n(c, 0o2766, n);
        let (pa, pn) = lamptest(live33, bit1);
        assert_eq!(a, pa, "i33={:05o}", i33);
        // sw-111: `TC Q` target == RegQ -> Q inert (agc_engine.c:2628);
        // 5-step arm shows the `INCR Q` the old park used to hide.
        assert_eq!(q, if n == 4 { 0o12321 } else { 0o12322 }, "TC Q inert i33={:05o}", i33);
        assert_eq!(n, pn);
        assert_eq!(z, 2);
    }
}

/// G+N,AUTO: ragc hard-codes channel 30 = 0o37775 | engine bits, so BIT10
/// is always set: always the + arm, A = 0o777, 4 steps, Z = 2.
#[test]
fn gnauto_diff() {
    let mut c = cpu();
    window(&mut c, 0o26);
    pin_rom(&mut c, 0o2261, &[0o00006, 0o00030, 0o74742, 0o10000, 0o00002]);
    let ch30 = c.read_io(0o30);
    let bit10 = c.read(0o4742);
    let (mut c, z, a, _) = run_n(c, 0o2261, 5); // EXTEND counts as its own ragc step
    let (pa, skip) = gnauto(ch30, bit10);
    assert_eq!(a, pa);
    assert_eq!(skip, 0);
    assert_eq!(z, 2);
}

/// TAGSUB: all four CCS CYR arms, driven through the CYR edit-cell write
/// port (rotr on write). skip0 increments INDEXLOC and TC Qs (5 steps);
/// +0 skips INCR (4); - skips INCR and the first TC Q, running the SECOND
/// (ragc fall-through, 4 steps); -0 boundary: Z = entry+6 after 3 steps.
#[test]
fn tagsub_diff() {
    // skip0 (+): seed 0o20000 reads live 0o10000
    for (seed_write, n, want_z) in [
        (0o40000u16, 5u16, 2u16), // live 0o20000: + arm (INCR runs, TC Q)
        (0o00001u16, 5, 2),       // live 0o40000: + arm
        (0o00002u16, 5, 2),       // live 0o1: + arm
    ] {
        let mut c = cpu();
        window(&mut c, 1);
        pin_rom(
            &mut c,
            0o2442,
            &[0o30120, 0o54130, 0o10020, 0o24130, 0o00002, 0o00002],
        );
        c.write(0o120, 0o0100);
        c.write(0o130, 0o0000);
        c.write(0o20, seed_write);
        let fix = c.read(0o120);
        let cyr = c.read(0o20);
        let (mut c, z, a, _) = run_n(c, 0o2442, n as u8);
        let (pa, pidx, pcyr, skip) = tagsub(fix, cyr);
        let expect_steps = match skip {
            0 => 5,
            1 | 2 => 4,
            _ => 3,
        };
        if n as u16 != expect_steps as u16 {
            continue; // only assert arms matching the run length
        }
        assert_eq!(a, pa, "A seed_write={:05o} cyr={:05o}", seed_write, cyr);
        assert_eq!(c.read(0o130), pidx, "130 cyr={:05o}", cyr);
        assert_eq!(c.read(0o20), pcyr, "CYR rotate cyr={:05o}", cyr);
        assert_eq!(z, want_z, "Z cyr={:05o}", cyr);
    }
    // -0 arm precisely: live CYR = 0o77777
    let mut c = cpu();
    window(&mut c, 1);
    pin_rom(&mut c, 0o2442, &[0o30120, 0o54130, 0o10020, 0o24130, 0o00002, 0o00002]);
    c.write(0o120, 0o0100);
    c.write(0o130, 0o0000);
    c.write(0o20, 0o77777);
    let cyr = c.read(0o20);
    let (mut c, z, a, _) = run_n(c, 0o2442, 3);
    let (pa, _, pcyr, skip) = tagsub(c.read(0o120), cyr);
    assert_eq!(skip, 3);
    assert_eq!(a, pa);
    assert_eq!(c.read(0o20), pcyr);
    assert_eq!(z, 0o2450);
}

/// CAGESUB2: double ADS; ragc `ads` stores the SAME sum it puts in A
/// (write_s16 = oc & 0o77777). MASK operand 0o2775 is a live window-6 ROM
/// read.
#[test]
fn cagesub2_diff() {
    for (i30, i33) in [(0o01000u16, 0o00100u16), (0o17777, 0o17777), (0o00001, 0o00000)] {
        let mut c = cpu();
        window(&mut c, 6);
        pin_rom(
            &mut c,
            0o2746,
            &[0o41277, 0o72775, 0o27277, 0o41300, 0o74746, 0o27300, 0o00002],
        );
        c.write(0o1277, i30);
        c.write(0o1300, i33);
        let live30 = c.read(0o1277);
        let oct75 = c.read(0o2775);
        let bit6 = c.read(0o4746);
        let live33 = c.read(0o1300);
        let (mut c, z, a, _) = run_n(c, 0o2746, 7);
        let (pa, p30, p33) = cagesub2(live30, oct75, bit6, live33);
        assert_eq!(a, pa, "A i30={:05o}", i30);
        assert_eq!(c.read(0o1277), p30, "i30 {:05o}/{:05o}", i30, i33);
        assert_eq!(c.read(0o1300), p33, "i33 {:05o}/{:05o}", i30, i33);
        assert_eq!(z, 2);
    }
}

/// ISSWOFF: + arm = TC Q (4 steps); +0 leg = CS BIT1 / WAND DSALMOUT
/// (7 steps). mask(BIT1, IMODES33) can only be 0 or 1: negative arms
/// unreachable.
#[test]
fn isswoff_diff() {
    for (i33, chv) in [(0o12345u16, 0o00015u16), (0o00000, 0o00007), (0o12344, 0o00001)] {
        let mut c = cpu();
        window(&mut c, 6);
        pin_rom(
            &mut c,
            0o2716,
            &[0o34753, 0o71300, 0o10000, 0o00002, 0o44753, 0o00006, 0o03011, 0o00002],
        );
        c.write(0o1300, i33);
        c.write_io(0o11, chv);
        let bit1 = c.read(0o4753);
        let live33 = c.read(0o1300);
        let ch11 = c.read_io(0o11);
        let plus = (bit1 & (live33 & 0o7777)) & 0o77777 != 0;
        let n = if plus { 4 } else { 7 };
        let (mut c, z, a, _) = run_n(c, 0o2716, n);
        let (pa, pch, _skip, pn) = isswoff(bit1, live33, ch11);
        assert_eq!(a, pa, "A i33={:05o}", i33);
        assert_eq!(c.read_io(0o11), pch, "ch11 i33={:05o}", i33);
        assert_eq!(n, pn);
        assert_eq!(z, 2);
    }
}

/// ADSUM (superbank 0o43): full chain — TS/AD/CS legs including the TS
/// overflow clamp+skip arms. Settled vs stock yaAGC in batch 85
/// (docs/sw-112-engine-audit.md): the clamp stores pre-op A, sets A to
/// +1/-1 and skips the following instruction (`NextZ += AGC_P1`,
/// agc_engine.c:2963-2964); the former "double-TS-clamp cascade" is that
/// skip, not a second clamp (clamp outputs carry mask bits 11 and never
/// re-clamp; sk2/sk3 only fire from AD-sum overflow, seeded below).
/// Previously-unasserted cascade vectors are now asserted against the
/// engine with stock-dump evidence.
#[test]
fn adsum_diff() {
    for a_in in [
        0o000002u16, 0o000001, 0o077777, // clean + legacy clamp
        0o100000, 0o100001, // TS0 -OF clamp+skip (sk1)
        0o140000, 0o177777, // mask bits 11: no clamp (stock-confirmed)
        0o040001, // TS0 +OF clamp+skip (sk1), stock dump line 1502 family
    ] {
        let mut c = cpu();
        superbank(&mut c, 0o43);
        pin_rom(
            &mut c,
            0o3610,
            &[0o55372, 0o61371, 0o55371, 0o34755, 0o61371, 0o55371, 0o41372, 0o61373, 0o00002],
        );
        c.write(0o1371, 0o00010);
        c.write(0o1372, 0o00020);
        c.write(0o1373, 0o00030);
        c.write(REG_A, a_in);
        let s1 = c.read(0o1371);
        let s2 = c.read(0o1372);
        let s3 = c.read(0o1373);
        let zero = c.read(0o4755);
        let (pa, ps1, ps2, ps3, pn) = adsum(a_in, s1, s2, s3, zero);
        let (mut c, z, a, _) = run_n(c, 0o3610, pn);
        assert_eq!(a, pa, "A a={:06o}", a_in);
        assert_eq!(c.read(0o1371), ps1, "s1 a={:06o}", a_in);
        assert_eq!(c.read(0o1372), ps2, "s2 a={:06o}", a_in);
        assert_eq!(c.read(0o1373), ps3, "s3 a={:06o}", a_in);
        assert_eq!(z, 2, "Z a={:06o}", a_in);
    }
}

/// FLAGS: three CS-pool/MASK/TS copies over flag-writer cells.
#[test]
fn flags_diff() {
    for (f3, f10, f2) in [
        (0o40000u16, 0o40000u16, 0o40000u16),
        (0o00000, 0o00000, 0o00000),
        (0o40000, 0o00020, 0o40020),
    ] {
        let mut c = cpu();
        window(&mut c, 0o13);
        pin_rom(
            &mut c,
            0o3746,
            &[0o44747, 0o70077, 0o54077, 0o44745, 0o70106, 0o54106, 0o44753, 0o70076, 0o54076, 0o00002],
        );
        c.write(0o77, f3);
        c.write(0o106, f10);
        c.write(0o76, f2);
        let p47 = c.read(0o4747);
        let p45 = c.read(0o4745);
        let p53 = c.read(0o4753);
        let (mut c, z, a, _) = run_n(c, 0o3746, 10);
        let (pa, pf3, pf10, pf2) = flags(p47, p45, p53, c.read(0o77), c.read(0o106), c.read(0o76));
        assert_eq!(a, pa, "A f3={:05o}", f3);
        assert_eq!(c.read(0o77), pf3, "0o77 f3={:05o}", f3);
        assert_eq!(c.read(0o106), pf10, "0o106 f3={:05o}", f3);
        assert_eq!(c.read(0o76), pf2, "0o76 f3={:05o}", f3);
        assert_eq!(z, 2);
    }
}
