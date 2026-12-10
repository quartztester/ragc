//! sw-49 real-logic tier batch 20: nine self-contained LUMINARY131 roots
//! (ISWRETRN b2 fixed, LRHEIGHT b25, R61C+L02 b23, RESET22 b4, TESTVB b41
//! superbank, CAGESUB b6, VACDSP b10, FLASHV? b21, NORBACK b40 superbank),
//! stepped step-by-step against the ragc engine, differential vs the
//! `agc-sw-support` ports. Landing words pinned (NEVER executed). Every
//! literal prints hex beside octal.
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
fn iswretrn_diff() {
    // ISWRETRN @b2:0o4707 fixed — XCH RUPTREG4(0o73) / XCH FBANK(4) /
    // XCH RUPTREG4 / TC RUPTREG3(0o72: seeded TC-Q word 0o2, NEVER run).
    let words = [0o056073u16, 0o056004, 0o056073, 0o000072];
    let mut chk = win(0o2, 0o4707, &words);
    say("ISWRETRN", &words);
    for (a0, r4) in [
        (0o00001u16, 0o12345u16),
        (0o77777, 0o77777),
        (0o40400, 0o37777),
        (0o37777, 0o40400),
        (0o12345, 0o00000),
    ] {
        let mut c = win(0o2, 0o4707, &words);
        c.write(0o72, 0o000002); // RUPTREG3 seed: TC Q, NEVER executed
        c.write(0o73, r4);       // RUPTREG4 poison
        c.write(0o3, 0o001200);  // EBANK view (eb=2)
        c.write(REG_A, a0);
        c.write(REG_Q, 0o56701);
        let (fbv, ebv) = (c.read(0o4), c.read(0o3));
        let m = iswretrn(c.read(REG_A), c.read(0o73), fbv, ebv);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ISWRETRN A={} R4={} -> A'={} Z'={} Q'={} R4'={} FB'={} EB'={} BB'={} steps={}",
            o(a0 as usize), o(r4 as usize), o(m.a as usize), o(m.z as usize),
            o(m.q as usize), o(m.ruptreg4_st as usize), o(m.fbank_st as usize),
            o(m.ebank_st as usize), o(m.bbank_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ISWRETRN Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ISWRETRN A a={a0:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "ISWRETRN Q (TC parks own+1)");
        assert_eq!(o(c.read(0o73) as usize), o(m.ruptreg4_st as usize), "ISWRETRN RUPTREG4");
        assert_eq!(o(c.read(0o4) as usize), o(m.fbank_st as usize), "ISWRETRN FBANK re-encode");
        assert_eq!(o(c.read(0o3) as usize), o(m.ebank_st as usize), "ISWRETRN EBANK untouched");
        assert_eq!(o(c.read(0o6) as usize), o(m.bbank_st as usize), "ISWRETRN BBANK view");
    }
}

#[test]
fn lrheight_diff() {
    // LRHEIGHT @b25:0o3273 — CAF BIT5(0o4747 pool LIVE) / TS ITEMP1(0o61)
    // / CAF BIT9(0o4743) / TC SCALECHK-1(0o3321, pinned land).
    let words = [0o034747u16, 0o054061, 0o034743, 0o003321];
    let mut chk = win(0o25, 0o3273, &words);
    pin(&mut chk, 0o3321, 0o054001); // SCALECHK-1 head: TS L (TC land, NEVER run)
    say("LRHEIGHT", &words);
    for it in [0o00000u16, 0o77777, 0o40400, 0o12345, 0o37777] {
        let mut c = win(0o25, 0o3273, &words);
        c.write(0o61, it); // ITEMP1 poison
        c.write(REG_Q, 0o56701);
        let m = lrheight(c.read(0o4747), c.read(0o4743), c.read(0o61));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "LRHEIGHT IT={} -> A'={} Z'={} Q'={} IT'={} steps={}",
            o(it as usize), o(m.a as usize), o(m.z as usize), o(m.q as usize),
            o(m.itemp1_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LRHEIGHT Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LRHEIGHT A");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "LRHEIGHT Q (TC park)");
        assert_eq!(o(c.read(0o61) as usize), o(m.itemp1_st as usize), "LRHEIGHT ITEMP1 it={it:o}");
    }
}

#[test]
fn r61c_l02_diff() {
    // R61C+L02 @b23:0o2152 — CAF TRACKBIT / MASK STATE+1(0o75) / EXTEND /
    // BZF R65WAIT(0o2314); fall 0o2156 (TC INTPRET head pinned, NEVER run).
    let words = [0o034747u16, 0o070075, 0o000006, 0o012314];
    let mut chk = win(0o23, 0o2152, &words);
    pin(&mut chk, 0o2156, 0o006042); // R61C+L03 head (fall land, NEVER run)
    
    pin(&mut chk, 0o2314, 0o004635); // R65WAIT head: TC 0o4635 (BZF land, NEVER run)
    say("R61C+L02", &words);
    for st in [0o00000u16, 0o77777, 0o77757, 0o40020, 0o00020, 0o40400] {
        let mut c = win(0o23, 0o2152, &words);
        c.write(0o75, st); // STATE+1 poison
        c.write(REG_Q, 0o56701);
        let m = r61c_l02(c.read(0o4747), c.read(0o75));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R61C+L02 ST={} -> A'={} Z'={} Q'={} steps={}",
            o(st as usize), o(m.a as usize), o(m.z as usize),
            o(c.read(REG_Q) as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R61C+L02 Z st={st:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R61C+L02 A st={st:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "R61C+L02 Q (BZF no park)");
    }
}

#[test]
fn reset22_diff() {
    // RESET22 @b4:0o2254 — CS OCT700(b4:0o2374 LIVE) / MASK FLAGWRD0(0o74)
    // / TS FLAGWRD0 / TC CLRADMOD(0o6011). Live ARMED TS leg skips the TC:
    // Z = own+2 = 0o2260 (KILL2 head, NEVER run), 3 steps.
    let words = [0o042374u16, 0o070074, 0o054074, 0o006011];
    let mut chk = win(0o4, 0o2254, &words);
    pin(&mut chk, 0o2260, 0o000006); // KILL2 EXTEND head (armed-skip land)
    pin(&mut chk, 0o6011, 0o046021); // CLRADMOD head: CS 0o2021 (TC land, NEVER run)
    say("RESET22", &words);
    for f0 in [0o00000u16, 0o00020, 0o77777, 0o40000, 0o40020, 0o77757] {
        let mut c = win(0o4, 0o2254, &words);
        c.write(0o74, f0); // FLAGWRD0 poison
        c.write(REG_Q, 0o56701);
        let m = reset22(c.read(0o2374), c.read(0o74));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "RESET22 F0={} -> A'={} Z'={} Q'={} F0'={} steps={}",
            o(f0 as usize), o(m.a as usize), o(m.z as usize),
            o(if m.steps == 3 { 0o56701 } else { m.q as usize }), o(m.flagwrd0_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "RESET22 Z f0={f0:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RESET22 A f0={f0:o}");
        assert_eq!(o(c.read(0o74) as usize), o(m.flagwrd0_st as usize), "RESET22 FLAGWRD0 f0={f0:o}");
        if m.steps == 4 {
            assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "RESET22 Q (TC park)");
        } else {
            assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "RESET22 Q (TC skipped)");
        }
    }
}

#[test]
fn testvb_diff() {
    // TESTVB @b41:0o2041 superbank — CS VERBREG(0o1000) / TS VERBSAVE
    // (0o1040) / AD LOWVERB(b41:0o2034 LIVE) / EXTEND / BZMF VERBFAN
    // (0o2133); fall TESTNN head 0o2046 (EXTEND word, NEVER run).
    let words = [0o041000u16, 0o055040, 0o062034, 0o000006, 0o062133];
    let mut chk = win(0o41, 0o2041, &words);
    pin(&mut chk, 0o2046, 0o000006); // TESTNN EXTEND head (fall land own+1)
    pin(&mut chk, 0o2133, 0o042145); // VERBFAN head: CS 0o2145 (BZMF land, NEVER run)
    say("TESTVB", &words);
    for vr in [0o000000u16, 0o000037, 0o77777, 0o37777, 0o40000, 0o000100] {
        let mut c = win(0o41, 0o2041, &words);
        c.write(0o1000, vr); // VERBREG poison
        c.write(0o1040, 0o12345);
        let m = testvb(c.read(0o1000), c.read(0o2034), c.read(0o1040));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TESTVB VR={} -> A'={} Z'={} VS'={} steps={}",
            o(vr as usize), o(m.a as usize), o(m.z as usize),
            o(m.verbsave_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TESTVB Z vr={vr:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TESTVB A vr={vr:o}");
        assert_eq!(o(c.read(0o1040) as usize), o(m.verbsave_st as usize), "TESTVB VERBSAVE");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o0), "TESTVB Q untouched (BZMF no park)");
    }
}

#[test]
fn cagesub_diff() {
    // CAGESUB @b6:0o2735 — CS BITS6&15(b6:0o3003 LIVE) / EXTEND / WAND
    // CHAN12 / CAF BITS4&5(0o4763) / EXTEND / WOR CHAN12; fall CAGESUB1
    // head 0o2743 (pinned, NEVER run). WOR re-reads the WAND's write.
    let words = [0o043003u16, 0o000006, 0o003012, 0o034763, 0o000006, 0o005012];
    let mut chk = win(0o6, 0o2735, &words);
    pin(&mut chk, 0o2743, 0o041035); // CAGESUB1 head (fall land, NEVER run)
    say("CAGESUB", &words);
    for io in [0o0000u16, 0o77777, 0o40400, 0o12345, 0o00001, 0o70000] {
        let mut c = win(0o6, 0o2735, &words);
        c.write_io(0o12, io); // CHAN12 seed
        c.write(REG_Q, 0o56701);
        let m = cagesub(c.read(0o3003), c.read(0o4763), c.read_io(0o12));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CAGESUB IO={} -> A'={} Z'={} IO12'={} steps={}",
            o(io as usize), o(m.a as usize), o(m.z as usize),
            o(m.chan12 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CAGESUB Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CAGESUB A io={io:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.chan12 as usize), "CAGESUB CHAN12 io={io:o}");
    }
}

#[test]
fn vacdsp_diff() {
    // VACDSP @b10:0o2660 — CA BBANK(6 LIVE) / EXTEND / ROR SUPERBNK(io7)
    // / TS L / CAF MAKEGEN(b10:0o3540 LIVE) / TC SPVAC(0o5116).
    let words = [0o030006u16, 0o000006, 0o004007, 0o054001, 0o033540, 0o005116];
    let mut chk = win(0o10, 0o2660, &words);
    pin(&mut chk, 0o5116, 0o056002); // SPVAC head: TC Q word (TC land, NEVER run)
    println!("VACDSP io7 readback-before = {}", o(chk.read_io(0o7) as usize));
    say("VACDSP", &words);
    for io7 in [0o000u16, 0o40000, 0o123, 0o77777, 0o010] {
        let mut c = win(0o10, 0o2660, &words);
        c.write_io(0o7, io7); // SUPERBNK io seed
        c.write(REG_L, 0o56701);
        c.write(REG_Q, 0o56701);
        let m = vacdsp(c.read(0o6), c.read_io(0o7), c.read(0o3540));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "VACDSP IO7={} -> A'={} Z'={} Q'={} L'={} IO7'={} steps={}",
            o(io7 as usize), o(m.a as usize), o(m.z as usize), o(m.q as usize),
            o(m.l_st as usize), o(m.chan7 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "VACDSP Z");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "VACDSP A io7={io7:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "VACDSP Q (TC park own+1)");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l_st as usize), "VACDSP L (TS L oc-store) io7={io7:o}");
        // io ch7 = SUPERBNK register: the WOR writeback is NOT visible
        // through read_io (sw-40 opaque-window lesson) — not asserted.
    }
}

#[test]
fn flashv_diff() {
    // FLASHV? @b21:0o2030 — CA VFLSHBIT(0o4752) / MASK FLGWRD11(0o107) /
    // EXTEND / BZF 10,11(0o2037 internal, pinned); fall CA VLITE(0o4751)
    // / TS L / TC FLIP(0o4606): 7 steps, Q parks own+1 = 0o2037.
    let words = [0o034752u16, 0o070107, 0o000006, 0o012037, 0o034751, 0o054001, 0o004606];
    let mut chk = win(0o21, 0o2030, &words);
    pin(&mut chk, 0o2037, 0o030105); // 10,11 head (BZF land, NEVER run)
    pin(&mut chk, 0o4606, 0o031035); // FLIP head: CA 0o1035 (TC land, NEVER run)
    say("FLASHV?", &words);
    for f11 in [0o00000u16, 0o00020, 0o77777, 0o40020, 0o00026, 0o77757] {
        let mut c = win(0o21, 0o2030, &words);
        c.write(0o107, f11); // FLGWRD11 poison
        c.write(REG_L, 0o56701);
        c.write(REG_Q, 0o56701);
        let m = flashv(c.read(0o4752), c.read(0o107), c.read(0o4751), c.read(REG_Q), c.read(REG_L));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "FLASHV? F11={} -> A'={} Z'={} Q'={} L'={} steps={}",
            o(f11 as usize), o(m.a as usize), o(m.z as usize),
            o(m.q as usize), o(m.l_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "FLASHV? Z f11={f11:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "FLASHV? A f11={f11:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "FLASHV? Q f11={f11:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l_st as usize), "FLASHV? L f11={f11:o}");
    }
}

#[test]
fn norback_diff() {
    // NORBACK @b40:0o3105 superbank — CS A (RAW complement) / AD
    // BIT2(0o4752) / EXTEND / BZF +2(0o3112 = ENDSCAL1 head, pinned,
    // NEVER run); fall: TC 360-CDU raw-lands 0o2625, parks Q = 0o3112.
    let words = [0o040000u16, 0o064752, 0o000006, 0o013112, 0o002625];
    let mut chk = win(0o40, 0o3105, &words);
    pin(&mut chk, 0o3112, 0o004635); // BZF +2 land = ENDSCAL1 head (NEVER run)
    pin(&mut chk, 0o2625, 0o030154); // 360-CDU head: CA 0o3154 (TC land, NEVER run)
    say("NORBACK", &words);
    for a in [0o00000u16, 0o77777, 0o12345, 0o40400, 0o00024, 0o37777] {
        let mut c = win(0o40, 0o3105, &words);
        c.write(REG_A, a);
        c.write(REG_Q, 0o56701);
        let m = norback(c.read(REG_A), c.read(0o4752), c.read(REG_Q));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NORBACK A={} -> A'={} Z'={} Q'={} steps={}",
            o(a as usize), o(m.a as usize), o(m.z as usize), o(m.q as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NORBACK Z a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NORBACK A a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NORBACK Q a={a:o}");
    }
}
