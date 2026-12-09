//! sw-44 real-logic tier batch 15: eight self-contained LUMINARY131 roots
//! (GOODEPS1 b20, GOODEPS2 b20, SOMEAOS b20, 1/ACCSET b21, COMMFX b43,
//! FXFX b43, NOEBANK b43, IMUBACK b37), stepped step-by-step against the
//! ragc engine, differential vs the `agc-sw-support` ports. Landing words
//! pinned (NEVER executed). b43 roots run via the superbank window
//! (channel-7 bit 0o100 UNSHIFTED + fbank index bank-0o10). Every literal
//! prints hex next to octal.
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
fn goodeps1_diff() {
    // GOODEPS1 @b20:0o2611 — CA EPSILON(0o155) / EXT / MP .35356(0o3104) /
    // AD .7071(0o3106) / TS COEFFR(0o1627) / CS POSMAX(0o4733) /
    // AD EPSILON / EXT / MP COEFFR(0o1627 live) / TS COEFFQ(0o1626) /
    // TCF JACCUV raw 0o2647.
    let words = [
        0o030155u16, 0o000006, 0o073104, 0o063106, 0o055627, 0o044733, 0o060155, 0o000006,
        0o071627, 0o055626, 0o012647,
    ];
    let mut chk = win(0o20, 0o2611, &words);
    pin(&mut chk, 0o2647, 0o041626); // JACCUV head (landing, never executed)
    say("GOODEPS1", &words);
    for eps in [0o000000u16, 0o000001, 0o77777] {
        let mut c = win(0o20, 0o2611, &words);
        c.write(0o155, eps);
        c.write(0o1627, 0o12345); // COEFFR poison (chain overwrites)
        c.write(0o1626, 0o54321); // COEFFQ poison
        let m = goodeps1(c.read(0o155), c.read(0o3104), c.read(0o3106), c.read(0o4733));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GOODEPS1 EPS={} -> A'={} L'={} Z'={} R'={} Q'={}",
            o(eps as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.coeffr_st as usize),
            o(m.coeffq_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOODEPS1 Z eps={eps:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOODEPS1 A eps={eps:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GOODEPS1 L eps={eps:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "GOODEPS1 Q eps={eps:o}");
        assert_eq!(o(c.read(0o1627) as usize), o(m.coeffr_st as usize), "GOODEPS1 COEFFR eps={eps:o}");
        assert_eq!(o(c.read(0o1626) as usize), o(m.coeffq_st as usize), "GOODEPS1 COEFFQ eps={eps:o}");
    }
}

#[test]
fn goodeps2_diff() {
    // GOODEPS2 @b20:0o2635 — CA EPSILON / EXT / MP .35356(0o3104) /
    // AD -.7071(0o3107) / TS COEFFQ(0o1626) / CS EPSILON / AD NEGMAX(0o4735) /
    // EXT / MP COEFFQ(0o1626 live) / TS COEFFR(0o1627); fall 0o2647.
    let words = [
        0o030155u16, 0o000006, 0o073104, 0o063107, 0o055626, 0o040155, 0o064735, 0o000006,
        0o071626, 0o055627, 0o041626,
    ];
    let mut chk = win(0o20, 0o2635, &words);
    pin(&mut chk, 0o2647, 0o041626); // JACCUV head (landing, never executed)
    say("GOODEPS2", &words);
    for eps in [0o000000u16, 0o000001, 0o77777] {
        let mut c = win(0o20, 0o2635, &words);
        c.write(0o155, eps);
        c.write(0o1627, 0o12345);
        c.write(0o1626, 0o54321);
        let m = goodeps2(c.read(0o155), c.read(0o3104), c.read(0o3107), c.read(0o4735));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "GOODEPS2 EPS={} -> A'={} L'={} Z'={} R'={} Q'={}",
            o(eps as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.z as usize),
            o(m.coeffr_st as usize),
            o(m.coeffq_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GOODEPS2 Z eps={eps:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GOODEPS2 A eps={eps:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "GOODEPS2 L eps={eps:o}");
        assert_eq!(o(c.read(0o1627) as usize), o(m.coeffr_st as usize), "GOODEPS2 COEFFR eps={eps:o}");
        assert_eq!(o(c.read(0o1626) as usize), o(m.coeffq_st as usize), "GOODEPS2 COEFFQ eps={eps:o}");
    }
}

#[test]
fn someaos_diff() {
    // SOMEAOS @b20:0o3450 — CA DBVAL3(0o115) / INDEX -SIGNAOS(0o164) /
    // TS DBB3(fold) / AD A / INDEX SIGNAOS(0o163) / TS DBB4(fold) /
    // TCF SKIPDB2 raw 0o3462 (ported root).
    let words = [0o030115u16, 0o050164, 0o054146, 0o060000, 0o050163, 0o054145, 0o013462];
    let mut chk = win(0o20, 0o3450, &words);
    pin(&mut chk, 0o3462, 0o030162); // SKIPDB2 landing (never executed)
    say("SOMEAOS", &words);
    for (db, s1, s2) in [
        (0o000000u16, 0o000000u16, 0o000000u16),
        (0o000001, 0o000000, 0o77777),
        (0o77777, 0o000000, 0o000002),
    ] {
        let mut c = win(0o20, 0o3450, &words);
        c.write(0o115, db);
        c.write(0o164, s1);
        c.write(0o163, s2);
        c.write(0o146, 0o12345); // DBB3 poison
        c.write(0o145, 0o54321); // DBB4 poison
        c.write(0o147, 0o13570); // folded-store collision cell poison
        let m = someaos(c.read(0o115), c.read(0o164), c.read(0o163));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SOMEAOS DB={} -S={} S={} -> A'={} Z'={} b3@{}={} b4@{}={}",
            o(db as usize),
            o(s1 as usize),
            o(s2 as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.dbb3_cell as usize),
            o(m.dbb3_st as usize),
            o(m.dbb4_cell as usize),
            o(m.dbb4_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SOMEAOS Z db={db:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SOMEAOS A db={db:o}");
        assert_eq!(
            o(c.read(m.dbb3_cell as usize) as usize),
            o(m.dbb3_st as usize),
            "SOMEAOS DBB3 s1={s1:o}"
        );
        assert_eq!(
            o(c.read(m.dbb4_cell as usize) as usize),
            o(m.dbb4_st as usize),
            "SOMEAOS DBB4 s2={s2:o}"
        );
    }
}

#[test]
fn oneaccset_diff() {
    // 1/ACCSET @b21:0o3645 — CAF ZERO / TS AOSQ(0o1536) / TS AOSR(0o1540) /
    // TS ALPHAQ(0o1424) / TS ALPHAR(0o1425); fall 0o3652 TC BANKCALL pin.
    let words = [0o034755u16, 0o055536, 0o055540, 0o055424, 0o055425, 0o004616];
    let mut chk = win(0o21, 0o3645, &words);
    pin(&mut chk, 0o3652, 0o004616); // 1/ACCJOB head (landing, never executed)
    say("1/ACCSET", &words);
    for ain in [0o77777u16, 0o12345] {
        let mut c = win(0o21, 0o3645, &words);
        c.write(REG_A, ain); // dead on arrival: CAF ZERO reloads A
        c.write(0o1536, 0o12345);
        c.write(0o1540, 0o12345);
        c.write(0o1424, 0o12345);
        c.write(0o1425, 0o12345);
        let m = oneaccset(c.read(0o4755));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "1/ACCSET A={} -> A'={} Z'={} stores {}/{}/{}/{}",
            o(ain as usize),
            o(m.a as usize),
            o(m.z as usize),
            o(m.aosq_st as usize),
            o(m.aosr_st as usize),
            o(m.alphaq_st as usize),
            o(m.alphar_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "1/ACCSET Z ain={ain:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "1/ACCSET A ain={ain:o}");
        assert_eq!(o(c.read(0o1536) as usize), o(m.aosq_st as usize), "1/ACCSET AOSQ");
        assert_eq!(o(c.read(0o1540) as usize), o(m.aosr_st as usize), "1/ACCSET AOSR");
        assert_eq!(o(c.read(0o1424) as usize), o(m.alphaq_st as usize), "1/ACCSET ALPHAQ");
        assert_eq!(o(c.read(0o1425) as usize), o(m.alphar_st as usize), "1/ACCSET ALPHAR");
    }
}

#[test]
fn commfx_diff() {
    // COMMFX @b43:0o3552 — TS SKEEP7(0o1377) / CA S+ZERO(0o4755) /
    // TS SKEEP1(0o1371) / TS SKEEP3(0o1373) / CA S+1(0o4753) /
    // TS SKEEP5(0o1375); fall COMADRS 0o3560.
    let words = [0o055377u16, 0o034755, 0o055371, 0o055373, 0o034753, 0o055375, 0o031374];
    let mut chk = win(0o43, 0o3552, &words);
    pin(&mut chk, 0o3560, 0o031374); // COMADRS head (landing, never executed)
    say("COMMFX", &words);
    for ain in [0o12345u16, 0o77777, 0o000001] {
        let mut c = win(0o43, 0o3552, &words);
        c.write(REG_A, ain);
        let m = commfx(c.read(REG_A), c.read(0o4755), c.read(0o4753));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "COMMFX A={} steps={} -> A'={} Z'={} k7'={} k1'={} k3'={} k5'={}",
            o(ain as usize),
            m.steps,
            o(m.a as usize),
            o(m.z as usize),
            o(m.skeep7_st as usize),
            o(m.skeep1_st as usize),
            o(m.skeep3_st as usize),
            o(m.skeep5_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "COMMFX Z ain={ain:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "COMMFX A ain={ain:o}");
        assert_eq!(o(c.read(0o1377) as usize), o(m.skeep7_st as usize), "COMMFX SKEEP7 ain={ain:o}");
        assert_eq!(o(c.read(0o1371) as usize), o(m.skeep1_st as usize), "COMMFX SKEEP1 ain={ain:o}");
        assert_eq!(o(c.read(0o1373) as usize), o(m.skeep3_st as usize), "COMMFX SKEEP3");
        assert_eq!(o(c.read(0o1375) as usize), o(m.skeep5_st as usize), "COMMFX SKEEP5");
    }
}

#[test]
fn fxfx_diff() {
    // FXFX @b43:0o3570 — CS A / TS SKEEP7 / EXTEND / BZF +3 (0o013576:
    // extended zero-test, or PLAIN-TCF when the clamp ate the EXTEND) /
    // CA SBIT12(0o4740) / TC +2 (Q park 0o3576) / CA SBNK03(0o5020) /
    // TS SKEEP3 / CA S+ZERO / TS SKEEP1 / CA S+1 / TS SKEEP5; fall FXADRS
    // 0o3604.
    let words = [
        0o040000u16, 0o055377, 0o000006, 0o013576, 0o034740, 0o003577, 0o035020, 0o055373,
        0o034755, 0o055371, 0o034753, 0o055375, 0o051373,
    ];
    let mut chk = win(0o43, 0o3570, &words);
    pin(&mut chk, 0o3604, 0o051373); // FXADRS head (landing, never executed)
    say("FXFX", &words);
    for ain in [0o77777u16, 0o000000, 0o12345] {
        let mut c = win(0o43, 0o3570, &words);
        c.write(REG_A, ain);
        let m = fxfx(c.read(REG_A), c.read(0o5020), c.read(0o4740), c.read(0o4755), c.read(0o4753));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "FXFX A={} steps={} -> A'={} Q'={} Z'={} k7'={} k3'={} k1'={} k5'={}",
            o(ain as usize),
            m.steps,
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            o(m.skeep7_st as usize),
            o(m.skeep3_st as usize),
            o(m.skeep1_st as usize),
            o(m.skeep5_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "FXFX Z ain={ain:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "FXFX A ain={ain:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "FXFX Q ain={ain:o}");
        assert_eq!(o(c.read(0o1377) as usize), o(m.skeep7_st as usize), "FXFX SKEEP7 ain={ain:o}");
        assert_eq!(o(c.read(0o1373) as usize), o(m.skeep3_st as usize), "FXFX SKEEP3 ain={ain:o}");
        assert_eq!(o(c.read(0o1371) as usize), o(m.skeep1_st as usize), "FXFX SKEEP1");
        assert_eq!(o(c.read(0o1375) as usize), o(m.skeep5_st as usize), "FXFX SKEEP5");
    }
}

#[test]
fn noebank_diff() {
    // NOEBANK @b43:0o3407 — TS SKEEP2(0o1372) / CA ERASCON1(0o3257 window) /
    // TS SKEEP7 / CA ERASCON2(0o3260 window) / TS SKEEP3; fall ERASLOOP
    // 0o3414 (INHINT word pinned).
    let words = [0o055372u16, 0o033257, 0o055377, 0o033260, 0o055373, 0o000004];
    let mut chk = win(0o43, 0o3407, &words);
    pin(&mut chk, 0o3414, 0o000004); // ERASLOOP head (landing, never executed)
    say("NOEBANK", &words);
    for ain in [0o12345u16, 0o77777, 0o000000] {
        let mut c = win(0o43, 0o3407, &words);
        c.write(REG_A, ain);
        let m = noebank(c.read(REG_A), c.read(0o3257), c.read(0o3260));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NOEBANK A={} steps={} -> A'={} Z'={} k2'={} k7'={} k3'={}",
            o(ain as usize),
            m.steps,
            o(m.a as usize),
            o(m.z as usize),
            o(m.skeep2_st as usize),
            o(m.skeep7_st as usize),
            o(m.skeep3_st as usize)
        );
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NOEBANK Z ain={ain:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NOEBANK A ain={ain:o}");
        assert_eq!(o(c.read(0o1372) as usize), o(m.skeep2_st as usize), "NOEBANK SKEEP2 ain={ain:o}");
        assert_eq!(o(c.read(0o1377) as usize), o(m.skeep7_st as usize), "NOEBANK SKEEP7 ain={ain:o}");
        assert_eq!(o(c.read(0o1373) as usize), o(m.skeep3_st as usize), "NOEBANK SKEEP3");
    }
}

#[test]
fn imuback_diff() {
    // IMUBACK @b37:0o2005 — CA ZERO / TS NDXCTR(0o1414) / TS TORQNDX(0o1440) /
    // TS TORQNDX+1(0o1441) / TS OVFLOWCK(0o1576); fall NBPOSPL 0o2012.
    let words = [0o034755u16, 0o055414, 0o055440, 0o055441, 0o055576, 0o034361];
    let mut chk = win(0o37, 0o2005, &words);
    pin(&mut chk, 0o2012, 0o034361); // NBPOSPL head (landing, never executed)
    say("IMUBACK", &words);
    let mut c = win(0o37, 0o2005, &words);
    c.write(0o1414, 0o12345);
    c.write(0o1440, 0o12345);
    c.write(0o1441, 0o12345);
    c.write(0o1576, 0o12345);
    let m = imuback(c.read(0o4755));
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "IMUBACK -> A'={} Z'={} stores {}/{}/{}/{}",
        o(m.a as usize),
        o(m.z as usize),
        o(m.ndxctr_st as usize),
        o(m.torqndx_st as usize),
        o(m.torqndx1_st as usize),
        o(m.ovflowck_st as usize)
    );
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "IMUBACK Z");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "IMUBACK A");
    assert_eq!(o(c.read(0o1414) as usize), o(m.ndxctr_st as usize), "IMUBACK NDXCTR");
    assert_eq!(o(c.read(0o1440) as usize), o(m.torqndx_st as usize), "IMUBACK TORQNDX");
    assert_eq!(o(c.read(0o1441) as usize), o(m.torqndx1_st as usize), "IMUBACK TORQNDX+1");
    assert_eq!(o(c.read(0o1576) as usize), o(m.ovflowck_st as usize), "IMUBACK OVFLOWCK");
}
