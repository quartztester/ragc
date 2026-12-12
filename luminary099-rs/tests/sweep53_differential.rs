//! sw-53 real-logic tier batch 22: eight self-contained LUMINARY131 roots
//! (REJECT b7, R21LEM5 b24, LEGAL? b21, CAGETSTJ b7, DNPHASE1 b5, DNDUMP b5,
//! UPDATCHK b33, GOGOMARK b10), stepped step-by-step against the ragc engine,
//! differential vs the `agc-sw-support` ports. Landing words pinned (NEVER
//! executed). Every literal prints hex beside octal.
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
fn reject_diff() {
    // REJECT @b7:0o2471 — CS PRIO30(window 0o4355 LIVE) / MASK MARKSTAT
    // (0o1307) / AD BIT13(pool 0o4737 LIVE) / XCH MARKSTAT / MASK BIT13 /
    // CCS A / TCF REJECT2(0o2504) / CS XYMARK(k-field 0o1551). Legs: A=0 ->
    // skip TCF, CS XYMARK, fall 0o2501; A>0 -> TCF 0o2504.
    let words = [0o044355u16, 0o071307, 0o064737, 0o057307, 0o074737, 0o010000, 0o012504, 0o041551];
    let mut chk = win(0o7, 0o2471, &words);
    pin(&mut chk, 0o2504, 0o045015); // REJECT2 head (TCF land, NEVER run)
    pin(&mut chk, 0o2501, 0o071307); // RENEWMK head (fall land, NEVER run)
    say("REJECT", &words);
    for ms in [0o00000u16, 0o77777, 0o00010, 0o40010] {
        let mut c = win(0o7, 0o2471, &words);
        c.write(0o1307, ms); // MARKSTAT poison
        c.write(0o1551, 0o00357); // XYMARK (word-truth k-field cell)
        let m = reject(c.read(0o4355), c.read(0o1307), c.read(0o4737), c.read(0o1551));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "REJECT MS={} BIT13={} -> A'={} Z'={} st'={} steps={}",
            o(ms as usize), o(0o4737), o(m.a as usize), o(m.z as usize), o(m.markstat_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "REJECT Z ms={ms:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "REJECT A ms={ms:o}");
        assert_eq!(o(c.read(0o1307) as usize), o(m.markstat_st as usize), "REJECT MARKSTAT ms={ms:o}");
        let bit13 = c.read(0o4737);
        println!("REJECT live BIT13={} (skip-3 arm {})", o(bit13 as usize), if bit13 == 0xFFFF { "LIVE" } else { "dead" });
    }
}

#[test]
fn r21lem5_diff() {
    // R21LEM5 @b24:0o2706 — CAF BIT12(0o4740) / MASK RADMODES(0o0110) /
    // CCS A / TC R21LEM10(0o2726) / CAF BIT15(0o4735) / TS TANG(0o1106) /
    // CS HALF(0o4736) / TS TANG+1(0o1107).
    let words = [0o034740u16, 0o070110, 0o010000, 0o002726, 0o034735, 0o055106, 0o044736, 0o055107];
    let mut chk = win(0o24, 0o2706, &words);
    pin(&mut chk, 0o2726, 0o005504); // R21LEM10 head (TC land, NEVER run)
    pin(&mut chk, 0o2716, 0o005516); // R21LEM6 head (fall land, NEVER run)
    say("R21LEM5", &words);
    let mut pv = win(0o24, 0o2706, &words); // pool live values (fresh)
    let bit12 = pv.read(0o4740);
    println!("R21LEM5 live BIT12={} BIT15={} HALF={}", o(bit12 as usize), o(pv.read(0o4735) as usize), o(pv.read(0o4736) as usize));
    drop(pv);
    for rm in [0o00000u16, 0o77777, 0o00004, 0o40004] {
        let mut c = win(0o24, 0o2706, &words);
        c.write(0o0110, rm); // RADMODES poison
        c.write(REG_Q, 0o56701);
        let m = r21lem5(c.read(0o4740), c.read(0o0110), c.read(0o4735), c.read(0o4736));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R21LEM5 RM={} -> A'={} Z'={} Q'={} tang_exec={} steps={}",
            o(rm as usize), o(m.a as usize), o(m.z as usize), o(m.l_park as usize), m.tang_exec, m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R21LEM5 Z rm={rm:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R21LEM5 A rm={rm:o}");
        if m.tang_exec {
            assert_eq!(o(c.read(0o1106) as usize), o(m.tang_st as usize), "R21LEM5 TANG rm={rm:o}");
        }
        assert_eq!(o(c.read(0o1107) as usize), o(m.tang1_st as usize), "R21LEM5 TANG+1 rm={rm:o}");
        if m.steps == 4 {
            assert_eq!(o(c.read(REG_Q) as usize), o(m.l_park as usize), "R21LEM5 Q park rm={rm:o}");
        }
    }
}

#[test]
fn legalq_diff() {
    // LEGAL? @b21:0o2105 — CS MMNUMBER(0o0774) / AD MODREG(0o1010) / EXTEND
    // / BZF ABORTALM(0o2121) / CS FLAGWRD9(0o0105) / MASK LETABBIT(0o4743) /
    // CCS A / TCF ABORTALM / CA FLAGWRD7(0o0103) / MASK AVEGFBIT(0o4747) /
    // CCS A / TC Q.
    let words = [0o040774u16, 0o061010, 0o000006, 0o012121, 0o040105, 0o074743, 0o010000, 0o012121, 0o030103, 0o074747, 0o010000, 0o000002];
    let mut chk = win(0o21, 0o2105, &words);
    pin(&mut chk, 0o2121, 0o004364); // ABORTALM head (land, NEVER run)
    say("LEGAL?", &words);
    let mut pv = win(0o21, 0o2105, &words);
    println!("LEGAL? live LETABBIT={} AVEGFBIT={}", o(pv.read(0o4743) as usize), o(pv.read(0o4747) as usize));
    drop(pv);
    // (MMNUMBER, MODREG, FLAGWRD9, FLAGWRD7) per vector
    for (mm, md, f9, f7) in [
        (0o77777u16, 0o00000u16, 0o00000u16, 0o00000u16), // BZF +0 leg
        (0o00000u16, 0o00000u16, 0o77777u16, 0o00000u16), // BZF -0 leg
        (0o00000u16, 0o00002u16, 0o77777u16, 0o77777u16), // skip TCF, CCS2 dec -> TC Q
        (0o00000u16, 0o00002u16, 0o77777u16, 0o00000u16), // skip TCF, CCS2 zero -> 0o2121
        (0o00000u16, 0o00002u16, 0o00000u16, 0o77777u16), // CCS1 dec -> TCF ABORTALM
    ] {
        let mut c = win(0o21, 0o2105, &words);
        c.write(0o0774, mm);
        c.write(0o1010, md);
        c.write(0o0105, f9);
        c.write(0o0103, f7);
        c.write(REG_Q, 0o2525);
        let m = legalq(c.read(0o0774), c.read(0o1010), c.read(0o0105), c.read(0o4743), c.read(0o0103), c.read(0o4747), c.read(REG_Q));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "LEGAL? mm={mm:o} -> A'={} Z'={} Q'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LEGAL? Z v=({mm:o},{md:o},{f9:o},{f7:o})");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LEGAL? A v=({mm:o},{md:o},{f9:o},{f7:o})");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "LEGAL? Q v=({mm:o},{md:o},{f9:o},{f7:o})");
        if m.steps == 11 {
            // sw-111 re-pin: the tail `TC Q` targets cell 2 == RegQ ->
            // stock parks nothing (agc_engine.c:2628); seed 0o2525 stays.
            assert_eq!(o(c.read(REG_Q) as usize), o(0o2525), "LEGAL? Q inert v=({mm:o},{md:o},{f9:o},{f7:o})");
        } else {
            assert_eq!(o(c.read(REG_Q) as usize), o(0o2525), "LEGAL? Q untouched v=({mm:o},{md:o},{f9:o},{f7:o})");
        }
    }
}

#[test]
fn cagetstj_diff() {
    // CAGETSTJ @b7:0o3644 — CS IMODES30(0o1277) / MASK BIT6(0o4746) / CCS A
    // / TC Q / CS ZERO(0o4755) / TS IMUCADR(0o1301) / TCF MODEEXIT(0o2746).
    let words = [0o041277u16, 0o074746, 0o010000, 0o000002, 0o044755, 0o055301, 0o012746];
    let mut chk = win(0o7, 0o3644, &words);
    pin(&mut chk, 0o2746, 0o000003); // MODEEXIT head (TCF land, NEVER run)
    say("CAGETSTJ", &words);
    let mut pv = win(0o7, 0o3644, &words);
    println!("CAGETSTJ live BIT6={} ZERO={}", o(pv.read(0o4746) as usize), o(pv.read(0o4755) as usize));
    drop(pv);
    for im in [0o77777u16, 0o00000, 0o14077, 0o41777] {
        let mut c = win(0o7, 0o3644, &words);
        c.write(0o1277, im); // IMODES30 poison
        c.write(REG_Q, 0o2525);
        let m = cagetstj(c.read(0o1277), c.read(0o4746), c.read(0o4755), c.read(REG_Q));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CAGETSTJ IM={im:o} -> A'={} Z'={} Q'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CAGETSTJ Z im={im:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CAGETSTJ A im={im:o}");
        if m.steps == 4 {
            assert_eq!(o(c.read(REG_Q) as usize), o(0o02525), "CAGETSTJ Q inert im={im:o}");
        } else {
            assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "CAGETSTJ Q untouched im={im:o}");
        }
        if m.steps == 6 {
            assert_eq!(o(c.read(0o1301) as usize), o(m.imucadr_st as usize), "CAGETSTJ IMUCADR im={im:o}");
        }
    }
}

