//! sw-41 real-logic tier batch 10: seven self-contained LUMINARY131 roots
//! (IMU_MODE_SWITCHING b7 x2 + LANDING_ANALOG_DISPLAYS b21 + AOSTASK b20 +
//! EXECUTIVE fixed2 + IMU_COMPENSATION b6 + POWERED_FLIGHT b23), stepped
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
fn coarserr_diff() {
    // COARSERR @b7:0o3101 — AD COARSTOL(0o3107 live window cell, rope word
    // 0o77511 -> se 0o177511) / EXTEND / BZMF CORSCHK2(0o3076) / TC
    // ALARM(0o5567, parks own+1=0o3105 in Q).
    let words = [0o063107u16, 0o000006, 0o063076, 0o005567];
    let mut chk = win(0o7, 0o3101, &words);
    println!(
        "COARSERR SELFCHECK-OK words={} tol0o3107={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3107) as usize)
    );
    for aseed in [0o000001u16, 0o000266, 0o077777] {
        let mut c = win(0o7, 0o3101, &words);
        let tol = c.read(0o3107);
        c.write(REG_A as usize, aseed);
        let m = coarserr(aseed, tol);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "COARSERR A={} tol={} -> A'={} Q={} Z={} branch={} steps={}",
            o(aseed as usize), o(tol as usize), o(m.a as usize), o(m.q as usize),
            o(m.z as usize), m.branch, m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "COARSERR A a={aseed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), o(m.q as usize), "COARSERR Q a={aseed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "COARSERR Z a={aseed:o}");
    }
    let c = win(0o7, 0o3101, &words);
    let mut c = c;
    pin(&mut c, 0o3076, 0o010061); // CORSCHK2 landing, NEVER executed
    pin(&mut c, 0o5567, 0o000004); // ALARM entry, NEVER executed
}

#[test]
fn latvpos_diff() {
    // LATVPOS @b21:0o2760 — INDEX ITEMP5(0o65) / CS LATVEL(word k=0o1700,
    // symtab 0o3700 is NOT the k field) / EXTEND / BZMF LVMINLM(0o3017) /
    // TCF +5 -> 0o2771. Positive/zero cells branch (CS complements them
    // negative or to -0); strictly negative cells fall through.
    let words = [0o050065u16, 0o041700, 0o000006, 0o063017, 0o012771];
    let mut chk = win(0o21, 0o2760, &words);
    println!(
        "LATVPOS SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    let idx = 0o20u16;
    for cell in [0o12345u16, 0o40000, 0o77777, 0o000000] {
        let mut c = win(0o21, 0o2760, &words);
        c.write(0o65, idx);
        let m = latvpos(idx, cell);
        c.write(m.fold_cell as usize, cell);
        assert_eq!(m.fold_cell, 0o1720, "LATVPOS fold");
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "LATVPOS cell={} fold={} -> A'={} Z={} branch={} steps={}",
            o(cell as usize), o(m.fold_cell as usize), o(m.a as usize),
            o(m.z as usize), m.branch, m.steps
        );
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "LATVPOS A cell={cell:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "LATVPOS Z cell={cell:o}");
        assert_eq!(o(c.read(REG_Q) as usize), "0o000000/0x0000", "LATVPOS no Q park");
    }
    let mut c = win(0o21, 0o2760, &words);
    pin(&mut c, 0o3017, 0o050065); // LVMINLM landing, NEVER executed
    pin(&mut c, 0o2771, 0o050065); // TCF +5 landing, NEVER executed
}

#[test]
fn dbone_diff() {
    // DBONE @b20:0o3371 — INDEX SIGNAOS(0o163) / TS DBB1(0o143) / CA
    // DBVAL2(0o114) / INDEX -SIGNAOS(0o164) / TS DBB3(0o146), falls into
    // 0o3376. Raw-A entry: armed TS clamp skips the CA (4 steps, both
    // stores on the clamp path). Folds: (0o54143+C(0o163))&0o1777,
    // (0o54146+C(0o164))&0o1777 (-0 identity through the ones-complement add).
    let words = [0o050163u16, 0o054143, 0o030114, 0o050164, 0o054146];
    let mut chk = win(0o20, 0o3371, &words);
    println!(
        "DBONE SELFCHECK-OK words={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(",")
    );
    for aseed in [0o10000u16, 0o40000, 0o77777] {
        let mut c = win(0o20, 0o3371, &words);
        c.write(0o163, 0o00001);
        c.write(0o164, 0o77777);
        c.write(0o114, 0o12345);
        c.write(0o144, 0o55555); // DBB1+1 fold target (pre-poison)
        c.write(0o146, 0o44444); // DBB3-0 fold target
        c.write(REG_A as usize, aseed);
        let m = dbone(aseed, 0o00001, 0o77777, 0o12345);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "DBONE A={} -> store1={}@{} store2={}@{} A'={} Z={} clamp={} steps={}",
            o(aseed as usize), o(m.store1 as usize), o(m.fold1 as usize),
            o(m.store2 as usize), o(m.fold2 as usize), o(m.a as usize),
            o(m.z as usize), m.clamp, m.steps
        );
        assert_eq!(m.fold1, 0o144, "DBONE fold1");
        assert_eq!(m.fold2, 0o146, "DBONE fold2");
        assert_eq!(o(c.read(0o144) as usize), o(m.store1 as usize), "DBONE store1 a={aseed:o}");
        assert_eq!(o(c.read(0o146) as usize), o(m.store2 as usize), "DBONE store2 a={aseed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "DBONE A a={aseed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "DBONE Z a={aseed:o}");
    }
    let mut c = win(0o20, 0o3371, &words);
    pin(&mut c, 0o3376, 0o030162); // landing, NEVER executed
}

