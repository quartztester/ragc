//! sw-47 real-logic tier batch 18: eight self-contained LUMINARY131 roots
//! (ENTPAS0 b41 superbank, 11DSPIN b40 superbank, PIPUSE b7, R24LEM1 b24,
//! JOBSLEEP b2 fixed, PROGLARM b2 fixed, NVSBCOM b2 fixed, RRTRKF b2
//! fixed), stepped step-by-step against the ragc engine, differential vs
//! the `agc-sw-support` ports. Landing words pinned (NEVER executed).
//! Every literal prints hex beside octal.
use agc_sw_support::*;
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

/// Fresh CPU, FBANK window on `bank` (superbank for >= 0o40), words
/// SELFCHECK-pinned at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    if bank >= 0o40 {
        c.superbank_strap(true);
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
fn entpas0_diff() {
    // ENTPAS0 @b41:0o2035 (superbank) — CAF ZERO(0o4755 win) / TS
    // DECBRNCH(0o0777) / CS VD1(0o4360 fixed) / TS DSPCOUNT(0o0776); fall
    // TESTVB 0o2041.
    let words = [0o034755u16, 0o054777, 0o044360, 0o054776];
    let mut chk = win(0o41, 0o2035, &words);
    pin(&mut chk, 0o2041, 0o041000); // TESTVB head (landing, never executed)
    say("ENTPAS0", &words);
    let mut c = win(0o41, 0o2035, &words);
    c.write(0o0777, 0o12345); // DECBRNCH poison
    c.write(0o0776, 0o54321); // DSPCOUNT poison
    let m = entpas0(c.read(0o4755), c.read(0o4360));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "ENTPAS0 -> A'={} Z'={} dec'={} dsp'={} steps={}",
        o(m.a as usize),
        o(m.z as usize),
        o(m.decbrnch_st as usize),
        o(m.dspcount_st as usize),
        m.steps
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ENTPAS0 Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ENTPAS0 A");
    assert_eq!(o(c.read(0o0777) as usize), o(m.decbrnch_st as usize), "ENTPAS0 DECBRNCH");
    assert_eq!(o(c.read(0o0776) as usize), o(m.dspcount_st as usize), "ENTPAS0 DSPCOUNT");
}