#[test]
fn dnphase1_diff() {
    // DNPHASE1 @b5:0o3522 — CA NEGONE(fixed 0o7752 LIVE) / TS SUBLIST(0o337)
    // / TS DNECADR(0o336) / CA LDNPHAS2(cell 0o3652) / TS DNTMGOTO(0o335) /
    // TCF NEWLIST(0o3543). Single path.
    let words = [0o037752u16, 0o054337, 0o054336, 0o033652, 0o054335, 0o013543];
    let mut chk = win(0o5, 0o3522, &words);
    pin(&mut chk, 0o3543, 0o050333); // NEWLIST head (TCF land, NEVER run)
    say("DNPHASE1", &words);
    for l2 in [0o000777u16, 0o77777] {
        let mut c = win(0o5, 0o3522, &words);
        c.write(0o3652, l2); // LDNPHAS2 cell (era RAM slot, word truth)
        c.write(0o0337, 0o00012); // seeds prove the stores
        c.write(0o0336, 0o00034);
        c.write(0o0335, 0o00056);
        c.write(REG_Q, 0o56701);
        println!("DNPHASE1 live NEGONE={}", o(c.read(0o7752) as usize));
        let m = dnphase1(c.read(0o7752), c.read(0o3652));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DNPHASE1 L2={l2:o} -> A'={} Z'={} steps={}",
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DNPHASE1 Z l2={l2:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DNPHASE1 A l2={l2:o}");
        assert_eq!(o(c.read(0o0337) as usize), o(m.sublst_st as usize), "DNPHASE1 SUBLIST");
        assert_eq!(o(c.read(0o0336) as usize), o(m.dnecadr_st as usize), "DNPHASE1 DNECADR");
        assert_eq!(o(c.read(0o0335) as usize), o(m.dntmgoto_st as usize), "DNPHASE1 DNTMGOTO");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "DNPHASE1 Q (TCF no park)");
    }
}

