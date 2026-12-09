//! sw-39 real-logic tier batch 8: nine self-contained LUMINARY131 roots
//! (TJET_LAW b17 tail + P-AXIS b16), stepped step-by-step against the ragc
//! engine, differential vs the `agc-sw-support` ports. Landing words pinned
//! (NEVER executed). Every literal prints hex next to octal.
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

/// Fresh CPU, BBANK/FBANK parked on `bank`, words SELFCHECK-pinned at
/// `entry`, PC at `entry`.
fn win(bank: u16, entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.write(0o4, bank << 10);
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

#[test]
fn zone23_diff() {
    // ZONE2,3 @b17:0o3602 — CS ZONE3LIM(0o1555) / AD TTOAXIS(0o1741) /
    // EXT / BZMF ZONE3(0o3610 raw) / [CAE TTOAXIS / TCF RETURNTJ 0o3521 raw]
    let words = [0o041555u16, 0o061741, 0o000006, 0o063610, 0o031741, 0o013521];
    let mut chk = win(0o17, 0o3602, &words);
    println!(
        "ZONE2,3 SELFCHECK-OK words={} land0o3610={} land0o3521={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3610) as usize), o(chk.read(0o3521) as usize)
    );
    for (z3, tto) in [
        0o1234u16, // CS -> negative A -> BZMF taken
        0o77777,   // CS(+0 image) AD 0 -> zero -> taken
        0o40000,   // CS -> +16383 -> fall
    ]
    .iter()
    .zip([0o10u16, 0, 0o77777].iter())
    {
        let mut c = win(0o17, 0o3602, &words);
        c.write(0o1555, *z3);
        c.write(0o1741, *tto);
        let m = zone2_3(c.read(0o1555), c.read(0o1741));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ZONE2,3 ZONE3LIM={} TTOAXIS={} -> A'={} Z={} steps={}",
            o(*z3 as usize), o(*tto as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ZONE2,3 A z3={z3}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ZONE2,3 Z");
        pin(&mut c, 0o3610, 0o011427); // ZONE3 entry, NEVER executed
        pin(&mut c, 0o3521, 0o000006); // RETURNTJ entry, NEVER executed
    }
}

#[test]
fn rhcmoved_diff() {
    // RHCMOVED @b16:0o3223 — CS RCSFLAGS / MASK BIT9(0o4743 pool) / ADS
    // RCSFLAGS / CA OURRCBIT(0o4740 pool) / MASK DAPBOOLS(0o111) / EXT /
    // BZF JUSTOUT-1(0o3154 raw); fall into 0o3232.
    let words = [0o041262u16, 0o074743, 0o027262, 0o034740, 0o070111, 0o000006, 0o013154];
    let mut chk = win(0o16, 0o3223, &words);
    println!(
        "RHCMOVED SELFCHECK-OK words={} pool0o4743={} pool0o4740={} land0o3154={} land0o3232={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4743) as usize), o(chk.read(0o4740) as usize),
        o(chk.read(0o3154) as usize), o(chk.read(0o3232) as usize)
    );
    for (rc, dap) in [(0o0u16, 0o77777u16), (0o40000, 0), (0o76543, 0o12345)] {
        let mut c = win(0o16, 0o3223, &words);
        c.write(0o1262, rc);
        c.write(0o111, dap);
        let b9 = c.read(0o4743);
        let orc = c.read(0o4740);
        let m = rhcmoved(rc, dap, b9, orc);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "RHCMOVED RCS={} DAP={} P4743={} P4740={} -> RCS'={} A'={} Z={} steps={}",
            o(rc as usize), o(dap as usize), o(b9 as usize), o(orc as usize),
            o(m.rcsflags as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcsflags as usize), "RHCMOVED RCSFLAGS");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "RHCMOVED A");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "RHCMOVED Z dap={dap}");
        pin(&mut c, 0o3154, 0o055464); // JUSTOUT-1 word, NEVER executed
        pin(&mut c, 0o3232, 0o030032); // next section, NEVER executed
    }
}

