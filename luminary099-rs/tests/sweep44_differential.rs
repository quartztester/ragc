//! sw-43 real-logic tier batch 13: eight self-contained LUMINARY131 roots
//! (TRYGTS b17, GCOMPZER b6, LOWFCOLD b31, CON1+ONEORTWO b2, DAPIDLER b20
//! x3), stepped step-by-step against the ragc engine, differential vs the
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

fn pin(c: &mut AgcCpu<'static>, cell: usize, want: u16) {
    assert_eq!(c.read(cell), want, "PIN {} want {}", o(cell), o(want as usize));
}

#[test]
fn trygts_diff() {
    // TRYGTS @b17:0o2623 — CAF USEQRJTS / MASK DAPBOOLS(0o111) / CCS A /
    // TCF RCS(0o2141) / CCS ALLOWGTS(window 0o1502) / TCF +2 / TCF RCS /
    // EXTEND / READ CHAN5 / CCS A / TCF CHKINGTS(0o2641).
    let words = [
        0o034736u16, 0o070111, 0o010000, 0o012141, 0o011502, 0o012632, 0o012141, 0o000006,
        0o000005, 0o010000, 0o012641,
    ];
    let mut chk = win(0o17, 0o2623, &words);
    pin(&mut chk, 0o2141, 0o034755); // RCS head (landing, never executed)
    pin(&mut chk, 0o2636, 0o000006); // GOTOGTS head (landing)
    pin(&mut chk, 0o2641, 0o011632); // CHKINGTS head (landing)
    println!(
        "TRYGTS SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    // (db seed, ALLOWGTS seed, CHAN5 seed, steps, Z')
    for (db, al, ch5, steps, zt) in [
        (0o077777u16, 0o000001u16, 0o000001u16, 4usize, 0o2141usize), // CCS A pos -> TCF RCS
        (0o000000, 0o000001, 0o000001, 9, 0o2641), // ALLOWGTS pos -> TCF+2 -> READ 1 -> CHKINGTS
        (0o000000, 0o077777, 0o000001, 5, 0o000005), // -0 cell -> READ raw TC quirk
        (0o000000, 0o040001, 0o000000, 7, 0o2636), // READ 0 -> CCS A zero -> GOTOGTS fall
    ] {
        let mut c = win(0o17, 0o2623, &words);
        c.write(0o111, db);
        c.write(0o1502, al);
        c.write_io(5, ch5);
        let useqr = c.read(0o4736);
        let db_live = c.read(0o111);
        let al_live = c.read(0o1502);
        let m = trygts(useqr, db_live, al_live, c.read_io(5));
        for _ in 0..steps {
            c.step();
        }
        println!(
            "TRYGTS db={} al_live={} ch5={} -> A'={} Q'={} Z'={} steps={} (want Z'={})",
            o(db_live as usize),
            o(al_live as usize),
            o(ch5 as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(zt)
        );
        assert_eq!(m.steps as usize, steps, "TRYGTS steps db={db:o} al={al:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "TRYGTS A db={db:o} al={al:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "TRYGTS Q db={db:o} al={al:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "TRYGTS Z db={db:o} al={al:o}");
    }
}

#[test]
fn gcompzer_diff() {
    // GCOMPZER @b6:0o3707 — CAF LGCOMP(0o3537) / XCH EBANK / TS MODE /
    // CAF ZERO / 7x TS (GCOMPSW 0o1477, GCOMP 0o1471..0o1476) / TCF IRIG1.
    let words = [
        0o033537u16, 0o056003, 0o054163, 0o034755, 0o055477, 0o055471, 0o055472, 0o055473,
        0o055474, 0o055475, 0o055476, 0o013361,
    ];
    let mut chk = win(0o6, 0o3707, &words);
    pin(&mut chk, 0o3361, 0o030163); // IRIG1 head (landing, EBANK restore)
    let mut c = win(0o6, 0o3707, &words);
    for s in [0o1412u16, 0o1471, 0o1472, 0o1473, 0o1474, 0o1475, 0o1476, 0o1477] {
        c.write(s as usize, 0o12345); // poison the slots the root zeroes
    }
    let lg = c.read(0o3537);
    let eb_old = c.read(3);
    let zero = c.read(0o4755);
    println!(
        "GCOMPZER SELFCHECK-OK LGCOMP={} ZERO={} EB={} -> pin IRIG1={}",
        o(lg as usize),
        o(zero as usize),
        o(eb_old as usize),
        o(0o030163)
    );
    let m = gcompzer(lg, eb_old, zero, 6);
    for _ in 0..12 {
        c.step();
    }
    println!(
        "GCOMPZER -> A'={} Q'={} Z'={} steps={} MODE'={} sw'={} g0'={} g5'={} EB'={} BB'={}",
        o(m.a as usize),
        o(m.q as usize),
        o(m.z as usize),
        m.steps,
        o(m.mode as usize),
        o(m.gcomp_sw as usize),
        o(m.gcomp0 as usize),
        o(m.gcomp5 as usize),
        o(m.eb_cell as usize),
        o(m.bb_cell as usize)
    );
    assert_eq!(m.steps, 12);
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "GCOMPZER A");
    assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "GCOMPZER Q");
    assert_eq!(o(c.read(REG_Z) as usize), o(0o3361), "GCOMPZER Z");
    assert_eq!(o(c.read(0o163) as usize), o(m.mode as usize), "GCOMPZER MODE");
    assert_eq!(o(c.read(0o1477) as usize), o(m.gcomp_sw as usize), "GCOMPZER GCOMPSW");
    assert_eq!(o(c.read(0o1471) as usize), o(m.gcomp0 as usize), "GCOMPZER GCOMP");
    assert_eq!(o(c.read(0o1476) as usize), o(m.gcomp5 as usize), "GCOMPZER GCOMP+5");
    assert_eq!(o(c.read(3) as usize), o(m.eb_cell as usize), "GCOMPZER EB cell");
    assert_eq!(o(c.read(6) as usize), o(m.bb_cell as usize), "GCOMPZER BB cell");
}

#[test]
fn lowfcold_diff() {
    // LOWFCOLD @b31:0o2231 — CS H*GHCR*T(0o131) / AD FCODD(0o1465) /
    // EXTEND / BZMF DOPIF(0o2241) / CA FMAXPOS(win 0o2003) [FLATOUT1 0o2236].
    let words = [0o040131u16, 0o061465, 0o000006, 0o062241, 0o032003];
    let mut chk = win(0o31, 0o2231, &words);
    pin(&mut chk, 0o2241, 0o003677); // DOPIF head (landing)
    pin(&mut chk, 0o2236, 0o053466); // FLATOUT1 head (landing)
    println!("LOWFCOLD SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    for (h, f, steps, zt) in [
        (0o000001u16, 0o000001u16, 4usize, 0o2241usize), // -1 + 1 = -0 -> BZMF takes
        (0o000001, 0o077776, 4, 0o2241),                 // -1 + -1 = -3 -> takes
        (0o177777, 0o000000, 4, 0o2241),                 // !(-0)=0 + 0 = 0 -> takes
        (0o040001, 0o000001, 5, 0o2236),                 // positive -> CA FMAXPOS
        (0o040001, 0o077776, 5, 0o2236),                 // positive -> CA FMAXPOS
    ] {
        let mut c = win(0o31, 0o2231, &words);
        c.write(0o131, h);
        c.write(0o1465, f);
        let (hl, fl) = (c.read(0o131), c.read(0o1465));
        let fmp = c.read(0o2003);
        let m = lowfcold(hl, fl, fmp);
        for _ in 0..steps {
            c.step();
        }
        println!(
            "LOWFCOLD h={} f={} FMAXPOS={} -> A'={} Q'={} Z'={} steps={}",
            o(hl as usize),
            o(fl as usize),
            o(fmp as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps
        );
        assert_eq!(m.steps as usize, steps, "LOWFCOLD steps h={h:o} f={f:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LOWFCOLD A h={h:o} f={f:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "LOWFCOLD Q h={h:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "LOWFCOLD Z h={h:o} f={f:o}");
    }
}

#[test]
fn con1_diff() {
    // CON1 @b2:0o5405 — CA TEMPP(0o62) / MASK BIT8 / CCS A / TCF GETNEWNM /
    // CA Q / TS TEMPNM(0o63) / CA BB / EXTEND / ROR SUPERBNK /
    // TS TEMPBB(0o64) [TOCON2 0o5417].
    let words = [
        0o030062u16, 0o074744, 0o010000, 0o015427, 0o030002, 0o054063, 0o030006, 0o000006,
        0o004007, 0o054064,
    ];
    let mut chk = win(0, 0o5405, &words);
    pin(&mut chk, 0o5427, 0o000006); // GETNEWNM head (landing)
    pin(&mut chk, 0o5417, 0o035422); // TOCON2 head (landing)
    println!("CON1 SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    // (TEMPP, Q, BB, io7, steps, Z')
    for (tp, q, bb, io7, steps, zt) in [
        (0o077777u16, 0o000123u16, 0o030017u16, 0o000100u16, 4usize, 0o5427usize),
        (0o000001, 0o012345, 0o000006, 0o000001, 9, 0o5417), // full run
        (0o000001, 0o177777, 0o000000, 0o000000, 9, 0o5417), // Q -0 raw -> TEMPNM 0o77777
        (0o000001, 0o000377, 0o040001, 0o000100, 9, 0o5417), // negative BB -> ROR se path
    ] {
        let mut c = win(0, 0o5405, &words);
        c.write(0o62, tp);
        c.write(REG_Q as usize, q);
        c.write(6, bb);
        c.write_io(7, io7);
        let (tpl, iol, bbl) = (c.read(0o62), c.read_io(7), c.read(6));
        let qr = c.read(REG_Q as usize);
        let bit8 = c.read(0o4744);
        let m = con1(tpl, bit8, qr, bbl, iol);
        for _ in 0..steps {
            c.step();
        }
        println!(
            "CON1 tp={} q={} bb_live={} io7_live={} -> A'={} Q'={} Z'={} steps={} nm'={} bb'={}",
            o(tpl as usize),
            o(qr as usize),
            o(bbl as usize),
            o(iol as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(m.nm as usize),
            o(m.bb as usize)
        );
        assert_eq!(m.steps as usize, steps, "CON1 steps tp={tp:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CON1 A tp={tp:o} q={q:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "CON1 Q tp={tp:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "CON1 Z tp={tp:o}");
        if steps == 9 {
            assert_eq!(o(c.read(0o63) as usize), o(m.nm as usize), "CON1 TEMPNM q={q:o}");
            assert_eq!(o(c.read(0o64) as usize), o(m.bb as usize), "CON1 TEMPBB bb={bb:o}");
        }
    }
}

#[test]
fn oneortwo_diff() {
    // ONEORTWO @b2:0o5370 — LXCH TEMPBBCN(0o73) / LXCH BBANK /
    // LXCH TEMPBBCN / MASK OCT14000 / CCS A / TCF CHECKB / CA TEMPP /
    // MASK BIT7 / CCS A / TCF GETPRIO [TOCON2 0o5403].
    let words = [
        0o022073u16, 0o022006, 0o022073, 0o075024, 0o010000, 0o017753, 0o030062, 0o074745,
        0o010000, 0o015423,
    ];
    let mut chk = win(0, 0o5370, &words);
    pin(&mut chk, 0o7753, 0o074740); // CHECKB head (landing)
    pin(&mut chk, 0o5423, 0o050002); // GETPRIO head (landing)
    pin(&mut chk, 0o5402, 0o050061); // TOCON2 INDEX TEMPG head (landing)
    println!("ONEORTWO SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    // (A, L, C(0o73), BB, TEMPP, steps, Z')
    for (a, l, t73, bb, tp, steps, zt) in [
        (0o077777u16, 0o000001u16, 0o000025u16, 0o030017u16, 0o000001u16, 6usize, 0o7753usize),
        (0o000001, 0o000002, 0o000003, 0o000001, 0o000001, 8, 0o5402), // BIT7 clear
        (0o000001, 0o000002, 0o000003, 0o000001, 0o000100, 9, 0o5423), // BIT7 set -> GETPRIO
    ] {
        let mut c = win(0, 0o5370, &words);
        c.write(REG_A as usize, a);
        c.write(REG_L as usize, l);
        c.write(0o73, t73);
        c.write(6, bb);
        c.write(0o62, tp);
        let (al, ll, t73l, bbl, tpl) = (
            c.read(REG_A as usize),
            c.read(REG_L as usize),
            c.read(0o73),
            c.read(6),
            c.read(0o62),
        );
        let (oct14, bit7) = (c.read(0o5024), c.read(0o4745));
        let m = oneortwo(al, ll, t73l, bbl, tpl, oct14, bit7);
        for _ in 0..steps {
            c.step();
        }
        println!(
            "ONEORTWO a={} l={} t73={} bb_live={} tempp={} -> A'={} L'={} Q'={} Z'={} steps={} t73'={} EB'={} FB'={} BB'={}",
            o(al as usize),
            o(ll as usize),
            o(t73l as usize),
            o(bbl as usize),
            o(tpl as usize),
            o(m.a as usize),
            o(m.l as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(m.t73 as usize),
            o(m.eb_cell as usize),
            o(m.fb_cell as usize),
            o(m.bb_cell as usize)
        );
        assert_eq!(m.steps as usize, steps, "ONEORTWO steps a={a:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ONEORTWO A a={a:o}");
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "ONEORTWO L a={a:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "ONEORTWO Q a={a:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "ONEORTWO Z a={a:o}");
        assert_eq!(o(c.read(0o73) as usize), o(m.t73 as usize), "ONEORTWO TEMPBBCN a={a:o}");
        assert_eq!(o(c.read(3) as usize), o(m.eb_cell as usize), "ONEORTWO EB a={a:o}");
        assert_eq!(o(c.read(4) as usize), o(m.fb_cell as usize), "ONEORTWO FB a={a:o}");
        assert_eq!(o(c.read(6) as usize), o(m.bb_cell as usize), "ONEORTWO BB a={a:o}");
    }
}

#[test]
fn needler_diff() {
    // NEEDLER @b20:0o2336 — CA RCSFLAGS(0o1262) / MASK SIX / EXTEND /
    // BZF NEEDLES3 / MASK BIT3 / EXTEND / BZF NEEDLER2 / CS BIT6 /
    // EXTEND / WAND CHAN12 [NEEDLE11 0o2350].
    let words = [
        0o031262u16, 0o076245, 0o000006, 0o012376, 0o074751, 0o000006, 0o012367, 0o044746,
        0o000006, 0o003012,
    ];
    let mut chk = win(0o20, 0o2336, &words);
    pin(&mut chk, 0o2376, 0o034746); // NEEDLES3 head (landing)
    pin(&mut chk, 0o2367, 0o034746); // NEEDLER2 head (landing)
    pin(&mut chk, 0o2350, 0o044755); // NEEDLE11 head CS ZERO (landing)
    println!("NEEDLER SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    let (six, bit3, bit6) = (chk.read(0o6245), chk.read(0o4751), chk.read(0o4746));
    // (RCSFLAGS, steps, Z')
    for (rcs, steps, zt) in [
        (0o000000u16, 4usize, 0o2376usize),  // SIX mask zero -> NEEDLES3
        (0o000010, 4, 0o2376),               // SIX mask zero -> NEEDLES3
        (0o000004, 10, 0o2350),              // both bits -> WAND leg
        (0o000006, 10, 0o2350),              // both bits -> WAND leg
    ] {
        let mut c = win(0o20, 0o2336, &words);
        c.write(0o1262, rcs);
        c.write_io(0o12, 0o000007);
        let (rcsl, chl) = (c.read(0o1262), c.read_io(0o12));
        let m = needler(rcsl, chl, six, bit3, bit6);
        for _ in 0..steps {
            c.step();
        }
        println!(
            "NEEDLER rcs={} ch={} -> A'={} Q'={} Z'={} steps={} ch12'={}",
            o(rcsl as usize),
            o(chl as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(m.ch as usize)
        );
        assert_eq!(m.steps as usize, steps, "NEEDLER steps rcs={rcs:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NEEDLER A rcs={rcs:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NEEDLER Q rcs={rcs:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "NEEDLER Z rcs={rcs:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.ch as usize), "NEEDLER CHAN12 rcs={rcs:o}");
    }
}

#[test]
fn needler2_diff() {
    // NEEDLER2 @b20:0o2367 — CAF BIT6 / EXTEND / WOR CHAN12 / CS SIX /
    // MASK RCSFLAGS / TS RCSFLAGS / TCF RETNMORE.
    let words = [0o034746u16, 0o000006, 0o005012, 0o046245, 0o071262, 0o055262, 0o012456];
    let mut chk = win(0o20, 0o2367, &words);
    pin(&mut chk, 0o2456, 0o000006); // RETNMORE EXTEND head (landing)
    println!("NEEDLER2 SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    let (bit6, six) = (chk.read(0o4746), chk.read(0o6245));
    for (rcs, ch) in [(0o077777u16, 0o077777u16), (0o000006, 0o077777)] {
        let mut c = win(0o20, 0o2367, &words);
        c.write(0o1262, rcs);
        c.write_io(0o12, ch);
        let (rcsl, chl) = (c.read(0o1262), c.read_io(0o12));
        let m = needler2(bit6, chl, six, rcsl);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "NEEDLER2 rcs={} ch={} -> A'={} Q'={} Z'={} steps={} ch12'={} rcs'={}",
            o(rcsl as usize),
            o(chl as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(m.ch as usize),
            o(m.rcs as usize)
        );
        assert_eq!(m.steps, 7);
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NEEDLER2 A rcs={rcs:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NEEDLER2 Q rcs={rcs:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(0o2456), "NEEDLER2 Z rcs={rcs:o}");
        assert_eq!(o(c.read_io(0o12) as usize), o(m.ch as usize), "NEEDLER2 CHAN12 rcs={rcs:o}");
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcs as usize), "NEEDLER2 RCSFLAGS rcs={rcs:o}");
    }
}

#[test]
fn needles3_diff() {
    // NEEDLES3 @b20:0o2376 — CAF BIT6 / EXTEND / RAND CHAN12 / CCS A /
    // TCF NEEDLES / CS RCSFLAGS / MASK BIT3 / ADS RCSFLAGS / TCF RETNMORE.
    let words = [
        0o034746u16, 0o000006, 0o002012, 0o010000, 0o012407, 0o041262, 0o074751, 0o027262,
        0o012456,
    ];
    let mut chk = win(0o20, 0o2376, &words);
    pin(&mut chk, 0o2407, 0o034752); // NEEDLES head (landing)
    pin(&mut chk, 0o2456, 0o000006); // RETNMORE head (landing)
    println!("NEEDLES3 SELFCHECK-OK words={}", words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","));
    let (bit6, bit3) = (chk.read(0o4746), chk.read(0o4751));
    for (rcs, ch, steps, zt) in [
        (0o000000u16, 0o000000u16, 8usize, 0o2456usize), // RAND zero -> init tail
        (0o000000, 0o077777, 5, 0o2407),                 // counters enabled -> NEEDLES
    ] {
        let mut c = win(0o20, 0o2376, &words);
        c.write(0o1262, rcs);
        c.write_io(0o12, ch);
        let (rcsl, chl) = (c.read(0o1262), c.read_io(0o12));
        let m = needles3(bit6, chl, rcsl, bit3);
        for _ in 0..steps {
            c.step();
        }
        println!(
            "NEEDLES3 rcs={} ch={} -> A'={} Q'={} Z'={} steps={} rcs'={}",
            o(rcsl as usize),
            o(chl as usize),
            o(m.a as usize),
            o(m.q as usize),
            o(m.z as usize),
            m.steps,
            o(m.rcs as usize)
        );
        assert_eq!(m.steps as usize, steps, "NEEDLES3 steps ch={ch:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "NEEDLES3 A ch={ch:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "NEEDLES3 Q ch={ch:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(zt), "NEEDLES3 Z ch={ch:o}");
        assert_eq!(o(c.read(0o1262) as usize), o(m.rcs as usize), "NEEDLES3 RCSFLAGS ch={ch:o}");
    }
}
