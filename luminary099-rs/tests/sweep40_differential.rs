//! sw-40 real-logic tier batch 9: eight self-contained LUMINARY131 roots
//! (KALCMANU b22 + AOSTASK b20 + IMU b37 + ALARM_AND_ABORT /
//! SERVICE_ROUTINES fixed bank), stepped step-by-step against the ragc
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

/// Fixed-bank-2 root: no FBANK needed, SELFCHECK at the raw cell.
fn fixed2(entry: u16, words: &[u16]) -> AgcCpu<'static> {
    let mut c = cpu();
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
fn endroll_diff() {
    // ENDROLL @b22:0o3226 — CA CPHI(0o321) / TS CDUXD(0o1634) / CAF
    // ZERO(0o4755 live) / TS OMEGAPD(0o1642) / TS DELDCDU(0o1637) / TS
    // DELPEROR(0o1274); fall into 0o3234 (CA CDUXD, pinned).
    let words = [0o030321u16, 0o055634, 0o034755, 0o055642, 0o055637, 0o055274];
    let mut chk = win(0o22, 0o3226, &words);
    println!(
        "ENDROLL SELFCHECK-OK words={} pool0o4755={} land0o3234={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4755) as usize),
        o(chk.read(0o3234) as usize)
    );
    for cphi in [0o01234u16, 0o70000] {
        let mut c = win(0o22, 0o3226, &words);
        c.write(0o321, cphi);
        let zero = c.read(0o4755);
        let m = endroll(c.read(0o321), zero);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ENDROLL CPHI={} P4755={} -> CDUXD'={} zeros'={} A'={} Z={} steps={}",
            o(cphi as usize), o(zero as usize), o(m.cduxd as usize),
            o(m.zero_store as usize), o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1634) as usize), o(m.cduxd as usize), "ENDROLL CDUXD cphi={cphi:o}");
        for cell in [0o1642usize, 0o1637, 0o1274] {
            assert_eq!(o(c.read(cell) as usize), o(m.zero_store as usize), "ENDROLL zero {cell:o}");
        }
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ENDROLL A");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ENDROLL Z");
        pin(&mut c, 0o3234, 0o031306); // landing, NEVER executed
    }
}

#[test]
fn manustop_diff() {
    // MANUSTOP @b22:0o3213 — CAF ZERO(0o4755 live) / TS x6 / CA CPSI(0o323)
    // / TS CDUZD(0o1636) / CA CTHETA(0o322) / TS CDUYD(0o1635); fall into
    // ENDROLL @0o3226 (CA CPHI word pinned).
    let words = [
        0o034755u16, 0o055641, 0o055644, 0o055276, 0o055640, 0o055643, 0o055275, 0o030323,
        0o055636, 0o030322, 0o055635,
    ];
    let mut chk = win(0o22, 0o3213, &words);
    println!(
        "MANUSTOP SELFCHECK-OK words={} land0o3226={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3226) as usize)
    );
    for (cpsi, ctheta) in [(0o03333u16, 0o02222u16), (0o77777, 0o40000)] {
        let mut c = win(0o22, 0o3213, &words);
        c.write(0o323, cpsi);
        c.write(0o322, ctheta);
        let zero = c.read(0o4755);
        let m = manustop(c.read(0o323), c.read(0o322), zero);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "MANUSTOP CPSI={} CTHETA={} -> zeros'={} CDUZD'={} CDUYD'={} A'={} Z={} steps={}",
            o(cpsi as usize), o(ctheta as usize), o(m.zero_store as usize),
            o(m.cduzd as usize), o(m.cduyd as usize), o(m.a as usize),
            o(m.z as usize), m.steps
        );
        for cell in [0o1641usize, 0o1644, 0o1276, 0o1640, 0o1643, 0o1275] {
            assert_eq!(o(c.read(cell) as usize), o(m.zero_store as usize), "MANUSTOP zero {cell:o}");
        }
        assert_eq!(o(c.read(0o1636) as usize), o(m.cduzd as usize), "MANUSTOP CDUZD");
        assert_eq!(o(c.read(0o1635) as usize), o(m.cduyd as usize), "MANUSTOP CDUYD");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "MANUSTOP A");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "MANUSTOP Z");
        pin(&mut c, 0o3226, 0o030321); // ENDROLL entry, NEVER executed
    }
}