#[test]
fn qrtime_diff() {
    // QRTIME @b17:0o2544 — CA TCQR(0o1457) / EXT / BZMF +5(0o2553 raw) /
    // CS RCSFLAGS / MASK QRBIT(0o4741 pool) / ADS RCSFLAGS / TC +4(0o2556
    // raw, Q park 0o2553).
    let words = [0o031457u16, 0o000006, 0o062553, 0o041262, 0o074741, 0o027262, 0o002556];
    let mut chk = win(0o17, 0o2544, &words);
    println!(
        "QRTIME SELFCHECK-OK words={} pool0o4741={} land0o2553={} land0o2556={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4741) as usize), o(chk.read(0o2553) as usize), o(chk.read(0o2556) as usize)
    );
    for (tq, rc) in [(0o20u16, 0o77777u16), (0, 0o4242), (0o70000, 0o0)] {
        let mut c = win(0o17, 0o2544, &words);
        c.write(0o1457, tq);
        c.write(0o1262, rc);
        let qb = c.read(0o4741);
        let m = qrtime(tq, rc, qb);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "QRTIME TCQR={} RCS={} P4741={} -> RCS'={} A'={} Q'={} Z={} steps={}",
            o(tq as usize), o(rc as usize), o(qb as usize), o(m.rcsflags as usize),
            o(m.a as usize), o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcsflags as usize), "QRTIME RCSFLAGS");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "QRTIME A");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "QRTIME Q tq={tq}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "QRTIME Z");
        pin(&mut c, 0o2553, 0o044741); // BZMF landing, NEVER executed
        pin(&mut c, 0o2556, 0o032622); // TC landing, NEVER executed
    }
}

#[test]
fn alteryz_diff() {
    // ALTERYZ @b16:0o3002 — CA BIT1(0o4753 pool) / LXCH RCSFLAGS(0o1262) /
    // EXT / RXOR 1 / TS RCSFLAGS / MASK BIT1 / AD FOUR(0o4751 pool) / ADS
    // ROTINDEX(11-bit field -> 0o1743) / TCF TRYUORV(0o2753 raw).
    let words = [0o034753u16, 0o023262, 0o000006, 0o006001, 0o055262, 0o074753,
                 0o064751, 0o027743, 0o012753];
    let mut chk = win(0o16, 0o3002, &words);
    println!(
        "ALTERYZ SELFCHECK-OK words={} pool0o4753={} pool0o4751={} land0o2753={} tail0o3013={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4753) as usize), o(chk.read(0o4751) as usize),
        o(chk.read(0o2753) as usize), o(chk.read(0o3013) as usize)
    );
    for (rc, io1, ridx) in [(0o1234u16, 0o2525u16, 0o17u16), (0, 0, 0o4711)] {
        let mut c = win(0o16, 0o3002, &words);
        c.write(0o1262, rc);
        c.write(0o1743, ridx);
        c.write_io(1, io1);
        c.write(REG_L, io1);
        let p1 = c.read(0o4753);
        let f4 = c.read(0o4751);
        let io1r = c.read_io(1);
        let m = alteryz(p1, f4, rc, ridx);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ALTERYZ RCS={} IO1(L-reg ch)={} ROTIDX={} P4753={} P4751={} -> RCS'={} ROTIDX'={} A'={} L'={} Z={} steps={}",
            o(rc as usize), o(io1r as usize), o(ridx as usize), o(p1 as usize), o(f4 as usize),
            o(m.rcsflags as usize), o(m.rotindex as usize), o(m.a as usize), o(m.l as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcsflags as usize), "ALTERYZ RCSFLAGS");
        assert_eq!(o(c.read(0o1743) as usize), o(m.rotindex as usize), "ALTERYZ ROTINDEX");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ALTERYZ A");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ALTERYZ L rc={rc}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ALTERYZ Z");
        pin(&mut c, 0o2753, 0o036245); // TRYUORV word, NEVER executed
        pin(&mut c, 0o3013, 0o031740); // dead tail `CA POLYTEMP`, NEVER executed
    }
}

