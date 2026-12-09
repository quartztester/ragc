//! sw-46 real-logic tier batch 17: eight self-contained LUMINARY131 roots
//! (R77IN b25, R12 b33, DVMON b33, SURFSTOR b7, HLIGHT b25, PROCKEY1 b40
//! superbank, VALMIS b37, JOBWAKE2 b1), stepped step-by-step against the
//! ragc engine, differential vs the `agc-sw-support` ports. Landing words
//! pinned (NEVER executed). b40 runs via the superbank window (channel-7
//! bit 0o100 UNSHIFTED + fbank index bank-0o10). Every literal prints hex
//! beside octal.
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
fn r77in_diff() {
    // R77IN @b25:0o2050 — CS RTSTLOC(0o1776) / AD RTSTMAX(0o1774) / EXT /
    // BZF +3(word 0o012056, exb nibble) / CA RTSTLOC / AD TWO(0o4752 win)
    // / TS RTSTLOC / TCF ENDOFJOB(0o5155 raw-land); arm-TCF-skip lands
    // 0o2060. BZF leg raw-lands 0o2056 (own TS word, inside root).
    let words = [0o041776u16, 0o061774, 0o000006, 0o012056, 0o031776, 0o064752, 0o055776, 0o015155];
    let mut chk = win(0o25, 0o2050, &words);
    pin(&mut chk, 0o2060, 0o034753); // VARADAR head (landing, never executed)
    say("R77IN", &words);
    for (loc, max) in [
        (0o000000u16, 0o000000u16), // CS -0 + 0 = -0: BZF leg
        (0o77777, 0),               // CS +0 = +0: BZF leg
        (0, 1),                     // wraps +1: CA/AD leg
        (0o37777, 0),               // CA + TWO arms the TS clamp: TCF skipped
        (0o77776, 0o00002),         // CA 0xFFFE + 2 wraps +1
    ] {
        let mut c = win(0o25, 0o2050, &words);
        c.write(0o1776, loc); // RTSTLOC
        c.write(0o1774, max); // RTSTMAX
        let m = r77in(c.read(0o1776), c.read(0o1774), c.read(0o4752));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R77IN LOC={} MAX={} -> A'={} Z'={} loc'={} steps={}",
            o(loc as usize),
            o(max as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.rtstloc_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R77IN Z loc={loc:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R77IN A loc={loc:o}");
        assert_eq!(o(c.read(0o1776) as usize), o(m.rtstloc_st as usize), "R77IN RTSTLOC loc={loc:o}");
    }
}

#[test]
fn r12_diff() {
    // R12 @b33:0o2506 — CS FLGWRD11(0o0107) / MASK NOLRRBIT(0o4742 win) /
    // EXT / BZF CONTSERV(0o2545) / CS FLGWRD11 / MASK NO511BIT(0o4751 win)
    // / EXT / BZF UPDATCHK(0o3115); fall HITEST 0o2516.
    let words = [0o040107u16, 0o074742, 0o000006, 0o012545, 0o040107, 0o074751, 0o000006, 0o013115];
    let mut chk = win(0o33, 0o2506, &words);
    pin(&mut chk, 0o2516, 0o040107); // HITEST head (landing, never executed)
    say("R12", &words);
    // Compute one seed that zeroes the NOLRR mask but not NO511: cell word
    // w with !rd15(w) & NOLRR == 0 && !rd15(w) & NO511 != 0.
    let nolrr = cpu().read(0o4742) as u16;
    let no511 = cpu().read(0o4751) as u16;
    let pick: u16 = 0o40000 | (!(no511 & !nolrr) & 0x3FFF);
    for f in [0o77777u16, 0o000000, 0o77776, pick] {
        let mut c = win(0o33, 0o2506, &words);
        c.write(0o0107, f); // FLGWRD11
        let m = r12(c.read(0o0107), c.read(0o4742), c.read(0o4751));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R12 FLGWRD11={} -> A'={} Z'={} steps={}",
            o(f as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R12 Z f={f:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R12 A f={f:o}");
    }
}

#[test]
fn dvmon_diff() {
    // DVMON @b33:0o2314 — CS DVTHRUSH(0o1250) / AD ABDELV(0o1245) / EXT /
    // BZMF LOTHRUST(0o2352) / CS FLAGWRD2(0o0076) / MASK STEERBIT(0o4741
    // win) / ADS FLAGWRD2; fall DVCNTSET 0o2323.
    let words = [0o041250u16, 0o061245, 0o000006, 0o062352, 0o040076, 0o074741, 0o026076];
    let mut chk = win(0o33, 0o2314, &words);
    pin(&mut chk, 0o2323, 0o034753); // DVCNTSET head (landing, never executed)
    say("DVMON", &words);
    for (dv, abd, fw2) in [
        (0o000000u16, 0o000000u16, 0o000000u16), // -0 + 0: BZMF leg
        (0o77777, 0, 0o12345),                   // +0: BZMF leg
        (0o77776, 0o00001, 0o000000),            // wraps +2: fall leg
        (0, 1, 0o12345),                         // wraps +1: fall leg
    ] {
        let mut c = win(0o33, 0o2314, &words);
        c.write(0o1250, dv); // DVTHRUSH
        c.write(0o1245, abd); // ABDELV
        c.write(0o0076, fw2); // FLAGWRD2
        let m = dvmon(c.read(0o1250), c.read(0o1245), c.read(0o0076), c.read(0o4741));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DVMON DV={} ABD={} FW2={} -> A'={} Z'={} fw2'={} steps={}",
            o(dv as usize),
            o(abd as usize),
            o(fw2 as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.flagwrd2_st.map(|s| o(s as usize)).unwrap_or("-".into()),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DVMON Z dv={dv:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DVMON A dv={dv:o}");
        if let Some(st) = m.flagwrd2_st {
            assert_eq!(o(c.read(0o0076) as usize), o(st as usize), "DVMON FLAGWRD2 dv={dv:o}");
        }
    }
}

#[test]
fn surfstor_diff() {
    // SURFSTOR @b7:0o2520 — CAF ZERO(0o4755 win) / TS RUPTREG1(0o0070) /
    // CS MARKSTAT(0o1307) / MASK PRIO3(0o5015 win) / ADS MARKSTAT; fall
    // VACSTOR 0o2525.
    let words = [0o034755u16, 0o054070, 0o041307, 0o075015, 0o027307];
    let mut chk = win(0o7, 0o2520, &words);
    pin(&mut chk, 0o2525, 0o035004); // VACSTOR head (landing, never executed)
    say("SURFSTOR", &words);
    for mk in [0o000000u16, 0o77777, 0o0007, 0o5007] {
        let mut c = win(0o7, 0o2520, &words);
        c.write(0o1307, mk); // MARKSTAT
        c.write(0o0070, 0o12345); // RUPTREG1 poison (chain overwrites)
        let m = surfstor(c.read(0o4755), c.read(0o1307), c.read(0o5015));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SURFSTOR MK={} -> A'={} Z'={} r1'={} mk'={}",
            o(mk as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.ruptreg1_st as usize),
            o(m.markstat_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SURFSTOR Z mk={mk:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SURFSTOR A mk={mk:o}");
        assert_eq!(o(c.read(0o0070) as usize), o(m.ruptreg1_st as usize), "SURFSTOR RUPTREG1 mk={mk:o}");
        assert_eq!(o(c.read(0o1307) as usize), o(m.markstat_st as usize), "SURFSTOR MARKSTAT mk={mk:o}");
    }
}

#[test]
fn hlight_diff() {
    // HLIGHT @b25:0o3620 — TS ITEMP5(0o0065) / CA HLITE(0o4747 win) / TS
    // L / CA LRALTBIT(0o4747 win); fall BOTHLITS 0o3624.
    let words = [0o054065u16, 0o034747, 0o054001, 0o034747];
    let mut chk = win(0o25, 0o3620, &words);
    pin(&mut chk, 0o3624, 0o070110); // BOTHLITS head (landing, never executed)
    say("HLIGHT", &words);
    for a in [0o12345u16, 0o40000, 0o100000, 0o177777, 0] {
        let mut c = win(0o25, 0o3620, &words);
        c.write(REG_A, a);
        c.write(0o0065, 0o77777); // ITEMP5 poison (chain overwrites)
        let m = hlight(a, c.read(0o4747));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "HLIGHT A={} -> A'={} L'={} Z'={} i5'={} steps={}",
            o(a as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.itemp5_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "HLIGHT Z a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "HLIGHT A a={a:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "HLIGHT L a={a:o}");
        assert_eq!(o(c.read(0o0065) as usize), o(m.itemp5_st as usize), "HLIGHT ITEMP5 a={a:o}");
    }
}

#[test]
fn prockey1_diff() {
    // PROCKEY1 @b40:0o3514 (superbank) — CAF ZERO(0o4755 win) / TS
    // REQRET(0o1012) / CS VD1(0o4360 fixed win) / TS DSPCOUNT(0o0776) /
    // TC VBPROC(0o3476, Q parks 0o3521).
    let words = [0o034755u16, 0o055012, 0o044360, 0o054776, 0o003476];
    let chk = win(0o40, 0o3514, &words);
    say("PROCKEY1", &words);
    let mut c = chk;
    c.write(0o1012, 0o12345); // REQRET poison
    c.write(0o0776, 0o54321); // DSPCOUNT poison
    let m = prockey1(c.read(0o4755), c.read(0o4360));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "PROCKEY1 -> A'={} Z'={} Q'={} req'={} dsp'={}",
        o(m.a as usize),
        o(m.z as usize),
        o(m.q as usize),
        o(m.reqret_st as usize),
        o(m.dspcount_st as usize)
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PROCKEY1 Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PROCKEY1 A");
    assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "PROCKEY1 Q");
    assert_eq!(o(c.read(0o1012) as usize), o(m.reqret_st as usize), "PROCKEY1 REQRET");
    assert_eq!(o(c.read(0o0776) as usize), o(m.dspcount_st as usize), "PROCKEY1 DSPCOUNT");
}

#[test]
fn valmis_diff() {
    // VALMIS @b37:0o2263 — CA DRIFTO(word k 0o1502) / TS DSPTEM2+1(0o1050)
    // / CA ZERO(0o4755 win) / TS DSPTEM2(0o1047) / TC SHOW(0o2457, Q
    // parks 0o2270).
    let words = [0o031502u16, 0o055050, 0o034755, 0o055047, 0o002457];
    say("VALMIS", &words);
    for dr in [0o000000u16, 0o77777, 0o12345] {
        let mut c = win(0o37, 0o2263, &words);
        c.write(0o1502, dr); // DRIFTO
        c.write(0o1050, 0o77777); // DSPTEM2+1 poison
        c.write(0o1047, 0o77777); // DSPTEM2 poison
        let m = valmis(c.read(0o1502), c.read(0o4755));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "VALMIS DRIFTO={} -> A'={} Z'={} Q'={} d1'={} d0'={}",
            o(dr as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.q as usize),
            o(m.dsptem2_1_st as usize),
            o(m.dsptem2_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "VALMIS Z dr={dr:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "VALMIS A dr={dr:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "VALMIS Q dr={dr:o}");
        assert_eq!(o(c.read(0o1050) as usize), o(m.dsptem2_1_st as usize), "VALMIS DSPTEM2+1 dr={dr:o}");
        assert_eq!(o(c.read(0o1047) as usize), o(m.dsptem2_st as usize), "VALMIS DSPTEM2 dr={dr:o}");
    }
}

#[test]
fn jobwake2_diff() {
    // JOBWAKE2 @b1:0o3024 — TS EXECTEM1(0o0061) / CAF ZERO(0o4755 win) /
    // TS LOCCTR(0o0064) / CAF NO.CORES(0o2635 window); fall JOBWAKE4
    // 0o3030. Armed TS skips the CAF: LOCCTR stores the CLAMPED A, 3
    // steps (sw-45). SHARED VERBATIM with Comanche055 EXECUTIVE.agc.
    let words = [0o054061u16, 0o034755, 0o054064, 0o032635];
    let mut chk = win(0o1, 0o3024, &words);
    pin(&mut chk, 0o3030, 0o054062); // JOBWAKE4 head (landing, never executed)
    say("JOBWAKE2", &words);
    for a in [0o12345u16, 0o40000, 0o100000, 0o177777, 0] {
        let mut c = win(0o1, 0o3024, &words);
        c.write(REG_A, a);
        c.write(0o0061, 0o77777); // EXECTEM1 poison
        c.write(0o0064, 0o77777); // LOCCTR poison
        let m = jobwake2(a, c.read(0o4755), c.read(0o2635));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "JOBWAKE2 A={} -> A'={} Z'={} e1'={} loc'={} steps={}",
            o(a as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.exectem1_st as usize),
            o(m.locctr_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "JOBWAKE2 Z a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "JOBWAKE2 A a={a:o}");
        assert_eq!(o(c.read(0o0061) as usize), o(m.exectem1_st as usize), "JOBWAKE2 EXECTEM1 a={a:o}");
        assert_eq!(o(c.read(0o0064) as usize), o(m.locctr_st as usize), "JOBWAKE2 LOCCTR a={a:o}");
    }
}