#[test]
fn skipdb2_diff() {
    // SKIPDB2 @b20:0o3462 — CA ABSAOS(0o162) / AD 1JACCU(0o1533) / AD
    // 1JACCU / TS ANET(0o157); fall into 0o3466 (TC word 0o003730 pinned).
    // The double AD can leave A in the 01/10 band: the ragc TS then arms
    // (A := +1/-2 raw, store masks the band, PC skips to 0o3467).
    let words = [0o030162u16, 0o061533, 0o061533, 0o054157];
    let mut chk = win(0o20, 0o3462, &words);
    println!(
        "SKIPDB2 SELFCHECK-OK words={} land0o3466={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3466) as usize)
    );
    for (absaos, jac) in [(0o70000u16, 0o03000u16), (0o37777, 0o03000), (0o00001, 0o37777)] {
        let mut c = win(0o20, 0o3462, &words);
        c.write(0o162, absaos);
        c.write(0o1533, jac);
        let m = skipdb2(c.read(0o162), c.read(0o1533));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "SKIPDB2 ABSAOS={} JACCU={} -> ANET'={} A'={} clamp={} Z={} steps={}",
            o(absaos as usize), o(jac as usize), o(m.anet as usize),
            o(m.a as usize), m.clamp, o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o157) as usize), o(m.anet as usize), "SKIPDB2 ANET {absaos:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "SKIPDB2 A {absaos:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "SKIPDB2 Z {absaos:o}");
        pin(&mut c, 0o3466, 0o003730); // landing word, NEVER executed
    }
}

#[test]
fn guess1_diff() {
    // GUESS1 @b37:0o2255 (plain FBANK window, no superbank remap) — CAF
    // POSMAX(0o4733 live) / TS TORQNDX(0o1440) / TS TORQNDX+1 / CA
    // CDUX(0o32: ragc SPECIAL-reg cell, live view) / TS LOSVEC(0o1413) /
    // TC ESTIMS(0o2500 raw land; Q parks own+1).
    let words = [0o034733u16, 0o055440, 0o055441, 0o030032, 0o055413, 0o002500];
    let mut chk = win(0o37, 0o2255, &words);
    println!(
        "GUESS1 SELFCHECK-OK words={} pool0o4733={} special0o32={} land0o2500={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4733) as usize), o(chk.read(0o32) as usize),
        o(chk.read(0o2500) as usize)
    );
    let mut c = win(0o37, 0o2255, &words);
    let (posmax, cdux) = (c.read(0o4733), c.read(0o32));
    let m = guess1(posmax, cdux);
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "GUESS1 P4733={} CDUX={} -> TORQNDX'={} LOSVEC'={} A'={} Q={} Z={} steps={}",
        o(posmax as usize), o(cdux as usize), o(m.torqndx as usize),
        o(m.losvec as usize), o(m.a as usize), o(m.q as usize),
        o(m.z as usize), m.steps
    );
    assert_eq!(o(c.read(0o1440) as usize), o(m.torqndx as usize), "GUESS1 TORQNDX");
    assert_eq!(o(c.read(0o1441) as usize), o(m.torqndx as usize), "GUESS1 TORQNDX+1");
    assert_eq!(o(c.read(0o1413) as usize), o(m.losvec as usize), "GUESS1 LOSVEC");
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GUESS1 A");
    assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "GUESS1 Q");
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "GUESS1 Z");
    pin(&mut c, 0o2500, 0o000004); // ESTIMS entry (INHINT), NEVER executed
}

#[test]
fn abort2_diff() {
    // ABORT2 @fixed2:0o5644 — TS ALMCADR(0o1363) / INDEX Q(one-shot) /
    // CAF 0 / TC BORTENT(0o5574 raw land, Q parks own+1 = 0o5650).
    let words = [0o055363u16, 0o050002, 0o030000, 0o005574];
    let mut chk = fixed2(0o5644, &words);
    println!(
        "ABORT2 SELFCHECK-OK words={} land0o5574={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5574) as usize)
    );
    // (a_seed, q, seed folded cell or none)
    for (a_seed, q, fold) in [(0o01234u16, 0o61u16, Some(0o6661u16)), (0o40000, 0o61, None), (0o104000, 0o61, None)] {
        let mut c = fixed2(0o5644, &words);
        c.write(REG_A, a_seed);
        c.write(REG_Q, q);
        if let Some(w) = fold {
            c.write(0o61, w);
        }
        let fw = c.read((q & 0o7777) as usize);
        let m = abort2(a_seed, c.read(REG_Q), fw);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ABORT2 A={} Q={} -> ALMCADR'={} fold={} A'={} Q'={} Z={} steps={}",
            o(a_seed as usize), o(q as usize), o(m.almcadr as usize),
            o(m.fold_cell as usize), o(m.a as usize), o(m.q as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o1363) as usize), o(m.almcadr as usize), "ABORT2 ALMCADR {a_seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ABORT2 A {a_seed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "ABORT2 Q {a_seed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ABORT2 Z {a_seed:o}");
        pin(&mut c, 0o5574, 0o054001); // BORTENT entry (CS A), NEVER executed
        if let Some(w) = fold {
            pin(&mut c, 0o61, w); // folded CA reads only, cell untouched
        }
    }
}