#[test]
fn selctsub_diff() {
    // SELCTSUB @b17:0o3225 — INDEX ROTINDEX(one-shot) / CA ALLJETS(folded,
    // LIVE) / INDEX NUMBERT(one-shot) / MASK TYPEPOLY(folded, LIVE) / TS
    // POLYTEMP / MASK CH5MASK(0o1257) / CCS A / TCF +2 / TC Q.
    let words = [0o051743u16, 0o033257, 0o051742, 0o073263, 0o055740, 0o071257,
                 0o010000, 0o013236, 0o000002];
    let mut chk = win(0o17, 0o3225, &words);
    println!(
        "SELCTSUB SELFCHECK-OK words={} land0o3236={} land0o3237={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3236) as usize), o(chk.read(0o3237) as usize)
    );
    // i1 = 0o75520 folds ALLJETS (0o3257) onto erasable 0o1000; i2 =
    // 0o76274 folds TYPEPOLY (0o3263) onto erasable 0o1560.
    for (aj, tp, c5) in [
        (0o7575u16, 0o77777u16, 0o77777u16), // positive -> TCF raw land
        (0o7575, 0o77777, 0),                // zero -> TC Q (park 0o3236, Z=2)
        (0o40001, 0o77777, 0o77777),         // negative -> skip both, PC 0o3236
        (0o77777, 0o77777, 0o77777),         // -0 -> skip three, PC 0o3237
    ] {
        let mut c = win(0o17, 0o3225, &words);
        c.write(0o1743, 0o75520); // ROTINDEX
        c.write(0o1742, 0o76274); // NUMBERT (fold -> 0o1560)
        c.write(0o1000, aj);
        c.write(0o1560, tp);
        c.write(0o1257, c5);
        let ajw = c.read(0o1000);
        let tpw = c.read(0o1560);
        let m = selctsub(ajw, tpw, c5);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SELCTSUB ALLJETS@1000={} TYPEPOLY@1560={} CH5={} -> POLYTEMP'={} A'={} Q'={} Z={} steps={}",
            o(ajw as usize), o(tpw as usize), o(c5 as usize), o(m.polytemp as usize),
            o(m.a as usize), o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1740) as usize), o(m.polytemp as usize), "SELCTSUB POLYTEMP");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SELCTSUB A c5={c5}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "SELCTSUB Q");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SELCTSUB Z c5={c5} aj={aj}");
        pin(&mut c, 0o3236, 0o036250); // CA THREE, NEVER executed
        pin(&mut c, 0o3237, 0o055742); // next section, NEVER executed
    }
}

#[test]
fn jtlst_diff() {
    // JTLST @b17:0o3143 — CS T6FURTHA(0o1470) / AD TIME6(0o31) / EXT /
    // BZMF MIDORLST(0o3163 raw) / LXCH NXT6ADR(0o1465) / DXCH T6NEXT
    // (pair 0o1466/0o1467) / DXCH T6FURTHA(pair 0o1470/0o1471) / TS
    // TIME6(0o31) / LXCH NXT6ADR, falls into 0o3154.
    let words = [0o041470u16, 0o060031, 0o000006, 0o063163, 0o023465, 0o053467,
                 0o053471, 0o054031, 0o023465];
    let mut chk = win(0o17, 0o3143, &words);
    println!(
        "JTLST SELFCHECK-OK words={} land0o3163={} land0o3152={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3163) as usize), o(chk.read(0o3152) as usize)
    );
    for (f6, t6, lseed) in [(0o1234u16, 0o10u16, 0o5757u16), (0o70000u16, 0o20u16, 0o3141u16)] {
        let mut c = win(0o17, 0o3143, &words);
        c.write(0o1470, f6);
        c.write(0o31, t6);
        c.write(0o1465, 0o1357);
        c.write(0o1466, 0o2466);
        c.write(0o1467, 0o3571);
        c.write(0o1471, 0o4670);
        c.write(REG_L, lseed);
        let m = jtlst(f6, t6, 0o1357, 0o2466, 0o3571, 0o4670, c.read(REG_L));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "JTLST T6F={} T6={} Lseed={} -> 1465={} 1466={} 1467={} 1470={} 1471={} T6store={} A'={} L'={} Z={} steps={}",
            o(f6 as usize), o(t6 as usize), o(lseed as usize), o(m.nxt6adr as usize),
            o(m.t6next_lo as usize), o(m.t6next as usize), o(m.t6furtha as usize),
            o(m.t6furtha_hi as usize), o(m.time6_store as usize), o(m.a as usize),
            o(m.l as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1465) as usize), o(m.nxt6adr as usize), "JTLST NXT6ADR f6={f6}");
        assert_eq!(o(c.read(0o1466) as usize), o(m.t6next_lo as usize), "JTLST 1466");
        assert_eq!(o(c.read(0o1467) as usize), o(m.t6next as usize), "JTLST T6NEXT");
        assert_eq!(o(c.read(0o1470) as usize), o(m.t6furtha as usize), "JTLST T6FURTHA");
        assert_eq!(o(c.read(0o1471) as usize), o(m.t6furtha_hi as usize), "JTLST 1471");
        assert_eq!(o(c.read(0o31) as usize), o(m.time6_store as usize), "JTLST TIME6");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "JTLST A");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "JTLST L f6={f6}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "JTLST Z");
        pin(&mut c, 0o3163, 0o061466); // MIDORLST word, NEVER executed
        pin(&mut c, 0o3154, 0o000006); // fall-in word, NEVER executed
    }
}

