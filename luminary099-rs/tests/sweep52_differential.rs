//! sw-52 real-logic tier batch 21: seven self-contained LUMINARY131 roots
//! (HITEST b33, MUNG? b37, 10,11 b21, PON2 b37, PON4 b37, GYROEXIT b7,
//! STRTGYRO b7), stepped step-by-step against the ragc engine, differential
//! vs the `agc-sw-support` ports. Landing words pinned (NEVER executed).
//! Every literal prints hex beside octal.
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

/// Fresh CPU, FBANK window on `bank` (superbank for >= 0o40), words
/// SELFCHECK-pinned at `entry`.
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

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

fn say(name: &str, words: &[u16]) {
    println!(
        "{name} SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
}

#[test]
fn hitest_diff() {
    // HITEST @b33:0o2516 — CS FLGWRD11(0o0107) / MASK PSTHIBIT(0o4741 pool)
    // / EXTEND / BZF POS2CHK(0o2540); fall HIGATCHK head 0o2522.
    let words = [0o040107u16, 0o074741, 0o000006, 0o012540];
    let mut chk = win(0o33, 0o2516, &words);
    pin(&mut chk, 0o2522, 0o031642); // HIGATCHK head (fall land, NEVER run)
    pin(&mut chk, 0o2540, 0o034745); // POS2CHK head (BZF land, NEVER run)
    say("HITEST", &words);
    for f11 in [0o00000u16, 0o00020, 0o77777, 0o40020, 0o77757, 0o40000] {
        let mut c = win(0o33, 0o2516, &words);
        c.write(0o107, f11); // FLGWRD11 poison
        c.write(REG_Q, 0o56701);
        let m = hitest(c.read(0o107), c.read(0o4741));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "HITEST F11={} -> A'={} Z'={} steps={}",
            o(f11 as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "HITEST Z f11={f11:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "HITEST A f11={f11:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "HITEST Q (BZF no park)");
    }
}

#[test]
fn mung_diff() {
    // MUNG? @b37:0o3377 — CS FLAGWRD6(0o0102) / MASK MUNFLBIT(0o4744 pool)
    // / EXTEND / BZF GETRVN(0o3326); fall ONEBASE head 0o3403 whose own
    // INTPRET leg is NEVER executed.
    let words = [0o040102u16, 0o074744, 0o000006, 0o013326];
    let mut chk = win(0o37, 0o3377, &words);
    pin(&mut chk, 0o3403, 0o006042); // ONEBASE TC INTPRET head (fall land, NEVER run)
    pin(&mut chk, 0o3326, 0o037713); // GETRVN head (BZF land, NEVER run)
    say("MUNG?", &words);
    for f6 in [0o00000u16, 0o00200, 0o77777, 0o40200, 0o77757, 0o40000] {
        let mut c = win(0o37, 0o3377, &words);
        c.write(0o102, f6); // FLAGWRD6 poison
        c.write(REG_Q, 0o56701);
        let m = mung(c.read(0o102), c.read(0o4744));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MUNG? F6={} -> A'={} Z'={} steps={}",
            o(f6 as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MUNG? Z f6={f6:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MUNG? A f6={f6:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "MUNG? Q (BZF no park)");
    }
}

#[test]
fn ten11_diff() {
    // 10,11 @b21:0o2037 — CA FLAGWRD9(0o0105) / MASK LETABBIT(0o4743 pool)
    // / EXTEND / BZF LANDISP(0o2145); fall P71NOW? head 0o2043.
    let words = [0o030105u16, 0o074743, 0o000006, 0o012145];
    let mut chk = win(0o21, 0o2037, &words);
    pin(&mut chk, 0o2043, 0o041010); // P71NOW? head (fall land, NEVER run)
    pin(&mut chk, 0o2145, 0o023714); // LANDISP head (BZF land, NEVER run)
    say("10,11", &words);
    for f9 in [0o00000u16, 0o00400, 0o77777, 0o40400, 0o77757, 0o40000] {
        let mut c = win(0o21, 0o2037, &words);
        c.write(0o105, f9); // FLAGWRD9 poison
        c.write(REG_Q, 0o56701);
        let m = ten11(c.read(0o105), c.read(0o4743));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "10,11 F9={} -> A'={} Z'={} steps={}",
            o(f9 as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "10,11 Z f9={f9:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "10,11 A f9={f9:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "10,11 Q (BZF no park)");
    }
}

#[test]
fn pon4_diff() {
    // PON4 @b37:0o2245 — CS BIT5(0o4747 pool) / ADS ERCOMP+2 / CA BIT5 /
    // ADS ERCOMP; ragc ads reads+stores the SINGLE cell at data&0o1777, so
    // the ERCOMP 0o2xxx words drive era cells 0o1565/0o1563. Fall lands on
    // the PON TC word 0o2251 (pinned, NEVER run).
    let words = [0o044747u16, 0o027565, 0o034747, 0o027563];
    let mut chk = win(0o37, 0o2245, &words);
    pin(&mut chk, 0o2251, 0o002447); // PON TC EARTHR* head (fall land, NEVER run)
    say("PON4", &words);
    for (e5, e3) in [
        (0o00000u16, 0o00000u16),
        (0o77777, 0o12345),
        (0o40000, 0o37777),
        (0o00001, 0o77777),
        (0o37777, 0o40400),
    ] {
        let mut c = win(0o37, 0o2245, &words);
        c.write(0o1565, e5); // era slot (data&0o1777) for ERCOMP+2
        c.write(0o1563, e3); // era slot (data&0o1777) for ERCOMP
        c.write(REG_Q, 0o56701);
        let m = pon4(c.read(0o4747), c.read(0o1565), c.read(0o1563));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "PON4 E1565={} E1563={} -> A'={} Z'={} E1565'={} E1563'={} steps={}",
            o(e5 as usize), o(e3 as usize), o(m.a as usize), o(m.z as usize),
            o(m.e1565_st as usize), o(m.e1563_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PON4 Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PON4 A e5={e5:o}");
        assert_eq!(o(c.read(0o1565) as usize), o(m.e1565_st as usize), "PON4 0o1565 e5={e5:o}");
        assert_eq!(o(c.read(0o1563) as usize), o(m.e1563_st as usize), "PON4 0o1563 e3={e3:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "PON4 Q untouched");
    }
}

#[test]
fn pon2_diff() {
    // PON2 @b37:0o2240 — CS BIT5 / ADS ERCOMP+2 / CA BIT5 / ADS ERCOMP+4 /
    // TCF PON(0o2251, raw land, no park). Era cells 0o1565/0o1567.
    let words = [0o044747u16, 0o027565, 0o034747, 0o027567, 0o012251];
    let mut chk = win(0o37, 0o2240, &words);
    pin(&mut chk, 0o2251, 0o002447); // PON TC EARTHR* head (TCF land, NEVER run)
    say("PON2", &words);
    for (e5, e7) in [
        (0o00000u16, 0o00000u16),
        (0o77777, 0o12345),
        (0o40000, 0o37777),
        (0o00001, 0o77777),
        (0o37777, 0o40400),
    ] {
        let mut c = win(0o37, 0o2240, &words);
        c.write(0o1565, e5); // era slot (data&0o1777) for ERCOMP+2
        c.write(0o1567, e7); // era slot (data&0o1777) for ERCOMP+4
        c.write(REG_Q, 0o56701);
        let m = pon2(c.read(0o4747), c.read(0o1565), c.read(0o1567));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "PON2 E1565={} E1567={} -> A'={} Z'={} E1565'={} E1567'={} steps={}",
            o(e5 as usize), o(e7 as usize), o(m.a as usize), o(m.z as usize),
            o(m.e1565_st as usize), o(m.e1567_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PON2 Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PON2 A e5={e5:o}");
        assert_eq!(o(c.read(0o1565) as usize), o(m.e1565_st as usize), "PON2 0o1565 e5={e5:o}");
        assert_eq!(o(c.read(0o1567) as usize), o(m.e1567_st as usize), "PON2 0o1567 e7={e7:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "PON2 Q (TCF no park)");
    }
}

#[test]
fn gyroexit_diff() {
    // GYROEXIT @b7:0o3530 — CAF BIT10(0o4742 pool) / EXTEND / WOR CHAN14 /
    // TCF TASKOVER(0o5261 fixed). io WOR full-0x7FFF accumulate mask
    // (sw-49): skew bits 12-14 in the io seeds.
    let words = [0o034742u16, 0o000006, 0o005014, 0o015261];
    let mut chk = win(0o7, 0o3530, &words);
    pin(&mut chk, 0o5261, 0o010332); // TASKOVER head (TCF land, NEVER run)
    say("GYROEXIT", &words);
    for io in [0o00000u16, 0o77777, 0o40000, 0o70000, 0o12345, 0o00001] {
        let mut c = win(0o7, 0o3530, &words);
        c.write_io(0o14, io); // CHAN14 seed
        c.write(REG_Q, 0o56701);
        let m = gyroexit(c.read(0o4742), c.read_io(0o14));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GYROEXIT IO={} -> A'={} Z'={} IO14'={} steps={}",
            o(io as usize), o(m.a as usize), o(m.z as usize), o(m.chan14 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GYROEXIT Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GYROEXIT A io={io:o}");
        assert_eq!(o(c.read_io(0o14) as usize), o(m.chan14 as usize), "GYROEXIT CHAN14 io={io:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "GYROEXIT Q (TCF no park)");
    }
}

#[test]
fn strtgyro_diff() {
    // STRTGYRO @b7:0o3376 — CS GDESELCT(b7 0o3617 LIVE ROM) / EXTEND /
    // WAND CHAN14 / TC CAGETEST(0o3632): parks Q = 0o3402, raw-lands
    // Z = 0o3632 (pinned, NEVER run).
    let words = [0o043617u16, 0o000006, 0o003014, 0o003632];
    let mut chk = win(0o7, 0o3376, &words);
    pin(&mut chk, 0o3632, 0o034746); // CAGETEST head (TC land, NEVER run)
    say("STRTGYRO", &words);
    for io in [0o00000u16, 0o77777, 0o40000, 0o70000, 0o001777, 0o00001] {
        let mut c = win(0o7, 0o3376, &words);
        c.write_io(0o14, io); // CHAN14 seed
        c.write(REG_Q, 0o56701);
        let m = strtgyro(c.read(0o3617), c.read_io(0o14), 0o56701);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "STRTGYRO IO={} -> A'={} Z'={} Q'={} IO14'={} steps={}",
            o(io as usize), o(m.a as usize), o(m.z as usize), o(m.q as usize),
            o(m.chan14 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "STRTGYRO Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "STRTGYRO A io={io:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "STRTGYRO Q (TC parks own+1)");
        assert_eq!(o(c.read_io(0o14) as usize), o(m.chan14 as usize), "STRTGYRO CHAN14 io={io:o}");
    }
}