#[test]
fn chang2_diff() {
    // CHANG2 @fixed2:0o5126 — CS LOC(0o164) / TS L(0o1) / CAF
    // EXECBANK(0o5163 live, rope word 0o2602) / TS BBANK(0o6 port: FB
    // cell4 := store&0x7C00, EB cell3 := (store&7)<<8) / TCF CHANJOB-1 ->
    // 0o2706 read through the NEW bank-1 window (word 0o30165).
    let words = [0o040164u16, 0o054001, 0o035163, 0o054006, 0o012706];
    let mut chk = fixed2(0o5126, &words);
    println!(
        "CHANG2 SELFCHECK-OK words={} execbank0o5163={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o5163) as usize)
    );
    for loc in [0o12345u16, 0o40000] {
        let mut c = fixed2(0o5126, &words);
        let execb = c.read(0o5163);
        c.write(0o164, loc);
        let m = chang2(loc, execb);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "CHANG2 LOC={} -> L'={} BB={} EB={} A'={} Z={} steps={}",
            o(loc as usize), o(m.l as usize), o(m.bb as usize), o(m.eb as usize),
            o(m.a as usize), o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(REG_L) as usize), o(m.l as usize), "CHANG2 L loc={loc:o}");
        assert_eq!(o(c.read(0o6) as usize), o(m.bb as usize), "CHANG2 BB loc={loc:o}");
        assert_eq!(o(c.read(0o3) as usize), o(m.eb as usize), "CHANG2 EB loc={loc:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CHANG2 A loc={loc:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CHANG2 Z loc={loc:o}");
        pin(&mut c, 0o2706, 0o030165); // bank-1 landing after remap, NEVER executed
    }
}

#[test]
fn onepipa_diff() {
    // 1/PIPA @b6:0o3271 — CAF LGCOMP(0o3537 window ROM live, rope word
    // 0o1471) / XCH EBANK(0o6003: CAF value -> EBANK, 0 -> A) / TS
    // MODE(0o163) / CCS GCOMPSW(0o1477 — INSIDE the moved EBANK window:
    // seed through the post-XCH window ebank=1) / TCF +3 / TCF +2 / TCF
    // IRIG1(0o3361). Both relative TCFs decode data 0o3300; the -0 leg
    // PC+3s straight to 0o3300 (4 steps).
    let words = [0o033537u16, 0o056003, 0o054163, 0o011477, 0o013300, 0o013300, 0o013361];
    let mut chk = win(6, 0o3271, &words);
    println!(
        "ONEPIPA SELFCHECK-OK words={} lgc0o3537={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o3537) as usize)
    );
    for g in [0o000123u16, 0o000000, 0o77777, 0o40001] {
        let mut c = win(6, 0o3271, &words);
        c.write(0o163, 0o56712); // MODE pre-poison
        // GCOMPSW lives at 0o1477 INSIDE the EBANK window: the XCH moves
        // EBANK (bank-port re-encode), so pre-seed the value into ALL
        // eight window slots (both raw and <<8 encodings of the index).
        for e in 0..8u16 {
            c.write(0o3, e);
            c.write(0o1477, g);
            c.write(0o3, e << 8);
            c.write(0o1477, g);
        }
        c.write(0o3, 0);
        let lgc = c.read(0o3537);
        let m = onepipa(lgc, g);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "ONEPIPA GCOMPSW={} leg={} -> MODE'={} A'={} Z={} steps={}",
            o(g as usize), m.leg, o(m.mode as usize), o(m.a as usize),
            o(m.z as usize), m.steps
        );
        assert_eq!(o(c.read(0o163) as usize), o(m.mode as usize), "ONEPIPA MODE g={g:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "ONEPIPA A g={g:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "ONEPIPA Z g={g:o}");
    }
    let mut c = win(6, 0o3271, &words);
    pin(&mut c, 0o3361, 0o030163); // IRIG1 landing, NEVER executed
    pin(&mut c, 0o3300, 0o034751); // TCF/PC+3 landing, NEVER executed
}