#[test]
fn z123comp_diff() {
    // Z123COMP @b17:0o3561 — CS ROTSENSE / TS ROTSENSE / CAE EDOT / EXT /
    // INDEX ADRSDIF2(one-shot) / MP (0o1566+idx) / TS TTOAXIS / AD
    // -TJMAX(windowed 0o3773 LIVE) / EXT / BZMF +2(0o3574 raw = RETURN
    // word) / TCF FULLTIME(0o3520 raw).
    let words = [0o041737u16, 0o055737, 0o031427, 0o000006, 0o051743, 0o071566,
                 0o055741, 0o063773, 0o000006, 0o063574, 0o013520];
    let mut chk = win(0o17, 0o3561, &words);
    println!(
        "Z123COMP SELFCHECK-OK words={} win0o3773={} land0o3574={} land0o3520={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3773) as usize), o(chk.read(0o3574) as usize), o(chk.read(0o3520) as usize)
    );
    for (ed, mpw) in [(0o17777u16, 0o17777u16), (0o20u16, 0o2u16)] {
        let mut c = win(0o17, 0o3561, &words);
        c.write(0o1737, 0o4321);
        c.write(0o1427, ed);
        c.write(0o1743, 0o5);
        let fold = (0o1566usize + 0o5) & 0o1777;
        c.write(fold, mpw);
        let tj = c.read(0o3773);
        let mp_word = c.read(fold);
        let m = z123comp(c.read(0o1737), c.read(0o1427), 0o5, mp_word, tj);
        for _ in 0..m.steps {
            c.step();
        }
        assert_eq!(m.foldcell as usize, fold, "Z123COMP foldcell");
        println!(
            "Z123COMP ROTSENSE={} EDOT={} idx={} MP@{}={} TJwin={} -> ROT'={} TTO'={} A'={} L'={} Z={} steps={}",
            o(c.read(0o1737) as usize), o(ed as usize), 0o5, o(fold), o(mp_word as usize),
            o(tj as usize), o(m.rotstore as usize), o(m.ttostore as usize), o(m.a as usize),
            o(m.l as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1737) as usize), o(m.rotstore as usize), "Z123COMP ROTSENSE");
        assert_eq!(o(c.read(0o1741) as usize), o(m.ttostore as usize), "Z123COMP TTOAXIS");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "Z123COMP A ed={ed}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "Z123COMP L");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "Z123COMP Z ed={ed}");
        pin(&mut c, 0o3574, 0o000002); // RETURN word (BZMF landing), NEVER executed
        pin(&mut c, 0o3520, 0o034741); // FULLTIME word, NEVER executed
    }
}