#[test]
fn dspin11_diff() {
    // 11DSPIN @b40:0o3440 (superbank) — TS DSREL(0o0141) / CAF TWO(0o4752
    // win) / TS COUNT(0o0143) / XCH Q / TS DSEXIT(0o0114) / TC
    // DSPIN1(0o3403). TS1 armed skips the CAF (5 steps); TS2 fed raw Q
    // armed skips the TC: land 0o3446 (DSPOCTIN head, pinned), Q keeps
    // the XCH's oc(A). TC leg: Q parks 0o3446, Z raw-lands 0o3403.
    let words = [0o054141u16, 0o034752, 0o054143, 0o056002, 0o054114, 0o003403];
    let mut chk = win(0o40, 0o3440, &words);
    pin(&mut chk, 0o3446, 0o003356); // DSPOCTIN head (TS2-skip landing, never executed)
    pin(&mut chk, 0o3403, 0o000004); // DSPIN1 head (TC landing, never executed; era slot, not ROM)
    say("11DSPIN", &words);
    for (a, q) in [
        (0o12345u16, 0o12345u16), // both no-arm: TC leg
        (0o000000, 0o000000),     // TS1 zero no-arm; Q 0: TS2 no-arm
        (0o40000, 0o000000),      // TS1 -0 arm (skip CAF), TS2 no-arm
        (0o100000, 0o000001),     // TS1 neg arm, TS2 no-arm
        (0o000001, 0o40000),      // TS1 no-arm, TS2 -0 arm (TC skipped)
        (0o000002, 0o100000),     // TS2 neg arm (TC skipped)
        (0o177777, 0o177777),     // both arms: skip CAF and TC
    ] {
        let mut c = win(0o40, 0o3440, &words);
        c.write(REG_A, a);
        c.write(REG_Q, q);
        c.write(0o0141, 0o77777); // DSREL poison
        c.write(0o0143, 0o77777); // COUNT poison
        c.write(0o0114, 0o77777); // DSEXIT poison
        let m = dspin11(a, q, c.read(0o4752));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "11DSPIN A={} Q={} -> A'={} Z'={} Q'={} steps={} dsrel'={} cnt'={} dse'={}",
            o(a as usize),
            o(q as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.q as usize),
            m.steps,
            o(m.dsrel_st as usize),
            o(m.count_st as usize),
            o(m.dsexit_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "11DSPIN Z a={a:o} q={q:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "11DSPIN A a={a:o} q={q:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "11DSPIN Q a={a:o} q={q:o}");
        assert_eq!(o(c.read(0o0141) as usize), o(m.dsrel_st as usize), "11DSPIN DSREL a={a:o}");
        assert_eq!(o(c.read(0o0143) as usize), o(m.count_st as usize), "11DSPIN COUNT a={a:o} q={q:o}");
        assert_eq!(o(c.read(0o0114) as usize), o(m.dsexit_st as usize), "11DSPIN DSEXIT q={q:o}");
    }
}

#[test]
fn pipuse_diff() {
    // PIPUSE @b7:0o3264 — CS ZERO(0o4755 win) / TS PIPAX(0o0037) / TS
    // PIPAY(0o0040) / TS PIPAZ(0o0041); fall PIPUSE1 0o3270.
    let words = [0o044755u16, 0o054037, 0o054040, 0o054041];
    let mut chk = win(0o7, 0o3264, &words);
    pin(&mut chk, 0o3270, 0o003637); // PIPUSE1 head (landing, never executed)
    say("PIPUSE", &words);
    let mut c = win(0o7, 0o3264, &words);
    // Cells 0o32..0o60 are ragc's SPECIAL-reg window (sw-40): seeds and
    // TS stores are both INVISIBLE. Snapshot pre-reads, prove invariance.
    let (x0, y0, z0) = (c.read(0o0037), c.read(0o0040), c.read(0o0041));
    let m = pipuse(c.read(0o4755));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "PIPUSE -> A'={} Z'={} x'={}(inv) y'={}(inv) z'={}(inv) steps={}",
        o(m.a as usize),
        o(m.z as usize),
        o(c.read(0o0037) as usize),
        o(c.read(0o0040) as usize),
        o(c.read(0o0041) as usize),
        m.steps
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PIPUSE Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PIPUSE A");
    // sw-114: cells 0o32..=0o60 are plain Erasable storage in stock
    // (agc_engine.c FindMemoryWord :2444-2447, Assign :879-883): the TS
    // stores into PIPAX/Y/Z (0o37/0o40/0o41) are VISIBLE and land the
    // wr15(CS A) image — the old "store invisible" assert encoded ragc's
    // drop-write quirk and the 200k L099 golden disproves it.
    for (cell, pre) in [(0o0037usize, x0), (0o0040, y0), (0o0041, z0)] {
        let post = c.read(cell);
        assert_eq!(o(post as usize), o(wr15(m.a) as usize), "PIPUSE cell {:o} store visible", cell);
        let _ = pre;
    }
}

#[test]
fn r24lem1_diff() {
    // R24LEM1 @b24:0o3214 — CAF ZERO(0o4755 win) / TS DATAGOOD(0o3733) /
    // TS OMEGAD(0o3734) / TS OMEGAD+1(0o3735); fall R24LEM2 0o3220.
    // Windowed era cells under the FBANK 0o24 window.
    let words = [0o034755u16, 0o055733, 0o055734, 0o055735];
    let mut chk = win(0o24, 0o3214, &words);
    pin(&mut chk, 0o3220, 0o005353); // R24LEM2 head (landing, never executed)
    say("R24LEM1", &words);
    let mut c = win(0o24, 0o3214, &words);
    // ragc ts stores via get_kaddr_ram: 11-bit mask moves 0o3733-5 to
    // 0o1733-5 (era slot, visible through c.read; the 0o37xx window cells
    // read through to bank ROM instead).
    c.write(0o1733, 0o12345); // DATAGOOD poison (alias slot)
    c.write(0o1734, 0o23456); // OMEGAD poison
    c.write(0o1735, 0o34567); // OMEGAD+1 poison
    let m = r24lem1(c.read(0o4755));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "R24LEM1 -> A'={} Z'={} dg'={} od'={} od1'={} steps={}",
        o(m.a as usize),
        o(m.z as usize),
        o(m.datagood_st as usize),
        o(m.omegad_st as usize),
        o(m.omegad1_st as usize),
        m.steps
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R24LEM1 Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R24LEM1 A");
    assert_eq!(o(c.read(0o1733) as usize), o(m.datagood_st as usize), "R24LEM1 DATAGOOD@0o1733");
    assert_eq!(o(c.read(0o1734) as usize), o(m.omegad_st as usize), "R24LEM1 OMEGAD@0o1734");
    assert_eq!(o(c.read(0o1735) as usize), o(m.omegad1_st as usize), "R24LEM1 OMEGAD+1@0o1735");
}

#[test]
fn jobsleep_diff() {
    // JOBSLEEP @b2:0o5133 fixed — TS LOC(0o0164) / CAF EXECBANK(live ROM
    // 0o5163) / TS FBANK(cell 0o4: window move, readback w & 0x7C00) /
    // TCF JOBSLP1(0o2777 raw-land, no park). Armed TS skips the CAF:
    // FBANK stores wr15(clamped A), 3 steps (sw-27/sw-45).
    let words = [0o054164u16, 0o035163, 0o054004, 0o012777];
    let mut chk = win(0o2, 0o5133, &words);
    println!("JOBSLEEP EXECBANK@0o5163 = {}", o(chk.read(0o5163) as usize));
    say("JOBSLEEP", &words);
    drop(chk);
    for a in [0o12345u16, 0o40000, 0o100000, 0o177777, 0] {
        let mut c = win(0o2, 0o5133, &words);
        c.write(REG_A, a);
        c.write(0o0164, 0o77777); // LOC poison
        let m = jobsleep(a, c.read(0o5163));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "JOBSLEEP A={} -> A'={} Z'={} loc'={} fb'={} steps={}",
            o(a as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.loc_st as usize),
            o(m.fbank_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "JOBSLEEP Z a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "JOBSLEEP A a={a:o}");
        assert_eq!(o(c.read(0o0164) as usize), o(m.loc_st as usize), "JOBSLEEP LOC a={a:o}");
        assert_eq!(o(c.read(0o4) as usize), o(m.fbank_st as usize), "JOBSLEEP FBANK a={a:o}");
    }
}

#[test]
fn progalarm_diff() {
    // PROGLARM @b2:0o5614 fixed — LXCH FAILREG+2(0o0377) / CS
    // DSPTAB+11D(0o1035) / MASK OCT40400(live ROM 0o5632) / ADS
    // DSPTAB+11D; fall MULTEXIT 0o5620.
    let words = [0o022377u16, 0o041035, 0o075632, 0o027035];
    let mut chk = win(0o2, 0o5614, &words);
    pin(&mut chk, 0o5620, 0o056061); // MULTEXIT head (landing, never executed)
    pin(&mut chk, 0o5632, 0o040400); // OCT40400 ROM word
    say("PROGLARM", &words);
    for (l, dpt) in [
        (0o12345u16, 0o000000u16), // CS all-ones, MASK keeps 0o40400 leg, ADS 0+
        (0o77777, 0o77777),        // CS +0, ADS -0 store leg
        (0o000001, 0o36377),       // ADS overflow leg
    ] {
        let mut c = win(0o2, 0o5614, &words);
        c.write(REG_L, l);
        c.write(0o0377, 0o54321); // FAILREG+2 poison
        c.write(0o1035, dpt); // DSPTAB+11D
        let m = progalarm(l, c.read(0o0377), c.read(0o1035), c.read(0o5632));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "PROGLARM L={} DPT={} -> A'={} L'={} Z'={} fr'={} dpt'={} steps={}",
            o(l as usize),
            o(dpt as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.failreg_st as usize),
            o(m.dsptab_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PROGLARM Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PROGLARM A l={l:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "PROGLARM L l={l:o}");
        assert_eq!(o(c.read(0o0377) as usize), o(m.failreg_st as usize), "PROGLARM FAILREG+2 l={l:o}");
        assert_eq!(o(c.read(0o1035) as usize), o(m.dsptab_st as usize), "PROGLARM DSPTAB+11D dpt={dpt:o}");
    }
}

#[test]
fn nvsbcom_diff() {
    // NVSBCOM @b2:0o4164 fixed — AD Q (RAW Q operand) / TS NVQTEM(0o1036)
    // / LXCH MONSAVE2(0o1021) / TC KILMONON(0o4204, Q parks 0o4170).
    // Armed TS skips the LXCH: MONSAVE2 untouched, 3 steps.
    let words = [0o060002u16, 0o055036, 0o023021, 0o004204];
    let mut chk = win(0o2, 0o4164, &words);
    pin(&mut chk, 0o4204, 0o034735); // KILMONON head (landing, never executed)
    say("NVSBCOM", &words);
    for (a, q, l) in [
        (0o12345u16, 0o000001u16, 0o54321u16), // no-arm: LXCH runs
        (0o000001, 0o37776, 0o000002),         // AD wraps +0? leg
        (0o40000, 0o000000, 0o000000),         // -0 sum: TS arms, LXCH skipped
        (0o100000, 0o000001, 0o000000),        // neg arm: LXCH skipped
        (0o000000, 0o000000, 0o000000),        // zero: no arm
    ] {
        let mut c = win(0o2, 0o4164, &words);
        c.write(REG_A, a);
        c.write(REG_Q, q);
        c.write(REG_L, l);
        c.write(0o1036, 0o77777); // NVQTEM poison
        c.write(0o1021, 0o12345); // MONSAVE2 seed
        let m = nvsbcom(a, q, l, c.read(0o1021));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NVSBCOM A={} Q={} L={} -> A'={} L'={} Z'={} Q'={} nvq'={} ms'={} steps={}",
            o(a as usize),
            o(q as usize),
            o(l as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.q as usize),
            o(m.nvqtem_st as usize),
            o(m.monsave2_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NVSBCOM Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NVSBCOM A a={a:o} q={q:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "NVSBCOM L a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NVSBCOM Q");
        assert_eq!(o(c.read(0o1036) as usize), o(m.nvqtem_st as usize), "NVSBCOM NVQTEM a={a:o} q={q:o}");
        assert_eq!(o(c.read(0o1021) as usize), o(m.monsave2_st as usize), "NVSBCOM MONSAVE2 a={a:o} q={q:o}");
    }
}

#[test]
fn rrtrkf_diff() {
    // RRTRKF @b2:0o4570 fixed — CA BIT8(0o4744 win) / TS L / CAF
    // 13,7,2(live ROM 0o4615) / MASK RADMODES(0o0110) / EXTEND / BZF
    // TRKFLON(0o4601 raw-land, no park); fall RRCHECK 0o4576.
    let words = [0o034744u16, 0o054001, 0o034615, 0o070110, 0o000006, 0o014601];
    let mut chk = win(0o2, 0o4570, &words);
    pin(&mut chk, 0o4576, 0o034750); // RRCHECK head (fall landing, never executed)
    pin(&mut chk, 0o4601, 0o030001); // TRKFLON head (BZF landing, never executed)
    let c1372 = chk.read(0o4615) as u16;
    println!("RRTRKF 13,7,2@0o4615 = {} BIT8@0o4744 = {}", o(c1372 as usize), o(chk.read(0o4744) as usize));
    say("RRTRKF", &words);
    for rm in [0o000000u16, 0o77777, 0o40000, 0o73777] {
        let mut c = win(0o2, 0o4570, &words);
        c.write(0o0110, rm); // RADMODES
        c.write(REG_L, 0o12345); // L poison (TS L overwrites)
        let m = rrtrkf(c.read(0o4744), c.read(0o4615), c.read(0o0110));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "RRTRKF RM={} -> A'={} L'={} Z'={} steps={}",
            o(rm as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "RRTRKF Z rm={rm:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RRTRKF A rm={rm:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "RRTRKF L rm={rm:o}");
    }
}
