//! sw-45 real-logic tier batch 16: seven self-contained LUMINARY131 roots
//! (R59E b15, REMARK b7, DODAT b7, TURNOFFQ b16, WHATOUT b31, UPDATVB b41,
//! 0EBANK b43), stepped step-by-step against the ragc engine, differential
//! vs the `agc-sw-support` ports. Landing words pinned (NEVER executed).
//! b41/b43 roots run via the superbank window (channel-7 bit 0o100
//! UNSHIFTED + fbank index bank-0o10). Every literal prints hex beside
//! octal.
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
fn r59e_diff() {
    // R59E @b15:0o2445 — CAF SEVEN(0o4757 win) / MASK POSCODE(0o1241) /
    // EXT / MP BIT7(0o4745 win) / CS HIGH9(0o7747 fixed win) / MASK
    // AOTCODE(0o0734) / AD L / TS AOTCODE(11-bit 0o4734 -> 0o0734);
    // fall R59OUT 0o2455.
    let words = [0o034757u16, 0o071241, 0o000006, 0o074745, 0o047747, 0o070734, 0o060001, 0o054734];
    let mut chk = win(0o15, 0o2445, &words);
    pin(&mut chk, 0o2455, 0o004616); // R59OUT head (landing, never executed)
    say("R59E", &words);
    for (pos, aot) in [
        (0o000000u16, 0o000000u16), // POSCODE 0: L 0, AOTCODE 0
        (0o177777, 0o77777),        // all-ones: MASK identity legs
        (0o000007, 0o77400),        // detent-style seeds
        (0o000160, 0o77160),        // bit7-9 style field
    ] {
        let mut c = win(0o15, 0o2445, &words);
        c.write(0o1241, pos);
        c.write(0o0734, aot);
        let m = r59e(c.read(0o4757), c.read(0o1241), c.read(0o4745), c.read(0o7747), c.read(0o0734));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "R59E POS={} AOT={} -> A'={} L'={} Z'={} aot'={}",
            o(pos as usize),
            o(aot as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.aotcode_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "R59E Z pos={pos:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "R59E A pos={pos:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "R59E L pos={pos:o}");
        assert_eq!(o(c.read(0o0734) as usize), o(m.aotcode_st as usize), "R59E AOTCODE pos={pos:o}");
    }
}

#[test]
fn remark_diff() {
    // REMARK @b7:0o2576 — CAF PRIO3(0o5015 fixed win=0o3000) / MASK
    // MARKSTAT(0o1307) / EXT / MP BIT6(0o4746 win=0o40) / TS
    // MKDEX(0o1552); fall SURFJOB 0o2603.
    let words = [0o035015u16, 0o071307, 0o000006, 0o074746, 0o055552];
    let mut chk = win(0o7, 0o2576, &words);
    pin(&mut chk, 0o2603, 0o035025); // SURFJOB head (landing, never executed)
    say("REMARK", &words);
    for mk in [0o000000u16, 0o177777, 0o5000, 0o77777] {
        let mut c = win(0o7, 0o2576, &words);
        c.write(0o1307, mk);
        c.write(0o1552, 0o12345); // MKDEX poison (chain overwrites)
        let m = remark(c.read(0o5015), c.read(0o1307), c.read(0o4746));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "REMARK MKSTAT={} -> A'={} L'={} Z'={} mkdex'={}",
            o(mk as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.mkdex_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "REMARK Z mk={mk:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "REMARK A mk={mk:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "REMARK L mk={mk:o}");
        assert_eq!(o(c.read(0o1552) as usize), o(m.mkdex_st as usize), "REMARK MKDEX mk={mk:o}");
    }
}

#[test]
fn dodat_diff() {
    // DODAT @b7:0o2074 — CAF HIGH9(0o7747 fixed win) / MASK
    // AOTCODE(0o0734) / EXT / MP BIT9(0o4743 win) / TS XYMARK(0o1551) /
    // EXT / BZMF GETDAT(0o2063) / AD NEG7(0o5650 fixed win) / EXT /
    // BZF CODE7(0o2107, exb nibble) / TCF CODE1TO6(0o2123).
    let words = [
        0o037747u16, 0o070734, 0o000006, 0o074743, 0o055551, 0o000006, 0o062063, 0o065650,
        0o000006, 0o012107, 0o012123,
    ];
    let mut chk = win(0o7, 0o2074, &words);
    pin(&mut chk, 0o2063, 0o041307); // GETDAT head (landing, never executed)
    pin(&mut chk, 0o2107, 0o032331); // CODE7 head (landing, never executed)
    pin(&mut chk, 0o2123, 0o051551); // CODE1TO6 head (landing, never executed)
    say("DODAT", &words);
    for aot in [0o000000u16, 0o001600, 0o000700, 0o007400, 0o77777] {
        let mut c = win(0o7, 0o2074, &words);
        c.write(0o0734, aot);
        c.write(0o1551, 0o12345); // XYMARK poison (chain overwrites)
        let m = dodat(c.read(0o7747), c.read(0o0734), c.read(0o4743), c.read(0o5650));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DODAT AOT={} -> A'={} Z'={} xy'={} steps={}",
            o(aot as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.xymark_st as usize),
            m.steps
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DODAT Z aot={aot:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DODAT A aot={aot:o}");
        assert_eq!(o(c.read(0o1551) as usize), o(m.xymark_st as usize), "DODAT XYMARK aot={aot:o}");
    }
}

#[test]
fn turnoffq_diff() {
    // TURNOFFQ @b16:0o2714 — TS NEGUQ(0o1501) / TS QACCDOT(0o1510) /
    // CS QGIMBITS(0o5007 fixed win) / EXT / WAND CHAN12 / CAF
    // NEGMAX(0o4735 win) / TS QGIMTIMR(0o1631) / TCF CHKRTIMR(0o2672)
    let words = [0o055501u16, 0o055510, 0o045007, 0o000006, 0o003012, 0o034735, 0o055631, 0o012672];
    let mut chk = win(0o16, 0o2714, &words);
    pin(&mut chk, 0o2672, 0o011633); // CHKRTIMR head (landing, never executed)
    say("TURNOFFQ", &words);
    for (a, io12, qacc) in [
        (0o12345u16, 0o1234u16, 0o1u16), // no clamp: both TS stores
        (0o40000, 0o7777, 0o5555),       // clamp 01 band -> second TS skipped
        (0o100000, 0, 0o2222),           // clamp 10 band, io12=0
        (0o177777, 0o17, 0),             // dead band (0xC000)
        (0, 0o40, 0o700),
    ] {
        let mut c = win(0o16, 0o2714, &words);
        c.write(REG_A, a);
        c.write(0o1510, qacc);
        c.write(0o1631, 0o56711); // QGIMTIMR poison
        c.write_io(0o12, io12);
        let qgimb_word = c.read(0o5007);
        let negmax = c.read(0o4735);
        let m = turnoffq(a, qgimb_word, io12, negmax, qacc);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "TURNOFFQ A={} QGIMBITS={} IO12={} QACCseed={} NEGMAX={} -> NEGUQ={} QACCDOT={} A'={} IO12'={} QGIMTIMR={} Z'={} steps={}",
            o(a as usize),
            o(qgimb_word as usize),
            o(io12 as usize),
            o(qacc as usize),
            o(negmax as usize),
            o(m.neguq as usize),
            o(m.qaccdot as usize),
            o(m.a as usize),
            o(m.chan12 as usize),
            o(m.qgimtimr as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(0o1501) as usize), o(m.neguq as usize), "TURNOFFQ NEGUQ a={a:o}");
        assert_eq!(o(c.read(0o1510) as usize), o(m.qaccdot as usize), "TURNOFFQ QACCDOT a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TURNOFFQ A a={a:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.chan12 as usize), "TURNOFFQ IO12 a={a:o}");
        assert_eq!(o(c.read(0o1631) as usize), o(m.qgimtimr as usize), "TURNOFFQ QGIMTIMR a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "TURNOFFQ Z a={a:o}");
    }
}

#[test]
fn whatout_diff() {
    // WHATOUT @b31:0o2330 — TS PIFPSET(0o1606) / CS ZERO(0o4755 win) /
    // TS FCOLD(0o1620) / TS PIF(0o1612) / EXT / QXCH RTNHOLD(11-bit ->
    // 0o1607) / TCF DOIT(0o2251)
    let words = [0o055606u16, 0o044755, 0o055620, 0o055612, 0o000006, 0o023607, 0o012251];
    let mut chk = win(0o31, 0o2330, &words);
    pin(&mut chk, 0o2251, 0o031612); // DOIT head (landing, never executed)
    say("WHATOUT", &words);
    for (a, q, rth) in [
        (0o12345u16, 0o12345u16, 0o000001u16), // no clamp: CS ZERO leg
        (0o40000, 0o177776, 0o12345),          // clamp -> CS skipped
        (0o100000, 0, 0o77777),                // clamp 10 band
        (0o177777, 0o40000, 0),                // dead band
        (0, 0o77777, 0o54321),
    ] {
        let mut c = win(0o31, 0o2330, &words);
        c.write(REG_A, a);
        c.write(REG_Q, q);
        c.write(0o1607, rth); // RTNHOLD
        c.write(0o1620, 0o77777); // FCOLD poison (chain overwrites unless skipped)
        c.write(0o1612, 0o77777); // PIF poison
        let m = whatout(a, c.read(0o4755), q, rth);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "WHATOUT A={} Q={} RTNHOLDseed={} -> PIFPSET={} FCOLD={} PIF={} RTNHOLD'={} Q'={} A'={} Z'={} steps={}",
            o(a as usize),
            o(q as usize),
            o(rth as usize),
            o(m.pifpset as usize),
            o(m.fcold as usize),
            o(m.pif as usize),
            o(m.rtnhold as usize),
            o(m.q as usize),
            o(m.a as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(o(c.read(0o1606) as usize), o(m.pifpset as usize), "WHATOUT PIFPSET a={a:o}");
        assert_eq!(o(c.read(0o1620) as usize), o(m.fcold as usize), "WHATOUT FCOLD a={a:o}");
        assert_eq!(o(c.read(0o1612) as usize), o(m.pif as usize), "WHATOUT PIF a={a:o}");
        assert_eq!(o(c.read(0o1607) as usize), o(m.rtnhold as usize), "WHATOUT RTNHOLD a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "WHATOUT Q a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "WHATOUT A a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "WHATOUT Z a={a:o}");
    }
}

#[test]
fn updatvb_diff() {
    // UPDATVB @b41:0o2342 — XCH Q / TS UPDATRET(11-bit 0o4117 -> 0o0117)
    // / CAF VD1(0o4360 fixed win) / TS DSPCOUNT(0o0776) / CA
    // VERBREG(0o1000); fall UPDAT1 0o2347.
    let words = [0o056002u16, 0o054117, 0o034360, 0o054776, 0o031000];
    let mut chk = win(0o41, 0o2342, &words);
    pin(&mut chk, 0o2347, 0o004635); // UPDAT1 head (landing, never executed)
    say("UPDATVB", &words);
    for (a, q, vb) in [
        (0o12345u16, 0o54321u16, 0o000023u16), // plain swap
        (0o40000, 0o177776, 0o177777),         // clamp-arm seeds ride the s15 ports
        (0, 0, 0),
        (0o177777, 0o40000, 0o12345),
    ] {
        let mut c = win(0o41, 0o2342, &words);
        c.write(REG_A, a);
        c.write(REG_Q, q);
        c.write(0o1000, vb); // VERBREG
        c.write(0o0117, 0o12345); // UPDATRET poison
        c.write(0o0776, 0o54321); // DSPCOUNT poison
        let m = updatvb(a, q, c.read(0o4360), c.read(0o1000));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "UPDATVB A={} Q={} VERBREG={} -> A'={} Q'={} Z'={} updatret'={} dspcount'={}",
            o(a as usize),
            o(q as usize),
            o(vb as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            o(m.updatret_st as usize),
            o(m.dspcount_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "UPDATVB Z a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "UPDATVB A a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "UPDATVB Q a={a:o}");
        assert_eq!(o(c.read(0o0117) as usize), o(m.updatret_st as usize), "UPDATVB UPDATRET a={a:o}");
        assert_eq!(o(c.read(0o0776) as usize), o(m.dspcount_st as usize), "UPDATVB DSPCOUNT a={a:o}");
    }
}

#[test]
fn zeroebank_diff() {
    // 0EBANK @b43:0o3366 — CA S+ZERO(0o4755 win) / TS EBANK(cell 0o3
    // port) / CA ERASCON3(0o3261 window LIVE) / TS SKEEP7(0o1377) / CA
    // S10BITS(0o5012 fixed win) / TS SKEEP3(0o1373) / TC ERASLOOP
    // (Q parks 0o3373, raw-lands 0o3414 INHINT).
    let words = [0o034755u16, 0o054003, 0o033261, 0o055377, 0o035012, 0o055373, 0o003414];
    let mut chk = win(0o43, 0o3366, &words);
    pin(&mut chk, 0o3414, 0o000004); // ERASLOOP head (landing, never executed)
    say("0EBANK", &words);
    let mut c = win(0o43, 0o3366, &words);
    c.write(REG_A, 0o177776); // A dead seed: CA S+ZERO overwrites
    c.write(0o1377, 0o12345); // SKEEP7 poison
    c.write(0o1373, 0o54321); // SKEEP3 poison
    let m = zeroebank(c.read(0o4755), c.read(0o3261), c.read(0o5012));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "0EBANK -> A'={} EB3'={} Q'={} Z'={} k7'={} k3'={}",
        o(m.a as usize),
        o(m.eb_readback as usize),
        o(m.q as usize),
        o(m.z as usize),
        o(m.skeep7_st as usize),
        o(m.skeep3_st as usize)
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "0EBANK Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "0EBANK A");
    assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "0EBANK Q");
    assert_eq!(o(c.read(0o3) as usize), o(m.eb_readback as usize), "0EBANK EBANK cell");
    assert_eq!(o(c.read(0o1377) as usize), o(m.skeep7_st as usize), "0EBANK SKEEP7");
    assert_eq!(o(c.read(0o1373) as usize), o(m.skeep3_st as usize), "0EBANK SKEEP3");
}