#[test]
fn cdutrigs_diff() {
    // CDUTRIGS @b23:0o3551 — CA CDUX(0o32) / TS CDUSPOT+4(0o771) / CA
    // CDUY(0o33) / TS CDUSPOT(0o765) / CA CDUZ(0o34) / TS CDUSPOT+2(0o767),
    // falls into 0o3557. CDUX/Y/Z sit in ragc's SPECIAL-reg window: seeds
    // are invisible, the port eats the LIVE read() views (0 on a fresh CPU).
    let words = [0o030032u16, 0o054771, 0o030033, 0o054765, 0o030034, 0o054767];
    let mut c = win(0o23, 0o3551, &words);
    c.write(0o32, 0o11111);
    println!(
        "CDUTRIGS SELFCHECK-OK words={} liveCDU={} {} {} (seed 0o11111 invisible={})",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(c.read(0o32) as usize), o(c.read(0o33) as usize), o(c.read(0o34) as usize),
        c.read(0o32) != 0o11111
    );
    let (x, y, z) = (c.read(0o32), c.read(0o33), c.read(0o34));
    c.update_pc(0o3551);
    c.write(0o771, 0o66666); // store targets pre-poison
    c.write(0o765, 0o66666);
    c.write(0o767, 0o66666);
    let m = cdutrigs(x, y, z);
    for _ in 0..m.steps {
        c.step();
    }
    println!(
        "CDUTRIGS CDU={} {} {} -> store={} A'={} Z={} steps={}",
        o(x as usize), o(y as usize), o(z as usize), o(m.store as usize),
        o(m.a as usize), o(m.z as usize), m.steps
    );
    // sw-114: CDUX/Y/Z (0o32..=0o34) are plain Erasable cells in stock
    // (agc_engine.c FindMemoryWord :2444-2447, Assign :879-883): seeds are
    // LIVE and each TS keeps its own CA image (wr15 of the se-fed A, clamp
    // dead) — assert per-word instead of the old common-0 invisible-store.
    let _ = m.store;
    for (cell, seed) in [(0o771usize, x), (0o765, y), (0o767, z)] {
        assert_eq!(o(c.read(cell) as usize), o(wr15(rd15(seed)) as usize), "CDUTRIGS store {cell:o}");
    }
    assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "CDUTRIGS A");
    assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "CDUTRIGS Z");
    pin(&mut c, 0o3557, 0o000006); // landing, NEVER executed
}

#[test]
fn aug2_diff() {
    // AUG2 @b7:0o3570 — INDEX ITEMP1(0o61) / TS 1400(folded to EBANK-window
    // cell 0o1410, VISIBLE) / CAF BIT14(0o4736 live, 0o20000) / ADS
    // GYROCMD(0o47 SPECIAL window: store invisible, A sum lives) / TCF
    // AUG3(0o3541, no Q park). Raw-A entry: armed clamp skips the CAF.
    let words = [0o050061u16, 0o055400, 0o034736, 0o026047, 0o013541];
    let mut chk = win(7, 0o3570, &words);
    println!(
        "AUG2 SELFCHECK-OK words={} bit14_0o4736={} gyro_0o47={}",
        words.iter().map(|w| o(*w as usize)).collect::<Vec<_>>().join(","),
        o(chk.read(0o4736) as usize), o(chk.read(0o47) as usize)
    );
    let idx = 0o10u16;
    for aseed in [0o12345u16, 0o40000, 0o77777] {
        let mut c = win(7, 0o3570, &words);
        c.write(0o61, idx);
        c.write(0o1410, 0o33333); // fold target pre-poison (visible window cell)
        c.write(REG_A as usize, aseed);
        let (bit14, gyro) = (c.read(0o4736), c.read(0o47));
        let m = aug2(aseed, idx, bit14, gyro);
        for _ in 0..m.steps {
            c.step();
        }
        println!(
            "AUG2 A={} -> store={}@{} A'={} Z={} clamp={} steps={} gyro'={}",
            o(aseed as usize), o(m.store as usize), o(m.fold_cell as usize),
            o(m.a as usize), o(m.z as usize), m.clamp, m.steps, o(c.read(0o47) as usize)
        );
        assert_eq!(m.fold_cell, 0o1410, "AUG2 fold");
        assert_eq!(o(c.read(0o1410) as usize), o(m.store as usize), "AUG2 store a={aseed:o}");
        assert_eq!(o(c.read(REG_A) as usize), o(m.a as usize), "AUG2 A a={aseed:o}");
        assert_eq!(o(c.read(REG_Z) as usize), o(m.z as usize), "AUG2 Z a={aseed:o}");
        assert_eq!(o(c.read(REG_Q) as usize), "0o000000/0x0000", "AUG2 TCF no Q park");
        // sw-114: GYROCMD (0o47) is a plain Erasable cell in stock
        // (agc_engine.c FindMemoryWord :2444-2447, Assign :879-883): the
        // ADS store is VISIBLE — cell := wr15(post-ADS A).
        assert_eq!(o(c.read(0o47) as usize), o(wr15(m.a) as usize), "AUG2 GYROCMD store");
    }
    let mut c = win(7, 0o3570, &words);
    pin(&mut c, 0o3541, 0o000006); // AUG3 landing, NEVER executed
}
