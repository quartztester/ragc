//! sw-48 real-logic tier batch 19: eight self-contained LUMINARY131 roots
//! (B5OFF b2 fixed, STATQUO b4, NODVMON2 b33, ENGINOF1 b36, TRKFLON b2
//! fixed, HIPRIO b10, ASKIFNRM b10, SWRETURN b2 fixed), stepped step-by-step
//! against the ragc engine, differential vs the `agc-sw-support` ports.
//! Landing words pinned (NEVER executed). Every literal prints hex beside
//! octal.
use agc_sw_support::*;
use luminary099_rs::addr::{REG_A, REG_Q, REG_Z, REG_L};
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
fn b5off_diff() {
    // B5OFF @b2:0o5563 fixed — CS BIT5(0o4747 pool ROM) / MASK
    // EXTVBACT(0o1043 era) / TS EXTVBACT / TC ENDOFJOB(0o5155). CS then
    // MASK leave bit15==bit14, TS arms UNARMABLE (sw-17); single leg.
    let words = [0o044747u16, 0o071043, 0o055043, 0o005155];
    let mut chk = win(0o2, 0o5563, &words);
    pin(&mut chk, 0o5155, 0o035163); // ENDOFJOB head (TC landing, never executed)
    say("B5OFF", &words);
    for extvb in [0o00000u16, 0o77777, 0o40400, 0o37777, 0o12345] {
        let mut c = win(0o2, 0o5563, &words);
        c.write(0o1043, extvb); // EXTVBACT poison
        c.write(REG_A, 0o12345); // A overwritten by CS regardless
        c.write(REG_Q, 0o56701);
        let m = b5off(c.read(0o4747), c.read(0o1043));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "B5OFF EXT={} -> A'={} Z'={} Q'={} st'={} steps={}",
            o(extvb as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.q as usize),
            o(m.extvbact_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "B5OFF Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "B5OFF A ext={extvb:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "B5OFF Q (TC park own+1)");
        assert_eq!(o(c.read(0o1043) as usize), o(m.extvbact_st as usize), "B5OFF EXTVBACT ext={extvb:o}");
    }
}

#[test]
fn statquo_diff() {
    // STATQUO @b4:0o2310 — CS FLAGWRD1(0o0075) / MASK OCT120(0o4775 pool)
    // / ADS FLAGWRD1 / TCF GOMOD(0o2224 raw land, no park).
    let words = [0o040075u16, 0o074775, 0o026075, 0o012224];
    let mut chk = win(0o4, 0o2310, &words);
    pin(&mut chk, 0o2224, 0o004674); // GOMOD head (TCF landing, never executed)
    say("STATQUO", &words);
    for f1 in [0o00000u16, 0o00020, 0o77777, 0o77757, 0o40020, 0o07777] {
        let mut c = win(0o4, 0o2310, &words);
        c.write(0o0075, f1); // FLAGWRD1 poison
        c.write(REG_Q, 0o56701);
        let m = statquo(c.read(0o0075), c.read(0o4775));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "STATQUO F1={} OCT120={} -> A'={} st'={} Z'={} steps={}",
            o(f1 as usize),
            o(0o4775),
            o(m.a as usize),
            o(m.flagwrd1_st as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "STATQUO Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "STATQUO A f1={f1:o}");
        assert_eq!(o(c.read(0o0075) as usize), o(m.flagwrd1_st as usize), "STATQUO FLAGWRD1 f1={f1:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "STATQUO Q untouched (TCF no park)");
    }
}

#[test]
fn nodvmon2_diff() {
    // NODVMON2 @b33:0o2346 — CS FLAGWRD6(0o0102) / MASK AUXFLBIT(0o4752
    // pool) / ADS FLAGWRD6 / TCF USEJETS(0o2375 raw land).
    let words = [0o040102u16, 0o074752, 0o026102, 0o012375];
    let mut chk = win(0o33, 0o2346, &words);
    pin(&mut chk, 0o2375, 0o040111); // USEJETS head (TCF landing, never executed)
    say("NODVMON2", &words);
    for f6 in [0o00000u16, 0o00006, 0o77777, 0o77771, 0o40002, 0o07777] {
        let mut c = win(0o33, 0o2346, &words);
        c.write(0o0102, f6); // FLAGWRD6 poison
        let m = nodvmon2(c.read(0o0102), c.read(0o4752));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NODVMON2 F6={} -> A'={} st'={} Z'={} steps={}",
            o(f6 as usize),
            o(m.a as usize),
            o(m.flagwrd6_st as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NODVMON2 Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NODVMON2 A f6={f6:o}");
        assert_eq!(o(c.read(0o0102) as usize), o(m.flagwrd6_st as usize), "NODVMON2 FLAGWRD6 f6={f6:o}");
    }
}

#[test]
fn enginof1_diff() {
    // ENGINOF1 @b36:0o3561 — CS FLAGWRD7(0o0103) / MASK IDLEFBIT(0o4745
    // pool) / ADS FLAGWRD7 / TC NOULLAGE(0o2657): Q parks own+1=0o3565.
    let words = [0o040103u16, 0o074745, 0o026103, 0o002657];
    let mut chk = win(0o36, 0o3561, &words);
    pin(&mut chk, 0o2657, 0o044746); // NOULLAGE head (TC landing, never executed)
    say("ENGINOF1", &words);
    for f7 in [0o00000u16, 0o00040, 0o77777, 0o77737, 0o40040, 0o07777] {
        let mut c = win(0o36, 0o3561, &words);
        c.write(0o0103, f7); // FLAGWRD7 poison
        c.write(REG_Q, 0o56701);
        let m = enginof1(c.read(0o0103), c.read(0o4745));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ENGINOF1 F7={} -> A'={} st'={} Z'={} Q'={} steps={}",
            o(f7 as usize),
            o(m.a as usize),
            o(m.flagwrd7_st as usize),
            o(m.z as usize),
            o(m.q as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ENGINOF1 Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ENGINOF1 A f7={f7:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "ENGINOF1 Q (TC park own+1)");
        assert_eq!(o(c.read(0o0103) as usize), o(m.flagwrd7_st as usize), "ENGINOF1 FLAGWRD7 f7={f7:o}");
    }
}

#[test]
fn trkflon_diff() {
    // TRKFLON @b2:0o4601 fixed — CA L / AD DSPTAB+11D(0o1035) / MASK L
    // (read_s15 corner, L-side raw & 0x7FFF) / EXTEND / BZF TCQ(0o6745);
    // fall to FLIP head 0o4606 (pinned). EXTEND own step: 5 steps both
    // legs.
    let words = [0o030001u16, 0o061035, 0o070001, 0o000006, 0o016745];
    let mut chk = win(0o2, 0o4601, &words);
    pin(&mut chk, 0o4606, 0o031035); // FLIP head (fall landing, never executed)
    say("TRKFLON", &words);
    for (l, tab) in [
        (0o00000u16, 0o00000u16), // A stays 0: BZF taken
        (0o12345, 0o23456),       // fall leg
        (0o77777, 0o77777),       // -0 + -0 -> oc(A)=0x3FFF & L=0x3FFF -> se -> 0xFFFF taken
        (0o77777, 0o00001),       // se(-0)+1 = 0 -> raw 0 taken
        (0o37777, 0o40000),       // oc then mask leg: fall
        (0o55555, 0o22222),       // mixed sign fall
    ] {
        let mut c = win(0o2, 0o4601, &words);
        c.write(REG_L, l);
        c.write(0o1035, tab); // DSPTAB+11D poison
        c.write(REG_Q, 0o56701);
        let m = trkflon(c.read(REG_L), c.read(0o1035));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TRKFLON L={} TAB={} -> A'={} Z'={} steps={}",
            o(l as usize),
            o(tab as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TRKFLON Z l={l:o} tab={tab:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TRKFLON A l={l:o} tab={tab:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "TRKFLON Q untouched (BZF no park)");
    }
}

#[test]
fn hiprio_diff() {
    // HIPRIO @b10:0o2523 — CA FLAGWRD4(0o0100) / MASK OCT40400 (fixed-ROM
    // cell 0o5632, rd15 -> 0xC100) / EXTEND / BZF ASKIFNRM(0o2531); fall
    // SETMARK head 0o2527 (pinned). 4 steps both legs.
    let words = [0o030100u16, 0o075632, 0o000006, 0o012531];
    let mut chk = win(0o10, 0o2523, &words);
    pin(&mut chk, 0o2527, 0o034755); // SETMARK head (fall landing, never executed)
    say("HIPRIO", &words);
    for f4 in [0o00000u16, 0o03677, 0o40400, 0o00020, 0o47777] {
        let mut c = win(0o10, 0o2523, &words);
        c.write(0o0100, f4); // FLAGWRD4 poison
        let m = hiprio(c.read(0o0100), c.read(0o5632));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "HIPRIO F4={} -> A'={} Z'={} steps={}",
            o(f4 as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "HIPRIO Z f4={f4:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "HIPRIO A f4={f4:o}");
    }
}

#[test]
fn askifnrm_diff() {
    // ASKIFNRM @b10:0o2531 — CA FLAGWRD4 / MASK OCT10200 (b10 window cell
    // 0o3541, 0o10200 -> bits 12+7) / EXTEND / BZF OKTOCOPY(0o2537); fall
    // to 0o2535 (pinned word 0o034753).
    let words = [0o030100u16, 0o073541, 0o000006, 0o012537];
    let mut chk = win(0o10, 0o2531, &words);
    pin(&mut chk, 0o2535, 0o034753); // unlabeled stub head (fall landing, never executed)
    say("ASKIFNRM", &words);
    for f4 in [0o00000u16, 0o00200, 0o47777, 0o07777, 0o10000] {
        let mut c = win(0o10, 0o2531, &words);
        c.write(0o0100, f4); // FLAGWRD4 poison
        let m = askifnrm(c.read(0o0100), c.read(0o3541));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ASKIFNRM F4={} -> A'={} Z'={} steps={}",
            o(f4 as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ASKIFNRM Z f4={f4:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ASKIFNRM A f4={f4:o}");
    }
}

#[test]
fn swreturn_diff() {
    // SWRETURN @b2:0o4631 fixed — XCH BUF2+1(0o134) / XCH FBANK(0o4) /
    // XCH BUF2+1 / TC BUF2(0o133). The FBANK swap moves the window
    // (cells 3/4/6 re-encode); fetches unaffected (fixed bank 2). Final
    // A = se(wr15(A0)). BUF2 era cell seeded with word 0o2 (TC Q), NEVER
    // executed.
    let words = [0o056134u16, 0o056004, 0o056134, 0o000133];
    let mut chk = win(0o2, 0o4631, &words);
    say("SWRETURN", &words);
    for (a0, b2) in [
        (0o12345u16, 0o00000u16), // window zeroed by swap
        (0o12345, 0o34567),       // re-encode leg: fb/eb/bb all move
        (0o47777, 0o34567),       // A0 neg-overflow: oc collapse
        (0o77777, 0o76570),       // -0 round-trip, fb-only move
        (0o71107, 0o00007),       // eb-only move
    ] {
        let mut c = win(0o2, 0o4631, &words);
        c.write(0o0133, 0o000002); // BUF2: harmless TC Q word (landing, never executed)
        c.write(0o0134, b2); // BUF2+1 poison
        c.write(REG_A, a0);
        c.write(REG_Q, 0o56701);
        let m = swreturn(c.read(REG_A), c.read(0o0134), c.read(0o004), c.read(0o003));
        pin(&mut c, 0o0133, 0o000002);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SWRETURN A={} B={} -> A'={} Z'={} Q'={} buf'={} fb'={} eb'={} bb'={}",
            o(a0 as usize),
            o(b2 as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.q as usize),
            o(m.buf2p1_st as usize),
            o(m.fbank_st as usize),
            o(m.ebank_st as usize),
            o(m.bbank_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SWRETURN Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SWRETURN A a={a0:o} b={b2:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "SWRETURN Q (TC park own+1)");
        assert_eq!(o(c.read(0o0134) as usize), o(m.buf2p1_st as usize), "SWRETURN BUF2+1 a={a0:o}");
        assert_eq!(o(c.read(0o0004) as usize), o(m.fbank_st as usize), "SWRETURN FBANK b={b2:o}");
        assert_eq!(o(c.read(0o0003) as usize), o(m.ebank_st as usize), "SWRETURN EBANK b={b2:o}");
        assert_eq!(o(c.read(0o0006) as usize), o(m.bbank_st as usize), "SWRETURN BBANK b={b2:o}");
    }
}
