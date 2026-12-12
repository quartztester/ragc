//! sw-42 real-logic tier batch 11: six self-contained LUMINARY131 roots
//! (PINBALL_GAME b40-superbank + KALMAN_FILTER b16 x2 +
//! P-AXIS_RCS_AUTOPILOT b16 + IMU_COMPENSATION b6 x2), stepped
//! step-by-step against the ragc engine, differential vs the
//! `agc-sw-support` ports. Landing words pinned (NEVER executed). Every
//! literal prints hex next to octal.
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

/// Fresh CPU, FBANK window on `bank`, words SELFCHECK-pinned at `entry`.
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

/// FBANK 0o40 (rope row 32): superbank bit UNSHIFTED on I/O channel 7,
/// then cell 0o4 = (0o40 - 0o10) << 10.
fn win40(entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
    c.superbank_strap(true);
    c.write(0o4, (0o40 - 0o10) << 10);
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
fn cdu360_diff() {
    // 360-CDU @b40:0o2625 — CA MPAC(0o154) / MASK POSMAX(0o4733 pool) /
    // EXTEND / BZF 360-CDUE(0o2634) / CS MPAC / AD ONE(0o4753 pool) / TS
    // MPAC / (0o2634) TC Q. Both arms land on the in-section TC Q cell;
    // only the step count and A differ.
    let words = [0o030154u16, 0o074733, 0o000006, 0o012634, 0o040154, 0o064753, 0o054154, 0o000002];
    let mut chk = win40(0o2625, &words);
    println!(
        "360-CDU SELFCHECK-OK words={} posmax0o4733={} one0o4753={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4733) as usize),
        o(chk.read(0o4753) as usize)
    );
    for mpac in [0o000000u16, 0o012345, 0o040000, 0o077777] {
        let mut c = win40(0o2625, &words);
        let posmax = c.read(0o4733);
        let one = c.read(0o4753);
        c.write(0o154, mpac);
        let m = cdu360(mpac, posmax, one);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "360-CDU mpac={} -> A'={} mpac'={} Z={} branch={} steps={}",
            o(mpac as usize), o(m.a as usize), o(m.mpac as usize), o(m.z as usize),
            m.branch, m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "360-CDU A mpac={mpac:o}");
        assert_eq!(o(c.read(0o154) as usize), o(m.mpac as usize), "360-CDU MPAC mpac={mpac:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "360-CDU Z mpac={mpac:o}");
        assert_eq!(o(c.read(REG_Q) as usize), "0o000000/0x0000", "360-CDU no Q park");
    }
}

#[test]
fn rotorque_diff() {
    // ROTORQUE @b16:0o3722 — CA DAPTEMP2(0o1737) / AD DAPTEMP3(0o1740) /
    // EXTEND / MP 1JACCR(0o1532) / TS JETRATER(0o1746) / CS DAPTEMP3 / AD
    // DAPTEMP2 / EXTEND / MP 1JACCQ(0o1531) / TS JETRATEQ(0o1745) / TCF
    // BACKP -> 0o2316. Straight-line DP products.
    let words = [
        0o031737u16, 0o061740, 0o000006, 0o071532, 0o055746, 0o041740, 0o061737, 0o000006,
        0o071531, 0o055745, 0o012316,
    ];
    let mut chk = win(0o16, 0o3722, &words);
    println!(
        "ROTORQUE SELFCHECK-OK words={} jaccr0o1532={} jaccq0o1531={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o1532) as usize),
        o(chk.read(0o1531) as usize)
    );
    for (d2, d3, jr, jq) in [
        (0o000011u16, 0o000002u16, 0o012345u16, 0o000013u16),
        (0o000001, 0o000001, 0o000001, 0o000001),
        (0o040000, 0o000001, 0o000002, 0o000001),
        (0o077777, 0o077776, 0o077777, 0o000001),
    ] {
        let mut c = win(0o16, 0o3722, &words);
        c.write(0o1737, d2);
        c.write(0o1740, d3);
        c.write(0o1532, jr);
        c.write(0o1531, jq);
        let m = rotorque(d2, d3, jr, jq);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ROTORQUE d2={} d3={} jr={} jq={} -> A'={} L'={} JETR={} JETQ={} Z={} steps={}",
            o(d2 as usize), o(d3 as usize), o(jr as usize), o(jq as usize),
            o(m.a as usize), o(m.l as usize), o(m.jetr as usize), o(m.jetq as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ROTORQUE A d2={d2:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ROTORQUE L d2={d2:o}");
        assert_eq!(o(c.read(0o1746) as usize), o(m.jetr as usize), "ROTORQUE JETRATER");
        assert_eq!(o(c.read(0o1745) as usize), o(m.jetq as usize), "ROTORQUE JETRATEQ");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ROTORQUE Z d2={d2:o}");
    }
    let mut c = win(0o16, 0o3722, &words);
    pin(&mut c, 0o2316, 0o031736); // BACKP landing, NEVER executed
}

#[test]
fn smalltju_diff() {
    // SMALLTJU @b16:0o3713 — CA ZERO(0o4755) / INDEX DAPTEMP6(0o1743) /
    // XCH TJP(fold 0o1524+idx) / EXTEND / MP ELEVEN(0o4760) / CA L / TCF
    // LOOPRATE -> 0o3674. One-shot INDEX fold; the XCH zeroes the indexed
    // TJP slot, MP keeps the LOW word for CA L.
    let words = [0o034755u16, 0o051743, 0o057524, 0o000006, 0o074760, 0o030001, 0o013674];
    let mut chk = win(0o16, 0o3713, &words);
    println!(
        "SMALLTJU SELFCHECK-OK words={} zero0o4755={} eleven0o4760={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4755) as usize),
        o(chk.read(0o4760) as usize)
    );
    for (idx, tv) in [
        (0o00000u16, 0o012345u16),
        (0o00001, 0o000002),
        (0o00000, 0o040000),
        (0o00003, 0o077777),
    ] {
        let mut c = win(0o16, 0o3713, &words);
        let zero = c.read(0o4755);
        let eleven = c.read(0o4760);
        c.write(0o1743, idx);
        let tcell = 0o1524 + idx as usize;
        c.write(tcell, tv);
        let m = smalltju(zero, idx, tv, eleven);
        assert_eq!(usize::from(m.fold & 0o1777), tcell, "SMALLTJU fold cell");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SMALLTJU idx={} tjp={} -> A'={} L'={} tjp'={} Z={} steps={}",
            o(idx as usize), o(tv as usize), o(m.a as usize), o(m.l as usize),
            o(m.tjp_store as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SMALLTJU A idx={idx:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "SMALLTJU L idx={idx:o}");
        assert_eq!(o(c.read(tcell) as usize), o(m.tjp_store as usize), "SMALLTJU TJP store");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SMALLTJU Z idx={idx:o}");
    }
    let mut c = win(0o16, 0o3713, &words);
    pin(&mut c, 0o3674, 0o000006); // LOOPRATE landing, NEVER executed
}

#[test]
fn calcperr_diff() {
    // CALCPERR @b16:0o3452 — CA CDUY(0o33 live special) / EXTEND / MSU
    // CDUYD(0o1635) / EXTEND / MP M11(0o1414) / XCH E(k_ram 0o3751 -> cell
    // 0o1751) / CA CDUX(0o32 live) / EXTEND / MSU CDUXD(0o1634) / AD
    // DELPEROR(0o1274) / ADS E / XCH PERROR(k_ram 0o3464 -> 0o1464) / TC Q
    // (parks own+1=0o3467, Z raw 0o2).
    let words = [
        0o030033u16, 0o000006, 0o021635, 0o000006, 0o071414, 0o057751, 0o030032, 0o000006,
        0o021634, 0o061274, 0o027751, 0o057464, 0o000002,
    ];
    let mut chk = win(0o16, 0o3452, &words);
    println!(
        "CALCPERR SELFCHECK-OK words={} cdux0o32={} cduy0o33={} delperor0o1274={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o32) as usize),
        o(chk.read(0o33) as usize),
        o(chk.read(0o1274) as usize)
    );
    for (cyd, cxd, m11, dpo, eseed, pseed) in [
        (0o000001u16, 0o000002u16, 0o012345u16, 0o000001u16, 0o040000u16, 0o077777u16),
        (0o077776, 0o000001, 0o000002, 0o077777, 0o000003, 0o000001),
        (0o040000, 0o040000, 0o077777, 0o040000, 0o077777, 0o040000),
    ] {
        let mut c = win(0o16, 0o3452, &words);
        let cdux = c.read(0o32);
        let cduy = c.read(0o33);
        let dpo = {
            c.write(0o1274, dpo);
            dpo
        };
        c.write(0o1635, cyd);
        c.write(0o1634, cxd);
        c.write(0o1414, m11);
        c.write(0o1751, eseed);
        c.write(0o1464, pseed);
        let m = calcperr(cduy, cyd, m11, cdux, cxd, dpo, eseed, pseed);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CALCPERR cyd={} cxd={} m11={} e0={} p0={} -> A'={} L'={} E'={} PERROR'={} Q={} Z={} steps={}",
            o(cyd as usize), o(cxd as usize), o(m11 as usize), o(eseed as usize), o(pseed as usize),
            o(m.a as usize), o(m.l as usize), o(m.e as usize), o(m.perror as usize),
            o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CALCPERR A cyd={cyd:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "CALCPERR L cyd={cyd:o}");
        assert_eq!(o(c.read(0o1751) as usize), o(m.e as usize), "CALCPERR E");
        assert_eq!(o(c.read(0o1464) as usize), o(m.perror as usize), "CALCPERR PERROR");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "CALCPERR Q");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CALCPERR Z");
    }
}

#[test]
fn nbd2_diff() {
    // NBD2 @b6:0o3610 — AD HALF(0o4736 pool, 0o20000) / AD HALF / XCH L /
    // XCH L, falls into NBD3(0o3614 EXTEND, PIN only). The double XCH
    // scrubs accumulator overflow through the oc store port.
    let words = [0o064736u16, 0o064736, 0o056001, 0o056001];
    let mut chk = win(0o6, 0o3610, &words);
    println!(
        "NBD2 SELFCHECK-OK words={} half0o4736={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4736) as usize)
    );
    for (a, l) in [
        (0o000000u16, 0o000000u16),
        (0o037776, 0o077777),
        (0o040000, 0o000001),
        (0o077777, 0o000002),
    ] {
        let mut c = win(0o6, 0o3610, &words);
        let half = c.read(0o4736);
        c.write(REG_A as usize, a);
        c.write(REG_L as usize, l);
        let m = nbd2(a, l, half);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NBD2 A={} L={} -> A'={} L'={} Z={} steps={}",
            o(a as usize), o(l as usize), o(m.a as usize), o(m.l as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NBD2 A a={a:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "NBD2 L a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "NBD2 Z a={a:o}");
    }
    let mut c = win(0o6, 0o3610, &words);
    pin(&mut c, 0o3614, 0o000006); // NBD3 EXTEND landing, NEVER executed
}

#[test]
fn drftsub2_diff() {
    // DRFTSUB2 @b6:0o3502 (ALIAS-ONLY shared with Comanche NEGONE) — CAF
    // TWO(0o4752) / AD BUF(0o130) / XCH BUF / INDEX A / CCS GCOMP(fold
    // 0o1471+old BUF) / TCF +2(0o3511) / TC BUF+1(0o131) / MASK
    // COMPCHK(0o3561 windowed ROM) / CCS A / TS GCOMPSW(0o1477) / TC
    // BUF+1. The computed TC target cell 0o131 is the post-XCH BUF cell
    // (data): landed on raw, NEVER executed.
    let words = [
        0o034752u16, 0o060130, 0o056130, 0o050000, 0o011471, 0o013511, 0o000131, 0o073561,
        0o010000, 0o055477, 0o000131,
    ];
    let mut chk = win(0o6, 0o3502, &words);
    println!(
        "DRFTSUB2 SELFCHECK-OK words={} two0o4752={} compchk0o3561={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4752) as usize),
        o(chk.read(0o3561) as usize)
    );
    for (buf, g, gcell_off) in [
        (0o00000u16, 0o000000u16, 0o1471usize),  // CCS +0: first TC leg
        (0o00000, 0o000001, 0o1471),             // CCS +: TCF +2
        (0o00001, 0o000001, 0o1472),             // fold shifts the GCOMP cell
        (0o00000, 0o077777, 0o1471),             // CCS -0: skip 3, MASK dead
        (0o00000, 0o040000, 0o1471),             // CCS -: MASK + CCS A + TS
        (0o00000, 0o077776, 0o1471),             // MASK -> 0: TS skipped
        (0o077777, 0o000001, 0o1471),            // -0 A raw: stock IndexValue = OverflowCorrected(A) = 0o77777 (:2851-2862), fold lands 0o1471 (sw-114 stock INDEX fold; old s15_add raw pass -> 0o1470 was the ragc quirk)
    ] {
        let mut c = win(0o6, 0o3502, &words);
        let two = c.read(0o4752);
        let compchk = c.read(0o3561);
        c.write(0o130, buf);
        c.write(gcell_off, g);
        let m = drftsub2(two, buf, c.read(gcell_off), compchk);
        assert_eq!(usize::from(m.fold & 0o7777), gcell_off, "DRFTSUB2 fold cell base");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DRFTSUB2 buf={} g@{}={} -> buf'={} A'={} GCOMPSW'={} set={} Q={} Z={} steps={}",
            o(buf as usize), o(gcell_off), o(g as usize), o(m.buf as usize), o(m.a as usize),
            o(m.gcompsw as usize), m.gcompsw_set, o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o130) as usize), o(m.buf as usize), "DRFTSUB2 BUF buf={buf:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DRFTSUB2 A buf={buf:o} g={g:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DRFTSUB2 Z buf={buf:o} g={g:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "DRFTSUB2 Q buf={buf:o} g={g:o}");
        if m.gcompsw_set {
            assert_eq!(o(c.read(0o1477) as usize), o(m.gcompsw as usize), "DRFTSUB2 GCOMPSW");
        }
        // BUF+1 (cell 0o131) is the computed TC target: landed on raw,
        // NEVER executed — it must stay whatever the harness left there.
        assert_eq!(o(c.read(0o131) as usize), "0o000000/0x0000", "DRFTSUB2 TC target untouched");
    }
}