#[test]
fn dndump_diff() {
    // DNDUMP @b5:0o3734 — CA TWO(0o4752) / ADS DUMPLOC(0o336) / MASK LOW8
    // (0o4357 window) / CCS A / TCF DNDUMP2(0o3750) / CA DUMPLOC / MASK
    // BIT13(0o4737) / EXTEND / BZF DNDUMPI+2(0o3723) / TCF DNPHASE1(0o3522).
    let words = [0o034752u16, 0o026336, 0o074357, 0o010000, 0o013750, 0o030336, 0o074737, 0o000006, 0o013723, 0o013522];
    let mut chk = win(0o5, 0o3734, &words);
    pin(&mut chk, 0o3750, 0o030336); // DNDUMP2 head (TCF land, NEVER run)
    pin(&mut chk, 0o3723, 0o003764); // DNDUMPI+2 (BZF land, NEVER run)
    pin(&mut chk, 0o3522, 0o037752); // DNPHASE1 head (BZF-fall land, NEVER run)
    say("DNDUMP", &words);
    let mut pv = win(0o5, 0o3734, &words);
    println!(
        "DNDUMP live TWO={} LOW8={} BIT13={}",
        o(pv.read(0o4752) as usize), o(pv.read(0o4357) as usize), o(pv.read(0o4737) as usize)
    );
    drop(pv);
    for dl in [0o00000u16, 0o00376, 0o07776, 0o00022, 0o77777] {
        let mut c = win(0o5, 0o3734, &words);
        c.write(0o0336, dl); // DUMPLOC poison
        c.write(REG_Q, 0o56701);
        let m = dndump(c.read(0o4752), c.read(0o0336), c.read(0o4357), c.read(0o4737));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DNDUMP DL={dl:o} -> A'={} Z'={} st'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.dumploc_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DNDUMP Z dl={dl:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DNDUMP A dl={dl:o}");
        assert_eq!(o(c.read(0o0336) as usize), o(m.dumploc_st as usize), "DNDUMP DUMPLOC dl={dl:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(0o56701), "DNDUMP Q");
    }
}

#[test]
fn updatchk_diff() {
    // UPDATCHK @b33:0o3115 — CAF NOLRRBIT(0o4742) / MASK FLGWRD11(0o0107) /
    // CCS A / TCF CONTSERV(0o2545) / CAF RNGEDBIT(0o4750) / MASK FLGWRD11 /
    // EXTEND / BZF VMEASCHK(0o3250); fall 0o3125 POSUPDAT head.
    let words = [0o034742u16, 0o070107, 0o010000, 0o012545, 0o034750, 0o070107, 0o000006, 0o013250];
    let mut chk = win(0o33, 0o3115, &words);
    pin(&mut chk, 0o2545, 0o000004); // CONTSERV head (TCF land, NEVER run)
    pin(&mut chk, 0o3250, 0o003512); // VMEASCHK head (BZF land, NEVER run)
    pin(&mut chk, 0o3125, 0o030120); // POSUPDAT head (fall land, NEVER run)
    say("UPDATCHK", &words);
    let mut pv = win(0o33, 0o3115, &words);
    println!(
        "UPDATCHK live NOLRRBIT={} RNGEDBIT={}",
        o(pv.read(0o4742) as usize), o(pv.read(0o4750) as usize)
    );
    drop(pv);
    for f11 in [0o00000u16, 0o77777, 0o40000, 0o00001, 0o00010, 0o77776] {
        let mut c = win(0o33, 0o3115, &words);
        c.write(0o0107, f11); // FLGWRD11 poison
        let m = updatchk(c.read(0o4742), c.read(0o0107), c.read(0o4750));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "UPDATCHK F11={f11:o} -> A'={} Z'={} steps={}",
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "UPDATCHK Z f11={f11:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "UPDATCHK A f11={f11:o}");
    }
}

#[test]
fn gogomark_diff() {
    // GOGOMARK @b10:0o2406 — CS MARKFLAG(0o1070) / MASK BIT5(0o4747) / CCS A
    // / TCF MARKCOP(0o2414) / CS MARKNV(0o0370) / TS MARKNV(0o0370).
    let words = [0o041070u16, 0o074747, 0o010000, 0o012414, 0o040370, 0o054370];
    let mut chk = win(0o10, 0o2406, &words);
    pin(&mut chk, 0o2414, 0o034753); // MARKCOP head (both-leg land, NEVER run)
    say("GOGOMARK", &words);
    let mut pv = win(0o10, 0o2406, &words);
    println!("GOGOMARK live BIT5={}", o(pv.read(0o4747) as usize));
    drop(pv);
    for mf in [0o77777u16, 0o00000, 0o14777, 0o40000] {
        let mut c = win(0o10, 0o2406, &words);
        c.write(0o1070, mf); // MARKFLAG poison
        c.write(0o0370, 0o00777); // MARKNV poison
        c.write(REG_Q, 0o56701);
        let m = gogomark(c.read(0o1070), c.read(0o4747), c.read(0o0370));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GOGOMARK MF={mf:o} -> A'={} Z'={} st'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.marknv_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOGOMARK Z mf={mf:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOGOMARK A mf={mf:o}");
        if m.steps == 5 {
            assert_eq!(o(c.read(0o0370) as usize), o(m.marknv_st as usize), "GOGOMARK MARKNV mf={mf:o}");
        } else {
            assert_eq!(o(c.read(0o0370) as usize), o(0o00777), "GOGOMARK MARKNV untouched mf={mf:o}");
        }
    }
}