#[test]
fn bothabrt_diff() {
    // BOTHABRT @fixed2:0o5711 — TS ITEMP1(0o61) / INDEX Q(one-shot) /
    // CAF 0 / TS L(0o1) / TCF CHKFAIL1(0o5603 raw land, no park).
    let words = [0o054061u16, 0o050002, 0o030000, 0o054001, 0o015603];
    let mut chk = fixed2(0o5711, &words);
    println!(
        "BOTHABRT SELFCHECK-OK words={} land0o5603={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5603) as usize)
    );
    for (a_seed, q, fold) in [(0o02460u16, 0o62u16, Some(0o4321u16)), (0o40000, 0o62, None)] {
        let mut c = fixed2(0o5711, &words);
        c.write(REG_A, a_seed);
        c.write(REG_Q, q);
        if let Some(w) = fold {
            c.write(0o62, w);
        }
        let fw = c.read((q & 0o7777) as usize);
        let m = bothabrt(a_seed, c.read(REG_Q), fw);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "BOTHABRT A={} Q={} -> ITEMP1'={} fold={} A'={} L'={} Z={} steps={}",
            o(a_seed as usize), o(q as usize), o(m.itemp1 as usize),
            o(m.fold_cell as usize), o(m.a as usize), o(m.l as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o61) as usize), o(m.itemp1 as usize), "BOTHABRT ITEMP1 {a_seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "BOTHABRT A {a_seed:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "BOTHABRT L {a_seed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "BOTHABRT Z {a_seed:o}");
        pin(&mut c, 0o5603, 0o010375); // CHKFAIL1 entry, NEVER executed
        if let Some(w) = fold {
            pin(&mut c, 0o62, w); // folded CA reads only
        }
    }
}

#[test]
fn whimper_diff() {
    // WHIMPER @fixed2:0o5634 — CA TWO(0o4752 live) / AD Z(live PC cell 5,
    // own+1 = 0o5636 during the AD) / TS BRUPT(0o17) / RESUME (PC :=
    // C(0o15)-1 masked 0o7777). Dead tail TC POSTJUMP/CADR ENEMA pinned.
    let words = [0o034752u16, 0o060005, 0o054017, 0o050017];
    let mut chk = fixed2(0o5634, &words);
    println!(
        "WHIMPER SELFCHECK-OK words={} pool0o4752={} land0o4635={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4752) as usize), o(chk.read(0o4635) as usize)
    );
    for (zrupt, land, land_word) in [(0o04636u16, 0o04635usize, Some(0o056002u16)), (0o00000, 0o07777, None)] {
        let mut c = fixed2(0o5634, &words);
        c.write(0o15, zrupt); // REG_PC_SHADOW = cell 0o15 (13 decimal)
        let two = c.read(0o4752);
        let m = whimper(two, c.read(0o15));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "WHIMPER ZRUPT={} P4752={} -> BRUPT'={} A'={} Z={} steps={}",
            o(zrupt as usize), o(two as usize), o(m.brupt as usize),
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o17) as usize), o(m.brupt as usize), "WHIMPER BRUPT {zrupt:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "WHIMPER A");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "WHIMPER Z {zrupt:o}");
        assert_eq!(m.z as usize, land, "WHIMPER landing");
        if let Some(w) = land_word {
            pin(&mut c, land, w); // POSTJUMP entry, NEVER executed
        }
    }
}

#[test]
fn comflag_diff() {
    // COMFLAG @fixed2:0o5511 — INDEX ITEMP1(0o61, one-shot) / TS
    // FLAGWRD0+idx(11-bit kaddr) / LXCH ITEMP3(0o63) / RELINT / TC L
    // (Q parks own+1 = 0o5516, Z raw-lands the L register cell 0o1).
    let words = [0o050061u16, 0o054074, 0o022063, 0o000003, 0o000001];
    let mut chk = fixed2(0o5511, &words);
    println!(
        "COMFLAG SELFCHECK-OK words={} cell0o114={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o114) as usize)
    );
    // (a_seed, idx seed at 0o61, L seed, ITEMP3 seed)
    for (a_seed, idx, l_seed, itemp3) in
        [(0o01111u16, 0o20u16, 0o0777u16, 0o3333u16), (0o40000, 0o20, 0o0777, 0o3333)]
    {
        let mut c = fixed2(0o5511, &words);
        c.write(REG_A, a_seed);
        c.write(0o61, idx);
        c.write(REG_L, l_seed);
        c.write(0o63, itemp3);
        let m = comflag(c.read(0o61), a_seed, c.read(REG_L), c.read(0o63));
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "COMFLAG A={} IDX={} L={} ITEMP3={} -> cell{:04o}'={} L'={} ITEMP3'={} A'={} Q={} Z={} steps={}",
            o(a_seed as usize), o(idx as usize), o(l_seed as usize), o(itemp3 as usize),
            m.fold_cell, o(m.store as usize), o(m.l as usize), o(m.itemp3 as usize), o(m.a as usize),
            o(m.q as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(m.fold_cell as usize) as usize), o(m.store as usize), "COMFLAG store {a_seed:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "COMFLAG L {a_seed:o}");
        assert_eq!(o(c.read(0o63) as usize), o(m.itemp3 as usize), "COMFLAG ITEMP3 {a_seed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "COMFLAG A {a_seed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "COMFLAG Q");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "COMFLAG Z {a_seed:o}");
        pin(&mut c, 0o61, idx); // INDEX reads only
    }
}
