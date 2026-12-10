//! sw-54 real-logic tier batch 23: eight self-contained LUMINARY131 roots
//! (PLUSFIRE b21, SETGLOCK b6, TNONTEST b6, CHKPRIO b10, VBRELDSP b40,
//! JOBWAKE3 b1, BEGDES b25, VERTDRFT b37), stepped step-by-step against the
//! ragc engine, differential vs the `agc-sw-support` ports. Landing words
//! pinned (NEVER executed). Every literal prints hex beside octal.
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
fn plusfire_diff() {
    // PLUSFIRE @b21:0o3722 — CA ONE(0o4753 LIVE) / TS OLDSENSE(0o1744) /
    // CS EDOT(0o1427) / LXCH A / CS DAPBOOLS(0o0111) / MASK DRIFTBIT / CCS A
    // / CA RATEDB1 / AD L / EXTEND / BZMF SPSSTART(0o3744) / TCF POSTHRST+3.
    let words = [0o034753u16, 0o055744, 0o041427, 0o022000, 0o040111, 0o074744, 0o010000, 0o034767, 0o060001, 0o000006, 0o063744, 0o013661];
    let mut chk = win(0o21, 0o3722, &words);
    pin(&mut chk, 0o3744, 0o031427); // SPSSTART head (BZMF land, NEVER run)
    pin(&mut chk, 0o3661, 0o011744); // POSTHRST+3 head (TCF land, NEVER run)
    say("PLUSFIRE", &words);
    let mut pv = win(0o21, 0o3722, &words);
    println!(
        "PLUSFIRE live ONE={} DRIFTBIT={} RATEDB1={}",
        o(pv.read(0o4753) as usize), o(pv.read(0o4744) as usize), o(pv.read(0o4767) as usize)
    );
    drop(pv);
    // (DAPBOOLS, EDOT, L seed) — L drives the BZMF raw take (sw-49: >=0x8000 TAKES)
    for (db, ed, ls) in [
        (0o00000u16, 0o00000u16, 0o00000u16), // DRIFTBIT clear -> CA path, fall TCF
        (0o000200u16, 0o00000u16, 0o00024u16), // skip-CA: AD L = -0 -> BZMF takes
        (0o00000u16, 0o00010u16, 0o00002u16), // AD L skew moves verdict
        (0o00000u16, 0o77777u16, 0o00000u16), // EDOT -0: cs -> +0, AD adds 0
    ] {
        let mut c = win(0o21, 0o3722, &words);
        c.write(0o1744, 0o00012); // OLDSENSE poison
        c.write(0o1427, ed);
        c.write(0o0111, db);
        c.write(REG_L, ls);
        let m = plusfire(c.read(0o4753), c.read(0o1427), c.read(0o0111), c.read(0o4744), c.read(0o4767), c.read(REG_L));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "PLUSFIRE db={db:o} ed={ed:o} L={ls:o} -> A'={} Z'={} L'={} st={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.l_st as usize), o(m.oldsense_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "PLUSFIRE Z db={db:o} ed={ed:o} L={ls:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "PLUSFIRE A db={db:o} ed={ed:o} L={ls:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l_st as usize), "PLUSFIRE L' db={db:o}");
        assert_eq!(o(c.read(0o1744) as usize), o(m.oldsense_st as usize), "PLUSFIRE OLDSENSE");
    }
}

#[test]
fn setglock_diff() {
    // SETGLOCK @b6:0o2465 — AD DSPTAB+11D(0o1035) / MASK BIT6 / EXTEND / BZF
    // GLOCKOK(0o5270 fixed) / MASK DSPTAB+11D / CCS A / TCF GLAMPTST /
    // CAF BIT6 / MASK IMODES30 / CCS A / TCF GLOCKOK.
    let words = [0o061035u16, 0o074746, 0o000006, 0o015270, 0o071035, 0o010000, 0o012507, 0o034746, 0o071277, 0o010000, 0o015270];
    let mut chk = win(0o6, 0o2465, &words);
    pin(&mut chk, 0o5270, 0o000006); // GLOCKOK land (fixed, NEVER run)
    pin(&mut chk, 0o2507, 0o002766); // GLAMPTST head (TCF land, NEVER run)
    pin(&mut chk, 0o2500, 0o041035); // GLINVERT head (skip-1 land, NEVER run)
    say("SETGLOCK", &words);
    let mut pv = win(0o6, 0o2465, &words);
    let b6 = pv.read(0o4746);
    println!("SETGLOCK live BIT6={}", o(b6 as usize));
    drop(pv);
    // (A in, DSPTAB+11D, IMODES30)
    for (ain, dsp, im) in [
        (0o00000u16, 0o00000u16, 0o00000u16), // a2 = 0 -> BZF taken
        (0o00040u16, 0o00000u16, b6),         // CCS5==0, CCS9>0 -> 0o5270
        (0o00040u16, 0o00000u16, 0o00000u16), // CCS5==0, CCS9==0 -> 0o2500
        (0o00040u16, 0o14040u16, b6),         // CCS5>0 -> TCF GLAMPTST, AD not stored
        (0o77777u16, 0o00041u16, 0o00000u16), // AD -0 carry, DSP cell NOT stored
    ] {
        let mut c = win(0o6, 0o2465, &words);
        c.write(0o1035, dsp);
        c.write(0o1277, im);
        c.write(REG_A, ain);
        let m = setglock(c.read(REG_A), c.read(0o1035), c.read(0o4746), c.read(0o1277));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SETGLOCK ain={ain:o} dsp={dsp:o} im={im:o} -> A'={} Z'={} steps={}",
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SETGLOCK Z ain={ain:o} dsp={dsp:o} im={im:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SETGLOCK A ain={ain:o} dsp={dsp:o} im={im:o}");
        assert_eq!(o(c.read(0o1035) as usize), o(dsp as usize), "SETGLOCK DSPTAB+11D unchanged ain={ain:o}");
    }
}

#[test]
fn tnontest_diff() {
    // TNONTEST @b6:0o2227 — CS IMODES30(0o1277) / MASK BIT7 / CCS A / TCF
    // C33TEST(0o2374) / CAF BIT8 / MASK IMODES30 / CCS A / TCF
    // PROCTNON(0o2242) / CAF BIT8 / ADS IMODES30 / TCF C33TEST.
    let words = [0o041277u16, 0o074745, 0o010000, 0o012374, 0o034744, 0o071277, 0o010000, 0o012242, 0o034744, 0o027277, 0o012374];
    let mut chk = win(0o6, 0o2227, &words);
    pin(&mut chk, 0o2374, 0o031300); // C33TEST head (TCF land, NEVER run)
    pin(&mut chk, 0o2242, 0o042777); // PROCTNON head (TCF land, NEVER run)
    say("TNONTEST", &words);
    let mut pv = win(0o6, 0o2227, &words);
    let (b7, b8) = (pv.read(0o4745), pv.read(0o4744));
    println!("TNONTEST live BIT7={} BIT8={}", o(b7 as usize), o(b8 as usize));
    drop(pv);
    for im in [0o00000u16, b7, b7 | b8, 0o40000 ^ b7, 0o14000] {
        let mut c = win(0o6, 0o2227, &words);
        c.write(0o1277, im); // IMODES30 poison
        let m = tnontest(c.read(0o1277), c.read(0o4745), c.read(0o4744));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TNONTEST IM={im:o} -> A'={} Z'={} st'={} ads={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.imodes_st as usize), m.ads_exec, m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TNONTEST Z im={im:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TNONTEST A im={im:o}");
        assert_eq!(o(c.read(0o1277) as usize), o(m.imodes_st as usize), "TNONTEST IMODES30 im={im:o}");
    }
}

#[test]
fn chkprio_diff() {
    // CHKPRIO @b10:0o2430 — CA FLAGWRD4(0o0100) / MASK OCT24100(b10 0o3255
    // LIVE) / CCS A / TCF MARSLEEP(0o3455) / CS FLAGWRD4 / MASK MKOVBIT /
    // INHINT / ADS FLAGWRD4 / TCF SETNORM(0o2535).
    let words = [0o030100u16, 0o073255, 0o010000, 0o013455, 0o040100, 0o074751, 0o000004, 0o026100, 0o012535];
    let mut chk = win(0o10, 0o2430, &words);
    pin(&mut chk, 0o3455, 0o030100); // MARSLEEP head (TCF land, NEVER run)
    pin(&mut chk, 0o2535, 0o034753); // SETNORM head (TCF land, NEVER run)
    say("CHKPRIO", &words);
    let mut pv = win(0o10, 0o2430, &words);
    println!("CHKPRIO live OCT24100={} MKOVBIT={}", o(pv.read(0o3255) as usize), o(pv.read(0o4751) as usize));
    drop(pv);
    for fw in [0o00000u16, 0o14000u16, 0o24100u16, 0o00001u16, 0o77777u16] {
        let mut c = win(0o10, 0o2430, &words);
        c.write(0o0100, fw); // FLAGWRD4 poison
        let m = chkprio(c.read(0o0100), c.read(0o3255), c.read(0o4751));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CHKPRIO FW={fw:o} -> A'={} Z'={} st'={} ads={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.flagwrd4_st as usize), m.ads_exec, m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CHKPRIO Z fw={fw:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CHKPRIO A fw={fw:o}");
        assert_eq!(o(c.read(0o0100) as usize), o(m.flagwrd4_st as usize), "CHKPRIO FLAGWRD4 fw={fw:o}");
    }
}

#[test]
fn vbreldsp_diff() {
    // VBRELDSP @b40:0o3524 — CS BIT3 / EXTEND / WAND DSALMOUT(ch 0o11) / CCS
    // 21/22REG(0o0115) / CAF BIT14 / MASK MONSAVE1(0o1020) / CCS A / TC
    // UNSUSPEN(0o3542).
    let words = [0o044751u16, 0o000006, 0o003011, 0o010115, 0o034736, 0o071020, 0o010000, 0o003542];
    let mut chk = win(0o40, 0o3524, &words);
    pin(&mut chk, 0o3542, 0o034755); // UNSUSPEN head (TC land, NEVER run)
    pin(&mut chk, 0o3534, 0o004457); // TSTLTS4 head (skip land, NEVER run)
    say("VBRELDSP", &words);
    let mut pv = win(0o40, 0o3524, &words);
    println!("VBRELDSP live BIT3={} BIT14={}", o(pv.read(0o4751) as usize), o(pv.read(0o4736) as usize));
    drop(pv);
    // (io ch11, 21/22REG, MONSAVE1)
    for (io11, r115, ms1) in [
        (0o00011u16, 0o00010u16, 0o00000u16), // CCS4 dec, EMB clear -> fall
        (0o00011u16, 0o00010u16, 0o00010u16), // EMB-ish set -> TC UNSUSPEN (probe EMB bit)
        (0o77777u16, 0o00000u16, 0o00000u16), // CCS4 zero -> skip CAF, fall
        (0o00011u16, 0o77777u16, 0o00000u16), // CCS4 -0 skip-2
        (0o00000u16, 0o00010u16, 0o00010u16), // WAND zero-A skew
    ] {
        let mut c = win(0o40, 0o3524, &words);
        c.write_io(0o11, io11);
        c.write(0o0115, r115);
        c.write(0o1020, ms1);
        c.write(REG_Q, 0o2525);
        let m = vbreldsp(c.read(0o4751), c.read_io(0o11), rd15(c.read(0o0115)), c.read(0o4736), c.read(0o1020), c.read(REG_Q));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "VBRELDSP io={io11:o} r115={r115:o} ms={ms1:o} -> A'={} Z'={} Q'={} ch'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), o(m.chan11 as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "VBRELDSP Z io={io11:o} r115={r115:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "VBRELDSP A io={io11:o} r115={r115:o}");
        assert_eq!(o(c.read_io(0o11) as usize), o(m.chan11 as usize), "VBRELDSP ch11 io={io11:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "VBRELDSP Q r115={r115:o} ms={ms1:o}");
    }
}

#[test]
fn jobwake3_diff() {
    // JOBWAKE3 @b1:0o3036 — CAF COREINC(0o3034 LIVE) / ADS LOCCTR(0o0064) /
    // CCS EXECTEM2(0o0062) / TCF JOBWAKE4(0o3030) / CS ONE / TS LOCCTR /
    // TCF ENDFIND(0o5160 fixed).
    let words = [0o033034u16, 0o026064, 0o010062, 0o013030, 0o044753, 0o054064, 0o015160];
    let mut chk = win(0o1, 0o3036, &words);
    pin(&mut chk, 0o3030, 0o054062); // JOBWAKE4 head (TCF land, NEVER run)
    pin(&mut chk, 0o3043, 0o054064); // -0 land (NEVER run)
    pin(&mut chk, 0o5160, 0o030061); // ENDFIND (fixed, NEVER run)
    say("JOBWAKE3", &words);
    let mut pv = win(0o1, 0o3036, &words);
    println!("JOBWAKE3 live COREINC={} ONE={}", o(pv.read(0o3034) as usize), o(pv.read(0o4753) as usize));
    drop(pv);
    for et in [0o00000u16, 0o00005u16, 0o77777u16, 0o00001u16] {
        let mut c = win(0o1, 0o3036, &words);
        c.write(0o0064, 0o00300); // LOCCTR poison
        c.write(0o0062, et); // EXECTEM2
        let m = jobwake3(c.read(0o3034), c.read(0o0064), rd15(c.read(0o0062)), c.read(0o4753));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "JOBWAKE3 ET={et:o} -> A'={} Z'={} loc'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.locctr_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "JOBWAKE3 Z et={et:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "JOBWAKE3 A et={et:o}");
        assert_eq!(o(c.read(0o0064) as usize), o(m.locctr_st as usize), "JOBWAKE3 LOCCTR et={et:o}");
    }
}

#[test]
fn begdes_diff() {
    // BEGDES @b25:0o2604 — CS RADMODES(0o0110) / MASK REMODBIT(0o4736) /
    // CCS A / TC STDESIG(0o2613) / TC REMODE(0o2202).
    let words = [0o040110u16, 0o074736, 0o010000, 0o002613, 0o002202];
    let mut chk = win(0o25, 0o2604, &words);
    pin(&mut chk, 0o2613, 0o034741); // STDESIG head (TC land, NEVER run)
    pin(&mut chk, 0o2202, 0o034740); // REMODE head (TC land, NEVER run)
    pin(&mut chk, 0o2611, 0o005221); // DESLOOP head (-0 land, NEVER run)
    say("BEGDES", &words);
    let mut pv = win(0o25, 0o2604, &words);
    println!("BEGDES live REMODBIT={}", o(pv.read(0o4736) as usize));
    drop(pv);
    for rm in [0o00000u16, 0o020000u16, 0o14000u16, 0o00001u16] {
        let mut c = win(0o25, 0o2604, &words);
        c.write(0o0110, rm); // RADMODES poison
        c.write(REG_Q, 0o2525);
        let m = begdes(c.read(0o0110), c.read(0o4736), c.read(REG_Q));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "BEGDES RM={rm:o} -> A'={} Z'={} Q'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.q as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "BEGDES Z rm={rm:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "BEGDES A rm={rm:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "BEGDES Q rm={rm:o}");
    }
}

#[test]
fn vertdrft_diff() {
    // VERTDRFT @b37:0o2231 — CA 3990DEC(0o2471 LIVE) / TS LENGTHOT(0o2412 ->
    // 0o1412 era) / INDEX POSITON(0o1416) / CS SOUTHDR-2(0o1417+idx) / TS
    // DRIFTT(0o1442) / CCS PIPINDEX(0o1415) / TCF PON4(0o2245).
    let words = [0o032471u16, 0o055412, 0o051416, 0o041417, 0o055442, 0o011415, 0o012245];
    let mut chk = win(0o37, 0o2231, &words);
    pin(&mut chk, 0o2245, 0o044747); // PON4 head (TCF land, NEVER run)
    pin(&mut chk, 0o2240, 0o044747); // PON2 head (skip land, NEVER run)
    pin(&mut chk, 0o2241, 0o027565); // -0 land (NEVER run)
    say("VERTDRFT", &words);
    let mut pv = win(0o37, 0o2231, &words);
    println!("VERTDRFT live 3990DEC={}", o(pv.read(0o2471) as usize));
    drop(pv);
    // (POSITON idx, SOUTHDR-2 cell seed, PIPINDEX)
    for (pos, sd, pip) in [
        (0o00000u16, 0o00024u16, 0o00000u16), // idx 0: fold dead, CCS 0 -> fall PON2
        (0o00002u16, 0o00017u16, 0o00001u16), // idx 2: reads 0o1421, CCS>0 -> PON4
        (0o00004u16, 0o00031u16, 0o00001u16), // idx 4: reads 0o1423
        (0o00002u16, 0o00017u16, 0o77777u16), // CCS -0 band
    ] {
        let mut c = win(0o37, 0o2231, &words);
        c.write(0o1416, pos); // POSITON
        for (cell, v) in [(0o1417usize, 0o00011u16), (0o1420, 0o00015), (0o1421, sd), (0o1422, 0o00026), (0o1423, 0o00031 ^ 0o00030)] {
            c.write(cell, v);
        }
        c.write(0o1442, 0o00777); // DRIFTT poison
        c.write(0o1412, 0o00666); // LENGTHOT poison
        c.write(0o1415, pip); // PIPINDEX
        let pre: Vec<(usize, u16)> = (0o1410usize..0o1430).map(|i| (i, c.read(i))).collect();
        let m = vertdrft(c.read(0o2471), c.read(0o1416), rd15(c.read(0o1415)), &|i| {
            pre.iter().find(|(k, _)| *k == i).map(|(_, v)| *v).unwrap_or(0)
        });
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "VERTDRFT pos={pos:o} pip={pip:o} -> A'={} Z'={} fold={} len'={} drift'={} steps={}",
            o(m.a as usize), o(m.z as usize), o(m.folded_cell), o(m.len_ot_st as usize), o(m.driftt_st as usize), m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "VERTDRFT Z pos={pos:o} pip={pip:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "VERTDRFT A pos={pos:o} pip={pip:o}");
        assert_eq!(o(c.read(0o1412) as usize), o(m.len_ot_st as usize), "VERTDRFT LENGTHOT");
        assert_eq!(o(c.read(0o1442) as usize), o(m.driftt_st as usize), "VERTDRFT DRIFTT");
    }
}