#[test]
fn formula2_diff() {
    // FORMULA2 @b17:0o3546 — EXT / DCA .00375A8(pair 0o3771,0o3772 LIVE) /
    // DAS HH(pair 0o1746/0o1747) / CAE TTOAXIS / AD .1AT4(win 0o3762 LIVE)
    // / DXCH HH / EXT / DV HH / EXT / MP BIT14(pool 0o4736 LIVE) / TCF
    // RETURNTJ(0o3521 raw).
    let words = [0o000006u16, 0o033772, 0o021747, 0o031741, 0o063762, 0o053747,
                 0o000006, 0o011746, 0o000006, 0o074736, 0o013521];
    let mut chk = win(0o17, 0o3546, &words);
    println!(
        "FORMULA2 SELFCHECK-OK words={} dcapair={} {} at4={} pool0o4736={} land0o3521={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3771) as usize), o(chk.read(0o3772) as usize),
        o(chk.read(0o3762) as usize), o(chk.read(0o4736) as usize), o(chk.read(0o3521) as usize)
    );
    for (hh0, hh1, tto) in [(0o1770u16, 0o3550u16, 0o100u16), (0o20u16, 0o4000u16, 0o77777u16)] {
        let mut c = win(0o17, 0o3546, &words);
        c.write(0o1746, hh0);
        c.write(0o1747, hh1);
        c.write(0o1741, tto);
        let d0 = c.read(0o3771);
        let d1 = c.read(0o3772);
        let at4 = c.read(0o3762);
        let b14 = c.read(0o4736);
        let m = formula2(hh0, hh1, tto, d0, d1, at4, b14);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "FORMULA2 HH={}/{} TTO={} DCA={}/{} AT4={} BIT14={} -> HH'={}/{} A'={} L'={} Z={} steps={}",
            o(hh0 as usize), o(hh1 as usize), o(tto as usize), o(d0 as usize), o(d1 as usize),
            o(at4 as usize), o(b14 as usize), o(m.hh0 as usize), o(m.hh1 as usize),
            o(m.a as usize), o(m.l as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1746) as usize), o(m.hh0 as usize), "FORMULA2 HH0 tto={tto}");
        assert_eq!(o(c.read(0o1747) as usize), o(m.hh1 as usize), "FORMULA2 HH1");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "FORMULA2 A tto={tto}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "FORMULA2 L");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "FORMULA2 Z");
        pin(&mut c, 0o3521, 0o000006); // RETURNTJ word, NEVER executed
    }
}

#[test]
fn aftertj_diff() {
    // AFTERTJ @b17:0o2756 — CA FLAGWRD5(0o101) / MASK SNUFFBIT(0o4737
    // LIVE) / EXT / BZF DOROTAT(0o2772) / CS FLGWRD10(0o106) / MASK
    // APSFLBIT(0o4737 LIVE) / EXT / BZF DOROTAT(0o2772) / CA DAPBOOLS
    // (0o111) / MASK DRIFTBIT(0o4744 LIVE) / EXT / BZF XTRANS(0o3112),
    // falls into 0o2772 (DOROTAT word).
    let words = [0o030101u16, 0o074737, 0o000006, 0o012772, 0o040106, 0o074737,
                 0o000006, 0o012772, 0o030111, 0o074744, 0o000006, 0o013112];
    let mut chk = win(0o17, 0o2756, &words);
    println!(
        "AFTERTJ SELFCHECK-OK words={} pool0o4737={} pool0o4744={} land0o2772={} land0o3112={} fall0o2770={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4737) as usize), o(chk.read(0o4744) as usize),
        o(chk.read(0o2772) as usize), o(chk.read(0o3112) as usize), o(chk.read(0o2770) as usize)
    );
    for (f5, d10, dap) in [
        (0o0u16, 0o0u16, 0o0u16),      // leg1: SNUFFBIT mask zero -> DOROTAT
        (0o77777, 0o77777, 0),         // leg2: CS(-0) mask -> 0 -> DOROTAT
        (0o77777, 0o0, 0o0),           // leg3: DRIFTBIT mask zero -> XTRANS
        (0o77777, 0o0, 0o77777),       // fall-through into 0o2772
    ] {
        let mut c = win(0o17, 0o2756, &words);
        c.write(0o101, f5);
        c.write(0o106, d10);
        c.write(0o111, dap);
        let mp = c.read(0o4737);
        let dp = c.read(0o4744);
        let m = aftertj(f5, d10, dap, mp, dp);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "AFTERTJ F5={} D10={} DAP={} P4737={} P4744={} -> A'={} Z={} steps={}",
            o(f5 as usize), o(d10 as usize), o(dap as usize), o(mp as usize), o(dp as usize),
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "AFTERTJ A f5={f5}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "AFTERTJ Z f5={f5} d10={d10} dap={dap}");
        pin(&mut c, 0o2772, 0o034752); // DOROTAT word, NEVER executed
        pin(&mut c, 0o3112, 0o034755); // XTRANS word, NEVER executed
        pin(&mut c, 0o2770, 0o000006); // fall-in EXTEND word, NEVER executed
    }
}
